// Example Motoko Plugin: Invert Colors
//
// This plugin inverts the colors of images and videos using FFmpeg.
//
// Usage: motoko corrupt input.jpg --out output/ --pipe "invert"
//
// Copy this file to ./plugins/invert.rs and Motoko will automatically compile and load it.

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

/// Main plugin entry point - must be exported with this exact name
#[no_mangle]
pub extern "C" fn motoko_plugin_process(
    input_path: *const c_char,
    output_path: *const c_char,
    params: *const c_char,
) -> i32 {
    // Convert C strings to Rust strings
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

    let _params = unsafe {
        match CStr::from_ptr(params).to_str() {
            Ok(s) => s,
            Err(_) => return 1,
        }
    };

    // Parse params if needed (for this simple example, we ignore them)
    // You could parse key=value pairs from _params here

    // Execute FFmpeg to invert colors
    let result = Command::new("ffmpeg").stdin(std::process::Stdio::null())
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(input)
        .arg("-vf")
        .arg("negate")  // Invert colors filter
        .arg("-y")
        .arg(output)
        .output();

    match result {
        Ok(output) => {
            if output.status.success() {
                0 // Success
            } else {
                eprintln!("FFmpeg error: {}", String::from_utf8_lossy(&output.stderr));
                2 // FFmpeg failed
            }
        }
        Err(e) => {
            eprintln!("Failed to run FFmpeg: {}", e);
            3 // Process execution failed
        }
    }
}
