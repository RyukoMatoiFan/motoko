use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobSetBuilder};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn default_include() -> Vec<String> {
    vec![
        "*.png", "*.jpg", "*.jpeg", "*.webp", "*.mp4", "*.mov", "*.mkv", "*.webm", "*.avi",
        "*.m4v", "*.ts", "*.flv", "*.wmv",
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
        b.add(
            GlobBuilder::new(&p)
                .case_insensitive(true)
                .build()
                .with_context(|| format!("bad glob: {}", p))?,
        );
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
    if preserve_structure {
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
    }
}

#[test]
fn glob_and_existing_output() {
    let d = tempfile::tempdir().unwrap();
    let base = d.path().join("in");
    let nested = base.join("sub");
    std::fs::create_dir_all(&nested).unwrap();
    for name in ["x.JPG", "a.MP4", "skip.txt"] {
        std::fs::write(nested.join(name), []).unwrap();
    }
    let roots = [base];
    let files = collect_inputs(&roots, true, &[]).unwrap();
    assert_eq!(files.len(), 2);
    let out = d.path().join("out");
    std::fs::create_dir_all(out.join("sub")).unwrap();
    let dest = out.join("sub/a.MP4");
    std::fs::write(&dest, []).unwrap();
    assert_eq!(make_output_path(&files[0], &roots, &out, true), dest);
    assert_eq!(
        make_output_path(&files[0], &roots, &out, false),
        out.join("a.MP4")
    );
}
