use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};
#[test]
fn launcher_identifies_fast_agent() {
    for flag in ["--help", "--version"] {
        let output = Command::new(env!("CARGO_BIN_EXE_fastagent-studio"))
            .arg(flag)
            .output()
            .unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.starts_with(concat!("Fast Agent Studio ", env!("CARGO_PKG_VERSION"))));
        if flag == "--help" {
            assert!(text.contains("./fastagent --web-start"));
        }
    }
}

#[test]
fn web_modes_are_thread_local_and_legacy_chats_open() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    let check = |app: &mut App, method: &str, params: Value, mode: &str| {
        let reply = app.call(method, params);
        assert!(reply.get("error").is_none(), "{reply}");
        let thread = app.call("state", Value::Null)["result"]["thread"].clone();
        assert_eq!(thread["web_mode"], mode);
        thread
    };
    let old = check(&mut app, "new", json!({"text":"previous"}), "auto");
    let id = old["id"].as_str().unwrap();
    assert!(app.call("web_mode", json!({"text":"broadcast"}))["error"].is_string());
    check(&mut app, "web_mode", json!({"text":"off"}), "off");
    check(&mut app, "new", json!({"text":"different"}), "auto");
    check(&mut app, "web_mode", json!({"text":"force"}), "force");
    check(&mut app, "resume", json!({"id":id}), "off");
    check(&mut app, "new", json!({"text":"different again"}), "auto");
    let mut legacy = old.clone();
    legacy.as_object_mut().unwrap().remove("web_mode");
    fs::write(
        d.path().join(format!("sessions/{id}.json")),
        serde_json::to_vec(&legacy).unwrap(),
    )
    .unwrap();
    check(&mut app, "resume", json!({"id":id}), "auto");
}
struct App {
    child: Child,
    out: BufReader<ChildStdout>,
    seq: u64,
}
impl App {
    fn open(cwd: &Path) -> Self {
        let mut c = Command::new(env!("CARGO_BIN_EXE_fastagent-studio"))
            .arg("--rpc")
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(c.stdout.take().unwrap());
        Self {
            child: c,
            out,
            seq: 0,
        }
    }
    fn call(&mut self, m: &str, args: Value) -> Value {
        let v = json!({"v":1,"id":"test","method":m,"params":args});
        writeln!(self.child.stdin.as_mut().unwrap(), "{v}").unwrap();
        loop {
            let mut s = String::new();
            assert!(self.out.read_line(&mut s).unwrap() > 0);
            let r: Value = serde_json::from_str(&s).unwrap();
            if r.get("event").is_some() {
                self.seq += 1;
                assert_eq!(r["seq"], self.seq);
                continue;
            }
            assert_eq!(r["id"], "test");
            return r;
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}

#[test]
fn projects_keep_conversations_and_snapshots_in_the_selected_folder() {
    let d = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let src = external.path().join("existing repo");
    fs::create_dir(&src).unwrap();
    fs::create_dir(d.path().join("settings")).unwrap();
    fs::write(
        d.path().join("settings/project-roots.json"),
        serde_json::to_vec(&[external.path()]).unwrap(),
    )
    .unwrap();
    fs::write(src.join("source.rs"), "original").unwrap();
    fs::write(src.join(".env"), "ignored").unwrap();
    let mut app = App::open(d.path());
    let old = app.call("new", json!({"text":"older"}))["result"]["thread"].clone();
    fs::write(d.path().join("work/old.py"), "older").unwrap();
    let list = app.call("folders", json!({"path":external.path()}));
    assert_eq!(list["result"]["folders"], json!(["existing repo"]));
    assert!(app.call("project", json!({"path":src}))["result"].is_object());
    let active = app.call("state", Value::Null)["result"].clone();
    let id = &active["project"]["id"];
    assert_eq!(active["workspace"], json!(src));
    assert_ne!(id, "work");
    assert_eq!(
        app.call("files", Value::Null)["result"],
        json!(["source.rs"])
    );
    let conversation = app.call("new", json!({"text":"existing"}))["result"]["thread"].clone();
    assert!(app.call("project", json!({"path":"新项目","create":true}))["result"].is_object());
    assert!(d.path().join("projects/新项目").is_dir());
    assert_eq!(app.call("files", Value::Null)["result"], json!([]));
    assert!(app.call("project", json!({"path":"新项目","create":true}))["error"].is_string());
    assert!(app.call("project", json!({"path":src}))["result"].is_object());
    assert_eq!(
        app.call("projects", Value::Null)["result"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    app.call("resume", json!({"id":old}));
    assert_eq!(app.call("files", Value::Null)["result"], json!(["old.py"]));
    app.call("resume", json!({"id":conversation}));
    drop(app);
    let mut app = App::open(d.path());
    assert_eq!(
        &app.call("state", Value::Null)["result"]["thread"]["project"],
        id
    );
    app.call("archive", json!({"id":conversation}));
    assert_eq!(
        &app.call("state", Value::Null)["result"]["project"]["id"],
        id
    );
    assert_eq!(
        &app.call("archived", Value::Null)["result"][0]["project"],
        id
    );
}
#[test]
fn project_paths_cannot_escape_or_redirect_a_saved_session() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    app.call("state", Value::Null);
    let safe = d.path().join("projects/safe");
    fs::create_dir(&safe).unwrap();
    symlink(d.path().join("sessions"), d.path().join("projects/link")).unwrap();
    for path in [
        "..",
        "../sessions",
        "/",
        "/etc",
        "link",
        "safe/..",
        "safe/.git",
    ] {
        assert!(
            app.call("project", json!({"path":path}))["error"].is_string(),
            "{path}"
        );
        assert!(
            app.call("folders", json!({"path":path}))["error"].is_string(),
            "{path}"
        );
    }
    assert!(app.call("project", json!({"path":"link/child","create":true}))["error"].is_string());
    assert!(!d.path().join("sessions/child").exists());
    assert!(app.call("project", json!({"path":"safe"}))["result"].is_object());
    fs::rename(&safe, d.path().join("projects/moved")).unwrap();
    symlink(d.path().join("sessions"), &safe).unwrap();
    assert!(app.call("files", Value::Null)["error"].is_string());
    assert!(app.call("project", json!({"id":"work"}))["result"].is_object());
}
#[test]
fn applying_and_reversing_a_patch_leaves_other_projects_and_git_index_untouched() {
    use fastagent_studio::worker::{apply, snapshot};
    let parent = tempfile::tempdir().unwrap();
    let a = parent.path().join("one");
    let b = parent.path().join("two");
    for dir in [&a, &b] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("same.txt"), "original\n").unwrap();
    }
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&a)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .args(["add", "same.txt"])
            .current_dir(&a)
            .status()
            .unwrap()
            .success()
    );
    let index = fs::read(a.join(".git/index")).unwrap();
    let patch = parent.path().join("edit.patch");
    fs::write(&patch,"diff --git a/same.txt b/same.txt\n--- a/same.txt\n+++ b/same.txt\n@@ -1 +1 @@\n-original\n+changed\n").unwrap();
    let (_, base) = snapshot(&a).unwrap();
    apply(&a, &patch, &base, false).unwrap();
    assert_eq!(fs::read_to_string(a.join("same.txt")).unwrap(), "changed\n");
    assert_eq!(
        fs::read_to_string(b.join("same.txt")).unwrap(),
        "original\n"
    );
    assert!(apply(&a, &patch, &base, true).is_err());
    let (_, changed) = snapshot(&a).unwrap();
    apply(&a, &patch, &changed, true).unwrap();
    assert_eq!(
        fs::read_to_string(a.join("same.txt")).unwrap(),
        "original\n"
    );
    assert_eq!(fs::read(a.join(".git/index")).unwrap(), index);
}
#[test]
fn archive_preserves_selection_history_and_pending_changes() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    let a = app.call("new", json!({"text":"original"}))["result"]["thread"].clone();
    let b = app.call("new", json!({"text":"current"}))["result"]["thread"].clone();
    let path = d
        .path()
        .join(format!("sessions/{}.json", a.as_str().unwrap()));
    let mut old: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("archived");
    old["items"] = json!([{"kind":"assistant","text":"kept"}]);
    old["pending"] = json!({"run":"turn-1","base":"a","hash":"p","files":["x"],"plus":1,"minus":0});
    fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(app.call("archive", json!({"id":a}))["result"].is_object());
    assert_eq!(
        app.call("threads", Value::Null)["result"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(app.call("state", Value::Null)["result"]["thread"]["id"], b);
    assert!(app.call("resume", json!({"id":a}))["error"].is_string());
    assert!(app.call("archive", json!({"id":b}))["result"].is_object());
    drop(app);
    let mut app = App::open(d.path());
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["title"],
        ""
    );
    assert_eq!(
        app.call("archived", Value::Null)["result"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(app.call("restore", json!({"id":a}))["result"].is_object());
    assert!(app.call("restore", json!({"id":a}))["error"].is_string());
    assert!(app.call("restore", json!({"id":"../escape"}))["error"].is_string());
    app.call("resume", json!({"id":a}));
    let restored = app.call("state", Value::Null)["result"]["thread"].clone();
    assert_eq!(restored["items"], old["items"]);
    assert_eq!(restored["pending"], old["pending"]);
}
#[test]
fn first_start_needs_a_model_before_sending_a_task() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    let config = app.call("model", Value::Null)["result"].clone();
    assert_eq!(config["base"], "");
    assert_eq!(config["name"], "");
    assert!(config["default_base"].is_null());
    let rejected = app.call("send", json!({"text":"hello"}));
    assert!(rejected["error"].as_str().unwrap().contains("/model"));
    assert!(!d.path().join("settings/model.json").exists());
    assert_eq!(app.call("state", Value::Null)["result"]["busy"], false);
}

#[test]
fn saved_model_overrides_deployment_without_exporting_local_settings() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("settings");
    fs::create_dir(&dir).unwrap();
    fs::write(
        dir.join("defaults.json"),
        br#"{"base":"http://localhost:8000/","name":"test-model","d37_compat":true,
             "metrics_url":"http://localhost:9321/metrics","tokenizer":"/opt/model/tokenizer.json"}"#,
    ).unwrap();
    let mut app = App::open(d.path());
    let mut cfg = app.call("model", Value::Null)["result"].clone();
    assert_eq!(cfg["name"], "test-model");
    assert_eq!(cfg["default_base"], "http://localhost:8000");
    assert!(!cfg.to_string().contains("metrics"));
    assert!(!cfg.to_string().contains("tokenizer"));
    cfg["name"] = json!("other");
    assert_eq!(app.call("configure", cfg)["result"]["name"], "other");
    drop(app);
    let saved = fs::read_to_string(dir.join("model.json")).unwrap();
    assert!(!saved.contains("metrics") && !saved.contains("tokenizer"));
    let mut app = App::open(d.path());
    let cfg = app.call("model", Value::Null)["result"].clone();
    assert_eq!(cfg["name"], "other");
    assert_eq!(cfg["default_model"], "test-model");
}

#[test]
fn model_is_persistent_and_key_is_private_and_endpoint_scoped() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    let mut config = app.call("model", Value::Null)["result"].clone();
    config["name"] = json!("test-1");
    config["base"] = json!("http://internal.example");
    config["key"] = json!("fake-test-value");
    assert!(app.call("configure", config.clone())["error"].is_string());
    config["base"] = json!("https://example.org/v1/");
    let response = app.call("configure", config.clone());
    assert_eq!(response["result"]["has_key"], true);
    assert!(!response.to_string().contains("fake-test-value"));
    assert!(app.call("configure", config)["error"].is_string());
    drop(app);
    let mut app = App::open(d.path());
    let status = app.call("state", Value::Null);
    assert_eq!(status["result"]["model"], "test-1");
    assert!(!status.to_string().contains("fake-test-value"));
    let mut config = status["result"]["connection"].clone();
    assert_eq!(config["base"], "https://example.org/v1");
    assert_eq!(
        fs::metadata(d.path().join("settings/model.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o077,
        0
    );
    for bad in [
        "file:///path",
        "http://u:p@localhost:8",
        "https://example.org/v1/messages",
        "https://example.org?x=test",
    ] {
        config["base"] = json!(bad);
        assert!(app.call("configure", config.clone())["error"].is_string());
    }
    config["base"] = json!("https://example.net");
    assert_eq!(app.call("configure", config)["result"]["has_key"], false);
}
#[test]
fn retains_selection_across_reconnects() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    let t = app.call("new", Value::Null)["result"]["thread"].clone();
    app.call("effort", json!({"text":"high"}));
    let s = app.call("new", Value::Null)["result"]["thread"].clone();
    assert_ne!(t, s);
    assert!(app.call("resume", json!({"id":"../a"}))["error"].is_string());
    app.call("resume", json!({"id":t}));
    drop(app);
    let mut app = App::open(d.path());
    let st = app.call("state", Value::Null);
    assert_eq!(st["result"]["thread"]["id"], t);
    assert_eq!(st["result"]["thread"]["effort"], "high");
}
#[test]
fn workspace_is_opt_in() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    app.call("state", Value::Null);
    for f in [".env", "ignore.pem", "笔记.md", "test.rs"] {
        fs::write(d.path().join("work").join(f), "demo").unwrap()
    }
    assert_eq!(
        app.call("files", Value::Null)["result"],
        json!(["test.rs", "笔记.md"])
    );
    for m in ["apply", "undo", "steer", "interrupt", "unknown", "queue"] {
        assert!(app.call(m, json!({"confirm":true,"hash":"bad","text":"x"}))["error"].is_string())
    }
}
#[test]
fn permissions_are_scoped_and_require_confirmation() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["permission"],
        "review"
    );
    let original = app.call("new", Value::Null)["result"]["thread"].clone();
    for mode in ["bogus", "auto", "", "host"] {
        assert!(app.call("permissions", json!({"text":mode}))["error"].is_string());
    }
    assert!(app.call("permissions", json!({"text":"auto","confirm":true}))["result"].is_object());
    app.call("new", Value::Null);
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["permission"],
        "review"
    );
    app.call("resume", json!({"id":original}));
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["permission"],
        "auto"
    );
    app.call("permissions", json!({"text":"read"}));
    drop(app);
    let mut app = App::open(d.path());
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["permission"],
        "read"
    );
}
#[test]
fn read_view_includes_edits_to_existing_files() {
    use fastagent_studio::worker::with_pending;
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let copy = tmp.path().join("copy");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&copy).unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(&copy)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "-q", "--template="]);
    fs::write(source.join("a"), "old\n").unwrap();
    git(&["--work-tree=../source", "add", "-A"]);
    git(&[
        "-c",
        "user.email=test@example.org",
        "-c",
        "user.name=Agent",
        "commit",
        "-qm",
        "snapshot",
    ]);
    git(&["checkout-index", "--all", "--force"]);
    let patch = tmp.path().join("seed.patch");
    fs::write(
        &patch,
        "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-old\n+new\n",
    )
    .unwrap();
    with_pending(&copy, &patch).unwrap();
    assert_eq!(fs::read_to_string(copy.join("a")).unwrap(), "new\n");
    assert_eq!(fs::read_to_string(source.join("a")).unwrap(), "old\n");
}
#[test]
fn protects_legacy_pending_patch_in_read_only_mode() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    app.call("new", Value::Null);
    let mut t = app.call("state", Value::Null)["result"]["thread"].take();
    drop(app);
    let path = d
        .path()
        .join("sessions")
        .join(format!("{}.json", t["id"].as_str().unwrap()));
    t.as_object_mut().unwrap().remove("permission");
    t["pending"] =
        json!({"run":"seed","base":"original","hash":"kept","plus":1,"minus":0,"files":["a"]});
    fs::write(path, t.to_string()).unwrap();
    let mut app = App::open(d.path());
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["permission"],
        "review"
    );
    assert!(app.call("permissions", json!({"text":"auto","confirm":true}))["error"].is_string());
    app.call("permissions", json!({"text":"read"}));
    assert!(
        app.call("apply", json!({"confirm":true,"hash":"kept"}))["error"]
            .as_str()
            .unwrap()
            .contains("只读")
    );
    assert_eq!(
        app.call("state", Value::Null)["result"]["thread"]["pending"],
        t["pending"]
    );
}
#[test]
fn speed_stays_with_its_turn_after_reconnect_and_resume() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    app.call("new", Value::Null);
    let mut t = app.call("state", Value::Null)["result"]["thread"].take();
    drop(app);
    let path = d
        .path()
        .join("sessions")
        .join(format!("{}.json", t["id"].as_str().unwrap()));
    let sample = json!({"streaming":false,"decode":184,"prefill":6379});
    t["items"] = json!([{"kind":"result","speed":sample},{"kind":"notice","text":"saved"}]);
    fs::write(&path, t.to_string()).unwrap();
    let mut app = App::open(d.path());
    assert_eq!(app.call("state", Value::Null)["result"]["speed"], sample);
    app.call("new", Value::Null);
    assert!(app.call("state", Value::Null)["result"]["speed"].is_null());
    app.call("resume", json!({"id":t["id"]}));
    assert_eq!(app.call("state", Value::Null)["result"]["speed"], sample);
    drop(app);
    t["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"user","text":"interrupted"}));
    fs::write(path, t.to_string()).unwrap();
    let mut app = App::open(d.path());
    assert!(app.call("state", Value::Null)["result"]["speed"].is_null());
}

#[test]
fn does_not_repeat_aborted_actions() {
    let d = tempfile::tempdir().unwrap();
    let mut app = App::open(d.path());
    app.call("new", Value::Null);
    let mut t = app.call("state", Value::Null)["result"]["thread"].take();
    drop(app);
    let path = d
        .path()
        .join("sessions")
        .join(format!("{}.json", t["id"].as_str().unwrap()));
    t["items"] = json!([{"kind":"user","text":"in progress"}]);
    fs::write(path, t.to_string()).unwrap();
    let mut app = App::open(d.path());
    let state = app.call("state", Value::Null);
    assert_eq!(state["result"]["busy"], false);
    assert_eq!(state["result"]["thread"]["items"][1]["kind"], "notice");
}
