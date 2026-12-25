// Motoko Reverse Plugin: ML Denoise
//
// Counters: noise (Gaussian noise injection)
// Method:   NAFNet or SwinIR neural network denoising via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Models:   Place ONNX models in plugins/ml/models/
//           See: python plugins/ml/setup.py --convert
//
// Usage:
//   motoko corrupt noisy.jpg --out clean/ --pipe "ml_denoise"
//   motoko corrupt noisy.mp4 --out clean/ --pipe "ml_denoise:model=swinir-denoise"
//
// Params:
//   model     - nafnet-denoise | swinir-denoise (default: nafnet-denoise)
//   tile      - Tile size for large images (default: 512)

const SCRIPT: &str = "ml_denoise_infer.py";
include!("common/python.rs");
