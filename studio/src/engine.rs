use crate::{
    model::Model,
    projects::{self, Project, Projects},
    worker::{self, Permission},
};
use anyhow::{Context, Result, bail, ensure};
use fastagent::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
fn id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{prefix}-{}-{}-{}",
        stamp(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() < 90 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn read(p: impl AsRef<Path>) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
fn cut(s: &str, size: usize) -> String {
    if s.len() <= size {
        return s.into();
    }
    format!(
        "{}…{}",
        &s[..s.floor_char_boundary(size / 2)],
        &s[s.ceil_char_boundary(s.len() - size / 2)..]
    )
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Change {
    pub run: String,
    pub base: String,
    pub hash: String,
    pub files: Vec<String>,
    pub plus: usize,
    pub minus: usize,
}
impl Change {
    fn load(run: &str, base: &str, hash: &str) -> Result<Option<Self>> {
        let mut c = Self {
            run: run.into(),
            base: base.into(),
            hash: hash.into(),
            files: vec![],
            plus: 0,
            minus: 0,
        };
        let data = c.bytes()?;
        if data.is_empty() {
            return Ok(None);
        }
        for line in String::from_utf8_lossy(&data).lines() {
            if let Some(path) = line.strip_prefix("diff --git ") {
                c.files
                    .push(path.split_once(" b/").map_or(path, |(_, s)| s).to_owned());
            } else if line.starts_with('+') && !line.starts_with("+++ ") {
                c.plus += 1
            } else if line.starts_with('-') && !line.starts_with("--- ") {
                c.minus += 1
            }
        }
        Ok(Some(c))
    }
    pub fn path(&self) -> Result<PathBuf> {
        ensure!(valid(&self.run), "invalid run");
        Ok(Path::new("runs").join(&self.run).join("change.patch"))
    }
    pub fn bytes(&self) -> Result<Vec<u8>> {
        worker::verified(&self.path()?, &self.hash)
    }
    pub fn label(&self) -> String {
        format!(
            "{} 个文件  +{} −{}",
            self.files.len(),
            self.plus,
            self.minus
        )
    }
}
#[derive(Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    #[serde(default = "projects::legacy")]
    pub project: String,
    pub title: String,
    #[serde(default)]
    pub archived: bool,
    pub updated: u128,
    pub items: Vec<Value>,
    pub effort: String,
    #[serde(default)]
    pub permission: Permission,
    #[serde(default)]
    pub web_mode: crate::search::Mode,
    pub pending: Option<Change>,
    pub undo: Option<Change>,
    pub last_run: Option<String>,
    pub tokens: u64,
    pub context: u64,
}
impl Thread {
    fn new() -> Self {
        Self {
            id: id("chat"),
            project: projects::legacy(),
            title: String::new(),
            archived: false,
            updated: stamp(),
            items: vec![],
            effort: "low".into(),
            permission: Permission::default(),
            web_mode: crate::search::Mode::default(),
            pending: None,
            undo: None,
            last_run: None,
            tokens: 0,
            context: 0,
        }
    }
    pub fn push(&mut self, kind: &str, text: &str) {
        self.items.push(json!({"kind":kind,"text":text}));
    }
    fn last_speed(&self) -> Value {
        // A new user message or a failed worker invalidates the previous turn's sample.
        self.items
            .iter()
            .rev()
            .find(|v| matches!(v["kind"].as_str(), Some("result" | "user" | "error")))
            .and_then(|v| v.get("speed"))
            .filter(|m| m["streaming"] != true)
            .cloned()
            .unwrap_or_default()
    }
    fn persist(&self) -> Result<()> {
        store::atomic(
            Path::new("sessions"),
            &format!("{}.json", self.id),
            &serde_json::to_vec(self)?,
        )
    }
    fn save(&mut self) -> Result<()> {
        self.updated = stamp();
        self.persist()?;
        store::atomic(Path::new("sessions"), "active", self.id.as_bytes())
    }
    fn load(s: &str) -> Result<Self> {
        ensure!(valid(s), "无效会话编号");
        let t: Self = serde_json::from_slice(&fs::read(format!("sessions/{s}.json"))?)?;
        ensure!(t.id == s, "invalid thread");
        Ok(t)
    }
    fn import() -> Result<Self> {
        let mut t = Thread::new();
        let Ok(name) = fs::read_to_string("runs/current") else {
            return Ok(t);
        };
        let name = name.trim();
        ensure!(valid(name), "invalid old session");
        let folder = Path::new("runs").join(name);
        let end = read(folder.join("summary.json"))?;
        let r = store::replay(&folder)?;
        let task = fs::read_to_string(folder.join(format!("intent-{}", r.task)))?;
        ensure!(store::hash(task.as_bytes()) == r.task, "会话记录不一致");
        t.title = cut(&task, 85);
        t.push("user", &task);
        t.push("assistant", &fs::read_to_string(folder.join("answer.md"))?);
        t.last_run = Some(name.into());
        t.pending = Change::load(
            name,
            end["base"].as_str().context("base")?,
            end["patch_sha256"].as_str().context("patch")?,
        )?;
        t.tokens = end["usage"]["output"].as_u64().unwrap_or(0);
        Ok(t)
    }
    fn history(&self) -> Vec<Value> {
        // Keep recent complete dialogue pairs. Never include hidden model text, tool output or diffs.
        let mut pairs = vec![];
        let mut user = String::new();
        for r in &self.items {
            let text = r["text"].as_str().unwrap_or("");
            match r["kind"].as_str().unwrap_or("") {
                // Browser pages and their potentially untrusted summaries stay out of coding turns.
                "user" if text.split_whitespace().next() == Some("/browser") => user.clear(),
                "tool" if r["name"] == "Browser" => user.clear(),
                "user" => user = text.to_owned(),
                "steer" if !user.is_empty() => {
                    user.push('\n');
                    user.push_str(text);
                }
                "assistant" if !user.is_empty() && !text.is_empty() => {
                    pairs.push((cut(&user, 4500), cut(text, 6500)));
                    user.clear();
                }
                _ => {}
            }
        }
        let mut count = 0;
        let mut recent = pairs
            .into_iter()
            .rev()
            .take(20)
            .take_while(|(a, b)| {
                count += a.len() + b.len();
                count <= 32000
            })
            .collect::<Vec<_>>();
        recent.reverse();
        recent
            .into_iter()
            .flat_map(|(a, b)| {
                [
                    json!({"role":"user","content":a}),
                    json!({"role":"assistant","content":b}),
                ]
            })
            .collect()
    }
}
#[test]
fn browser_turns_stay_out_of_follow_up_context() {
    let mut chat = Thread::new();
    chat.push("user", "local");
    chat.push("assistant", "local answer");
    chat.push("user", "inspect this page");
    chat.items.push(json!({"kind":"tool","name":"Browser"}));
    chat.push("assistant", "page answer");
    chat.push("user", "/browser demo");
    chat.push("assistant", "demo answer");
    let history = chat.history();
    assert_eq!(history.len(), 2);
    assert!(!json!(history).to_string().contains("page"));
}
pub fn threads() -> Result<Vec<Value>> {
    Ok(thread_index()?
        .into_iter()
        .filter(|v| v["archived"] != true)
        .collect())
}
pub fn thread_index() -> Result<Vec<Value>> {
    let mut out = vec![];
    for f in fs::read_dir("sessions")? {
        let f = f?.path();
        if f.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(t) = read(f)
            && t["title"].as_str().is_some_and(|s| !s.is_empty())
        {
            out.push(json!({"id":t["id"],"project":t["project"].as_str().unwrap_or("work"),"title":t["title"],"updated":t["updated"],"pending":!t["pending"].is_null(),"tokens":t["tokens"],"archived":t["archived"] == true}));
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(v["updated"].as_u64()));
    Ok(out)
}
struct Turn {
    browser: bool,
    _repo: TempDir,
    _input: TempDir,
    child: Child,
    rx: Receiver<Value>,
    run: String,
    base: String,
    summary: Option<Value>,
    start: Instant,
    steer: Option<String>,
    sent: bool,
    ended: bool,
}
impl Drop for Turn {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub struct Engine {
    pub chat: Thread,
    pub projects: Projects,
    pub model: Model,
    turn: Option<Turn>,
    pub text: String,
    pub draft: Option<Value>,
    pub speed: Value,
    pub activity: String,
    pub turn_tokens: u64,
    pub queue: Option<String>,
    pub events: Vec<Value>,
    pub seq: u64,
    pub step: u64,
    pub last_error: String,
}
impl Engine {
    pub fn open() -> Result<Self> {
        for dir in ["sessions", "runs", "work", "projects"] {
            fs::create_dir_all(dir)?;
        }
        let projects = Projects::load()?;
        let mut chat = match fs::read_to_string("sessions/active") {
            Ok(s) => Thread::load(s.trim())?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut old = Thread::import()?;
                if !old.items.is_empty() {
                    old.save()?;
                }
                old
            }
            Err(error) => return Err(error.into()),
        };
        if chat.archived {
            chat = Thread {
                project: chat.project,
                ..Thread::new()
            };
            chat.save()?;
        }
        projects.find(&chat.project)?;
        // A worker is tied to the owning process. Never restart actions on reconnect.
        if chat.items.last().is_some_and(|it| it["kind"] == "user") {
            chat.push(
                "notice",
                "上一次连接在执行期间断开。已保留任务和之前的补丁，按 ↑ 可重新发送。",
            );
            chat.save()?;
        }
        Ok(Self {
            speed: chat.last_speed(),
            model: Model::load()?,
            projects,
            chat,
            turn: None,
            text: String::new(),
            draft: None,
            activity: String::new(),
            turn_tokens: 0,
            queue: None,
            events: vec![],
            seq: 0,
            step: 0,
            last_error: String::new(),
        })
    }
    pub fn busy(&self) -> bool {
        self.turn.is_some()
    }
    pub fn active_run(&self) -> Option<&str> {
        self.turn.as_ref().map(|t| t.run.as_str())
    }
    pub fn steering(&self) -> Option<&str> {
        self.turn.as_ref()?.steer.as_deref()
    }
    pub fn seconds(&self) -> u64 {
        self.turn
            .as_ref()
            .map_or(0, |t| t.start.elapsed().as_secs())
    }
    fn notify(&mut self, mut event: Value) {
        self.seq += 1;
        event["seq"] = json!(self.seq);
        event["thread"] = json!(self.chat.id);
        event["v"] = json!(1);
        self.events.push(event);
    }
    pub fn project(&self) -> &Project {
        self.projects
            .find(&self.chat.project)
            .expect("active project is registered")
    }
    fn directory(&self) -> Result<&Path> {
        self.projects.directory(&self.chat.project)
    }
    pub fn status(&self) -> Value {
        json!({"thread":self.chat,"model":self.model.name,"connection":self.model.public(),"busy":self.busy(),"activity":self.activity,"draft":self.draft,"speed":self.speed,"elapsed":self.seconds(),"step":self.step,
            "text":self.text,"output":self.turn_tokens,"queued":self.queue,"steering":self.steering(),"seq":self.seq,"workspace":self.project().path,"project":self.project(),"projects":self.projects.entries,
            "web_delay":crate::search::delay()})
    }
    fn idle(&self) -> Result<()> {
        ensure!(!self.busy(), "请先按 Esc 中断当前任务，或等待它完成。");
        Ok(())
    }
    fn start(&mut self, text: &str, web_search: crate::search::Mode) -> Result<()> {
        self.idle()?;
        ensure!(
            !self.model.name.is_empty(),
            "请先打开「模型配置」，或在终端输入 /model 模型ID 服务地址"
        );
        ensure!(
            !text.trim().is_empty() && text.len() <= 64000,
            "请输入不超过 64000 字节的任务"
        );
        let permission = self.chat.permission;
        ensure!(
            permission != Permission::Auto || self.chat.pending.is_none(),
            "请先审阅已有改动"
        );
        let target = crate::browser::target(text)?;
        let browser = target.is_some();
        let input = tempfile::tempdir_in("/dev/shm")?;
        let (repo, mut base) = worker::snapshot(if browser {
            input.path()
        } else {
            self.directory()?
        })?;
        let patch = if browser {
            vec![]
        } else if let Some(c) = &self.chat.pending {
            ensure!(
                c.base == base,
                "工作区文件已变化。旧补丁已保留，输入 /new 从最新文件开始。"
            );
            c.bytes()?
        } else {
            vec![]
        };
        let seed = input.path().join("seed.patch");
        fs::write(&seed, &patch)?;
        if permission == Permission::Read && !patch.is_empty() {
            base = worker::with_pending(repo.path(), &seed)?;
            fs::write(&seed, [])?;
        }
        let run = id("turn");
        let history = if browser { vec![] } else { self.chat.history() };
        let images: Vec<_> = self
            .chat
            .items
            .iter()
            .rev()
            .filter_map(|v| v.get("download"))
            .filter(|v| v["mime"] == "image/png")
            .take(4)
            .collect();
        let web_search = if target.as_ref().and_then(|u| u.host_str()) == Some("fast-agent.test") {
            crate::search::Mode::Off
        } else {
            web_search
        };
        let request = json!({"repo":repo.path(),"out":format!("runs/{run}"),"base":base,"permission":permission,
            "model":self.model.name,"base_url":self.model.base,"profile":self.model.profile(),
            "context":std::env::var("FASTAGENT_HUB_CONTEXT").ok().and_then(|n| n.parse::<u64>().ok()),
            "images":images,"history":history,"effort":self.chat.effort,"text":text,"id":self.chat.id,"web_search":web_search});
        let path = input.path().join("input.json");
        fs::write(&path, serde_json::to_vec(&request)?)?;
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("--worker")
            .arg(path)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_some() {
            cmd.env("FASTAGENT_HUB_WORKER", "1");
        }
        if !browser && permission != Permission::Read {
            for key in ["FASTPLUGIN_CLI", "FASTPLUGIN_CONFIG", "FASTPLUGIN_NODE"] {
                if let Some(value) = std::env::var_os(key) {
                    cmd.env(key, value);
                }
            }
        }
        self.model.authorize(&mut cmd);
        worker::bind_lifetime(&mut cmd);
        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::sync_channel(1024);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str(&line)
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        self.turn = Some(Turn {
            _repo: repo,
            browser,
            _input: input,
            child,
            rx,
            run: run.clone(),
            base,
            summary: None,
            start: Instant::now(),
            steer: None,
            sent: false,
            ended: false,
        });
        self.text.clear();
        self.activity = "准备工作区".into();
        self.speed = Value::Null;
        self.step = 0;
        self.turn_tokens = 0;
        self.last_error.clear();
        if self.chat.title.is_empty()
            || (self.chat.title == "未命名会话" && self.chat.items.is_empty())
        {
            self.chat.title = cut(text.lines().next().unwrap_or(text), 95);
        }
        self.chat.push("user", text);
        self.chat.save()?;
        self.notify(json!({"event":"started","text":text,"run":run,"permission":permission,"web_search":web_search}));
        Ok(())
    }

    fn flush_text(&mut self, final_answer: bool) {
        let text = std::mem::take(&mut self.text);
        if !text.trim().is_empty() {
            self.chat
                .push(if final_answer { "assistant" } else { "note" }, text.trim());
        }
    }
    fn on_frame(&mut self, v: Value) {
        match v["event"].as_str().unwrap_or("") {
            "speed" => self.speed = v["speed"].clone(),
            "tool_preview" => {
                self.draft = Some(v["draft"].clone());
                self.activity = match v["draft"]["name"].as_str() {
                    Some("Write") => "正在编写文件",
                    Some("Edit") => "正在准备修改",
                    Some("Bash") => "正在准备命令",
                    Some("Search") => "正在准备搜索",
                    Some("Read") => "正在准备读取",
                    Some("UpdatePlan") => "正在整理计划",
                    Some("WebSearch") => "正在联网搜索",
                    Some("Browser") => "正在操作浏览器",
                    Some("image_generate") => "正在准备生成图片",
                    Some("image_edit") => "正在准备编辑图片",
                    Some("video_generate") => "正在准备生成视频",
                    Some("video_animate") => "正在准备图生视频",
                    Some("world_create") => "正在创建漫游场景",
                    Some("world_move") => "正在生成下一段漫游",
                    _ => "正在准备工具",
                }
                .into();
            }
            "delta" => {
                self.draft = None;
                self.text.push_str(v["text"].as_str().unwrap_or(""));
                self.activity = "正在回答".into();
            }
            "model_start" => {
                self.draft = None;
                self.flush_text(false);
                self.activity = "思考中".into();
                self.step += 1;
            }
            "usage" => {
                self.turn_tokens = v["used"]["output"].as_u64().unwrap_or(0);
                self.chat.context = v["context"].as_u64().unwrap_or(0);
            }
            "tool_start" => {
                self.draft = None;
                self.flush_text(false);
                let name = v["name"].as_str().unwrap_or("");
                self.activity = format!("执行 {name}");
                self.chat
                    .items
                    .push(json!({"kind":"tool","name":name,"label":v["label"],"plan":v["plan"],"lines":v["lines"]}));
            }
            "tool_end" => {
                if let Some(item) = self.chat.items.last_mut()
                    && item["kind"] == "tool"
                {
                    for k in ["ok", "ms", "preview", "exit", "download"] {
                        item[k] = v[k].clone()
                    }
                }
            }
            "media_progress" => {
                if let Some(pct) = v["progress"].as_u64() {
                    let media = if v["video"] == true {
                        "视频"
                    } else {
                        "图片"
                    };
                    self.activity = format!("{media}处理 · {}%", pct.min(100));
                }
            }
            "web_offline" | "browser_fallback" | "plugin_offline" => self.chat.push(
                "notice",
                v["text"]
                    .as_str()
                    .unwrap_or("联网搜索暂不可用，已切换至离线处理。"),
            ),
            "steered" => {
                self.text.clear();
                let t = self.turn.as_mut().unwrap();
                t.sent = false;
                if let Some(text) = t.steer.take() {
                    self.chat.push("steer", &text);
                }
            }
            "review" => self.activity = "复核改动".into(),
            "summary" => self.turn.as_mut().unwrap().summary = Some(v.clone()),
            "error" => self.last_error = v["message"].as_str().unwrap_or("执行失败").to_string(),
            _ => {}
        }
        self.notify(v)
    }
    pub fn tick(&mut self) -> Result<()> {
        if let Some(t) = &mut self.turn
            && !t.sent
            && let Some(msg) = &t.steer
        {
            let dir = Path::new("runs").join(&t.run);
            if dir.join("writer.lock").is_file() && !dir.join("summary.json").exists() {
                // An instruction can arrive before the worker creates its journal.
                // If it races completion, deliver it once as the follow-up instead.
                let result = store::send(&dir, "steer", msg);
                if result.is_ok() {
                    t.sent = true;
                } else if !dir.join("summary.json").exists() {
                    result?;
                }
            }
        }
        for _ in 0..1500 {
            let Some(t) = &mut self.turn else {
                return Ok(());
            };
            match t.rx.try_recv() {
                Ok(v) => self.on_frame(v),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    t.ended = true;
                    break;
                }
            }
        }
        let Some(t) = &mut self.turn else {
            return Ok(());
        };
        if !t.ended || t.child.try_wait()?.is_none() {
            return Ok(());
        }
        let mut t = self.turn.take().unwrap();
        self.draft = None;
        self.activity.clear();
        self.chat.tokens += self.turn_tokens;
        self.turn_tokens = 0;
        let Some(s) = t.summary.take() else {
            self.speed = Value::Null;
            self.flush_text(false);
            if self.last_error.is_empty() {
                self.last_error = "工作进程意外退出".into();
            }
            self.chat.push("error", &self.last_error);
            self.chat.save()?;
            self.notify(json!({"event":"finished","stop":"error","message":self.last_error,"pending":self.chat.pending}));
            return Ok(());
        };
        self.text = s["answer"].as_str().unwrap_or("").to_owned();
        self.flush_text(true);
        let permission = if t.browser {
            Permission::Read
        } else {
            self.chat.permission
        };
        if permission != Permission::Read {
            self.chat.pending = Change::load(
                &t.run,
                &t.base,
                s["patch_hash"].as_str().context("missing patch digest")?,
            )?;
        }
        self.chat.last_run = Some(t.run.clone());
        let changes = self
            .chat
            .pending
            .as_ref()
            .filter(|_| permission != Permission::Read)
            .map(|p| p.label());
        self.chat.items.push(json!({"kind":"result","permission":permission,"speed":self.speed,"stop":s["stop"],"used":s["used"],"ms":s["elapsed_ms"],"verification":s["verification"],"tools":s["tools"],"changes":changes}));
        if permission == Permission::Auto && self.chat.pending.is_some() {
            // Save a recoverable patch before writing. A restart cannot replay it automatically.
            self.chat.permission = Permission::Review;
            self.chat.save()?;
            if s["stop"] == "done" && s["delivery"] == "reported" && s["verification"] != "failing"
            {
                match self.write_change(false) {
                    Ok(()) => self.chat.permission = Permission::Auto,
                    Err(err) => self
                        .chat
                        .push("error", &format!("自动写入未完成，已切回审阅。{err:#}")),
                }
            } else {
                self.chat.push(
                    "notice",
                    "任务未正常完成或检查失败，改动已保留，已切回审阅。",
                );
            }
        }
        self.chat.save()?;
        self.notify(
            json!({"event":"finished","stop":s["stop"],"pending":self.chat.pending,"run":t.run}),
        );
        if let Some(unread) = t.steer.take() {
            self.queue = Some(match self.queue.take() {
                Some(q) => format!("{unread}\n{q}"),
                None => unread,
            })
        }
        if s["stop"] == "done"
            && let Some(next) = self.queue.take()
        {
            self.start(&next, self.chat.web_mode)?;
        }
        Ok(())
    }
    pub fn interrupt(&mut self) -> Result<()> {
        let Some(t) = self.turn.take() else {
            bail!("当前没有运行中的任务")
        };
        drop(t);
        self.draft = None;
        if let Some(v) = self.chat.items.last_mut()
            && v["kind"] == "tool"
            && v["ok"].is_null()
        {
            v["ok"] = json!(false);
            v["preview"] = json!("已中断");
        }
        self.queue = None;
        self.activity.clear();
        self.flush_text(false);
        self.chat.tokens += self.turn_tokens;
        self.turn_tokens = 0;
        self.chat
            .push("notice", "已中断，本轮临时修改已丢弃。此前的补丁仍保留。");
        self.chat.save()?;
        self.notify(json!({"event":"finished","stop":"interrupted","pending":self.chat.pending}));
        Ok(())
    }
    pub fn diff(&self) -> Result<String> {
        let c = self.chat.pending.as_ref().context("没有待应用的改动")?;
        Ok(String::from_utf8_lossy(&c.bytes()?).into_owned())
    }
    fn write_change(&mut self, reverse: bool) -> Result<()> {
        self.idle()?;
        ensure!(
            self.chat.permission != Permission::Read,
            "只读模式不能应用或撤销改动"
        );
        ensure!(
            !reverse || self.chat.pending.is_none(),
            "当前有未应用的补丁，不能撤销"
        );
        let mut c = if reverse {
            self.chat.undo.clone()
        } else {
            self.chat.pending.clone()
        }
        .context("没有对应的补丁")?;
        c.bytes()?;
        worker::apply(self.directory()?, &c.path()?, &c.base, reverse)?;
        let label = c.label();
        c.base = worker::snapshot(self.directory()?)?.1;
        if reverse {
            self.chat.undo = None;
            self.chat.permission = Permission::Review;
            self.chat.pending = Some(c);
            self.chat
                .push("notice", &format!("已撤销 {label}，可重新审阅。"));
        } else {
            self.chat.pending = None;
            self.chat.undo = Some(c);
            self.chat
                .push("notice", &format!("已写入项目目录 · {label}"));
        }
        self.notify(json!({"event":"workspace","undo":reverse,"pending":self.chat.pending}));
        Ok(())
    }
    fn open_chat(&mut self, mut chat: Thread) -> Result<()> {
        self.projects.find(&chat.project)?;
        ensure!(!chat.archived, "会话已归档，请先恢复");
        chat.save()?;
        self.speed = chat.last_speed();
        self.chat = chat;
        self.queue = None;
        self.step = 0;
        self.last_error.clear();
        self.notify(json!({"event":"opened","title":self.chat.title}));
        Ok(())
    }
    pub fn request(&mut self, method: &str, p: &Value) -> Result<Value> {
        let text = p["text"].as_str().unwrap_or("").trim();
        match method {
            "state" => return Ok(self.status()),
            "download" => {
                let meta = self
                    .chat
                    .items
                    .iter()
                    .filter_map(|v| v.get("download"))
                    .find(|m| m.is_object() && m["run"] == p["source"] && m["leaf"] == p["leaf"])
                    .context("当前会话没有该附件")?;
                return crate::browser::file_data(meta);
            }
            "projects" => return Ok(json!(self.projects.entries)),
            "folders" => return self.projects.browse(p["path"].as_str().unwrap_or("")),
            "project" => {
                self.idle()?;
                let project = if let Some(key) = p["id"].as_str().filter(|s| !s.is_empty()) {
                    self.projects.directory(key)?;
                    key.to_string()
                } else {
                    self.projects.register(
                        p["path"].as_str().unwrap_or(text),
                        p["create"] == true,
                        id("project"),
                    )?
                };
                let mut blank = Thread::new();
                blank.project = project;
                blank.effort = self.chat.effort.clone();
                self.open_chat(blank)?;
            }
            "threads" => return Ok(Value::Array(threads()?)),
            "archived" => {
                return Ok(Value::Array(
                    thread_index()?
                        .into_iter()
                        .filter(|t| t["archived"] == true)
                        .collect(),
                ));
            }
            "archive" | "restore" => {
                let id = p["id"].as_str().context("请选择会话")?;
                let active = id == self.chat.id;
                if active {
                    self.idle()?;
                }
                let mut target = Thread::load(id)?;
                ensure!(!target.title.is_empty(), "空白会话无需归档");
                ensure!(
                    target.archived != (method == "archive"),
                    "会话状态已变化，请刷新后重试"
                );
                target.archived = method == "archive";
                // An inactive thread must never replace the current selection or
                // have its original update time, pending patch or undo record reset.
                target.persist()?;
                if active {
                    let mut blank = Thread::new();
                    blank.project = self.chat.project.clone();
                    blank.effort = self.chat.effort.clone();
                    self.open_chat(blank)?;
                }
                self.notify(json!({"event":"indexed","id":id,"archived":target.archived}));
            }
            "model" => return Ok(self.model.public()),
            "configure" => {
                self.idle()?;
                let mut model = self.model.proposed(p)?;
                model.revision = id("model");
                model.save()?;
                self.model = model;
                self.notify(json!({"event":"configured","model":self.model.name}));
                return Ok(self.model.public());
            }
            "rename" => {
                self.idle()?;
                ensure!(
                    !text.is_empty()
                        && text.chars().count() <= 100
                        && !text.contains(char::is_control),
                    "标题长度应为 1 至 100 个字符"
                );
                self.chat.title = text.into();
                self.chat.save()?;
                self.notify(json!({"event":"renamed","title":text}));
            }
            "new" | "resume" => {
                self.idle()?;
                let mut chat = if method == "new" {
                    Thread::new()
                } else {
                    Thread::load(p["id"].as_str().context("请输入会话编号")?)?
                };
                if method == "new" {
                    chat.project = p["project"]
                        .as_str()
                        .unwrap_or(&self.chat.project)
                        .to_owned();
                    self.projects.directory(&chat.project)?;
                    chat.effort = self.chat.effort.clone();
                    ensure!(
                        text.chars().count() <= 100 && !text.contains(char::is_control),
                        "标题最多 100 个字符"
                    );
                    chat.title = text.into();
                }
                self.open_chat(chat)?;
            }
            "web_mode" => {
                self.idle()?;
                let mode = crate::search::Mode::parse(&p["text"])?;
                self.chat.web_mode = mode;
                self.chat.save()?;
                self.notify(json!({"event":"web_mode","value":mode}));
            }
            "send" => self.start(text, self.chat.web_mode.for_turn(p)?)?,
            "steer" | "queue" => {
                ensure!(
                    !text.starts_with("/browser"),
                    "请等待当前任务结束后再开始浏览器任务"
                );
                ensure!(
                    !text.is_empty() && text.len() <= 32000,
                    "补充消息不能为空或超过 32000 字节"
                );
                let Some(t) = &mut self.turn else {
                    bail!("请直接发送新消息")
                };
                if method == "queue" {
                    ensure!(self.queue.is_none(), "已有待发送消息");
                    self.queue = Some(text.to_owned());
                } else {
                    ensure!(t.steer.is_none(), "上一条指令尚未接收，可按 Tab 排队");
                    t.steer = Some(text.to_owned());
                }
                self.notify(json!({"event":method,"text":text}));
            }
            "unqueue" => {
                let q = self.queue.take();
                self.notify(json!({"event":"unqueue"}));
                return Ok(json!(q));
            }
            "interrupt" => self.interrupt()?,
            "diff" if p["undo"] == true => {
                let applied = self.chat.undo.as_ref().context("没有可撤销的补丁")?;
                return Ok(
                    json!({"patch":String::from_utf8_lossy(&applied.bytes()?),"change":applied,"undo":true}),
                );
            }
            "diff" => return Ok(json!({"patch":self.diff()?,"change":self.chat.pending})),
            "apply" | "undo" => {
                let reverse = method == "undo";
                let change = if reverse {
                    &self.chat.undo
                } else {
                    &self.chat.pending
                }
                .as_ref()
                .context("没有对应的补丁")?;
                ensure!(
                    p["confirm"] == true && p["hash"] == change.hash,
                    "请先检查对应的 diff 并确认"
                );
                self.write_change(reverse)?;
                self.chat.save()?;
            }
            "permissions" => {
                self.idle()?;
                let mode = Permission::parse(&p["text"], p["confirm"] == true)?;
                ensure!(
                    mode != Permission::Auto || self.chat.pending.is_none(),
                    "有待审阅的改动，请先审阅并应用，或在新任务中启用自动写入"
                );
                self.chat.permission = mode;
                self.chat.save()?;
                self.notify(json!({"event":"permissions","value":mode}));
            }
            "effort" => {
                self.idle()?;
                ensure!(
                    matches!(text, "low" | "high" | "max" | "adaptive" | "off"),
                    "可选 low / high / max / adaptive / off"
                );
                self.chat.effort = text.to_owned();
                self.chat.save()?;
                self.notify(json!({"event":"effort","value":text}));
            }
            "files" => return Ok(json!(worker::files(self.directory()?)?)),
            _ => bail!("未知操作 {method}"),
        }
        Ok(json!({"seq":self.seq,"thread":self.chat.id}))
    }
}
