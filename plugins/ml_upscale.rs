// Motoko Reverse Plugin: ML Upscale (Super-Resolution)
//
// Counters: scale (downscale), block (pixelation)
// Method:   Real-ESRGAN or SwinIR neural super-resolution via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Usage:
//   motoko corrupt small.jpg --out big/ --pipe "ml_upscale"
//   motoko corrupt pixelated.mp4 --out clean/ --pipe "ml_upscale:model=realesrgan-x4:scale=4"
//
// Params:
//   model     - realesrgan-x4 | realesrgan-x2 | swinir-restore (default: realesrgan-x4)
//   scale     - Upscale factor 2 or 4 (default: auto from model)
//   tile      - Tile size for large images (default: 256)

const SCRIPT: &str = "ml_upscale_infer.py";
include!("common/python.rs");
