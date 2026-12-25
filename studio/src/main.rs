mod edit;
mod tui;
mod web;
use anyhow::{Context, Result, ensure};
use fastagent_studio::{engine::Engine, worker};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
    sync::mpsc,
    time::Duration,
};

fn rpc(mut e: Engine) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel(32);
    std::thread::spawn(move || {
        for l in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let mut out = io::stdout().lock();
    let mut closed = false;
    loop {
        e.tick()?;
        for v in e.events.drain(..) {
            writeln!(out, "{v}")?;
        }
        out.flush()?;
        if closed {
            if !e.busy() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(16));
            continue;
        }
        match rx.recv_timeout(Duration::from_millis(if e.busy() { 16 } else { 250 })) {
            Ok(s) => {
                let mut id = Value::Null;
                let v = (|| -> Result<Value> {
                    let q: Value = serde_json::from_str(&s)?;
                    id = q["id"].clone();
                    ensure!(q.get("v").is_none_or(|v| v == 1), "unsupported version");
                    e.request(
                        q["method"].as_str().context("missing method")?,
                        &q["params"],
                    )
                })();
                let reply = match v {
                    Ok(r) => json!({"v":1,"id":id,"result":r}),
                    Err(err) => json!({"v":1,"id":id,"error":format!("{err:#}")}),
                };
                writeln!(out, "{reply}")?;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => closed = true,
        }
    }
}

fn oneshot(mut e: Engine, s: &str) -> Result<()> {
    if matches!(s, "/web" | "/web auto" | "/web off" | "/web force") {
        if let Some(mode) = s.strip_prefix("/web ") {
            e.request("web_mode", &json!({"text":mode}))?;
        }
        println!(
            "联网模式 · {} · /web off | auto | force",
            e.chat.web_mode.label()
        );
        let wait = fastagent_studio::search::delay();
        if wait > 0 {
            println!("搜索服务暂停中，约 {wait} 秒后可重试")
        }
        return Ok(());
    }
    let web = s.strip_prefix("/web ");
    if web.is_none()
        && !s.starts_with("/browser ")
        && s != "/browser"
        && let Some(s) = s.strip_prefix('/')
    {
        let (method, arg) = s.split_once(' ').unwrap_or((s, ""));
        match method {
            "search" => println!("{}", fastagent_studio::search::lookup(arg)?),
            "web" => {
                anyhow::bail!("用法 /web 问题，本轮允许模型向 Yahoo! JAPAN 或 Bing 发送公开关键词")
            }
            "permissions" if arg.is_empty() => println!(
                "{} · /permissions read | review | auto",
                e.chat.permission.label()
            ),
            "permissions" if arg == "auto" => {
                anyhow::bail!("请进入交互界面，使用 /permissions 选择自动写入并确认")
            }
            "id" => println!("{}", e.chat.id),
            "project" | "mkdir" => {
                e.request("project", &json!({"path":arg,"create":method=="mkdir"}))?;
                println!("{}", e.project().path.display());
            }
            "archive" => {
                let id = if arg.is_empty() {
                    e.chat.id.as_str()
                } else {
                    arg
                };
                println!("{}", e.request("archive", &json!({"id":id}))?);
            }
            "model" if !arg.is_empty() => anyhow::bail!("请在交互界面使用 /model 修改模型配置"),
            "last" => {
                if let Some(it) = e
                    .chat
                    .items
                    .iter()
                    .rev()
                    .find(|it| it["kind"] == "assistant")
                {
                    println!("{}", worker::clean(it["text"].as_str().unwrap_or("")));
                }
            }
            "diff" => println!("{}", worker::clean(&e.diff()?)),
            "apply" | "undo" => {
                anyhow::bail!("请在交互界面查看差异并确认，或通过 --rpc 提交确认和补丁哈希")
            }
            "exit" | "quit" => (),
            _ => println!("{}", e.request(method, &json!({"id":arg,"text":arg}))?),
        }
        return Ok(());
    }
    let mut p = json!({"text":web.unwrap_or(s)});
    if web.is_some() {
        p["web_search"] = json!("force")
    }
    e.request("send", &p)?;
    let mut streamed = false;
    while e.busy() {
        e.tick()?;
        for v in e.events.drain(..) {
            match v["event"].as_str().unwrap_or("") {
                "delta" => {
                    streamed = true;
                    print!("{}", worker::clean(v["text"].as_str().unwrap_or("")));
                    io::stdout().flush()?;
                }
                "web_offline" | "browser_fallback" => {
                    eprintln!("· {}", v["text"].as_str().unwrap_or("本轮离线处理"))
                }
                "tool_end" if v["download"].is_object() => eprintln!(
                    "· 下载完成 runs/{}/{}",
                    v["download"]["run"].as_str().unwrap_or_default(),
                    v["download"]["leaf"].as_str().unwrap_or_default()
                ),
                "tool_start" => {
                    if streamed {
                        println!();
                        streamed = false;
                    }
                    eprintln!(
                        "· {}  {}",
                        v["name"].as_str().unwrap_or(""),
                        worker::clean(v["label"].as_str().unwrap_or(""))
                    );
                }
                "summary" if !streamed => {
                    print!("{}", worker::clean(v["answer"].as_str().unwrap_or("")))
                }
                "finished" => {
                    println!();
                    ensure!(v["stop"] == "done", "{} {}", v["stop"], e.last_error);
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if let Some(c) = e.chat.pending {
        eprintln!("待审阅 · {} · /diff", c.label());
    }
    Ok(())
}

fn main() -> Result<()> {
    unsafe {
        libc::umask(0o077);
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let flag = args.first().map_or("", String::as_str);
    match flag {
        "--hub" => {
            ensure!(
                std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_some(),
                "requires FastLLM Hub"
            );
            fastagent_studio::model::Model::load()?;
            return web::serve(0);
        }
        "--web" => {
            let port = args.get(1).map_or(Ok(18765u16), |s| s.parse())?;
            ensure!(port >= 1024, "请选择非特权端口");
            return web::serve(port);
        }
        "--worker" => {
            if let Err(err) = worker::worker(args.get(1).context("missing input")?.as_ref()) {
                println!("{}", json!({"event":"error","message":format!("{err:#}")}));
                std::process::exit(1);
            }
            return Ok(());
        }
        "--version" | "-V" => {
            println!("Fast Agent Studio {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        "--help" | "-h" => {
            println!("Fast Agent Studio {}\n", env!("CARGO_PKG_VERSION"));
            println!("./fastagent '/search 公开关键词'    直接查看联网搜索结果，不调用模型");
            println!(
                "./fastagent '/browser https://example.com/ 读取页面标题'    本轮使用隔离浏览器，输入 /browser demo 体验"
            );
            println!(
                "./fastagent '/web 问题'           仅本轮强制联网搜索\n./fastagent '/web off|auto|force'   不联网、自动联网（默认）或每轮搜索。公开关键词会发往 Yahoo! JAPAN 或 Bing"
            );
            println!("./fastagent --web-start    启动或检查后台 WebUI");
            println!("./fastagent --web [端口]   私有 WebUI，默认转发到 127.0.0.1:18765");
            println!(
                "./fastagent                交互终端\n./fastagent --attach       可重连终端，Ctrl B 再按 d 暂离\n./fastagent '任务'         运行一轮\n./fastagent --rpc          JSONL 本地会话协议 v1\n./fastagent --legacy       打开旧版\n/project 选择目录  ·  /mkdir 新建项目  ·  /permissions 切换权限  ·  /diff 审阅改动"
            );
            return Ok(());
        }
        _ => {}
    }
    if !args.is_empty()
        && let Some(q) = args.join(" ").strip_prefix("/search ")
    {
        println!("{}", fastagent_studio::search::lookup(q)?);
        return Ok(());
    }
    std::fs::create_dir_all("runs")?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("runs/cli.lock")?;
    lock.try_lock()
        .context("工作区已有终端在使用，请先退出原终端")?;
    let e = Engine::open()?;
    if matches!(flag, "--rpc" | "--server") {
        return rpc(e);
    }
    if args.is_empty() && io::stdin().is_terminal() && io::stdout().is_terminal() {
        return tui::run(e);
    }
    let mut s = args.join(" ");
    if args.is_empty() {
        io::stdin().read_to_string(&mut s)?;
    }
    if !s.trim().is_empty() {
        oneshot(e, s.trim())?;
    }
    Ok(())
}
