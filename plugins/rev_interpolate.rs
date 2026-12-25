// Motoko Reverse Plugin: Frame Interpolation
//
// Counters: drop_frames, strobe, fps (low FPS / frame drops)
// Method:   FFmpeg minterpolate (motion-compensated interpolation)
//
// Usage:
//   motoko corrupt choppy.mp4 --out smooth/ --pipe "rev_interpolate:fps=30"
//   motoko corrupt strobed.mp4 --out smooth/ --pipe "rev_interpolate:fps=60:mode=mci"
//
// Params:
//   fps       - Target output framerate (default: 30)
//   mode      - Interpolation mode: mci | blend | dup (default: mci)
//   me        - Motion estimation: bidir | bilat (default: bilat)
//   mb_size   - Macroblock size for ME 4-16 (default: 16)
//   search    - Search parameter for ME 4-512 (default: 32)
//   vsbmc     - Variable-size block motion compensation true/false (default: true)

#[path = "common/rev_interpolate.rs"]
mod effect;
include!("common/ffmpeg.rs");
