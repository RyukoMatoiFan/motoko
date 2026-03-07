use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

/// Media type compatibility for operations
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpMediaType {
    /// Works on both images and videos (per-frame effects)
    Universal,
    /// Only works on videos (temporal effects)
    VideoOnly,
    /// Only works on images (not applicable to video)
    #[allow(dead_code)]
    ImageOnly,
}

/// Returns the media type compatibility for an operation
pub fn op_media_type(op: &Op) -> OpMediaType {
    match op {
        // Universal ops (work on both images and videos)
        Op::Noise { .. } => OpMediaType::Universal,
        Op::Blur { .. } => OpMediaType::Universal,
        Op::Block { .. } => OpMediaType::Universal,
        Op::Scale { .. } => OpMediaType::Universal,
        Op::Unsharp { .. } => OpMediaType::Universal,
        Op::HueShift { .. } => OpMediaType::Universal,
        Op::OverlayText { .. } => OpMediaType::Universal,
        Op::OverlayImage { .. } => OpMediaType::Universal,
        Op::CenterCrop { .. } => OpMediaType::Universal,
        Op::CropAr { .. } => OpMediaType::Universal,
        Op::Pad { .. } => OpMediaType::Universal,
        Op::Posterize { .. } => OpMediaType::Universal,
        Op::Grade { .. } => OpMediaType::Universal,
        Op::Brightness { .. } => OpMediaType::Universal,
        Op::ColorMix { .. } => OpMediaType::Universal,
        Op::PixFmt { .. } => OpMediaType::Universal,
        Op::Plugin { .. } => OpMediaType::Universal,

        // Video-only ops (temporal/codec effects)
        Op::Fps { .. } => OpMediaType::VideoOnly,
        Op::H264 { .. } => OpMediaType::VideoOnly,
        Op::Tmix { .. } => OpMediaType::VideoOnly,
        Op::Denoise { .. } => OpMediaType::VideoOnly, // hqdn3d is temporal
        Op::ExposureFlicker { .. } => OpMediaType::VideoOnly,
        Op::ArJitter { .. } => OpMediaType::VideoOnly,
        Op::Bitrate { .. } => OpMediaType::VideoOnly,
        Op::Strobe { .. } => OpMediaType::VideoOnly,
        Op::DropFrames { .. } => OpMediaType::VideoOnly,
        Op::DupeFrames { .. } => OpMediaType::VideoOnly,
        Op::Freeze { .. } => OpMediaType::VideoOnly,
        Op::FirstFrameBlur { .. } => OpMediaType::VideoOnly,
        Op::Slowmo { .. } => OpMediaType::VideoOnly,
        Op::Tpad { .. } => OpMediaType::VideoOnly,
        Op::Scramble { .. } => OpMediaType::VideoOnly,
    }
}

/// Returns a human-readable description of why an op is incompatible
pub fn op_incompatibility_reason(op: &Op, is_video: bool) -> Option<String> {
    let media_type = op_media_type(op);

    match (media_type, is_video) {
        (OpMediaType::VideoOnly, false) => {
            let op_name = op_name(op);
            Some(format!(
                "'{}' is a video-only operation (requires temporal/multi-frame processing) and cannot be applied to static images",
                op_name
            ))
        }
        (OpMediaType::ImageOnly, true) => {
            let op_name = op_name(op);
            Some(format!(
                "'{}' is an image-only operation and cannot be applied to videos",
                op_name
            ))
        }
        _ => None,
    }
}

/// Returns the name of an operation
pub fn op_name(op: &Op) -> &'static str {
    match op {
        Op::Noise { .. } => "noise",
        Op::Blur { .. } => "blur",
        Op::Block { .. } => "block",
        Op::Fps { .. } => "fps",
        Op::Scale { .. } => "scale",
        Op::H264 { .. } => "h264",
        Op::Plugin { .. } => "plugin",
        Op::Tmix { .. } => "tmix",
        Op::Denoise { .. } => "denoise",
        Op::Unsharp { .. } => "unsharp",
        Op::ExposureFlicker { .. } => "exposure_flicker",
        Op::HueShift { .. } => "hue_shift",
        Op::OverlayText { .. } => "overlay_text",
        Op::OverlayImage { .. } => "overlay_image",
        Op::CenterCrop { .. } => "center_crop",
        Op::CropAr { .. } => "crop_ar",
        Op::Pad { .. } => "pad",
        Op::ArJitter { .. } => "ar_jitter",
        Op::Bitrate { .. } => "bitrate",
        Op::PixFmt { .. } => "pixfmt",
        Op::Posterize { .. } => "posterize",
        Op::Grade { .. } => "grade",
        Op::Strobe { .. } => "strobe",
        Op::DropFrames { .. } => "drop_frames",
        Op::DupeFrames { .. } => "dupe_frames",
        Op::Freeze { .. } => "freeze",
        Op::FirstFrameBlur { .. } => "first_frame_blur",
        Op::Brightness { .. } => "brightness",
        Op::Slowmo { .. } => "slowmo",
        Op::Tpad { .. } => "tpad",
        Op::ColorMix { .. } => "colormix",
        Op::Scramble { .. } => "scramble",
    }
}

#[derive(Debug, Clone)]
pub enum Op {
    // Basic effects (existing)
    Noise {
        #[allow(dead_code)]
        kind: String,
        strength: f32,
    },
    Blur {
        #[allow(dead_code)]
        kind: String,
        sigma: f32,
    },
    Block {
        factor: u32,
    },
    Fps {
        fps: f32,
    },
    Scale {
        w: u32,
        h: u32,
        mode: String,
    },
    H264 {
        crf: u32,
        preset: String,
        gop: Option<u32>,
    },
    Plugin {
        name: String,
        params: String,
    },

    // Visual quality effects (new)
    Tmix {
        frames: u32,
    }, // A2: temporal averaging blur
    Denoise {
        strength: f32,
    }, // A4: hqdn3d denoiser
    Unsharp {
        amount: f32,
        radius: u32,
    }, // A5: sharpening/halos
    ExposureFlicker {
        amp: f32,
        freq: f32,
    }, // A6: brightness oscillation
    HueShift {
        degrees: f32,
    }, // A7: color shift
    OverlayText {
        text: String,
        pos: String,
        opacity: f32,
        fontsize: Option<String>,
        fontsize_min: Option<u32>,
        fontsize_max: Option<u32>,
        texts: Vec<String>,
        interval: Option<f32>,
        visible: Option<f32>,
    }, // A9: watermark
    OverlayImage {
        path: String,
        pos: String,
        #[allow(dead_code)]
        opacity: f32,
        scale: f32,
        interval: Option<f32>,
        visible: Option<f32>,
    }, // D2: image overlay (props, watermarks)

    // Resolution/AR effects (new)
    CenterCrop {
        ratio: f32,
    }, // B5: center crop
    CropAr {
        ar: String,
    }, // B3: crop to aspect ratio
    Pad {
        ar: String,
    }, // A8: letterbox padding
    ArJitter {
        delta: f32,
        freq: f32,
    }, // B4: AR instability

    // Codec effects (new)
    Bitrate {
        vb: String,
        maxrate: String,
        bufsize: String,
    }, // C2: bitrate cap
    PixFmt {
        fmt: String,
    }, // C3: pixel format
    Posterize {
        levels: u32,
    }, // C4: banding

    // Color grading (new)
    Grade {
        contrast: f32,
        saturation: f32,
        gamma: f32,
    }, // D4: style contamination

    // Temporal effects (new)
    Strobe {
        keep_every: u32,
    }, // E7: micro-action collapse
    DropFrames {
        probability: f32,
    }, // E4: frame drop jitter
    DupeFrames {
        probability: f32,
    }, // E5: frame dupe jitter
    Freeze {
        every: u32,
        hold: u32,
    }, // E3: freeze holds
    FirstFrameBlur {
        sigma: f32,
    }, // E8: I2V first frame corruption

    // Additional effects for full parity with bad-dataset generators
    Brightness {
        value: f32,
    }, // Static brightness adjustment (-1.0 to 1.0)
    Slowmo {
        factor: f32,
    }, // Time stretch (2.0 = 2x slower)
    Tpad {
        mode: String,     // "clone" or "black"
        duration: f32,    // seconds to add
        position: String, // "start" or "end"
    }, // Frozen frame padding
    ColorMix {
        rr: f32,
        rg: f32,
        rb: f32,
        gr: f32,
        gg: f32,
        gb: f32,
        br: f32,
        bg: f32,
        bb: f32,
    }, // Color channel mixer for color cast
    Scramble {
        segments: u32,
    }, // Shuffle video into N segments (requires multi-pass)
}

pub fn print_supported_ops(plugin_names: &[&str]) -> Result<()> {
    println!("Built-in ops:");
    println!();

    println!("  [Basic Effects]");
    println!("    noise:kind=gauss:strength=12      - Add sensor noise/grain");
    println!("    blur:kind=gauss:sigma=1.2         - Gaussian blur (defocus)");
    println!("    block:factor=8                    - Pixelation/blockiness");
    println!("    fps:fps=8                         - Change framerate");
    println!(
        "    scale:w=512:h=512:mode=bicubic    - Resize (modes: nearest/bilinear/bicubic/lanczos)"
    );
    println!("    h264:crf=38:preset=veryfast:gop=240 - H264 re-encode");
    println!();

    println!("  [Visual Quality Effects]");
    println!("    tmix:frames=5                     - Temporal averaging blur (motion smear)");
    println!("    denoise:strength=4                - Aggressive denoise (plastic look)");
    println!("    unsharp:amount=2.0:radius=5       - Over-sharpening/halos");
    println!("    exposure_flicker:amp=0.12:freq=0.8 - Auto-exposure pumping");
    println!("    hue_shift:deg=12                  - White balance/color shift");
    println!("    overlay_text:text=DEMO:pos=bottom:opacity=0.85 - Watermark/subtitle");
    println!("      pos: top/center/bottom/random/roaming  interval: seconds between jumps (roaming)");
    println!("    overlay_image:path=logo.png:pos=center:opacity=0.9:scale=0.5 - Image overlay");
    println!("      pos: top/bottom/center/top-left/top-right/bottom-left/bottom-right/random/roaming");
    println!();

    println!("  [Resolution/AR Effects]");
    println!("    center_crop:ratio=0.75            - Center crop (composition loss)");
    println!("    crop_ar:ar=16:9                   - Crop to aspect ratio");
    println!("    pad:ar=1:1                        - Letterbox padding");
    println!("    ar_jitter:delta=0.1:freq=0.6      - AR instability (I2V poison)");
    println!();

    println!("  [Codec Effects]");
    println!("    bitrate:vb=350k:maxrate=400k:bufsize=800k - Bitrate cap");
    println!("    pixfmt:fmt=yuv420p                - Force pixel format");
    println!("    posterize:levels=24               - Banding/posterization");
    println!();

    println!("  [Color Grading]");
    println!("    grade:contrast=1.2:sat=1.3:gamma=0.9 - Color grade lock");
    println!();

    println!("  [Temporal Effects (video)]");
    println!("    strobe:keep_every=3               - Keep every Nth frame (strobing)");
    println!("    drop_frames:p=0.12                - Random frame drops");
    println!("    dupe_frames:p=0.10                - Random frame duplicates");
    println!("    freeze:every=18:hold=12           - Freeze holds (slow-mo bias)");
    println!("    first_frame_blur:sigma=3.0        - Blur first frame (I2V corruption)");
    println!();

    println!("  [Additional Bad-Dataset Effects]");
    println!("    brightness:value=-0.4             - Static brightness adjustment (-1 to 1)");
    println!("    slowmo:factor=2.0                 - Time stretch (2.0 = half speed)");
    println!("    tpad:mode=clone:duration=2:pos=end - Frozen frame padding");
    println!(
        "    colormix:rr=0.6:rg=0.1:rb=0.1:gr=0.1:gg=0.6:gb=0.1:br=0.1:bg=0.1:bb=0.6 - Color cast"
    );
    println!("    scramble:segments=3               - Shuffle video into N segments");

    if !plugin_names.is_empty() {
        println!();
        println!("  [User Plugins]");
        for name in plugin_names {
            println!("    {}:<params>", name);
        }
    } else {
        println!();
        println!("No user plugins found.");
        println!("Add .rs files to ./plugins/ to create custom ops.");
    }
    Ok(())
}

/// Parse pipe string: "op:k=v:k=v | op:k=v"
pub fn parse_pipe(s: &str, plugin_names: &[&str]) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    for raw in s.split('|') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        ops.push(parse_single_op(token, plugin_names)?);
    }
    if ops.is_empty() {
        bail!("No ops parsed from --pipe");
    }
    Ok(ops)
}

fn parse_single_op(token: &str, plugin_names: &[&str]) -> Result<Op> {
    let raw_parts: Vec<&str> = token
        .split(':')
        .map(|x| x.trim())
        .filter(|x| !x.is_empty())
        .collect();
    // Rejoin Windows drive-letter paths (e.g. "texts_file=G" + "/path" -> "texts_file=G:/path")
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw_parts.len() {
        if i + 1 < raw_parts.len() {
            if let Some((_, v)) = raw_parts[i].split_once('=') {
                if v.len() == 1
                    && v.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
                    && raw_parts[i + 1].starts_with('/')
                {
                    parts.push(format!("{}:{}", raw_parts[i], raw_parts[i + 1]));
                    i += 2;
                    continue;
                }
            }
        }
        parts.push(raw_parts[i].to_string());
        i += 1;
    }
    let name = parts
        .get(0)
        .ok_or_else(|| anyhow::anyhow!("empty op"))?
        .to_lowercase();
    let mut kv = BTreeMap::<String, String>::new();
    for p in parts.iter().skip(1) {
        let Some((k, v)) = p.split_once('=') else {
            bail!("Bad param '{}', expected k=v", p);
        };
        kv.insert(k.trim().to_lowercase(), v.trim().to_string());
    }

    match name.as_str() {
        "noise" => Ok(Op::Noise {
            kind: kv.get("kind").cloned().unwrap_or_else(|| "gauss".into()),
            strength: kv
                .get("strength")
                .and_then(|v| v.parse().ok())
                .unwrap_or(12.0),
        }),
        "blur" => Ok(Op::Blur {
            kind: kv.get("kind").cloned().unwrap_or_else(|| "gauss".into()),
            sigma: kv.get("sigma").and_then(|v| v.parse().ok()).unwrap_or(1.2),
        }),
        "block" => Ok(Op::Block {
            factor: kv.get("factor").and_then(|v| v.parse().ok()).unwrap_or(8),
        }),
        "fps" => Ok(Op::Fps {
            fps: kv.get("fps").and_then(|v| v.parse().ok()).unwrap_or(8.0),
        }),
        "scale" => Ok(Op::Scale {
            w: kv.get("w").and_then(|v| v.parse().ok()).unwrap_or(512),
            h: kv.get("h").and_then(|v| v.parse().ok()).unwrap_or(512),
            mode: kv.get("mode").cloned().unwrap_or_else(|| "bicubic".into()),
        }),
        "h264" => Ok(Op::H264 {
            crf: kv.get("crf").and_then(|v| v.parse().ok()).unwrap_or(38),
            preset: kv
                .get("preset")
                .cloned()
                .unwrap_or_else(|| "veryfast".into()),
            gop: kv.get("gop").and_then(|v| v.parse().ok()),
        }),

        // Visual quality effects
        "tmix" => Ok(Op::Tmix {
            frames: kv.get("frames").and_then(|v| v.parse().ok()).unwrap_or(5),
        }),
        "denoise" => Ok(Op::Denoise {
            strength: kv
                .get("strength")
                .and_then(|v| v.parse().ok())
                .unwrap_or(4.0),
        }),
        "unsharp" => Ok(Op::Unsharp {
            amount: kv.get("amount").and_then(|v| v.parse().ok()).unwrap_or(2.0),
            radius: kv.get("radius").and_then(|v| v.parse().ok()).unwrap_or(5),
        }),
        "exposure_flicker" => Ok(Op::ExposureFlicker {
            amp: kv.get("amp").and_then(|v| v.parse().ok()).unwrap_or(0.12),
            freq: kv.get("freq").and_then(|v| v.parse().ok()).unwrap_or(0.8),
        }),
        "hue_shift" => Ok(Op::HueShift {
            degrees: kv.get("deg").and_then(|v| v.parse().ok()).unwrap_or(12.0),
        }),
        "overlay_text" => {
            // Load text pool from file if texts_file is specified
            let texts = if let Some(path) = kv.get("texts_file") {
                load_texts_file(path)?
            } else {
                vec![]
            };
            Ok(Op::OverlayText {
                text: kv.get("text").cloned().unwrap_or_else(|| "SAMPLE".into()),
                pos: kv.get("pos").cloned().unwrap_or_else(|| "bottom".into()),
                opacity: kv
                    .get("opacity")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.8),
                fontsize: kv.get("fontsize").cloned(),
                fontsize_min: kv.get("fontsize_min").and_then(|v| v.parse().ok()),
                fontsize_max: kv.get("fontsize_max").and_then(|v| v.parse().ok()),
                texts,
                interval: kv.get("interval").and_then(|v| v.parse().ok()),
                visible: kv.get("visible").and_then(|v| v.parse().ok()),
            })
        }
        "overlay_image" => Ok(Op::OverlayImage {
            path: kv
                .get("path")
                .cloned()
                .unwrap_or_else(|| "overlay.png".into()),
            pos: kv.get("pos").cloned().unwrap_or_else(|| "center".into()),
            opacity: kv
                .get("opacity")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.9),
            scale: kv.get("scale").and_then(|v| v.parse().ok()).unwrap_or(1.0),
            interval: kv.get("interval").and_then(|v| v.parse().ok()),
            visible: kv.get("visible").and_then(|v| v.parse().ok()),
        }),

        // Resolution/AR effects
        "center_crop" => Ok(Op::CenterCrop {
            ratio: kv.get("ratio").and_then(|v| v.parse().ok()).unwrap_or(0.75),
        }),
        "crop_ar" => Ok(Op::CropAr {
            ar: kv.get("ar").cloned().unwrap_or_else(|| "16:9".into()),
        }),
        "pad" => Ok(Op::Pad {
            ar: kv.get("ar").cloned().unwrap_or_else(|| "1:1".into()),
        }),
        "ar_jitter" => Ok(Op::ArJitter {
            delta: kv.get("delta").and_then(|v| v.parse().ok()).unwrap_or(0.1),
            freq: kv.get("freq").and_then(|v| v.parse().ok()).unwrap_or(0.6),
        }),

        // Codec effects
        "bitrate" => Ok(Op::Bitrate {
            vb: kv.get("vb").cloned().unwrap_or_else(|| "500k".into()),
            maxrate: kv.get("maxrate").cloned().unwrap_or_else(|| "600k".into()),
            bufsize: kv.get("bufsize").cloned().unwrap_or_else(|| "1200k".into()),
        }),
        "pixfmt" => Ok(Op::PixFmt {
            fmt: kv.get("fmt").cloned().unwrap_or_else(|| "yuv420p".into()),
        }),
        "posterize" => Ok(Op::Posterize {
            levels: kv.get("levels").and_then(|v| v.parse().ok()).unwrap_or(24),
        }),

        // Color grading
        "grade" => Ok(Op::Grade {
            contrast: kv
                .get("contrast")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1.0),
            saturation: kv.get("sat").and_then(|v| v.parse().ok()).unwrap_or(1.0),
            gamma: kv.get("gamma").and_then(|v| v.parse().ok()).unwrap_or(1.0),
        }),

        // Temporal effects
        "strobe" => Ok(Op::Strobe {
            keep_every: kv
                .get("keep_every")
                .and_then(|v| v.parse().ok())
                .unwrap_or(3),
        }),
        "drop_frames" => Ok(Op::DropFrames {
            probability: kv.get("p").and_then(|v| v.parse().ok()).unwrap_or(0.1),
        }),
        "dupe_frames" => Ok(Op::DupeFrames {
            probability: kv.get("p").and_then(|v| v.parse().ok()).unwrap_or(0.1),
        }),
        "freeze" => Ok(Op::Freeze {
            every: kv.get("every").and_then(|v| v.parse().ok()).unwrap_or(18),
            hold: kv.get("hold").and_then(|v| v.parse().ok()).unwrap_or(12),
        }),
        "first_frame_blur" => Ok(Op::FirstFrameBlur {
            sigma: kv.get("sigma").and_then(|v| v.parse().ok()).unwrap_or(3.0),
        }),

        // Additional bad-dataset effects
        "brightness" => Ok(Op::Brightness {
            value: kv.get("value").and_then(|v| v.parse().ok()).unwrap_or(-0.3),
        }),
        "slowmo" => Ok(Op::Slowmo {
            factor: kv.get("factor").and_then(|v| v.parse().ok()).unwrap_or(2.0),
        }),
        "tpad" => Ok(Op::Tpad {
            mode: kv.get("mode").cloned().unwrap_or_else(|| "clone".into()),
            duration: kv
                .get("duration")
                .and_then(|v| v.parse().ok())
                .unwrap_or(2.0),
            position: kv.get("pos").cloned().unwrap_or_else(|| "end".into()),
        }),
        "colormix" => Ok(Op::ColorMix {
            rr: kv.get("rr").and_then(|v| v.parse().ok()).unwrap_or(1.0),
            rg: kv.get("rg").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            rb: kv.get("rb").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            gr: kv.get("gr").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            gg: kv.get("gg").and_then(|v| v.parse().ok()).unwrap_or(1.0),
            gb: kv.get("gb").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            br: kv.get("br").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            bg: kv.get("bg").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            bb: kv.get("bb").and_then(|v| v.parse().ok()).unwrap_or(1.0),
        }),
        "scramble" => Ok(Op::Scramble {
            segments: kv.get("segments").and_then(|v| v.parse().ok()).unwrap_or(3),
        }),

        other => {
            // Check if this is a plugin
            if plugin_names.contains(&other) {
                // Reconstruct params as key=value pairs
                let params = parts
                    .iter()
                    .skip(1)
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(":");
                Ok(Op::Plugin {
                    name: other.to_string(),
                    params,
                })
            } else {
                bail!(
                    "Unknown op '{}'. Run `motoko ops` to see available ops.",
                    other
                )
            }
        }
    }
}

/// Load watermark texts from a file (one per line, blank lines and # comments skipped)
fn load_texts_file(path: &str) -> Result<Vec<String>> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("reading texts_file '{}'", path))?;
    let texts: Vec<String> = content
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if texts.is_empty() {
        bail!("texts_file '{}' contains no entries", path);
    }
    Ok(texts)
}
