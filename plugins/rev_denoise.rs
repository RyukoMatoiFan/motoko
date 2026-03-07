// Motoko Reverse Plugin: Denoise
//
// Counters: noise (Gaussian noise injection)
// Method:   Non-Local Means (nlmeans) or hqdn3d temporal denoiser
//
// Usage:
//   motoko corrupt noisy.mp4 --out clean/ --pipe "rev_denoise:strength=7"
//   motoko corrupt noisy.jpg --out clean/ --pipe "rev_denoise:mode=nlmeans:strength=10"
//
// Params:
//   strength  - Denoising strength 1-20 (default: 7)
//   mode      - nlmeans | hqdn3d (default: nlmeans for images, hqdn3d for video)
//   patch     - NLMeans patch size (default: 7)
//   search    - NLMeans search window (default: 15)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (f32, String, u32, u32) {
    let mut strength: f32 = 7.0;
    let mut mode = String::new(); // empty = auto-detect
    let mut patch: u32 = 7;
    let mut search: u32 = 15;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "strength" | "s" => strength = v.parse().unwrap_or(7.0),
                "mode" | "m" => mode = v.to_string(),
                "patch" | "p" => patch = v.parse().unwrap_or(7),
                "search" | "sw" => search = v.parse().unwrap_or(15),
                _ => {}
            }
        }
    }

    (strength, mode, patch, search)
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

    let (strength, mode, patch, search) = parse_params(params_str);

    // Auto-detect mode based on input type if not specified
    let effective_mode = if mode.is_empty() {
        if is_video(input) {
            "hqdn3d"
        } else {
            "nlmeans"
        }
    } else {
        mode.as_str()
    };

    let vf = match effective_mode {
        "nlmeans" => {
            // Non-Local Means: best quality denoising
            // sigma = denoising strength, patch/research window sizes
            format!(
                "nlmeans=s={}:p={}:r={}",
                strength, patch, search
            )
        }
        "hqdn3d" => {
            // hqdn3d: fast temporal+spatial denoiser (great for video)
            format!(
                "hqdn3d={}:{}:{}:{}",
                strength, strength, strength * 0.75, strength * 0.75
            )
        }
        _ => {
            eprintln!("Unknown denoise mode '{}', using nlmeans", effective_mode);
            format!("nlmeans=s={}:p={}:r={}", strength, patch, search)
        }
    };

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner")
        .arg("-loglevel").arg("error")
        .arg("-i").arg(input)
        .arg("-vf").arg(&vf);

    // For images, limit to 1 frame
    if !is_video(input) {
        cmd.arg("-frames:v").arg("1");
    } else {
        cmd.arg("-c:a").arg("copy");
    }

    cmd.arg("-y").arg(output);

    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                0
            } else {
                eprintln!(
                    "rev_denoise error: {}",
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
