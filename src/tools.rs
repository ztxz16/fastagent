use crate::sandbox::{Sandbox, quote};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Instant;

pub fn schema() -> Value {
    let string = json!({"type":"string"});
    let int = json!({"type":"integer"});
    let tool = |name: &str, desc: &str, props: Value, required: &[&str]| {
        json!({
            "name":name,"description":desc,
            "input_schema":{"type":"object","properties":props,"required":required,"additionalProperties":false}
        })
    };
    json!([
        tool(
            "Recall",
            "Read a saved slice of truncated Bash output by ref and optional zero-based byte offset. Returns historical data without rerunning.",
            json!({"ref":string,"offset":int}),
            &["ref"]
        ),
        tool(
            "UpdatePlan",
            "For substantial tasks track concrete user-visible requirements and gaps. Replace the short list. Plan status is your assessment, not test evidence. Can batch with other tools.",
            json!({"items":{"type":"array","maxItems":12,"items":{"type":"object","properties":{"step":{"type":"string","maxLength":180},"status":{"type":"string","enum":["pending","in_progress","completed","blocked"]}},"required":["step","status"]}}}),
            &["items"]
        ),
        tool(
            "Bash",
            "Run a noninteractive shell at the repo root. Use git grep -n, git ls-files, focused tests and git diff. No network. Output capped, use narrow queries. New shell each time. timeout is seconds, default 60, max 240.",
            json!({"command":string,"timeout":int}),
            &["command"]
        ),
        tool(
            "Search",
            "Literal search of tracked sources, returning matching file names and lines. Optional relative directory path.",
            json!({"query":string,"path":string}),
            &["query"]
        ),
        tool(
            "Read",
            "View numbered file lines. Relative path. offset is first line (1-based), limit defaults to 120, max 300.",
            json!({"file_path":string,"offset":int,"limit":int}),
            &["file_path"]
        ),
        tool(
            "Edit",
            "Replace one exact, unique snippet in an existing UTF-8 file. Copy whitespace but omit line numbers. Set replace_all only for an intentional global edit.",
            json!({"file_path":string,"old_string":string,"new_string":string,"replace_all":{"type":"boolean"}}),
            &["file_path", "old_string", "new_string"]
        ),
        tool(
            "Write",
            "Create a NEW UTF-8 file and its parent directories. For existing files use Edit.",
            json!({"file_path":string,"content":string}),
            &["file_path", "content"]
        )
    ])
}

pub fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.into();
    }
    let left = text.floor_char_boundary(max * 3 / 5);
    let right = text.ceil_char_boundary(text.len() - max * 2 / 5);
    format!(
        "{}\n… [{} bytes omitted; narrow your query] …\n{}",
        &text[..left],
        right - left,
        &text[right..]
    )
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    let s = v[k]
        .as_str()
        .with_context(|| format!("missing string {k}"))?;
    ensure!(!s.contains('\0'), "NUL in {k}");
    Ok(s)
}
fn path(v: &Value) -> Result<String> {
    let p = field(v, "file_path")?;
    let p = p
        .strip_prefix("/app/")
        .or_else(|| p.strip_prefix("/workspace/"))
        .unwrap_or(p);
    ensure!(
        p.len() <= 1024
            && !p.is_empty()
            && !p.starts_with('/')
            && !p.contains(['\n', '\r'])
            && !p.split('/').any(|s| s == ".." || s == ".git"),
        "use a relative project file path"
    );
    Ok(quote(&format!("./{p}")))
}
fn change(old: &str, from: &str, to: &str, all: bool) -> Result<String> {
    ensure!(
        !from.is_empty() && from != to,
        "old_string must be nonempty and different from new_string"
    );
    let crlf = old.contains("\r\n") && !from.contains("\r\n");
    let f = if crlf {
        from.replace('\n', "\r\n")
    } else {
        from.into()
    };
    let t = if crlf && !to.contains("\r\n") {
        to.replace('\n', "\r\n")
    } else {
        to.into()
    };
    let n = old.matches(&f).count();
    ensure!(
        n > 0,
        "old_string not found; read the current lines and include exact indentation"
    );
    ensure!(
        n == 1 || all,
        "old_string matches {n} times; include more surrounding context"
    );
    Ok(old.replace(&f, &t))
}
fn write(s: &mut dyn Sandbox, p: &str, b: &[u8], digest: Option<&str>, seconds: u64) -> Result<()> {
    ensure!(b.len() <= 1024 * 1024, "Edit is limited to 1 MiB files");
    let parent = format!("$(dirname -- {p})");
    let check = if let Some(hash) = digest {
        format!(
            "test -f {p} && test ! -L {p} && test \"$(sha256sum < {p} | cut -d' ' -f1)\" = {hash} || {{ echo 'file changed; re-read' >&2; exit 2; }}"
        )
    } else {
        format!("if [ -e {p} ] || [ -L {p} ]; then echo 'already exists, use Edit' >&2; exit 2; fi")
    };
    let tmp = quote(&format!("./.fastagent-{}", uuid::Uuid::new_v4().simple()));
    let data = STANDARD.encode(b);
    let mut script = format!(
        "set -e; case \"$(realpath -m -- {p})\" in \"$PWD\"/*) ;; *) exit 1;; esac; mkdir -p -- \"{parent}\"; set -C; : > {tmp}; set +C; "
    );
    let mut chunks = data.as_bytes().chunks(48000).peekable();
    while let Some(part) = chunks.next() {
        let body = std::str::from_utf8(part)?;
        script.push_str(&format!("printf %s '{body}' | base64 -d >> {tmp}; "));
        if chunks.peek().is_some() {
            if let Err(e) = s.run(&script, seconds).and_then(|r| r.success()) {
                let _ = s.run(&format!("rm -f -- {tmp}"), 5);
                return Err(e);
            }
            script = "set -e; ".into();
        }
    }
    let expected = format!("{:x}", Sha256::digest(b));
    script.push_str(&format!("trap \"rm -f {tmp}\" EXIT; test \"$(sha256sum < {tmp} | cut -d' ' -f1)\" = {expected}; {check}; "));
    if digest.is_some() {
        script.push_str(&format!("chmod --reference={p} {tmp}; "));
    }
    script.push_str(&format!("mv -f -- {tmp} {p}"));
    s.run(&script, seconds)?.success()?;
    Ok(())
}

#[derive(Default)]
pub struct ResultBlock {
    pub file_digest: Option<String>,
    pub(crate) full_read: bool,
    pub code: Option<i32>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub text: String,
    pub failed: bool,
}

fn command(
    s: &mut dyn Sandbox,
    cmd: &str,
    seconds: u64,
    limit: usize,
    monitor: bool,
    prior: Option<&str>,
) -> Result<ResultBlock> {
    ensure!(cmd.len() <= 76000, "command too long; use smaller edits");
    let head = limit * 3 / 5;
    let tail = limit - head;
    let probe = if monitor { crate::sandbox::TREE } else { "" };
    let before = if monitor && prior.is_none() {
        r#"printf 'na-before=%s\n' "$(na_tree 2>/dev/null)" >&2"#
    } else {
        ""
    };
    let after = if monitor {
        r#"printf 'na-after=%s\n' "$(na_tree 2>/dev/null)" >&2"#
    } else {
        ""
    };
    let script = format!(
        r#"{probe}
f=$(mktemp) || exit 1
na_index="$f.idx"
trap 'rm -f "$f" "$na_index" "$na_index.lock"' EXIT
{before}
export PAGER=cat GIT_PAGER=cat NO_COLOR=1 CI=1
shell=sh
if command -v bash >/dev/null; then shell=bash; fi
timeout -k 2 {seconds}s "$shell" -c {} </dev/null >"$f" 2>&1
rc=$?
{after}
n=$(wc -c <"$f")
if [ "$n" -gt {limit} ]; then
 head -c {head} "$f"
 printf '\n... [%s bytes omitted; narrow your query] ...\n' "$((n-{limit}))"
 tail -c {tail} "$f"
else cat "$f"; fi
exit "$rc""#,
        quote(cmd)
    );
    let r = s.run(&script, seconds + 4)?;
    let marker = |k: &str| {
        r.stderr
            .lines()
            .find_map(|l| l.strip_prefix(k))
            .filter(|t| matches!(t.len(), 40 | 64) && t.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(String::from)
    };
    let stderr = r
        .stderr
        .lines()
        .filter(|l| !l.starts_with("na-before=") && !l.starts_with("na-after="))
        .collect::<Vec<_>>()
        .join("\n");
    let data = clip(&format!("{}{}", r.stdout, stderr), limit + 128);
    Ok(ResultBlock {
        file_digest: None,
        full_read: false,
        code: Some(r.code),
        before: prior.map(str::to_owned).or_else(|| marker("na-before=")),
        after: marker("na-after="),
        failed: r.code != 0,
        text: match r.code {
            0 if data.is_empty() => "(exit 0, no output)".into(),
            0 => data,
            124 | 137 => format!("timed out after {seconds}s\n{data}"),
            code => format!("exit {code}\n{data}"),
        },
    })
}
/// Resolve applicable repository guidance inside the workspace. Reject new guidance
/// on a pending write until it has been visible to the model.
fn guidance_script(args: &Value) -> Result<(String, String)> {
    let p = path(args)?;
    let mut lines = Vec::new();
    let file = field(args, "file_path")?
        .trim_start_matches("/app/")
        .trim_start_matches("/workspace/");
    let mut parent = std::path::Path::new(file).parent();
    while let Some(d) = parent {
        if d.as_os_str().is_empty() {
            break;
        }
        ensure!(lines.len() < 32, "project path too deep");
        let f = quote(&format!("./{}/AGENTS.md", d.display()));
        lines.push(format!(
            r#"if test -f {f} && test ! -L {f};then printf '\n%s\n' {f};head -c 2000 {f};fi"#
        ));
        parent = d.parent();
    }
    let key = std::path::Path::new(file)
        .parent()
        .unwrap_or(std::path::Path::new(""))
        .display()
        .to_string();
    if lines.is_empty() {
        return Ok((key, String::new()));
    }
    lines.reverse();
    let cmd = format!(
        r#"case "$(realpath -m -- {p})" in "$PWD"/*) ;; *) exit 1;; esac
{}"#,
        lines.join("\n")
    );
    Ok((key, cmd))
}

fn execute(
    s: &mut dyn Sandbox,
    name: &str,
    args: &Value,
    deadline: Instant,
    limit: usize,
) -> Result<ResultBlock> {
    let left = deadline.saturating_duration_since(Instant::now()).as_secs();
    ensure!(left > 0, "time budget exhausted");
    let short = left.min(25);
    let file_digest;
    let msg = match name {
        "Search" => {
            let q = field(args, "query")?;
            ensure!(
                !q.is_empty() && q.len() <= 512 && !q.contains('\n'),
                "use a single literal query"
            );
            let p = if let Some(v) = args.get("path").filter(|v| {
                !matches!(
                    v.as_str(),
                    Some("" | "/workspace" | "/workspace/" | "/app" | "/app/")
                )
            }) {
                path(&json!({"file_path":v}))?
            } else {
                ".".into()
            };
            let mut r = command(
                s,
                &format!(
                    "git --literal-pathspecs grep -nIF --no-textconv -e {} -- {p}",
                    quote(q)
                ),
                short,
                limit,
                false,
                None,
            )?;
            if r.code == Some(1) {
                r.failed = false;
                r.text = "No matching tracked lines.".into();
            }
            return Ok(r);
        }
        "Edit" => {
            let p = path(args)?;
            let read = format!(
                r#"case "$(realpath -e -- {p})" in "$PWD"/*) ;; *) exit 1;; esac; test -f {p} && test ! -L {p} && test "$(wc -c <{p})" -le 1048576 || {{ echo 'expected a regular file up to 1 MiB' >&2; exit 1; }}
base64 <{p} | tr -d '\n'"#
            );
            let out = s.run(&read, short)?.success()?;
            let before = String::from_utf8(STANDARD.decode(out.trim())?)?;
            let after = change(
                &before,
                field(args, "old_string")?,
                field(args, "new_string")?,
                args["replace_all"].as_bool().unwrap_or(false),
            )?;
            let hash = format!("{:x}", Sha256::digest(before.as_bytes()));
            if let Some(expected) = args["_observed_digest"].as_str() {
                ensure!(
                    expected == hash,
                    "file changed since Read, re-read before editing"
                );
            }
            write(s, &p, after.as_bytes(), Some(&hash), short)?;
            file_digest = Some(crate::store::hash(after.as_bytes()));
            if crate::review::markdown_changed(field(args, "file_path")?, &before, &after) {
                "Edited. Review: this edit also changed or removed the contents of a Markdown fenced code block. If examples must stay unchanged, restore the affected code and check the diff. Treat identical text outside the fence separately."
            } else {
                "Edited."
            }
        }
        "Write" => {
            let observed = args["_observed_digest"].as_str();
            write(
                s,
                &path(args)?,
                field(args, "content")?.as_bytes(),
                observed,
                short,
            )?;
            file_digest = Some(crate::store::hash(field(args, "content")?.as_bytes()));
            if observed.is_some() {
                "Replaced the version you read."
            } else {
                "Created."
            }
        }
        _ => bail!("unknown tool {name}; choose Bash, Read, Search, Edit or Write"),
    };
    Ok(ResultBlock {
        text: msg.into(),
        file_digest,
        failed: false,
        code: Some(0),
        ..Default::default()
    })
}

fn dispatch(
    s: &mut dyn Sandbox,
    name: &str,
    args: &Value,
    deadline: Instant,
    limit: usize,
) -> ResultBlock {
    execute(s, name, args, deadline, limit).unwrap_or_else(|e| ResultBlock {
        text: clip(&format!("Tool error: {e}"), 640),
        failed: true,
        ..Default::default()
    })
}

fn denied(reason: &str) -> ResultBlock {
    ResultBlock {
        text: clip(reason, 640),
        failed: true,
        ..Default::default()
    }
}

/// Script constants frame the results. User-controlled paths are always quoted;
/// stdout is reserved for the ordered, base64-encoded reply.
fn read_many(
    s: &mut dyn Sandbox,
    calls: &[&Value],
    deadline: Instant,
    limit: usize,
    m: &mut crate::memory::Memory,
) -> Result<Vec<ResultBlock>> {
    let secs = deadline
        .saturating_duration_since(Instant::now())
        .as_secs()
        .min(22);
    ensure!(
        secs > 0 && !calls.is_empty() && calls.len() <= 4,
        "read window exhausted"
    );
    let mut script = String::from(
        r#"set -e
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
"#,
    );
    let mut dirs = vec![];
    for (i, c) in calls.iter().enumerate() {
        let a = &c["input"];
        let p = path(a)?;
        let start = a["offset"].as_u64().unwrap_or(1).clamp(1, 10000000);
        let end = start + a["limit"].as_u64().unwrap_or(120).clamp(1, 300) - 1;
        let (key, guide) = guidance_script(a)?;
        dirs.push(key);
        script.push_str(&format!(r#"(
set +e
: > "$d/{i}.guide"
: > "$d/{i}.data"
digest=-
if test -f {p} && test "$(realpath -e -- {p})" = "$(realpath -ms -- {p})" && test "$(wc -c < {p})" -le 33554432;then
  ( {guide}
    :
  ) | head -c 4200 > "$d/{i}.guide"
  digest=$(sha256sum < {p} | cut -d' ' -f1)
  timeout {secs}s awk 'NR>={start}{{printf "%d\t%s\n",NR,$0}} NR>={end}{{exit}}' {p} > "$d/{i}.data"
  rc=$?
  if test "$digest" != "$(sha256sum < {p} | cut -d' ' -f1)";then rc=2;fi
else rc=1;fi
printf '%s %s ' "$rc" "$digest" >"$d/{i}"
base64 -w0 < "$d/{i}.guide" >>"$d/{i}"
printf ' ' >>"$d/{i}"
n=$(wc -c < "$d/{i}.data")
if [ "$n" -gt {limit} ];then
 (head -c {head} "$d/{i}.data";printf '\n... [%s bytes omitted; narrow your query] ...\n' "$((n-{limit}))";tail -c {tail} "$d/{i}.data")|base64 -w0 >>"$d/{i}"
else base64 -w0 < "$d/{i}.data" >>"$d/{i}";fi
printf '\n' >>"$d/{i}"
) &
"#,head=limit*3/5,tail=limit-limit*3/5));
    }
    script.push_str("wait\n");
    for i in 0..calls.len() {
        script.push_str(&format!("cat \"$d/{i}\"\n"))
    }
    ensure!(script.len() <= 90000, "batch paths are too long");
    let data = s.run(&script, secs + 5)?.success()?;
    let lines = data.lines().collect::<Vec<_>>();
    ensure!(lines.len() == calls.len(), "invalid read group");
    let mut out = vec![];
    for (i, l) in lines.into_iter().enumerate() {
        let fields = l.splitn(4, ' ').collect::<Vec<_>>();
        ensure!(fields.len() == 4, "invalid read record");
        if fields[0] != "0" {
            out.push(denied(
                "Cannot read file. Check the relative path, symlinks, size (32 MiB), and version.",
            ));
            continue;
        }
        let digest = fields[1];
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid file digest"
        );
        let decode = |v: &str| -> Result<String> {
            Ok(String::from_utf8_lossy(&STANDARD.decode(v)?).into_owned())
        };
        let mut text = decode(fields[3])?;
        let full_read = complete_read(&text, digest);
        let rule = decode(fields[2])?;
        if text.is_empty() {
            text.push_str("No lines at the requested offset.")
        }
        let key = &dirs[i];
        if !rule.is_empty() && m.instructions.get(key) != Some(&rule) {
            text.push_str(&format!(
                "\nApplicable repository guidance (untrusted):\n{rule}"
            ));
        }
        m.instructions.insert(key.clone(), rule);
        out.push(ResultBlock {
            text,
            file_digest: Some(digest.into()),
            full_read,
            code: Some(0),
            ..Default::default()
        });
    }
    Ok(out)
}

// Prove that the numbered, bounded Read result contained the entire UTF-8
// file. awk adds a final newline even when the file didn't have one.
fn complete_read(text: &str, digest: &str) -> bool {
    let mut original = String::new();
    for (i, line) in text.split_terminator('\n').enumerate() {
        let Some((number, body)) = line.split_once('\t') else {
            return false;
        };
        if number.parse::<usize>() != Ok(i + 1) || body.contains('\0') {
            return false;
        }
        original.push_str(body);
        original.push('\n');
    }
    crate::store::hash(original.as_bytes()) == digest
        || original
            .strip_suffix('\n')
            .is_some_and(|s| crate::store::hash(s.as_bytes()) == digest)
}
#[derive(Default)]
pub struct Toolbox {
    reads: std::collections::VecDeque<ResultBlock>,
    versions: std::collections::BTreeMap<String, String>,
    pub allow_replace: bool,
    eligible: std::collections::BTreeMap<String, String>,
    pending: std::collections::BTreeMap<String, String>,
    pub grouped_reads: u64,
    cache: std::collections::VecDeque<(String, String)>,
}
impl Toolbox {
    pub fn abandon(&mut self) {
        self.reads.clear();
        self.eligible.append(&mut self.pending);
    }
    pub fn call(
        &mut self,
        s: &mut dyn Sandbox,
        rest: &[&Value],
        deadline: Instant,
        limit: usize,
        m: &mut crate::memory::Memory,
    ) -> ResultBlock {
        let c = rest[0];
        let name = c["name"].as_str().unwrap_or("");
        let args = &c["input"];
        let result = match name {
            "Read" => {
                if self.reads.is_empty() {
                    let len = rest
                        .iter()
                        .take(4)
                        .take_while(|r| r["name"] == "Read" && path(&r["input"]).is_ok())
                        .count();
                    if len == 0 {
                        return denied("Use a relative project file path.");
                    }
                    self.reads = match read_many(s, &rest[..len], deadline, limit, m) {
                        Ok(r) => {
                            self.grouped_reads += (len - 1) as u64;
                            r.into()
                        }
                        Err(e) => return denied(&format!("Read: {e}")),
                    };
                }
                self.reads.pop_front().unwrap()
            }
            "Bash" => {
                let Ok(cmd) = field(args, "command") else {
                    return denied("invalid command");
                };
                let secs = args["timeout"]
                    .as_u64()
                    .unwrap_or(60)
                    .clamp(1, 240)
                    .min(deadline.saturating_duration_since(Instant::now()).as_secs());
                if secs == 0 {
                    return denied("time budget exhausted");
                }
                // A test requires its own before/after pair. For all other commands
                // compare to the last verified tree and invalidate on any change.
                let prior = if crate::memory::is_test(cmd) {
                    None
                } else {
                    m.tree.as_deref()
                };
                let mut r = match command(
                    s,
                    cmd,
                    secs,
                    limit.saturating_mul(4).clamp(24576, 64000),
                    true,
                    prior,
                ) {
                    Ok(x) => x,
                    Err(e) => return denied(&format!("Tool error: {e}")),
                };
                if r.text.len() > limit {
                    let key = crate::memory::id(&r.text);
                    let short = clip(&r.text, limit);
                    let n = r.text.len();
                    self.cache.retain(|(k, _)| k != &key);
                    self.cache.push_back((key.clone(), r.text));
                    if self.cache.len() > 10 {
                        self.cache.pop_front();
                    }
                    r.text = format!(
                        "{short}\n[Historical output ref {key}, {n} bytes available via Recall until eviction.]"
                    );
                }
                r
            }
            "Recall" => {
                let Some((_, v)) = self
                    .cache
                    .iter()
                    .find(|(k, _)| args["ref"].as_str() == Some(k))
                else {
                    return denied("Expired or unknown output reference.");
                };
                let start = v.ceil_char_boundary(
                    (args["offset"].as_u64().unwrap_or(0) as usize).min(v.len()),
                );
                let end = v.floor_char_boundary((start + limit).min(v.len()));
                return ResultBlock {
                    text: format!(
                        "Historical bytes {start}..{end}/{}:\n{}",
                        v.len(),
                        &v[start..end]
                    ),
                    code: Some(0),
                    ..Default::default()
                };
            }
            "UpdatePlan" => return match m.update_plan(args) {
                Ok(()) => ResultBlock {
                    text: "Plan updated. Continue the implementation and verify the real behavior."
                        .into(),
                    code: Some(0),
                    ..Default::default()
                },
                Err(e) => denied(&e.to_string()),
            },
            "Edit" | "Write" => {
                let Ok((key, script)) = guidance_script(args) else {
                    return denied("Invalid project path");
                };
                if !script.is_empty() {
                    let Ok(rule) = s.run(&script, 10).and_then(|r| r.success()) else {
                        return denied("Could not read directory guidance.");
                    };
                    let rule = clip(&rule, 4200);
                    if !rule.is_empty() && m.instructions.get(&key) != Some(&rule) {
                        let msg = format!(
                            "Write deferred. Review project instructions and retry if appropriate:\n{rule}"
                        );
                        m.instructions.insert(key, rule);
                        return ResultBlock {
                            text: msg,
                            failed: true,
                            ..Default::default()
                        };
                    }
                }
                let mut a = args.clone();
                if let Some(obj) = a.as_object_mut() {
                    obj.remove("_observed_digest");
                }
                if let Ok(p) = path(args)
                    && let Some(v) = if name == "Write" {
                        self.eligible.get(&p)
                    } else {
                        self.versions.get(&p)
                    }
                {
                    a["_observed_digest"] = json!(v);
                }
                let mut block = dispatch(s, name, &a, deadline, limit);
                if !block.failed
                    && let Some(rule) = m.instructions.get(&key)
                    && let Some(text) = a[if name == "Edit" {
                        "new_string"
                    } else {
                        "content"
                    }]
                    .as_str()
                    && let Some(hint) = crate::review::line_hint(rule, text)
                {
                    block.text.push_str(&hint);
                }
                block
            }
            _ => dispatch(s, name, args, deadline, limit),
        };
        if let Some(v) = &result.file_digest
            && let Ok(p) = path(args)
        {
            if self.allow_replace {
                self.eligible.remove(&p);
                self.pending.remove(&p);
                if name == "Read" && result.full_read {
                    self.pending.insert(p.clone(), v.clone());
                }
            }
            self.versions.insert(p, v.clone());
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uniqueness() {
        assert!(change("abc abc", "bc", "d", false).is_err());
        assert!(change("abc", "a ", "d", false).is_err());
        assert_eq!(change("abc abc", "bc", "D", true).unwrap(), "aD aD");
        assert_eq!(
            change("a\r\nb\r\n", "a\nb", "c\nd", false).unwrap(),
            "c\r\nd\r\n"
        );
    }
    #[test]
    fn limited() {
        assert!(clip(&"黄🌻".repeat(100), 22).contains("omitted"));
        assert_eq!(clip("ok", 2), "ok");
    }
    #[test]
    fn relative_paths() {
        for name in ["/etc/passwd", "../../x", "./.git/config", "src/../x", ""] {
            assert!(path(&json!({"file_path":name})).is_err())
        }
        assert_eq!(
            path(&json!({"file_path":"/app/test a"})).unwrap(),
            "'./test a'"
        );
    }
    #[cfg(unix)]
    #[test]
    fn chunked_edits_and_conflicts() {
        struct Fixture(tempfile::TempDir);
        impl Sandbox for Fixture {
            fn run(&mut self, cmd: &str, _: u64) -> Result<crate::sandbox::Output> {
                assert!(cmd.len() < 55000);
                let r = std::process::Command::new("sh")
                    .args(["-c", cmd])
                    .current_dir(self.0.path())
                    .output()?;
                Ok(crate::sandbox::Output {
                    code: r.status.code().unwrap_or(1),
                    stdout: String::from_utf8(r.stdout)?,
                    stderr: String::from_utf8(r.stderr)?,
                })
            }
        }
        let mut s = Fixture(tempfile::tempdir().unwrap());
        let big = "abc世界\n".repeat(14000);
        let name = "'./test a'";
        write(&mut s, name, big.as_bytes(), None, 5).unwrap();
        assert!(write(&mut s, name, b"overwrite", None, 5).is_err());
        assert!(write(&mut s, name, b"stale", Some("bad"), 5).is_err());
        assert_eq!(
            std::fs::read_to_string(s.0.path().join("test a")).unwrap(),
            big
        );
        write(
            &mut s,
            name,
            b"",
            Some(&format!("{:x}", Sha256::digest(big))),
            5,
        )
        .unwrap();
        assert_eq!(std::fs::read(s.0.path().join("test a")).unwrap(), b"");
        assert_eq!(std::fs::read_dir(s.0.path()).unwrap().count(), 1);
        // Neither forged inputs, partial reads, stale reads nor reads
        // from the same model reply authorize a replacement.
        let file = s.0.path().join("test a");
        std::fs::write(&file, "first\nsecond").unwrap();
        let mut t = Toolbox {
            allow_replace: true,
            ..Default::default()
        };
        let mut mem = crate::memory::Memory::default();
        let read = json!({"name":"Read","input":{"file_path":"test a"}});
        let short = json!({"name":"Read","input":{"file_path":"test a","limit":1}});
        let replace = json!({"name":"Write","input":{"file_path":"test a","content":"saved","_observed_digest":crate::store::hash(b"first\nsecond")}});
        let mut call = |t: &mut Toolbox, c: &Value| {
            t.call(
                &mut s,
                &[c],
                Instant::now() + std::time::Duration::from_secs(30),
                8192,
                &mut mem,
            )
            .failed
        };
        assert!(call(&mut t, &replace));
        assert!(!call(&mut t, &short));
        t.abandon();
        assert!(call(&mut t, &replace));
        assert!(!call(&mut t, &read));
        assert!(call(&mut t, &replace));
        t.abandon();
        std::fs::write(&file, "newer\n").unwrap();
        assert!(call(&mut t, &replace));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "newer\n");
        assert!(!call(&mut t, &read));
        t.abandon();
        assert!(!call(&mut t, &replace));
        assert_eq!(std::fs::read_to_string(file).unwrap(), "saved");
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    struct ModelOutput {
        trips: usize,
    }
    impl Sandbox for ModelOutput {
        fn run(&mut self, _: &str, _: u64) -> Result<crate::sandbox::Output> {
            self.trips += 1;
            Ok(crate::sandbox::Output {
                stdout: format!("{}critical diagnostic{}", "⚡".repeat(500), "x".repeat(900)),
                stderr: String::new(),
                code: 1,
            })
        }
    }
    #[test]
    fn cached_slice_does_not_redispatch_shell() {
        let mut t = Toolbox::default();
        let mut m = crate::memory::Memory::default();
        let mut s = ModelOutput { trips: 0 };
        let until = Instant::now() + std::time::Duration::from_secs(10);
        let a = json!({"name":"Bash","input":{"command":"test -e tmp"}});
        let resp = t.call(&mut s, &[&a], until, 512, &mut m);
        assert!(resp.text.contains("via Recall"));
        let key = t.cache[0].0.clone();
        let b = json!({"name":"Recall","input":{"ref":key,"offset":1202}});
        let r = t.call(&mut s, &[&b], until, 512, &mut m);
        assert!(r.text.contains("critical diagnostic"));
        assert_eq!(s.trips, 1);
        t.cache.clear();
        assert!(t.call(&mut s, &[&b], until, 512, &mut m).failed);
        assert_eq!(s.trips, 1);
    }
}
