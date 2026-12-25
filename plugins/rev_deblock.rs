// Motoko Reverse Plugin: Deblock (Compression Artifact Removal)
//
// Counters: h264 (heavy CRF), bitrate (low bitrate), posterize (banding)
// Method:   FFmpeg deblock/dering + deband + optional bilateral smoothing
//
// Usage:
//   motoko corrupt compressed.mp4 --out clean/ --pipe "rev_deblock:strength=strong"
//   motoko corrupt blocky.jpg --out clean/ --pipe "rev_deblock:strength=medium:deband=true"
//
// Params:
//   strength  - weak | medium | strong (default: medium)
//   deband    - Also apply debanding true/false (default: false)
//   dering    - Apply deringing true/false (default: true)
//   smooth    - Apply bilateral smoothing 0-5 (default: 0, disabled)

#[path = "common/rev_deblock.rs"]
mod effect;
include!("common/ffmpeg.rs");
