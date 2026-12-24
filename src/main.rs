use clap::Parser;
use std::process::ExitCode;
fn dispatch() -> anyhow::Result<ExitCode> {
    let mut it = std::env::args().skip(1);
    match it.next().as_deref() {
        Some("apply") => {
            let dir = it
                .next()
                .ok_or_else(|| anyhow::anyhow!("expected session directory"))?;
            let repo = it
                .next()
                .ok_or_else(|| anyhow::anyhow!("expected target checkout"))?;
            let confirm = match it.next().as_deref() {
                None => false,
                Some("--confirm") => true,
                _ => anyhow::bail!("expected --confirm"),
            };
            anyhow::ensure!(it.next().is_none(), "too many arguments");
            fastagent::store::apply_patch(dir.as_ref(), repo.as_ref(), confirm)?;
        }
        Some(op @ ("pause" | "cancel" | "steer" | "inspect" | "replay")) => {
            let dir = it
                .next()
                .ok_or_else(|| anyhow::anyhow!("expected session directory"))?;
            if matches!(op, "inspect" | "replay") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&fastagent::store::inspect(dir.as_ref())?)?
                );
            } else {
                fastagent::store::send(dir.as_ref(), op, &it.collect::<Vec<_>>().join(" "))?;
                eprintln!("{op} queued, takes effect at the next operation boundary");
            }
        }
        _ => {
            let args = fastagent::Args::parse();
            let strict = args.strict_exit;
            let stats = fastagent::run(args)?;
            if strict {
                return Ok(ExitCode::from(match stats.stop.as_str() {
                    "cancelled" => 130,
                    "paused" | "operation_unknown" => 4,
                    "done" if stats.delivery == "reported" => 0,
                    _ => 3,
                }));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
fn main() -> ExitCode {
    match dispatch() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fastagent: {e:#}");
            ExitCode::FAILURE
        }
    }
}
