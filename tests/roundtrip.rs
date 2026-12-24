//! In-process HTTP fixture and disposable worktree. No cloud account or
//! external model involved. All shell input in this test is fixed below.
#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread,
};

fn fixture(limit: u32) -> Vec<u8> {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("sample.txt"), "orange\n").unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "sample.txt"],
        &[
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@localhost",
            "commit",
            "-qm",
            "base",
        ],
    ] {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(dir)
                .status()
                .unwrap()
                .success()
        );
    }
    let api = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", api.local_addr().unwrap());
    let responses = match limit {
        7000 => 4,
        100 => 3,
        _ => 2,
    };
    let server = thread::spawn(move || {
        let mut session = String::new();
        for i in 0..responses {
            let (mut sock, _) = api.accept().unwrap();
            let mut input = BufReader::new(&mut sock);
            let mut header = String::new();
            loop {
                let mut row = String::new();
                assert!(input.read_line(&mut row).unwrap() > 0);
                if row == "\r\n" {
                    break;
                }
                header.push_str(&row.to_ascii_lowercase());
            }
            assert!(header.starts_with("post /v1/messages "));
            let value = |key: &str| {
                header
                    .lines()
                    .find_map(|l| l.strip_prefix(key))
                    .unwrap()
                    .trim()
                    .to_string()
            };
            if i == 0 {
                session = value("x-session-id:");
            }
            assert_eq!(session, value("x-session-id:"));
            let mut body = vec![0; value("content-length:").parse::<usize>().unwrap()];
            input.read_exact(&mut body).unwrap();
            let req: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(req["max_tokens"], limit - i * 10);
            let last = req["messages"].as_array().unwrap().last().unwrap();
            let blocks = match i {
                0 => json!([
                    {"type":"thinking","thinking":"private-marker"},
                    {"type":"tool_use","id":"id1","name":"Read","input":{"file_path":"sample.txt"}},
                    {"type":"tool_use","id":"id2","name":"Bash","input":{"command":"printf 'hello world'; exit 2"}}]),
                1 => {
                    assert!(
                        last["content"][0]["content"]
                            .as_str()
                            .unwrap()
                            .contains("orange")
                    );
                    assert_eq!(last["content"][1]["tool_use_id"], "id2");
                    assert_eq!(last["content"][1]["is_error"], true);
                    assert!(
                        last["content"][1]["content"]
                            .as_str()
                            .unwrap()
                            .contains("hello world")
                    );
                    json!([{"type":"tool_use","id":"id3","name":"Edit","input":{"file_path":"sample.txt","old_string":"orange","new_string":"lemon"}},
                        {"type":"tool_use","id":"id4","name":"Write","input":{"file_path":"test dir/a'b.txt","content":"✓\n"}}])
                }
                3 => {
                    assert_eq!(req["messages"].as_array().unwrap().len(), 5);
                    let brief = last["content"].as_array().unwrap().last().unwrap()["text"]
                        .as_str()
                        .unwrap();
                    assert!(brief.contains("final review") && brief.contains("sample.txt"));
                    assert!(brief.contains("6970") && !brief.contains("private-marker"));
                    json!([{"type":"text","text":"Reviewed."}])
                }
                _ => {
                    assert_eq!(last["content"][0]["is_error"], false);
                    assert_eq!(last["content"][1]["is_error"], false);
                    json!([{"type":"text","text":"Done."}])
                }
            };
            let reply = json!({"content":blocks,"stop_reason":if i>=2{"end_turn"}else{"tool_use"},
                "usage":{"input_tokens":50,"cache_read_input_tokens":100,"output_tokens":10}})
            .to_string();
            write!(sock,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",reply.len(),reply).unwrap();
        }
    });
    let out = tempfile::tempdir().unwrap();
    let folder = out.path().join("result");
    let mut child = Command::new(env!("CARGO_BIN_EXE_fastagent"))
        .args([
            "--stdio",
            "--base-url",
            &base,
            "--model",
            "mock",
            "--max-output",
            &limit.to_string(),
            "--out",
        ])
        .arg(&folder)
        .args((limit == 7000).then_some("--review"))
        .arg("Perform a sample edit")
        .env_remove("FASTAGENT_API_KEY")
        .env_remove("NAIVEAGENT_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ctrl = child.stdin.take().unwrap();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let r: Value = serde_json::from_str(&line.unwrap()).unwrap();
        assert_eq!(r["op"], "exec");
        let res = Command::new("sh")
            .args(["-c", r["command"].as_str().unwrap()])
            .current_dir(dir)
            .output()
            .unwrap();
        writeln!(ctrl,"{}",json!({"code":res.status.code().unwrap_or(-1),"stdout":String::from_utf8_lossy(&res.stdout),"stderr":String::from_utf8_lossy(&res.stderr)})).unwrap();
    }
    assert!(child.wait().unwrap().success());
    server.join().unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("test dir/a'b.txt")).unwrap(),
        "✓\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("sample.txt")).unwrap(),
        "lemon\n"
    );
    let s: Value = serde_json::from_slice(&fs::read(folder.join("summary.json")).unwrap()).unwrap();
    assert_eq!(
        s["stop"],
        if limit >= 100 { "done" } else { "output_limit" }
    );
    if limit == 7000 {
        assert_eq!(s["review_after_turn"], 3);
        assert_eq!(s["compactions"], 0);
        assert_eq!(
            fs::read_to_string(folder.join("answer.md")).unwrap(),
            "Reviewed."
        );
    }
    assert_eq!(s["usage"]["output"], responses * 10);
    assert_eq!(s["usage"]["input"], responses * 150);
    assert_eq!(s["tools"], 4);
    assert!(
        !fs::read_to_string(folder.join("events.jsonl"))
            .unwrap()
            .contains("private-marker")
    );
    let patch = folder.join("change.patch");
    assert!(
        Command::new("git")
            .args(["apply", "--reverse", "--check"])
            .arg(&patch)
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
    fs::read(&patch).unwrap()
}

#[test]
fn full_session() {
    assert!(fixture(100).len() > 100);
}
#[test]
fn review_once_in_same_session() {
    assert!(fixture(7000).len() > 100);
}
#[test]
fn budget_still_exports_patch() {
    assert!(fixture(20).len() > 100);
}
#[test]
fn rejects_missing_isolation() {
    let output = Command::new(env!("CARGO_BIN_EXE_fastagent"))
        .args(["--base-url", "http://invalid", "--model", "x", "task"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--image"));
}
