// Motoko Reverse Plugin: Deband
//
// Counters: posterize (color banding / quantization)
// Method:   FFmpeg deband filter with optional dithering
//
// Usage:
//   motoko corrupt banded.mp4 --out smooth/ --pipe "rev_deband"
//   motoko corrupt banded.jpg --out smooth/ --pipe "rev_deband:range=32:blur=true"
//
// Params:
//   range     - Banding detection range 8-64 (default: 16)
//   blur      - Apply blur for smooth gradients true/false (default: true)
//   coupling  - Band detection coupling true/false (default: false)
//   thr1      - Threshold for 1st plane 0.0-0.1 (default: 0.02)
//   thr2      - Threshold for 2nd plane (default: 0.02)
//   thr3      - Threshold for 3rd plane (default: 0.02)
//   dither    - Add subtle dither to prevent re-banding true/false (default: true)

#[path = "common/rev_deband.rs"]
mod effect;
include!("common/ffmpeg.rs");
