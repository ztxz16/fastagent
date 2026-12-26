//! Single-user browser adapter. The HTTP server is only reachable through a
//! private Unix socket, forwarded by SSH to the owner's loopback interface.
use anyhow::{Context, Result, bail, ensure};
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use fastagent_studio::engine::Engine;
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    fs::{self, File},
    io::ErrorKind,
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt},
    path::Path,
    sync::mpsc,
    time::Duration,
};
use tokio::sync::{broadcast, oneshot};

type Answer = oneshot::Sender<Value>;
#[derive(Clone)]
struct App {
    requests: mpsc::SyncSender<(Value, Answer)>,
    events: broadcast::Sender<String>,
}
fn lock_file(path: &Path) -> Result<File> {
    Ok(File::options().append(true).create(true).open(path)?)
}
fn rules(headers: &HeaderMap, expected: &str, api: bool) -> bool {
    let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or("");
    h("host") == expected
        && (!api
            || (h("origin") == format!("http://{expected}")
                // Existing tabs can keep their connection until refreshed.
                && (h("x-fast-agent-ui") == "1" || h("x-naive-ui") == "1")
                && matches!(h("sec-fetch-site"), "" | "same-origin")))
}
async fn guard(
    State((host, managed)): State<(String, bool)>,
    req: Request,
    next: Next,
) -> Response {
    if !rules(req.headers(), &host, req.uri().path().starts_with("/api/")) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let ancestors = if managed {
        "'self' tauri://localhost http://tauri.localhost https://tauri.localhost"
    } else {
        "'none'"
    };
    let policy = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; media-src blob:; base-uri 'none'; frame-ancestors {ancestors}; form-action 'none'"
    );
    h.insert(
        "content-security-policy",
        HeaderValue::from_str(&policy).unwrap(),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    response
}
async fn watch(State(app): State<App>) -> Response {
    let mut rx = app.events.subscribe();
    let stream = async_stream::stream! {
        yield Ok::<_,Infallible>(String::from("{\"event\":\"ready\"}\n"));
        let mut pulse=tokio::time::interval(Duration::from_secs(12));
        pulse.tick().await;
        loop{
            tokio::select!{
                result=rx.recv()=>match result{
                    Ok(s)=>yield Ok(s),
                    Err(broadcast::error::RecvError::Lagged(_))=>{
                        rx=rx.resubscribe(); yield Ok(String::from("{\"event\":\"refresh\"}\n"));
                    },
                    Err(_)=>break,
                },
                _=pulse.tick()=>yield Ok(String::from("\n"))
            }
        }
    };
    (
        [(header::CONTENT_TYPE, "application/x-ndjson")],
        Body::from_stream(stream),
    )
        .into_response()
}
async fn call(State(app): State<App>, Json(q): Json<Value>) -> Json<Value> {
    // Network discovery must not block token streaming or workspace requests.
    if matches!(q["method"].as_str(), Some("models" | "configure"))
        && std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_some()
    {
        return Json(json!({"error":"模型由 FastLLM Hub 管理"}));
    }
    if q["method"] == "models" {
        let result = tokio::task::spawn_blocking(move || {
            fastagent_studio::model::Model::load()?
                .proposed(&q["params"])?
                .list()
        })
        .await;
        return Json(match result {
            Ok(Ok(ids)) => json!({"result":ids}),
            Ok(Err(e)) => json!({"error":e.to_string()}),
            Err(_) => json!({"error":"暂时无法获取模型列表"}),
        });
    }
    let (tx, rx) = oneshot::channel();
    if app.requests.try_send((q, tx)).is_err() {
        return Json(json!({"error":"请求繁忙，请稍后再试"}));
    }
    Json(
        rx.await
            .unwrap_or_else(|_| json!({"error":"会话进程已退出"})),
    )
}

// The engine stays on one OS thread. A browser tab never owns a worker.
// A CLI takes the same lock; release it while the WebUI is idle.
struct Actor {
    engine: Option<Engine>,
    lease: Option<File>,
    seq: u64,
    busy: bool,
}
impl Actor {
    fn dispatch(&mut self, q: &Value) -> Result<Value> {
        let method = q["method"].as_str().context("缺少操作名")?;
        let p = &q["params"];
        if self.lease.is_none() {
            let lease = lock_file(Path::new("runs/cli.lock"))?;
            lease
                .try_lock()
                .context("工作区正在终端中使用，请先在该终端输入 /exit")?;
            self.lease = Some(lease);
            // Reload changes made by a CLI between requests.
            if self.engine.is_none() || Path::new("sessions/active").exists() {
                let mut fresh = Engine::open()?;
                fresh.seq = self.seq;
                self.engine = Some(fresh);
            }
        }
        let e = self.engine.as_mut().context("会话尚未就绪")?;
        if !matches!(
            method,
            "snapshot" | "projects" | "folders" | "threads" | "archived" | "model" | "configure"
        ) {
            ensure!(
                q["project"].as_str().unwrap_or("work") == e.chat.project,
                "活动项目已变化，请刷新后确认目标文件夹"
            );
        }
        if matches!(method, "begin" | "send" | "queue" | "steer") {
            ensure!(
                p["model_revision"].as_str().unwrap_or("default") == e.model.revision,
                "模型配置已更新，请确认当前模型后重新发送"
            );
        }
        match method {
            "snapshot" => {
                let mut s = e.status();
                s["run"] = json!(e.active_run());
                if q["list"] == true {
                    let (archived, threads): (Vec<_>, Vec<_>) =
                        fastagent_studio::engine::thread_index()?
                            .into_iter()
                            .partition(|t| t["archived"] == true);
                    s["threads"] = json!(threads);
                    s["archived"] = json!(archived);
                }
                return Ok(s);
            }
            "threads" | "files" | "archived" | "model" | "configure" | "projects" | "folders" => {
                return e.request(method, p);
            }
            "archive" | "restore" | "new" | "project" => {
                ensure!(
                    q["thread"] == e.chat.id && q["run"] == json!(e.active_run()),
                    "会话已变化，请刷新后重试"
                );
                return e.request(method, p);
            }
            "begin" => {
                ensure!(!e.model.name.is_empty(), "请先打开「模型配置」选择模型");
                fastagent_studio::browser::target(p["text"].as_str().unwrap_or_default())?;
                let web_mode = if let Some(mode) = p.get("web_mode") {
                    fastagent_studio::search::Mode::parse(mode)?
                } else {
                    fastagent_studio::search::Mode::default()
                };
                web_mode.for_turn(p)?;
                let text = p["text"].as_str().unwrap_or("").trim();
                ensure!(
                    !text.is_empty() && text.len() <= 64000,
                    "请输入不超过 64 KB 的任务"
                );
                ensure!(!e.busy(), "请等待当前任务完成");
                let mode = crate::worker::Permission::parse(
                    p.get("permission").unwrap_or(&json!("review")),
                    p["confirm"] == true,
                )?;
                ensure!(
                    matches!(
                        p["effort"].as_str(),
                        Some("low" | "adaptive" | "high" | "max" | "off")
                    ),
                    "请选择思考强度"
                );
                e.request("new", &Value::Null)?;
                e.request("effort", &json!({"text":p["effort"]}))?;
                e.request("web_mode", &json!({"text":web_mode}))?;
                e.request("permissions", &json!({"text":mode,"confirm":p["confirm"]}))?;
                return e.request("send", p);
            }
            "resume" => return e.request(method, p),
            "send" | "download" | "rename" | "effort" | "permissions" | "web_mode" | "apply"
            | "undo" | "diff" | "steer" | "queue" | "unqueue" | "interrupt" => {
                ensure!(q["thread"] == e.chat.id, "活动会话已变化，请刷新后重试");
                if let Some(mode) = p.get("web_mode") {
                    ensure!(
                        mode == e.chat.web_mode.key(),
                        "联网模式已变化，请刷新后重试"
                    );
                }
                if matches!(
                    method,
                    "send" | "steer" | "queue" | "permissions" | "apply" | "undo"
                ) {
                    ensure!(
                        p.get("permission")
                            .map_or("review", |v| v.as_str().unwrap_or(""))
                            == e.chat.permission.key(),
                        "工作区权限已变化，请刷新后重试"
                    );
                }
                ensure!(
                    q["run"] == json!(e.active_run()),
                    "任务状态已变化，请检查后重试"
                );
            }
            _ => bail!("不支持此操作"),
        }
        e.request(method, p)
    }
    fn pump(&mut self, events: &broadcast::Sender<String>) {
        if let Some(e) = &mut self.engine {
            if let Err(err) = e.tick() {
                if e.busy() {
                    let _ = e.interrupt();
                }
                let _ = events.send(format!(
                    "{}\n",
                    json!({"event":"fault","message":format!("{err:#}")})
                ));
            }
            self.seq = e.seq;
            // Send bounded live updates without reloading the transcript for each fragment.
            if std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_some() {
                let busy = e.busy();
                if self.busy != busy {
                    self.busy = busy;
                    println!("fastagent busy {}", u8::from(busy));
                }
            }
            let mut changed = false;
            let mut progress = false;
            let mut list = false;
            let mut delta = String::new();
            for v in e.events.drain(..) {
                match v["event"].as_str().unwrap_or("") {
                    "delta" => delta.push_str(v["text"].as_str().unwrap_or("")),
                    "tool_preview" | "speed" | "media_progress" => progress = true,
                    "usage" | "summary" => {}
                    "opened" | "started" | "renamed" | "workspace" | "finished" | "indexed"
                    | "configured" => {
                        changed = true;
                        list = true;
                    }
                    _ => changed = true,
                }
            }
            let frame = if changed {
                json!({"event":"refresh","list":list,"seq":e.seq,"thread":e.chat.id})
            } else if !delta.is_empty() || progress {
                let kind = if delta.is_empty() {
                    "progress"
                } else {
                    "delta"
                };
                json!({"event":kind,"seq":e.seq,"thread":e.chat.id,"run":e.active_run(),"offset":e.text.len()-delta.len(),"text":delta,"draft":e.draft,"activity":e.activity,"speed":e.speed})
            } else {
                Value::Null
            };
            if !frame.is_null() {
                let _ = events.send(format!("{frame}\n"));
            }
        }
        if self.engine.as_ref().is_none_or(|e| !e.busy()) {
            self.lease = None;
        }
    }
}
fn actor(rx: mpsc::Receiver<(Value, Answer)>, events: broadcast::Sender<String>) {
    let mut a = Actor {
        engine: None,
        lease: None,
        seq: 0,
        busy: false,
    };
    loop {
        let delay = if a.lease.is_some() { 24 } else { 30000 };
        match rx.recv_timeout(Duration::from_millis(delay)) {
            Ok((q, reply)) => {
                let v = match a.dispatch(&q) {
                    Ok(result) => json!({"result":result}),
                    Err(err) => json!({"error":format!("{err:#}")}),
                };
                a.pump(&events);
                let _ = reply.send(v);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if a.lease.is_some() {
                    a.pump(&events)
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}
#[tokio::main(flavor = "current_thread")]
pub async fn serve(port: u16) -> Result<()> {
    fs::create_dir_all("runs")?;
    // Keep existing SSH forwards working across upgrades.
    let managed = port == 0;
    let dir = if managed {
        std::path::PathBuf::from("runs/hub")
    } else {
        std::path::PathBuf::from(format!("/dev/shm/naiveagent-web-{port}"))
    };
    if let Err(err) = fs::DirBuilder::new().mode(0o700).create(&dir)
        && err.kind() != ErrorKind::AlreadyExists
    {
        return Err(err.into());
    }
    let meta = dir.symlink_metadata()?;
    ensure!(
        meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
        "套接字目录权限不正确"
    );
    let owner = lock_file(&dir.join("owner.lock"))?;
    owner.try_lock().context("此转发端口已经有一个服务")?;
    let workspace = lock_file(Path::new("runs/web.lock"))?;
    workspace.try_lock().context("此工作区已有 Web 服务")?;
    let addr = dir.join("http.sock");
    if let Ok(m) = addr.symlink_metadata() {
        ensure!(m.file_type().is_socket(), "路径已占用");
        fs::remove_file(&addr)?;
    }
    let listener = tokio::net::UnixListener::bind(&addr)?;
    let (requests, rx) = mpsc::sync_channel(32);
    let (events, _) = broadcast::channel(512);
    let app = App {
        requests,
        events: events.clone(),
    };
    std::thread::Builder::new()
        .name("fastagent-workspace".into())
        .spawn(move || actor(rx, events))?;
    let host = format!("127.0.0.1:{port}");
    let router = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/app.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../web/app.css"),
                )
            }),
        )
        .route(
            "/mark.svg",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/svg+xml")],
                    include_str!("../web/mark.svg"),
                )
            }),
        )
        .route(
            "/healthz",
            get(|| async { concat!("Fast Agent Studio ", env!("CARGO_PKG_VERSION")) }),
        )
        .route("/api/call", post(call))
        .route("/api/watch", post(watch))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn_with_state((host, managed), guard))
        .with_state(app);
    eprintln!(
        "Fast Agent WebUI · private socket {} · SSH to http://127.0.0.1:{port}",
        addr.display()
    );
    if managed {
        println!("fastagent ready v1");
    }
    axum::serve(listener, router).await?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_origin_only() {
        let host = "127.0.0.1:18765";
        let mut h = HeaderMap::new();
        h.insert("host", host.parse().unwrap());
        assert!(rules(&h, host, false));
        assert!(!rules(&h, host, true));
        h.insert("x-naive-ui", "1".parse().unwrap());
        h.insert("origin", "http://127.0.0.1:18765".parse().unwrap());
        assert!(rules(&h, host, true));
        h.remove("x-naive-ui");
        assert!(!rules(&h, host, true));
        h.insert("x-fast-agent-ui", "1".parse().unwrap());
        assert!(rules(&h, host, true));
        h.insert("sec-fetch-site", "cross-site".parse().unwrap());
        assert!(!rules(&h, host, true));
        h.remove("sec-fetch-site");
        h.insert("origin", "http://127.0.0.1:18766".parse().unwrap());
        assert!(!rules(&h, host, true));
        h.insert("host", "localhost:18765".parse().unwrap());
        assert!(!rules(&h, host, false));
    }
}
