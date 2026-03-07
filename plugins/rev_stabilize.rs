// Motoko Reverse Plugin: Stabilize (Deflicker + Normalize)
//
// Counters: exposure_flicker (brightness oscillation), brightness (static shift)
// Method:   FFmpeg deflicker + normalize for temporal exposure consistency
//
// Usage:
//   motoko corrupt flickery.mp4 --out stable/ --pipe "rev_stabilize"
//   motoko corrupt flickery.mp4 --out stable/ --pipe "rev_stabilize:size=10:mode=am"
//
// Params:
//   size      - Averaging window size for deflicker 2-100 (default: 5)
//   mode      - Deflicker mode: am (arithmetic mean) | gm (geometric) |
//               hm (harmonic) | qm (quadratic) | cm (cubic) | pm (power)
//               (default: am)
//   normalize - Also apply histogram normalization true/false (default: false)
//   strength  - Normalization smoothing 0-1000 (default: 0 = no temporal smooth)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

fn parse_params(params: &str) -> (u32, String, bool, u32) {
    let mut size: u32 = 5;
    let mut mode = "am".to_string();
    let mut normalize = false;
    let mut strength: u32 = 0;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "size" | "s" => size = v.parse().unwrap_or(5),
                "mode" | "m" => mode = v.to_string(),
                "normalize" | "n" => normalize = v.parse().unwrap_or(false),
                "strength" | "st" => strength = v.parse().unwrap_or(0),
                _ => {}
            }
        }
    }

    (size, mode, normalize, strength)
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

    let (size, mode, normalize, strength) = parse_params(params_str);

    let mut filters: Vec<String> = Vec::new();

    // Deflicker: temporal brightness stabilization
    filters.push(format!("deflicker=size={}:mode={}", size, mode));

    // Optional histogram normalization for consistent levels
    if normalize {
        filters.push(format!(
            "normalize=blackpt=black:whitept=white:smoothing={}",
            strength
        ));
    }

    let vf = filters.join(",");

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner")
        .arg("-loglevel").arg("error")
        .arg("-i").arg(input)
        .arg("-vf").arg(&vf)
        .arg("-c:a").arg("copy")
        .arg("-y").arg(output);

    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                0
            } else {
                eprintln!(
                    "rev_stabilize error: {}",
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
