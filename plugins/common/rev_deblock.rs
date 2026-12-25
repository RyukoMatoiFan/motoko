fn parse_params(params: &str) -> anyhow::Result<(String, bool, bool, f32)> {
    let mut strength = "medium".to_string();
    let mut deband = false;
    let mut dering = true;
    let mut smooth: f32 = 0.0;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "strength" | "s" => strength = v.to_string(),
                "deband" | "db" => {
                    deband = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "dering" | "dr" => {
                    dering = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "smooth" | "sm" => {
                    smooth = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((strength, deband, dering, smooth))
}

pub fn filter(params_str: &str, _video: bool) -> anyhow::Result<String> {
    let (strength, deband, dering, smooth) = parse_params(params_str)?;

    let mut filters: Vec<String> = Vec::new();

    filters.push(
        match strength.as_str() {
            "weak" => "deblock=filter=weak:block=8",
            "medium" => "deblock=filter=strong:block=8",
            "strong" => "deblock=filter=strong:block=8:alpha=0.2:beta=0.1",
            _ => anyhow::bail!("Unknown deblock strength: {strength}"),
        }
        .into(),
    );
    if dering {
        filters.push("hqdn3d=1:1:0:0".into());
    }

    // Optional debanding (counters posterize)
    if deband {
        filters.push("deband=1thr=0.02:2thr=0.02:3thr=0.02:blur=true".to_string());
    }

    // Optional bilateral smoothing for residual artifacts
    if smooth > 0.0 {
        // Use hqdn3d as bilateral approximation
        filters.push(format!(
            "hqdn3d={}:{}:{}:{}",
            smooth,
            smooth,
            smooth * 0.5,
            smooth * 0.5
        ));
    }

    let vf = filters.join(",");
    Ok(vf)
}
