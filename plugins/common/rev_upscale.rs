fn parse_params(params: &str) -> anyhow::Result<(u32, u32, u32, String, f32, bool)> {
    let mut factor: u32 = 2;
    let mut w: u32 = 0;
    let mut h: u32 = 0;
    let mut mode = "lanczos".to_string();
    let mut sharpen: f32 = 0.3;
    let mut deblock = true;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "factor" | "f" => {
                    factor = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "w" | "width" => w = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "h" | "height" => h = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "mode" | "m" => mode = v.to_string(),
                "sharpen" | "s" => {
                    sharpen = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "deblock" | "db" => {
                    deblock = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((factor, w, h, mode, sharpen, deblock))
}

pub fn filter(params_str: &str, _video: bool) -> anyhow::Result<String> {
    let (factor, w, h, mode, sharpen, deblock) = parse_params(params_str)?;

    let flags = match mode.as_str() {
        "lanczos" => "lanczos",
        "bicubic" => "bicubic",
        "spline" => "spline",
        _ => "lanczos",
    };

    let mut filters: Vec<String> = Vec::new();

    // Optional deblocking before upscale (helps with blocky/pixelated input)
    if deblock {
        filters.push("deblock=filter=strong:block=8".to_string());
    }

    // Scale filter
    if w > 0 || h > 0 {
        // Explicit dimensions
        let w_str = if w == 0 {
            "-2".to_string()
        } else {
            w.to_string()
        };
        let h_str = if h == 0 {
            "-2".to_string()
        } else {
            h.to_string()
        };
        filters.push(format!("scale={}:{}:flags={}", w_str, h_str, flags));
    } else {
        // Factor-based upscale
        filters.push(format!("scale=iw*{}:ih*{}:flags={}", factor, factor, flags));
    }

    // Post-upscale sharpening to recover detail
    if sharpen > 0.0 {
        filters.push(format!(
            "unsharp=luma_msize_x=5:luma_msize_y=5:luma_amount={}",
            sharpen
        ));
    }

    let vf = filters.join(",");
    Ok(vf)
}
