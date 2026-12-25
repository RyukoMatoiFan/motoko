mod cli;
mod exec;
mod ffmpeg;
mod interactive;
mod io;
mod manifest;
mod ops;
mod pipeline;
mod plugin;
mod restore;
mod util;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands};

fn main() -> Result<()> {
    let cli = Cli::parse();

    // If no command provided, run interactive mode
    let command = match cli.command {
        Some(cmd) => cmd,
        None => return interactive::run_interactive(),
    };

    if matches!(&command, Commands::Run { .. })
        || matches!(&command,Commands::Corrupt(args) if !args.dry_run)
    {
        ffmpeg::ensure_tools_available()?;
    }
    match command {
        Commands::Ops => {
            let plugin_mgr = plugin::PluginManager::new()?;
            let plugin_names: Vec<String> = plugin_mgr
                .list_plugins()
                .iter()
                .map(|s| s.to_string())
                .collect();
            let plugin_names_refs: Vec<&str> = plugin_names.iter().map(|s| s.as_str()).collect();
            ops::print_supported_ops(&plugin_names_refs)
        }
        Commands::Probe { path, json } => {
            let info = ffmpeg::ffprobe(&path)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!("{}", ffmpeg::format_probe_human(&info));
            }
            Ok(())
        }
        Commands::Corrupt(args) => exec::run_corrupt(args),
        Commands::Run {
            pipeline,
            seed,
            prefer_plugins,
        } => exec::run_pipeline_with_overrides(&pipeline, None, None, seed, prefer_plugins),
        Commands::Validate { pipeline } => {
            let cfg = pipeline::load_pipeline(&pipeline)?;
            pipeline::validate_pipeline(&cfg, &plugin::PluginManager::new()?.list_plugins())?;
            println!("OK: pipeline is valid");
            Ok(())
        }
    }
}
