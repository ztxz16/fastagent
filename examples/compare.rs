//! Paired first-attempt comparison. Reads local aggregate data only.
//!   cargo run --example compare -- OLD_RUN_DIR NEW_RUN_DIR
//!   cargo run --example compare -- benchmarks/v03-results.json fresh-control fresh-new
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug)]
struct Trial {
    name: String,
    base: String,
    solved: bool,
    usage: Option<[u64; 3]>,
}
#[derive(Debug)]
struct Batch {
    rows: BTreeMap<u64, Trial>,
    plan: Value,
}
fn parse(plan: &Value, data: &Value, archive: bool) -> Result<Batch> {
    let mut rows = BTreeMap::new();
    for r in data.as_array().context("expected task array")? {
        let number = r["index"].as_u64().context("missing index")?;
        let name = r["task"].as_str().context("missing task identity")?;
        let base = r["base"].as_str().context("missing benchmark revision")?;
        ensure!(!base.is_empty() && !name.is_empty(), "blank identity");
        let (key, verified, metric) = if archive {
            ("passed", "graded", r)
        } else {
            ("resolved", "verified", &r["metrics"])
        };
        let solved = r[key]
            .as_bool()
            .context("unresolved task, reconcile the batch before comparing")?;
        let no_patch = r["no_patch"] == true || metric["patch_bytes"] == 0;
        ensure!(
            if no_patch {
                !solved
            } else {
                r[verified] == true
            },
            "invalid verdict or missing verifier for {number}"
        );
        let u = if archive { r } else { &metric["usage"] };
        let usage = match (
            u["output"].as_u64(),
            u["input"].as_u64(),
            u["cached"].as_u64(),
        ) {
            (Some(o), Some(i), Some(c)) if metric["budget_uncertain"] != true => {
                Some([o, i, i.checked_sub(c).context("cached exceeds input")?])
            }
            _ => None,
        };
        ensure!(
            rows.insert(
                number,
                Trial {
                    name: name.into(),
                    base: base.into(),
                    solved,
                    usage
                }
            )
            .is_none(),
            "duplicate index {number}"
        );
    }
    ensure!(
        !rows.is_empty() && rows.len() <= 113,
        "expected 1..113 tasks"
    );
    let mut expected: Vec<_> = plan["indices"]
        .as_array()
        .context("missing plan")?
        .iter()
        .map(|n| n.as_u64().context("invalid task number"))
        .collect::<Result<_>>()?;
    expected.sort_unstable();
    ensure!(
        rows.keys().copied().eq(expected),
        "incomplete batch or unexpected rows"
    );
    Ok(Batch {
        rows,
        plan: plan.clone(),
    })
}
fn load(dir: &str) -> Result<Batch> {
    let read = |p: &str| -> Result<Value> {
        Ok(serde_json::from_slice(&fs::read(Path::new(dir).join(p))?)?)
    };
    let metadata = read("plan.json")?;
    let summary = read("results.json")?;
    ensure!(
        summary["errors"] == 0,
        "batch errors, reconcile before comparing"
    );
    let b = parse(&metadata, &summary["tasks"], false)?;
    ensure!(
        summary["total"] == b.rows.len()
            && summary["passed"] == b.rows.values().filter(|r| r.solved).count(),
        "inconsistent totals"
    );
    Ok(b)
}
fn cost(b: &Batch) -> Result<Value> {
    let n = b.rows.values().filter(|r| r.solved).count();
    let mut totals = [0u64; 3];
    let mut unknown = 0;
    for r in b.rows.values() {
        if let Some(use_) = r.usage {
            for (total, add) in totals.iter_mut().zip(use_) {
                *total = total.checked_add(add).context("token total overflow")?;
            }
        } else {
            unknown += 1;
        }
    }
    let per_pass = (n > 0 && unknown == 0).then(|| totals.map(|x| x as f64 / n as f64));
    Ok(json!({"passed":n,"unknown_usage":unknown,"known_total":totals,"per_pass":per_pass}))
}
// Exact distribution of the empirical paired bootstrap, without random sampling.
// Resample n whole task pairs, each contributing -1, 0 or +1.
fn interval(n: usize, wins: usize, losses: usize) -> [f64; 2] {
    let mut p = vec![1.0];
    for _ in 0..n {
        let mut v = vec![0.; p.len() + 2];
        for (i, prob) in p.iter().enumerate() {
            for (j, count) in [losses, n - wins - losses, wins].into_iter().enumerate() {
                v[i + j] += prob * count as f64 / n as f64;
            }
        }
        p = v;
    }
    [0.025, 0.975].map(|target| {
        let mut c = 0.;
        let index = p
            .iter()
            .position(|prob| {
                c += prob;
                c >= target
            })
            .unwrap();
        (index as f64 - n as f64) / n as f64
    })
}
fn compare(left: &Batch, right: &Batch) -> Result<Value> {
    ensure!(
        left.rows.keys().eq(right.rows.keys()),
        "different task sets"
    );
    let mut both = Vec::new();
    let mut neither = Vec::new();
    let mut lost = Vec::new();
    let mut gained = Vec::new();
    for (&k, old) in &left.rows {
        let new = &right.rows[&k];
        ensure!(
            old.base == new.base && old.name == new.name,
            "task or base mismatch at {k}"
        );
        match (old.solved, new.solved) {
            (true, true) => both.push(k),
            (false, false) => neither.push(k),
            (true, false) => lost.push(k),
            (false, true) => gained.push(k),
        }
    }
    let n = left.rows.len();
    let check = [
        "context",
        "max_input",
        "tokens",
        "turns",
        "seconds",
        "temperature",
        "review",
        "effort",
        "agent_gib",
        "verifier_gib",
        "jobs",
        "fixture_sha256",
        "adapter_sha256",
    ];
    let different = check
        .iter()
        .filter(|&&k| left.plan[k] != right.plan[k])
        .collect::<Vec<_>>();
    let missing = check
        .iter()
        .filter(|&&k| left.plan[k].is_null() || right.plan[k].is_null())
        .collect::<Vec<_>>();
    Ok(json!({
        "tasks":n,"cost_columns":["generated","logical_input","uncached_input"],
        "left":cost(left)?,"right":cost(right)?,
        "gained":gained,"lost":lost,"both":both,"neither":neither,
        "change_fraction":(gained.len()as f64-lost.len()as f64)/n as f64,
        "paired_bootstrap_95":interval(n,gained.len(),lost.len()),
        "different_plan_fields":different,"missing_plan_fields":missing
    }))
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (a, b) = match args.as_slice() {
        [a, b] => (load(a)?, load(b)?),
        [file, a, b] => {
            let data: Value = serde_json::from_slice(&fs::read(file)?)?;
            let entry = |k: &str| {
                let group = &data["runs"][k];
                parse(&group["plan"], &group["rows"], true)
            };
            (entry(a)?, entry(b)?)
        }
        _ => bail!("provide two run directories or a results archive and two run labels"),
    };
    println!("{}", serde_json::to_string_pretty(&compare(&a, &b)?)?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Value {
        json!([{"index":1,"task":"a","base":"A","passed":true,"graded":true,"output":20,"input":40,"cached":5},
        {"index":0,"task":"b","base":"B","passed":false,"patch_bytes":0,"output":40,"input":15,"cached":10}])
    }
    fn batch(v: Value) -> Result<Batch> {
        parse(&json!({"indices":[0,1]}), &v, true)
    }
    #[test]
    fn charges_failures_and_aligns_rows() -> Result<()> {
        let a = batch(sample())?;
        let mut b = sample();
        b.as_array_mut().unwrap().reverse();
        b[0]["passed"] = json!(true);
        b[0]["graded"] = json!(true);
        b[0]["patch_bytes"] = json!(10);
        let s = compare(&a, &batch(b)?)?;
        assert_eq!(s["left"]["per_pass"][0], 60.);
        assert_eq!(s["right"]["per_pass"][2], 20.);
        assert_eq!(s["gained"], json!([0]));
        assert_eq!(s["paired_bootstrap_95"], json!([0., 1.]));
        Ok(())
    }
    #[test]
    fn rejects_mismatched_incomplete_and_ungraded() {
        let a = batch(sample()).unwrap();
        let mut b = sample();
        b[0]["base"] = json!("C");
        assert!(compare(&a, &batch(b).unwrap()).is_err());
        for (k, v) in [
            ("index", json!(0)),
            ("graded", json!(false)),
            ("passed", Value::Null),
            ("cached", json!(50)),
        ] {
            let mut bad = sample();
            bad[0][k] = v;
            assert!(batch(bad).is_err());
        }
        assert!(batch(json!([sample()[0]])).is_err());
    }
    #[test]
    fn zero_pass_or_usage_unknown_has_no_unit_cost() {
        for (key, value) in [("passed", false), ("budget_uncertain", true)] {
            let mut a = sample();
            a[0][key] = json!(value);
            assert!(cost(&batch(a).unwrap()).unwrap()["per_pass"].is_null());
        }
    }
}
