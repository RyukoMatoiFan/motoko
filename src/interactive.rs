//! Interactive dialog mode for Motoko
//! Provides a user-friendly prompt-based interface for building and running pipelines

use crate::{cli::CorruptArgs, exec, io, plugin};
use anyhow::{bail, Result};
use console::style;
use dialoguer::{theme::ColorfulTheme, Confirm, FuzzySelect, Input, MultiSelect};
use std::path::PathBuf;
use walkdir::WalkDir;

/// Information about an available operation
#[derive(Clone)]
struct OpInfo {
    name: String,
    description: String,
    is_plugin: bool,
    default_params: String,
}

/// A configured operation in the pipeline
#[derive(Clone)]
struct ConfiguredOp {
    name: String,
    params: String,
}

/// Run the interactive dialog mode
pub fn run_interactive() -> Result<()> {
    println!();
    println!(
        "{}",
        style("╔═══════════════════════════════════════════════════╗").cyan()
    );
    println!(
        "{}",
        style("║         Motoko - Interactive Corruptor            ║").cyan()
    );
    println!(
        "{}",
        style("╚═══════════════════════════════════════════════════╝").cyan()
    );
    println!();

    let theme = ColorfulTheme::default();

    // Main menu: choose between custom pipeline or predefined
    let menu_choices = vec![
        "Build custom pipeline",
        "Run predefined pipeline",
        "List available effects",
    ];

    let menu_selection = FuzzySelect::with_theme(&theme)
        .with_prompt("What would you like to do?")
        .items(&menu_choices)
        .default(0)
        .interact()?;

    match menu_selection {
        0 => run_custom_pipeline(&theme),
        1 => run_predefined_pipeline(&theme),
        2 => {
            // Load and list plugins
            let plugin_mgr = plugin::PluginManager::new()?;
            let plugin_names: Vec<String> = plugin_mgr
                .list_plugins()
                .iter()
                .map(|s| s.to_string())
                .collect();
            let plugin_refs: Vec<&str> = plugin_names.iter().map(|s| s.as_str()).collect();
            crate::ops::print_supported_ops(&plugin_refs)?;
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Run a predefined pipeline from the pipelines/ folder
fn run_predefined_pipeline(theme: &ColorfulTheme) -> Result<()> {
    println!();
    println!("{}", style("Predefined Pipelines").bold());
    println!();

    // Scan for pipeline files
    let pipelines_dir = PathBuf::from("./pipelines");
    if !pipelines_dir.exists() {
        println!(
            "{}",
            style("  No pipelines/ folder found. Create it and add YAML files.").yellow()
        );
        return Ok(());
    }

    let mut pipelines: Vec<(String, PathBuf)> = Vec::new();
    for entry in WalkDir::new(&pipelines_dir)
        .max_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("yaml")
            || path.extension().and_then(|s| s.to_str()) == Some("yml")
        {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown")
                .to_string();
            pipelines.push((name, path.to_path_buf()));
        }
    }

    if pipelines.is_empty() {
        println!(
            "{}",
            style("  No pipeline files found in pipelines/ folder.").yellow()
        );
        return Ok(());
    }

    // Sort by name
    pipelines.sort_by(|a, b| a.0.cmp(&b.0));

    // Show pipeline descriptions
    let choices: Vec<String> = pipelines
        .iter()
        .map(|(name, path)| {
            // Try to read first comment line as description
            let desc = std::fs::read_to_string(path)
                .ok()
                .and_then(|content| {
                    content
                        .lines()
                        .find(|l| l.starts_with("# Pipeline:"))
                        .map(|l| l.trim_start_matches("# Pipeline:").trim().to_string())
                })
                .unwrap_or_default();
            if desc.is_empty() {
                name.clone()
            } else {
                format!("{} - {}", name, style(&desc).dim())
            }
        })
        .collect();

    let selection = FuzzySelect::with_theme(theme)
        .with_prompt("Select a pipeline")
        .items(&choices)
        .default(0)
        .interact()?;

    let (pipeline_name, pipeline_path) = &pipelines[selection];
    println!("  {} Selected: {}", style("✓").green(), pipeline_name);

    // Ask for input override
    let use_custom_input = Confirm::with_theme(theme)
        .with_prompt("Override input path from pipeline?")
        .default(true)
        .interact()?;

    let custom_input = if use_custom_input {
        let input: String = Input::with_theme(theme)
            .with_prompt("Input path")
            .default("./input".into())
            .interact_text()?;
        Some(PathBuf::from(input))
    } else {
        None
    };

    // Ask for output override
    let use_custom_output = Confirm::with_theme(theme)
        .with_prompt("Override output path from pipeline?")
        .default(true)
        .interact()?;

    let custom_output = if use_custom_output {
        let output: String = Input::with_theme(theme)
            .with_prompt("Output path")
            .default(format!("./output/{}", pipeline_name))
            .interact_text()?;
        Some(PathBuf::from(output))
    } else {
        None
    };

    println!();
    println!(
        "  {} Running pipeline: {}",
        style("▶").cyan(),
        pipeline_name
    );
    println!();

    // Run the pipeline with optional overrides
    exec::run_pipeline_with_overrides(pipeline_path, custom_input, custom_output, None, false)?;

    println!();
    println!("  {} Done!", style("✓").green().bold());
    Ok(())
}

/// Run custom pipeline building flow
fn run_custom_pipeline(theme: &ColorfulTheme) -> Result<()> {
    // Load plugins first to show available operations
    let plugin_mgr = plugin::PluginManager::new()?;
    let plugin_names: Vec<String> = plugin_mgr
        .list_plugins()
        .iter()
        .map(|s| s.to_string())
        .collect();

    // Step 1: Select input (loop until valid)
    let (input_path, files) = loop {
        let input_path = select_input(&theme)?;

        let files = io::collect_inputs(&[input_path.clone()], true, &io::default_include())?;
        if files.is_empty() {
            println!(
                "{}",
                style("  No supported media files found in the selected path.").red()
            );
            println!("  Supported formats: png, jpg, jpeg, webp, mp4, mov, mkv, webm");
            println!();

            let retry = Confirm::with_theme(theme)
                .with_prompt("Select a different path?")
                .default(true)
                .interact()?;

            if !retry {
                return Ok(());
            }
            println!();
            continue;
        }

        println!(
            "  {} Found {} media file(s)",
            style("✓").green(),
            files.len()
        );
        break (input_path, files);
    };
    println!();

    // Step 2: Select output directory
    let output_path = select_output(&theme)?;
    println!();

    // Step 3: Select and configure operations
    let ops_info = build_ops_list(&plugin_names);
    let configured_ops = select_and_configure_ops(&theme, &ops_info)?;

    if configured_ops.is_empty() {
        println!("{}", style("  No operations selected. Exiting.").yellow());
        return Ok(());
    }

    // Build pipeline string
    let pipeline = build_pipeline_string(&configured_ops);
    println!();
    println!(
        "  {} Pipeline: {}",
        style("✓").green(),
        style(&pipeline).cyan()
    );
    println!();

    // Step 4: Confirm and run
    let confirm = Confirm::with_theme(theme)
        .with_prompt(format!("Process {} file(s)?", files.len()))
        .default(true)
        .interact()?;

    if !confirm {
        println!("{}", style("  Cancelled.").yellow());
        return Ok(());
    }

    // Ask about saving pipeline
    let save_yaml = Confirm::with_theme(theme)
        .with_prompt("Save pipeline as YAML for future use?")
        .default(false)
        .interact()?;

    if save_yaml {
        let yaml_path: String = Input::with_theme(theme)
            .with_prompt("YAML filename")
            .default("pipeline.yaml".into())
            .interact_text()?;
        save_pipeline_yaml(&yaml_path, &input_path, &output_path, &configured_ops)?;
        println!("  {} Saved: {}", style("✓").green(), yaml_path);
    }

    println!();
    println!(
        "  {} Processing {} files...",
        style("▶").cyan(),
        files.len()
    );
    println!();

    // Build and run the corrupt command
    let args = CorruptArgs {
        inputs: vec![input_path],
        prefer_plugins: false,
        out: output_path,
        recurse: true,
        include: vec![],
        pipe: pipeline,
        seed: 0,
        workers: 0,
        preserve_structure: true,
        overwrite: false,
        dry_run: false,
        manifest: true,
        format: None,
    };

    crate::exec::run_corrupt(args)?;

    println!();
    println!("  {} Done!", style("✓").green().bold());
    Ok(())
}

fn select_input(theme: &ColorfulTheme) -> Result<PathBuf> {
    println!("{}", style("Step 1: Select Input").bold());

    // Get current directory entries
    let mut choices: Vec<String> = vec!["[Browse/Enter path manually]".into()];

    if let Ok(entries) = std::fs::read_dir(".") {
        let mut dirs: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir() || is_media_file(&e.path()))
            .map(|e| {
                let path = e.path();
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                if path.is_dir() {
                    format!("{}/", name)
                } else {
                    name
                }
            })
            .collect();
        dirs.sort();
        choices.extend(dirs);
    }

    let selection = FuzzySelect::with_theme(theme)
        .with_prompt("Select input file or folder")
        .items(&choices)
        .default(0)
        .interact()?;

    let path_str = if selection == 0 {
        Input::<String>::with_theme(theme)
            .with_prompt("Enter path")
            .interact_text()?
    } else {
        choices[selection].trim_end_matches('/').to_string()
    };

    let path = PathBuf::from(&path_str);
    if !path.exists() {
        bail!("Path does not exist: {}", path_str);
    }

    println!("  {} Input: {}", style("✓").green(), path.display());
    Ok(path)
}

fn select_output(theme: &ColorfulTheme) -> Result<PathBuf> {
    println!("{}", style("Step 2: Select Output Directory").bold());

    // Suggest a default output directory
    let default_out = "output".to_string();

    let output_str: String = Input::with_theme(theme)
        .with_prompt("Output directory")
        .default(default_out)
        .interact_text()?;

    let path = PathBuf::from(&output_str);
    println!("  {} Output: {}", style("✓").green(), path.display());
    Ok(path)
}

fn build_ops_list(plugin_names: &[String]) -> Vec<OpInfo> {
    let mut ops = vec![
        // Basic Effects
        OpInfo {
            name: "noise".into(),
            description: "Add sensor noise/grain".into(),
            is_plugin: false,
            default_params: "strength=12".into(),
        },
        OpInfo {
            name: "blur".into(),
            description: "Gaussian blur (defocus)".into(),
            is_plugin: false,
            default_params: "sigma=1.5".into(),
        },
        OpInfo {
            name: "block".into(),
            description: "Pixelation/blockiness".into(),
            is_plugin: false,
            default_params: "factor=8".into(),
        },
        OpInfo {
            name: "fps".into(),
            description: "Change framerate (video)".into(),
            is_plugin: false,
            default_params: "fps=8".into(),
        },
        OpInfo {
            name: "scale".into(),
            description: "Resize image/video".into(),
            is_plugin: false,
            default_params: "w=512:h=512:mode=bicubic".into(),
        },
        OpInfo {
            name: "h264".into(),
            description: "H264 re-encode (compression artifacts)".into(),
            is_plugin: false,
            default_params: "crf=38:preset=veryfast".into(),
        },
        // Visual Quality Effects
        OpInfo {
            name: "tmix".into(),
            description: "Temporal blur (motion smear)".into(),
            is_plugin: false,
            default_params: "frames=5".into(),
        },
        OpInfo {
            name: "denoise".into(),
            description: "Aggressive denoise (plastic look)".into(),
            is_plugin: false,
            default_params: "strength=4".into(),
        },
        OpInfo {
            name: "unsharp".into(),
            description: "Over-sharpening/halos".into(),
            is_plugin: false,
            default_params: "amount=2.0:radius=5".into(),
        },
        OpInfo {
            name: "exposure_flicker".into(),
            description: "Auto-exposure pumping".into(),
            is_plugin: false,
            default_params: "amp=0.12:freq=0.8".into(),
        },
        OpInfo {
            name: "hue_shift".into(),
            description: "Color/white balance shift".into(),
            is_plugin: false,
            default_params: "deg=12".into(),
        },
        OpInfo {
            name: "overlay_text".into(),
            description: "Watermark/subtitle overlay".into(),
            is_plugin: false,
            default_params: "text=SAMPLE:pos=bottom:opacity=0.8".into(),
        },
        OpInfo {
            name: "overlay_image".into(),
            description: "Image watermark".into(),
            is_plugin: false,
            default_params: "path=overlay.png:opacity=0.9".into(),
        },
        // Resolution/AR Effects
        OpInfo {
            name: "center_crop".into(),
            description: "Center crop (composition loss)".into(),
            is_plugin: false,
            default_params: "ratio=0.75".into(),
        },
        OpInfo {
            name: "crop_ar".into(),
            description: "Crop to aspect ratio".into(),
            is_plugin: false,
            default_params: "ar=16:9".into(),
        },
        OpInfo {
            name: "pad".into(),
            description: "Letterbox padding".into(),
            is_plugin: false,
            default_params: "ar=1:1".into(),
        },
        OpInfo {
            name: "ar_jitter".into(),
            description: "AR instability (I2V poison)".into(),
            is_plugin: false,
            default_params: "delta=0.1:freq=0.6".into(),
        },
        // Codec Effects
        OpInfo {
            name: "bitrate".into(),
            description: "Bitrate cap (streaming artifacts)".into(),
            is_plugin: false,
            default_params: "vb=500k:maxrate=600k:bufsize=1200k".into(),
        },
        OpInfo {
            name: "pixfmt".into(),
            description: "Force pixel format (chroma subsampling)".into(),
            is_plugin: false,
            default_params: "fmt=yuv420p".into(),
        },
        OpInfo {
            name: "posterize".into(),
            description: "Color banding/posterization".into(),
            is_plugin: false,
            default_params: "levels=24".into(),
        },
        // Color Grading
        OpInfo {
            name: "grade".into(),
            description: "Color grade (style contamination)".into(),
            is_plugin: false,
            default_params: "contrast=1.2:sat=1.3:gamma=0.9".into(),
        },
        // Temporal Effects
        OpInfo {
            name: "strobe".into(),
            description: "Keep every Nth frame (strobing)".into(),
            is_plugin: false,
            default_params: "keep_every=3".into(),
        },
        OpInfo {
            name: "drop_frames".into(),
            description: "Random frame drops".into(),
            is_plugin: false,
            default_params: "p=0.1".into(),
        },
        OpInfo {
            name: "dupe_frames".into(),
            description: "Random frame duplicates".into(),
            is_plugin: false,
            default_params: "p=0.1".into(),
        },
        OpInfo {
            name: "freeze".into(),
            description: "Freeze holds (slow-mo bias)".into(),
            is_plugin: false,
            default_params: "every=18:hold=12".into(),
        },
        OpInfo {
            name: "first_frame_blur".into(),
            description: "Blur first frame (I2V corruption)".into(),
            is_plugin: false,
            default_params: "sigma=3.0".into(),
        },
        // Additional Bad-Dataset Effects
        OpInfo {
            name: "brightness".into(),
            description: "Static brightness adjustment".into(),
            is_plugin: false,
            default_params: "value=-0.3".into(),
        },
        OpInfo {
            name: "slowmo".into(),
            description: "Time stretch (slow motion)".into(),
            is_plugin: false,
            default_params: "factor=2.0".into(),
        },
        OpInfo {
            name: "tpad".into(),
            description: "Frozen frame padding (tail/head)".into(),
            is_plugin: false,
            default_params: "mode=clone:duration=2:pos=end".into(),
        },
        OpInfo {
            name: "colormix".into(),
            description: "Color channel mixer (color cast)".into(),
            is_plugin: false,
            default_params: "rr=0.6:rg=0.1:rb=0.1:gr=0.1:gg=0.6:gb=0.1:br=0.1:bg=0.1:bb=0.6".into(),
        },
        OpInfo {
            name: "scramble".into(),
            description: "Shuffle video segments (montage mess)".into(),
            is_plugin: false,
            default_params: "segments=3".into(),
        },
    ];

    // Add plugins
    for name in plugin_names {
        ops.push(OpInfo {
            name: name.clone(),
            description: "[Plugin] Custom operation".into(),
            is_plugin: true,
            default_params: String::new(),
        });
    }

    ops
}

fn select_and_configure_ops(
    theme: &ColorfulTheme,
    ops_info: &[OpInfo],
) -> Result<Vec<ConfiguredOp>> {
    println!("{}", style("Step 3: Select Operations").bold());
    println!("  Use Space to select, Enter to confirm");
    println!();

    let items: Vec<String> = ops_info
        .iter()
        .map(|op| {
            if op.is_plugin {
                format!("{} {}", op.name, style("[plugin]").dim())
            } else {
                format!("{} - {}", op.name, style(&op.description).dim())
            }
        })
        .collect();

    let selections = MultiSelect::with_theme(theme)
        .with_prompt("Select operations (Space to toggle)")
        .items(&items)
        .interact()?;

    if selections.is_empty() {
        return Ok(vec![]);
    }

    println!();
    println!("{}", style("Step 4: Configure Parameters").bold());
    println!("  Press Enter to use defaults, or type new values");
    println!();

    let mut configured = Vec::new();

    for &idx in &selections {
        let op = &ops_info[idx];
        let params = configure_op_params(theme, op)?;

        configured.push(ConfiguredOp {
            name: op.name.clone(),
            params,
        });
    }

    Ok(configured)
}

fn configure_op_params(theme: &ColorfulTheme, op: &OpInfo) -> Result<String> {
    let prompt = format!("  {} parameters", op.name);

    if op.is_plugin {
        // Plugins: just ask for raw params
        let params: String = Input::with_theme(theme)
            .with_prompt(&prompt)
            .allow_empty(true)
            .interact_text()?;
        return Ok(params);
    }

    // Built-in ops: show defaults and allow editing
    match op.name.as_str() {
        "noise" => {
            let strength: f32 = Input::with_theme(theme)
                .with_prompt(format!("  {} strength (0-100)", op.name))
                .default(12.0)
                .interact_text()?;

            let kind_choices = vec!["gauss", "uniform"];
            let kind_idx = FuzzySelect::with_theme(theme)
                .with_prompt(format!("  {} type", op.name))
                .items(&kind_choices)
                .default(0)
                .interact()?;

            Ok(format!(
                "kind={}:strength={}",
                kind_choices[kind_idx], strength
            ))
        }
        "blur" => {
            let sigma: f32 = Input::with_theme(theme)
                .with_prompt(format!("  {} sigma (blur amount)", op.name))
                .default(1.5)
                .interact_text()?;

            let kind_choices = vec!["gauss", "box"];
            let kind_idx = FuzzySelect::with_theme(theme)
                .with_prompt(format!("  {} type", op.name))
                .items(&kind_choices)
                .default(0)
                .interact()?;

            Ok(format!("kind={}:sigma={}", kind_choices[kind_idx], sigma))
        }
        "block" => {
            let factor: u32 = Input::with_theme(theme)
                .with_prompt(format!("  {} factor (pixel size)", op.name))
                .default(8)
                .interact_text()?;
            Ok(format!("factor={}", factor))
        }
        "fps" => {
            let fps: f32 = Input::with_theme(theme)
                .with_prompt(format!("  {} target framerate", op.name))
                .default(8.0)
                .interact_text()?;
            Ok(format!("fps={}", fps))
        }
        "scale" => {
            let w: u32 = Input::with_theme(theme)
                .with_prompt(format!("  {} width", op.name))
                .default(512)
                .interact_text()?;
            let h: u32 = Input::with_theme(theme)
                .with_prompt(format!("  {} height", op.name))
                .default(512)
                .interact_text()?;

            let mode_choices = vec!["bicubic", "bilinear", "nearest"];
            let mode_idx = FuzzySelect::with_theme(theme)
                .with_prompt(format!("  {} interpolation mode", op.name))
                .items(&mode_choices)
                .default(0)
                .interact()?;

            Ok(format!("w={}:h={}:mode={}", w, h, mode_choices[mode_idx]))
        }
        "h264" => {
            let crf: u32 = Input::with_theme(theme)
                .with_prompt(format!("  {} CRF (0=lossless, 51=worst)", op.name))
                .default(38)
                .interact_text()?;

            let preset_choices = vec![
                "ultrafast",
                "superfast",
                "veryfast",
                "faster",
                "fast",
                "medium",
                "slow",
                "slower",
                "veryslow",
            ];
            let preset_idx = FuzzySelect::with_theme(theme)
                .with_prompt(format!("  {} preset", op.name))
                .items(&preset_choices)
                .default(2) // veryfast
                .interact()?;

            let use_gop = Confirm::with_theme(theme)
                .with_prompt(format!("  {} set custom GOP (keyframe interval)?", op.name))
                .default(false)
                .interact()?;

            if use_gop {
                let gop: u32 = Input::with_theme(theme)
                    .with_prompt(format!("  {} GOP (keyframe interval)", op.name))
                    .default(240)
                    .interact_text()?;
                Ok(format!(
                    "crf={}:preset={}:gop={}",
                    crf, preset_choices[preset_idx], gop
                ))
            } else {
                Ok(format!("crf={}:preset={}", crf, preset_choices[preset_idx]))
            }
        }

        // Visual Quality Effects
        "tmix" => {
            let frames: u32 = Input::with_theme(theme)
                .with_prompt("  tmix frames (temporal blur window)")
                .default(5)
                .interact_text()?;
            Ok(format!("frames={}", frames))
        }
        "denoise" => {
            let strength: f32 = Input::with_theme(theme)
                .with_prompt("  denoise strength (1-10)")
                .default(4.0)
                .interact_text()?;
            Ok(format!("strength={}", strength))
        }
        "unsharp" => {
            let amount: f32 = Input::with_theme(theme)
                .with_prompt("  unsharp amount (1.0-5.0)")
                .default(2.0)
                .interact_text()?;
            let radius: u32 = Input::with_theme(theme)
                .with_prompt("  unsharp radius (1-10)")
                .default(5)
                .interact_text()?;
            Ok(format!("amount={}:radius={}", amount, radius))
        }
        "exposure_flicker" => {
            let amp: f32 = Input::with_theme(theme)
                .with_prompt("  flicker amplitude (0.0-0.5)")
                .default(0.12)
                .interact_text()?;
            let freq: f32 = Input::with_theme(theme)
                .with_prompt("  flicker frequency Hz")
                .default(0.8)
                .interact_text()?;
            Ok(format!("amp={}:freq={}", amp, freq))
        }
        "hue_shift" => {
            let deg: f32 = Input::with_theme(theme)
                .with_prompt("  hue shift degrees (-180 to 180)")
                .default(12.0)
                .interact_text()?;
            Ok(format!("deg={}", deg))
        }
        "overlay_image" => Ok(Input::<String>::with_theme(theme)
            .with_prompt("  path, opacity and position")
            .default(op.default_params.clone())
            .interact_text()?),
        "overlay_text" => {
            let text: String = Input::with_theme(theme)
                .with_prompt("  overlay text")
                .default("SAMPLE".into())
                .interact_text()?;
            let pos_choices = vec!["bottom", "top", "center"];
            let pos_idx = FuzzySelect::with_theme(theme)
                .with_prompt("  text position")
                .items(&pos_choices)
                .default(0)
                .interact()?;
            let opacity: f32 = Input::with_theme(theme)
                .with_prompt("  opacity (0.0-1.0)")
                .default(0.8)
                .interact_text()?;
            Ok(format!(
                "text={}:pos={}:opacity={}",
                text, pos_choices[pos_idx], opacity
            ))
        }

        // Resolution/AR Effects
        "center_crop" => {
            let ratio: f32 = Input::with_theme(theme)
                .with_prompt("  crop ratio (0.0-1.0)")
                .default(0.75)
                .interact_text()?;
            Ok(format!("ratio={}", ratio))
        }
        "crop_ar" | "pad" => {
            let ar: String = Input::with_theme(theme)
                .with_prompt("  aspect ratio (e.g., 16:9, 1:1, 9:16)")
                .default("16:9".into())
                .interact_text()?;
            Ok(format!("ar={}", ar))
        }
        "ar_jitter" => {
            let delta: f32 = Input::with_theme(theme)
                .with_prompt("  jitter delta (0.0-0.3)")
                .default(0.1)
                .interact_text()?;
            let freq: f32 = Input::with_theme(theme)
                .with_prompt("  jitter frequency Hz")
                .default(0.6)
                .interact_text()?;
            Ok(format!("delta={}:freq={}", delta, freq))
        }

        // Codec Effects
        "bitrate" => {
            let vb: String = Input::with_theme(theme)
                .with_prompt("  video bitrate (e.g., 500k)")
                .default("500k".into())
                .interact_text()?;
            let maxrate: String = Input::with_theme(theme)
                .with_prompt("  max bitrate")
                .default("600k".into())
                .interact_text()?;
            let bufsize: String = Input::with_theme(theme)
                .with_prompt("  buffer size")
                .default("1200k".into())
                .interact_text()?;
            Ok(format!("vb={}:maxrate={}:bufsize={}", vb, maxrate, bufsize))
        }
        "pixfmt" => {
            let fmt_choices = vec!["yuv420p", "yuv422p", "yuv444p", "rgb24"];
            let fmt_idx = FuzzySelect::with_theme(theme)
                .with_prompt("  pixel format")
                .items(&fmt_choices)
                .default(0)
                .interact()?;
            Ok(format!("fmt={}", fmt_choices[fmt_idx]))
        }
        "posterize" => {
            let levels: u32 = Input::with_theme(theme)
                .with_prompt("  color levels (2-256)")
                .default(24)
                .interact_text()?;
            Ok(format!("levels={}", levels))
        }

        // Color Grading
        "grade" => {
            let contrast: f32 = Input::with_theme(theme)
                .with_prompt("  contrast (0.5-2.0)")
                .default(1.2)
                .interact_text()?;
            let sat: f32 = Input::with_theme(theme)
                .with_prompt("  saturation (0.0-3.0)")
                .default(1.3)
                .interact_text()?;
            let gamma: f32 = Input::with_theme(theme)
                .with_prompt("  gamma (0.5-2.0)")
                .default(0.9)
                .interact_text()?;
            Ok(format!("contrast={}:sat={}:gamma={}", contrast, sat, gamma))
        }

        // Temporal Effects
        "strobe" => {
            let keep_every: u32 = Input::with_theme(theme)
                .with_prompt("  keep every Nth frame")
                .default(3)
                .interact_text()?;
            Ok(format!("keep_every={}", keep_every))
        }
        "drop_frames" | "dupe_frames" => {
            let p: f32 = Input::with_theme(theme)
                .with_prompt("  probability (0.0-0.5)")
                .default(0.1)
                .interact_text()?;
            Ok(format!("p={}", p))
        }
        "freeze" => {
            let every: u32 = Input::with_theme(theme)
                .with_prompt("  freeze every N frames")
                .default(18)
                .interact_text()?;
            let hold: u32 = Input::with_theme(theme)
                .with_prompt("  hold duration (frames)")
                .default(12)
                .interact_text()?;
            Ok(format!("every={}:hold={}", every, hold))
        }
        "first_frame_blur" => {
            let sigma: f32 = Input::with_theme(theme)
                .with_prompt("  blur sigma")
                .default(3.0)
                .interact_text()?;
            Ok(format!("sigma={}", sigma))
        }

        // Additional Bad-Dataset Effects
        "brightness" => {
            let value: f32 = Input::with_theme(theme)
                .with_prompt("  brightness value (-1.0 dark to 1.0 bright)")
                .default(-0.3)
                .interact_text()?;
            Ok(format!("value={}", value))
        }
        "slowmo" => {
            let factor: f32 = Input::with_theme(theme)
                .with_prompt("  slowmo factor (2.0 = half speed)")
                .default(2.0)
                .interact_text()?;
            Ok(format!("factor={}", factor))
        }
        "tpad" => {
            let mode_choices = vec!["clone", "black"];
            let mode_idx = FuzzySelect::with_theme(theme)
                .with_prompt("  padding mode")
                .items(&mode_choices)
                .default(0)
                .interact()?;
            let duration: f32 = Input::with_theme(theme)
                .with_prompt("  duration (seconds)")
                .default(2.0)
                .interact_text()?;
            let pos_choices = vec!["end", "start"];
            let pos_idx = FuzzySelect::with_theme(theme)
                .with_prompt("  position (where to add frozen frames)")
                .items(&pos_choices)
                .default(0)
                .interact()?;
            Ok(format!(
                "mode={}:duration={}:pos={}",
                mode_choices[mode_idx], duration, pos_choices[pos_idx]
            ))
        }
        "colormix" => {
            println!("  {} Color cast presets:", style("ℹ").blue());
            let preset_choices = vec![
                "Blue cast (cold)",
                "Orange cast (warm)",
                "Green tint",
                "Custom matrix",
            ];
            let preset_idx = FuzzySelect::with_theme(theme)
                .with_prompt("  select preset")
                .items(&preset_choices)
                .default(0)
                .interact()?;

            match preset_idx {
                0 => Ok("rr=0.6:rg=0.1:rb=0.1:gr=0.1:gg=0.6:gb=0.1:br=0.1:bg=0.1:bb=0.6".into()), // Blue
                1 => Ok("rr=1.0:rg=0.3:rb=0.0:gr=0.0:gg=0.8:gb=0.1:br=0.0:bg=0.0:bb=0.6".into()), // Orange
                2 => Ok("rr=0.8:rg=0.1:rb=0.1:gr=0.2:gg=1.0:gb=0.2:br=0.1:bg=0.1:bb=0.8".into()), // Green
                _ => {
                    // Custom: ask for all 9 values
                    let rr: f32 = Input::with_theme(theme)
                        .with_prompt("  rr")
                        .default(1.0)
                        .interact_text()?;
                    let rg: f32 = Input::with_theme(theme)
                        .with_prompt("  rg")
                        .default(0.0)
                        .interact_text()?;
                    let rb: f32 = Input::with_theme(theme)
                        .with_prompt("  rb")
                        .default(0.0)
                        .interact_text()?;
                    let gr: f32 = Input::with_theme(theme)
                        .with_prompt("  gr")
                        .default(0.0)
                        .interact_text()?;
                    let gg: f32 = Input::with_theme(theme)
                        .with_prompt("  gg")
                        .default(1.0)
                        .interact_text()?;
                    let gb: f32 = Input::with_theme(theme)
                        .with_prompt("  gb")
                        .default(0.0)
                        .interact_text()?;
                    let br: f32 = Input::with_theme(theme)
                        .with_prompt("  br")
                        .default(0.0)
                        .interact_text()?;
                    let bg: f32 = Input::with_theme(theme)
                        .with_prompt("  bg")
                        .default(0.0)
                        .interact_text()?;
                    let bb: f32 = Input::with_theme(theme)
                        .with_prompt("  bb")
                        .default(1.0)
                        .interact_text()?;
                    Ok(format!(
                        "rr={}:rg={}:rb={}:gr={}:gg={}:gb={}:br={}:bg={}:bb={}",
                        rr, rg, rb, gr, gg, gb, br, bg, bb
                    ))
                }
            }
        }
        "scramble" => {
            let segments: u32 = Input::with_theme(theme)
                .with_prompt("  number of segments")
                .default(3)
                .interact_text()?;
            Ok(format!("segments={}", segments))
        }

        _ => {
            // Fallback: use defaults
            Ok(op.default_params.clone())
        }
    }
}

fn build_pipeline_string(ops: &[ConfiguredOp]) -> String {
    ops.iter()
        .map(|op| {
            if op.params.is_empty() {
                op.name.clone()
            } else {
                format!("{}:{}", op.name, op.params)
            }
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn save_pipeline_yaml(
    path: &str,
    input: &PathBuf,
    output: &PathBuf,
    ops: &[ConfiguredOp],
) -> Result<()> {
    let mut pipeline = Vec::new();
    for op in ops {
        let mut params = crate::ops::parse_params(&op.params)?;
        params.insert("op".into(), op.name.clone());
        pipeline.push(params);
    }
    let cfg = serde_json::json!({"version":1,"io":{"input":input,"output":output,"recurse":true,"preserve_structure":true},"pipeline":pipeline});
    std::fs::write(path, serde_yaml::to_string(&cfg)?)?;
    Ok(())
}

fn is_media_file(path: &PathBuf) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "mp4"
            | "mov"
            | "mkv"
            | "webm"
            | "avi"
            | "flv"
            | "ts"
            | "m4v"
            | "wmv"
    )
}

#[test]
fn yaml_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pipeline.yaml");
    let ops = [ConfiguredOp {
        name: "overlay_text".into(),
        params: "text=12:30:opacity=0.5".into(),
    }];
    save_pipeline_yaml(
        file.to_str().unwrap(),
        &dir.path().join("input"),
        &dir.path().join("output"),
        &ops,
    )
    .unwrap();
    let cfg = crate::pipeline::load_pipeline(&file).unwrap();
    assert_eq!(cfg.version, 1);
    assert_eq!(cfg.pipeline[0].params["text"], "12:30");
    assert!(crate::pipeline::validate_pipeline(&cfg, &[]).is_ok());
    assert!(build_ops_list(&[])
        .iter()
        .any(|op| op.name == "overlay_image"));
}
