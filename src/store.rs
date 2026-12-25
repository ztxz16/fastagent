//! Checkpoints contain the user request, budget, evidence metadata and a content-addressed
//! Git patch. Model messages and raw command output never enter the journal.
use crate::{
    Args, Stats,
    sandbox::{self, Sandbox},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(not(unix))]
    let _ = dir;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}
pub fn atomic(dir: &Path, name: &str, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(name))?;
    sync_dir(dir)
}
fn put(dir: &Path, prefix: &str, bytes: &[u8]) -> Result<String> {
    let digest = hash(bytes);
    let name = format!("{prefix}-{digest}");
    if !dir.join(&name).exists() {
        atomic(dir, &name, bytes)?;
    } else {
        ensure!(
            hash(&fs::read(dir.join(&name))?) == digest,
            "existing blob corrupt"
        );
    }
    Ok(digest)
}
fn get(dir: &Path, prefix: &str, key: &str) -> Result<Vec<u8>> {
    ensure!(
        key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()),
        "bad reference"
    );
    let data =
        fs::read(dir.join(format!("{prefix}-{key}"))).context("missing checkpoint content")?;
    ensure!(hash(&data) == key, "checkpoint content mismatch");
    Ok(data)
}

#[derive(Serialize, Deserialize)]
pub struct Record {
    version: u32,
    seq: u64,
    prev: String,
    pub task: String,
    pub patch: String,
    pub tree: String,
    pub stats: Stats,
    pub phase: String,
    pub reserved: u64,
    pub limits: Limits,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub input: u64,
    pub output: u64,
    pub turns: u64,
    pub seconds: u64,
    pub read_only: bool,
    pub require_patch: bool,
    pub model: String,
    pub image: Option<String>,
    endpoint: String,
}
impl From<&Args> for Limits {
    fn from(a: &Args) -> Self {
        Self {
            input: a.max_input,
            output: a.max_output,
            turns: a.turns,
            seconds: a.seconds,
            read_only: a.read_only,
            require_patch: a.require_patch,
            model: a.model.clone(),
            image: a.image.clone(),
            endpoint: hash(a.base_url.trim_end_matches('/').as_bytes()),
        }
    }
}

struct Lease(File);
impl Lease {
    fn acquire(file: File) -> Result<Self> {
        // Forked children may temporarily retain an FD across exec.
        for _ in 0..4 {
            match file.try_lock() {
                Ok(()) => return Ok(Self(file)),
                Err(fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(4))
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("session is running or another resume owns it")
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub struct Resume {
    pub record: Record,
    pub task: String,
    pub patch: Vec<u8>,
    pub source: PathBuf,
    _lock: Lease,
}
impl Resume {
    pub fn load(dir: &Path, a: &Args) -> Result<Self> {
        let lock = Lease::acquire(File::open(dir.join("writer.lock"))?)?;
        ensure!(
            !dir.join("continued").exists(),
            "session already continued, use its latest directory"
        );
        let r = replay(dir)?;
        ensure!(
            r.limits == Limits::from(a),
            "use the original budgets, model, endpoint, image and policies"
        );
        ensure!(
            r.phase == "checkpoint" || r.phase == "sealed",
            "unresolved operation or unknown usage ({}), cannot replay actions",
            r.phase
        );
        ensure!(r.stats.stop != "cancelled", "cancelled session is terminal");
        ensure!(
            r.stats.stop != "done" || a.task.is_some() || a.task_file.is_some(),
            "supply the follow-up request to continue a finished task"
        );
        ensure!(
            r.stats.turns < a.turns
                && r.stats.usage.input < a.max_input
                && r.stats.usage.output < a.max_output
                && r.stats.agent_ms < a.seconds * 1000,
            "original session budget exhausted"
        );
        let task = String::from_utf8(get(dir, "intent", &r.task)?)?;
        let patch = get(dir, "patch", &r.patch)?;
        Ok(Self {
            record: r,
            task,
            patch,
            source: dir.to_owned(),
            _lock: lock,
        })
    }
    pub fn restore(&self, s: &mut dyn Sandbox, base: &str) -> Result<()> {
        ensure!(base == self.record.stats.base, "base revision has changed");
        if !self.patch.is_empty() {
            sandbox::restore(s, &self.patch)?;
        }
        ensure!(
            sandbox::tree(s)? == self.record.tree,
            "restored workspace differs from checkpoint"
        );
        Ok(())
    }
    pub fn claim(&self, out: &Path) -> Result<()> {
        atomic(
            &self.source,
            "continued",
            out.canonicalize()?.as_os_str().as_encoded_bytes(),
        )
    }
}

pub fn replay(dir: &Path) -> Result<Record> {
    let mut prev = String::new();
    let mut last = None;
    let mut f = BufReader::new(File::open(dir.join("journal"))?);
    let mut row = Vec::new();
    for i in 0.. {
        row.clear();
        if f.read_until(b'\n', &mut row)? == 0 {
            break;
        }
        ensure!(
            row.pop() == Some(b'\n'),
            "truncated journal record at {}",
            i + 1
        );
        let (checksum, body) = row.split_at_checked(64).context("truncated journal")?;
        let actual = hash(body);
        ensure!(
            actual.as_bytes() == checksum,
            "journal checksum failed at {}",
            i + 1
        );
        let r: Record = serde_json::from_slice(body)?;
        ensure!(
            r.version == 1 && r.seq == i + 1 && prev == r.prev,
            "invalid record chain"
        );
        ensure!(
            matches!(
                r.phase.as_str(),
                "model" | "write" | "checkpoint" | "sealed" | "uncertain"
            ),
            "unsupported journal operation"
        );
        prev = actual;
        last = Some(r);
    }
    let r = last.context("no durable checkpoint")?;
    get(dir, "intent", &r.task)?;
    get(dir, "patch", &r.patch)?;
    Ok(r)
}

pub struct Journal {
    dir: PathBuf,
    log: File,
    _lease: Lease,
    prev: String,
    seq: u64,
    task: String,
    patch: String,
    tree: String,
    limits: Limits,
    pub uncertain: bool,
}
impl Journal {
    pub fn open(dir: &Path, a: &Args, task: &str) -> Result<Self> {
        let lease = Lease::acquire(File::create_new(dir.join("writer.lock"))?)?;
        let log = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(dir.join("journal"))?;
        let task = put(dir, "intent", task.as_bytes())?;
        sync_dir(dir)?;
        Ok(Self {
            dir: dir.into(),
            log,
            _lease: lease,
            prev: String::new(),
            seq: 0,
            task,
            patch: String::new(),
            tree: String::new(),
            limits: Limits::from(a),
            uncertain: false,
        })
    }
    pub fn task(&mut self, task: &str) -> Result<()> {
        self.task = put(&self.dir, "intent", task.as_bytes())?;
        Ok(())
    }
    pub fn record(&mut self, phase: &str, st: &Stats, reserved: u64) -> Result<()> {
        ensure!(
            !self.uncertain || phase == "uncertain",
            "uncertain side effect"
        );
        let v = serde_json::json!({"version":1,"seq":self.seq+1,"prev":self.prev,"task":self.task,"patch":self.patch,"tree":self.tree,"stats":st,"phase":phase,"reserved":reserved,"limits":self.limits});
        let body = serde_json::to_vec(&v)?;
        let sha = hash(&body);
        self.log.write_all(sha.as_bytes())?;
        self.log.write_all(&body)?;
        self.log.write_all(b"\n")?;
        self.log.sync_data()?;
        self.seq += 1;
        self.prev = sha;
        Ok(())
    }
    pub fn checkpoint(&mut self, s: &mut dyn Sandbox, st: &Stats) -> Result<()> {
        let tree = sandbox::tree(s)?;
        if self.tree != tree {
            let patch = if self.limits.read_only {
                Vec::new()
            } else {
                sandbox::patch(s, &st.base)?
            };
            ensure!(
                sandbox::tree(s)? == tree,
                "worktree changed during checkpoint"
            );
            self.patch = put(&self.dir, "patch", &patch)?;
            self.tree = tree;
        }
        self.record("checkpoint", st, 0)
    }
    pub fn seal(&mut self, st: &Stats, patch: &[u8]) -> Result<()> {
        ensure!(
            hash(patch) == self.patch,
            "final workspace differs from durable checkpoint"
        );
        self.record("sealed", st, 0)
    }
}
pub fn inspect(dir: &Path) -> Result<serde_json::Value> {
    let r = replay(dir)?;
    Ok(
        serde_json::json!({"seq":r.seq,"phase":r.phase,"reserved_output":r.reserved,"tree":r.tree,"patch":r.patch,"stats":r.stats,"continued":dir.join("continued").exists()}),
    )
}
pub fn send(dir: &Path, kind: &str, msg: &str) -> Result<()> {
    ensure!(
        dir.join("writer.lock").is_file() && !dir.join("summary.json").exists(),
        "not an active durable session"
    );
    ensure!(
        matches!(kind, "pause" | "cancel" | "steer"),
        "invalid request"
    );
    if kind == "steer" {
        ensure!(
            !msg.trim().is_empty() && msg.len() <= 32000,
            "provide a short new instruction"
        );
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(msg.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(dir.join(kind))
        .context("request already queued")?;
    sync_dir(dir)
}
pub enum Control {
    Pause,
    Cancel,
    Steer(String),
}
pub fn pending(dir: &Path) -> Result<Option<Control>> {
    if dir.join("cancel").try_exists()? {
        return Ok(Some(Control::Cancel));
    }
    if dir.join("pause").try_exists()? {
        return Ok(Some(Control::Pause));
    }
    match fs::read_to_string(dir.join("steer")) {
        Ok(t) if !t.trim().is_empty() && t.len() <= 32000 => Ok(Some(Control::Steer(t))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => bail!("invalid instruction file"),
    }
}

/// Explicit host-side operation. The target is always supplied by the caller.
/// No arguments, aliases or commands from sandbox output are ever executed.
pub fn apply_patch(dir: &Path, repo: &Path, confirm: bool) -> Result<()> {
    use std::process::Command;
    let summary: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("summary.json"))?)?;
    ensure!(
        summary["artifact"] == "exported",
        "an exported patch is required"
    );
    let patch = fs::read(dir.join("change.patch"))?;
    ensure!(
        !patch.is_empty() && patch.len() <= 6291456 && summary["patch_sha256"] == hash(&patch),
        "patch has changed"
    );
    let git = || {
        let mut c = Command::new("git");
        c.current_dir(repo).args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ]);
        c
    };
    let check = |cmd: &[&str]| -> Result<String> {
        let out = git().args(cmd).output()?;
        ensure!(out.status.success(), "could not verify target");
        Ok(String::from_utf8(out.stdout)?)
    };
    ensure!(
        check(&["rev-parse", "--show-prefix"])?.trim().is_empty(),
        "target must be a Git repository root"
    );
    ensure!(
        summary["base"] == check(&["rev-parse", "--verify", "HEAD"])?.trim(),
        "target HEAD mismatch"
    );
    ensure!(
        check(&["status", "--porcelain", "--untracked-files=all"])?.is_empty(),
        "dirty target, leaving patch untouched"
    );
    let mut tmp = tempfile::NamedTempFile::new()?;
    tmp.write_all(&patch)?;
    tmp.flush()?;
    ensure!(
        git()
            .args(["apply", "--check", "--binary", "--index"])
            .arg(tmp.path())
            .status()?
            .success(),
        "patch cannot be applied cleanly"
    );
    ensure!(
        git()
            .args(["apply", "--stat"])
            .arg(tmp.path())
            .status()?
            .success(),
        "cannot summarize patch"
    );
    if confirm {
        ensure!(
            git()
                .args(["apply", "--binary"])
                .arg(tmp.path())
                .status()?
                .success(),
            "patch application failed"
        );
    } else {
        eprintln!("Checked only. Inspect the patch and add --confirm to apply without committing.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    fn args() -> Args {
        Args::try_parse_from([
            "x",
            "--stdio",
            "--base-url",
            "http://localhost",
            "--model",
            "mock",
            "task",
        ])
        .unwrap()
    }
    #[test]
    fn pending_model_and_unknown_write_never_replayed() {
        for phase in ["model", "write", "uncertain"] {
            let dir = tempfile::tempdir().unwrap();
            let p = dir.path();
            let a = args();
            let mut j = Journal::open(p, &a, "user request").unwrap();
            j.patch = put(p, "patch", &[]).unwrap();
            j.record(phase, &Stats::default(), 800).unwrap();
            assert!(Resume::load(p, &a).is_err());
            drop(j);
            assert_eq!(inspect(p).unwrap()["reserved_output"], 800);
            assert!(Resume::load(p, &a).is_err());
        }
    }
    #[test]
    fn missing_blob_budget_change_and_double_resume() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let mut a = args();
        let mut j = Journal::open(p, &a, "task").unwrap();
        j.patch = put(p, "patch", b"content").unwrap();
        let f = p.join(format!("patch-{}", j.patch));
        j.record("checkpoint", &Stats::default(), 0).unwrap();
        drop(j);
        a.max_output += 100;
        assert!(Resume::load(p, &a).is_err());
        a.max_output -= 100;
        let first = Resume::load(p, &a).unwrap();
        assert!(Resume::load(p, &a).is_err());
        drop(first);
        fs::remove_file(f).unwrap();
        assert!(replay(p).is_err());
    }
}

#[cfg(test)]
#[test]
fn reject_incomplete_record_even_with_valid_body() {
    use clap::Parser;
    let a = Args::try_parse_from([
        "x",
        "--stdio",
        "--base-url",
        "http://localhost",
        "--model",
        "mock",
        "task",
    ])
    .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path();
    let mut session = Journal::open(dir, &a, "task").unwrap();
    session.patch = put(dir, "patch", b"content").unwrap();
    session.record("checkpoint", &Stats::default(), 0).unwrap();
    drop(session);
    replay(dir).unwrap();
    let f = OpenOptions::new()
        .write(true)
        .open(dir.join("journal"))
        .unwrap();
    f.set_len(f.metadata().unwrap().len() - 1).unwrap();
    assert!(replay(dir).is_err());
}
