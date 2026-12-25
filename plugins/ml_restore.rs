// Motoko Reverse Plugin: ML All-in-One Blind Restoration
//
// Counters: Any combination of noise, blur, compression, downscaling
// Method:   SwinIR real-world SR / NAFNet as blind restorer via ONNX Runtime
//           Falls back to multi-stage FFmpeg pipeline when models unavailable
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Usage:
//   motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore"
//   motoko corrupt damaged.mp4 --out fixed/ --pipe "ml_restore:mode=ffmpeg"
//   motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore:stages=denoise,deblock,sharpen"
//
// Params:
//   model     - swinir-restore | nafnet-denoise (default: swinir-restore)
//   mode      - auto | ml | ffmpeg (default: auto — tries ML, falls back to FFmpeg)
//   scale     - Output scale factor (default: auto from model, typically 4 for SwinIR-SR)
//   tile      - Tile size for ML inference (default: 256)
//   strength  - Overall restoration strength for FFmpeg mode (default: 1.0)
//   stages    - FFmpeg pipeline stages: denoise,sharpen,deblock,deband,upscale
//               (default: denoise,sharpen,upscale)

const SCRIPT: &str = "ml_restore_infer.py";
include!("common/python.rs");
