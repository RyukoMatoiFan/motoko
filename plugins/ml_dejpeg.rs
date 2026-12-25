// Motoko Reverse Plugin: ML JPEG/Compression Artifact Removal
//
// Counters: h264 (heavy CRF), bitrate (low bitrate), posterize
// Method:   FBCNN (Flexible Blind Convolutional Neural Network) via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Usage:
//   motoko corrupt compressed.jpg --out clean/ --pipe "ml_dejpeg"
//   motoko corrupt blocky.mp4 --out clean/ --pipe "ml_dejpeg:qf=0.3"
//
// Params:
//   model     - fbcnn (default: fbcnn)
//   qf        - Quality factor hint 0.0-1.0, lower=more compressed (default: auto)
//   tile      - Tile size for large images (default: 512)

const SCRIPT: &str = "ml_dejpeg_infer.py";
include!("common/python.rs");
