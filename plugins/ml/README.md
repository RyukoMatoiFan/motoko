# Motoko ML Reverse Plugins

Neural network-based restoration plugins that counter Motoko's corruption effects
using state-of-the-art image/video restoration models via ONNX Runtime.

## Quick Start

```bash
# 1. Install Python dependencies
pip install -r plugins/ml/requirements.txt

# 2. (Optional) Install GPU acceleration
pip install onnxruntime-gpu          # NVIDIA CUDA
# OR
pip install onnxruntime-directml     # Windows DirectX (AMD/Intel/NVIDIA)

# 3. Get ONNX models
python plugins/ml/setup.py --list     # See what's available
python plugins/ml/setup.py --convert  # Conversion instructions

# 4. Use ML plugins
motoko corrupt noisy.jpg --out clean/ --pipe "ml_denoise"
motoko corrupt small.jpg --out big/ --pipe "ml_upscale:model=realesrgan-x4"
```

## Available Plugins

| Plugin | Task | Default Model | Counters |
|--------|------|---------------|----------|
| `ml_denoise` | Denoising | NAFNet | `noise` |
| `ml_upscale` | Super-Resolution | Real-ESRGAN x4 | `scale`, `block` |
| `ml_deblur` | Deblurring | NAFNet | `blur` |
| `ml_dejpeg` | Artifact Removal | FBCNN | `h264`, `bitrate` |
| `ml_interpolate` | Frame Interpolation | RIFE v4 | `drop_frames`, `strobe` |
| `ml_restore` | Blind Restoration | SwinIR / FFmpeg fallback | Any |

## Models

Place ONNX model files in `plugins/ml/models/`. Expected filenames:

```
plugins/ml/models/
  nafnet_denoise_sidd.onnx      # NAFNet denoising
  nafnet_deblur_gopro.onnx      # NAFNet deblurring
  swinir_denoise_color_15.onnx  # SwinIR denoising
  swinir_real_sr_x4.onnx        # SwinIR real-world SR
  realesrgan_x4plus.onnx        # Real-ESRGAN 4x
  realesrgan_x2plus.onnx        # Real-ESRGAN 2x
  fbcnn_color.onnx              # FBCNN JPEG artifact removal
  rife_v4.6.onnx                # RIFE frame interpolation
```

Run `python plugins/ml/setup.py --convert` for detailed instructions on
converting PyTorch checkpoints to ONNX format.

## FFmpeg Fallback

The `ml_restore` plugin works even without ONNX models by falling back
to a multi-stage FFmpeg pipeline:

```bash
# This always works, no models needed
motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore:mode=ffmpeg"

# Customize FFmpeg stages
motoko corrupt img.jpg --out fixed/ --pipe "ml_restore:mode=ffmpeg:stages=denoise,deblock,sharpen,upscale"
```

## Architecture

```
plugins/
  ml_denoise.rs         # Rust plugin (compiled by Motoko)
  ml_upscale.rs         #   -> shells out to Python scripts
  ml_deblur.rs
  ml_dejpeg.rs
  ml_interpolate.rs
  ml_restore.rs
  ml/
    inference.py        # Shared ONNX inference engine
    ml_denoise_infer.py # Per-plugin inference scripts
    ml_upscale_infer.py
    ml_deblur_infer.py
    ml_dejpeg_infer.py
    ml_interpolate_infer.py
    ml_restore_infer.py
    setup.py            # Model management
    requirements.txt    # Python dependencies
    models/             # ONNX model files (user-supplied)
```

Each `.rs` plugin is a thin wrapper that:
1. Finds the Python interpreter
2. Calls the corresponding `_infer.py` script
3. Forwards input/output paths and parameters
4. Reports success/failure back to Motoko

The Python scripts use the shared `inference.py` module for:
- ONNX Runtime session management with GPU auto-detection
- Image I/O (read/write via OpenCV)
- Tiled processing for large images
- Video frame-by-frame processing with audio remux
