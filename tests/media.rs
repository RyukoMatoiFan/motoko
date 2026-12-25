use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(command: &mut Command) -> Vec<u8> {
    let out = command.stdin(Stdio::null()).output().unwrap();
    assert!(
        out.status.success(),
        "{command:?}\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_motoko"));
    cmd.current_dir(dir).env("CARGO_NET_OFFLINE", "true");
    cmd
}

fn tools() -> bool {
    which::which("ffmpeg").is_ok() && which::which("ffprobe").is_ok()
}

#[test]
fn dry_run_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("plugins")).unwrap();
    fs::write(root.join("plugins/my-fx.rs"), "").unwrap();
    fs::write(root.join("a.JPG"), []).unwrap();
    let stdout = run(cli(root).args([
        "corrupt",
        "a.JPG",
        "--out",
        "result",
        "--pipe",
        "noise | MY-FX | rev_denoise",
        "--format",
        "gif",
        "--dry-run",
    ]));
    let text = String::from_utf8(stdout).unwrap();
    assert!(
        text.contains("my-fx") && text.contains("palettegen") && text.contains("a.gif"),
        "{text}"
    );
    assert!(!root.join("result").exists());
    assert!(!root.join("plugins/.cache").exists());
}

fn video(dir: &Path) {
    run(Command::new("ffmpeg").current_dir(dir).args([
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=64x64:r=10:d=1",
        "-c:v",
        "libx264",
        "input.mp4",
    ]));
}

fn metadata(file: &Path) -> serde_json::Value {
    assert!(file.metadata().unwrap().len() > 0);
    let bytes = run(Command::new("ffprobe")
        .args(["-v", "error", "-show_streams", "-of", "json"])
        .arg(file));
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["streams"][0].clone()
}

#[test]
fn real_chain_and_output_formats() {
    if !tools() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    video(root);
    fs::create_dir(root.join("plugins")).unwrap();
    fs::write(root.join("plugins/rev_denoise.rs"), "invalid source").unwrap();
    let args=["corrupt","input.mp4","--out","out","--pipe","noise:strength=10 | rev_deblock | rev_denoise | rev_deblur | block:factor=7 | posterize | ar_jitter | first_frame_blur | scramble"];
    run(cli(root).args(args));
    let file = root.join("out/input.mp4");
    let info = metadata(&file);
    assert_eq!(info["width"], 64);
    assert_eq!(info["height"], 64);
    assert_eq!(info["codec_name"], "h264");
    assert_eq!(info["nb_frames"], "10");
    assert!(root.join("out/.motoko_run.json").is_file());
    assert!(!root.join("plugins/.cache").exists());
    fs::write(
        root.join("filters.yaml"),
        r#"version: 1
io: {input: input.mp4, output: web, format: webm, format_opts: {crf: 25}}
pipeline:
  - op: rev_color
  - op: rev_deband
  - op: rev_stabilize
  - op: rev_interpolate
    params: {mode: dup, fps: 20}
  - op: rev_upscale
    scale: 2
"#,
    )
    .unwrap();
    run(cli(root).args(["run", "filters.yaml"]));
    let web = metadata(&root.join("web/input.webm"));
    assert_eq!(web["codec_name"], "vp9");
    assert_eq!(web["width"], 128);
    fs::write(&file, b"retain").unwrap();
    run(cli(root).args(args));
    assert_eq!(fs::read(&file).unwrap(), b"retain");
    run(cli(root).args(args).arg("--overwrite"));
    assert_eq!(metadata(&file)["width"], 64);
    run(cli(root).args([
        "corrupt",
        "input.mp4",
        "--pipe",
        "blur",
        "--format",
        "png",
        "--out",
        "still",
        "--no-preserve-structure",
        "--no-manifest",
    ]));
    assert!(!root.join("still/.motoko_run.json").exists());
    assert_eq!(metadata(&root.join("still/input.png"))["codec_name"], "png");
    run(cli(root).args(["corrupt","still/input.png","--pipe",r"first_frame_blur | overlay_image:path=still/input.png:opacity=0.25 | overlay_text:text=12:30%,;[]'\:fontsize=9","--out","drawn"]));
    assert_eq!(metadata(&root.join("drawn/input.png"))["width"], 64);
}

#[test]
fn held_frames_match_at_original_timestamps() {
    if !tools() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    video(root);
    for (out, pipe) in [
        ("freeze", "freeze:every=4:hold=2"),
        ("dupe", "dupe_frames:p=1"),
    ] {
        run(cli(root).args([
            "corrupt",
            "input.mp4",
            "--pipe",
            &format!("{pipe} | h264:crf=0"),
            "--out",
            out,
        ]));
        let pixels = run(Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(root.join(out).join("input.mp4"))
            .args(["-pix_fmt", "gray", "-f", "rawvideo", "pipe:1"]));
        let frames: Vec<_> = pixels.chunks_exact(4096).collect();
        assert_eq!(frames.len(), 10);
        assert!(frames[0] == frames[1] && frames[0] == frames[2]);
        if out == "freeze" {
            assert!(frames[0] != frames[3] && frames[4] == frames[5] && frames[4] == frames[6]);
        } else {
            assert!(frames.iter().all(|f| *f == frames[0]));
        }
    }
}

#[test]
fn external_stage_between_two_runs() {
    if !tools() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cache = root.join("plugins/.cache");
    fs::create_dir_all(&cache).unwrap();
    let source = root.join("plugins/my-fx.rs");
    fs::write(&source, include_str!("../examples/plugins/invert.rs")).unwrap();
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    let lib = cache.join(format!("{DLL_PREFIX}motoko_plugin_my_fx{DLL_SUFFIX}"));
    run(Command::new("rustc")
        .args(["--crate-type=cdylib", "--crate-name=my_fx"])
        .arg(&source)
        .arg("-o")
        .arg(lib));
    video(root);
    run(cli(root).args([
        "corrupt",
        "input.mp4",
        "--pipe",
        "scale:w=32:h=32 | my-fx | rev_upscale:factor=3",
        "--out",
        "out",
    ]));
    let info = metadata(&root.join("out/input.mp4"));
    assert_eq!(info["width"], 96);
    assert_eq!(fs::read_dir(root.join("out")).unwrap().count(), 2);
}

#[test]
fn parallel_gif_palettes_are_isolated() {
    if !tools() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    video(root);
    fs::create_dir(root.join("clips")).unwrap();
    for name in ["one", "two"] {
        fs::copy(
            root.join("input.mp4"),
            root.join(format!("clips/{name}.MP4")),
        )
        .unwrap();
    }
    fs::write(
        root.join("gif.yaml"),
        r#"version: 1
io: {input: clips, output: gifs, format: gif, format_opts: {width: 64, fps: 10}}
pipeline:
  - op: rev_deblock
"#,
    )
    .unwrap();
    run(cli(root).args(["run", "gif.yaml"]));
    for name in ["one", "two"] {
        assert_eq!(
            metadata(&root.join(format!("gifs/{name}.gif")))["codec_name"],
            "gif"
        );
    }
    assert!(root.join("gifs").read_dir().unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("motoko_")));
}
