use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PipelineFile {
    pub version: u32,
    pub seed: Option<u64>,
    pub io: IoConfig,
    pub pipeline: Vec<OpConfig>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct IoConfig {
    pub input: PathBuf,
    pub output: PathBuf,
    pub recurse: Option<bool>,
    pub include: Option<Vec<String>>,
    pub preserve_structure: Option<bool>,
    /// Output format: "mp4", "gif", "webm", "png", "jpg" (default: same as input)
    pub format: Option<String>,
    /// Format-specific options
    pub format_opts: Option<FormatOpts>,
}

/// Output format configuration options
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct FormatOpts {
    // GIF options
    pub fps: Option<u32>,
    pub width: Option<u32>,
    pub dither: Option<String>,   // "bayer", "none", "floyd_steinberg"
    pub bayer_scale: Option<u32>, // 1-5
    pub duration: Option<f32>,    // max duration in seconds

    // Video options
    pub crf: Option<u32>,
    pub preset: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct OpConfig {
    pub op: String,
    #[serde(flatten)]
    pub params: serde_yaml::Value,
}

pub fn load_pipeline(path: &Path) -> Result<PipelineFile> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {:?}", path))?;
    let cfg: PipelineFile = serde_yaml::from_str(&text).with_context(|| "parse yaml")?;
    Ok(cfg)
}

pub fn validate_pipeline(cfg: &PipelineFile) -> Result<()> {
    if cfg.version != 1 {
        bail!("Unsupported pipeline version: {}", cfg.version);
    }
    if cfg.pipeline.is_empty() {
        bail!("pipeline is empty");
    }
    Ok(())
}
