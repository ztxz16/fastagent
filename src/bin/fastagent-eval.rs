//! Run one isolated agent per task, then grade exactly those bytes in a
//! separate container. Only the provider-specific fixture knows the cloud SDK.
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

#[derive(Parser)]
#[command(
    name = "fastagent-eval",
    bin_name = "fastagent-eval",
    version,
    about = "Freeze a Fast Agent binary and run a first-attempt DeepSWE sample"
)]
struct Options {
    /// Executable that implements the container fixture protocol
    #[arg(long)]
    fixture: PathBuf,
    #[arg(long)]
    binary: PathBuf,
    #[arg(long)]
    out: PathBuf,
    /// Override the fixture's model and API together. Omit both to use its runtime.
    #[arg(long, requires = "base_url")]
    model: Option<String>,
    /// Plain Messages endpoint, recorded in the run plan. Never include credentials.
    #[arg(long, requires = "model")]
    base_url: Option<String>,
    /// Recover unscored tasks from a completed batch. No new generation after an agent has started.
    #[arg(long)]
    resume: bool,
    #[arg(long, default_value_t = 4)]
    jobs: usize,
    /// Comma-separated zero-based DeepSWE v1.1 row numbers
    #[arg(long, value_delimiter = ',', required = true)]
    indices: Vec<u32>,
    #[arg(long, default_value_t = 40000)]
    tokens: u32,
    #[arg(long, default_value_t = 90)]
    turns: u32,
    #[arg(long, default_value_t = 1800)]
    seconds: u32,
    #[arg(long, default_value_t = 0.8)]
    temperature: f64,
    #[arg(long,default_value="adaptive",value_parser=["adaptive","default","off","low","high","max"])]
    effort: String,
    #[arg(long, default_value_t = 4000000)]
    max_input: u64,
    /// Override the agent's compaction threshold
    #[arg(long)]
    context: Option<u64>,
    #[arg(long)]
    review: bool,
    #[arg(long, default_value_t = 4)]
    agent_gib: u8,
    #[arg(long, default_value_t = 8)]
    verifier_gib: u8,
}
fn read(p: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(
        &fs::read(p).with_context(|| format!("read {}", p.display()))?,
    )?)
}
fn sha(p: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(p)?)))
}
fn save(p: &Path, data: &Value) -> Result<()> {
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
    fs::rename(tmp, p)?;
    Ok(())
}
fn can_retry(status: &Value, grade: bool) -> bool {
    if status["complete"] == true || status["cleaned"] != true {
        return false;
    }
    match status["failure"].as_str() {
        Some("preflight" | "create_agent" | "create_verifier") => true,
        // A transport error after generation is never a reason to re-generate.
        Some("grade") if grade => true,
        _ => false,
    }
}
// Older adapters reported a pre-model checkout rejection as a missing
// patch. Only an empty session and this exact startup diagnostic qualify.
fn checkout_rejected(trial: &Path, status: &Value) -> bool {
    status["action"] == "run"
        && status["failure"] == "patch"
        && status["error"] == "FileNotFoundError"
        && status["process_exit"] == 1
        && fs::read_dir(trial.join("session")).is_ok_and(|mut entries| entries.next().is_none())
        && fs::read_to_string(trial.join("trace.log")).is_ok_and(|s| {
            matches!(
                s.trim(),
                "fastagent: expected clean Git worktree and GNU coreutils"
                    | "naiveagent: expected clean Git worktree and GNU coreutils"
            )
        })
}
fn invoke(a: &Options, dir: &Path, i: u32, patch: Option<&Path>) -> Result<(PathBuf, Value)> {
    let grade = patch.is_some();
    let phase = if grade { "grade" } else { "run" };
    let digest = patch.map(sha).transpose()?;
    let mut fresh = 0;
    for attempt in 1u32.. {
        let trial = dir.join(format!("{phase}-{attempt}"));
        if a.resume && trial.exists() {
            let old = read(&trial.join("trial.json"))?;
            ensure!(
                old["index"] == i && old["action"] == phase,
                "unexpected existing trial"
            );
            ensure!(
                old["cleaned"] == true,
                "cleanup must be confirmed before resuming"
            );
            if old["complete"] == true {
                if let Some(expected) = digest.as_ref() {
                    ensure!(
                        old["patch_sha256"].as_str() == Some(expected),
                        "old verdict for a different patch"
                    );
                }
                return Ok((trial, old));
            }
            ensure!(
                can_retry(&old, grade) || (!grade && checkout_rejected(&trial, &old)),
                "refusing to repeat a started generation"
            );
            continue;
        }
        fresh += 1u64;
        let log = fs::File::create_new(trial.with_extension("log"))?;
        let mut cmd = Command::new(&a.fixture);
        cmd.arg(phase)
            .arg(&trial)
            .arg(i.to_string())
            .arg("--memory")
            .arg(if grade { a.verifier_gib } else { a.agent_gib }.to_string())
            .arg("--cpus")
            .arg("2")
            .stdout(log.try_clone()?)
            .stderr(log)
            .stdin(std::process::Stdio::null());
        if let (Some(model), Some(base)) = (&a.model, &a.base_url) {
            cmd.arg("--model").arg(model).arg("--base-url").arg(base);
        }
        if let Some(p) = patch {
            ensure!(Some(sha(p)?) == digest, "patch changed before grading");
            cmd.arg("--patch").arg(p);
        } else {
            cmd.arg("--binary")
                .arg(a.out.join("agent"))
                .arg("--tokens")
                .arg(a.tokens.to_string())
                .arg("--max-turns")
                .arg(a.turns.to_string())
                .arg("--timeout")
                .arg(a.seconds.to_string())
                .arg("--effort")
                .arg(&a.effort)
                .arg("--max-input")
                .arg(a.max_input.to_string())
                .arg("--temperature")
                .arg(a.temperature.to_string());
            if a.review {
                cmd.arg("--review");
            }
            if let Some(context) = a.context {
                cmd.arg("--context").arg(context.to_string());
            }
        }
        eprintln!("[{i}] {phase} attempt {attempt}");
        let exit = cmd.status()?;
        let state = read(&trial.join("trial.json"))?;
        ensure!(
            state["cleaned"] == true,
            "unconfirmed container cleanup, see {phase}-{attempt}"
        );
        if exit.success() && state["complete"] == true {
            ensure!(state["index"] == i, "fixture returned the wrong task");
            if let Some(expected) = digest.as_ref() {
                ensure!(
                    state["patch_sha256"].as_str() == Some(expected),
                    "patch mismatch"
                );
            }
            return Ok((trial, state));
        }
        if !can_retry(&state, grade) || fresh == 3 {
            bail!(
                "fixture failed at {} ({})",
                state["failure"],
                state["error"]
            );
        }
        thread::sleep(Duration::from_secs(12 * fresh));
    }
    unreachable!()
}
fn one(a: &Options, i: u32, dir: &Path, expected: &str) -> Result<Value> {
    ensure!(
        sha(&a.out.join("agent"))? == expected,
        "frozen binary changed"
    );
    let (trial, agent) = invoke(a, dir, i, None)?;
    ensure!(
        agent["binary_sha256"] == expected,
        "unexpected agent binary"
    );
    let patch = trial.join("session/change.patch");
    ensure!(
        agent["patch_sha256"] == sha(&patch)?,
        "capture digest mismatch"
    );
    let (verifier, grade) = invoke(a, dir, i, Some(&patch))?;
    ensure!(
        agent["base"] == grade["base"] && agent["task"] == grade["task"],
        "version mismatch"
    );
    let passed = grade["resolved"].as_bool().context("no binary score")?;
    let report = if grade["verified"] == true {
        read(&verifier.join("grade.json"))?
    } else {
        ensure!(
            grade["no_patch"] == true && !passed,
            "missing independent verdict"
        );
        Value::Null
    };
    Ok(
        json!({"index":i,"task":agent["task"],"resolved":passed,"base":agent["base"],
        "patch_sha256":agent["patch_sha256"],"metrics":agent["summary"],
        "verified":grade["verified"]==true,"no_patch":grade["no_patch"]==true,
        "f2p_passed":report["f2p_passed"],"f2p_total":report["f2p_total"],
        "p2p_passed":report["p2p_passed"],"p2p_total":report["p2p_total"]}),
    )
}
/// Include failed attempts in every cost numerator. An unavailable usage record
/// must never turn into a free, successful task.
fn costs(rows: &[Value]) -> Value {
    let mut output = 0u64;
    let mut logical = 0u64;
    let mut cached = 0u64;
    let mut ms = 0u64;
    let mut unknown = 0;
    let mut passed = 0;
    let mut regressed = 0;
    for row in rows {
        if row["resolved"] == true {
            passed += 1u64;
        }
        if let (Some(p), Some(n)) = (row["p2p_passed"].as_u64(), row["p2p_total"].as_u64())
            && p < n
        {
            regressed += 1;
        }
        let m = &row["metrics"];
        let u = &m["usage"];
        if m["budget_uncertain"] == true
            || u["output"].as_u64().is_none()
            || u["input"].as_u64().is_none()
            || u["cached"].as_u64().is_none()
        {
            unknown += 1;
        }
        output += u["output"].as_u64().unwrap_or(0);
        logical += u["input"].as_u64().unwrap_or(0);
        cached += u["cached"].as_u64().unwrap_or(0);
        ms += m["agent_ms"].as_u64().unwrap_or(0);
    }
    let per_pass = |v: u64| (passed > 0 && unknown == 0).then(|| v as f64 / passed as f64);
    let uncached = logical.saturating_sub(cached);
    json!({"output":output,"logical_input":logical,"uncached":uncached,"agent_ms":ms,
        "output_per_pass":per_pass(output),"uncached_per_pass":per_pass(uncached),
        "usage_unknown":unknown,"tasks_with_p2p_misses":regressed})
}

fn main() -> Result<()> {
    let mut a = Options::parse();
    if let (Some(model), Some(base)) = (&a.model, &a.base_url) {
        ensure!(!model.trim().is_empty(), "empty model name");
        fastagent::client::validate_base(base)?;
    }
    ensure!(
        (1..=16).contains(&a.jobs) && a.indices.iter().all(|&i| i < 113),
        "invalid parallelism or dataset index"
    );
    ensure!(
        a.indices.iter().collect::<HashSet<_>>().len() == a.indices.len(),
        "duplicate task index"
    );
    ensure!(
        (1..=3600).contains(&a.seconds) && a.turns > 0 && a.tokens > 0,
        "invalid budget"
    );
    ensure!(
        a.max_input > 0 && (0.0..=1.0).contains(&a.temperature),
        "invalid input budget or temperature"
    );
    ensure!(
        a.context.is_none_or(|x| (4096..=196608).contains(&x)),
        "invalid context"
    );
    a.fixture = a.fixture.canonicalize()?;
    if a.resume {
        ensure!(
            a.out.join("results.json").is_file(),
            "resume requires a finished batch"
        );
    } else {
        fs::create_dir(&a.out).context("choose a fresh output directory")?;
    }
    a.out = a.out.canonicalize()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&a.out, fs::Permissions::from_mode(0o700))?;
    }
    if !a.resume {
        fs::copy(&a.binary, a.out.join("agent"))?;
    }
    let hash = sha(&a.out.join("agent"))?;
    let mut plan = json!({"indices":a.indices,"jobs":a.jobs,"binary_sha256":hash,
        "fixture_sha256":sha(&a.fixture)?,"tokens":a.tokens,"turns":a.turns,"temperature":a.temperature,
        "effort":a.effort,"max_input":a.max_input,
        "seconds":a.seconds,"agent_gib":a.agent_gib,"verifier_gib":a.verifier_gib});
    let adapter = a.fixture.with_file_name("ags_fixture.py");
    if let (Some(model), Some(base)) = (&a.model, &a.base_url) {
        plan["model"] = json!(model);
        plan["base_url"] = json!(base);
    }
    if adapter.is_file() {
        plan["adapter_sha256"] = json!(sha(&adapter)?);
    }
    if a.review {
        plan["review"] = json!(true);
    }
    if let Some(context) = a.context {
        plan["context"] = json!(context);
    }
    if a.resume {
        let previous = read(&a.out.join("plan.json"))?;
        plan["jobs"] = previous["jobs"].clone();
        ensure!(
            previous == plan && sha(&a.binary)? == hash,
            "resume requires the same agent, fixture, model route, tasks and budgets"
        );
        let before = a.out.join("results.json");
        fs::copy(
            &before,
            a.out
                .join(format!("before-resume-{}.json", uuid::Uuid::new_v4())),
        )?;
    } else {
        save(&a.out.join("plan.json"), &plan)?;
    }
    let cursor = std::sync::atomic::AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..a.jobs.min(a.indices.len()) {
            scope.spawn(|| {
                loop {
                    let k = cursor.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&i) = a.indices.get(k) else { break };
                    let dir = a.out.join(format!("task-{i:03}"));
                    if a.resume
                        && read(&dir.join("result.json")).is_ok_and(|r| r["resolved"].is_boolean())
                    {
                        continue;
                    }
                    let r = (if a.resume {
                        ensure_trial_dir(&dir)
                    } else {
                        fs::create_dir(&dir).map_err(anyhow::Error::from)
                    })
                    .and_then(|_| one(&a, i, &dir, &hash))
                    .unwrap_or_else(
                        |e| json!({"index":i,"resolved":null,"error":format!("{e:#}")}),
                    );
                    eprintln!(
                        "[{i}] score {} {}",
                        r["resolved"],
                        r["error"].as_str().unwrap_or_default()
                    );
                    if let Err(e) = save(&dir.join("result.json"), &r) {
                        eprintln!("cannot save result {i}: {e}");
                    }
                }
            });
        }
    });
    let rows = a
        .indices
        .iter()
        .map(|i| read(&a.out.join(format!("task-{i:03}/result.json"))))
        .collect::<Result<Vec<_>>>()?;
    let n = rows.len();
    let passed = rows.iter().filter(|r| r["resolved"] == true).count();
    let errors = rows.iter().filter(|r| r["resolved"].is_null()).count();
    save(
        &a.out.join("results.json"),
        &json!({"passed":passed,"total":n,"errors":errors,"cost":costs(&rows),"tasks":rows}),
    )?;
    println!("{passed}/{n}, infrastructure errors {errors}");
    ensure!(errors == 0, "incomplete evaluation");
    Ok(())
}
fn ensure_trial_dir(dir: &Path) -> Result<()> {
    ensure!(
        dir.join("run-1/trial.json").is_file(),
        "no prior trial to resume"
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_override_is_explicit_and_paired() {
        let parse = |extra: &[&str]| {
            Options::try_parse_from(
                [
                    "eval",
                    "--fixture",
                    "fixture",
                    "--binary",
                    "agent",
                    "--out",
                    "runs",
                    "--indices",
                    "1",
                ]
                .into_iter()
                .chain(extra.iter().copied()),
            )
        };
        assert!(parse(&[]).unwrap().model.is_none());
        assert!(parse(&["--model", "m"]).is_err());
        assert!(parse(&["--base-url", "http://localhost:8000"]).is_err());
        let opts = parse(&["--model", "m", "--base-url", "http://localhost:8000"]).unwrap();
        assert_eq!(opts.model.as_deref(), Some("m"));
        assert_eq!(opts.base_url.as_deref(), Some("http://localhost:8000"));
    }
    #[test]
    fn unit_cost_counts_unsolved_and_propagates_unknown() {
        let mut v =
            json!({"resolved":false,"metrics":{"usage":{"output":32,"input":100,"cached":70}}});
        assert!(costs(&[v.clone()])["output_per_pass"].is_null());
        let fail = v.clone();
        v["resolved"] = json!(true);
        assert_eq!(costs(&[v.clone(), fail])["output_per_pass"], 64.0);
        assert_eq!(costs(&[v.clone()])["uncached"], 30);
        assert!(costs(&[v, json!({"resolved":null})])["output_per_pass"].is_null());
    }
    #[test]
    fn only_retry_rejected_checkout_before_model_log() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        let st =
            json!({"action":"run","failure":"patch","error":"FileNotFoundError","process_exit":1});
        fs::create_dir(p.join("session")).unwrap();
        for name in ["naiveagent", "fastagent"] {
            fs::write(
                p.join("trace.log"),
                format!("{name}: expected clean Git worktree and GNU coreutils\n"),
            )
            .unwrap();
            assert!(checkout_rejected(p, &st));
        }
        fs::write(p.join("session/events.jsonl"), "").unwrap();
        assert!(!checkout_rejected(p, &st));
    }
    #[test]
    fn never_reroll() {
        for (phase, grade, expected) in [
            ("agent", false, false),
            ("patch", false, false),
            ("create_agent", false, true),
            ("create_verifier", true, true),
            ("grade", true, true),
        ] {
            let mut st = json!({"cleaned":true,"complete":false,"failure":phase});
            assert_eq!(can_retry(&st, grade), expected);
            st["complete"] = json!(true);
            assert!(!can_retry(&st, grade));
            st["complete"] = json!(false);
            st["cleaned"] = json!(false);
            assert!(!can_retry(&st, grade));
        }
    }
    #[test]
    fn resume_reuses_completed_agent_and_checks_patch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let a = Options::try_parse_from([
            "eval",
            "--resume",
            "--binary",
            "unused",
            "--fixture",
            "unused",
            "--out",
            "unused",
            "--indices",
            "0",
        ])
        .unwrap();
        let run = dir.join("run-1");
        fs::create_dir(&run).unwrap();
        let mut first = json!({"action":"run","index":0,"complete":true,"cleaned":true});
        save(&run.join("trial.json"), &first).unwrap();
        assert_eq!(invoke(&a, dir, 0, None).unwrap().0, run);
        first["complete"] = json!(false);
        first["failure"] = json!("agent");
        save(&run.join("trial.json"), &first).unwrap();
        assert!(invoke(&a, dir, 0, None).is_err());
        let patch = dir.join("change.patch");
        fs::write(&patch, "a").unwrap();
        let grade = dir.join("grade-1");
        fs::create_dir(&grade).unwrap();
        save(
            &grade.join("trial.json"),
            &json!({"action":"grade","index":0,"complete":true,
        "cleaned":true,"patch_sha256":sha(&patch).unwrap()}),
        )
        .unwrap();
        assert!(invoke(&a, dir, 0, Some(&patch)).is_ok());
        fs::write(&patch, "b").unwrap();
        assert!(invoke(&a, dir, 0, Some(&patch)).is_err());
        assert!(!dir.join("run-2").exists());
    }
}
