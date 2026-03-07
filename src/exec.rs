use crate::cli::CorruptArgs;
use crate::{io, manifest, ops, pipeline, plugin, util};
use anyhow::{bail, Context, Result};
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub fn run_corrupt(args: CorruptArgs) -> Result<()> {
    if args.inputs.is_empty() {
        bail!("No inputs provided");
    }

    // Load plugins
    let mut plugin_mgr = plugin::PluginManager::new()?;
    plugin_mgr.load_all()?;
    let plugin_names: Vec<String> = plugin_mgr
        .list_plugins()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let plugin_mgr = Arc::new(plugin_mgr);
    let plugin_names_refs: Vec<&str> = plugin_names.iter().map(|s| s.as_str()).collect();

    let op_list = ops::parse_pipe(&args.pipe, &plugin_names_refs)?;
    let files = io::collect_inputs(&args.inputs, args.recurse, &args.include)?;

    std::fs::create_dir_all(&args.out).with_context(|| format!("create {:?}", args.out))?;

    let workers = if args.workers == 0 {
        num_cpus::get()
    } else {
        args.workers
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build_global()
        .ok();

    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(ProgressStyle::with_template(
        "{spinner} {pos}/{len} {wide_msg}",
    )?);

    let manifest_enabled = args.manifest;
    let man = Arc::new(Mutex::new(manifest::RunManifest::new(
        args.seed,
        args.pipe.clone(),
    )));

    let base_inputs = args.inputs.clone();
    let plugin_mgr_ref = plugin_mgr.clone();
    files.par_iter().for_each(|input| {
        let start = Instant::now();
        let out_path =
            io::make_output_path(input, &base_inputs, &args.out, args.preserve_structure);

        let r = process_one(
            input,
            &out_path,
            &op_list,
            args.seed,
            args.overwrite,
            args.dry_run,
            &plugin_mgr_ref,
        );

        let elapsed = start.elapsed().as_millis();
        if manifest_enabled {
            let mut m = man.lock().unwrap();
            match &r {
                Ok(_) => m.entries.push(manifest::FileEntry {
                    input: input.clone(),
                    output: out_path.clone(),
                    status: "ok".into(),
                    error: None,
                    elapsed_ms: elapsed,
                }),
                Err(e) => m.entries.push(manifest::FileEntry {
                    input: input.clone(),
                    output: out_path.clone(),
                    status: "error".into(),
                    error: Some(format!("{:#}", e)),
                    elapsed_ms: elapsed,
                }),
            }
        }

        pb.inc(1);
    });

    pb.finish_with_message("done");

    if args.manifest {
        let m = man.lock().unwrap();
        let manifest_path = args.out.join(".motoko_run.json");
        std::fs::write(&manifest_path, serde_json::to_vec_pretty(&*m)?)?;
        println!("Wrote manifest: {:?}", manifest_path);
    }

    Ok(())
}

pub fn run_pipeline(path: &Path, seed_override: Option<u64>) -> Result<()> {
    run_pipeline_with_overrides(path, None, None, seed_override)
}

pub fn run_pipeline_with_overrides(
    path: &Path,
    input_override: Option<PathBuf>,
    output_override: Option<PathBuf>,
    seed_override: Option<u64>,
) -> Result<()> {
    let cfg = pipeline::load_pipeline(path)?;
    pipeline::validate_pipeline(&cfg)?;

    let seed = seed_override.or(cfg.seed).unwrap_or(0);
    let recurse = cfg.io.recurse.unwrap_or(true);
    let include = cfg.io.include.clone().unwrap_or_else(io::default_include);
    let preserve_structure = cfg.io.preserve_structure.unwrap_or(true);
    let format = cfg.io.format.clone();
    let format_opts = cfg.io.format_opts.clone();

    let ops = yaml_ops_to_internal(&cfg.pipeline)?;

    // Apply overrides if provided
    let input_path = input_override.unwrap_or_else(|| cfg.io.input.clone());
    let output_path = output_override.unwrap_or_else(|| cfg.io.output.clone());

    let args = CorruptArgs {
        inputs: vec![input_path],
        out: output_path,
        recurse,
        include,
        pipe: "<yaml>".into(),
        seed,
        workers: 0,
        preserve_structure,
        overwrite: false,
        dry_run: false,
        manifest: true,
        format,
    };

    run_corrupt_with_ops_and_format(args, ops, format_opts, format!("pipeline: {:?}", path))
}

pub fn run_corrupt_with_ops(
    args: CorruptArgs,
    op_list: Vec<ops::Op>,
    pipeline_desc: String,
) -> Result<()> {
    run_corrupt_with_ops_and_format(args, op_list, None, pipeline_desc)
}

pub fn run_corrupt_with_ops_and_format(
    args: CorruptArgs,
    op_list: Vec<ops::Op>,
    format_opts: Option<pipeline::FormatOpts>,
    pipeline_desc: String,
) -> Result<()> {
    // Load plugins
    let mut plugin_mgr = plugin::PluginManager::new()?;
    plugin_mgr.load_all()?;
    let plugin_mgr = Arc::new(plugin_mgr);

    let files = io::collect_inputs(&args.inputs, args.recurse, &args.include)?;
    std::fs::create_dir_all(&args.out)?;

    let workers = if args.workers == 0 {
        num_cpus::get()
    } else {
        args.workers
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build_global()
        .ok();

    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(ProgressStyle::with_template(
        "{spinner} {pos}/{len} {wide_msg}",
    )?);

    let man = Arc::new(Mutex::new(manifest::RunManifest::new(
        args.seed,
        pipeline_desc,
    )));

    let base_inputs = args.inputs.clone();
    let plugin_mgr_ref = plugin_mgr.clone();
    let output_format = args.format.clone();
    let format_opts_arc = Arc::new(format_opts);
    files.par_iter().for_each(|input| {
        let start = Instant::now();
        let mut out_path =
            io::make_output_path(input, &base_inputs, &args.out, args.preserve_structure);

        // Change extension if format is specified
        if let Some(ref fmt) = output_format {
            out_path = out_path.with_extension(fmt);
        }

        let r = process_one_with_format(
            input,
            &out_path,
            &op_list,
            args.seed,
            args.overwrite,
            args.dry_run,
            &plugin_mgr_ref,
            output_format.as_deref(),
            (*format_opts_arc).as_ref(),
        );

        let elapsed = start.elapsed().as_millis();
        let mut m = man.lock().unwrap();
        match &r {
            Ok(_) => m.entries.push(manifest::FileEntry {
                input: input.clone(),
                output: out_path.clone(),
                status: "ok".into(),
                error: None,
                elapsed_ms: elapsed,
            }),
            Err(e) => m.entries.push(manifest::FileEntry {
                input: input.clone(),
                output: out_path.clone(),
                status: "error".into(),
                error: Some(format!("{:#}", e)),
                elapsed_ms: elapsed,
            }),
        }
        pb.inc(1);
    });

    pb.finish_with_message("done");
    let m = man.lock().unwrap();
    let manifest_path = args.out.join(".motoko_run.json");
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&*m)?)?;
    println!("Wrote manifest: {:?}", manifest_path);
    Ok(())
}

fn yaml_ops_to_internal(items: &[pipeline::OpConfig]) -> Result<Vec<ops::Op>> {
    let mut out = Vec::new();
    for item in items {
        let name = item.op.to_lowercase();
        let params = &item.params;
        match name.as_str() {
            "noise" => {
                let kind = get_str(params, "kind").unwrap_or("gauss".into());
                let strength = get_f32(params, "strength").unwrap_or(12.0);
                out.push(ops::Op::Noise { kind, strength });
            }
            "blur" => {
                let kind = get_str(params, "kind").unwrap_or("gauss".into());
                let sigma = get_f32(params, "sigma").unwrap_or(1.2);
                out.push(ops::Op::Blur { kind, sigma });
            }
            "block" => {
                let factor = get_u32(params, "factor").unwrap_or(8);
                out.push(ops::Op::Block { factor });
            }
            "fps" => {
                let fps = get_f32(params, "fps").unwrap_or(8.0);
                out.push(ops::Op::Fps { fps });
            }
            "scale" => {
                let w = get_u32(params, "w").unwrap_or(512);
                let h = get_u32(params, "h").unwrap_or(512);
                let mode = get_str(params, "mode").unwrap_or("bicubic".into());
                out.push(ops::Op::Scale { w, h, mode });
            }
            "h264" => {
                let crf = get_u32(params, "crf").unwrap_or(38);
                let preset = get_str(params, "preset").unwrap_or("veryfast".into());
                let gop = get_u32(params, "gop");
                out.push(ops::Op::H264 { crf, preset, gop });
            }
            // Visual quality effects
            "tmix" => {
                let frames = get_u32(params, "frames").unwrap_or(5);
                out.push(ops::Op::Tmix { frames });
            }
            "denoise" => {
                let strength = get_f32(params, "strength").unwrap_or(4.0);
                out.push(ops::Op::Denoise { strength });
            }
            "unsharp" => {
                let amount = get_f32(params, "amount").unwrap_or(2.0);
                let radius = get_u32(params, "radius").unwrap_or(5);
                out.push(ops::Op::Unsharp { amount, radius });
            }
            "exposure_flicker" => {
                let amp = get_f32(params, "amp").unwrap_or(0.12);
                let freq = get_f32(params, "freq").unwrap_or(0.8);
                out.push(ops::Op::ExposureFlicker { amp, freq });
            }
            "hue_shift" => {
                let degrees = get_f32(params, "deg").unwrap_or(12.0);
                out.push(ops::Op::HueShift { degrees });
            }
            "overlay_text" => {
                let text = get_str(params, "text").unwrap_or("SAMPLE".into());
                let pos = get_str(params, "pos").unwrap_or("bottom".into());
                let opacity = get_f32(params, "opacity").unwrap_or(0.85);
                let fontsize = get_str(params, "fontsize");
                let fontsize_min = get_u32(params, "fontsize_min");
                let fontsize_max = get_u32(params, "fontsize_max");
                let interval = get_f32(params, "interval");
                let visible = get_f32(params, "visible");
                // Load texts from inline array or file
                let mut texts: Vec<String> = params.get("texts")
                    .and_then(|v| v.as_sequence())
                    .map(|seq| seq.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                if texts.is_empty() {
                    if let Some(path) = get_str(params, "texts_file") {
                        let content = std::fs::read_to_string(&path)
                            .with_context(|| format!("reading texts_file '{}'", path))?;
                        texts = content.lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty() && !l.starts_with('#'))
                            .collect();
                    }
                }
                out.push(ops::Op::OverlayText { text, pos, opacity, fontsize, fontsize_min, fontsize_max, texts, interval, visible });
            }
            "overlay_image" => {
                let path = get_str(params, "path").unwrap_or("overlay.png".into());
                let pos = get_str(params, "pos").unwrap_or("center".into());
                let opacity = get_f32(params, "opacity").unwrap_or(0.9);
                let scale = get_f32(params, "scale").unwrap_or(1.0);
                let interval = get_f32(params, "interval");
                let visible = get_f32(params, "visible");
                out.push(ops::Op::OverlayImage {
                    path,
                    pos,
                    opacity,
                    scale,
                    interval,
                    visible,
                });
            }
            // Resolution/AR effects
            "center_crop" => {
                let ratio = get_f32(params, "ratio").unwrap_or(0.75);
                out.push(ops::Op::CenterCrop { ratio });
            }
            "crop_ar" => {
                let ar = get_str(params, "ar").unwrap_or("16:9".into());
                out.push(ops::Op::CropAr { ar });
            }
            "pad" => {
                let ar = get_str(params, "ar").unwrap_or("16:9".into());
                out.push(ops::Op::Pad { ar });
            }
            "ar_jitter" => {
                let delta = get_f32(params, "delta").unwrap_or(0.1);
                let freq = get_f32(params, "freq").unwrap_or(0.6);
                out.push(ops::Op::ArJitter { delta, freq });
            }
            // Codec effects
            "bitrate" => {
                let vb = get_str(params, "vb").unwrap_or("350k".into());
                let maxrate = get_str(params, "maxrate").unwrap_or("400k".into());
                let bufsize = get_str(params, "bufsize").unwrap_or("800k".into());
                out.push(ops::Op::Bitrate {
                    vb,
                    maxrate,
                    bufsize,
                });
            }
            "pixfmt" => {
                let fmt = get_str(params, "fmt").unwrap_or("yuv420p".into());
                out.push(ops::Op::PixFmt { fmt });
            }
            "posterize" => {
                let levels = get_u32(params, "levels").unwrap_or(24);
                out.push(ops::Op::Posterize { levels });
            }
            // Color grading
            "grade" => {
                let contrast = get_f32(params, "contrast").unwrap_or(1.0);
                let saturation = get_f32(params, "sat").unwrap_or(1.0);
                let gamma = get_f32(params, "gamma").unwrap_or(1.0);
                out.push(ops::Op::Grade {
                    contrast,
                    saturation,
                    gamma,
                });
            }
            // Temporal effects
            "strobe" => {
                let keep_every = get_u32(params, "keep_every").unwrap_or(3);
                out.push(ops::Op::Strobe { keep_every });
            }
            "drop_frames" => {
                let probability = get_f32(params, "p").unwrap_or(0.12);
                out.push(ops::Op::DropFrames { probability });
            }
            "dupe_frames" => {
                let probability = get_f32(params, "p").unwrap_or(0.10);
                out.push(ops::Op::DupeFrames { probability });
            }
            "freeze" => {
                let every = get_u32(params, "every").unwrap_or(18);
                let hold = get_u32(params, "hold").unwrap_or(12);
                out.push(ops::Op::Freeze { every, hold });
            }
            "first_frame_blur" => {
                let sigma = get_f32(params, "sigma").unwrap_or(3.0);
                out.push(ops::Op::FirstFrameBlur { sigma });
            }
            // Additional bad-dataset effects
            "brightness" => {
                let value = get_f32(params, "value").unwrap_or(-0.3);
                out.push(ops::Op::Brightness { value });
            }
            "slowmo" => {
                let factor = get_f32(params, "factor").unwrap_or(2.0);
                out.push(ops::Op::Slowmo { factor });
            }
            "tpad" => {
                let mode = get_str(params, "mode").unwrap_or("clone".into());
                let duration = get_f32(params, "duration").unwrap_or(2.0);
                let position = get_str(params, "pos").unwrap_or("end".into());
                out.push(ops::Op::Tpad {
                    mode,
                    duration,
                    position,
                });
            }
            "colormix" => {
                let rr = get_f32(params, "rr").unwrap_or(1.0);
                let rg = get_f32(params, "rg").unwrap_or(0.0);
                let rb = get_f32(params, "rb").unwrap_or(0.0);
                let gr = get_f32(params, "gr").unwrap_or(0.0);
                let gg = get_f32(params, "gg").unwrap_or(1.0);
                let gb = get_f32(params, "gb").unwrap_or(0.0);
                let br = get_f32(params, "br").unwrap_or(0.0);
                let bg = get_f32(params, "bg").unwrap_or(0.0);
                let bb = get_f32(params, "bb").unwrap_or(1.0);
                out.push(ops::Op::ColorMix {
                    rr,
                    rg,
                    rb,
                    gr,
                    gg,
                    gb,
                    br,
                    bg,
                    bb,
                });
            }
            "scramble" => {
                let segments = get_u32(params, "segments").unwrap_or(3);
                out.push(ops::Op::Scramble { segments });
            }
            other => bail!("Unknown op in YAML: {}", other),
        }
    }
    Ok(out)
}

fn get_str(v: &serde_yaml::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}
fn get_u32(v: &serde_yaml::Value, key: &str) -> Option<u32> {
    v.get(key)
        .and_then(|x| x.as_i64())
        .and_then(|n| u32::try_from(n).ok())
}
fn get_f32(v: &serde_yaml::Value, key: &str) -> Option<f32> {
    v.get(key).and_then(|x| x.as_f64()).map(|n| n as f32)
}

fn process_one(
    input: &Path,
    output: &Path,
    ops: &[ops::Op],
    global_seed: u64,
    overwrite: bool,
    dry_run: bool,
    plugin_mgr: &Arc<plugin::PluginManager>,
) -> Result<()> {
    process_one_with_format(
        input,
        output,
        ops,
        global_seed,
        overwrite,
        dry_run,
        plugin_mgr,
        None,
        None,
    )
}

fn process_one_with_format(
    input: &Path,
    output: &Path,
    ops: &[ops::Op],
    global_seed: u64,
    overwrite: bool,
    dry_run: bool,
    plugin_mgr: &Arc<plugin::PluginManager>,
    output_format: Option<&str>,
    format_opts: Option<&pipeline::FormatOpts>,
) -> Result<()> {
    if output.exists() && !overwrite {
        return Ok(());
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let seed = util::file_seed(global_seed, input);
    let is_video = is_video_path(input);

    // Check for incompatible operations
    let mut incompatible_ops: Vec<String> = Vec::new();
    for op in ops {
        if let Some(reason) = ops::op_incompatibility_reason(op, is_video) {
            incompatible_ops.push(reason);
        }
    }

    if !incompatible_ops.is_empty() {
        let file_type = if is_video { "video" } else { "image" };
        let input_name = input.file_name().unwrap_or_default().to_string_lossy();

        eprintln!(
            "{} {} {}: {}",
            style("ERROR").red().bold(),
            style("Incompatible operation for").red(),
            style(file_type).red().bold(),
            style(&input_name).yellow()
        );
        for reason in &incompatible_ops {
            eprintln!("  {} {}", style("→").red(), style(reason).red());
        }

        bail!(
            "Cannot apply video-only operation(s) to image '{}': {}",
            input_name,
            incompatible_ops.join("; ")
        );
    }

    let mut vf_parts: Vec<String> = vec![];
    let mut x264: Option<(u32, String, Option<u32>)> = None;
    let mut bitrate_opts: Option<(String, String, String)> = None;
    let mut pix_fmt: Option<String> = None;

    for op in ops {
        match op {
            // Basic effects
            ops::Op::Noise { kind: _, strength } => {
                vf_parts.push(format!("noise=alls={}:allf=t", strength));
            }
            ops::Op::Blur { kind: _, sigma } => {
                vf_parts.push(format!("gblur=sigma={}", sigma));
            }
            ops::Op::Block { factor } => {
                vf_parts.push(format!("scale=iw/{}:ih/{}:flags=neighbor", factor, factor));
                vf_parts.push(format!("scale=iw*{}:ih*{}:flags=neighbor", factor, factor));
            }
            ops::Op::Fps { fps } => {
                vf_parts.push(format!("fps=fps={}", fps));
            }
            ops::Op::Scale { w, h, mode } => {
                let flags = match mode.as_str() {
                    "nearest" => "neighbor",
                    "bilinear" => "bilinear",
                    "bicubic" => "bicubic",
                    "lanczos" => "lanczos",
                    _ => "bicubic",
                };
                // w=0 or h=0 means auto (maintain aspect)
                let w_str = if *w == 0 {
                    "-2".to_string()
                } else {
                    w.to_string()
                };
                let h_str = if *h == 0 {
                    "-2".to_string()
                } else {
                    h.to_string()
                };
                vf_parts.push(format!("scale={}:{}:flags={}", w_str, h_str, flags));
            }
            ops::Op::H264 { crf, preset, gop } => {
                x264 = Some((*crf, preset.clone(), *gop));
            }

            // Visual quality effects
            ops::Op::Tmix { frames } => {
                // Temporal mix: average N frames together
                let weights = vec!["1"; *frames as usize].join(" ");
                vf_parts.push(format!("tmix=frames={}:weights='{}'", frames, weights));
            }
            ops::Op::Denoise { strength } => {
                // hqdn3d denoiser: luma_spatial:chroma_spatial:luma_tmp:chroma_tmp
                vf_parts.push(format!(
                    "hqdn3d={}:{}:{}:{}",
                    strength, strength, strength, strength
                ));
            }
            ops::Op::Unsharp { amount, radius } => {
                // unsharp: luma_msize_x:luma_msize_y:luma_amount
                let size = radius * 2 + 1; // must be odd
                vf_parts.push(format!(
                    "unsharp=luma_msize_x={}:luma_msize_y={}:luma_amount={}",
                    size, size, amount
                ));
            }
            ops::Op::ExposureFlicker { amp, freq } => {
                // Brightness oscillation using eq filter with time expression
                vf_parts.push(format!("eq=brightness='{}*sin(2*PI*{}*t)'", amp, freq));
            }
            ops::Op::HueShift { degrees } => {
                vf_parts.push(format!("hue=h={}", degrees));
            }
            ops::Op::OverlayText { text, pos, opacity, fontsize, fontsize_min, fontsize_max, texts, interval, visible } => {
                // Resolve text: "random" picks from texts pool (external file or default)
                let resolved_text = if text == "random" {
                    let default_texts = ["SAMPLE", "PREVIEW", "DRAFT", "DEMO", "WATERMARK"];
                    if texts.is_empty() {
                        let idx = (seed as usize) % default_texts.len();
                        default_texts[idx].to_string()
                    } else {
                        let idx = (seed as usize) % texts.len();
                        texts[idx].clone()
                    }
                } else {
                    text.clone()
                };

                // Resolve fontsize: "random" picks from min..max range
                let fs_min = fontsize_min.unwrap_or(32);
                let fs_max = fontsize_max.unwrap_or(72);
                let fs_range = if fs_max > fs_min { fs_max - fs_min + 1 } else { 1 };
                let resolved_fontsize = match fontsize.as_deref() {
                    Some("random") => fs_min + (seed % fs_range as u64) as u32,
                    Some(s) => s.parse::<u32>().unwrap_or(48),
                    None => 48,
                };

                // drawtext filter
                let (x_expr, y_pos) = if pos == "roaming" {
                    // Time-based pseudo-random position: jumps every `interval` seconds
                    let ivl = interval.unwrap_or(2.0);
                    let seed_x = (seed % 10000) as f64 + 1.0;
                    let seed_y = ((seed / 10000) % 10000) as f64 + 1.0;
                    (
                        format!("(w-text_w)*(0.05+0.7*abs(sin((floor(t/{})+1)*{})))", ivl, seed_x),
                        format!("(h-text_h)*(0.05+0.7*abs(sin((floor(t/{})+1)*{})))", ivl, seed_y),
                    )
                } else if pos == "random" {
                    // Fixed random position per file (deterministic from seed)
                    let x_frac = (seed % 1000) as f64 / 1000.0 * 0.7 + 0.05;
                    let y_frac = ((seed / 1000) % 1000) as f64 / 1000.0 * 0.7 + 0.05;
                    (
                        format!("(w-text_w)*{:.3}", x_frac),
                        format!("(h-text_h)*{:.3}", y_frac),
                    )
                } else {
                    let y = match pos.as_str() {
                        "top" => "10",
                        "center" => "(h-text_h)/2",
                        "bottom" | _ => "h-text_h-10",
                    };
                    ("(w-text_w)/2".to_string(), y.to_string())
                };
                // Escape special chars in text
                let escaped_text = resolved_text.replace("'", "\\'").replace(":", "\\:");
                // Use fontfile on Windows to avoid Fontconfig issues
                #[cfg(windows)]
                let font_spec = "fontfile='C\\:/Windows/Fonts/arial.ttf'";
                #[cfg(not(windows))]
                let font_spec = "font='sans'";
                // Build enable expression for appear/disappear effect
                let enable_expr = if let Some(vis) = visible {
                    let seed_t = ((seed / 100) % 10000) as f64 + 1.0;
                    let threshold = 1.0 - 2.0 * vis;
                    format!(":enable='gt(sin(t*{}),{:.2})'", seed_t, threshold)
                } else {
                    String::new()
                };
                vf_parts.push(format!(
                    "drawtext={}:text='{}':x={}:y={}:fontsize={}:fontcolor=white@{}:borderw=2:bordercolor=black{}",
                    font_spec, escaped_text, x_expr, y_pos, resolved_fontsize, opacity, enable_expr
                ));
            }
            ops::Op::OverlayImage {
                path,
                pos,
                opacity: _,
                scale,
                interval,
                visible,
            } => {
                // Use movie source filter for image overlay
                // Escape path for filter syntax
                let escaped_path = path
                    .replace("\\", "/")
                    .replace(":", "\\:")
                    .replace("'", "\\'");

                // Calculate position based on pos parameter
                let (x_expr, y_expr) = if pos == "roaming" {
                    let ivl = interval.unwrap_or(2.0);
                    let seed_x = (seed % 10000) as f64 + 1.0;
                    let seed_y = ((seed / 10000) % 10000) as f64 + 1.0;
                    (
                        format!("(W-w)*(0.05+0.7*abs(sin((floor(t/{})+1)*{})))", ivl, seed_x),
                        format!("(H-h)*(0.05+0.7*abs(sin((floor(t/{})+1)*{})))", ivl, seed_y),
                    )
                } else if pos == "random" {
                    let x_frac = (seed % 1000) as f64 / 1000.0 * 0.7 + 0.05;
                    let y_frac = ((seed / 1000) % 1000) as f64 / 1000.0 * 0.7 + 0.05;
                    (
                        format!("(W-w)*{:.3}", x_frac),
                        format!("(H-h)*{:.3}", y_frac),
                    )
                } else {
                    let (x, y) = match pos.as_str() {
                        "top" => ("(W-w)/2", "10"),
                        "bottom" => ("(W-w)/2", "H-h-10"),
                        "top-left" => ("10", "10"),
                        "top-right" => ("W-w-10", "10"),
                        "bottom-left" => ("10", "H-h-10"),
                        "bottom-right" => ("W-w-10", "H-h-10"),
                        "center" | _ => ("(W-w)/2", "(H-h)/2"),
                    };
                    (x.to_string(), y.to_string())
                };
                let x_expr = x_expr.as_str();
                let y_expr = y_expr.as_str();

                // Build enable expression for appear/disappear
                let enable_part = if let Some(vis) = visible {
                    let seed_t = ((seed / 100) % 10000) as f64 + 1.0;
                    let threshold = 1.0 - 2.0 * vis;
                    format!(":enable='gt(sin(t*{}),{:.2})'", seed_t, threshold)
                } else {
                    String::new()
                };

                // Build overlay filter with scale and optional enable
                if *scale != 1.0 {
                    vf_parts.push(format!(
                        "movie='{}',scale=iw*{}:ih*{}[overlay];[in][overlay]overlay={}:{}:format=auto{},format=yuv420p",
                        escaped_path, scale, scale, x_expr, y_expr, enable_part
                    ));
                } else {
                    vf_parts.push(format!(
                        "movie='{}'[overlay];[in][overlay]overlay={}:{}:format=auto{},format=yuv420p",
                        escaped_path, x_expr, y_expr, enable_part
                    ));
                }
            }

            // Resolution/AR effects
            ops::Op::CenterCrop { ratio } => {
                vf_parts.push(format!("crop=iw*{}:ih*{}", ratio, ratio));
            }
            ops::Op::CropAr { ar } => {
                // Parse aspect ratio like "16:9" or "9:21"
                if let Some((w_str, h_str)) = ar.split_once(':') {
                    if let (Ok(ar_w), Ok(ar_h)) = (w_str.parse::<f32>(), h_str.parse::<f32>()) {
                        let target_ar = ar_w / ar_h;
                        // Crop to target AR, centered
                        vf_parts.push(format!(
                            "crop='if(gt(iw/ih,{}),ih*{},iw)':'if(gt(iw/ih,{}),ih,iw/{})'",
                            target_ar, target_ar, target_ar, target_ar
                        ));
                    }
                }
            }
            ops::Op::Pad { ar } => {
                // Parse aspect ratio and pad to it
                if let Some((w_str, h_str)) = ar.split_once(':') {
                    if let (Ok(ar_w), Ok(ar_h)) = (w_str.parse::<f32>(), h_str.parse::<f32>()) {
                        let target_ar = ar_w / ar_h;
                        // Pad to target AR with black bars
                        vf_parts.push(format!(
                            "pad='if(gt(iw/ih,{}),iw,ih*{})':'if(gt(iw/ih,{}),iw/{},ih)':(ow-iw)/2:(oh-ih)/2:black",
                            target_ar, target_ar, target_ar, target_ar
                        ));
                    }
                }
            }
            ops::Op::ArJitter { delta, freq } => {
                // Time-varying crop for AR instability
                vf_parts.push(format!(
                    "crop='iw*(1-{}*abs(sin(2*PI*{}*t)))':'ih*(1-{}*abs(sin(2*PI*{}*t)))'",
                    delta, freq, delta, freq
                ));
            }

            // Codec effects
            ops::Op::Bitrate {
                vb,
                maxrate,
                bufsize,
            } => {
                bitrate_opts = Some((vb.clone(), maxrate.clone(), bufsize.clone()));
            }
            ops::Op::PixFmt { fmt } => {
                pix_fmt = Some(fmt.clone());
            }
            ops::Op::Posterize { levels } => {
                // Reduce color levels using palettegen-like approach with LUT
                let step = 256.0 / (*levels as f32);
                vf_parts.push(format!(
                    "lutyuv=y='trunc(val/{})*{}':u='trunc(val/{})*{}':v='trunc(val/{})*{}'",
                    step, step, step, step, step, step
                ));
            }

            // Color grading
            ops::Op::Grade {
                contrast,
                saturation,
                gamma,
            } => {
                vf_parts.push(format!(
                    "eq=contrast={}:saturation={}:gamma={}",
                    contrast, saturation, gamma
                ));
            }

            // Temporal effects
            ops::Op::Strobe { keep_every } => {
                // Keep every Nth frame, drop the rest
                vf_parts.push(format!(
                    "select='not(mod(n,{}))',setpts=N/FRAME_RATE/TB",
                    keep_every
                ));
            }
            ops::Op::DropFrames { probability } => {
                // Use deterministic random based on seed
                let thresh = (1.0 - probability) * 1000.0;
                vf_parts.push(format!(
                    "select='gt(random({})*1000,{})'",
                    seed,
                    1000.0 - thresh
                ));
                vf_parts.push("setpts=N/FRAME_RATE/TB".to_string());
            }
            ops::Op::DupeFrames { probability } => {
                // Duplicate frames with probability p
                // This is approximated by halving framerate then doubling with minterpolate
                let factor = 1.0 + probability;
                vf_parts.push(format!("setpts=PTS*{}", factor));
            }
            ops::Op::Freeze { every, hold } => {
                // Freeze every N frames for M frames
                // select frames, then tpad for holds
                vf_parts.push(format!(
                    "select='if(mod(n,{}),1,1)',tpad=stop_mode=clone:stop_duration={}",
                    every,
                    (*hold as f32) / 30.0 // assume 30fps base
                ));
            }
            ops::Op::FirstFrameBlur { sigma } => {
                // Apply blur only to first frame using conditional
                vf_parts.push(format!(
                    "split[a][b];[a]trim=start_frame=0:end_frame=1,gblur=sigma={}[first];[b]trim=start_frame=1,setpts=PTS-STARTPTS[rest];[first][rest]concat=n=2:v=1:a=0",
                    sigma
                ));
            }

            // Additional bad-dataset effects
            ops::Op::Brightness { value } => {
                // Static brightness adjustment using eq filter
                vf_parts.push(format!("eq=brightness={}", value));
            }
            ops::Op::Slowmo { factor } => {
                // Time stretching using setpts
                vf_parts.push(format!("setpts={}*PTS", factor));
            }
            ops::Op::Tpad {
                mode,
                duration,
                position,
            } => {
                // Frozen frame padding
                let stop_mode = if mode == "clone" { "clone" } else { "color" };
                match position.as_str() {
                    "start" => {
                        vf_parts.push(format!(
                            "tpad=start_mode={}:start_duration={}",
                            stop_mode, duration
                        ));
                    }
                    _ => {
                        vf_parts.push(format!(
                            "tpad=stop_mode={}:stop_duration={}",
                            stop_mode, duration
                        ));
                    }
                }
            }
            ops::Op::ColorMix {
                rr,
                rg,
                rb,
                gr,
                gg,
                gb,
                br,
                bg,
                bb,
            } => {
                // Color channel mixer for color cast effects
                vf_parts.push(format!(
                    "colorchannelmixer={}:{}:{}:0:{}:{}:{}:0:{}:{}:{}",
                    rr, rg, rb, gr, gg, gb, br, bg, bb
                ));
            }
            ops::Op::Scramble { segments } => {
                // Note: Scramble requires multi-pass processing, not supported in single vf chain
                // This is a placeholder - scramble needs special handling
                eprintln!("Warning: scramble op requires multi-pass processing, skipping in single-pass mode");
                // For now, we'll just add a visual indicator that scramble was requested
                // Real implementation would need segment-based processing
                let _ = segments; // suppress unused warning
            }

            // Plugin
            ops::Op::Plugin { name, params } => {
                // Execute plugin directly (plugins handle their own processing)
                if dry_run {
                    println!("DRY: would run plugin '{}' with params '{}'", name, params);
                } else {
                    let plugin = plugin_mgr
                        .get(name)
                        .with_context(|| format!("Plugin '{}' not found", name))?;
                    plugin.process(input, output, params)?;
                }
                // Plugin ops replace the entire FFmpeg pipeline, so return early
                return Ok(());
            }
        }
    }

    let vf = if vf_parts.is_empty() {
        None
    } else {
        Some(vf_parts.join(","))
    };

    // Check if output is GIF format (requires special two-pass handling)
    let is_gif_output =
        output_format == Some("gif") || output.extension().and_then(|e| e.to_str()) == Some("gif");

    if is_gif_output {
        return process_gif_output(input, output, &vf, format_opts, overwrite, dry_run);
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner").arg("-loglevel").arg("error");
    if overwrite {
        cmd.arg("-y");
    } else {
        cmd.arg("-n");
    }

    cmd.arg("-i").arg(input);

    if let Some(vf) = &vf {
        cmd.arg("-vf").arg(vf);
    }

    // Pixel format
    if let Some(fmt) = &pix_fmt {
        cmd.arg("-pix_fmt").arg(fmt);
    }

    if is_video {
        if let Some((vb, maxrate, bufsize)) = &bitrate_opts {
            // Bitrate-limited encoding
            cmd.arg("-c:v").arg("libx264");
            cmd.arg("-b:v").arg(vb);
            cmd.arg("-maxrate").arg(maxrate);
            cmd.arg("-bufsize").arg(bufsize);
            cmd.arg("-preset").arg("veryfast");
            cmd.arg("-c:a").arg("copy");
        } else if let Some((crf, preset, gop)) = x264 {
            cmd.arg("-c:v").arg("libx264");
            cmd.arg("-crf").arg(crf.to_string());
            cmd.arg("-preset").arg(preset);
            if let Some(g) = gop {
                cmd.arg("-g").arg(g.to_string());
                cmd.arg("-keyint_min").arg(g.to_string());
            }
            cmd.arg("-c:a").arg("copy");
        } else {
            if vf.is_some() || pix_fmt.is_some() {
                cmd.arg("-c:v").arg("libx264");
                cmd.arg("-crf").arg("23");
                cmd.arg("-preset").arg("veryfast");
                cmd.arg("-c:a").arg("copy");
            } else {
                cmd.arg("-c").arg("copy");
            }
        }
    } else {
        cmd.arg("-frames:v").arg("1");
    }

    cmd.arg(output);

    if dry_run {
        println!("DRY: {:?}", cmd);
        return Ok(());
    }

    let out = cmd.output().with_context(|| "running ffmpeg")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg failed for {:?}: {}", input, err);
    }
    Ok(())
}

fn is_video_path(p: &Path) -> bool {
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi")
}

/// Process GIF output with HQ two-pass palette generation
fn process_gif_output(
    input: &Path,
    output: &Path,
    vf: &Option<String>,
    format_opts: Option<&pipeline::FormatOpts>,
    overwrite: bool,
    dry_run: bool,
) -> Result<()> {
    // Get format options with defaults
    let fps = format_opts.and_then(|f| f.fps).unwrap_or(12);
    let width = format_opts.and_then(|f| f.width).unwrap_or(960);
    let dither = format_opts
        .and_then(|f| f.dither.clone())
        .unwrap_or_else(|| "bayer".to_string());
    let bayer_scale = format_opts.and_then(|f| f.bayer_scale).unwrap_or(4);
    let duration = format_opts.and_then(|f| f.duration);

    // Build base filter chain
    let mut base_filters = vec![
        format!("fps={}", fps),
        format!("scale={}:-1:flags=lanczos", width),
    ];

    // Add any custom vf filters
    if let Some(custom_vf) = vf {
        base_filters.push(custom_vf.clone());
    }

    let base_vf = base_filters.join(",");

    // Create temp palette file
    let palette_path =
        std::env::temp_dir().join(format!("motoko_palette_{}.png", std::process::id()));

    // Pass 1: Generate palette
    let mut cmd1 = Command::new("ffmpeg");
    cmd1.arg("-hide_banner").arg("-loglevel").arg("error");
    cmd1.arg("-y"); // Always overwrite palette

    if let Some(dur) = duration {
        cmd1.arg("-t").arg(dur.to_string());
    }

    cmd1.arg("-i").arg(input);
    cmd1.arg("-vf")
        .arg(format!("{},palettegen=stats_mode=full", base_vf));
    cmd1.arg(&palette_path);

    if dry_run {
        println!("DRY (GIF pass 1): {:?}", cmd1);
    } else {
        let out1 = cmd1
            .output()
            .with_context(|| "running ffmpeg palette generation")?;
        if !out1.status.success() {
            let err = String::from_utf8_lossy(&out1.stderr);
            bail!("ffmpeg palettegen failed for {:?}: {}", input, err);
        }
    }

    // Pass 2: Render GIF using palette
    let mut cmd2 = Command::new("ffmpeg");
    cmd2.arg("-hide_banner").arg("-loglevel").arg("error");

    if overwrite {
        cmd2.arg("-y");
    } else {
        cmd2.arg("-n");
    }

    if let Some(dur) = duration {
        cmd2.arg("-t").arg(dur.to_string());
    }

    cmd2.arg("-i").arg(input);
    cmd2.arg("-i").arg(&palette_path);

    // Build paletteuse filter
    let paletteuse_filter = format!(
        "{}[x];[x][1:v]paletteuse=dither={}:bayer_scale={}",
        base_vf, dither, bayer_scale
    );
    cmd2.arg("-lavfi").arg(&paletteuse_filter);
    cmd2.arg("-loop").arg("0"); // Infinite loop
    cmd2.arg(output);

    if dry_run {
        println!("DRY (GIF pass 2): {:?}", cmd2);
    } else {
        let out2 = cmd2.output().with_context(|| "running ffmpeg gif render")?;

        // Clean up palette file
        let _ = std::fs::remove_file(&palette_path);

        if !out2.status.success() {
            let err = String::from_utf8_lossy(&out2.stderr);
            bail!("ffmpeg gif render failed for {:?}: {}", input, err);
        }
    }

    Ok(())
}
