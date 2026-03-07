// Motoko Reverse Plugin: Deblock (Compression Artifact Removal)
//
// Counters: h264 (heavy CRF), bitrate (low bitrate), posterize (banding)
// Method:   FFmpeg pp deblock/dering + deband + optional bilateral smoothing
//
// Usage:
//   motoko corrupt compressed.mp4 --out clean/ --pipe "rev_deblock:strength=strong"
//   motoko corrupt blocky.jpg --out clean/ --pipe "rev_deblock:strength=medium:deband=true"
//
// Params:
//   strength  - weak | medium | strong (default: medium)
//   deband    - Also apply debanding true/false (default: false)
//   dering    - Apply deringing true/false (default: true)
//   smooth    - Apply bilateral smoothing 0-5 (default: 0, disabled)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (String, bool, bool, f32) {
    let mut strength = "medium".to_string();
    let mut deband = false;
    let mut dering = true;
    let mut smooth: f32 = 0.0;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "strength" | "s" => strength = v.to_string(),
                "deband" | "db" => deband = v.parse().unwrap_or(false),
                "dering" | "dr" => dering = v.parse().unwrap_or(true),
                "smooth" | "sm" => smooth = v.parse().unwrap_or(0.0),
                _ => {}
            }
        }
    }

    (strength, deband, dering, smooth)
}

fn is_video(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".mp4")
        || lower.ends_with(".mov")
        || lower.ends_with(".mkv")
        || lower.ends_with(".webm")
        || lower.ends_with(".avi")
}

#[no_mangle]
pub extern "C" fn motoko_plugin_process(
    input_path: *const c_char,
    output_path: *const c_char,
    params: *const c_char,
) -> i32 {
    let input = unsafe {
        match CStr::from_ptr(input_path).to_str() {
            Ok(s) => s,
            Err(_) => return 1,
        }
    };
    let output = unsafe {
        match CStr::from_ptr(output_path).to_str() {
            Ok(s) => s,
            Err(_) => return 1,
        }
    };
    let params_str = unsafe {
        match CStr::from_ptr(params).to_str() {
            Ok(s) => s,
            Err(_) => return 1,
        }
    };

    let (strength, deband, dering, smooth) = parse_params(params_str);

    let mut filters: Vec<String> = Vec::new();

    // Post-processing deblock filter
    // pp filter: h/v = horizontal/vertical deblock, a = auto threshold
    // ha/va = auto-threshold H/V deblock, dr = dering
    let pp_filter = match strength.as_str() {
        "weak" => {
            if dering {
                "pp=ha/va/dr".to_string()
            } else {
                "pp=ha/va".to_string()
            }
        }
        "strong" => {
            if dering {
                "pp=ha|128|7/va|128|7/dr|64".to_string()
            } else {
                "pp=ha|128|7/va|128|7".to_string()
            }
        }
        // medium (default)
        _ => {
            if dering {
                "pp=ha|64/va|64/dr".to_string()
            } else {
                "pp=ha|64/va|64".to_string()
            }
        }
    };
    filters.push(pp_filter);

    // Optional debanding (counters posterize)
    if deband {
        filters.push("deband=1thr=0.02:2thr=0.02:3thr=0.02:blur=true".to_string());
    }

    // Optional bilateral smoothing for residual artifacts
    if smooth > 0.0 {
        // Use hqdn3d as bilateral approximation
        filters.push(format!(
            "hqdn3d={}:{}:{}:{}",
            smooth, smooth, smooth * 0.5, smooth * 0.5
        ));
    }

    let vf = filters.join(",");

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner")
        .arg("-loglevel").arg("error")
        .arg("-i").arg(input)
        .arg("-vf").arg(&vf);

    if !is_video(input) {
        cmd.arg("-frames:v").arg("1");
    } else {
        // Re-encode with high quality to preserve restoration
        cmd.arg("-c:v").arg("libx264")
            .arg("-crf").arg("18")
            .arg("-preset").arg("slow")
            .arg("-c:a").arg("copy");
    }

    cmd.arg("-y").arg(output);

    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                0
            } else {
                eprintln!(
                    "rev_deblock error: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                2
            }
        }
        Err(e) => {
            eprintln!("Failed to run ffmpeg: {}", e);
            3
        }
    }
}
