use crate::cli::CorruptArgs;
use crate::{io, manifest, ops, pipeline, plugin, util};
use anyhow::{bail, Context, Result};

use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

pub fn run_corrupt(args: CorruptArgs) -> Result<()> {
    if args.inputs.is_empty() {
        bail!("No inputs provided");
    }

    let mgr = plugin::PluginManager::new()?;
    let ops = ops::parse_pipe(&args.pipe, &mgr.list_plugins())?;
    let description = args.pipe.clone();
    run_corrupt_with_ops_and_format(args, ops, None, description, mgr)
}

pub fn run_pipeline_with_overrides(
    path: &Path,
    input_override: Option<PathBuf>,
    output_override: Option<PathBuf>,
    seed_override: Option<u64>,
    prefer_plugins: bool,
) -> Result<()> {
    let cfg = pipeline::load_pipeline(path)?;
    let mgr = plugin::PluginManager::new()?;
    let ops = pipeline::validate_pipeline(&cfg, &mgr.list_plugins())?;

    let seed = seed_override.or(cfg.seed).unwrap_or(0);
    let recurse = cfg.io.recurse.unwrap_or(true);
    let include = cfg.io.include.clone().unwrap_or_else(io::default_include);
    let preserve_structure = cfg.io.preserve_structure.unwrap_or(true);
    let format = cfg.io.format.clone();
    let format_opts = cfg.io.format_opts.clone();

    // Apply overrides if provided
    let input_path = input_override.unwrap_or_else(|| cfg.io.input.clone());
    let output_path = output_override.unwrap_or_else(|| cfg.io.output.clone());

    let args = CorruptArgs {
        inputs: vec![input_path],
        prefer_plugins,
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

    run_corrupt_with_ops_and_format(args, ops, format_opts, format!("pipeline: {:?}", path), mgr)
}

fn run_corrupt_with_ops_and_format(
    args: CorruptArgs,
    mut op_list: Vec<ops::Op>,
    format_opts: Option<pipeline::FormatOpts>,
    pipeline_desc: String,
    mut plugin_mgr: plugin::PluginManager,
) -> Result<()> {
    plugin_mgr.prepare(&mut op_list, args.prefer_plugins, args.dry_run)?;
    let files = io::collect_inputs(&args.inputs, args.recurse, &args.include)?;
    if !args.dry_run {
        std::fs::create_dir_all(&args.out)?;
    }

    let workers = if args.workers == 0 {
        num_cpus::get()
    } else {
        args.workers
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()?;

    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(ProgressStyle::with_template(
        "{spinner} {pos}/{len} {wide_msg}",
    )?);

    let man = Mutex::new(manifest::RunManifest::new(args.seed, pipeline_desc));

    // Assign each destination to one worker, including collisions after format conversion.
    let mut destinations = std::collections::HashSet::new();
    let mut jobs = Vec::new();
    for input in files {
        let mut output =
            io::make_output_path(&input, &args.inputs, &args.out, args.preserve_structure);
        if let Some(fmt) = &args.format {
            anyhow::ensure!(
                !fmt.is_empty() && fmt.chars().all(|c| c.is_ascii_alphanumeric()),
                "Invalid format {fmt}"
            );
            output.set_extension(fmt);
        }
        let key = if cfg!(windows) {
            output.to_string_lossy().to_lowercase()
        } else {
            output.to_string_lossy().into_owned()
        };
        if !destinations.insert(key) {
            bail!("Multiple inputs map to {:?}", output)
        }
        jobs.push((input, output));
    }
    pool.install(|| {
        jobs.par_iter().for_each(|(input, out_path)| {
            let start = Instant::now();
            let r = process_one_with_format(
                input,
                out_path,
                &op_list,
                args.seed,
                args.overwrite,
                args.dry_run,
                &plugin_mgr,
                format_opts.as_ref(),
            );

            let elapsed = start.elapsed().as_millis();
            let mut m = man.lock().unwrap_or_else(|e| e.into_inner());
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
        })
    });

    pb.finish_with_message("done");
    let m = man.lock().unwrap_or_else(|e| e.into_inner());
    if args.manifest && !args.dry_run {
        let manifest_path = args.out.join(".motoko_run.json");
        std::fs::write(&manifest_path, serde_json::to_vec_pretty(&*m)?)?;
        println!("Wrote manifest: {:?}", manifest_path);
    }
    if let Some(error) = m.entries.iter().find_map(|e| e.error.as_ref()) {
        bail!("{error}")
    }
    Ok(())
}

#[derive(Debug)]
enum Stage<'a> {
    Ffmpeg(&'a [ops::Op]),
    Plugin(&'a str, &'a str),
}

fn build_execution_plan(ops: &[ops::Op]) -> Vec<Stage<'_>> {
    let mut stages = Vec::new();
    let mut start = 0;
    for (i, op) in ops.iter().enumerate() {
        if let ops::Op::Plugin { name, params } = op {
            if start < i {
                stages.push(Stage::Ffmpeg(&ops[start..i]))
            }
            stages.push(Stage::Plugin(name, params));
            start = i + 1;
        }
    }
    if start < ops.len() {
        stages.push(Stage::Ffmpeg(&ops[start..]))
    }
    stages
}

fn process_one_with_format(
    input: &Path,
    output: &Path,
    ops: &[ops::Op],
    global_seed: u64,
    overwrite: bool,
    dry_run: bool,
    plugin_mgr: &plugin::PluginManager,
    format_opts: Option<&pipeline::FormatOpts>,
) -> Result<()> {
    if output.exists() && !overwrite {
        return Ok(());
    }
    let video = is_video_path(input);
    for op in ops {
        if let Some(reason) = ops::op_incompatibility_reason(op, video) {
            bail!("{reason}")
        }
    }
    let seed = util::file_seed(global_seed, input);
    let mut stages = build_execution_plan(ops);
    if matches!(stages.last(), Some(Stage::Plugin(..)))
        && (video != is_video_path(output)
            || format_opts.is_some()
            || extension(output) == "gif"
            || (video && extension(input) != extension(output)))
    {
        stages.push(Stage::Ffmpeg(&[]));
    }
    let parent = output.parent().context("missing output directory")?;
    if !dry_run {
        std::fs::create_dir_all(parent)?;
    }
    let mut previous = None::<tempfile::NamedTempFile>;
    let mut source = input.to_path_buf();
    for (i, stage) in stages.iter().enumerate() {
        let last = i + 1 == stages.len();
        let suffix = if last {
            format!(".{}", extension(output))
        } else if video {
            ".mkv".into()
        } else {
            ".png".into()
        };
        let tmp = if dry_run {
            None
        } else {
            Some(
                tempfile::Builder::new()
                    .prefix("motoko_")
                    .suffix(&suffix)
                    .tempfile_in(parent)?,
            )
        };
        let dest = tmp
            .as_ref()
            .map(|t| t.path().to_owned())
            .unwrap_or_else(|| {
                if last {
                    output.to_owned()
                } else {
                    parent.join(format!("stage{i}{suffix}"))
                }
            });
        match stage {
            Stage::Plugin(name, params) => {
                if dry_run {
                    println!("DRY: {name} {params} {source:?} -> {dest:?}")
                } else {
                    plugin_mgr
                        .get(name)
                        .context("Plugin not loaded")?
                        .process(&source, &dest, params)?
                }
            }
            Stage::Ffmpeg(run) => run_ffmpeg(
                &source,
                &dest,
                run,
                seed,
                dry_run,
                if last { format_opts } else { None },
                !last,
            )?,
        }
        source = dest;
        previous = tmp;
    }
    if let Some(file) = previous {
        anyhow::ensure!(
            file.as_file().metadata()?.len() > 0,
            "Empty output for {input:?}"
        );
        if overwrite {
            file.persist(output)?;
        } else if let Err(e) = file.persist_noclobber(output) {
            if e.error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.into());
            }
        }
    }
    Ok(())
}

fn escape_filter(value: &str) -> String {
    fn escape(value: &str, special: &str) -> String {
        let mut result = String::new();
        for c in value.chars() {
            if special.contains(c) || c.is_whitespace() {
                result.push('\\')
            }
            result.push(c)
        }
        result
    }
    escape(&escape(value, "\\':"), "\\'[],;")
}

fn run_ffmpeg(
    input: &Path,
    output: &Path,
    ops: &[ops::Op],
    seed: u64,
    dry_run: bool,
    format_opts: Option<&pipeline::FormatOpts>,
    intermediate: bool,
) -> Result<()> {
    let mut cmd = match build_command(input, output, ops, seed, format_opts, intermediate)? {
        Encoding::Gif(vf) => return process_gif_output(input, output, &vf, format_opts, dry_run),
        Encoding::Standard(cmd) => cmd,
    };
    if dry_run {
        println!("DRY: {:?}", cmd);
        return Ok(());
    }
    let out = cmd.output().context("running ffmpeg")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg failed for {:?}: {}", input, err);
    }
    Ok(())
}

#[derive(Debug)]
enum Encoding {
    Standard(Command),
    Gif(Option<String>),
}

fn build_command(
    input: &Path,
    output: &Path,
    ops: &[ops::Op],
    seed: u64,
    format_opts: Option<&pipeline::FormatOpts>,
    intermediate: bool,
) -> Result<Encoding> {
    let is_video = is_video_path(output);
    let mut mute = false;
    let mut vf_parts: Vec<String> = vec![];
    let mut x264: Option<(u32, String, Option<u32>)> = None;
    let mut bitrate_opts: Option<(String, String, String)> = None;
    let mut pix_fmt: Option<String> = None;

    for (index, op) in ops.iter().enumerate() {
        match op {
            // Basic effects
            ops::Op::Noise { kind: _, strength } => {
                vf_parts.push(format!("noise=alls={}:allf=t", strength));
            }
            ops::Op::Blur { kind: _, sigma } => {
                vf_parts.push(format!("gblur=sigma={}", sigma));
            }
            ops::Op::Block { factor } => {
                vf_parts.push(format!(
                    "pixelize=w={factor}:h={factor},crop=trunc(iw/2)*2:trunc(ih/2)*2"
                ));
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
                anyhow::ensure!((1..=1024).contains(frames), "Invalid tmix frame count");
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
                anyhow::ensure!((1..=11).contains(radius), "Invalid radius");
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
            ops::Op::OverlayText {
                text,
                pos,
                opacity,
                fontsize,
                fontsize_min,
                fontsize_max,
                texts,
                interval,
                visible,
            } => {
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
                let fs_range = if fs_max > fs_min {
                    (fs_max - fs_min).saturating_add(1)
                } else {
                    1
                };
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
                        format!(
                            "(w-text_w)*(0.05+0.7*abs(sin((floor(t/{})+1)*{})))",
                            ivl, seed_x
                        ),
                        format!(
                            "(h-text_h)*(0.05+0.7*abs(sin((floor(t/{})+1)*{})))",
                            ivl, seed_y
                        ),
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
                let escaped_text = escape_filter(&resolved_text);
                let font_spec = std::env::var_os("WINDIR")
                    .map(PathBuf::from)
                    .map(|p| p.join("Fonts/arial.ttf"))
                    .filter(|p| p.is_file())
                    .map(|p| {
                        format!(
                            "fontfile={}",
                            escape_filter(&p.to_string_lossy().replace('\\', "/"))
                        )
                    })
                    .unwrap_or_else(|| "font=sans".into());
                // Build enable expression for appear/disappear effect
                let enable_expr = if let Some(vis) = visible {
                    let seed_t = ((seed / 100) % 10000) as f64 + 1.0;
                    let threshold = 1.0 - 2.0 * vis;
                    format!(":enable='gt(sin(t*{}),{:.2})'", seed_t, threshold)
                } else {
                    String::new()
                };
                vf_parts.push(format!(
                    "drawtext={}:expansion=none:text={}:x={}:y={}:fontsize={}:fontcolor=white@{}:borderw=2:bordercolor=black{}",
                    font_spec, escaped_text, x_expr, y_pos, resolved_fontsize, opacity, enable_expr
                ));
            }
            ops::Op::OverlayImage {
                path,
                pos,
                opacity,
                scale,
                interval,
                visible,
            } => {
                let escaped_path = escape_filter(&path.replace('\\', "/"));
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

                vf_parts.push(format!("null[base{index}];movie=filename={escaped_path},scale=iw*{scale}:ih*{scale},format=rgba,colorchannelmixer=aa={opacity}[logo{index}];[base{index}][logo{index}]overlay={x_expr}:{y_expr}:format=auto{enable_part}"));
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
                anyhow::ensure!((0.0..1.0).contains(delta), "delta must be in [0,1)");
                let x = format!("(X-W/2)*(1-{delta}*abs(sin(2*PI*{freq}*T)))+W/2");
                vf_parts.push(format!(
                    "geq=lum='lum({x},Y)':cb='cb({x},Y)':cr='cr({x},Y)'"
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
                anyhow::ensure!((2..=256).contains(levels), "Invalid levels");
                let step = 256.0 / (*levels as f32);
                vf_parts.push(format!(
                    "format=rgb24,lutrgb=r='trunc(val/{})*{}':g='trunc(val/{})*{}':b='trunc(val/{})*{}'",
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
                anyhow::ensure!(*keep_every > 0, "keep_every must be positive");
                vf_parts.push(format!(
                    "select='not(mod(n,{keep_every}))',setpts=(PTS-STARTPTS)/{keep_every}"
                ));
                mute = true;
            }
            ops::Op::DropFrames { probability } => {
                vf_parts.push(format!("select='not(n)+gt(random({}),{probability})',setpts=(PTS-STARTPTS)*(1-{probability})",seed%10));
                mute = true;
            }
            ops::Op::DupeFrames { probability } => {
                vf_parts.push(hold_frames(
                    index,
                    format!("not(n)+gte(random({}),{probability})", seed % 10),
                ));
            }
            ops::Op::Freeze { every, hold } => {
                anyhow::ensure!(*every > 0, "every must be positive");
                vf_parts.push(hold_frames(
                    index,
                    format!("not(between(mod(n,{every}),1,{hold}))"),
                ));
            }
            ops::Op::FirstFrameBlur { sigma } => {
                vf_parts.push(format!("gblur=sigma={sigma}:enable='eq(n,0)'"));
            }

            // Additional bad-dataset effects
            ops::Op::Brightness { value } => {
                // Static brightness adjustment using eq filter
                vf_parts.push(format!("eq=brightness={}", value));
            }
            ops::Op::Slowmo { factor } => {
                mute = true;
                vf_parts.push(format!("setpts={}*PTS", factor));
            }
            ops::Op::Tpad {
                mode,
                duration,
                position,
            } => {
                mute = true;
                let stop_mode = if mode == "clone" { "clone" } else { "add" };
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
                anyhow::ensure!(*segments >= 2, "scramble requires at least two strips");
                vf_parts.push(format!("geq=lum='lum(mod(X+floor(W/{segments}),W),Y)':cb='cb(mod(X+floor(W/{segments}),W),Y)':cr='cr(mod(X+floor(W/{segments}),W),Y)'"));
            }
            ops::Op::Restore { name, params } => {
                vf_parts.push(crate::restore::filter(name, params, is_video_path(input))?)
            }
            ops::Op::Plugin { .. } => bail!("Unexpected plugin in FFmpeg run"),
        }
    }
    if is_video {
        vf_parts.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".into())
    }
    let vf = if vf_parts.is_empty() {
        None
    } else {
        Some(vf_parts.join(","))
    };

    if extension(output) == "gif" {
        return Ok(Encoding::Gif(vf));
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.stdin(Stdio::null())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input);
    if let Some(vf) = vf {
        cmd.arg("-filter_complex")
            .arg(format!("[0:v]{vf}[outv]"))
            .args(["-map", "[outv]"]);
    } else {
        cmd.args(["-map", "0:v:0"]);
    }
    if is_video {
        let webm = extension(output) == "webm";
        let (crf, preset, gop) =
            x264.unwrap_or_else(|| (if intermediate { 0 } else { 23 }, "veryfast".into(), None));
        if webm {
            cmd.args(["-c:v", "libvpx-vp9"]);
        } else {
            cmd.args([
                "-c:v",
                "libx264",
                "-preset",
                format_opts
                    .and_then(|o| o.preset.as_deref())
                    .unwrap_or(&preset),
            ]);
        }
        if let Some((vb, maxrate, bufsize)) = bitrate_opts {
            cmd.args(["-b:v", &vb, "-maxrate", &maxrate, "-bufsize", &bufsize]);
        } else {
            if webm {
                cmd.args(["-b:v", "0"]);
            }
            cmd.arg("-crf")
                .arg(format_opts.and_then(|o| o.crf).unwrap_or(crf).to_string());
        }
        if let Some(g) = gop {
            cmd.arg("-g").arg(g.to_string());
        }
        cmd.args(["-pix_fmt", pix_fmt.as_deref().unwrap_or("yuv420p")]);
        if mute {
            cmd.arg("-an");
        } else {
            let codec = match extension(output).as_str() {
                "webm" if extension(input) != "webm" => "libopus",
                "mp4" | "mov" | "m4v"
                    if !matches!(extension(input).as_str(), "mp4" | "mov" | "m4v") =>
                {
                    "aac"
                }
                _ => "copy",
            };
            cmd.args(["-map", "0:a?", "-c:a", codec]);
        }
    } else {
        cmd.args(["-frames:v", "1"]);
        if let Some(fmt) = pix_fmt {
            cmd.arg("-pix_fmt").arg(fmt);
        }
    }

    cmd.arg(output);
    Ok(Encoding::Standard(cmd))
}

// The unfiltered branch supplies every timestamp. Framesync repeats the
// most recently selected frame until the next selected timestamp arrives.
fn hold_frames(i: usize, select: String) -> String {
    format!("split[clock{i}][src{i}];[src{i}]select='{select}'[held{i}];[clock{i}][held{i}]overlay=eof_action=repeat")
}

fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn is_video_path(p: &Path) -> bool {
    matches!(
        extension(p).as_str(),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "ts" | "flv" | "wmv"
    )
}

/// Process GIF output with HQ two-pass palette generation
fn process_gif_output(
    input: &Path,
    output: &Path,
    vf: &Option<String>,
    format_opts: Option<&pipeline::FormatOpts>,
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
    let palette = if dry_run {
        None
    } else {
        Some(
            tempfile::Builder::new()
                .prefix("motoko_palette_")
                .suffix(".png")
                .tempfile_in(output.parent().unwrap())?,
        )
    };
    let palette_path = palette
        .as_ref()
        .map(|t| t.path())
        .unwrap_or(Path::new("palette.png"));

    // Pass 1: Generate palette
    let mut cmd1 = Command::new("ffmpeg");
    cmd1.stdin(Stdio::null())
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error");
    cmd1.arg("-y"); // Always overwrite palette

    if let Some(dur) = duration {
        cmd1.arg("-t").arg(dur.to_string());
    }

    cmd1.arg("-i").arg(input);
    cmd1.arg("-filter_complex")
        .arg(format!("[0:v]{},palettegen=stats_mode=full", base_vf));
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
    cmd2.stdin(Stdio::null())
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error");

    cmd2.arg("-y");
    if let Some(dur) = duration {
        cmd2.arg("-t").arg(dur.to_string());
    }

    cmd2.arg("-i").arg(input);
    cmd2.arg("-i").arg(&palette_path);

    // Build paletteuse filter
    let paletteuse_filter = format!(
        "[0:v]{}[x];[x][1:v]paletteuse=dither={}:bayer_scale={}",
        base_vf, dither, bayer_scale
    );
    cmd2.arg("-lavfi").arg(&paletteuse_filter);
    cmd2.arg("-loop").arg("0"); // Infinite loop
    cmd2.arg(output);

    if dry_run {
        println!("DRY (GIF pass 2): {:?}", cmd2);
    } else {
        let out2 = cmd2.output().with_context(|| "running ffmpeg gif render")?;

        if !out2.status.success() {
            let err = String::from_utf8_lossy(&out2.stderr);
            bail!("ffmpeg gif render failed for {:?}: {}", input, err);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stages() {
        for pipe in [
            "noise:strength=10 | rev_denoise",
            "rev_deblock | rev_denoise | rev_deblur",
        ] {
            let ops = ops::parse_pipe(pipe, &[]).unwrap();
            assert!(
                matches!(&build_execution_plan(&ops)[..],[Stage::Ffmpeg(run)] if run.len()==ops.len())
            );
        }
        let ops = ops::parse_pipe(
            "rev_denoise | ml_upscale:scale=2 | custom | blur | noise | custom",
            &["ml_upscale", "custom"],
        )
        .unwrap();
        assert!(matches!(
            &build_execution_plan(&ops)[..],
            [
                Stage::Ffmpeg([_]),
                Stage::Plugin("ml_upscale", "scale=2"),
                Stage::Plugin("custom", ""),
                Stage::Ffmpeg([_, _]),
                Stage::Plugin("custom", "")
            ]
        ));
    }
    #[test]
    fn restoration() {
        for name in crate::restore::NAMES {
            let vf = crate::restore::filter(name, "", true).unwrap();
            assert!(!vf.is_empty() && !vf.contains("pp="));
            assert_eq!(
                crate::restore::filter(name, "", false).is_err(),
                matches!(*name, "rev_stabilize" | "rev_interpolate")
            );
        }
        for name in ["rev_deblock", "rev_upscale"] {
            assert!(crate::restore::filter(name, "deblock=true", true)
                .unwrap()
                .contains("deblock="));
        }
    }
    fn command(pipe: &str, out: &str) -> Vec<String> {
        let ops = ops::parse_pipe(pipe, &[]).unwrap();
        let opts = pipeline::FormatOpts {
            crf: Some(17),
            preset: Some("slow".into()),
            ..Default::default()
        };
        let Encoding::Standard(cmd) = build_command(
            Path::new("x.mp4"),
            Path::new(out),
            &ops,
            42,
            Some(&opts),
            false,
        )
        .unwrap() else {
            panic!()
        };
        cmd.get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }
    #[test]
    fn output_mode_and_options() {
        let args = command("blur", "out.mp4");
        for pair in [["-crf", "17"], ["-preset", "slow"], ["-pix_fmt", "yuv420p"]] {
            assert!(args.windows(2).any(|p| p == pair));
        }
        assert!(command("blur", "out.jpg").iter().any(|a| a == "-frames:v"));
        assert!(command("blur", "out.WEBM")
            .iter()
            .any(|a| a == "libvpx-vp9"));
        for ext in ["m4v", "ts", "flv", "wmv"] {
            assert!(is_video_path(Path::new(&format!("x.{ext}"))));
        }
    }
    #[test]
    fn filter_graph() {
        let args = command(
            r"noise | overlay_image:path=dir/logo.png:opacity=0.3 | overlay_text:text=12:30%,;[]'\ | freeze | block | posterize | ar_jitter | first_frame_blur",
            "out.mp4",
        );
        let vf = &args[args.iter().position(|v| v == "-filter_complex").unwrap() + 1];
        for part in [
            "noise=",
            "colorchannelmixer=aa=0.3",
            "expansion=none",
            r"12\\:30%\,\;\[\]",
            "select=",
            "eof_action=repeat",
            "trunc(iw/2)*2",
            "format=rgb24,lutrgb",
            "geq=",
            "enable='eq(n,0)'",
        ] {
            assert!(vf.contains(part), "{part}: {vf}");
        }
        assert!(!vf.contains("[in]"));
        assert!(command("slowmo", "out.mp4").iter().any(|arg| arg == "-an"));
    }
}
