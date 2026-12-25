// Motoko Reverse Plugin: Deblur (Sharpen)
//
// Counters: blur (Gaussian blur / defocus)
// Method:   Unsharp mask, CAS (Contrast Adaptive Sharpening), or combined
//
// Usage:
//   motoko corrupt blurry.mp4 --out sharp/ --pipe "rev_deblur:strength=1.5"
//   motoko corrupt blurry.jpg --out sharp/ --pipe "rev_deblur:mode=cas:strength=0.8"
//
// Params:
//   strength  - Sharpening strength 0.1-5.0 (default: 1.5)
//   mode      - unsharp | cas | combined (default: combined)
//   radius    - Unsharp mask radius in pixels (default: 5)
//   passes    - Number of sharpening passes (default: 1)

#[path = "common/rev_deblur.rs"]
mod effect;
include!("common/ffmpeg.rs");
