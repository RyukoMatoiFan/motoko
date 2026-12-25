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
        Op::Blur { .. } | Op::FirstFrameBlur { .. } => OpMediaType::Universal,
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
        Op::Restore { name, .. }
            if matches!(name.as_str(), "rev_stabilize" | "rev_interpolate") =>
        {
            OpMediaType::VideoOnly
        }
        Op::Restore { .. } => OpMediaType::Universal,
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
pub fn op_name(op: &Op) -> &str {
    match op {
        Op::Restore { name, .. } => name,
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
    Restore {
        name: String,
        params: String,
    },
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
    }, // Rotate vertical strips (requires multi-pass)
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
    println!(
        "      pos: top/center/bottom/random/roaming  interval: seconds between jumps (roaming)"
    );
    println!("    overlay_image:path=logo.png:pos=center:opacity=0.9:scale=0.5 - Image overlay");
    println!(
        "      pos: top/bottom/center/top-left/top-right/bottom-left/bottom-right/random/roaming"
    );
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
    println!("    scramble:segments=3               - Rotate vertical strips");

    if !plugin_names.is_empty() {
        println!();
        println!("  [Restoration and plugins]");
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

// A colon starts a parameter only when followed by a key and '='.
// This keeps 16:9, timestamps and C:/path intact.
pub fn parse_params(raw: &str) -> Result<BTreeMap<String, String>> {
    let mut kv = BTreeMap::new();
    if raw.is_empty() {
        return Ok(kv);
    }
    let mut start = 0;
    for end in raw
        .match_indices(':')
        .filter_map(|(i, _)| {
            let (key, _) = raw[i + 1..].split_once('=')?;
            valid_key(key.trim()).then_some(i)
        })
        .chain(std::iter::once(raw.len()))
    {
        let (k, v) = raw[start..end]
            .split_once('=')
            .context("expected key=value")?;
        anyhow::ensure!(valid_key(k.trim()), "Invalid parameter name: {k}");
        kv.insert(k.trim().to_lowercase(), v.trim().to_owned());
        start = end + 1;
    }
    Ok(kv)
}

fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn parse_single_op(token: &str, plugin_names: &[&str]) -> Result<Op> {
    let (name, raw) = token.split_once(':').unwrap_or((token, ""));
    from_params(name.trim(), parse_params(raw)?, plugin_names)
}

pub fn from_params(name: &str, kv: BTreeMap<String, String>, plugin_names: &[&str]) -> Result<Op> {
    let name = name.to_lowercase();
    macro_rules! number {
        ($key:literal) => {
            kv.get($key)
                .map(|v| {
                    anyhow::ensure!(
                        v.parse::<f32>().is_ok_and(f32::is_finite),
                        "Invalid {} for {}: {}",
                        $key,
                        name,
                        v
                    );
                    v.parse()
                        .with_context(|| format!("Invalid {} for {}: {}", $key, name, v))
                })
                .transpose()?
        };
    }
    if name == "overlay_text" && kv.get("fontsize").is_some_and(|s| s != "random") {
        let _: Option<u32> = number!("fontsize");
    }
    if matches!(name.as_str(), "crop_ar" | "pad") {
        if let Some(ar) = kv.get("ar") {
            let (w, h) = ar.split_once(':').context("Expected width:height")?;
            anyhow::ensure!(
                [w, h]
                    .iter()
                    .all(|v| v.parse::<f32>().is_ok_and(|n| n.is_finite() && n > 0.0)),
                "Invalid aspect ratio {ar}"
            );
        }
    }
    match name.as_str() {
        "noise" => Ok(Op::Noise {
            kind: kv.get("kind").cloned().unwrap_or_else(|| "gauss".into()),
            strength: number!("strength").unwrap_or(12.0),
        }),
        "blur" => Ok(Op::Blur {
            kind: kv.get("kind").cloned().unwrap_or_else(|| "gauss".into()),
            sigma: number!("sigma").unwrap_or(1.2),
        }),
        "block" => Ok(Op::Block {
            factor: number!("factor").unwrap_or(8),
        }),
        "fps" => Ok(Op::Fps {
            fps: number!("fps").unwrap_or(8.0),
        }),
        "scale" => Ok(Op::Scale {
            w: number!("w").unwrap_or(512),
            h: number!("h").unwrap_or(512),
            mode: kv.get("mode").cloned().unwrap_or_else(|| "bicubic".into()),
        }),
        "h264" => Ok(Op::H264 {
            crf: number!("crf").unwrap_or(38),
            preset: kv
                .get("preset")
                .cloned()
                .unwrap_or_else(|| "veryfast".into()),
            gop: number!("gop"),
        }),

        // Visual quality effects
        "tmix" => Ok(Op::Tmix {
            frames: number!("frames").unwrap_or(5),
        }),
        "denoise" => Ok(Op::Denoise {
            strength: number!("strength").unwrap_or(4.0),
        }),
        "unsharp" => Ok(Op::Unsharp {
            amount: number!("amount").unwrap_or(2.0),
            radius: number!("radius").unwrap_or(5),
        }),
        "exposure_flicker" => Ok(Op::ExposureFlicker {
            amp: number!("amp").unwrap_or(0.12),
            freq: number!("freq").unwrap_or(0.8),
        }),
        "hue_shift" => Ok(Op::HueShift {
            degrees: number!("deg").unwrap_or(12.0),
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
                opacity: number!("opacity").unwrap_or(0.8),
                fontsize: kv.get("fontsize").cloned(),
                fontsize_min: number!("fontsize_min"),
                fontsize_max: number!("fontsize_max"),
                texts,
                interval: number!("interval"),
                visible: number!("visible"),
            })
        }
        "overlay_image" => Ok(Op::OverlayImage {
            path: kv
                .get("path")
                .cloned()
                .unwrap_or_else(|| "overlay.png".into()),
            pos: kv.get("pos").cloned().unwrap_or_else(|| "center".into()),
            opacity: number!("opacity").unwrap_or(0.9),
            scale: number!("scale").unwrap_or(1.0),
            interval: number!("interval"),
            visible: number!("visible"),
        }),

        // Resolution/AR effects
        "center_crop" => Ok(Op::CenterCrop {
            ratio: number!("ratio").unwrap_or(0.75),
        }),
        "crop_ar" => Ok(Op::CropAr {
            ar: kv.get("ar").cloned().unwrap_or_else(|| "16:9".into()),
        }),
        "pad" => Ok(Op::Pad {
            ar: kv.get("ar").cloned().unwrap_or_else(|| "1:1".into()),
        }),
        "ar_jitter" => Ok(Op::ArJitter {
            delta: number!("delta").unwrap_or(0.1),
            freq: number!("freq").unwrap_or(0.6),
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
            levels: number!("levels").unwrap_or(24),
        }),

        // Color grading
        "grade" => Ok(Op::Grade {
            contrast: number!("contrast").unwrap_or(1.0),
            saturation: number!("sat").unwrap_or(1.0),
            gamma: number!("gamma").unwrap_or(1.0),
        }),

        // Temporal effects
        "strobe" => Ok(Op::Strobe {
            keep_every: number!("keep_every").unwrap_or(3),
        }),
        "drop_frames" => Ok(Op::DropFrames {
            probability: number!("p").unwrap_or(0.1),
        }),
        "dupe_frames" => Ok(Op::DupeFrames {
            probability: number!("p").unwrap_or(0.1),
        }),
        "freeze" => Ok(Op::Freeze {
            every: number!("every").unwrap_or(18),
            hold: number!("hold").unwrap_or(12),
        }),
        "first_frame_blur" => Ok(Op::FirstFrameBlur {
            sigma: number!("sigma").unwrap_or(3.0),
        }),

        // Additional bad-dataset effects
        "brightness" => Ok(Op::Brightness {
            value: number!("value").unwrap_or(-0.3),
        }),
        "slowmo" => Ok(Op::Slowmo {
            factor: number!("factor").unwrap_or(2.0),
        }),
        "tpad" => Ok(Op::Tpad {
            mode: kv.get("mode").cloned().unwrap_or_else(|| "clone".into()),
            duration: number!("duration").unwrap_or(2.0),
            position: kv.get("pos").cloned().unwrap_or_else(|| "end".into()),
        }),
        "colormix" => Ok(Op::ColorMix {
            rr: number!("rr").unwrap_or(1.0),
            rg: number!("rg").unwrap_or(0.0),
            rb: number!("rb").unwrap_or(0.0),
            gr: number!("gr").unwrap_or(0.0),
            gg: number!("gg").unwrap_or(1.0),
            gb: number!("gb").unwrap_or(0.0),
            br: number!("br").unwrap_or(0.0),
            bg: number!("bg").unwrap_or(0.0),
            bb: number!("bb").unwrap_or(1.0),
        }),
        "scramble" => Ok(Op::Scramble {
            segments: number!("segments").unwrap_or(3),
        }),

        other => {
            // Check if this is a plugin
            let params = kv
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(":");
            if crate::restore::NAMES.contains(&other) {
                Ok(Op::Restore { name, params })
            } else if let Some(found) = plugin_names.iter().find(|n| n.eq_ignore_ascii_case(other))
            {
                Ok(Op::Plugin {
                    name: found.to_string(),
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
    let content =
        std::fs::read_to_string(path).with_context(|| format!("reading texts_file '{}'", path))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colons_and_paths() {
        let ops = parse_pipe(
            r"crop_ar:ar=16:9 | pad:ar=1:1 | overlay_text:text=12:30:opacity=0.4",
            &[],
        )
        .unwrap();
        assert!(
            matches!(&ops[..],[Op::CropAr{ar:a},Op::Pad{ar:b},Op::OverlayText{text,opacity,..}] if a=="16:9" && b=="1:1" && text=="12:30" && *opacity==0.4)
        );
        for separator in ["/", "\\"] {
            let path = ["C:", "dir", "logo.png"].join(separator);
            assert!(
                matches!(parse_single_op(&format!("overlay_image:path={path}:scale=2"),&[]).unwrap(),Op::OverlayImage{path:p,scale,..} if p==path && scale==2.0)
            );
        }
    }
    #[test]
    fn invalid_values_fail() {
        for token in [
            "noise:strength=oops",
            "fps:fps=NaN",
            "scale:w=-2",
            "h264:gop=3.1",
            "overlay_text:fontsize=huge",
            "pad:ar=1:0",
            "blur:sigma=",
            "unknown",
        ] {
            assert!(parse_pipe(token, &[]).is_err(), "{token}");
        }
    }
    #[test]
    fn names_and_compatibility() {
        assert!(
            matches!(parse_single_op("my-FX:scale=2",&["My-fx"]).unwrap(),Op::Plugin{name,params} if name=="My-fx" && params=="scale=2")
        );
        for name in ["freeze", "rev_stabilize", "rev_interpolate"] {
            assert_eq!(
                op_media_type(&parse_single_op(name, &[]).unwrap()),
                OpMediaType::VideoOnly
            );
        }
        assert_eq!(
            op_media_type(&parse_single_op("rev_denoise", &[]).unwrap()),
            OpMediaType::Universal
        );
    }
}
