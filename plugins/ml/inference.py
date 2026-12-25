"""
Motoko ML Reverse Plugins - Shared Inference Engine

Provides ONNX Runtime model loading, image I/O, video frame processing,
and tiling for large images. Used by all ml_* plugins.
"""

import os
import sys
import json
import re
import subprocess
from fractions import Fraction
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
        "scale": 4,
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

def _decode(path):
    img = cv2.imdecode(np.fromfile(path, dtype=np.uint8), cv2.IMREAD_UNCHANGED)
    if img is None:
        raise ValueError(f"Cannot read image: {path}")
    if img.ndim == 2:
        img = cv2.cvtColor(img, cv2.COLOR_GRAY2RGB)
    else:
        img = cv2.cvtColor(img, cv2.COLOR_BGRA2RGBA if img.shape[2] == 4 else cv2.COLOR_BGR2RGB)
    return img.astype(np.float32) / np.iinfo(img.dtype).max, img.dtype


def read_image(path):
    """Read normalized RGB or RGBA without passing paths through OpenCV."""
    return _decode(path)[0]


def write_image(path, img, dtype=np.uint8):
    ext = Path(path).suffix.lower()
    if ext != ".png":
        dtype = np.uint8
    pixels = np.rint(np.clip(img, 0, 1) * np.iinfo(dtype).max).astype(dtype)
    pixels = cv2.cvtColor(pixels, cv2.COLOR_RGBA2BGRA if pixels.shape[2] == 4 else cv2.COLOR_RGB2BGR)
    ok, encoded = cv2.imencode(ext, pixels)
    if not ok:
        raise ValueError(f"Cannot encode image: {path}")
    encoded.tofile(path)


def process_image(input_path, output_path, frame_processor, **kwargs):
    img, dtype = _decode(input_path)
    rgb = frame_processor(img[:, :, :3], **kwargs)
    if img.shape[2] == 4:
        alpha = cv2.resize(img[:, :, 3], rgb.shape[1::-1], interpolation=cv2.INTER_LINEAR)
        rgb = np.dstack((rgb, alpha))
    write_image(output_path, rgb, dtype)


def img_to_tensor(img):
    return img.transpose(2, 0, 1)[None]


def tensor_to_img(tensor):
    if tensor.ndim == 4:
        tensor = tensor[0]
    return tensor.transpose(1, 2, 0).astype(np.float32, copy=False)


def infer(session, *values):
    inputs = session.get_inputs()
    if len(inputs) != len(values):
        raise ValueError(f"Expected {len(inputs)} inputs, got {len(values)}")
    feed = {}
    for spec, value in zip(inputs, values):
        dtype = np.float16 if getattr(spec, "type", "") == "tensor(float16)" else np.float32
        feed[spec.name] = np.asarray(value, dtype=dtype)
    return tensor_to_img(session.run(None, feed)[0])


def scalar_input(spec, value):
    shape = getattr(spec, "shape", None)
    if shape is None:
        shape = [1, 1]
    return np.full([d if isinstance(d, int) and d > 0 else 1 for d in shape], value, np.float32)


def pad_to_multiple(img, multiple):
    h, w = img.shape[:2]
    bottom, right = -h % multiple, -w % multiple
    if bottom or right:
        img = np.pad(img, ((0, bottom), (0, right), (0, 0)), mode="reflect")
    return img, h, w


def _window(length, overlap, before, after):
    weights = np.ones(length, np.float32)
    if overlap:
        ramp = np.arange(1, overlap + 1, dtype=np.float32) / (overlap + 1)
        if before:
            weights[:overlap] = ramp
        if after:
            weights[-overlap:] = ramp[::-1]
    return weights


def process_tiled(img, session, tile_size=512, overlap=32, scale=1, multiple=16, extra_inputs=()):
    """Blend overlapping tiles and discard reflected pixels after inference."""
    if tile_size <= 0 or overlap < 0 or scale <= 0 or multiple <= 0:
        raise ValueError("Invalid tile geometry")
    overlap = min(overlap, tile_size // 2)
    step = tile_size - overlap
    h, w, channels = img.shape
    single = max(h, w) <= tile_size
    if not single:
        output = np.zeros((h * scale, w * scale, channels), np.float32)
        weights = np.zeros((h * scale, w * scale, 1), np.float32)

    for y in range(0, h, step):
        y_end = min(y + tile_size, h)
        for x in range(0, w, step):
            x_end = min(x + tile_size, w)
            tile = img[y:y_end, x:x_end]
            if not single:
                tile, _, _ = pad_to_multiple(tile, tile_size)
            tile, _, _ = pad_to_multiple(tile, multiple)
            result = infer(session, img_to_tensor(tile), *extra_inputs)
            expected = (tile.shape[0] * scale, tile.shape[1] * scale, channels)
            if result.shape != expected:
                raise ValueError(f"Model returned {result.shape}, expected {expected} for scale={scale}")
            oh, ow = (y_end - y) * scale, (x_end - x) * scale
            result = result[:oh, :ow]
            if single:
                return result
            wy = _window(oh, overlap * scale, y > 0, y_end < h)
            wx = _window(ow, overlap * scale, x > 0, x_end < w)
            weight = (wy[:, None] * wx[None, :])[:, :, None]
            region = np.s_[y*scale:y_end*scale, x*scale:x_end*scale]
            output[region] += result * weight
            weights[region] += weight
            if x_end == w:
                break
        if y_end == h:
            break
    return output / weights


def video_options(output_path, input_path):
    webm = Path(output_path).suffix.lower() == ".webm"
    codec = ["libvpx-vp9", "-b:v", "0"] if webm else ["libx264", "-preset", "fast"]
    audio = "copy"
    if webm and Path(input_path).suffix.lower() != ".webm":
        audio = "libopus"
    elif Path(output_path).suffix.lower() in {".mp4", ".mov", ".m4v"} and Path(input_path).suffix.lower() == ".webm":
        audio = "aac"
    return ["-c:v", *codec, "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", audio]


def _frames(stream, w, h):
    size = w * h * 3
    while True:
        data = stream.read(size)
        if not data:
            return
        if len(data) != size:
            raise RuntimeError("Truncated RGB24 frame")
        yield np.frombuffer(data, np.uint8).reshape(h, w, 3).astype(np.float32) / 255


def stream_video(input_path, output_path, transform, factor=1):
    """Decode and encode once. Inherit stderr so neither process blocks on diagnostics."""
    metadata = subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=width,height,avg_frame_rate,r_frame_rate", "-of", "json", input_path,
    ], stdin=subprocess.DEVNULL)
    info = json.loads(metadata)["streams"][0]
    w, h = info["width"], info["height"]
    fps = info["avg_frame_rate"]
    if fps in ("0/0", "0/1"):
        fps = info["r_frame_rate"]
    rate = Fraction(fps)
    if rate <= 0:
        raise ValueError("Invalid video frame rate")
    decode = ["ffmpeg", "-v", "error", "-xerror", "-noautorotate", "-i", input_path,
              "-map", "0:v:0", "-an", "-vf", f"fps={rate}", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"]
    with subprocess.Popen(decode, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as decoder:
        try:
            frames = iter(transform(_frames(decoder.stdout, w, h)))
            first = next(frames, None)
            if first is None:
                raise RuntimeError("No decoded video frames")
            out_h, out_w = first.shape[:2]
            encode = ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
                      "-s:v", f"{out_w}x{out_h}", "-framerate", str(rate * factor), "-i", "pipe:0",
                      "-i", input_path, "-map", "0:v:0", "-map", "1:a?",
                      "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                      *video_options(output_path, input_path), output_path]
            with subprocess.Popen(encode, stdin=subprocess.PIPE) as encoder:
                try:
                    frame = first
                    while frame is not None:
                        if frame.shape != (out_h, out_w, 3):
                            raise ValueError("Inconsistent output frame dimensions")
                        encoder.stdin.write(np.rint(np.clip(frame, 0, 1) * 255).astype(np.uint8).tobytes())
                        frame = next(frames, None)
                    encoder.stdin.close()
                    if encoder.wait():
                        raise subprocess.CalledProcessError(encoder.returncode, encode)
                except BaseException:
                    encoder.kill()
                    raise
            if decoder.wait():
                raise subprocess.CalledProcessError(decoder.returncode, decode)
        except BaseException:
            decoder.kill()
            raise


def process_video(input_path, output_path, frame_processor, **kwargs):
    def transform(frames):
        for frame in frames:
            yield frame_processor(frame, **kwargs)
    stream_video(input_path, output_path, transform)


def is_video(path):
    return Path(path).suffix.lower() in {".mp4", ".mov", ".mkv", ".webm", ".avi", ".m4v", ".ts", ".flv", ".wmv"}


def parse_params(params_str):
    result = {}
    for param in re.split(r":(?=\s*[\w-]+\s*=)", params_str or ""):
        if "=" in param:
            k, v = param.split("=", 1)
            result[k.strip()] = v.strip()
    return result
