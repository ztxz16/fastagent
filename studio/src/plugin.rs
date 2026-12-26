//! FastPlugin is launched only by the trusted Studio worker. A fresh MCP process
//! receives the four most recent image grants for this chat, never project paths.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

fn valid_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix)
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn grant(meta: &Value) -> Option<Value> {
    let id = meta["image_id"].as_str()?;
    let run = meta["run"].as_str()?;
    let leaf = meta["leaf"].as_str()?;
    let sha = meta["sha256"].as_str()?;
    if !valid_id(id, "image_")
        || !run.starts_with("turn-")
        || !run.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || leaf != format!("file-{id}.png")
        || meta["mime"] != "image/png"
        || sha.len() != 64
        || !sha.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    let path = Path::new("runs").join(run).join(leaf);
    path.is_file()
        .then(|| json!({"id":id,"path":path,"sha256":sha}))
}

fn configured(key: &str) -> Result<PathBuf> {
    let p = PathBuf::from(std::env::var_os(key).context("FastPlugin not configured")?);
    ensure!(
        p.is_absolute() && p.is_file(),
        "Expected an absolute FastPlugin file path"
    );
    Ok(p)
}

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    rx: Receiver<Value>,
    seq: u64,
}
impl Client {
    fn send(&mut self, message: Value) -> Result<()> {
        let stdin = self.input.as_mut().context("FastPlugin 已关闭")?;
        serde_json::to_writer(&mut *stdin, &message)?;
        stdin.write_all(b"\n")?;
        stdin.flush()?;
        Ok(())
    }

    fn request(&mut self, method: &str, mut params: Value, deadline: Instant) -> Result<Value> {
        self.seq += 1;
        let id = self.seq;
        let video = matches!(
            params["name"].as_str(),
            Some("video_generate" | "video_animate" | "world_create" | "world_move")
        );
        if method == "tools/call" {
            params["_meta"] = json!({"progressToken":id});
        }
        ensure!(Instant::now() < deadline, "媒体请求超时");
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(msg) = self.rx.recv_timeout(remaining) else {
                let _ = self.send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id}}));
                bail!("FastPlugin 已断开或超时")
            };
            if msg["method"] == "notifications/progress" && msg["params"]["progressToken"] == id {
                crate::worker::emit(
                    json!({"event":"media_progress","video":video,"progress":msg["params"]["progress"]}),
                );
                continue;
            }
            if msg["id"] != id {
                continue;
            }
            ensure!(msg.get("error").is_none(), "FastPlugin 请求失败");
            return msg.get("result").cloned().context("无效的 FastPlugin 响应");
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        // EOF lets FastPlugin cancel outstanding native jobs. No orphan server.
        self.input.take();
        for _ in 0..40 {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Plugin {
    pub tools: Vec<Value>,
    pub previous: Vec<String>,
    client: RefCell<Client>,
    out: PathBuf,
    calls: Cell<usize>,
}

impl Plugin {
    pub fn open(out: &Path, slot: &Path, history: &Value) -> Result<Self> {
        let node = if std::env::var_os("FASTPLUGIN_NODE").is_some() {
            configured("FASTPLUGIN_NODE")?
        } else {
            PathBuf::from("/usr/bin/node")
        };
        let cli = configured("FASTPLUGIN_CLI")?;
        let config = configured("FASTPLUGIN_CONFIG")?;
        let grants: Vec<_> = history
            .as_array()
            .into_iter()
            .flatten()
            .take(4)
            .filter_map(grant)
            .collect();
        let previous = grants
            .iter()
            .filter_map(|v| v["id"].as_str().map(str::to_owned))
            .collect();
        let grant_path = slot.join("plugin-grants.json");
        fs::write(&grant_path, serde_json::to_vec(&grants)?)?;
        // Parent death closes stdin. Do not forward LLM credentials to plugins.
        let mut child = Command::new(node)
            .env_clear()
            .arg(cli)
            .arg("mcp")
            .arg("--config")
            .arg(config)
            .arg("--output")
            .arg(out)
            .arg("--grants")
            .arg(grant_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take();
        let stdout = child.stdout.take().context("FastPlugin 输出不可用")?;
        let (tx, rx) = mpsc::sync_channel(16);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                if (&mut reader)
                    .take(65537)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || line.is_empty()
                    || line.len() > 65536
                {
                    break;
                }
                let Ok(msg) = serde_json::from_slice(&line) else {
                    break;
                };
                if tx.send(msg).is_err() {
                    break;
                }
            }
        });
        let mut client = Client {
            child,
            input,
            rx,
            seq: 0,
        };
        let deadline = Instant::now() + Duration::from_secs(6);
        client.request(
            "initialize",
            json!({"protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"fastagent","version":env!("CARGO_PKG_VERSION")}}),
            deadline,
        )?;
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        let listed = client.request("tools/list", json!({}), deadline)?;
        let mut tools = Vec::new();
        for t in listed["tools"].as_array().context("缺少工具列表")? {
            if t["name"]
                .as_str()
                .and_then(fastagent::media_input_field)
                .is_some()
            {
                tools.push(json!({"name":t["name"],"description":t["description"],"input_schema":t["inputSchema"]}));
            }
        }
        ensure!(!tools.is_empty(), "没有可用媒体工具");
        Ok(Self {
            tools,
            previous,
            client: RefCell::new(client),
            out: out.to_owned(),
            calls: Cell::new(0),
        })
    }

    pub fn call(&self, name: &str, input: &Value, deadline: Instant) -> Result<(String, Value)> {
        ensure!(
            self.tools.iter().any(|t| t["name"] == name),
            "媒体工具未授权"
        );
        ensure!(self.calls.get() < 4, "本轮媒体调用已达上限");
        self.calls.set(self.calls.get() + 1);
        let response = self.client.borrow_mut().request(
            "tools/call",
            json!({"name":name,"arguments":input}),
            deadline,
        )?;
        if response["isError"] == true {
            bail!(
                "{}",
                response["content"][0]["text"]
                    .as_str()
                    .unwrap_or("媒体生成失败")
                    .chars()
                    .take(220)
                    .collect::<String>()
            );
        }
        let info = &response["structuredContent"];
        let world = matches!(name, "world_create" | "world_move");
        let video = world || matches!(name, "video_generate" | "video_animate");
        let (key, prefix, ext, mime, limit) = if video {
            ("video_id", "video_", "mp4", "video/mp4", 32usize << 20)
        } else {
            ("image_id", "image_", "png", "image/png", 18usize << 20)
        };
        let id = info[key].as_str().context("缺少附件 ID")?;
        ensure!(valid_id(id, prefix), "非法附件 ID");
        let leaf = format!("file-{id}.{ext}");
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.out.join(&leaf))?;
        ensure!(file.metadata()?.is_file(), "附件不是普通文件");
        let mut data = vec![];
        file.take((limit + 1) as u64).read_to_end(&mut data)?;
        ensure!(
            data.len() <= limit
                && data.len() >= 33
                && info["bytes"] == data.len()
                && info["sha256"] == fastagent::store::hash(&data),
            "附件校验失败"
        );
        let w = info["width"].as_u64().context("缺少宽度")?;
        let h = info["height"].as_u64().context("缺少高度")?;
        let run = self
            .out
            .file_name()
            .and_then(|s| s.to_str())
            .context("无效目录")?;
        let seed = info["seed"].as_u64().context("缺少随机种子")?;
        let mut meta = json!({"run":run,"leaf":leaf,"name":format!("{id}.{ext}"),"mime":mime,
            "size":data.len(),"sha256":info["sha256"],"width":w,"height":h,"seed":seed});
        meta[key] = json!(id);
        let result = if video {
            let frames = info["frames"].as_u64().context("缺少帧数")?;
            let context = if world {
                let handle = info["world_id"].as_str().context("缺少世界 ID")?;
                let initial = name == "world_create";
                ensure!(
                    valid_id(handle, "world_")
                        && (initial || info["world_id"] == input["world_id"])
                        && frames
                            == if initial && input.get("image_id").is_some() {
                                12
                            } else {
                                20
                            }
                        && w <= 1280
                        && h <= 1280
                        && w * h <= 1280 * 704,
                    "世界片段参数错误"
                );
                format!("本轮可用 world_move 继续移动，world_id={handle}。")
            } else {
                ensure!(
                    (124..=345).contains(&frames) && frames % 17 == 5,
                    "视频帧数错误"
                );
                String::new()
            };
            ensure!(
                &data[4..8] == b"ftyp"
                    && info["mimeType"] == mime
                    && info["fps"] == 24
                    && (64..=4096).contains(&w)
                    && (64..=4096).contains(&h)
                    && w % 32 == 0
                    && h % 32 == 0
                    && w * h <= 1344 * 768,
                "视频格式或参数错误"
            );
            meta["frames"] = json!(frames);
            meta["fps"] = json!(24);
            format!(
                "MP4 已作为聊天附件交付。video_id={id}, {w}×{h}, {frames} frames, 24 fps, seed={seed}。{context}无需使用 Bash 或 Read。"
            )
        } else {
            ensure!(
                data.starts_with(b"\x89PNG\r\n\x1a\n")
                    && w == u32::from_be_bytes(data[16..20].try_into()?) as u64
                    && h == u32::from_be_bytes(data[20..24].try_into()?) as u64,
                "图片尺寸不符"
            );
            format!(
                "PNG 已作为聊天附件交付。image_id={id}, {w}×{h}, seed={seed}。继续编辑或制作视频时请使用此 ID。无需使用 Bash 或 Read。"
            )
        };
        Ok((result, meta))
    }
}
