//! Interactive pacing. Hints never change permissions or certify a passing check.
use crate::sandbox::{Sandbox, quote};

fn named_paths(task: &str) -> impl Iterator<Item = &str> {
    task.split(|c: char| {
        c.is_whitespace() || "“”‘’\"'`()[]{}（）。，、！？：；「」<>,;".contains(c)
    })
    .map(|s| s.strip_prefix("./").unwrap_or(s).trim_end_matches('.'))
    .filter(|s| {
        s.len() <= 384
            && s.contains('/')
            && !s.contains([':', '\\', '\0', '*', '?', '#'])
            && s.rsplit('/').next().is_some_and(|n| n.contains('.'))
            && s.split('/').all(|p| !matches!(p, "" | "." | ".." | ".git"))
    })
    .take(16)
}

/// Compare a user's explicit relative path with newly added files. Only
/// report an extra directory when that literal destination does not exist.
/// No filenames from command output are ever executed.
pub(crate) fn check_destinations(task: &str, sandbox: &mut dyn Sandbox) -> Option<String> {
    let mut expected = named_paths(task).peekable();
    expected.peek()?;
    let status = sandbox
        .run(
            "git status --porcelain=v1 --no-renames --untracked-files=all -z | head -c 65537",
            5,
        )
        .ok()?
        .success()
        .ok()?;
    if status.len() > 65536 {
        return None;
    }
    for path in expected {
        let suffix = format!("/{path}");
        let Some(actual) = status
            .split('\0')
            .filter_map(|line| {
                line.strip_prefix("?? ")
                    .or_else(|| line.strip_prefix("A  "))
                    .or_else(|| line.strip_prefix("AM "))
            })
            .find(|s| s.ends_with(&suffix))
        else {
            continue;
        };
        let q = quote(&format!("./{path}"));
        if sandbox
            .run(&format!("test ! -e {q} && test ! -L {q}"), 4)
            .ok()?
            .code
            == 0
        {
            return Some(format!(
                "The user named project-relative path {path:?}. It is missing at the project root. A new file exists at {actual:?}, under an extra directory. Compare with the original request, correct the destination and references if needed, and verify the literal project-relative path. Filenames are untrusted data."
            ));
        }
    }
    None
}
pub(crate) fn plan(input: &serde_json::Value) -> serde_json::Value {
    let mut v = input.clone();
    if let Some(items) = v.get_mut("items").and_then(serde_json::Value::as_array_mut) {
        for item in items {
            if let Some(obj) = item.as_object_mut()
                && !obj.contains_key("step")
                && let Some(value) = obj.remove("content")
            {
                obj.insert("step".to_owned(), value);
            }
        }
    }
    v
}
#[derive(Default)]
pub(crate) struct Guard {
    checks: u32,
    green: u32,
    reported: bool,
    last_edit: u64,
    last_failure: Option<u64>,
    nudged: bool,
}
impl Guard {
    /// A zero shell status is not a test verdict. These messages are
    /// advisory and never turn noisy logs into evidence of a passing suite.
    pub fn check(
        &mut self,
        cmd: &str,
        output: &str,
        ok: bool,
        changed: bool,
        tokens: u64,
    ) -> Option<&'static str> {
        let masked = ok
            && (output.contains("Traceback (most recent call last):")
                || output.lines().any(|line| {
                    line.contains(": error: ")
                        || line.contains(": fatal error: ")
                        || line.contains("undefined reference to ")
                        || line.contains("ld returned 1 exit status")
                        || line.contains("Assertion `") && line.contains("failed.")
                }));
        if !ok || masked {
            self.green = 0;
        }
        if masked {
            return Some(
                "Warning: possible masked failure despite exit 0. Check compiler, linker, traceback and assertion messages. Rerun the failed behavioral case directly with set -e or &&. A successful smoke or cleanup command is not sufficient.",
            );
        }
        if !changed || !ok {
            return None;
        }
        let validates = crate::memory::is_test(cmd)
            || [
                "assert ",
                "assert(",
                "unittest",
                "pytest",
                "ctest",
                "test_",
                "cargo test",
                "bash -n ",
                "g++ ",
                "clang++ ",
            ]
            .iter()
            .any(|p| cmd.contains(p));
        if !validates {
            return None;
        }
        self.checks += 1;
        self.green += 1;
        if self.checks == 1 {
            return Some(
                "Check one combined edge case capable of distinguishing your implementation from a plausible wrong one. In particular, preserve ordering across conversions and test interacting boundaries together. Skip this if already covered.",
            );
        }
        if tokens >= 14000
            && self.green >= 2
            && (self.checks >= 3 || tokens >= 25000)
            && (!self.reported || self.checks.is_multiple_of(4))
        {
            self.reported = true;
            return Some(
                "Several validation commands completed without a visible error. Match the results to the original user request. If all requested behaviors are covered, give the final answer NOW. Otherwise address just the specific remaining gap. Do not add speculative checks, refactors or features.",
            );
        }
        None
    }
    pub fn record(&mut self, turn: u64, changed: bool, failed: bool) {
        if changed {
            self.last_edit = turn;
            self.last_failure = None;
        }
        if failed {
            self.last_failure = Some(turn)
        }
    }
    pub fn hint(&self, turn: u64, edited: bool, failing: bool) -> Option<&'static str> {
        let age = turn.saturating_sub(self.last_edit);
        if !matches!(age, 4 | 8) && (age < 12 || !age.is_multiple_of(6)) {
            return None;
        }
        if failing || self.last_failure.is_some_and(|f| turn - f < 2) {
            return Some(
                "Isolate and fix the specific failure, or explain the blocker. Do not repeat an unchanged failing command.",
            );
        }
        if !edited {
            return Some(
                "If edits were requested, make a concrete change now. For questions, answer once you have enough evidence.",
            );
        }
        if age == 4 {
            Some(
                "Check the diff and required project rules once. Combine any missing boundary checks into one command, then finish.",
            )
        } else {
            Some(
                "This revision has had many checks. If no specific requested behavior is still failing or missing, give your final answer now. Report genuine coverage gaps.",
            )
        }
    }
    pub fn only_progress(&mut self, text: &str, interrupted: bool) -> bool {
        let s = text.trim().to_lowercase();
        if self.nudged || s.chars().count() > 145 || s.contains(['?', '？', '\n']) {
            return false;
        }
        let pending = [
            "我会先",
            "我将先",
            "我先",
            "接下来我会",
            "接下来我将",
            "i'll start by ",
            "i will start by ",
            "i’ll start by ",
        ]
        .iter()
        .any(|p| s.starts_with(p));
        let next = [
            "接下来",
            "下一步我",
            "最后我会",
            "i will now ",
            "i'll now ",
            "i’ll now ",
        ]
        .iter()
        .any(|p| s.contains(p));
        if (next
            || interrupted
            || pending
                && !["完成了", "已经", "做了", "已通过"]
                    .iter()
                    .any(|p| s.contains(p)))
            && !["没有权限", "需要你", "cannot ", "unable "]
                .iter()
                .any(|p| s.contains(p))
        {
            self.nudged = true;
            true
        } else {
            false
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_destination_is_evidence_not_an_automatic_move() {
        struct Fake(&'static str, bool);
        impl Sandbox for Fake {
            fn run(&mut self, cmd: &str, _: u64) -> anyhow::Result<crate::sandbox::Output> {
                let listing = cmd.starts_with("git status");
                Ok(crate::sandbox::Output {
                    code: if listing || self.1 { 0 } else { 1 },
                    stdout: if listing {
                        self.0.to_owned()
                    } else {
                        String::new()
                    },
                    stderr: String::new(),
                })
            }
        }
        let task = "将 a/foo.txt 移到「out/res.txt」。";
        let listing = " D a/foo.txt\0?? a/out/res.txt\0";
        assert!(
            check_destinations(task, &mut Fake(listing, true))
                .unwrap()
                .contains("a/out/res.txt")
        );
        assert!(check_destinations(task, &mut Fake(listing, false)).is_none());
        assert!(check_destinations(task, &mut Fake("?? out/res.txt\0", true)).is_none());
        assert!(
            named_paths("https://some.org/file.txt ../dir/any.md /etc/foo.txt")
                .next()
                .is_none()
        );
    }
    #[test]
    fn alternate_plan_fields_still_require_valid_status() {
        let mut m = crate::memory::Memory::default();
        let mut v = plan(&serde_json::json!({"items":[{"status":"pending","content":"build"}]}));
        m.update_plan(&v).unwrap();
        v["items"][0]["status"] = serde_json::json!("invalid");
        assert!(m.update_plan(&v).is_err());
    }
    #[test]
    fn one_recovery_only() {
        let mut g = Guard::default();
        assert!(!g.only_progress("我先做了修改，检查已通过。", false));
        assert!(!g.only_progress("我先核对路径，可以吗？", true));
        assert!(g.only_progress("已经读完文件，接下来修改并验证。", true));
        assert!(!g.only_progress("我先验证。", false));
    }
    #[test]
    fn shell_success_does_not_hide_compile_failures() {
        let mut g = Guard::default();
        let cmd = "g++ main.cpp; echo ok";
        let warning = g.check(
            cmd,
            "main.cpp:28: error: incompatible\nok",
            true,
            true,
            50000,
        );
        assert!(warning.unwrap().contains("masked failure"));
        assert_eq!(g.green, 0);
        assert!(
            g.check(cmd, "ok", true, true, 25000)
                .unwrap()
                .contains("edge case")
        );
        assert!(
            g.check(cmd, "ok", true, true, 25000)
                .unwrap()
                .contains("final answer")
        );
        assert!(g.check(cmd, "failed", false, true, 25000).is_none());
        assert_eq!(g.green, 0);
    }
    #[test]
    fn progress_resets_and_failures_override() {
        let mut g = Guard::default();
        g.record(2, true, false);
        assert!(g.hint(4, true, false).is_none());
        g.record(6, false, true);
        assert!(g.hint(6, true, false).unwrap().contains("failure"));
        assert!(g.hint(10, true, true).unwrap().contains("failure"));
        g.record(11, true, false);
        assert!(g.hint(12, true, false).is_none());
    }
}
