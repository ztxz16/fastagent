use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r#"'\''"#))
}

#[derive(Debug, Deserialize)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
}
impl Output {
    pub fn success(self) -> Result<String> {
        if self.code != 0 {
            bail!(
                "command exited {}: {}",
                self.code,
                self.stderr.chars().take(350).collect::<String>()
            );
        }
        Ok(self.stdout)
    }
}

#[derive(Serialize)]
struct Request<'a> {
    op: &'static str,
    command: &'a str,
    timeout: u64,
}

pub trait Sandbox {
    fn run(&mut self, command: &str, timeout: u64) -> Result<Output>;
}

/// Every potentially mutating tool call is wrapped once. If any request loses
/// its response, the controller may already have applied the change. This is a
/// transport fact, independent of the wording of any tool error.
pub(crate) struct Observed<'a> {
    pub inner: &'a mut dyn Sandbox,
    pub unknown: bool,
}
impl Sandbox for Observed<'_> {
    fn run(&mut self, cmd: &str, timeout: u64) -> Result<Output> {
        ensure!(!self.unknown, "earlier operation outcome is unknown");
        let r = self.inner.run(cmd, timeout);
        self.unknown = match &r {
            Err(_) => true,
            Ok(out) => out.code == 125,
        };
        r
    }
}

/// A trusted container controller holds stdin/stdout. Tool output is never
/// interpreted as a second request. No local fallback if the channel fails.
pub struct Bridge;
impl Sandbox for Bridge {
    fn run(&mut self, command: &str, timeout: u64) -> Result<Output> {
        let req = Request {
            op: "exec",
            command,
            timeout,
        };
        let mut out = io::stdout().lock();
        serde_json::to_writer(&mut out, &req)?;
        out.write_all(b"\n")?;
        out.flush()?;
        let mut buf = vec![];
        io::stdin()
            .lock()
            .take(16 << 20)
            .read_until(b'\n', &mut buf)?;
        ensure!(
            buf.last() == Some(&b'\n'),
            "container bridge disconnected or oversized response"
        );
        Ok(serde_json::from_slice(&buf)?)
    }
}

pub struct Docker {
    id: String,
    runtime: String,
}
/// Transfer one shallow Git revision, preserving executable bits, paths
/// covered by export-ignore and the actual base commit. No host mounts.
fn send_snapshot(repo: &Path, base: &str, mut receiver: Command) -> Result<()> {
    let mut list = Command::new("git")
        .current_dir(repo)
        .args([
            "rev-list",
            "--objects",
            "--no-object-names",
            "--max-count=1",
            base,
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut pack = Command::new("git")
        .current_dir(repo)
        .args(["pack-objects", "--stdout", "--quiet", "--threads=2"])
        .stdin(list.stdout.take().unwrap())
        .stdout(Stdio::piped())
        .spawn()?;
    let unpack = receiver.stdin(pack.stdout.take().unwrap()).status();
    drop(receiver);
    let compressed = pack.wait()?;
    let listed = list.wait()?;
    ensure!(
        unpack?.success() && compressed.success() && listed.success(),
        "cannot transfer Git snapshot"
    );
    Ok(())
}
fn checkout(base: &str) -> Result<String> {
    ensure!(
        matches!(base.len(), 40 | 64) && base.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid HEAD"
    );
    let kind = if base.len() == 40 { "sha1" } else { "sha256" };
    Ok(format!(
        "set -e; test -z \"$(ls -A)\" || {{ echo 'image must have an empty /workspace' >&2; exit 1; }}; git init -q --object-format={kind}; git unpack-objects -q; echo {base} > .git/shallow; git -c advice.detachedHead=false checkout --detach -q {base}"
    ))
}
impl Drop for Docker {
    fn drop(&mut self) {
        if !Command::new(&self.runtime)
            .args(["rm", "-f", &self.id])
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            eprintln!("cleanup required for {}", self.id);
        }
    }
}
impl Docker {
    pub fn snapshot(runtime: &str, image: &str, repo: &Path) -> Result<Self> {
        ensure!(
            !image.starts_with('-') && !image.is_empty(),
            "invalid image"
        );
        let status = Command::new("git")
            .current_dir(repo)
            .args(["status", "--porcelain=v1", "--untracked-files=normal"])
            .output()?;
        ensure!(
            status.status.success() && status.stdout.is_empty(),
            "use a clean, committed Git checkout for --image"
        );
        let root = Command::new("git")
            .current_dir(repo)
            .args(["rev-parse", "--show-prefix"])
            .output()?;
        ensure!(
            root.status.success() && root.stdout == b"\n",
            "run from repository root"
        );
        let head = Command::new("git")
            .current_dir(repo)
            .args(["rev-parse", "--verify", "HEAD"])
            .output()?;
        ensure!(head.status.success(), "a committed HEAD is required");
        let base = std::str::from_utf8(&head.stdout)?.trim();
        let init = checkout(base)?;
        let id = format!("fastagent-{}", uuid::Uuid::new_v4().simple());
        let run=Command::new(runtime).args(["run","--rm","-d","--pull=never","--name",&id,
            "--network=none","--cap-drop=ALL","--security-opt=no-new-privileges",
            "--pids-limit=512","--cpus=2","--memory=4g","-w","/workspace","--user","0:0",
            "--entrypoint","/bin/sh",image,"-c","exec sleep 86400"]).output()
            .context("need Docker/Podman and a local image with sh, git, coreutils and project dependencies")?;
        ensure!(
            run.status.success(),
            "container creation failed: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let sandbox = Self {
            id,
            runtime: runtime.into(),
        };
        let mut receiver = Command::new(runtime);
        receiver.args(["exec", "-i", &sandbox.id, "/bin/sh", "-c", &init]);
        send_snapshot(repo, base, receiver)?;
        Ok(sandbox)
    }
}
impl Sandbox for Docker {
    fn run(&mut self, command: &str, timeout: u64) -> Result<Output> {
        let mut stdout = tempfile::tempfile()?;
        let mut stderr = tempfile::tempfile()?;
        let mut proc = Command::new(&self.runtime)
            .args(["exec", &self.id, "/bin/sh", "-c", command])
            .stdin(Stdio::null())
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?)
            .spawn()?;
        let start = Instant::now();
        let code = loop {
            if let Some(s) = proc.try_wait()? {
                break s.code().unwrap_or(125);
            }
            if start.elapsed() >= Duration::from_secs(timeout + 5) {
                let _ = proc.kill();
                let _ = proc.wait();
                bail!("container runtime timed out");
            }
            std::thread::sleep(Duration::from_millis(5))
        };
        fn read(f: &mut std::fs::File) -> Result<String> {
            use std::io::Seek;
            f.rewind()?;
            let mut b = vec![];
            f.take(12 << 20).read_to_end(&mut b)?;
            ensure!(b.len() < 12 << 20, "oversize command output");
            Ok(String::from_utf8_lossy(&b).into_owned())
        }
        Ok(Output {
            code,
            stdout: read(&mut stdout)?,
            stderr: read(&mut stderr)?,
        })
    }
}

pub fn init(s: &mut dyn Sandbox) -> Result<(String, String)> {
    let r=s.run("git rev-parse HEAD && git status --porcelain -uno && command -v timeout >/dev/null && command -v sha256sum >/dev/null && command -v base64 >/dev/null",30)?.success()?;
    let base = r.trim().to_owned();
    ensure!(
        matches!(base.len(), 40 | 64) && base.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected clean Git worktree and GNU coreutils"
    );
    let context=s.run("pwd; printf 'Installed commands: '; for x in python3 pytest node npm pnpm yarn deno go cargo make git rg; do if command -v $x >/dev/null; then printf '%s ' $x; fi; done; echo; printf 'Top level:\\n'; ls -A | grep -v '^\\.git$' | head -65; if [ -f AGENTS.md ]; then printf '\\nAGENTS.md (first 5000 bytes):\\n'; head -c 5000 AGENTS.md; fi",12)?.success()?;
    Ok((base, context))
}

/// Use a private Git index. Staging changes must not alter the model's view.
pub const TREE: &str = r#"na_tree() (
 set -e
 if [ -n "$na_index" ]; then idx=$na_index; else
    idx=$(mktemp) || exit 1
    trap 'rm -f "$idx" "$idx.lock"' EXIT
 fi
 if test -f .git/index; then cp .git/index "$idx"; else cp "$(git rev-parse --git-path index)" "$idx"; fi
 export GIT_INDEX_FILE="$idx"
 git -c core.fsmonitor=false add -A >/dev/null 2>&1 || exit 1
 git write-tree
)"#;

pub fn tree(s: &mut dyn Sandbox) -> Result<String> {
    let x = s
        .run(&format!("na_index=''\n{TREE}\nna_tree"), 20)?
        .success()?;
    let x = x.trim();
    ensure!(
        matches!(x.len(), 40 | 64) && x.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid tree"
    );
    Ok(x.into())
}

/// Restore only in the disposable sandbox. Never apply model output to a host implicitly.
pub fn restore(s: &mut dyn Sandbox, patch: &[u8]) -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    ensure!(patch.len() <= 6291456, "oversized checkpoint");
    let p = format!("./.fastagent-{}.patch", uuid::Uuid::new_v4().simple());
    let mut init = "set -C; ";
    let mut op = ">";
    for chunk in patch.chunks(32000) {
        let data = STANDARD.encode(chunk);
        s.run(
            &format!("{init}printf '%s' '{data}'|base64 -d {op} {p}"),
            15,
        )?
        .success()?;
        init = "";
        op = ">>";
    }
    let expected = crate::store::hash(patch);
    let script = format!(
        r#"set -e
trap 'rm -f -- {p}' EXIT
test "$(sha256sum < {p} | cut -d' ' -f1)" = {expected}
git apply --check --binary {p}
git apply --binary {p}"#
    );
    s.run(&script, 60)?.success()?;
    Ok(())
}

pub fn patch(s: &mut dyn Sandbox, base: &str) -> Result<Vec<u8>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    ensure!(
        !base.is_empty() && base.bytes().all(|n| n.is_ascii_hexdigit()),
        "invalid base"
    );
    let script = format!(
        r#"set -e
tmp=$(mktemp)
idx=$(mktemp)
trap 'rm -f "$tmp" "$idx" "$idx.lock"' EXIT
cp "$(git rev-parse --git-path index)" "$idx"
export GIT_INDEX_FILE="$idx"
git add -A
git -c core.quotepath=true diff --no-ext-diff --no-textconv --binary --full-index --cached {base} -- > "$tmp"
[ "$(wc -c < "$tmp")" -le 6291456 ] || {{ echo 'patch larger than 6 MiB' >&2; exit 1; }}
base64 <"$tmp" | tr -d '\n'"#
    );
    let out = s.run(&script, 90)?.success()?;
    STANDARD
        .decode(out.trim())
        .context("invalid patch transport")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaping() {
        assert_eq!(quote("x'y"), "'x'\\''y'");
    }
    #[test]
    fn wrong_exit() {
        assert!(
            Output {
                stdout: "".into(),
                code: 1,
                stderr: "failed".into()
            }
            .success()
            .is_err()
        );
    }
    #[cfg(unix)]
    #[test]
    fn transfer_one_revision() {
        let repo = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        fn git(path: &Path, args: &[&str]) -> String {
            let r = Command::new("git")
                .args(args)
                .current_dir(path)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            String::from_utf8(r.stdout).unwrap().trim().to_owned()
        }
        let p = repo.path();
        git(p, &["init", "-q"]);
        for f in ["first", "second"] {
            std::fs::write(p.join(f), f).unwrap();
            std::fs::write(p.join(".gitattributes"), "first export-ignore\n").unwrap();
            git(p, &["add", "-A"]);
            git(
                p,
                &[
                    "-c",
                    "user.name=Agent",
                    "-c",
                    "user.email=agent@localhost",
                    "commit",
                    "-qm",
                    f,
                ],
            );
        }
        let head = git(p, &["rev-parse", "HEAD"]);
        let mut receiver = Command::new("sh");
        receiver
            .args(["-c", &checkout(&head).unwrap()])
            .current_dir(dest.path());
        send_snapshot(p, &head, receiver).unwrap();
        assert_eq!(head, git(dest.path(), &["rev-parse", "HEAD"]));
        assert_eq!(git(dest.path(), &["rev-list", "--count", "HEAD"]), "1");
        assert_eq!(git(dest.path(), &["status", "--porcelain"]), "");
        assert!(dest.path().join("first").is_file());
        assert!(checkout("HEAD; bad").is_err());
    }
}
