use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::{Command, Stdio};

fn is_video(path: &str) -> bool {
    matches!(
        path.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "ts" | "flv" | "wmv"
    )
}

#[no_mangle]
pub unsafe extern "C" fn motoko_plugin_process(
    input: *const c_char,
    output: *const c_char,
    params: *const c_char,
) -> i32 {
    let (Ok(input), Ok(output), Ok(params)) = (
        CStr::from_ptr(input).to_str(),
        CStr::from_ptr(output).to_str(),
        CStr::from_ptr(params).to_str(),
    ) else {
        return 1;
    };
    let mut filter = match effect::filter(params, is_video(input)) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if is_video(output) {
        filter.push_str(",pad=ceil(iw/2)*2:ceil(ih/2)*2");
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.stdin(Stdio::null())
        .args(["-v", "error", "-y", "-i", input, "-vf", &filter]);
    if is_video(output) {
        if output.to_ascii_lowercase().ends_with(".webm") {
            cmd.args(["-c:v", "libvpx-vp9", "-b:v", "0", "-c:a", "libopus"]);
        } else {
            cmd.args(["-c:v", "libx264", "-preset", "slow", "-c:a", "copy"]);
        }
        cmd.args(["-crf", "18", "-pix_fmt", "yuv420p"]);
    } else {
        cmd.args(["-frames:v", "1"]);
    }
    match cmd.status() {
        Ok(status) if status.success() => 0,
        Ok(_) => 2,
        Err(e) => {
            eprintln!("{e}");
            3
        }
    }
}
