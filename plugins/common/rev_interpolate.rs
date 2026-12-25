fn parse_params(params: &str) -> anyhow::Result<(f32, String, String, u32, u32, bool)> {
    let mut fps: f32 = 30.0;
    let mut mode = "mci".to_string();
    let mut me = "bilat".to_string();
    let mut mb_size: u32 = 16;
    let mut search: u32 = 32;
    let mut vsbmc = true;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "fps" | "f" => fps = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?,
                "mode" | "m" => mode = v.to_string(),
                "me" => me = v.to_string(),
                "mb_size" | "mb" => {
                    mb_size = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "search" | "s" => {
                    search = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "vsbmc" | "v" => {
                    vsbmc = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((fps, mode, me, mb_size, search, vsbmc))
}

pub fn filter(params_str: &str, video: bool) -> anyhow::Result<String> {
    anyhow::ensure!(video, "rev_interpolate requires video input");
    let (fps, mode, me, mb_size, search, vsbmc) = parse_params(params_str)?;

    // Build minterpolate filter
    let mi_mode = match mode.as_str() {
        "mci" => "mci",     // Motion Compensated Interpolation (best quality)
        "blend" => "blend", // Frame blending (fast, ghosting)
        "dup" => "dup",     // Duplicate nearest frame (fastest)
        _ => "mci",
    };

    let me_mode = match me.as_str() {
        "bidir" => "bidir",
        "bilat" => "bilat",
        _ => "bilat",
    };

    let vf = format!(
        "minterpolate=fps={}:mi_mode={}:me_mode={}:mb_size={}:search_param={}:vsbmc={}",
        fps,
        mi_mode,
        me_mode,
        mb_size,
        search,
        if vsbmc { 1 } else { 0 }
    );
    Ok(vf)
}
