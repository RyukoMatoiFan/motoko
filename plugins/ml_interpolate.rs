// Motoko Reverse Plugin: ML Frame Interpolation
//
// Counters: drop_frames, strobe, fps (low framerate)
// Method:   RIFE (Real-Time Intermediate Flow Estimation) via ONNX Runtime
//
// Requires: Python 3.8+, onnxruntime, opencv-python, numpy
//           pip install -r plugins/ml/requirements.txt
//
// Note: This plugin only works on VIDEO files (not images)
//
// Usage:
//   motoko corrupt choppy.mp4 --out smooth/ --pipe "ml_interpolate:factor=2"
//   motoko corrupt strobed.mp4 --out smooth/ --pipe "ml_interpolate:factor=4"
//
// Params:
//   model     - rife-v4 (default: rife-v4)
//   factor    - Frame rate multiplier 2/4/8 (default: 2)

const SCRIPT: &str = "ml_interpolate_infer.py";
include!("common/python.rs");
