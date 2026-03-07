// Motoko Reverse Plugin: Frame Interpolation
//
// Counters: drop_frames, strobe, fps (low FPS / frame drops)
// Method:   FFmpeg minterpolate (motion-compensated interpolation)
//
// Usage:
//   motoko corrupt choppy.mp4 --out smooth/ --pipe "rev_interpolate:fps=30"
//   motoko corrupt strobed.mp4 --out smooth/ --pipe "rev_interpolate:fps=60:mode=mci"
//
// Params:
//   fps       - Target output framerate (default: 30)
//   mode      - Interpolation mode: mci | blend | dup (default: mci)
//   me        - Motion estimation: bidir | bilat (default: bilat)
//   mb_size   - Macroblock size for ME 4-16 (default: 16)
//   search    - Search parameter for ME 4-512 (default: 32)
//   vsbmc     - Variable-size block motion compensation true/false (default: true)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (f32, String, String, u32, u32, bool) {
    let mut fps: f32 = 30.0;
    let mut mode = "mci".to_string();
    let mut me = "bilat".to_string();
    let mut mb_size: u32 = 16;
    let mut search: u32 = 32;
    let mut vsbmc = true;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "fps" | "f" => fps = v.parse().unwrap_or(30.0),
                "mode" | "m" => mode = v.to_string(),
                "me" => me = v.to_string(),
                "mb_size" | "mb" => mb_size = v.parse().unwrap_or(16),
                "search" | "s" => search = v.parse().unwrap_or(32),
                "vsbmc" | "v" => vsbmc = v.parse().unwrap_or(true),
                _ => {}
            }
        }
    }

    (fps, mode, me, mb_size, search, vsbmc)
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

    let (fps, mode, me, mb_size, search, vsbmc) = parse_params(params_str);

    // Build minterpolate filter
    let mi_mode = match mode.as_str() {
        "mci" => "mci",   // Motion Compensated Interpolation (best quality)
        "blend" => "blend", // Frame blending (fast, ghosting)
        "dup" => "dup",   // Duplicate nearest frame (fastest)
        _ => "mci",
    };

    let me_mode = match me.as_str() {
        "bidir" => "bidir",
        "bilat" => "bilat",
        _ => "bilat",
    };

    let vf = format!(
        "minterpolate=fps={}:mi_mode={}:me_mode={}:mb_size={}:search_param={}:vsbmc={}",
        fps, mi_mode, me_mode, mb_size, search,
        if vsbmc { 1 } else { 0 }
    );

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner")
        .arg("-loglevel").arg("error")
        .arg("-i").arg(input)
        .arg("-vf").arg(&vf)
        .arg("-c:v").arg("libx264")
        .arg("-crf").arg("18")
        .arg("-preset").arg("slow")
        .arg("-c:a").arg("copy")
        .arg("-y").arg(output);

    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                0
            } else {
                eprintln!(
                    "rev_interpolate error: {}",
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
