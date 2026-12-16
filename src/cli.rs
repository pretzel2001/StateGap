use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "stategap",
    version,
    about = "Read-only local CLI to detect drift between Docker Compose configs and running containers"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Inspect running Compose containers against declared config sources
    Inspect(InspectArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FailOnPolicy {
    /// Fail (exit 1) only on drift or missing findings (default)
    Drift,
    /// Fail (exit 1) on drift, missing, or unavailable findings
    Unavailable,
}

#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Path(s) to Docker Compose YAML file(s); later files override earlier ones
    #[arg(short = 'f', long = "file", value_name = "PATH")]
    pub file: Vec<PathBuf>,

    /// Compose project name override for container discovery
    #[arg(short = 'p', long = "project", value_name = "NAME")]
    pub project: Option<String>,

    /// Emit machine-readable JSON output
    #[arg(long)]
    pub json: bool,

    /// Disable ANSI color output
    #[arg(long = "no-color")]
    pub no_color: bool,

    /// Print line-by-line diff in terminal output when drift is detected (opt-in)
    #[arg(long, conflicts_with = "json")]
    pub diff: bool,

    /// Exit-code failure policy
    #[arg(long = "fail-on", value_enum, default_value_t = FailOnPolicy::Drift)]
    pub fail_on: FailOnPolicy,

    /// Re-run the inspection every SECONDS until interrupted
    #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u64).range(1..))]
    pub watch: Option<u64>,
}
