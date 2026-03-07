"""
Motoko ML Reverse Plugins - Shared Inference Engine

Provides ONNX Runtime model loading, image I/O, video frame processing,
and tiling for large images. Used by all ml_* plugins.
"""

import os
import sys
import json
import numpy as np
from pathlib import Path

try:
    import cv2
except ImportError:
    print("ERROR: opencv-python not installed. Run: pip install opencv-python", file=sys.stderr)
    sys.exit(1)

try:
    import onnxruntime as ort
except ImportError:
    print("ERROR: onnxruntime not installed. Run: pip install onnxruntime", file=sys.stderr)
    sys.exit(1)


# ---------------------------------------------------------------------------
# Constants
# ---------------------------------------------------------------------------

MODELS_DIR = Path(__file__).parent / "models"
MODELS_DIR.mkdir(exist_ok=True)


# ---------------------------------------------------------------------------
# Model Registry - known models with download URLs
# ---------------------------------------------------------------------------

MODEL_REGISTRY = {
    # Denoising
    "nafnet-denoise": {
        "filename": "nafnet_denoise_sidd.onnx",
        "url": None,  # User must supply or convert from PyTorch
        "task": "denoise",
        "input_size": None,  # Dynamic
        "channels": 3,
    },
    "swinir-denoise": {
        "filename": "swinir_denoise_color_15.onnx",
        "url": None,
        "task": "denoise",
        "input_size": None,
        "channels": 3,
    },
    # Super-Resolution
    "realesrgan-x4": {
        "filename": "realesrgan_x4plus.onnx",
        "url": None,
        "task": "upscale",
        "input_size": None,
        "channels": 3,
        "scale": 4,
    },
    "realesrgan-x2": {
        "filename": "realesrgan_x2plus.onnx",
        "url": None,
        "task": "upscale",
        "input_size": None,
        "channels": 3,
        "scale": 2,
    },
    # Deblurring
    "nafnet-deblur": {
        "filename": "nafnet_deblur_gopro.onnx",
        "url": None,
        "task": "deblur",
        "input_size": None,
        "channels": 3,
    },
    # JPEG Artifact Removal
    "fbcnn": {
        "filename": "fbcnn_color.onnx",
        "url": None,
        "task": "dejpeg",
        "input_size": None,
        "channels": 3,
    },
    # Frame Interpolation
    "rife-v4": {
        "filename": "rife_v4.6.onnx",
        "url": None,
        "task": "interpolate",
        "input_size": None,
        "channels": 3,
    },
    # All-in-one Restoration
    "swinir-restore": {
        "filename": "swinir_real_sr_x4.onnx",
        "url": None,
        "task": "restore",
        "input_size": None,
        "channels": 3,
    },
}


# ---------------------------------------------------------------------------
# ONNX Session Management
# ---------------------------------------------------------------------------

_session_cache = {}


def get_providers():
    """Get available ONNX Runtime execution providers, preferring GPU."""
    available = ort.get_available_providers()
    providers = []

    # Prefer GPU providers
    if "CUDAExecutionProvider" in available:
        providers.append("CUDAExecutionProvider")
    if "DmlExecutionProvider" in available:
        providers.append("DmlExecutionProvider")
    if "CoreMLExecutionProvider" in available:
        providers.append("CoreMLExecutionProvider")

    # Always fallback to CPU
    providers.append("CPUExecutionProvider")
    return providers


def load_model(model_path: str) -> ort.InferenceSession:
    """Load an ONNX model, with caching."""
    model_path = str(model_path)
    if model_path not in _session_cache:
        if not os.path.exists(model_path):
            raise FileNotFoundError(
                f"Model not found: {model_path}\n"
                f"Place ONNX model files in: {MODELS_DIR}\n"
                f"See plugins/ml/README.md for model download instructions."
            )

        opts = ort.SessionOptions()
        opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        opts.intra_op_num_threads = os.cpu_count() or 4

        session = ort.InferenceSession(
            model_path,
            sess_options=opts,
            providers=get_providers(),
        )
        _session_cache[model_path] = session
        provider_used = session.get_providers()[0]
        print(f"  [ML] Loaded {os.path.basename(model_path)} on {provider_used}", file=sys.stderr)

    return _session_cache[model_path]


def resolve_model_path(model_name: str) -> Path:
    """Resolve a model name to its file path."""
    # Direct path
    if os.path.exists(model_name):
        return Path(model_name)

    # Check registry
    if model_name in MODEL_REGISTRY:
        return MODELS_DIR / MODEL_REGISTRY[model_name]["filename"]

    # Check in models directory by filename
    candidate = MODELS_DIR / model_name
    if candidate.exists():
        return candidate

    candidate_onnx = MODELS_DIR / f"{model_name}.onnx"
    if candidate_onnx.exists():
        return candidate_onnx

    # Return registry path (will fail at load time with helpful message)
    if model_name in MODEL_REGISTRY:
        return MODELS_DIR / MODEL_REGISTRY[model_name]["filename"]

    return MODELS_DIR / f"{model_name}.onnx"


# ---------------------------------------------------------------------------
# Image I/O
# ---------------------------------------------------------------------------

def read_image(path: str) -> np.ndarray:
    """Read image as float32 RGB array [H, W, 3] in range [0, 1]."""
    img = cv2.imread(path, cv2.IMREAD_COLOR)
    if img is None:
        raise ValueError(f"Cannot read image: {path}")
    img = cv2.cvtColor(img, cv2.COLOR_BGR2RGB)
    return img.astype(np.float32) / 255.0


def write_image(path: str, img: np.ndarray):
    """Write float32 RGB array [H, W, 3] in range [0, 1] to file."""
    img = np.clip(img, 0, 1)
    img = (img * 255).astype(np.uint8)
    img = cv2.cvtColor(img, cv2.COLOR_RGB2BGR)
    cv2.imwrite(path, img)


def img_to_tensor(img: np.ndarray) -> np.ndarray:
    """Convert [H, W, C] float32 image to [1, C, H, W] tensor."""
    return np.transpose(img, (2, 0, 1))[np.newaxis, ...]


def tensor_to_img(tensor: np.ndarray) -> np.ndarray:
    """Convert [1, C, H, W] tensor to [H, W, C] float32 image."""
    if tensor.ndim == 4:
        tensor = tensor[0]
    return np.transpose(tensor, (1, 2, 0))


# ---------------------------------------------------------------------------
# Tiling for large images
# ---------------------------------------------------------------------------

def process_tiled(
    img: np.ndarray,
    session: ort.InferenceSession,
    tile_size: int = 512,
    overlap: int = 32,
    scale: int = 1,
) -> np.ndarray:
    """Process image in tiles to handle large resolutions.

    Args:
        img: Input image [H, W, C] float32
        session: ONNX inference session
        tile_size: Size of each tile
        overlap: Overlap between tiles for seamless blending
        scale: Output scale factor (e.g., 4 for 4x super-res)

    Returns:
        Processed image [H*scale, W*scale, C] float32
    """
    h, w, c = img.shape
    input_name = session.get_inputs()[0].name

    # If image fits in a single tile, process directly
    if h <= tile_size and w <= tile_size:
        tensor = img_to_tensor(img)
        result = session.run(None, {input_name: tensor})[0]
        return tensor_to_img(result)

    # Tiled processing
    out_h, out_w = h * scale, w * scale
    output = np.zeros((out_h, out_w, c), dtype=np.float32)
    weights = np.zeros((out_h, out_w, c), dtype=np.float32)

    step = tile_size - overlap

    for y in range(0, h, step):
        for x in range(0, w, step):
            # Extract tile with bounds checking
            y_end = min(y + tile_size, h)
            x_end = min(x + tile_size, w)
            y_start = max(0, y_end - tile_size)
            x_start = max(0, x_end - tile_size)

            tile = img[y_start:y_end, x_start:x_end]

            # Pad if needed
            th, tw = tile.shape[:2]
            if th < tile_size or tw < tile_size:
                padded = np.zeros((tile_size, tile_size, c), dtype=np.float32)
                padded[:th, :tw] = tile
                tile = padded

            # Inference
            tensor = img_to_tensor(tile)
            result = session.run(None, {input_name: tensor})[0]
            result = tensor_to_img(result)

            # Extract valid region
            result = result[: th * scale, : tw * scale]

            # Create blending weight (raised cosine window)
            wy = np.ones(th * scale, dtype=np.float32)
            wx = np.ones(tw * scale, dtype=np.float32)

            if y_start > 0:
                blend_len = min(overlap * scale, th * scale)
                wy[:blend_len] = np.linspace(0, 1, blend_len)
            if y_end < h:
                blend_len = min(overlap * scale, th * scale)
                wy[-blend_len:] = np.linspace(1, 0, blend_len)
            if x_start > 0:
                blend_len = min(overlap * scale, tw * scale)
                wx[:blend_len] = np.linspace(0, 1, blend_len)
            if x_end < w:
                blend_len = min(overlap * scale, tw * scale)
                wx[-blend_len:] = np.linspace(1, 0, blend_len)

            weight = (wy[:, None] * wx[None, :])[:, :, None]

            # Accumulate
            oy, ox = y_start * scale, x_start * scale
            oh, ow = result.shape[:2]
            output[oy : oy + oh, ox : ox + ow] += result * weight
            weights[oy : oy + oh, ox : ox + ow] += weight

    # Normalize
    mask = weights > 0
    output[mask] /= weights[mask]

    return output


# ---------------------------------------------------------------------------
# Video Processing
# ---------------------------------------------------------------------------

def process_video(
    input_path: str,
    output_path: str,
    frame_processor,
    **kwargs,
):
    """Process video frame-by-frame using a callback.

    Args:
        input_path: Input video path
        output_path: Output video path
        frame_processor: Callable(frame_rgb_float32) -> processed_rgb_float32
        **kwargs: Additional arguments passed to frame_processor
    """
    cap = cv2.VideoCapture(input_path)
    if not cap.isOpened():
        raise ValueError(f"Cannot open video: {input_path}")

    fps = cap.get(cv2.CAP_PROP_FPS)
    width = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
    height = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    total = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))

    # Determine output size from first frame
    ret, first_frame = cap.read()
    if not ret:
        raise ValueError("Cannot read first frame")

    first_rgb = cv2.cvtColor(first_frame, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
    processed = frame_processor(first_rgb, **kwargs)
    out_h, out_w = processed.shape[:2]

    # Initialize writer
    fourcc = cv2.VideoWriter_fourcc(*"mp4v")
    writer = cv2.VideoWriter(output_path, fourcc, fps, (out_w, out_h))

    # Write first processed frame
    out_bgr = cv2.cvtColor(
        np.clip(processed * 255, 0, 255).astype(np.uint8), cv2.COLOR_RGB2BGR
    )
    writer.write(out_bgr)

    # Process remaining frames
    frame_idx = 1
    while True:
        ret, frame = cap.read()
        if not ret:
            break

        rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
        processed = frame_processor(rgb, **kwargs)
        out_bgr = cv2.cvtColor(
            np.clip(processed * 255, 0, 255).astype(np.uint8), cv2.COLOR_RGB2BGR
        )
        writer.write(out_bgr)

        frame_idx += 1
        if frame_idx % 30 == 0:
            print(f"  [ML] Frame {frame_idx}/{total}", file=sys.stderr)

    cap.release()
    writer.release()

    # Re-mux with ffmpeg to get proper container + copy audio
    temp_path = output_path + ".tmp.mp4"
    os.rename(output_path, temp_path)

    import subprocess
    result = subprocess.run(
        [
            "ffmpeg", "-hide_banner", "-loglevel", "error",
            "-i", temp_path,
            "-i", input_path,
            "-map", "0:v", "-map", "1:a?",
            "-c:v", "libx264", "-crf", "18", "-preset", "fast",
            "-c:a", "copy",
            "-y", output_path,
        ],
        capture_output=True,
    )

    os.remove(temp_path)

    if result.returncode != 0:
        print(f"  [ML] FFmpeg remux warning: {result.stderr.decode()}", file=sys.stderr)


# ---------------------------------------------------------------------------
# Utility
# ---------------------------------------------------------------------------

def is_video(path: str) -> bool:
    """Check if path is a video file."""
    ext = Path(path).suffix.lower()
    return ext in {".mp4", ".mov", ".mkv", ".webm", ".avi"}


def pad_to_multiple(img: np.ndarray, multiple: int) -> tuple:
    """Pad image dimensions to be divisible by multiple.
    Returns (padded_img, original_h, original_w).
    """
    h, w = img.shape[:2]
    new_h = ((h + multiple - 1) // multiple) * multiple
    new_w = ((w + multiple - 1) // multiple) * multiple

    if new_h == h and new_w == w:
        return img, h, w

    padded = np.zeros((new_h, new_w, img.shape[2]), dtype=img.dtype)
    padded[:h, :w] = img
    # Reflect-pad edges for better border quality
    if new_h > h:
        padded[h:, :w] = img[h - 1 : h, :w]
    if new_w > w:
        padded[:h, w:] = img[:h, w - 1 : w]
    if new_h > h and new_w > w:
        padded[h:, w:] = img[h - 1, w - 1]

    return padded, h, w


def parse_params(params_str: str) -> dict:
    """Parse colon-separated key=value params into dict."""
    result = {}
    if not params_str:
        return result
    for param in params_str.split(":"):
        if "=" in param:
            k, v = param.split("=", 1)
            result[k.strip()] = v.strip()
    return result
