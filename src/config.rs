use anyhow::{Result, ensure};
use clap::Parser;
use std::path::PathBuf;

// Older deployments may still export the original names. Prefer the new ones,
// including when the caller explicitly sets an empty value.
fn setting(primary: &'static str, legacy: &'static str) -> &'static str {
    if std::env::var_os(primary).is_none() && std::env::var_os(legacy).is_some() {
        legacy
    } else {
        primary
    }
}

#[derive(Parser, Debug)]
#[command(
    bin_name = "fastagent",
    version,
    after_help = "Session controls: fastagent inspect|replay|pause|cancel DIR, fastagent steer DIR TEXT. Resume in a fresh workspace with --resume-from DIR and identical limits. Review a patch with fastagent apply DIR REPO, then add --confirm to apply.",
    about = "Fast Agent solves a coding task in a disposable container and writes a patch for review."
)]
pub struct Args {
    /// Trusted local Linux image with project dependencies already installed
    #[arg(long, required_unless_present = "stdio", conflicts_with = "stdio")]
    pub image: Option<String>,
    /// Trusted controller supplies an isolated checkout and executes JSONL requests on stdout
    #[arg(long)]
    pub stdio: bool,
    /// Container engine for --image
    #[arg(long,default_value="docker",value_parser=["docker","podman"])]
    pub runtime: String,
    /// Clean Git project root for --image (snapshot of HEAD)
    #[arg(long, default_value = ".")]
    pub repo: PathBuf,
    /// Messages API base URL with optional /v1 suffix
    #[arg(long, env = setting("FASTAGENT_BASE_URL", "NAIVEAGENT_BASE_URL"))]
    pub base_url: String,
    #[arg(long, env = setting("FASTAGENT_MODEL", "NAIVEAGENT_MODEL"))]
    pub model: String,
    /// Text file containing the task
    #[arg(long, conflicts_with = "task", required_unless_present_any = ["task","resume_from"])]
    pub task_file: Option<PathBuf>,
    /// Task description, as one quoted argument
    pub task: Option<String>,
    /// New run directory. Defaults to runs/<session UUID>
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Return nonzero for a partial result, pause or cancellation (legacy default is patch export success)
    #[arg(long)]
    pub strict_exit: bool,
    /// Persist private checkpoints, user inputs and patches for interruption and continuation
    #[arg(long)]
    pub durable: bool,
    /// Continue a durable session in a fresh checkout with the same baseline and limits
    #[arg(long)]
    pub resume_from: Option<PathBuf>,
    /// Permit bounded file reads only. No shell or workspace modifications.
    #[arg(long, conflicts_with = "require_patch")]
    pub read_only: bool,
    /// Retry once if model ends without changes
    #[arg(long)]
    pub require_patch: bool,
    /// Recheck task and working tree once within the original token and time budgets
    #[arg(long)]
    pub review: bool,
    /// Max generated tokens across all replies, including thinking
    #[arg(long, default_value_t = 40000)]
    pub max_output: u64,
    /// Do not start another request after this cumulative input usage (includes hits)
    #[arg(long, default_value_t = 4000000)]
    pub max_input: u64,
    /// Compact history above this measured context size
    #[arg(long, default_value_t = 85000)]
    pub context: u64,
    /// Use default for generic Messages servers without CED effort controls
    #[arg(long,default_value="adaptive",value_parser=["default","adaptive","off","low","high","max"])]
    pub effort: String,
    #[arg(long, default_value_t = 90)]
    pub turns: u64,
    /// Agent time budget. Snapshot and final patch capture are separate
    #[arg(long, default_value_t = 1800)]
    pub seconds: u64,
    #[arg(long, default_value_t = 0.8)]
    pub temperature: f64,
    /// Max bytes returned to the model per tool
    #[arg(long, default_value_t = 6800)]
    pub tool_bytes: usize,
}
impl Args {
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.turns > 0 && self.max_output > 0 && self.max_input > 0,
            "budgets must be positive"
        );
        ensure!(
            (1..=43200).contains(&self.seconds),
            "seconds must be 1..43200"
        );
        ensure!(
            (512..=64000).contains(&self.tool_bytes),
            "tool bytes must be 512..64000"
        );
        ensure!(
            (4096..=196608).contains(&self.context),
            "context must be 4096..196608"
        );
        ensure!(
            (0.0..=1.0).contains(&self.temperature),
            "temperature must be 0..1"
        );
        Ok(())
    }
}
