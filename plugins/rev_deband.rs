// Motoko Reverse Plugin: Deband
//
// Counters: posterize (color banding / quantization)
// Method:   FFmpeg deband filter with optional dithering
//
// Usage:
//   motoko corrupt banded.mp4 --out smooth/ --pipe "rev_deband"
//   motoko corrupt banded.jpg --out smooth/ --pipe "rev_deband:range=32:blur=true"
//
// Params:
//   range     - Banding detection range 8-64 (default: 16)
//   blur      - Apply blur for smooth gradients true/false (default: true)
//   coupling  - Band detection coupling true/false (default: false)
//   thr1      - Threshold for 1st plane 0.0-0.1 (default: 0.02)
//   thr2      - Threshold for 2nd plane (default: 0.02)
//   thr3      - Threshold for 3rd plane (default: 0.02)
//   dither    - Add subtle dither to prevent re-banding true/false (default: true)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (u32, bool, bool, f32, f32, f32, bool) {
    let mut range: u32 = 16;
    let mut blur = true;
    let mut coupling = false;
    let mut thr1: f32 = 0.02;
    let mut thr2: f32 = 0.02;
    let mut thr3: f32 = 0.02;
    let mut dither = true;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "range" | "r" => range = v.parse().unwrap_or(16),
                "blur" | "b" => blur = v.parse().unwrap_or(true),
                "coupling" | "c" => coupling = v.parse().unwrap_or(false),
                "thr1" | "t1" => thr1 = v.parse().unwrap_or(0.02),
                "thr2" | "t2" => thr2 = v.parse().unwrap_or(0.02),
                "thr3" | "t3" => thr3 = v.parse().unwrap_or(0.02),
                "dither" | "d" => dither = v.parse().unwrap_or(true),
                _ => {}
            }
        }
    }

    (range, blur, coupling, thr1, thr2, thr3, dither)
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

    let (range, blur, coupling, thr1, thr2, thr3, dither) = parse_params(params_str);

    let mut filters: Vec<String> = Vec::new();

    // Main deband filter
    filters.push(format!(
        "deband=1thr={}:2thr={}:3thr={}:range={}:blur={}:coupling={}",
        thr1, thr2, thr3,
        range,
        if blur { "true" } else { "false" },
        if coupling { "true" } else { "false" }
    ));

    // Optional: add subtle ordered dithering to prevent re-banding on output
    if dither {
        // Use LUT to add subtle noise to smooth gradients
        // This adds ~1 LSB of dither noise
        filters.push(
            "lutyuv=y='val+random(1)*2-1':u='val+random(2)*1-0.5':v='val+random(3)*1-0.5'"
                .to_string(),
        );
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
        // High-quality encode to preserve debanded gradients
        cmd.arg("-c:v").arg("libx264")
            .arg("-crf").arg("16")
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
                    "rev_deband error: {}",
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
