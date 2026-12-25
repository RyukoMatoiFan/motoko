// Motoko Reverse Plugin: Denoise
//
// Counters: noise (Gaussian noise injection)
// Method:   Non-Local Means (nlmeans) or hqdn3d temporal denoiser
//
// Usage:
//   motoko corrupt noisy.mp4 --out clean/ --pipe "rev_denoise:strength=7"
//   motoko corrupt noisy.jpg --out clean/ --pipe "rev_denoise:mode=nlmeans:strength=10"
//
// Params:
//   strength  - Denoising strength 1-20 (default: 7)
//   mode      - nlmeans | hqdn3d (default: nlmeans for images, hqdn3d for video)
//   patch     - NLMeans patch size (default: 7)
//   search    - NLMeans search window (default: 15)

#[path = "common/rev_denoise.rs"]
mod effect;
include!("common/ffmpeg.rs");
