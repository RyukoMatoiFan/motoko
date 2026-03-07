#!/usr/bin/env python3
"""
ML All-in-One Blind Restoration Inference Script
Called by ml_restore.rs plugin

Usage: python ml_restore_infer.py <input> <output> [params]

Models: swinir-restore, nafnet-denoise (used as general restorer)
Counters: Mixed/unknown corruption (blind restoration)

This is the "kitchen sink" restorer - handles unknown combinations
of noise, blur, compression artifacts, and downscaling.
"""

import sys
import os

sys.path.insert(0, os.path.dirname(__file__))

import numpy as np
from inference import (
    load_model, resolve_model_path, read_image, write_image,
    img_to_tensor, tensor_to_img, process_tiled, process_video,
    is_video, pad_to_multiple, parse_params, MODEL_REGISTRY,
)


def restore_frame(frame, session=None, tile_size=256, scale=1):
    """Restore a single frame using all-in-one model."""
    return process_tiled(frame, session, tile_size=tile_size, overlap=32, scale=scale)


def multi_stage_restore(input_path, output_path, params):
    """Multi-stage restoration pipeline for severe corruption.

    Stage 1: Denoise (if noise detected)
    Stage 2: Deblur/Sharpen
    Stage 3: Super-resolve (if downscaled)

    This uses FFmpeg filters as a lightweight fallback when
    ONNX models are not available.
    """
    import subprocess

    stages = params.get("stages", "denoise,sharpen,upscale").split(",")
    strength = float(params.get("strength", "1.0"))

    filters = []

    for stage in stages:
        stage = stage.strip()
        if stage == "denoise":
            # Non-local means denoising
            s = max(3, min(20, int(7 * strength)))
            filters.append(f"nlmeans=s={s}:p=7:r=15")
        elif stage == "sharpen":
            # Contrast-adaptive sharpening + unsharp
            amt = min(2.0, 0.5 * strength)
            filters.append(f"unsharp=5:5:{amt}")
            cas_s = min(1.0, 0.3 * strength)
            filters.append(f"cas={cas_s}")
        elif stage == "deblock":
            # Compression artifact removal
            filters.append("pp=ha/va/dr")
        elif stage == "deband":
            filters.append("deband=1thr=0.02:2thr=0.02:3thr=0.02:blur=true")
        elif stage == "upscale":
            factor = int(params.get("scale", "2"))
            filters.append(f"scale=iw*{factor}:ih*{factor}:flags=lanczos")
            filters.append("unsharp=5:5:0.3")

    if not filters:
        filters = ["nlmeans=s=7:p=7:r=15", "unsharp=5:5:0.8", "cas=0.4"]

    vf = ",".join(filters)

    cmd = [
        "ffmpeg", "-hide_banner", "-loglevel", "error",
        "-i", input_path,
        "-vf", vf,
    ]

    ext = os.path.splitext(input_path)[1].lower()
    if ext in (".mp4", ".mov", ".mkv", ".webm", ".avi"):
        cmd.extend(["-c:v", "libx264", "-crf", "18", "-preset", "slow", "-c:a", "copy"])
    else:
        cmd.extend(["-frames:v", "1"])

    cmd.extend(["-y", output_path])

    result = subprocess.run(cmd, capture_output=True)
    if result.returncode != 0:
        print(f"FFmpeg error: {result.stderr.decode()}", file=sys.stderr)
        sys.exit(2)


def main():
    if len(sys.argv) < 3:
        print("Usage: ml_restore_infer.py <input> <output> [key=val:key=val]", file=sys.stderr)
        sys.exit(1)

    input_path = sys.argv[1]
    output_path = sys.argv[2]
    params = parse_params(sys.argv[3] if len(sys.argv) > 3 else "")

    model_name = params.get("model", "swinir-restore")
    tile_size = int(params.get("tile", "256"))
    mode = params.get("mode", "auto")  # auto | ml | ffmpeg

    # Determine scale factor
    scale = 1
    if model_name in MODEL_REGISTRY:
        scale = MODEL_REGISTRY[model_name].get("scale", 1)
    scale = int(params.get("scale", str(scale)))

    # Try ML model first, fall back to FFmpeg pipeline
    model_path = resolve_model_path(model_name)

    if mode == "ffmpeg" or (mode == "auto" and not model_path.exists()):
        if mode == "auto":
            print(
                f"  [ML] Model not found ({model_path}), using FFmpeg fallback",
                file=sys.stderr,
            )
        multi_stage_restore(input_path, output_path, params)
        print(f"  [ML] Restored (FFmpeg): {output_path}", file=sys.stderr)
        return

    session = load_model(str(model_path))

    if is_video(input_path):
        process_video(
            input_path, output_path,
            restore_frame,
            session=session, tile_size=tile_size, scale=scale,
        )
    else:
        img = read_image(input_path)
        padded, orig_h, orig_w = pad_to_multiple(img, 16)
        result = process_tiled(padded, session, tile_size=tile_size, overlap=32, scale=scale)
        result = result[:orig_h * scale, :orig_w * scale]
        write_image(output_path, result)

    print(f"  [ML] Restored: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
