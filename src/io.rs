use anyhow::{Context, Result};
use chrono::Local;
use globset::{Glob, GlobSetBuilder};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn default_include() -> Vec<String> {
    vec![
        "*.png", "*.jpg", "*.jpeg", "*.webp", "*.mp4", "*.mov", "*.mkv", "*.webm",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect()
}

pub fn collect_inputs(
    inputs: &[PathBuf],
    recurse: bool,
    include: &[String],
) -> Result<Vec<PathBuf>> {
    let patterns = if include.is_empty() {
        default_include()
    } else {
        include.to_vec()
    };

    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(Glob::new(&p).with_context(|| format!("bad glob: {}", p))?);
    }
    let set = b.build()?;

    let mut out = Vec::new();
    for inp in inputs {
        if inp.is_file() {
            if set.is_match(inp) {
                out.push(inp.clone());
            }
        } else if inp.is_dir() {
            if recurse {
                for e in WalkDir::new(inp).into_iter().filter_map(|e| e.ok()) {
                    let p = e.path();
                    if p.is_file() && set.is_match(p) {
                        out.push(p.to_path_buf());
                    }
                }
            } else {
                for e in std::fs::read_dir(inp)? {
                    let p = e?.path();
                    if p.is_file() && set.is_match(&p) {
                        out.push(p);
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

pub fn make_output_path(
    input: &Path,
    base_inputs: &[PathBuf],
    out_dir: &Path,
    preserve_structure: bool,
) -> PathBuf {
    let ext = input.extension().and_then(|x| x.to_str()).unwrap_or("bin");
    let stem = input
        .file_stem()
        .and_then(|x| x.to_str())
        .unwrap_or("output");

    let base_path = if preserve_structure {
        let mut found = None;
        for base in base_inputs {
            // If base is a directory and input is under it, preserve relative structure
            if base.is_dir() && input.starts_with(base) {
                let rel = input.strip_prefix(base).unwrap_or(input);
                if !rel.as_os_str().is_empty() {
                    found = Some(out_dir.join(rel).with_extension(ext));
                    break;
                }
            }
        }
        found.unwrap_or_else(|| {
            let name = input.file_name().unwrap_or_default();
            out_dir.join(name)
        })
    } else {
        // Default: just use the input filename in the output directory
        let name = input.file_name().unwrap_or_default();
        out_dir.join(name)
    };

    // If file already exists, add timestamp to prevent overwriting
    if base_path.exists() {
        let timestamp = Local::now().format("%Y%m%d_%H%M%S");
        let new_stem = format!("{}_{}", stem, timestamp);
        if let Some(parent) = base_path.parent() {
            parent.join(format!("{}.{}", new_stem, ext))
        } else {
            PathBuf::from(format!("{}.{}", new_stem, ext))
        }
    } else {
        base_path
    }
}
