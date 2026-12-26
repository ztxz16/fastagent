use crate::edit::{Editor, clip, plain, width, wrap};
use anyhow::{Context, Result, bail, ensure};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M},
    execute, queue,
    style::{
        Attribute, Color as C, Print, ResetColor, SetAttribute, SetBackgroundColor,
        SetForegroundColor,
    },
    terminal as term,
};
use fastagent_studio::engine::{Engine, threads};
use fastagent_studio::worker::Permission;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

const MUTED: C = C::AnsiValue(246);
const BRIGHT: C = C::AnsiValue(117);
const GREEN: C = C::AnsiValue(114);
const WARN: C = C::AnsiValue(221);
const RED: C = C::AnsiValue(210);
const PANEL: C = C::AnsiValue(236);
const INK: C = C::AnsiValue(254);
const COMMANDS: &[(&str, &str)] = &[
    ("/new", "新建会话，保留当前记录"),
    ("/project", "打开已有文件夹，后接目录路径"),
    ("/mkdir", "新建项目，后接文件夹名称或路径"),
    ("/projects", "查看已打开项目和目录"),
    ("/resume", "搜索并继续历史会话"),
    ("/archive", "归档当前会话"),
    ("/archived", "列出已归档会话"),
    ("/restore", "恢复会话，后接编号"),
    ("/model", "查看模型，或输入模型 ID 和可选的服务地址"),
    ("/web", "联网模式 · 不联网、自动联网、每轮搜索"),
    ("/search", "直接搜索公开关键词，不调用模型"),
    (
        "/browser",
        "在隔离浏览器里操作指定的 HTTPS 网站 · /browser demo",
    ),
    ("/diff", "审阅并应用待写入的改动"),
    ("/undo", "撤销本会话最近一次写入"),
    ("/effort", "切换思考强度"),
    ("/permissions", "选择只读、审阅后写入或自动写入"),
    ("/status", "查看模型、用量和工作区"),
    ("/help", "快捷键与工作方式"),
    ("/apply", "查看补丁，确认后写入"),
    ("/last", "查看上次回答"),
    ("/id", "当前会话编号"),
    ("/stop", "中断本轮"),
    ("/unqueue", "取回排队中的消息"),
    ("/exit", "保存并退出"),
];
const HELP: &str = "输入任务，按 Enter 发送。只要继续输入，就会沿用当前会话和待审阅的改动。\n\n  /            打开命令菜单，方向键选择，Tab 补全\n  @            引用工作区文件名\n  Alt Enter    换行，也可以按 Ctrl J 或粘贴多行文本\n  ↑ ↓          在多行间移动，或翻阅输入历史\n  Ctrl A / E   行首 / 行尾      Ctrl W / U   删词 / 删到行首\n  PgUp / PgDn  翻页            End          回到最新\n  Ctrl O       展开或收起工具结果\n  Ctrl D       查看待应用的改动，按 y 确认写入\n  Ctrl R       打开会话列表，输入关键字筛选\n\n进行中\n  Enter        补充本轮指令，错过最后一步时自动跟进\n  Tab          下一轮发送      /unqueue     取回队列\n  Esc          中断本轮，保留上一轮改动\n\n/permissions 可切换只读、审阅后写入和自动写入。\n按 Esc 返回，输入 /exit 退出。";

#[derive(Clone, PartialEq)]
struct Row {
    fg: C,
    bg: C,
    bold: bool,
    s: String,
}
fn row(fg: C, s: impl Into<String>) -> Row {
    Row {
        fg,
        s: s.into(),
        bg: C::Reset,
        bold: false,
    }
}
impl Row {
    fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    fn bg(mut self) -> Self {
        self.bg = PANEL;
        self.fg = INK;
        self
    }
}
fn txt<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn num(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or(0)
}
fn tokens(n: u64) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.)
    } else {
        n.to_string()
    }
}
fn pair(a: &str, b: &str, w: usize) -> String {
    if width(a) + width(b) + 2 > w {
        return clip(a, w);
    }
    format!("{}{}{}", a, " ".repeat(w - width(a) - width(b)), b)
}
fn prose(out: &mut Vec<Row>, text: &str, w: usize, user: bool) {
    let text = plain(text);
    let mut code = false;
    for (idx, line) in text.split('\n').enumerate() {
        let fence = line.trim_start().starts_with("```");
        let head = !code && line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
        let line = if !user && head {
            line.trim_start_matches('#').trim()
        } else if !user && fence {
            line.trim_start().trim_start_matches('`').trim()
        } else {
            line
        };
        if !user && fence {
            code = !code;
            if line.is_empty() {
                continue;
            }
        }
        for (i, t) in wrap(line, w.saturating_sub(5)).iter().enumerate() {
            let prefix = if i + idx == 0 && user {
                " › "
            } else if user {
                "   "
            } else if code {
                "  │ "
            } else if i + idx == 0 {
                " • "
            } else {
                "   "
            };
            let mut r = row(if code { BRIGHT } else { C::Reset }, format!("{prefix}{t}"));
            if user {
                r = r.bg()
            } else if head {
                r = r.bold()
            }
            out.push(r)
        }
    }
}
fn collapsible(item: &Value) -> bool {
    item["kind"] == "tool"
        && item["ok"].is_boolean()
        && item["plan"].is_null()
        && !item["download"].is_object()
}

fn transcript(e: &Engine, w: usize, details: bool) -> Vec<Row> {
    let mut out = vec![];
    if e.chat.items.is_empty() {
        out.push(row(MUTED, ""));
        out.push(row(C::Reset, "  有什么想一起做的？").bold());
        out.push(row(MUTED, "  直接描述任务，或用 @ 引用项目文件。"));
        out.push(row(
            MUTED,
            format!(
                "  当前权限为{}。输入 /permissions 切换。",
                e.chat.permission.label()
            ),
        ));
        out.push(row(MUTED, ""));
        out.push(row(
            BRIGHT,
            "  试试  写一个命令行番茄钟，支持暂停，先运行测试。",
        ));
        out.push(row(MUTED, "        /resume  继续之前的会话"));
        return out;
    }
    let mut group = 0;
    let mut failures = 0;
    for (i, v) in e.chat.items.iter().enumerate() {
        if !details && collapsible(v) {
            group += 1;
            failures += usize::from(v["ok"] == false);
            if e.chat.items.get(i + 1).is_some_and(collapsible) {
                continue;
            }
            let count = std::mem::take(&mut group);
            let failed = std::mem::take(&mut failures);
            if count > 1 {
                let issue = if failed > 0 {
                    format!(" · {failed} 次出错")
                } else {
                    String::new()
                };
                out.push(row(
                    if failed > 0 { WARN } else { MUTED },
                    format!("  › {count} 次工具调用{issue}  ·  Ctrl O 展开"),
                ));
                continue;
            }
        }
        match txt(v, "kind") {
            "user" | "steer" => {
                out.push(row(MUTED, ""));
                prose(&mut out, txt(v, "text"), w, true);
                out.push(row(MUTED, ""))
            }
            "tool" => {
                let (icon, fg) = match v["ok"].as_bool() {
                    None => ("◌", WARN),
                    Some(true) => ("✓", GREEN),
                    Some(false) => ("×", RED),
                };
                let name = match txt(v, "name") {
                    "Bash" => "运行",
                    "Edit" => "编辑",
                    "Write" => "写入",
                    "Search" => "搜索",
                    "WebSearch" => "联网搜索",
                    "Browser" => "浏览器",
                    "image_generate" => "生成图片",
                    "image_edit" => "编辑图片",
                    "video_generate" => "生成视频",
                    "video_animate" => "图生视频",
                    "world_create" => "创建世界",
                    "world_move" => "移动视角",
                    "Read" => "读取",
                    "UpdatePlan" => "计划",
                    n => n,
                };
                let label = txt(v, "label");
                let suffix = if v["ms"].is_number() {
                    format!("{} ms ", num(v, "ms"))
                } else {
                    "".into()
                };
                let summary = if details {
                    label
                } else {
                    label.lines().next().unwrap_or("")
                };
                out.push(row(
                    fg,
                    pair(
                        &clip(&format!(" {icon} {name}  {summary}"), w.saturating_sub(11)),
                        &suffix,
                        w,
                    ),
                ));
                if v["download"].is_object() {
                    let file = &v["download"];
                    let path = format!("runs/{}/{}", txt(file, "run"), txt(file, "leaf"));
                    for part in wrap(&plain(&path), w.saturating_sub(6).max(1)) {
                        out.push(row(BRIGHT, format!("    {part}")));
                    }
                }
                if let Some(steps) = v["plan"].as_array() {
                    for step in steps {
                        let state = match txt(step, "status") {
                            "completed" => "✓",
                            "in_progress" => "›",
                            "blocked" => "×",
                            _ => "○",
                        };
                        out.push(row(MUTED, format!("    {state} {}", txt(step, "step"))));
                    }
                }
                if details || v["ok"] == false {
                    for l in wrap(plain(txt(v, "preview")).trim(), w - 7)
                        .into_iter()
                        .take(if details { 80 } else { 3 })
                    {
                        if !l.is_empty() {
                            out.push(row(MUTED, format!("   │ {l}")))
                        }
                    }
                }
            }
            "result" => {
                let check = match txt(v, "verification") {
                    "failing" => "  ·  检查未通过",
                    "targeted_checks_passed" => "  ·  检查通过",
                    _ => "",
                };
                let stop = txt(v, "stop");
                let changes = txt(v, "changes");
                let label = if changes.is_empty() {
                    String::new()
                } else {
                    format!("  ·  {changes}")
                };
                out.push(row(
                    if stop == "done" { MUTED } else { WARN },
                    format!(
                        "   {}{:.1}s  ·  {} 输出 tokens{check}{label}",
                        if stop == "done" {
                            String::new()
                        } else {
                            format!("停止 {stop}  ·  ")
                        },
                        num(v, "ms") as f64 / 1000.,
                        tokens(num(&v["used"], "output"))
                    ),
                ));
            }
            "error" | "notice" => {
                for line in wrap(&plain(txt(v, "text")), w - 5) {
                    out.push(row(
                        if v["kind"] == "error" { RED } else { WARN },
                        format!("   {line}"),
                    ));
                }
            }
            _ => {
                prose(&mut out, txt(v, "text"), w, false);
                out.push(row(MUTED, ""))
            }
        }
    }
    out
}
struct Page {
    title: String,
    raw: Vec<Row>,
    content: Vec<Row>,
    cols: usize,
    offset: usize,
    confirm: Option<(&'static str, String)>,
}
impl Page {
    fn reflow(&mut self, cols: usize) {
        if self.cols == cols {
            return;
        }
        self.cols = cols;
        self.content.clear();
        for r in &self.raw {
            for line in wrap(&r.s, cols.saturating_sub(4)) {
                self.content.push(row(r.fg, format!("  {line}")));
            }
        }
    }
}
enum Menu {
    Chat,
    Threads(Vec<Value>),
    Effort,
    Web,
    Permissions,
}
struct OptionItem {
    key: String,
    label: String,
    hint: String,
}
struct Ui {
    edit: Editor,
    menu: Menu,
    selection: usize,
    menu_hidden: bool,
    files: Option<Vec<String>>,
    page: Option<Page>,
    msg: String,
    detail: bool,
    scroll: usize,
    quit: bool,
    cols: usize,
    height: usize,
    start: Instant,
    previous: Vec<Row>,
    cache: Vec<Row>,
    cached: Option<(usize, usize, bool, String)>,
}
fn editor(e: &Engine) -> Editor {
    Editor::history(
        e.chat
            .items
            .iter()
            .filter(|v| matches!(txt(v, "kind"), "user" | "steer"))
            .map(|v| txt(v, "text").into())
            .collect(),
    )
}
impl Ui {
    fn new(e: &Engine) -> Self {
        Self {
            edit: editor(e),
            menu: Menu::Chat,
            selection: 0,
            menu_hidden: false,
            files: None,
            page: None,
            msg: String::new(),
            detail: false,
            scroll: 0,
            quit: false,
            cols: 80,
            height: 24,
            start: Instant::now(),
            previous: vec![],
            cache: vec![],
            cached: None,
        }
    }
    fn at(&self) -> Option<&str> {
        self.edit
            .before()
            .rsplit(char::is_whitespace)
            .next()?
            .strip_prefix('@')
    }
    fn options(&mut self, e: &mut Engine) -> Vec<OptionItem> {
        if self.menu_hidden {
            return vec![];
        }
        let s = self.edit.text.to_lowercase();
        let mut opts = vec![];
        let mut push = |k: &str, label: &str, hint: &str| {
            opts.push(OptionItem {
                key: k.into(),
                label: label.into(),
                hint: hint.into(),
            });
        };
        match &self.menu {
            Menu::Threads(list) => {
                for v in list {
                    let title = txt(v, "title");
                    if title.to_lowercase().contains(&s) {
                        push(
                            txt(v, "id"),
                            title,
                            if v["pending"] == true {
                                "有改动"
                            } else {
                                "会话"
                            },
                        )
                    }
                }
            }
            Menu::Effort => {
                for (k, label) in [
                    ("low", "快速"),
                    ("adaptive", "自动"),
                    ("high", "深入"),
                    ("max", "最高"),
                    ("off", "关闭"),
                ] {
                    if k.contains(&s) {
                        push(k, k, label)
                    }
                }
            }
            Menu::Web => {
                use fastagent_studio::search::Mode;
                for mode in [Mode::Off, Mode::Auto, Mode::Force] {
                    if mode.key().contains(&s) || mode.label().contains(&s) {
                        push(
                            mode.key(),
                            mode.label(),
                            if mode == e.chat.web_mode {
                                "当前"
                            } else {
                                mode.key()
                            },
                        )
                    }
                }
            }
            Menu::Permissions => {
                for mode in [Permission::Read, Permission::Review, Permission::Auto] {
                    if mode.key().contains(&s) || mode.label().contains(&s) {
                        push(
                            mode.key(),
                            mode.label(),
                            if mode == e.chat.permission {
                                "当前"
                            } else {
                                mode.key()
                            },
                        );
                    }
                }
            }
            Menu::Chat if s.starts_with('/') && !s.contains(char::is_whitespace) => {
                for (k, l) in COMMANDS {
                    if k.starts_with(&s) {
                        push(k, k, l)
                    }
                }
            }
            Menu::Chat if self.at().is_some() => {
                let q = self.at().unwrap().to_lowercase();
                if self.files.is_none() {
                    match e
                        .request("files", &Value::Null)
                        .and_then(|v| Ok(serde_json::from_value(v)?))
                    {
                        Ok(files) => self.files = Some(files),
                        Err(err) => {
                            self.msg = err.to_string();
                            self.files = Some(vec![])
                        }
                    }
                }
                for item in self
                    .files
                    .iter()
                    .flatten()
                    .chain(e.chat.pending.iter().flat_map(|c| &c.files))
                {
                    if item.to_lowercase().contains(&q) {
                        push(item, item, "文件")
                    }
                }
            }
            _ => {}
        }
        opts
    }

    fn info(&mut self, title: &str, s: &str) {
        let raw = plain(s).lines().map(|s| row(C::Reset, s)).collect();
        self.page = Some(Page {
            title: title.into(),
            raw,
            cols: 0,
            content: vec![],
            offset: 0,
            confirm: None,
        });
    }
    fn changes(&mut self, e: &Engine, undo: bool) -> Result<()> {
        ensure!(!e.busy(), "本轮结束后可审阅改动");
        ensure!(!undo || e.chat.pending.is_none(), "请先处理待应用的改动");
        let change = if undo { &e.chat.undo } else { &e.chat.pending }
            .as_ref()
            .context("没有对应的补丁")?;
        let data = change.bytes()?;
        let mut content = vec![];
        for line in String::from_utf8_lossy(&data).lines() {
            let color = if line.starts_with("diff --git") {
                BRIGHT
            } else if line.starts_with('+') {
                GREEN
            } else if line.starts_with('-') {
                RED
            } else if line.starts_with("@@") {
                WARN
            } else {
                MUTED
            };
            content.push(row(color, plain(line)));
        }
        let action = if undo {
            "撤销上次写入 · 以下是原补丁"
        } else {
            "审阅改动"
        };
        self.page = Some(Page {
            title: format!("{action}   {}", change.label()),
            raw: content,
            cols: 0,
            content: vec![],
            offset: 0,
            confirm: (e.chat.permission != Permission::Read)
                .then(|| (if undo { "undo" } else { "apply" }, change.hash.clone())),
        });
        Ok(())
    }
    fn permission(&mut self, e: &mut Engine, mode: &str) -> Result<()> {
        ensure!(!e.busy(), "请在本轮结束后切换权限");
        if mode == "auto" {
            ensure!(
                e.chat.pending.is_none(),
                "请先审阅已有改动，或在新任务中启用自动写入"
            );
            self.info("允许自动写入工作区？",&format!("本会话中，任务正常完成后可直接新增、修改或删除项目内的文件。只可撤销最近一次写入。重新打开此会话仍然生效。只对可信任务启用。\n\n{}",e.project().path.display()));
            self.page.as_mut().unwrap().confirm = Some(("permissions", mode.into()));
        } else {
            e.request("permissions", &json!({"text":mode}))?;
        }
        Ok(())
    }
    fn reset(&mut self) {
        self.menu = Menu::Chat;
        self.edit.clear();
        self.selection = 0;
        self.menu_hidden = false;
        self.scroll = 0;
        self.files = None;
    }
    fn submit(&mut self, e: &mut Engine, queue: bool) -> Result<()> {
        let input = self.edit.text.trim().to_owned();
        if input.is_empty() {
            return Ok(());
        }
        let (cmd, arg) = input
            .split_once(char::is_whitespace)
            .unwrap_or((&input, ""));
        let arg = arg.trim();
        match cmd{
            "/browser" if arg.is_empty()=>{self.reset();self.edit.set("/browser ".into());return Ok(())}
            "/browser"=>{ensure!(!e.busy(),"请等待本轮结束");e.request("send",&json!({"text":input}))?;}
            "/web" if arg.is_empty()=>{self.reset();self.menu=Menu::Web;return Ok(())}
            "/web" if matches!(arg,"auto"|"force"|"off")=>{e.request("web_mode",&json!({"text":arg}))?;}
            "/web"=>{ensure!(!e.busy(),"请等本轮结束后再启用搜索");e.request("send",&json!({"text":arg,"web_search":"force"}))?;}
            "/search"=>{ensure!(!e.busy(),"请等本轮结束后再搜索");self.info("网络搜索",&fastagent_studio::search::lookup(arg)?);}
            "/projects"|"/project" if arg.is_empty()=>{
                let items=e.projects.entries.iter().map(|p|format!("{} {}",if p.id==e.chat.project{"●"}else{" "},p.path.display())).collect::<Vec<_>>().join("\n");
                self.info("项目 · /project 路径 · /mkdir 新目录",&items);
            }
            "/project"|"/mkdir"=>{
                e.request("project",&json!({"path":arg,"create":cmd=="/mkdir"}))?;
                self.reset();self.edit=editor(e);self.msg=format!("已打开 {}",e.project().path.display());return Ok(())
            }
            "/new"|"/resume" if cmd=="/new"||!arg.is_empty()=>{
                e.request(&cmd[1..],&json!({"id":arg}))?;
                self.reset();self.edit=editor(e);return Ok(())
            }
            "/resume"=>{self.reset();self.menu=Menu::Threads(threads()?);return Ok(())}
            "/archive"=>{
                e.request("archive",&json!({"id":e.chat.id}))?;
                self.reset();self.edit=editor(e);self.msg="已归档，可通过 /archived 查看".into();return Ok(())
            }
            "/archived"=>{
                let rows=e.request("archived",&Value::Null)?;
                let items=rows.as_array().unwrap().iter().map(|v|format!("{}  {}",txt(v,"id"),txt(v,"title"))).collect::<Vec<_>>().join("\n");
                self.info("已归档 · /restore 编号",if items.is_empty(){"暂无已归档会话"}else{&items});
            }
            "/restore"=>{e.request("restore",&json!({"id":arg}))?;self.msg="已恢复，输入 /resume 查看".into();}
            "/model" if arg.is_empty()=>self.info("模型设置",&format!("{}\n{}\n\n/model 模型ID [服务地址]\n仅支持 Messages API。更换服务地址将清除原密钥。密钥请在网页的模型配置中设置。",e.model.name,e.model.base)),
            "/model"=>{
                let mut words=arg.split_whitespace();
                let name=words.next().unwrap();
                let base=words.next().unwrap_or(&e.model.base);
                ensure!(words.next().is_none(),"用法 /model 模型ID [服务地址]");
                let p=json!({"name":name,"base":base,"revision":e.model.revision});
                e.request("configure",&p)?;
                self.msg=format!("当前模型 · {}",e.model.name);
            }
            "/effort" if arg.is_empty()=>{self.reset();self.menu=Menu::Effort;return Ok(())}
            "/effort"=>{e.request("effort",&json!({"text":arg}))?;}
            "/permissions" if arg.is_empty()=>{self.reset();self.menu=Menu::Permissions;return Ok(())}
            "/permissions"=>self.permission(e,arg)?,
            "/help"=>self.info("帮助 · Fast Agent",HELP),
            "/id"=>self.msg=e.chat.id.clone(),
            "/last"=>{let v=e.chat.items.iter().rev().find(|it|it["kind"]=="assistant").context("还没有回答")?;self.info("上次回答",txt(v,"text"));}
            "/status"=>self.info("会话信息",&format!("{}\n\n工作区  {}\n会话    {}\n思考    {}\n最近一次上下文估计  {} / 180000 tokens\n累计输出  {} tokens\n\n权限    {}　·　命令仅可访问沙箱内 localhost。\n本轮限时 30 分钟，输出上限 128000 tokens。\n\n最近执行  {}",e.model.name,e.status()["workspace"].as_str().unwrap_or(""),e.chat.id,e.chat.effort,e.chat.context,e.chat.tokens+e.turn_tokens,e.chat.permission.label(),e.chat.last_run.as_deref().unwrap_or("—"))),
            "/diff"|"/apply"|"/undo"=>self.changes(e,cmd=="/undo")?,
            "/stop"=>e.interrupt()?,
            "/unqueue"=>{let q=e.request("unqueue",&Value::Null)?;self.reset();self.edit.set(q.as_str().unwrap_or("").into());return Ok(())}
            "/exit"|"/quit"=>{ensure!(!e.busy(),"先按 Esc 中断，再退出");self.quit=true;}
            _ if cmd.starts_with('/')=>bail!("没有这个命令，输入 / 查看列表"),
            _=>{e.request(if e.busy(){if queue{"queue"}else{"steer"}}else{"send"},&json!({"text":input}))?;}
        }
        self.edit.submitted();
        self.reset();
        Ok(())
    }
    fn key(&mut self, e: &mut Engine, k: KeyEvent) -> Result<()> {
        let ctrl = k.modifiers.contains(M::CONTROL);
        let alt = k.modifiers.contains(M::ALT);
        self.msg.clear();
        if self.cols < 32 || self.height < 12 {
            if ctrl && k.code == K::Char('c') {
                if e.busy() {
                    e.interrupt()?;
                } else {
                    self.quit = true;
                }
            }
            return Ok(());
        }
        if let Some(p) = self.page.as_mut() {
            let n = self.height.saturating_sub(5).max(1);
            match k.code {
                K::Char('y' | 'Y') if p.confirm.is_some() => {
                    let (m, h) = p.confirm.clone().unwrap();
                    self.page = None;
                    let params = if m == "permissions" {
                        json!({"confirm":true,"text":h})
                    } else {
                        json!({"confirm":true,"hash":h})
                    };
                    e.request(m, &params)?;
                    self.files = None;
                    self.scroll = 0;
                }
                K::Esc | K::Char('q' | 'n') => self.page = None,
                K::Char('c') if ctrl => self.page = None,
                K::Down | K::Char('j') => p.offset += 1,
                K::Up | K::Char('k') => p.offset = p.offset.saturating_sub(1),
                K::PageDown | K::Char(' ') => p.offset += n,
                K::PageUp => p.offset = p.offset.saturating_sub(n),
                K::Home => p.offset = 0,
                K::End => p.offset = p.content.len(),
                _ => {}
            }
            return Ok(());
        }
        if k.code == K::Esc || ctrl && k.code == K::Char('c') {
            if !matches!(self.menu, Menu::Chat) {
                self.reset();
            } else if k.code == K::Esc && !self.options(e).is_empty() {
                self.menu_hidden = true;
            } else if e.busy() {
                e.interrupt()?;
                self.scroll = 0;
            } else if !self.edit.text.is_empty() {
                self.edit.clear();
            } else if ctrl {
                self.quit = true
            } else {
                self.scroll = 0
            }
            return Ok(());
        }
        if matches!(k.code, K::Up | K::Down | K::Tab | K::Enter) && !alt && !ctrl {
            let opts = self.options(e);
            if !opts.is_empty() {
                self.selection = self.selection.min(opts.len() - 1);
                match k.code {
                    K::Up => self.selection = (self.selection + opts.len() - 1) % opts.len(),
                    K::Down => self.selection = (self.selection + 1) % opts.len(),
                    _ => {
                        let o = &opts[self.selection];
                        match &self.menu {
                            Menu::Permissions => {
                                self.permission(e, &o.key)?;
                                self.reset();
                                self.edit = editor(e);
                            }
                            Menu::Threads(_) | Menu::Effort | Menu::Web => {
                                let action = if matches!(self.menu, Menu::Threads(_)) {
                                    "resume"
                                } else if matches!(self.menu, Menu::Web) {
                                    "web_mode"
                                } else {
                                    "effort"
                                };
                                e.request(action, &json!({"id":o.key,"text":o.key}))?;
                                self.reset();
                                self.edit = editor(e);
                            }
                            Menu::Chat if self.at().is_some() => {
                                let len = self.at().unwrap().len() + 1;
                                let pos = self.edit.cursor;
                                self.edit.text.replace_range(pos - len..pos, "");
                                self.edit.cursor -= len;
                                let file = if o.key.contains(' ') {
                                    format!("@\"{}\" ", o.key)
                                } else {
                                    format!("@{} ", o.key)
                                };
                                self.edit.insert(&file);
                            }
                            Menu::Chat => {
                                self.edit.set(o.key.clone());
                                if k.code == K::Enter {
                                    self.submit(e, false)?
                                } else {
                                    self.menu_hidden = true;
                                }
                            }
                        }
                        self.selection = 0;
                    }
                }
                return Ok(());
            } else if !matches!(self.menu, Menu::Chat) {
                return Ok(());
            }
        }
        self.selection = 0;
        self.menu_hidden = false;
        let ed = &mut self.edit;
        match k.code {
            K::Char('j') if ctrl => ed.insert("\n"),
            K::Enter if alt || k.modifiers.contains(M::SHIFT) => ed.insert("\n"),
            K::Enter | K::Tab if matches!(self.menu, Menu::Chat) => {
                self.submit(e, k.code == K::Tab)?
            }
            K::Char('d') if ctrl => self.changes(e, false)?,
            K::Char('o') if ctrl => self.detail = !self.detail,
            K::Char('r') if ctrl => {
                self.menu = Menu::Threads(threads()?);
                ed.clear();
            }
            K::Char('a') if ctrl => ed.home(),
            K::Char('e') if ctrl => ed.end(),
            K::Char('u') if ctrl => ed.erase(false),
            K::Char('w') if ctrl => ed.erase(true),
            K::Char('l') if ctrl => self.previous.clear(),
            K::Left => ed.left(),
            K::Right => ed.right(),
            K::Home if ed.text.is_empty() => self.scroll = usize::MAX / 2,
            K::Home => ed.home(),
            K::End => {
                ed.end();
                self.scroll = 0;
            }
            K::Up | K::Down => ed.vertical(k.code == K::Up, self.cols - 6),
            K::PageUp => self.scroll += self.height / 2,
            K::PageDown => self.scroll = self.scroll.saturating_sub(self.height / 2),
            K::Delete => ed.delete(false),
            K::Backspace => ed.delete(true),
            K::Char(c) if !ctrl && !alt => ed.insert(&c.to_string()),
            _ => {}
        }
        Ok(())
    }

    fn compose(&mut self, e: &mut Engine) -> (Vec<Row>, Option<(usize, usize)>) {
        let (w, h) = (self.cols - 1, self.height);
        let mut screen = vec![];
        if let Some(p) = self.page.as_mut() {
            p.reflow(w);
            let n = h - 3;
            p.offset = p.offset.min(p.content.len().saturating_sub(n));
            screen.push(
                row(
                    BRIGHT,
                    pair(
                        &format!("  {}", p.title),
                        &format!(
                            "{}/{}  ",
                            (p.offset + n).min(p.content.len()),
                            p.content.len()
                        ),
                        w,
                    ),
                )
                .bold(),
            );
            screen.push(row(MUTED, "─".repeat(w)));
            screen.extend(p.content.iter().skip(p.offset).take(n).cloned());
            screen.resize(h - 1, row(MUTED, ""));
            screen.push(row(
                WARN,
                match p.confirm {
                    Some(("permissions", _)) => "  y 允许自动写入    Esc 取消",
                    Some(("apply", _)) => "  y 写入项目目录    Esc 返回    ↑ ↓ 或 PgUp PgDn 翻页",
                    Some(_) => "  y 确认撤销    Esc 返回    ↑ ↓ 或 PgUp PgDn 翻页",
                    None => "  Esc 返回    ↑ ↓ 或 PgUp PgDn 翻页",
                },
            ));
            return (screen, None);
        }
        let opts = self.options(e);
        let (lines, cy, cx) = self.edit.layout(w - 5);
        let limit = (h / 4).clamp(1, 7);
        let begin = (cy + 1).saturating_sub(limit);
        let mut bottom = vec![];
        let max_opts = opts.len().min((h / 4).clamp(1, 6));
        if max_opts > 0 {
            let offset = (self.selection + 1).saturating_sub(max_opts);
            for (idx, opt) in opts.iter().enumerate().skip(offset).take(max_opts) {
                let selected = idx == self.selection;
                let lead = if selected { " › " } else { "   " };
                let label = clip(&opt.label, w.saturating_sub(width(&opt.hint) + 6).max(7));
                let line = if opt.key.starts_with('/') {
                    format!("{lead}{label:12}  {}", opt.hint)
                } else {
                    pair(&format!("{lead}{label}"), &format!("{}  ", opt.hint), w)
                };
                bottom.push(if selected {
                    row(BRIGHT, line).bg().bold()
                } else {
                    row(MUTED, line)
                });
            }
        } else if !matches!(self.menu, Menu::Chat) {
            bottom.push(row(MUTED, "   没有匹配项，按 Esc 返回"));
        }
        if let Some(q) = &e.queue {
            bottom.push(row(WARN, format!("  下一轮  {q}")))
        }
        if let Some(s) = e.steering() {
            bottom.push(row(WARN, format!("  待接收  {s}")))
        }
        if !self.msg.is_empty() {
            bottom.push(row(WARN, format!("  {}", self.msg)))
        }
        let action = if e.busy() {
            let icon = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
                [(self.start.elapsed().as_millis() / 100 % 10) as usize];
            format!(
                " {icon} {}  ·  {}s  ·  第 {} 步",
                e.activity,
                e.seconds(),
                e.step.max(1)
            )
        } else if self.scroll > 0 {
            "  ↑ 查看较早记录 · End 回到底部".into()
        } else if let Some(c) = &e.chat.pending {
            format!("  {}   Ctrl D 审阅", c.label())
        } else if e.chat.undo.is_some() {
            "  已应用  ·  /undo 撤销".into()
        } else {
            format!("  {}/  ·  隔离运行", e.project().name)
        };
        let usage = if e.chat.context > 0 {
            format!("上下文约 {} / 180k  ", tokens(e.chat.context))
        } else {
            "".into()
        };
        bottom.push(row(
            if e.busy() {
                BRIGHT
            } else if e.chat.pending.is_some() {
                GREEN
            } else {
                MUTED
            },
            pair(
                &format!(
                    "  {} · {} · {}",
                    e.chat.permission.label(),
                    e.chat.web_mode.label(),
                    action.trim()
                ),
                &usage,
                w,
            ),
        ));
        let before_prompt = bottom.len();
        for (idx, line) in lines.iter().enumerate().skip(begin).take(limit) {
            let marker = if idx == 0 { " › " } else { "   " };
            let hint = match self.menu {
                Menu::Threads(_) => "搜索历史会话…",
                Menu::Effort => "选择思考强度…",
                Menu::Web => "联网模式 · 本会话 · 公开关键词会发送至 Yahoo 或 Bing",
                Menu::Permissions => "选择权限…",
                Menu::Chat if e.busy() => "补充指令，或按 Tab 排队…",
                Menu::Chat if e.chat.items.is_empty() => "输入任务…",
                Menu::Chat => "继续追问…",
            };
            let mut r = row(INK, format!("{marker}{line}")).bg();
            if self.edit.text.is_empty() {
                r.s.push_str(hint);
                r.fg = C::AnsiValue(250);
            }
            bottom.push(r);
        }
        let hint = if max_opts > 0 {
            "  ↑ ↓ 选择   Enter 确认   Esc 收起"
        } else if e.busy() {
            "  Esc 中断   Enter 补充   Tab 排队   Ctrl O 详情"
        } else if w < 70 {
            "  / 命令   @ 文件   Ctrl R 会话"
        } else {
            "  / 命令   @ 文件   Ctrl R 会话   Ctrl O 详情   Alt Enter 换行"
        };
        let footer = if e.speed.is_object() && max_opts == 0 {
            let streaming = e.busy() && e.speed["streaming"] == true;
            let rate = |k: &str| {
                e.speed[k]
                    .as_u64()
                    .map_or_else(|| "—".to_owned(), |v| v.to_string())
            };
            let live = if streaming {
                rate("live")
            } else {
                "—".to_owned()
            };
            let d = rate("decode");
            let mut p = rate("prefill");
            if e.speed["prefill_estimated"] == true && e.speed["prefill"].is_number() {
                p.insert(0, '≈');
            }
            let rates = format!("  实时 {live}  ·  平均 {d}  ·  Prefill {p} tok/s");
            if width(&rates) > w {
                let short = format!(" 实时 {live}  平均 {d}  P {p}");
                if width(&short) <= w {
                    short
                } else {
                    format!(" 实时 {live}  平均 {d} tok/s")
                }
            } else if width(hint) + width(&rates) + 4 <= w {
                pair(&rates, &format!("{}  ", hint.trim()), w)
            } else {
                pair(
                    &rates,
                    if e.busy() {
                        "Esc 中断  "
                    } else {
                        "/ 命令  "
                    },
                    w,
                )
            }
        } else {
            pair(hint, "/exit 退出  ", w)
        };
        bottom.push(row(MUTED, footer));
        screen.push(
            row(
                BRIGHT,
                pair(
                    &format!(
                        "  Fast Agent  ·  {}   {}",
                        if e.model.name.is_empty() {
                            "/model 配置模型"
                        } else {
                            &e.model.name
                        },
                        e.chat.effort
                    ),
                    &clip(
                        if e.chat.title.is_empty() {
                            "新会话  "
                        } else {
                            &e.chat.title
                        },
                        w.saturating_sub(31),
                    ),
                    w,
                ),
            )
            .bold(),
        );
        if h >= 17 {
            screen.push(row(MUTED, "─".repeat(w)))
        }
        let room = h.saturating_sub(screen.len() + bottom.len());
        let key = (e.chat.items.len(), w, self.detail, e.chat.id.clone());
        if self.cached.as_ref() != Some(&key) {
            self.cache = transcript(e, w, self.detail);
            self.cached = Some(key);
        }
        let mut live = vec![];
        if !e.text.trim().is_empty() {
            prose(&mut live, &e.text, w, false);
        }
        if let Some(d) = &e.draft {
            let label = plain(txt(d, "label"));
            let size = num(d, "lines");
            let suffix = if size > 0 {
                format!(" · {size} 行")
            } else {
                String::new()
            };
            live.push(row(BRIGHT, format!("  › {}  {label}{suffix}", e.activity)));
            for line in plain(txt(d, "preview")).lines() {
                live.push(row(MUTED, format!("    │ {line}")));
            }
        }
        let count = self.cache.len() + live.len();
        self.scroll = self.scroll.min(count.saturating_sub(room));
        let from = count.saturating_sub(self.scroll + room);
        screen.extend(
            self.cache
                .iter()
                .chain(&live)
                .skip(from)
                .take(room)
                .cloned(),
        );
        screen.resize(h.saturating_sub(bottom.len()), row(MUTED, ""));
        let y = screen.len() + before_prompt + cy - begin;
        screen.extend(bottom);
        (screen, Some((cx + 3, y)))
    }
    fn draw(&mut self, e: &mut Engine) -> Result<()> {
        let (w, h) = term::size()?;
        let (w, h) = (w as usize, h as usize);
        if self.cols != w || self.height != h {
            self.previous.clear();
        }
        self.cols = w;
        self.height = h;
        let (mut rows, caret) = if w < 32 || h < 12 {
            (vec![row(WARN, "请放大终端，至少 32 × 12")], None)
        } else {
            self.compose(e)
        };
        rows.truncate(h);
        let mut buf = Vec::new();
        if self.previous.is_empty() {
            queue!(buf, term::Clear(term::ClearType::All))?;
        }
        for (y, r) in rows.iter().enumerate() {
            if self.previous.get(y) == Some(r) {
                continue;
            }
            queue!(
                buf,
                cursor::MoveTo(0, y as u16),
                SetAttribute(Attribute::Reset),
                SetBackgroundColor(r.bg),
                SetForegroundColor(r.fg),
                term::Clear(term::ClearType::CurrentLine)
            )?;
            if r.bold {
                queue!(buf, SetAttribute(Attribute::Bold))?;
            }
            queue!(
                buf,
                Print(clip(&r.s, w.saturating_sub(1))),
                SetAttribute(Attribute::Reset),
                ResetColor
            )?;
        }
        if let Some((x, y)) = caret {
            queue!(buf, cursor::MoveTo(x as u16, y as u16), cursor::Show)?;
        } else {
            queue!(buf, cursor::Hide)?;
        }
        let mut out = io::stdout().lock();
        out.write_all(&buf)?;
        out.flush()?;
        self.previous = rows;
        Ok(())
    }
}
struct Terminal;
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            ResetColor,
            SetAttribute(Attribute::Reset),
            cursor::Show,
            event::DisableBracketedPaste,
            term::LeaveAlternateScreen
        );
        let _ = term::disable_raw_mode();
    }
}
pub fn run(mut e: Engine) -> Result<()> {
    term::enable_raw_mode()?;
    let _guard = Terminal;
    execute!(
        io::stdout(),
        term::EnterAlternateScreen,
        event::EnableBracketedPaste,
        cursor::Hide
    )?;
    let mut ui = Ui::new(&e);
    let mut dirty = true;
    let mut last = Instant::now();
    while !ui.quit {
        if let Err(err) = e.tick() {
            ui.msg = format!("{err:#}");
            dirty = true;
        }
        if !e.events.is_empty() {
            if e.events.iter().any(|v| v["event"] == "tool_end") {
                ui.cached = None;
            }
            e.events.clear();
            dirty = true;
        }
        if dirty || e.busy() && last.elapsed() >= Duration::from_millis(100) {
            ui.draw(&mut e)?;
            dirty = false;
            last = Instant::now();
        }
        if !event::poll(Duration::from_millis(if e.busy() { 32 } else { 600 }))? {
            continue;
        }
        for _ in 0..128 {
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if let Err(err) = ui.key(&mut e, k) {
                        ui.msg = format!("{err:#}");
                        ui.menu_hidden = true;
                    }
                }
                Event::Paste(s) if ui.page.is_none() => {
                    ui.edit.insert(&s);
                    ui.menu_hidden = true;
                }
                Event::Resize(w, h) => {
                    ui.cols = w as usize;
                    ui.height = h as usize;
                    ui.previous.clear();
                }
                _ => {}
            }
            dirty = true;
            if ui.quit || !event::poll(Duration::ZERO)? {
                break;
            }
        }
    }
    Ok(())
}
