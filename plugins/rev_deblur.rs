// Motoko Reverse Plugin: Deblur (Sharpen)
//
// Counters: blur (Gaussian blur / defocus)
// Method:   Unsharp mask, CAS (Contrast Adaptive Sharpening), or combined
//
// Usage:
//   motoko corrupt blurry.mp4 --out sharp/ --pipe "rev_deblur:strength=1.5"
//   motoko corrupt blurry.jpg --out sharp/ --pipe "rev_deblur:mode=cas:strength=0.8"
//
// Params:
//   strength  - Sharpening strength 0.1-5.0 (default: 1.5)
//   mode      - unsharp | cas | combined (default: combined)
//   radius    - Unsharp mask radius in pixels (default: 5)
//   passes    - Number of sharpening passes (default: 1)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (f32, String, u32, u32) {
    let mut strength: f32 = 1.5;
    let mut mode = "combined".to_string();
    let mut radius: u32 = 5;
    let mut passes: u32 = 1;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "strength" | "s" => strength = v.parse().unwrap_or(1.5),
                "mode" | "m" => mode = v.to_string(),
                "radius" | "r" => radius = v.parse().unwrap_or(5),
                "passes" | "p" => passes = v.parse().unwrap_or(1),
                _ => {}
            }
        }
    }

    (strength, mode, radius, passes)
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

    let (strength, mode, radius, passes) = parse_params(params_str);
    let size = radius * 2 + 1; // kernel must be odd

    let mut filters: Vec<String> = Vec::new();

    match mode.as_str() {
        "unsharp" => {
            // Classic unsharp mask - good for moderate blur
            for _ in 0..passes {
                filters.push(format!(
                    "unsharp=luma_msize_x={}:luma_msize_y={}:luma_amount={}:chroma_msize_x={}:chroma_msize_y={}:chroma_amount={}",
                    size, size, strength,
                    size.min(7), size.min(7), strength * 0.5
                ));
            }
        }
        "cas" => {
            // Contrast Adaptive Sharpening - better edge preservation
            // CAS uses a 0-1 strength range
            let cas_strength = strength.min(1.0);
            for _ in 0..passes {
                filters.push(format!("cas={}", cas_strength));
            }
        }
        "combined" | _ => {
            // Combined approach: mild unsharp + CAS for best results
            // First pass: gentle unsharp to recover general detail
            let unsharp_strength = strength * 0.6;
            filters.push(format!(
                "unsharp=luma_msize_x={}:luma_msize_y={}:luma_amount={}",
                size, size, unsharp_strength
            ));
            // Second pass: CAS to enhance edges without ringing
            let cas_strength = (strength * 0.4).min(1.0);
            filters.push(format!("cas={}", cas_strength));

            // Additional passes if requested
            for _ in 1..passes {
                filters.push(format!(
                    "unsharp=luma_msize_x=5:luma_msize_y=5:luma_amount={}",
                    strength * 0.3
                ));
            }
        }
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
        cmd.arg("-c:a").arg("copy");
    }

    cmd.arg("-y").arg(output);

    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                0
            } else {
                eprintln!(
                    "rev_deblur error: {}",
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
