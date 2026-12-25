use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "motoko", version, about = "Motoko: CLI image/video corruptor")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// List supported corruption operators
    Ops,

    /// Probe media info via ffprobe
    Probe {
        path: PathBuf,
        /// Output raw JSON
        #[arg(long)]
        json: bool,
    },

    /// Apply corruption pipeline to files/folders
    Corrupt(CorruptArgs),

    /// Run a YAML pipeline config
    Run {
        pipeline: PathBuf,
        #[arg(long)]
        prefer_plugins: bool,
        /// Override seed in YAML
        #[arg(long)]
        seed: Option<u64>,
    },

    /// Validate YAML pipeline config
    Validate { pipeline: PathBuf },
}

#[derive(Args, Debug, Clone)]
pub struct CorruptArgs {
    /// Prefer matching Rust sources over built-in restoration filters
    #[arg(long)]
    pub prefer_plugins: bool,
    /// Input paths (files or folders)
    pub inputs: Vec<PathBuf>,

    /// Output directory
    #[arg(long)]
    pub out: PathBuf,

    /// Recursively scan folders
    #[arg(long, default_value_t = false)]
    pub recurse: bool,

    /// Glob patterns to include (repeatable). If empty, uses default extensions.
    #[arg(long)]
    pub include: Vec<String>,

    /// Corruption pipeline string: "op:k=v | op:k=v"
    #[arg(long)]
    pub pipe: String,

    /// Random seed for deterministic per-file variations
    #[arg(long, default_value_t = 0)]
    pub seed: u64,

    /// Number of parallel workers (0 = auto)
    #[arg(long, default_value_t = 0)]
    pub workers: usize,

    /// Disable preserving input folder structure under output
    #[arg(long="no-preserve-structure", action=clap::ArgAction::SetFalse)]
    pub preserve_structure: bool,

    /// Overwrite outputs if they exist
    #[arg(long, default_value_t = false)]
    pub overwrite: bool,

    /// Dry-run: print plan, do not execute ffmpeg
    #[arg(long, default_value_t = false)]
    pub dry_run: bool,

    /// Disable writing manifest JSON into output directory
    #[arg(long="no-manifest", action=clap::ArgAction::SetFalse)]
    pub manifest: bool,

    /// Output format: mp4, gif, webm, png, jpg (default: same as input)
    #[arg(long)]
    pub format: Option<String>,
}
