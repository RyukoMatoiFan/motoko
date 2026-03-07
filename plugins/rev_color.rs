// Motoko Reverse Plugin: Color Correction
//
// Counters: hue_shift, grade, brightness, colormix (color cast/grading corruption)
// Method:   Inverse color transformations via eq, hue, colorbalance filters
//
// Usage:
//   motoko corrupt shifted.mp4 --out fixed/ --pipe "rev_color:hue=-12"
//   motoko corrupt dark.jpg --out fixed/ --pipe "rev_color:brightness=0.3:contrast=1.1"
//   motoko corrupt cast.mp4 --out fixed/ --pipe "rev_color:auto=true"
//
// Params:
//   hue        - Hue correction in degrees (default: 0, apply negative of original shift)
//   brightness - Brightness correction -1.0 to 1.0 (default: 0)
//   contrast   - Contrast correction 0.1-3.0 (default: 1.0)
//   saturation - Saturation correction 0.0-3.0 (default: 1.0)
//   gamma      - Gamma correction 0.1-3.0 (default: 1.0)
//   auto       - Auto white balance / normalize true/false (default: false)
//   rs/gs/bs   - Red/Green/Blue shadow correction (default: 0)
//   rh/gh/bh   - Red/Green/Blue highlight correction (default: 0)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

struct ColorParams {
    hue: f32,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    gamma: f32,
    auto_wb: bool,
    rs: f32,
    gs: f32,
    bs: f32,
    rh: f32,
    gh: f32,
    bh: f32,
}

fn parse_params(params: &str) -> ColorParams {
    let mut p = ColorParams {
        hue: 0.0,
        brightness: 0.0,
        contrast: 1.0,
        saturation: 1.0,
        gamma: 1.0,
        auto_wb: false,
        rs: 0.0,
        gs: 0.0,
        bs: 0.0,
        rh: 0.0,
        gh: 0.0,
        bh: 0.0,
    };

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "hue" | "h" => p.hue = v.parse().unwrap_or(0.0),
                "brightness" | "br" => p.brightness = v.parse().unwrap_or(0.0),
                "contrast" | "c" => p.contrast = v.parse().unwrap_or(1.0),
                "saturation" | "sat" => p.saturation = v.parse().unwrap_or(1.0),
                "gamma" | "g" => p.gamma = v.parse().unwrap_or(1.0),
                "auto" | "a" => p.auto_wb = v.parse().unwrap_or(false),
                "rs" => p.rs = v.parse().unwrap_or(0.0),
                "gs" => p.gs = v.parse().unwrap_or(0.0),
                "bs" => p.bs = v.parse().unwrap_or(0.0),
                "rh" => p.rh = v.parse().unwrap_or(0.0),
                "gh" => p.gh = v.parse().unwrap_or(0.0),
                "bh" => p.bh = v.parse().unwrap_or(0.0),
                _ => {}
            }
        }
    }

    p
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

    let p = parse_params(params_str);
    let mut filters: Vec<String> = Vec::new();

    // Auto white balance: normalize histogram
    if p.auto_wb {
        // normalize stretches histogram for automatic color/exposure correction
        filters.push("normalize=blackpt=black:whitept=white:smoothing=0".to_string());
    }

    // Hue correction (apply inverse of corruption hue_shift)
    if p.hue.abs() > 0.01 {
        filters.push(format!("hue=h={}", p.hue));
    }

    // EQ-based corrections: brightness, contrast, saturation, gamma
    let has_eq = p.brightness.abs() > 0.001
        || (p.contrast - 1.0).abs() > 0.001
        || (p.saturation - 1.0).abs() > 0.001
        || (p.gamma - 1.0).abs() > 0.001;

    if has_eq {
        filters.push(format!(
            "eq=brightness={}:contrast={}:saturation={}:gamma={}",
            p.brightness, p.contrast, p.saturation, p.gamma
        ));
    }

    // Color balance for shadow/highlight correction (counters colormix)
    let has_balance = p.rs.abs() > 0.001
        || p.gs.abs() > 0.001
        || p.bs.abs() > 0.001
        || p.rh.abs() > 0.001
        || p.gh.abs() > 0.001
        || p.bh.abs() > 0.001;

    if has_balance {
        filters.push(format!(
            "colorbalance=rs={}:gs={}:bs={}:rh={}:gh={}:bh={}",
            p.rs, p.gs, p.bs, p.rh, p.gh, p.bh
        ));
    }

    // If no filters specified, apply auto-normalize as sensible default
    if filters.is_empty() {
        filters.push("normalize=blackpt=black:whitept=white:smoothing=0".to_string());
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
                    "rev_color error: {}",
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
