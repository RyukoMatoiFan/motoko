// Motoko Reverse Plugin: ML All-in-One Blind Restoration
//
// Counters: Any combination of noise, blur, compression, downscaling
// Method:   SwinIR real-world SR / NAFNet as blind restorer via ONNX Runtime
//           Falls back to multi-stage FFmpeg pipeline when models unavailable
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Usage:
//   motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore"
//   motoko corrupt damaged.mp4 --out fixed/ --pipe "ml_restore:mode=ffmpeg"
//   motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore:stages=denoise,deblock,sharpen"
//
// Params:
//   model     - swinir-restore | nafnet-denoise (default: swinir-restore)
//   mode      - auto | ml | ffmpeg (default: auto — tries ML, falls back to FFmpeg)
//   scale     - Output scale factor (default: auto from model, typically 4 for SwinIR-SR)
//   tile      - Tile size for ML inference (default: 256)
//   strength  - Overall restoration strength for FFmpeg mode (default: 1.0)
//   stages    - FFmpeg pipeline stages: denoise,sharpen,deblock,deband,upscale
//               (default: denoise,sharpen,upscale)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::Path;
use std::process::Command;

fn find_python() -> &'static str {
    for name in &["python3", "python"] {
        if std::process::Command::new(name)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return match *name {
                "python3" => "python3",
                _ => "python",
            };
        }
    }
    "python"
}

fn get_script_dir() -> String {
    let ml_dir = Path::new("./plugins/ml");
    if ml_dir.exists() {
        ml_dir.to_string_lossy().to_string()
    } else {
        "./plugins/ml".to_string()
    }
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

    let python = find_python();
    let script_dir = get_script_dir();
    let script = format!("{}/ml_restore_infer.py", script_dir);

    let result = Command::new(python)
        .arg(&script)
        .arg(input)
        .arg(output)
        .arg(params_str)
        .output();

    match result {
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !stderr.is_empty() {
                eprint!("{}", stderr);
            }
            if out.status.success() {
                0
            } else {
                let stdout = String::from_utf8_lossy(&out.stdout);
                eprintln!("ml_restore failed:\n{}\n{}", stdout, stderr);
                2
            }
        }
        Err(e) => {
            eprintln!("Failed to run Python: {}", e);
            3
        }
    }
}
