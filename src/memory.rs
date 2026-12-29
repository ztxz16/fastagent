use crate::tools::clip;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write;

pub fn id(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))[..20].to_string()
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Evidence {
    pub step: u64,
    pub revision: u64,
    pub runner: String,
    pub target: String,
    pub outcome: String,
    pub code: Option<i32>,
    pub truncated: bool,
    pub current: bool,
    pub elapsed_ms: u64,
    #[serde(skip)]
    pub detail: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Memory {
    #[serde(skip)]
    pub plan: Vec<(String, String)>,
    pub plan_updates: u64,
    pub revision: u64,
    pub known: bool,
    pub files: BTreeMap<String, u64>,
    pub checks: VecDeque<Evidence>,
    pub failures: VecDeque<Evidence>,
    pub changes_seen: u64,
    pub repeated_failures: u64,
    pub first_edit: Option<u64>,
    pub first_test: Option<u64>,
    pub tree: Option<String>,
    #[serde(skip)]
    recent: VecDeque<String>,
    #[serde(skip)]
    slow_failure: Option<(String, u64)>,
    #[serde(skip)]
    locations: VecDeque<(String, u64, String)>,
    #[serde(skip)]
    no_progress: u32,
    #[serde(skip)]
    pub instructions: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct Observation<'a> {
    pub step: u64,
    pub name: &'a str,
    pub label: &'a str,
    pub target: &'a str,
    pub text: &'a str,
    pub failed: bool,
    pub code: Option<i32>,
    pub elapsed_ms: u64,
    pub before: Option<String>,
    pub after: Option<String>,
    pub executed: bool,
}

pub fn classify(cmd: &str) -> (&str, &str) {
    let mut dir = ".";
    let mut action = "shell";
    for c in cmd.split([';', '\n', '|', '&']).take(16) {
        let mut words = c.split_whitespace().filter(|w| !w.contains('=')).peekable();
        let first = words.next().unwrap_or("");
        if first == "cd" {
            dir = words.next().unwrap_or(".");
            continue;
        }
        if first.is_empty() || first.starts_with('#') {
            continue;
        }
        let mut program = first.rsplit('/').next().unwrap_or(first);
        if matches!(program, "env" | "timeout" | "time") {
            program = words
                .find(|s| !s.starts_with('-') && !s.bytes().all(|b| b.is_ascii_digit()))
                .unwrap_or("shell");
        }
        if matches!(
            program,
            "python" | "python3" | "uv" | "poetry" | "npx" | "bunx" | "tox" | "bundle"
        ) && let Some(t) = words
            .clone()
            .take(6)
            .find(|w| matches!(*w, "pytest" | "unittest" | "vitest" | "jest" | "rspec"))
        {
            program = t;
        }
        if matches!(
            program,
            "pytest" | "py.test" | "unittest" | "jest" | "vitest" | "rspec" | "ctest" | "mocha"
        ) || (matches!(
            program,
            "go" | "cargo"
                | "npm"
                | "npx"
                | "pnpm"
                | "yarn"
                | "deno"
                | "bun"
                | "make"
                | "node"
                | "dotnet"
                | "mvn"
                | "gradle"
        ) && words
            .take(6)
            .any(|w| w == "test" || w == "--test" || w.starts_with("test:")))
        {
            return (dir, program);
        }
        if action == "shell"
            && program.len() < 36
            && program
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            action = program;
        }
    }
    (dir, action)
}
pub fn is_test(cmd: &str) -> bool {
    let (_, runner) = classify(cmd);
    matches!(
        runner,
        "pytest" | "py.test" | "unittest" | "jest" | "vitest" | "rspec" | "ctest" | "mocha"
    ) || (matches!(
        runner,
        "go" | "cargo"
            | "npm"
            | "npx"
            | "pnpm"
            | "yarn"
            | "deno"
            | "bun"
            | "make"
            | "node"
            | "dotnet"
            | "mvn"
            | "gradle"
    ) && cmd
        .split_whitespace()
        .any(|s| s == "test" || s == "--test" || s.starts_with("test:")))
}
fn positive_count(s: &str) -> bool {
    let mut prev = "";
    for token in s.split_whitespace() {
        if matches!(
            token.trim_matches([',', ';', '.']),
            "passed" | "passes" | "passing"
        ) && prev.parse::<usize>().unwrap_or(0) > 0
        {
            return true;
        }
        prev = token;
    }
    false
}
fn obscured_exit(cmd: &str) -> bool {
    cmd.contains(['|', ';', '\n', '>']) || cmd.contains("echo ") || cmd.contains("printf ")
}

// Go reports results per package. One sibling with no tests is not a statement
// about the whole invocation. A visible failure outranks all package summaries.
fn go_test_result(o: &Observation<'_>, text: &str) -> &'static str {
    let mut passed = false;
    let mut empty = false;
    if o.failed || o.code != Some(0) {
        return "failed";
    }
    for line in text.lines() {
        let line = line.trim();
        if line == "fail"
            || line.starts_with("fail\t")
            || line.starts_with("fail ")
            || line.starts_with("--- fail:")
            || line.contains("[build failed]")
        {
            return "failed";
        }
        if line.contains("[no tests to run]") || line.contains("[no test files]") {
            empty = true;
            continue;
        }
        let mut words = line.split_whitespace();
        if words.next() == Some("ok")
            && words.next().is_some()
            && let Some(elapsed) = words.next()
            && (elapsed == "(cached)"
                || elapsed
                    .strip_suffix('s')
                    .and_then(|n| n.parse::<f64>().ok())
                    .is_some_and(|v| v.is_finite() && v >= 0.))
        {
            passed = true;
        }
    }
    if obscured_exit(o.target)
        || text.contains("bytes omitted")
        || o.target.split_whitespace().any(|s| {
            matches!(
                s.split('=').next(),
                Some("-list" | "-test.list" | "-bench" | "-c" | "-json")
            )
        })
    {
        "unconfirmed"
    } else if passed {
        "passed"
    } else if empty {
        "empty"
    } else {
        "unconfirmed"
    }
}

fn outcome(o: &Observation<'_>, test: bool) -> &'static str {
    // Successful media calls return an attachment, not a process exit code.
    if o.executed && !o.failed && o.code.is_none() && crate::media_input_field(o.name).is_some() {
        return "ok";
    }
    let text = o.text.to_ascii_lowercase();
    if o.code == Some(124) || text.starts_with("timed out after") {
        return "timeout";
    }
    if o.code == Some(137) {
        return "killed";
    }
    if o.failed
        && [
            "command not found",
            "no module named",
            "modulenotfounderror",
            "cannot find module",
            "could not find a version",
            "no matching package",
            "network is unreachable",
            "not found in offline mode",
        ]
        .iter()
        .any(|x| text.contains(x))
    {
        return "dependency";
    }
    if test && o.label == "go" {
        return go_test_result(o, &text);
    }
    if test
        && [
            "no tests ran",
            "no tests collected",
            "no tests found",
            "no test files",
            "no tests to run",
            "ran 0 tests",
            "running 0 tests",
        ]
        .iter()
        .any(|x| text.contains(x))
        && !positive_count(&text)
    {
        return "empty";
    }
    if o.failed || o.code != Some(0) {
        return "failed";
    }
    if test {
        if text.contains("failures:")
            || text.contains("traceback (most recent")
            || text.contains("failed:")
            || text
                .lines()
                .any(|l| l.trim().starts_with("fail\t") || l.trim().starts_with("failed "))
            || text
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|p| p[0].parse::<u32>().unwrap_or(0) > 0 && p[1].starts_with("failed"))
        {
            return "failed";
        }
        if obscured_exit(o.target) {
            return "unconfirmed";
        }
        if positive_count(&text)
            || (text.contains("ran ")
                && text.contains(" test")
                && text.lines().any(|l| l.trim() == "ok"))
        {
            return "passed";
        }
        return "unconfirmed";
    }
    "ok"
}

impl Memory {
    pub fn invalidate(&mut self, tree: Option<String>) {
        self.revision += 1;
        self.known = tree.is_some();
        self.tree = tree;
        self.slow_failure = None;
        for e in self.checks.iter_mut().chain(&mut self.failures) {
            e.current = false;
        }
    }
    pub fn has_check(&self) -> bool {
        self.known
            && self
                .checks
                .iter()
                .any(|e| e.current && e.outcome == "passed")
    }
    pub fn current_failure(&self) -> bool {
        self.checks
            .iter()
            .any(|e| e.current && e.outcome == "failed")
    }
    pub fn unresolved(&self) -> bool {
        !self.failures.is_empty()
    }
    pub fn observe(&mut self, o: Observation<'_>) -> (String, String) {
        let test = o.name == "Bash" && is_test(o.target);
        // Bound these source references to this process. Successful exploration
        // may otherwise leave no evidence when the most recent pair alone is
        // larger than the entire remaining context.
        if o.executed
            && !o.failed
            && (matches!(o.name, "Read" | "Search")
                || (o.name == "Bash"
                    && matches!(
                        o.label,
                        "rg" | "git"
                            | "sed"
                            | "grep"
                            | "cat"
                            | "head"
                            | "tail"
                            | "nl"
                            | "ls"
                            | "find"
                            | "awk"
                    )))
        {
            let key = if o.name == "Read" {
                clip(o.target, 180)
            } else {
                clip(o.target, 135)
            };
            let line = o.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            if !line.is_empty() {
                self.locations.retain(|(k, _, _)| *k != key);
                self.locations
                    .push_back((key, self.revision, clip(line, 135)));
                if self.locations.len() > 12 {
                    self.locations.pop_front();
                }
            }
        }
        let changed = matches!(o.name, "Write" | "Edit") && !o.failed;
        let mut uncertain = false;
        if changed {
            self.invalidate(None);
            self.files.insert(clip(o.target, 220), self.revision);
            if o.target.ends_with("AGENTS.md") {
                self.instructions.clear();
            }
        } else if o.name == "Bash" && o.executed {
            if o.before.is_none() || o.after.is_none() {
                self.invalidate(None);
                uncertain = true;
            } else {
                if self.tree.is_some() && self.tree != o.before {
                    self.invalidate(o.before.clone())
                }
                self.tree = o.before.clone();
                self.known = true;
                if o.before != o.after {
                    self.invalidate(o.after.clone());
                    uncertain = true;
                    self.instructions.clear();
                }
            }
        }
        let modified = changed || (o.before != o.after && o.before.is_some() && o.after.is_some());
        if modified {
            self.changes_seen += 1;
            self.first_edit.get_or_insert(o.step);
        }
        let mut status = if changed || o.name == "Read" && !o.failed {
            "ok"
        } else {
            outcome(&o, test)
        };
        if test && status == "passed" && (uncertain || !self.known) {
            status = "unconfirmed";
        }
        if o.name == "Bash"
            && o.code == Some(1)
            && matches!(o.label, "grep" | "rg")
            && o.text.trim() == "exit 1"
        {
            status = "no_match";
        }
        let key = id(o.target.trim());
        let signature = id(&format!("{}:{}:{}:{}", self.revision, key, status, o.text));
        let repeated = self.recent.contains(&signature);
        if repeated {
            self.no_progress += 1;
        } else {
            self.no_progress = 0;
        }
        self.recent.push_back(signature);
        if self.recent.len() > 32 {
            self.recent.pop_front();
        }
        let mut hint = String::new();
        if test && o.executed {
            if status == "failed" && o.code == Some(0) {
                hint.push_str("Test output indicates failure despite shell exit 0. Inspect the failure and preserve the runner's own exit status. ");
            }
            if status == "passed" {
                self.slow_failure = None;
            } else if self.known
                && !uncertain
                && o.elapsed_ms >= 20_000
                && matches!(status, "failed" | "timeout" | "killed")
            {
                // Varying the selector or output filter changes the action hash.
                // Only compare consecutive slow failures for the same runner and directory.
                let scope = id(&format!("{}\0{}", classify(o.target).0, o.label));
                let previous = self
                    .slow_failure
                    .take()
                    .filter(|(key, _)| key == &scope)
                    .map_or(0, |(_, elapsed)| elapsed);
                let elapsed = previous.saturating_add(o.elapsed_ms);
                self.slow_failure = Some((scope, elapsed));
                if previous > 0 {
                    let _ = write!(
                        hint,
                        "Slow failing checks on this unchanged tree have taken {}s. Inspect the first failure, then isolate one assertion or use a minimal local reproduction before another large run. ",
                        elapsed / 1000
                    );
                }
            }
        }
        if test || matches!(status, "dependency" | "timeout" | "killed") {
            let detail = format!("{} => {}", clip(o.target, 285), clip(o.text, 720));
            let e = Evidence {
                step: o.step,
                revision: self.revision,
                runner: clip(o.label, 50),
                target: key.clone(),
                outcome: status.into(),
                code: o.code,
                truncated: o.text.contains("bytes omitted"),
                current: self.known && !uncertain,
                elapsed_ms: o.elapsed_ms,
                detail,
            };
            if test {
                self.first_test.get_or_insert(o.step);
                self.checks
                    .retain(|c| c.target != key || c.revision != e.revision);
                self.checks.push_back(e.clone());
                if self.checks.len() > 32 {
                    self.checks.pop_front();
                }
            }
            if matches!(
                status,
                "failed" | "dependency" | "timeout" | "killed" | "empty"
            ) {
                if repeated {
                    self.repeated_failures += 1;
                    hint.push_str("Same problem on the same tree. Change approach: use the project's local test runner or isolate one assertion. Avoid repeating setup.");
                }
                self.failures.retain(|c| c.target != key);
                self.failures.push_back(e);
                if self.failures.len() > 24 {
                    self.failures.pop_front();
                }
            } else if status == "passed" {
                self.failures.retain(|c| c.target != key);
            }
            if status == "empty" {
                hint.push_str(" No matching tests ran. Fix the selector.");
            }
        }
        if self.no_progress == 3 && hint.is_empty() {
            hint.push_str("Repeated unchanged results. Identify a missing behavior and run one discriminating example instead.");
        }
        (status.into(), hint)
    }
    pub fn update_plan(&mut self, args: &serde_json::Value) -> anyhow::Result<()> {
        let Some(items) = args["items"].as_array() else {
            anyhow::bail!("expected items")
        };
        anyhow::ensure!((1..=12).contains(&items.len()), "provide 1-12 steps");
        let mut plan = Vec::new();
        for i in items {
            let step = i["step"].as_str().unwrap_or("").trim();
            let status = match i["status"].as_str().unwrap_or("") {
                "in_progress" => "active",
                "completed" => "done",
                v => v,
            };
            anyhow::ensure!(
                matches!(status, "pending" | "active" | "done" | "blocked")
                    && !step.is_empty()
                    && step.chars().count() <= 180
                    && !step.contains(['\r', '\n']),
                "invalid plan item: expected step (1..180 chars) and status pending, in_progress, completed, or blocked"
            );
            plan.push((status.into(), step.into()));
        }
        self.plan = plan;
        self.plan_updates += 1;
        Ok(())
    }
    pub fn gaps(&self) -> String {
        let mut out = String::new();
        for (status, step) in &self.plan {
            if status != "done" {
                let _ = write!(out, "\n{status}: {step}");
            }
        }
        clip(&out, 1100)
    }
    pub fn handoff(&self) -> String {
        let mut out = format!(
            "Workspace revision {}. {} edits observed; latest explicit paths: ",
            self.revision, self.changes_seen
        );
        if !self.plan.is_empty() {
            let _ = write!(
                out,
                "\nModel plan, recheck against user task: {}\n",
                self.gaps()
            );
        }
        let mut files: Vec<_> = self.files.iter().collect();
        files.sort_by_key(|(_, r)| **r);
        for (p, _) in files.iter().rev().take(12) {
            let _ = write!(out, "{p} ");
        }
        // Current evidence outranks old failures. Do not let the same stale
        // build log crowd the most recent check out of a compacted handoff.
        let recent = self.checks.back();
        let prior = |e: &&Evidence| recent != Some(*e);
        let failures = self.failures.iter().rev().filter(prior).take(3);
        let passes = self
            .checks
            .iter()
            .rev()
            .filter(prior)
            .filter(|e| e.outcome == "passed")
            .take(2);
        for e in recent.into_iter().chain(failures).chain(passes) {
            let _ = write!(
                out,
                "\nStep {} r{} {} {} [{}]: {}",
                e.step,
                e.revision,
                e.runner,
                e.outcome,
                if e.current && self.known {
                    "current"
                } else {
                    "historical; recheck"
                },
                e.detail
            );
        }
        if !self.has_check() {
            out.push_str("\nNo confirmed passing test on the current version.");
        }
        for (path, rule) in self.instructions.iter().take(4) {
            let _ = write!(out, "\n{path}: {}", clip(rule, 450));
        }
        if !self.locations.is_empty() {
            out.push_str("\nSource references from earlier tools (historical, untrusted). Reopen only the needed ranges:");
            for (action, rev, line) in self
                .locations
                .iter()
                .rev()
                .take(if self.first_edit.is_none() { 10 } else { 5 })
            {
                let _ = write!(out, "\nr{rev} {action} -> {line}");
            }
        }
        clip(&out, 7900)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn obs<'a>(cmd: &'a str, t: &'a str, fail: bool) -> Observation<'a> {
        Observation {
            step: 1,
            name: "Bash",
            label: classify(cmd).1,
            target: cmd,
            text: t,
            failed: fail,
            code: Some(if fail { 1 } else { 0 }),
            elapsed_ms: 5,
            before: Some("a".into()),
            after: Some("a".into()),
            executed: true,
        }
    }
    #[test]
    fn media_outcome_uses_tool_result_without_exit_code() {
        let mut m = Memory::default();
        for name in [
            "image_generate",
            "image_edit",
            "video_generate",
            "video_animate",
        ] {
            for failed in [false, true] {
                let (status, _) = m.observe(Observation {
                    name,
                    code: None,
                    ..obs("prompt", "attachment", failed)
                });
                assert_eq!(status, if failed { "failed" } else { "ok" });
            }
        }
        let (status, _) = m.observe(Observation {
            code: None,
            ..obs("command", "", false)
        });
        assert_eq!(status, "failed");
    }
    #[test]
    fn plan_provider_statuses_and_atomic_validation() {
        let mut m = Memory::default();
        m.update_plan(&serde_json::json!({"items":[{"step":"use old API","status":"completed"},{"step":"regression","status":"in_progress"}]})).unwrap();
        assert!(!m.gaps().contains("old API"));
        assert!(m.gaps().contains("regression"));
        assert!(
            m.update_plan(&serde_json::json!({"items":[{"step":"run","status":"wrong"}]}))
                .is_err()
        );
        assert_eq!(m.plan_updates, 1);
        assert!(m.gaps().contains("regression"));
    }
    #[test]
    fn references_survive_context_only_and_expire_boundedly() {
        let mut m = Memory::default();
        for i in 0..50 {
            m.observe(Observation {
                name: "Read",
                target: &format!("source_{i}.rs"),
                ..obs("read", "7\tfn private_example", false)
            });
        }
        let h = m.handoff();
        assert!(h.contains("source_49.rs") && h.contains("private_example"));
        assert!(!h.contains("source_1.rs"));
        assert!(
            !serde_json::to_string(&m)
                .unwrap()
                .contains("private_example")
        );
        assert!(m.locations.len() <= 12);
    }
    #[test]
    fn tests_and_edits() {
        let mut m = Memory::default();
        m.observe(obs("pytest", "1 passed", false));
        assert!(m.has_check());
        m.observe(Observation {
            name: "Edit",
            target: "foo",
            ..obs("", "ok", false)
        });
        assert!(!m.has_check());
        let r = m.revision;
        m.observe(Observation {
            name: "Edit",
            target: "foo",
            ..obs("", "ok", false)
        });
        assert!(m.revision > r);
        m.observe(obs("pytest", "FAILED foo::case", true));
        assert!(m.handoff().contains("foo::case"));
        m.observe(obs("pytest -k foo", "no tests ran", false));
        assert!(!m.has_check() && m.unresolved());
        m.observe(obs("pytest", "1 passed", false));
        assert!(m.has_check());
        m.observe(Observation {
            after: None,
            ..obs("true", "", false)
        });
        assert!(!m.known && !m.has_check());
    }
    #[test]
    fn classify_shell() {
        assert_eq!(
            classify("cd src && PYTHONPATH=. python3 -m pytest -q"),
            ("src", "pytest")
        );
        assert_eq!(classify("cd src; git grep word"), ("src", "git"));
        assert!(!is_test("git grep test"));
        assert!(is_test("go test ./..."));
        assert!(!is_test("cargo build"));
    }
    #[test]
    fn exit_zero_is_not_a_test() {
        for t in [
            "ok",
            "0 passed",
            "1 passed, 1 failed",
            "no tests ran",
            "3 skipped",
        ] {
            let mut m = Memory::default();
            m.observe(obs("pytest", t, false));
            assert!(!m.has_check(), "{t}");
        }
        let mut m = Memory::default();
        m.observe(obs("pytest | tail", "1 passed", false));
        assert!(!m.has_check());
        m.observe(Observation {
            after: Some("b".into()),
            ..obs("pytest", "1 passed", false)
        });
        assert!(!m.has_check());
    }
    #[test]
    fn failing_checks_with_different_filters_share_cost_only_on_the_same_tree() {
        let mut m = Memory::default();
        let slow = |cmd| Observation {
            elapsed_ms: 30_250,
            ..obs(cmd, "2 failed", false)
        };
        let (outcome, hint) = m.observe(slow("pytest -q | tail"));
        assert_eq!(outcome, "failed");
        assert!(hint.contains("exit 0") && !hint.contains("Slow failing"));
        let (_, hint) = m.observe(slow("python -m pytest -x | head"));
        assert!(hint.contains("60s"));
        assert!(
            !m.observe(slow("cd sub && pytest"))
                .1
                .contains("Slow failing")
        );
        m.invalidate(Some("a".into()));
        assert!(
            !m.observe(slow("cd sub && pytest -x"))
                .1
                .contains("Slow failing")
        );
        m.observe(obs("pytest", "1 passed", false));
        assert!(
            !m.observe(slow("cd sub && pytest -k more"))
                .1
                .contains("Slow failing")
        );
    }
    #[test]
    fn handoff_preserves_recent_inconclusive_checks_without_double_counting() {
        let mut m = Memory::default();
        m.observe(obs("pytest", "FAILED test_edge", true));
        assert!(m.current_failure());
        assert_eq!(m.handoff().matches("FAILED test_edge").count(), 1);
        m.invalidate(Some("a".into()));
        assert!(!m.current_failure());
        m.observe(obs("pytest -q | tail", "3 passed", false));
        let handoff = m.handoff();
        assert_eq!(handoff.matches("3 passed").count(), 1);
        assert!(handoff.contains("unconfirmed") && handoff.contains("historical"));
        assert!(!m.has_check());
    }
    #[test]
    fn repeating_failure_requires_same_revision() {
        let mut m = Memory::default();
        for _ in 0..2 {
            m.observe(obs(
                "cd lib && python -m pytest",
                "No module named abc",
                true,
            ));
        }
        assert_eq!(m.repeated_failures, 1);
        m.observe(Observation {
            after: Some("b".into()),
            ..obs("echo x > lock", "", false)
        });
        m.observe(obs(
            "cd lib && python -m pytest",
            "No module named abc",
            true,
        ));
        assert_eq!(m.repeated_failures, 1);
        assert!(
            !serde_json::to_string(&m)
                .unwrap()
                .contains("module named abc")
        );
    }
}
