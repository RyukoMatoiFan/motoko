use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

pub fn ensure_tools_available() -> Result<()> {
    which::which("ffmpeg").context("ffmpeg not found in PATH")?;
    which::which("ffprobe").context("ffprobe not found in PATH")?;
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Probe {
    pub format: Option<ProbeFormat>,
    pub streams: Vec<ProbeStream>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProbeFormat {
    pub filename: Option<String>,
    pub format_name: Option<String>,
    pub duration: Option<String>,
    pub size: Option<String>,
    pub bit_rate: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProbeStream {
    pub codec_type: Option<String>,
    pub codec_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub r_frame_rate: Option<String>,
    pub avg_frame_rate: Option<String>,
}

pub fn ffprobe(path: &Path) -> Result<Probe> {
    let out = Command::new("ffprobe")
        .stdin(std::process::Stdio::null())
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(path)
        .output()
        .with_context(|| "running ffprobe")?;

    if !out.status.success() {
        bail!("ffprobe failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let probe: Probe = serde_json::from_slice(&out.stdout)?;
    Ok(probe)
}

pub fn format_probe_human(p: &Probe) -> String {
    let mut s = String::new();
    if let Some(f) = &p.format {
        s.push_str(&format!("format: {:?}\n", f.format_name));
        s.push_str(&format!("duration: {:?}\n", f.duration));
        s.push_str(&format!("bitrate: {:?}\n", f.bit_rate));
    }
    for (i, st) in p.streams.iter().enumerate() {
        s.push_str(&format!(
            "stream {}: type={:?} codec={:?} {}x{} fps={:?}\n",
            i,
            st.codec_type,
            st.codec_name,
            st.width.unwrap_or(0),
            st.height.unwrap_or(0),
            st.avg_frame_rate.as_ref().or(st.r_frame_rate.as_ref())
        ));
    }
    s
}
