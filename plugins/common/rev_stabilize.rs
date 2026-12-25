fn parse_params(params: &str) -> anyhow::Result<(u32, String, bool, u32)> {
    let mut size: u32 = 5;
    let mut mode = "am".to_string();
    let mut normalize = false;
    let mut strength: u32 = 0;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "size" | "s" => {
                    size = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "mode" | "m" => mode = v.to_string(),
                "normalize" | "n" => {
                    normalize = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "strength" | "st" => {
                    strength = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((size, mode, normalize, strength))
}

pub fn filter(params_str: &str, video: bool) -> anyhow::Result<String> {
    anyhow::ensure!(video, "rev_stabilize requires video input");
    let (size, mode, normalize, strength) = parse_params(params_str)?;

    let mut filters: Vec<String> = Vec::new();

    // Deflicker: temporal brightness stabilization
    filters.push(format!("deflicker=size={}:mode={}", size, mode));

    // Optional histogram normalization for consistent levels
    if normalize {
        filters.push(format!(
            "normalize=blackpt=black:whitept=white:smoothing={}",
            strength
        ));
    }

    let vf = filters.join(",");
    Ok(vf)
}
