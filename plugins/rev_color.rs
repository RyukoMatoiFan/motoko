// Motoko Reverse Plugin: Color Correction
//
// Counters: hue_shift, grade, brightness, colormix (color cast/grading corruption)
// Method:   Inverse color transformations via eq, hue, colorbalance filters
//
// Usage:
//   motoko corrupt shifted.mp4 --out fixed/ --pipe "rev_color:hue=-12"
//   motoko corrupt dark.jpg --out fixed/ --pipe "rev_color:brightness=0.3:contrast=1.1"
//   motoko corrupt cast.mp4 --out fixed/ --pipe "rev_color:auto=true"
//
// Params:
//   hue        - Hue correction in degrees (default: 0, apply negative of original shift)
//   brightness - Brightness correction -1.0 to 1.0 (default: 0)
//   contrast   - Contrast correction 0.1-3.0 (default: 1.0)
//   saturation - Saturation correction 0.0-3.0 (default: 1.0)
//   gamma      - Gamma correction 0.1-3.0 (default: 1.0)
//   auto       - Auto white balance / normalize true/false (default: false)
//   rs/gs/bs   - Red/Green/Blue shadow correction (default: 0)
//   rh/gh/bh   - Red/Green/Blue highlight correction (default: 0)

#[path = "common/rev_color.rs"]
mod effect;
include!("common/ffmpeg.rs");
