// Motoko Plugin Template
//
// Copy this file to ./plugins/myplugin.rs and customize it.
// Motoko will automatically compile and load your plugin.
//
// Usage: motoko corrupt input.jpg --out output/ --pipe "myplugin:param1=value1:param2=value2"

use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

/// Main plugin entry point
/// REQUIRED: This function must be exported with this exact name and signature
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
            Err(_) => return 1,  // Return non-zero on error
        }
    };

    let output = unsafe {
        match CStr::from_ptr(output_path).to_str() {
            Ok(s) => s,
            Err(_) => return 1,
        }
    };

    let params = unsafe {
        match CStr::from_ptr(params).to_str() {
            Ok(s) => s,
            Err(_) => return 1,
        }
    };

    // Parse parameters
    // params contains "key1=value1:key2=value2" format
    // Example parsing:
    let mut intensity = 1.0f32;
    for param in params.split(':') {
        if param.is_empty() {
            continue;
        }
        if let Some((key, value)) = param.split_once('=') {
            match key {
                "intensity" => {
                    intensity = value.parse().unwrap_or(1.0);
                }
                _ => {}  // Ignore unknown params
            }
        }
    }

    // Implement your effect here
    // You can:
    // 1. Use FFmpeg filters
    // 2. Use Rust image processing libraries (image, imageproc, etc.)
    // 3. Call external tools
    // 4. Do custom pixel manipulation

    // Example: Use FFmpeg to apply a custom filter
    let result = Command::new("ffmpeg").stdin(std::process::Stdio::null())
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(input)
        .arg("-vf")
        .arg(format!("eq=brightness={}", intensity))  // Your custom filter here
        .arg("-y")
        .arg(output)
        .output();

    match result {
        Ok(output_result) => {
            if output_result.status.success() {
                0  // Success - return 0
            } else {
                eprintln!("Plugin error: {}", String::from_utf8_lossy(&output_result.stderr));
                2  // Return non-zero on error
            }
        }
        Err(e) => {
            eprintln!("Failed to execute: {}", e);
            3
        }
    }
}

// Helper function example (optional)
fn _parse_params(params: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}
