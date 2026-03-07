// Motoko Reverse Plugin: Upscale (Super-Resolution)
//
// Counters: scale (downscale), block (pixelation)
// Method:   High-quality Lanczos upscaling with detail recovery
//
// Usage:
//   motoko corrupt small.jpg --out big/ --pipe "rev_upscale:factor=2"
//   motoko corrupt pixelated.mp4 --out clean/ --pipe "rev_upscale:w=1920:h=1080"
//
// Params:
//   factor    - Scale factor 2/3/4 (default: 2) — used if w/h not set
//   w         - Target width (0 = auto from h, default: 0)
//   h         - Target height (0 = auto from w, default: 0)
//   mode      - lanczos | bicubic | spline (default: lanczos)
//   sharpen   - Post-upscale sharpening 0-2.0 (default: 0.3)
//   deblock   - Apply deblocking before upscale true/false (default: true)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (u32, u32, u32, String, f32, bool) {
    let mut factor: u32 = 2;
    let mut w: u32 = 0;
    let mut h: u32 = 0;
    let mut mode = "lanczos".to_string();
    let mut sharpen: f32 = 0.3;
    let mut deblock = true;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "factor" | "f" => factor = v.parse().unwrap_or(2),
                "w" | "width" => w = v.parse().unwrap_or(0),
                "h" | "height" => h = v.parse().unwrap_or(0),
                "mode" | "m" => mode = v.to_string(),
                "sharpen" | "s" => sharpen = v.parse().unwrap_or(0.3),
                "deblock" | "db" => deblock = v.parse().unwrap_or(true),
                _ => {}
            }
        }
    }

    (factor, w, h, mode, sharpen, deblock)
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

    let (factor, w, h, mode, sharpen, deblock) = parse_params(params_str);

    let flags = match mode.as_str() {
        "lanczos" => "lanczos",
        "bicubic" => "bicubic",
        "spline" => "spline16",
        _ => "lanczos",
    };

    let mut filters: Vec<String> = Vec::new();

    // Optional deblocking before upscale (helps with blocky/pixelated input)
    if deblock {
        filters.push("pp=ha/va/dr".to_string());
    }

    // Scale filter
    if w > 0 || h > 0 {
        // Explicit dimensions
        let w_str = if w == 0 { "-2".to_string() } else { w.to_string() };
        let h_str = if h == 0 { "-2".to_string() } else { h.to_string() };
        filters.push(format!("scale={}:{}:flags={}", w_str, h_str, flags));
    } else {
        // Factor-based upscale
        filters.push(format!(
            "scale=iw*{}:ih*{}:flags={}",
            factor, factor, flags
        ));
    }

    // Post-upscale sharpening to recover detail
    if sharpen > 0.0 {
        filters.push(format!(
            "unsharp=luma_msize_x=5:luma_msize_y=5:luma_amount={}",
            sharpen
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
                    "rev_upscale error: {}",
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
