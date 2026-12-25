use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::Path;
use std::process::Command;

fn find_python() -> std::path::PathBuf {
    if let Some(path) = std::env::var_os("MOTOKO_PYTHON") {
        return path.into();
    }
    if let Some(root) = std::env::var_os("VIRTUAL_ENV") {
        for rel in ["Scripts/python.exe", "bin/python"] {
            let path = Path::new(&root).join(rel);
            if path.is_file() {
                return path;
            }
        }
    }
    let names = if cfg!(windows) {
        ["python", "python3"]
    } else {
        ["python3", "python"]
    };
    for name in names {
        if Command::new(name)
            .stdin(std::process::Stdio::null())
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return name.into();
        }
    }
    "python".into()
}

fn script_path() -> std::path::PathBuf {
    let local = Path::new("plugins/ml").join(SCRIPT);
    if !local.is_file() {
        if let Ok(exe) = std::env::current_exe() {
            for root in exe.ancestors().skip(1) {
                let path = root.join("plugins/ml").join(SCRIPT);
                if path.is_file() {
                    return path;
                }
            }
        }
    }
    local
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
    let result = Command::new(python)
        .stdin(std::process::Stdio::null())
        .arg(script_path())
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
                eprintln!("{SCRIPT} failed:\n{}\n{}", stdout, stderr);
                2
            }
        }
        Err(e) => {
            eprintln!("Failed to run Python: {}", e);
            3
        }
    }
}
