use anyhow::{bail, Context, Result};
use libloading::{Library, Symbol};
use std::collections::HashMap;
use std::ffi::CString;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The function signature that all plugins must export
type PluginProcessFn = unsafe extern "C" fn(
    input_path: *const c_char,
    output_path: *const c_char,
    params: *const c_char,
) -> i32;

/// Represents a loaded plugin
pub struct Plugin {
    _lib: Library,
    process_fn: PluginProcessFn,
    pub name: String,
}

impl Plugin {
    /// Call the plugin's process function
    pub fn process(&self, input: &Path, output: &Path, params: &str) -> Result<()> {
        let input_c = CString::new(input.to_string_lossy().as_ref())?;
        let output_c = CString::new(output.to_string_lossy().as_ref())?;
        let params_c = CString::new(params)?;

        let result =
            unsafe { (self.process_fn)(input_c.as_ptr(), output_c.as_ptr(), params_c.as_ptr()) };

        if result == 0 {
            Ok(())
        } else {
            bail!("Plugin '{}' failed with code {}", self.name, result)
        }
    }
}

/// Manages plugin discovery, compilation, and loading
pub struct PluginManager {
    plugins: HashMap<String, Plugin>,
    cache_dir: PathBuf,
    sources: Vec<String>,
    plugins_dir: PathBuf,
}

impl PluginManager {
    /// Create a new plugin manager
    pub fn new() -> Result<Self> {
        let local = std::env::current_dir()?.join("plugins");
        let plugins_dir = if local.is_dir() {
            local
        } else {
            std::env::current_exe()?
                .ancestors()
                .skip(1)
                .map(|p| p.join("plugins"))
                .find(|p| p.is_dir())
                .unwrap_or(local)
        };
        let mut sources = Vec::new();
        if plugins_dir.is_dir() {
            for entry in std::fs::read_dir(&plugins_dir)? {
                let path = entry?.path();
                if path.extension().is_some_and(|s| s == "rs") && path.is_file() {
                    sources.push(
                        path.file_stem()
                            .context("missing plugin name")?
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
        sources.sort();
        Ok(Self {
            plugins: HashMap::new(),
            cache_dir: plugins_dir.join(".cache"),
            plugins_dir,
            sources,
        })
    }

    pub fn prepare(&mut self, ops: &mut [crate::ops::Op], prefer: bool, dry: bool) -> Result<()> {
        use crate::ops::Op;
        for op in ops {
            if let Op::Restore { name, params } = op {
                if prefer {
                    if let Some(source) = self.sources.iter().find(|s| s.eq_ignore_ascii_case(name))
                    {
                        *op = Op::Plugin {
                            name: source.clone(),
                            params: params.clone(),
                        };
                    }
                }
            }
            if let Op::Plugin { name, .. } = op {
                if !dry && !self.plugins.contains_key(name) {
                    self.load_plugin(name, &self.plugins_dir.join(format!("{name}.rs")))?;
                }
            }
        }
        Ok(())
    }

    /// Load a single plugin by name and source path
    fn load_plugin(&mut self, name: &str, source_path: &Path) -> Result<()> {
        // Check if we need to recompile
        std::fs::create_dir_all(&self.cache_dir)?;
        let lib_path = self.get_lib_path(name);

        if !lib_path.exists() || Self::needs_recompile(source_path, &lib_path)? {
            println!("    Compiling {}...", name);
            self.compile_plugin(name, source_path)?;
        } else {
            println!("    Using cached version");
        }

        // Load the compiled library
        let plugin = unsafe {
            let lib = Library::new(&lib_path)
                .with_context(|| format!("Failed to load library: {:?}", lib_path))?;

            let process_fn: Symbol<PluginProcessFn> = lib
                .get(b"motoko_plugin_process")
                .context("Plugin must export 'motoko_plugin_process' function")?;

            Plugin {
                process_fn: *process_fn,
                _lib: lib,
                name: name.to_string(),
            }
        };

        self.plugins.insert(name.to_string(), plugin);
        Ok(())
    }

    /// Get the path to the compiled library for a plugin
    fn get_lib_path(&self, name: &str) -> PathBuf {
        self.cache_dir.join(library_name(name))
    }

    /// Check if recompilation is needed
    fn needs_recompile(source: &Path, lib: &Path) -> Result<bool> {
        let source_time = std::fs::metadata(source)?.modified()?;
        let lib_time = std::fs::metadata(lib)?.modified()?;
        let common = source.parent().unwrap().join("common");
        if common.is_dir() {
            for entry in std::fs::read_dir(common)? {
                if entry?.metadata()?.modified()? > lib_time {
                    return Ok(true);
                }
            }
        }
        Ok(source_time > lib_time)
    }

    /// Compile a plugin from source
    fn compile_plugin(&self, name: &str, source_path: &Path) -> Result<()> {
        // Create a temporary Cargo project
        let temp_dir = tempfile::tempdir()?;
        let project_dir = temp_dir.path().join("plugin_build");

        std::fs::create_dir(&project_dir)?;

        // Write Cargo.toml
        let cargo_toml = format!(
            r#"[package]
name = "motoko_plugin_{}"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]
path = {}

[dependencies]
anyhow = "1"
"#,
            name,
            serde_json::to_string(&source_path.to_string_lossy())?
        );
        std::fs::write(project_dir.join("Cargo.toml"), cargo_toml)?;

        // Run cargo build
        let output = Command::new("cargo")
            .stdin(std::process::Stdio::null())
            .env("CARGO_TARGET_DIR", project_dir.join("target"))
            .arg("build")
            .arg("--release")
            .arg("--quiet")
            .current_dir(&project_dir)
            .output()
            .context("Failed to run cargo. Is Rust installed?")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Compilation failed:\n{}", stderr);
        }

        // Copy compiled library to cache
        let lib_name = self
            .get_lib_path(name)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let compiled_lib = project_dir.join("target").join("release").join(&lib_name);

        if !compiled_lib.exists() {
            bail!("Compiled library not found at: {:?}", compiled_lib);
        }

        std::fs::copy(&compiled_lib, &self.get_lib_path(name))?;

        Ok(())
    }

    /// Get a plugin by name
    pub fn get(&self, name: &str) -> Option<&Plugin> {
        self.plugins.get(name)
    }

    pub fn list_plugins(&self) -> Vec<&str> {
        crate::restore::NAMES
            .iter()
            .copied()
            .chain(self.sources.iter().map(String::as_str).filter(|s| {
                !crate::restore::NAMES
                    .iter()
                    .any(|b| b.eq_ignore_ascii_case(s))
            }))
            .collect()
    }
}

fn library_name(name: &str) -> String {
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    format!(
        "{DLL_PREFIX}motoko_plugin_{}{DLL_SUFFIX}",
        name.replace('-', "_")
    )
}

#[test]
fn library_and_override() {
    assert_eq!(
        library_name("my-fx"),
        format!(
            "{}motoko_plugin_my_fx{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        )
    );
    let mut mgr = PluginManager::new().unwrap();
    mgr.sources = vec!["rev_denoise".into()];
    let mut ops = crate::ops::parse_pipe("rev_denoise", &[]).unwrap();
    mgr.prepare(&mut ops, false, true).unwrap();
    assert!(matches!(ops[0], crate::ops::Op::Restore { .. }));
    mgr.prepare(&mut ops, true, true).unwrap();
    assert!(matches!(ops[0], crate::ops::Op::Plugin { .. }));
}
