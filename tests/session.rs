//! Full executable, local mock provider, trusted scripted controller and disposable Git repos.
//! All tool proposals are constants in these tests. Never run model-generated commands here.
#![cfg(unix)]
use fastagent::store;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    process::{Command, Stdio},
    thread,
};

const BIN: &str = env!("CARGO_BIN_EXE_fastagent");

#[test]
fn cli_uses_fastagent_and_falls_back_to_legacy_settings() {
    let mut cmd = Command::new(BIN);
    cmd.arg("--help")
        .env_remove("FASTAGENT_MODEL")
        .env_remove("FASTAGENT_BASE_URL")
        .env("NAIVEAGENT_MODEL", "previous-model")
        .env("NAIVEAGENT_BASE_URL", "http://localhost:9201");
    let help = |cmd: &mut Command| {
        let result = cmd.output().unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    let old = help(&mut cmd);
    assert!(old.contains("Fast Agent") && old.contains("fastagent inspect"));
    assert!(old.contains("previous-model") && old.contains("localhost:9201"));
    let new = help(
        cmd.env("FASTAGENT_MODEL", "current-model")
            .env("FASTAGENT_BASE_URL", "http://localhost:9202"),
    );
    assert!(new.contains("current-model") && new.contains("localhost:9202"));
    assert!(!new.contains("previous-model") && !new.contains("localhost:9201"));
}
fn git(repo: &Path, words: &[&str]) {
    assert!(
        Command::new("git")
            .args(words)
            .current_dir(repo)
            .status()
            .unwrap()
            .success()
    );
}
fn setup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("a"), "alpha\n").unwrap();
    fs::create_dir(p.join("lib")).unwrap();
    fs::write(p.join("lib/AGENTS.md"), "Nested instructions").unwrap();
    fs::write(p.join("lib/doc"), "Query result\n").unwrap();
    git(p, &["init", "-q"]);
    git(p, &["add", "."]);
    git(
        p,
        &[
            "-c",
            "user.name=A",
            "-c",
            "user.email=a@example.org",
            "commit",
            "-qm",
            "base",
        ],
    );
    dir
}
fn request(listener: &TcpListener, reason: &str, content: Value) -> Value {
    request_with_input(listener, reason, content, 100)
}
fn request_with_input(
    listener: &TcpListener,
    reason: &str,
    content: Value,
    input_tokens: u64,
) -> Value {
    let (mut s, _) = listener.accept().unwrap();
    let mut input = BufReader::new(&mut s);
    let mut size = 0;
    loop {
        let mut line = String::new();
        assert!(input.read_line(&mut line).unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            size = n.trim().parse::<usize>().unwrap();
        }
    }
    let mut buf = vec![0; size];
    input.read_exact(&mut buf).unwrap();
    let r=json!({"stop_reason":reason,"content":content,"usage":{"input_tokens":input_tokens,"output_tokens":25}}).to_string();
    write!(s,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",r.len(),r).unwrap();
    serde_json::from_slice(&buf).unwrap()
}
fn run(
    repo: &Path,
    out: &Path,
    base: &str,
    args: &[&str],
    mut hook: impl FnMut(&str, &Path),
) -> Value {
    let mut c = Command::new(BIN)
        .args([
            "--stdio",
            "--model",
            "mock",
            "--durable",
            "--base-url",
            base,
            "--out",
        ])
        .arg(out)
        .args(args)
        .env("FASTAGENT_API_KEY", "synthetic-only-not-a-real-key")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = c.stdin.take().unwrap();
    for line in BufReader::new(c.stdout.take().unwrap()).lines() {
        let r: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let cmd = r["command"].as_str().unwrap();
        let x = Command::new("sh")
            .args(["-c", cmd])
            .current_dir(repo)
            .output()
            .unwrap();
        hook(cmd, out);
        writeln!(stdin,"{}",json!({"code":x.status.code().unwrap_or(1),"stdout":String::from_utf8_lossy(&x.stdout),"stderr":String::from_utf8_lossy(&x.stderr)})).unwrap();
    }
    assert!(c.wait().unwrap().success());
    serde_json::from_slice(&fs::read(out.join("summary.json")).unwrap()).unwrap()
}
fn write_call() -> Value {
    json!({"type":"tool_use","name":"Edit","input":{"file_path":"a","old_string":"alpha","new_string":"beta"},"id":"w"})
}
fn answer() -> Value {
    json!([{"type":"text","text":"finished"}])
}
fn api() -> (TcpListener, String) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    (l, url)
}
#[test]
fn pause_resume_and_replay() {
    let (l, url) = api();
    let repo = setup();
    let repo = repo.path();
    let tmp = tempfile::tempdir().unwrap();
    let first = tmp.path().join("first");
    let second = tmp.path().join("second");
    let server = thread::spawn(move || {
        request(
            &l,
            "tool_use",
            json!([{"type":"thinking","thinking":"never-persist"},write_call(),{"type":"tool_use","name":"Write","input":{"file_path":"never","content":"skip"},"id":"w2"}]),
        );
        let r = request(&l, "end_turn", answer());
        assert!(
            r["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("Restored previous")
        );
        assert_eq!(r["max_tokens"], 975);
    });
    let one = run(
        repo,
        &first,
        &url,
        &["--max-output", "1000", "do something"],
        |cmd, dir| {
            if cmd.contains("mv -f --") {
                store::send(dir, "pause", "").unwrap();
            }
        },
    );
    assert_eq!(one["stop"], "paused");
    assert!(!repo.join("never").exists());
    let a = store::inspect(&first).unwrap();
    assert_eq!(a, store::inspect(&first).unwrap());
    assert_eq!(a["phase"], "sealed");
    for f in fs::read_dir(&first).unwrap() {
        let data = fs::read(f.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&data).contains("never-persist"));
        assert!(!String::from_utf8_lossy(&data).contains("synthetic-only-not-a-real-key"));
    }
    git(repo, &["restore", "--", "a"]);
    let two = run(
        repo,
        &second,
        &url,
        &[
            "--max-output",
            "1000",
            "--resume-from",
            first.to_str().unwrap(),
        ],
        |_, _| {},
    );
    server.join().unwrap();
    assert_eq!(two["stop"], "done");
    assert_eq!(two["usage"]["output"], 50);
    assert_eq!(one["patch_sha256"], two["patch_sha256"]);
    assert_eq!(fs::read_to_string(repo.join("a")).unwrap(), "beta\n");
    assert!(first.join("continued").exists());
    let log = second.join("journal");
    let mut data = fs::read(&log).unwrap();
    data[81] ^= 1;
    fs::write(&log, data).unwrap();
    assert!(store::replay(&second).is_err());
}
#[test]
fn read_only_denies_shell_and_provides_refs() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        let r = request(
            &l,
            "tool_use",
            json!([
                {"type":"tool_use","name":"Bash","input":{"command":"echo fail > never"},"id":"b"},
                {"type":"tool_use","name":"Search","input":{"query":"Query"},"id":"s"},
                {"type":"tool_use","name":"Read","input":{"file_path":"lib/doc"},"id":"r"}
            ]),
        );
        assert!(
            r["tools"]
                .as_array()
                .unwrap()
                .iter()
                .all(|t| t["name"] == "Read" || t["name"] == "Search")
        );
        let r = request(&l, "end_turn", answer());
        let results = &r["messages"][2]["content"];
        assert_eq!(results[0]["is_error"], true);
        assert!(
            results[1]["content"]
                .as_str()
                .unwrap()
                .contains("lib/doc:1")
        );
        assert!(
            results[2]["content"]
                .as_str()
                .unwrap()
                .contains("Nested instructions")
        );
    });
    let s = run(
        repo.path(),
        &tmp.path().join("run"),
        &url,
        &["--read-only", "find Query"],
        |_, _| {},
    );
    server.join().unwrap();
    assert_eq!(s["artifact"], "not_required");
    assert!(!repo.path().join("never").exists());
}
#[test]
fn partial_model_turn_does_not_write() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || request(&l, "max_tokens", json!([write_call()])));
    let s = run(
        repo.path(),
        &tmp.path().join("run"),
        &url,
        &["task"],
        |_, _| {},
    );
    server.join().unwrap();
    assert_eq!(s["stop"], "incomplete");
    assert_eq!(s["tools"], 0);
    assert_eq!(
        fs::read_to_string(repo.path().join("a")).unwrap(),
        "alpha\n"
    );
}
#[test]
fn steer_cancels_stale_batch() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        request(
            &l,
            "tool_use",
            json!([{"type":"tool_use","name":"Read","input":{"file_path":"a"},"id":"r"},write_call()]),
        );
        let r = request(&l, "end_turn", answer());
        assert!(
            r["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("leave a alone")
        );
    });
    let s = run(
        repo.path(),
        &tmp.path().join("run"),
        &url,
        &["task"],
        |cmd, dir| {
            if cmd.contains("awk ") {
                store::send(dir, "steer", "leave a alone").unwrap();
            }
        },
    );
    server.join().unwrap();
    assert_eq!(s["intent_version"], 1);
    assert_eq!(s["patch_bytes"], 0);
}

#[test]
fn reads_batched_with_guarded_edits_and_clean_apply() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("agent");
    let server = thread::spawn(move || {
        request(
            &l,
            "tool_use",
            json!([
                {"type":"tool_use","name":"Read","id":"a","input":{"file_path":"a"}},
                {"type":"tool_use","name":"Read","id":"b","input":{"file_path":"lib/doc"}},
                {"type":"tool_use","name":"Bash","id":"modify","input":{"command":"printf 'alpha gamma\\n' > a"}},
                write_call()
            ]),
        );
        let req = request(&l, "end_turn", answer());
        let r = &req["messages"][2]["content"];
        assert_eq!(r[0]["tool_use_id"], "a");
        assert_eq!(r[1]["tool_use_id"], "b");
        assert_eq!(r[3]["is_error"], true);
        assert!(r[3]["content"].as_str().unwrap().contains("file changed"));
    });
    let res = run(repo.path(), &out, &url, &["task"], |_, _| {});
    server.join().unwrap();
    assert_eq!(res["grouped_reads"], 1);
    assert!(store::apply_patch(&out, repo.path(), true).is_err());
    git(repo.path(), &["restore", "--", "a"]);
    store::apply_patch(&out, repo.path(), false).unwrap();
    assert_eq!(
        fs::read_to_string(repo.path().join("a")).unwrap(),
        "alpha\n"
    );
    store::apply_patch(&out, repo.path(), true).unwrap();
    assert_eq!(
        fs::read_to_string(repo.path().join("a")).unwrap(),
        "alpha gamma\n"
    );
    git(repo.path(), &["restore", "--", "a"]);
    fs::write(out.join("change.patch"), "invalid").unwrap();
    assert!(store::apply_patch(&out, repo.path(), true).is_err());
}
#[test]
fn cancel_skips_pending_writes() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        request(
            &l,
            "tool_use",
            json!([{"type":"tool_use","name":"Read","input":{"file_path":"a"},"id":"r"},write_call()]),
        )
    });
    let s = run(
        repo.path(),
        &tmp.path().join("run"),
        &url,
        &["task"],
        |cmd, dir| {
            if cmd.contains("awk ") {
                store::send(dir, "cancel", "").unwrap();
            }
        },
    );
    server.join().unwrap();
    assert_eq!(s["stop"], "cancelled");
    assert_eq!(s["tools"], 1);
    assert_eq!(s["patch_bytes"], 0);
}

#[test]
fn binary_mode_and_deletion_survive_checkpoint() {
    use std::os::unix::fs::PermissionsExt;
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("session");
    let server = thread::spawn(move || {
        request(
            &l,
            "tool_use",
            json!([{"type":"tool_use","id":"a","name":"Bash","input":{"command":"printf 'abc\\000\\377\\001' > lib/image && chmod +x lib/image && rm -- a && printf 'extra\\n' > lib/extra"}}]),
        );
        request(&l, "end_turn", answer());
        request(&l, "end_turn", answer());
    });
    let s = run(repo.path(), &out, &url, &["change files"], |_, _| {});
    assert_eq!(s["artifact"], "exported");
    let second = tmp.path().join("second");
    let dest = tmp.path().join("dest");
    git(
        repo.path(),
        &["clone", "-q", "--no-local", ".", dest.to_str().unwrap()],
    );
    let r = run(
        &dest,
        &second,
        &url,
        &["--resume-from", out.to_str().unwrap(), "check it"],
        |_, _| {},
    );
    server.join().unwrap();
    assert_eq!(r["patch_sha256"], s["patch_sha256"]);
    assert!(!dest.join("a").exists());
    assert_eq!(fs::read(dest.join("lib/image")).unwrap(), b"abc\0\xff\x01");
    assert_ne!(
        fs::metadata(dest.join("lib/image"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111,
        0
    );
    assert_eq!(fs::read(dest.join("lib/extra")).unwrap(), b"extra\n");
    assert!(
        Command::new("git")
            .args(["diff", "--cached", "--quiet"])
            .current_dir(&dest)
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn oversized_required_task_never_reaches_provider() {
    let repo = setup();
    let out = tempfile::tempdir().unwrap();
    let large = "x".repeat(24000);
    let s = run(
        repo.path(),
        &out.path().join("job"),
        "http://127.0.0.1:1",
        &["--context", "4096", &large],
        |_, _| {},
    );
    assert_eq!(s["stop"], "context_limit");
    assert_eq!(s["turns"], 0);
    assert_eq!(s["tools"], 0);
}
#[test]
fn context_rollover_keeps_stale_failure_without_unpaired_results() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        request(
            &l,
            "tool_use",
            json!([{"type":"tool_use","id":"f","name":"Bash","input":{"command":"pytest() { echo FAILED_ASSERTION_E42; return 1; }; pytest"}}]),
        );
        for j in 0..4 {
            request(
                &l,
                "tool_use",
                json!([{"type":"tool_use","id":format!("s{j}"),"name":"Bash","input":{"command":format!("printf '%08800d' {j}")}}]),
            );
        }
        let r = request(&l, "end_turn", answer());
        let msgs = r["messages"].as_array().unwrap();
        assert!(
            msgs[0]["content"]
                .as_str()
                .unwrap()
                .contains("FAILED_ASSERTION_E42")
        );
        assert!(
            msgs[0]["content"]
                .as_str()
                .unwrap()
                .contains("original requirement")
        );
        for pair in msgs[1..].chunks_exact(2) {
            assert_eq!(
                pair[0]["content"][0]["id"],
                pair[1]["content"][0]["tool_use_id"]
            );
        }
    });
    let s = run(
        repo.path(),
        &tmp.path().join("session"),
        &url,
        &[
            "--context",
            "4096",
            "--tool-bytes",
            "9600",
            "original requirement",
        ],
        |_, _| {},
    );
    server.join().unwrap();
    assert!(s["compactions"].as_u64().unwrap() >= 2);
    assert_eq!(s["reviews"], 0);
    assert_eq!(s["usage"]["output"], 150);
}

#[test]
fn review_at_context_boundary_compacts_before_dispatch() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        request(&l, "tool_use", json!([write_call()]));
        // The review instruction alone fits. Including the Git evidence crosses the limit.
        request_with_input(
            &l,
            "end_turn",
            json!([
                {"type":"thinking","thinking":"private-scratch"},
                {"type":"text","text":"provisional-change-104"}
            ]),
            179_540,
        );
        let req = request(&l, "end_turn", answer());
        let history = req["messages"].to_string();
        assert!(history.contains("case-sensitive requirement"));
        assert!(history.contains("beta"));
        assert_eq!(history.matches("focused final review").count(), 1);
        assert_eq!(history.matches("Current Git evidence").count(), 1);
        assert_eq!(history.matches("provisional-change-104").count(), 1);
        assert!(!history.contains("private-scratch"));
    });
    let s = run(
        repo.path(),
        &tmp.path().join("review"),
        &url,
        &[
            "--context",
            "180000",
            "--review",
            "case-sensitive requirement",
        ],
        |_, _| {},
    );
    assert_eq!(s["stop"], "done");
    server.join().unwrap();
    assert_eq!(s["turns"], 3);
    assert_eq!(s["reviews"], 1);
    assert_eq!(s["compactions"], 1);
    assert_eq!(s["usage"]["output"], 75);
}

#[test]
fn messages_effort_controls_match_the_serving_api() {
    for effort in ["default", "off", "adaptive", "low", "high", "max"] {
        let (l, url) = api();
        let repo = setup();
        let tmp = tempfile::tempdir().unwrap();
        let server = thread::spawn(move || request(&l, "end_turn", answer()));
        let s = run(
            repo.path(),
            &tmp.path().join("mode"),
            &url,
            &["--effort", effort, "inspect"],
            |_, _| {},
        );
        assert_eq!(s["stop"], "done");
        let req = server.join().unwrap();
        assert!(req.get("enable_thinking").is_none() && req.get("reasoning_effort").is_none());
        match effort {
            "off" | "adaptive" => {
                assert_eq!(req["thinking"], json!({"type":"disabled"}));
                assert!(req.get("output_config").is_none());
            }
            "default" => {
                assert!(req.get("thinking").is_none() && req.get("output_config").is_none())
            }
            _ => {
                assert_eq!(req["output_config"], json!({"effort": effort}));
                assert!(req.get("thinking").is_none());
            }
        }
    }
}

#[test]
fn repeated_action_enters_review_once_instead_of_stopping_with_empty_patch() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        for i in 0..3 {
            request(
                &l,
                "tool_use",
                json!([{"type":"tool_use","id":format!("read{i}"),"name":"Read","input":{"file_path":"a"}}]),
            );
        }
        let r = request(&l, "tool_use", json!([write_call()]));
        let m = r["messages"].as_array().unwrap();
        assert_eq!(m.len(), 5);
        assert!(
            m.last()
                .unwrap()
                .to_string()
                .contains("focused final review")
        );
        assert_eq!(r["output_config"]["effort"], "low");
        assert_eq!(r["max_tokens"], 9925);
        request(&l, "end_turn", answer());
    });
    let s = run(
        repo.path(),
        &tmp.path().join("run"),
        &url,
        &[
            "--effort",
            "low",
            "--review",
            "--max-output",
            "10000",
            "--require-patch",
            "task",
        ],
        |_, _| {},
    );
    server.join().unwrap();
    assert_eq!(s["tools"], 3);
    assert_eq!(s["reviews"], 1);
    assert_eq!(s["review_after_turn"], 3);
    assert_eq!(s["stop"], "done");
    assert!(s["patch_bytes"].as_u64().unwrap() > 0);
    assert_eq!(s["usage"]["output"], 125);
}

#[test]
fn unchanged_tree_gets_one_implementation_checkpoint() {
    let (l, url) = api();
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let server = thread::spawn(move || {
        for i in 0..7 {
            request(
                &l,
                "tool_use",
                json!([{"type":"tool_use","id":format!("r{i}"),"name":"Read","input":{"file_path":"a","limit":i+1}}]),
            );
        }
        let r = request(&l, "tool_use", json!([write_call()]));
        assert_eq!(
            r["messages"]
                .to_string()
                .matches("first coherent piece")
                .count(),
            1
        );
        request(&l, "end_turn", answer());
    });
    let s = run(
        repo.path(),
        &tmp.path().join("run"),
        &url,
        &["--require-patch", "--max-output", "750", "task"],
        |_, _| {},
    );
    server.join().unwrap();
    assert_eq!(s["turns"], 9);
    assert_eq!(s["usage"]["output"], 225);
    assert!(s["patch_bytes"].as_u64().unwrap() > 0);
}

#[test]
fn pre_dispatch_deadline_keeps_the_patch_and_seals_usage() {
    use clap::Parser;
    use fastagent::{
        Args,
        client::{Client, Provider, Reply, Usage},
        sandbox::{Output, Sandbox},
    };
    use std::time::{Duration, Instant};
    struct Expiring;
    impl Provider for Expiring {
        fn generate(
            &self,
            system: &str,
            tools: &Value,
            messages: &[Value],
            max: u64,
            effort: &str,
            _: Instant,
        ) -> anyhow::Result<Reply> {
            if messages.len() == 1 {
                return Ok(Reply {
                    message: json!({"role":"assistant","content":[write_call()]}),
                    reason: "tool_use".into(),
                    usage: Usage {
                        input: 80,
                        cached: 0,
                        output: 12,
                    },
                    http_ms: 1,
                    retries: 0,
                });
            }
            assert_eq!(messages.len(), 3);
            let client = Client::new("http://127.0.0.1:1", "mock", "test".into(), 0.8)?;
            client.generate(
                system,
                tools,
                messages,
                max,
                effort,
                Instant::now() + Duration::from_millis(90),
            )
        }
    }
    struct Checkout<'a>(&'a Path);
    impl Sandbox for Checkout<'_> {
        fn run(&mut self, cmd: &str, _: u64) -> anyhow::Result<Output> {
            let r = Command::new("sh")
                .args(["-c", cmd])
                .current_dir(self.0)
                .output()?;
            Ok(Output {
                code: r.status.code().unwrap_or(1),
                stdout: String::from_utf8(r.stdout)?,
                stderr: String::from_utf8(r.stderr)?,
            })
        }
    }
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("session");
    let mut a = Args::try_parse_from([
        "fastagent",
        "--stdio",
        "--durable",
        "--model",
        "mock",
        "--base-url",
        "http://localhost",
        "task",
    ])
    .unwrap();
    a.out = Some(out.clone());
    let s = fastagent::run_with(a, &Expiring, &mut Checkout(repo.path())).unwrap();
    assert_eq!(s.stop, "time_limit");
    assert_eq!(s.delivery, "partial");
    assert_eq!(s.turns, 1);
    assert!(s.patch_bytes > 0 && !s.budget_uncertain);
    assert_eq!(s.usage.output, 12);
    assert_eq!(store::replay(&out).unwrap().phase, "sealed");
}

#[test]
fn response_lost_after_real_edit_preserves_patch_and_blocks_automatic_retry() {
    use clap::Parser;
    use fastagent::{
        Args,
        client::{Provider, Reply, Usage},
        sandbox::{Output, Sandbox},
    };
    use std::time::Instant;
    struct OneEdit;
    impl Provider for OneEdit {
        fn generate(
            &self,
            _: &str,
            _: &Value,
            m: &[Value],
            _: u64,
            _: &str,
            _: Instant,
        ) -> anyhow::Result<Reply> {
            assert_eq!(m.len(), 1, "should never request another action");
            Ok(Reply {
                message: json!({"role":"assistant","content":[write_call(),{"type":"tool_use","name":"Write","id":"second","input":{"file_path":"should-not-run","content":"not authorized"}}]}),
                reason: "tool_use".into(),
                usage: Usage {
                    input: 100,
                    cached: 0,
                    output: 20,
                },
                http_ms: 0,
                retries: 0,
            })
        }
    }
    struct Lost<'a>(&'a Path, u32);
    impl Sandbox for Lost<'_> {
        fn run(&mut self, cmd: &str, _: u64) -> anyhow::Result<Output> {
            let r = Command::new("sh")
                .args(["-c", cmd])
                .current_dir(self.0)
                .output()?;
            if cmd.contains("mv -f --") && r.status.success() {
                self.1 += 1;
                anyhow::bail!("controller X dropped the last packet");
            }
            Ok(Output {
                code: r.status.code().unwrap_or(1),
                stdout: String::from_utf8(r.stdout)?,
                stderr: String::from_utf8(r.stderr)?,
            })
        }
    }
    let repo = setup();
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Lost(repo.path(), 0);
    let out = tmp.path().join("session");
    let opts = || {
        let mut a = Args::try_parse_from([
            "x",
            "--stdio",
            "--durable",
            "--model",
            "mock",
            "--base-url",
            "http://localhost",
            "task",
        ])
        .unwrap();
        a.out = Some(out.clone());
        a
    };
    let result = fastagent::run_with(opts(), &OneEdit, &mut s).unwrap();
    assert_eq!(result.stop, "operation_unknown");
    assert_eq!(result.delivery, "blocked");
    assert_eq!(s.1, 1);
    assert_eq!(fs::read_to_string(repo.path().join("a")).unwrap(), "beta\n");
    assert!(!repo.path().join("should-not-run").exists());
    assert!(result.patch_bytes > 0);
    assert_eq!(store::replay(&out).unwrap().phase, "uncertain");
    assert!(store::Resume::load(&out, &opts()).is_err());
}
