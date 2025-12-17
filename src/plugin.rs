use anyhow::{bail, Context, Result};
use libloading::{Library, Symbol};
use std::collections::HashMap;
use std::ffi::CString;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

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
    plugins_dir: PathBuf,
}

impl PluginManager {
    /// Create a new plugin manager
    pub fn new() -> Result<Self> {
        let plugins_dir = Self::get_plugins_dir()?;
        let cache_dir = Self::get_cache_dir()?;

        std::fs::create_dir_all(&plugins_dir)?;
        std::fs::create_dir_all(&cache_dir)?;

        Ok(Self {
            plugins: HashMap::new(),
            cache_dir,
            plugins_dir,
        })
    }

    /// Get the plugins directory (./plugins)
    fn get_plugins_dir() -> Result<PathBuf> {
        Ok(PathBuf::from("./plugins"))
    }

    /// Get the cache directory (./plugins/.cache)
    fn get_cache_dir() -> Result<PathBuf> {
        Ok(PathBuf::from("./plugins/.cache"))
    }

    /// Discover and load all plugins
    pub fn load_all(&mut self) -> Result<()> {
        println!("Scanning for plugins in: {:?}", self.plugins_dir);

        for entry in WalkDir::new(&self.plugins_dir)
            .max_depth(1)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .context("Invalid plugin filename")?
                    .to_string();

                match self.load_plugin(&name, path) {
                    Ok(_) => println!("  ✓ Loaded plugin: {}", name),
                    Err(e) => eprintln!("  ✗ Failed to load plugin '{}': {:#}", name, e),
                }
            }
        }

        Ok(())
    }

    /// Load a single plugin by name and source path
    fn load_plugin(&mut self, name: &str, source_path: &Path) -> Result<()> {
        // Check if we need to recompile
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
        #[cfg(target_os = "windows")]
        let ext = "dll";
        #[cfg(target_os = "macos")]
        let ext = "dylib";
        #[cfg(target_os = "linux")]
        let ext = "so";

        self.cache_dir
            .join(format!("motoko_plugin_{}.{}", name, ext))
    }

    /// Check if recompilation is needed
    fn needs_recompile(source: &Path, lib: &Path) -> Result<bool> {
        let source_time = std::fs::metadata(source)?.modified()?;
        let lib_time = std::fs::metadata(lib)?.modified()?;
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

[dependencies]
anyhow = "1"
"#,
            name
        );
        std::fs::write(project_dir.join("Cargo.toml"), cargo_toml)?;

        // Create src directory and copy plugin source
        let src_dir = project_dir.join("src");
        std::fs::create_dir(&src_dir)?;
        std::fs::copy(source_path, src_dir.join("lib.rs"))?;

        // Run cargo build
        let output = Command::new("cargo")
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

    /// List all loaded plugins
    pub fn list_plugins(&self) -> Vec<&str> {
        self.plugins.keys().map(|s| s.as_str()).collect()
    }

    /// Get the plugins directory path for user reference
    #[allow(dead_code)]
    pub fn get_plugins_directory(&self) -> &Path {
        &self.plugins_dir
    }
}
