fn parse_params(params: &str) -> anyhow::Result<(f32, String, u32, u32)> {
    let mut strength: f32 = 1.5;
    let mut mode = "combined".to_string();
    let mut radius: u32 = 5;
    let mut passes: u32 = 1;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "strength" | "s" => {
                    strength = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "mode" | "m" => mode = v.to_string(),
                "radius" | "r" => {
                    radius = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "passes" | "p" => {
                    passes = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((strength, mode, radius, passes))
}

pub fn filter(params_str: &str, _video: bool) -> anyhow::Result<String> {
    let (strength, mode, radius, passes) = parse_params(params_str)?;
    anyhow::ensure!(
        (1..=11).contains(&radius) && (1..=32).contains(&passes),
        "Invalid radius or passes"
    );
    let size = radius * 2 + 1; // kernel must be odd

    let mut filters: Vec<String> = Vec::new();

    match mode.as_str() {
        "unsharp" => {
            // Classic unsharp mask - good for moderate blur
            for _ in 0..passes {
                filters.push(format!(
                    "unsharp=luma_msize_x={}:luma_msize_y={}:luma_amount={}:chroma_msize_x={}:chroma_msize_y={}:chroma_amount={}",
                    size, size, strength,
                    size.min(7), size.min(7), strength * 0.5
                ));
            }
        }
        "cas" => {
            // Contrast Adaptive Sharpening - better edge preservation
            // CAS uses a 0-1 strength range
            let cas_strength = strength.min(1.0);
            for _ in 0..passes {
                filters.push(format!("cas={}", cas_strength));
            }
        }
        "combined" | _ => {
            // Combined approach: mild unsharp + CAS for best results
            // First pass: gentle unsharp to recover general detail
            let unsharp_strength = strength * 0.6;
            filters.push(format!(
                "unsharp=luma_msize_x={}:luma_msize_y={}:luma_amount={}",
                size, size, unsharp_strength
            ));
            // Second pass: CAS to enhance edges without ringing
            let cas_strength = (strength * 0.4).min(1.0);
            filters.push(format!("cas={}", cas_strength));

            // Additional passes if requested
            for _ in 1..passes {
                filters.push(format!(
                    "unsharp=luma_msize_x=5:luma_msize_y=5:luma_amount={}",
                    strength * 0.3
                ));
            }
        }
    }

    let vf = filters.join(",");
    Ok(vf)
}
