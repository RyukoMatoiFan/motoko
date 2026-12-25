struct ColorParams {
    hue: f32,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    gamma: f32,
    auto_wb: bool,
    rs: f32,
    gs: f32,
    bs: f32,
    rh: f32,
    gh: f32,
    bh: f32,
}

fn parse_params(params: &str) -> anyhow::Result<ColorParams> {
    let mut p = ColorParams {
        hue: 0.0,
        brightness: 0.0,
        contrast: 1.0,
        saturation: 1.0,
        gamma: 1.0,
        auto_wb: false,
        rs: 0.0,
        gs: 0.0,
        bs: 0.0,
        rh: 0.0,
        gh: 0.0,
        bh: 0.0,
    };

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "hue" | "h" => {
                    p.hue = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "brightness" | "br" => {
                    p.brightness = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "contrast" | "c" => {
                    p.contrast = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "saturation" | "sat" => {
                    p.saturation = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "gamma" | "g" => {
                    p.gamma = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "auto" | "a" => {
                    p.auto_wb = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "rs" => p.rs = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "gs" => p.gs = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "bs" => p.bs = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "rh" => p.rh = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "gh" => p.gh = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "bh" => p.bh = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                _ => {}
            }
        }
    }

    Ok(p)
}

pub fn filter(params_str: &str, _video: bool) -> anyhow::Result<String> {
    let p = parse_params(params_str)?;
    let mut filters: Vec<String> = Vec::new();

    // Auto white balance: normalize histogram
    if p.auto_wb {
        // normalize stretches histogram for automatic color/exposure correction
        filters.push("normalize=blackpt=black:whitept=white:smoothing=0".to_string());
    }

    // Hue correction (apply inverse of corruption hue_shift)
    if p.hue.abs() > 0.01 {
        filters.push(format!("hue=h={}", p.hue));
    }

    // EQ-based corrections: brightness, contrast, saturation, gamma
    let has_eq = p.brightness.abs() > 0.001
        || (p.contrast - 1.0).abs() > 0.001
        || (p.saturation - 1.0).abs() > 0.001
        || (p.gamma - 1.0).abs() > 0.001;

    if has_eq {
        filters.push(format!(
            "eq=brightness={}:contrast={}:saturation={}:gamma={}",
            p.brightness, p.contrast, p.saturation, p.gamma
        ));
    }

    // Color balance for shadow/highlight correction (counters colormix)
    let has_balance = p.rs.abs() > 0.001
        || p.gs.abs() > 0.001
        || p.bs.abs() > 0.001
        || p.rh.abs() > 0.001
        || p.gh.abs() > 0.001
        || p.bh.abs() > 0.001;

    if has_balance {
        filters.push(format!(
            "colorbalance=rs={}:gs={}:bs={}:rh={}:gh={}:bh={}",
            p.rs, p.gs, p.bs, p.rh, p.gh, p.bh
        ));
    }

    // If no filters specified, apply auto-normalize as sensible default
    if filters.is_empty() {
        filters.push("normalize=blackpt=black:whitept=white:smoothing=0".to_string());
    }

    let vf = filters.join(",");
    Ok(vf)
}
