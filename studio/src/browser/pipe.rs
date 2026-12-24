//! A fresh browser per turn, with null-delimited CDP over inherited pipes only.
use super::site::Site;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

type Writer = Arc<Mutex<ChildStdin>>;
fn send(io: &Writer, v: Value) -> Result<()> {
    let mut data = serde_json::to_vec(&v)?;
    data.push(0);
    io.lock().unwrap().write_all(&data).context("浏览器已退出")
}
fn browser_process(folder: &Path) -> Result<Child> {
    let mut c = Command::new("./bin/bwrap");
    // This host cannot provide a nested /proc for Chromium's zygote.
    // The outer sandbox is mandatory. No network, shared PID tree, workspace or user profile.
    let chrome = std::fs::canonicalize("bin/chromium").context("未部署浏览器组件")?;
    c.env_clear().args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--uid",
        "1000",
        "--gid",
        "1000",
        "--cap-drop",
        "ALL",
        "--clearenv",
        "--setenv",
        "PATH",
        "/usr/bin",
        "--setenv",
        "LANG",
        "C.UTF-8",
        "--setenv",
        "HOME",
        "/tmp/profile",
        "--size",
        "268435456",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/proc",
        "--dir",
        "/proc/self",
        "--symlink",
        "/opt/chrome/chrome-headless-shell",
        "/proc/self/exe",
        "--ro-bind",
        "/proc/meminfo",
        "/proc/meminfo",
        "--ro-bind",
        "/proc/cpuinfo",
        "/proc/cpuinfo",
        "--dev",
        "/dev",
        "--size",
        "67108864",
        "--tmpfs",
        "/dev/shm",
    ]);
    for path in [
        "/usr/bin/bash",
        "/usr/lib",
        "/usr/lib64",
        "/usr/share/fonts",
        "/etc/fonts",
    ] {
        c.args(["--ro-bind", path, path]);
    }
    c.args(["--symlink","usr/bin","/bin","--symlink","usr/lib","/lib","--symlink","usr/lib64","/lib64","--ro-bind"])
       .arg(chrome).args(["/opt/chrome","--bind"]).arg(folder).args(["/downloads","--chdir","/tmp","--","/bin/bash","-ec",
       "ulimit -c 0; ulimit -f 65536; ulimit -n 512; ulimit -t 90; exec 3<&0 4>&1 </dev/null >/dev/null; exec /opt/chrome/chrome-headless-shell --remote-debugging-pipe --no-sandbox --no-zygote --single-process --in-process-gpu --disable-gpu --disable-breakpad --disable-software-rasterizer --disable-crash-reporter --no-first-run --no-default-browser-check --disable-dev-shm-usage --user-data-dir=/tmp/profile --window-size=1180,800 about:blank"]);
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::worker::bind_lifetime(&mut c);
    c.spawn().context("启动浏览器隔离环境失败")
}
pub struct Pipe {
    child: Child,
    io: Writer,
    rx: Receiver<Value>,
    seq: u64,
    sid: String,
    download: Option<(String, String)>,
    completed: bool,
}
impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Pipe {
    pub fn start(folder: &Path, site: Site) -> Result<Self> {
        let mut child = browser_process(folder)?;
        let io = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = sync_channel(64);
        let writer = io.clone();
        let (jobs, requests) = sync_channel::<(i64, Value)>(48);
        let requests = Arc::new(Mutex::new(requests));
        let site = Arc::new(site);
        for _ in 0..4 {
            let (queue, dest, policy) = (requests.clone(), writer.clone(), site.clone());
            thread::spawn(move || {
                loop {
                    let msg = queue.lock().unwrap().recv();
                    let Ok((id, evt)) = msg else { break };
                    let p = &evt["params"];
                    let (method, params) = match policy.resource(p) {
                        Ok(v) => ("Fetch.fulfillRequest", v),
                        Err(_) => (
                            "Fetch.failRequest",
                            json!({"requestId":p["requestId"],"errorReason":"BlockedByClient"}),
                        ),
                    };
                    if send(&dest,json!({"sessionId":evt["sessionId"],"id":id,"method":method,"params":params})).is_err(){break}
                }
            });
        }
        thread::spawn(move || {
            let mut serial = 0i64;
            loop {
                let mut bytes = vec![];
                if reader
                    .by_ref()
                    .take(2_097_152)
                    .read_until(0, &mut bytes)
                    .is_err()
                    || bytes.pop() != Some(0)
                {
                    break;
                }
                let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
                    break;
                };
                if v["method"] == "Fetch.requestPaused" {
                    serial -= 1;
                    if serial >= -180 && jobs.try_send((serial, v.clone())).is_ok() {
                        continue;
                    }
                    if send(&writer,json!({"sessionId":v["sessionId"],"id":serial,"method":"Fetch.failRequest","params":{"requestId":v["params"]["requestId"],"errorReason":"BlockedByClient"}})).is_err(){break}
                } else if v["method"] == "Page.javascriptDialogOpening" {
                    serial -= 1;
                    let _ = send(
                        &writer,
                        json!({"sessionId":v["sessionId"],"id":serial,"method":"Page.handleJavaScriptDialog","params":{"accept":false}}),
                    );
                } else if (v["id"].is_u64()
                    || matches!(
                        v["method"].as_str(),
                        Some("Browser.downloadWillBegin" | "Browser.downloadProgress")
                    ))
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        let mut c = Self {
            child,
            io,
            rx,
            seq: 0,
            sid: String::new(),
            download: None,
            completed: false,
        };
        let t = c.rpc("Target.createTarget", json!({"url":"about:blank"}))?;
        let s = c.rpc(
            "Target.attachToTarget",
            json!({"targetId":t["targetId"],"flatten":true}),
        )?;
        c.sid = s["sessionId"]
            .as_str()
            .context("无法连接空白页")?
            .to_owned();
        c.rpc("Page.enable", json!({}))?;
        c.rpc(
            "Fetch.enable",
            json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}),
        )?;
        c.download_mode(false)?;
        Ok(c)
    }
    pub fn download_mode(&mut self, allow: bool) -> Result<()> {
        self.rpc("Browser.setDownloadBehavior",json!({"behavior":if allow{"allowAndName"}else{"deny"},"downloadPath":"/downloads","eventsEnabled":true}))?;
        self.completed = false;
        self.download = None;
        Ok(())
    }
    fn receive(&mut self, end: Instant) -> Result<Value> {
        let v = self
            .rx
            .recv_timeout(end.saturating_duration_since(Instant::now()))
            .context("浏览器已退出或页面响应超时")?;
        let p = &v["params"];
        if v["method"] == "Browser.downloadWillBegin" {
            self.download = Some((
                p["guid"].as_str().unwrap_or("").into(),
                p["suggestedFilename"].as_str().unwrap_or("").into(),
            ));
        }
        if v["method"] == "Browser.downloadProgress"
            && self
                .download
                .as_ref()
                .is_some_and(|(id, _)| p["guid"] == id.as_str())
        {
            ensure!(p["state"] != "canceled", "下载被取消或超过限制");
            self.completed = p["state"] == "completed";
        }
        Ok(v)
    }
    pub fn wait_download(&mut self) -> Result<(String, String)> {
        let end = Instant::now() + Duration::from_secs(10);
        while !self.completed {
            self.receive(end)
                .context("没有收到完整下载，请确认目标可下载")?;
        }
        self.download.take().context("缺少下载信息")
    }
    pub fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        self.seq += 1;
        let mut q = json!({"id":self.seq,"method":method,"params":params});
        if !method.starts_with("Browser.") && !self.sid.is_empty() {
            q["sessionId"] = json!(self.sid)
        }
        send(&self.io, q)?;
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let v = self.receive(end)?;
            if v["id"] != self.seq {
                continue;
            }
            ensure!(
                v.get("error").is_none(),
                "浏览器指令 {method} 未完成，页面可能已更新。请重新读取。"
            );
            return Ok(v["result"].clone());
        }
    }
}
