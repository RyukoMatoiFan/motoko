fn parse_params(params: &str) -> anyhow::Result<(u32, bool, bool, f32, f32, f32, bool)> {
    let mut range: u32 = 16;
    let mut blur = true;
    let mut coupling = false;
    let mut thr1: f32 = 0.02;
    let mut thr2: f32 = 0.02;
    let mut thr3: f32 = 0.02;
    let mut dither = true;

    for param in params.split(':') {
        if let Some((k, v)) = param.split_once('=') {
            match k.trim() {
                "range" | "r" => {
                    range = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "blur" | "b" => {
                    blur = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "coupling" | "c" => {
                    coupling = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "thr1" | "t1" => {
                    thr1 = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "thr2" | "t2" => {
                    thr2 = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "thr3" | "t3" => {
                    thr3 = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                "dither" | "d" => {
                    dither = v.parse().map_err(|_| anyhow::anyhow!("Invalid {k}: {v}"))?
                }
                _ => {}
            }
        }
    }

    Ok((range, blur, coupling, thr1, thr2, thr3, dither))
}

pub fn filter(params_str: &str, _video: bool) -> anyhow::Result<String> {
    let (range, blur, coupling, thr1, thr2, thr3, dither) = parse_params(params_str)?;

    let mut filters: Vec<String> = Vec::new();

    // Main deband filter
    filters.push(format!(
        "deband=1thr={}:2thr={}:3thr={}:range={}:blur={}:coupling={}",
        thr1,
        thr2,
        thr3,
        range,
        if blur { "true" } else { "false" },
        if coupling { "true" } else { "false" }
    ));

    // Optional: add subtle ordered dithering to prevent re-banding on output
    if dither {
        // Use LUT to add subtle noise to smooth gradients
        // This adds ~1 LSB of dither noise
        filters.push(
            "lutyuv=y='val+random(1)*2-1':u='val+random(2)*1-0.5':v='val+random(3)*1-0.5'"
                .to_string(),
        );
    }

    let vf = filters.join(",");
    Ok(vf)
}
