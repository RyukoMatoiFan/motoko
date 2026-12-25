// Motoko Reverse Plugin: ML Deblur
//
// Counters: blur (Gaussian blur / defocus / motion blur)
// Method:   NAFNet neural deblurring via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Usage:
//   motoko corrupt blurry.jpg --out sharp/ --pipe "ml_deblur"
//   motoko corrupt blurry.mp4 --out sharp/ --pipe "ml_deblur:model=nafnet-deblur"
//
// Params:
//   model     - nafnet-deblur (default: nafnet-deblur)
//   tile      - Tile size for large images (default: 512)

const SCRIPT: &str = "ml_deblur_infer.py";
include!("common/python.rs");
