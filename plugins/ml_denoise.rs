// Motoko Reverse Plugin: ML Denoise
//
// Counters: noise (Gaussian noise injection)
// Method:   NAFNet or SwinIR neural network denoising via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Models:   Place ONNX models in plugins/ml/models/
//           See: python plugins/ml/setup.py --convert
//
// Usage:
//   motoko corrupt noisy.jpg --out clean/ --pipe "ml_denoise"
//   motoko corrupt noisy.mp4 --out clean/ --pipe "ml_denoise:model=swinir-denoise"
//
// Params:
//   model     - nafnet-denoise | swinir-denoise (default: nafnet-denoise)
//   tile      - Tile size for large images (default: 512)

use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::Path;
use std::process::Command;

fn find_python() -> &'static str {
    // Try common Python executable names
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
    // The ML scripts are in plugins/ml/ relative to cwd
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
    let script = format!("{}/ml_denoise_infer.py", script_dir);

    let result = Command::new(python)
        .arg(&script)
        .arg(input)
        .arg(output)
        .arg(params_str)
        .output();

    match result {
        Ok(out) => {
            // Print stderr (progress info)
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !stderr.is_empty() {
                eprint!("{}", stderr);
            }

            if out.status.success() {
                0
            } else {
                let stdout = String::from_utf8_lossy(&out.stdout);
                eprintln!("ml_denoise failed:\n{}\n{}", stdout, stderr);
                2
            }
        }
        Err(e) => {
            eprintln!(
                "Failed to run Python ({}). Install Python 3.8+ and run:\n  pip install -r plugins/ml/requirements.txt\nError: {}",
                python, e
            );
            3
        }
    }
}
