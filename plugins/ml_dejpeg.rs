// Motoko Reverse Plugin: ML JPEG/Compression Artifact Removal
//
// Counters: h264 (heavy CRF), bitrate (low bitrate), posterize
// Method:   FBCNN (Flexible Blind Convolutional Neural Network) via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Usage:
//   motoko corrupt compressed.jpg --out clean/ --pipe "ml_dejpeg"
//   motoko corrupt blocky.mp4 --out clean/ --pipe "ml_dejpeg:qf=0.3"
//
// Params:
//   model     - fbcnn (default: fbcnn)
//   qf        - Quality factor hint 0.0-1.0, lower=more compressed (default: auto)
//   tile      - Tile size for large images (default: 512)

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
    let script = format!("{}/ml_dejpeg_infer.py", script_dir);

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
                eprintln!("ml_dejpeg failed:\n{}\n{}", stdout, stderr);
                2
            }
        }
        Err(e) => {
            eprintln!("Failed to run Python: {}", e);
            3
        }
    }
}
