fn parse_params(params: &str) -> anyhow::Result<(f32, String, u32, u32)> {
    let mut strength: f32 = 7.0;
    let mut mode = String::new(); // empty = auto-detect
    let mut patch: u32 = 7;
    let mut search: u32 = 15;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "strength" | "s" => {
                    strength = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "mode" | "m" => mode = v.to_string(),
                "patch" | "p" => {
                    patch = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "search" | "sw" => {
                    search = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((strength, mode, patch, search))
}

pub fn filter(params_str: &str, video: bool) -> anyhow::Result<String> {
    let (strength, mode, patch, search) = parse_params(params_str)?;

    // Auto-detect mode based on input type if not specified
    let effective_mode = if mode.is_empty() {
        if video {
            "hqdn3d"
        } else {
            "nlmeans"
        }
    } else {
        mode.as_str()
    };

    let vf = match effective_mode {
        "nlmeans" => {
            // Non-Local Means: best quality denoising
            // sigma = denoising strength, patch/research window sizes
            format!("nlmeans=s={}:p={}:r={}", strength, patch, search)
        }
        "hqdn3d" => {
            // hqdn3d: fast temporal+spatial denoiser (great for video)
            format!(
                "hqdn3d={}:{}:{}:{}",
                strength,
                strength,
                strength * 0.75,
                strength * 0.75
            )
        }
        _ => {
            eprintln!("Unknown denoise mode '{}', using nlmeans", effective_mode);
            format!("nlmeans=s={}:p={}:r={}", strength, patch, search)
        }
    };
    Ok(vf)
}
