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

pub fn validate_pipeline(cfg: &PipelineFile, plugins: &[&str]) -> Result<Vec<crate::ops::Op>> {
    if cfg.version != 1 {
        bail!("Unsupported pipeline version: {}", cfg.version);
    }
    if cfg.pipeline.is_empty() {
        bail!("pipeline is empty");
    }
    yaml_ops_to_internal(&cfg.pipeline, plugins)
}

fn yaml_ops_to_internal(items: &[OpConfig], plugins: &[&str]) -> Result<Vec<crate::ops::Op>> {
    items
        .iter()
        .map(|item| {
            let params = item.params.get("params").unwrap_or(&item.params);
            let mut kv = std::collections::BTreeMap::new();
            let mut pool: Vec<String> = Vec::new();
            for (k, v) in params
                .as_mapping()
                .context("Expected a mapping of parameters")?
            {
                let key = k
                    .as_str()
                    .context("Expected string parameter name")?
                    .to_lowercase();
                if key == "texts" && item.op.eq_ignore_ascii_case("overlay_text") {
                    pool = serde_yaml::from_value(v.clone())?;
                    continue;
                }
                let value = match v {
                    serde_yaml::Value::String(s) => s.clone(),
                    serde_yaml::Value::Bool(b) => b.to_string(),
                    serde_yaml::Value::Number(n) => n.to_string(),
                    _ => bail!("Expected scalar for {key}"),
                };
                kv.insert(key, value);
            }
            if !pool.is_empty() {
                kv.remove("texts_file");
            }
            let mut op = crate::ops::from_params(&item.op, kv, plugins)?;
            if let crate::ops::Op::OverlayText { texts, .. } = &mut op {
                if !pool.is_empty() {
                    *texts = pool;
                }
            }
            Ok(op)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples() {
        for (name, count) in [
            ("pipeline", 3),
            ("reverse_pipeline", 3),
            ("ml_restore_pipeline", 1),
        ] {
            let cfg = load_pipeline(Path::new(&format!("examples/{name}.yaml"))).unwrap();
            let ops = validate_pipeline(&cfg, &["ml_restore"]).unwrap();
            assert_eq!(ops.len(), count);
            if name == "ml_restore_pipeline" {
                assert!(validate_pipeline(&cfg, &[]).is_err());
                assert!(
                    matches!(&ops[0],crate::ops::Op::Plugin{params,..} if params.contains("stages=denoise,deblock,sharpen"))
                );
            }
        }
    }
    #[test]
    fn nested_flat_and_plugins() {
        use crate::ops::Op;
        let items:Vec<OpConfig>=serde_yaml::from_str("- op: noise\n  params: {strength: 4}\n- op: noise\n  strength: 4\n- op: My-Fx\n  params: {test: true}\n- op: rev_deblur").unwrap();
        let ops = yaml_ops_to_internal(&items, &["my-fx"]).unwrap();
        for op in &ops[..2] {
            assert!(matches!(op,Op::Noise{strength,..} if *strength==4.0))
        }
        assert!(matches!(&ops[2],Op::Plugin{name,params} if name=="my-fx" && params=="test=true"));
        assert!(matches!(&ops[3], Op::Restore { .. }));
    }
}
