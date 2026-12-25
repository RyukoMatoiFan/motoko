// Motoko Reverse Plugin: Stabilize (Deflicker + Normalize)
//
// Counters: exposure_flicker (brightness oscillation), brightness (static shift)
// Method:   FFmpeg deflicker + normalize for temporal exposure consistency
//
// Usage:
//   motoko corrupt flickery.mp4 --out stable/ --pipe "rev_stabilize"
//   motoko corrupt flickery.mp4 --out stable/ --pipe "rev_stabilize:size=10:mode=am"
//
// Params:
//   size      - Averaging window size for deflicker 2-100 (default: 5)
//   mode      - Deflicker mode: am (arithmetic mean) | gm (geometric) |
//               hm (harmonic) | qm (quadratic) | cm (cubic) | pm (power)
//               (default: am)
//   normalize - Also apply histogram normalization true/false (default: false)
//   strength  - Normalization smoothing 0-1000 (default: 0 = no temporal smooth)

#[path = "common/rev_stabilize.rs"]
mod effect;
include!("common/ffmpeg.rs");
