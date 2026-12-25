use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub struct RunManifest {
    pub app: String,
    pub version: String,
    pub seed: u64,
    pub started_utc: String,
    pub pipeline: String,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FileEntry {
    pub input: PathBuf,
    pub output: PathBuf,
    pub status: String,
    pub error: Option<String>,
    pub elapsed_ms: u128,
}

impl RunManifest {
    pub fn new(seed: u64, pipeline: String) -> Self {
        Self {
            app: "motoko".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            seed,
            started_utc: chrono::Utc::now().to_rfc3339(),
            pipeline,
            entries: vec![],
        }
    }
}
