// Motoko Reverse Plugin: Upscale (Super-Resolution)
//
// Counters: scale (downscale), block (pixelation)
// Method:   High-quality Lanczos upscaling with detail recovery
//
// Usage:
//   motoko corrupt small.jpg --out big/ --pipe "rev_upscale:factor=2"
//   motoko corrupt pixelated.mp4 --out clean/ --pipe "rev_upscale:w=1920:h=1080"
//
// Params:
//   factor    - Scale factor 2/3/4 (default: 2) — used if w/h not set
//   w         - Target width (0 = auto from h, default: 0)
//   h         - Target height (0 = auto from w, default: 0)
//   mode      - lanczos | bicubic | spline (default: lanczos)
//   sharpen   - Post-upscale sharpening 0-2.0 (default: 0.3)
//   deblock   - Apply deblocking before upscale true/false (default: true)

#[path = "common/rev_upscale.rs"]
mod effect;
include!("common/ffmpeg.rs");
