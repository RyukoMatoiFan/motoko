#!/usr/bin/env python3
"""
ML Super-Resolution Inference Script
Called by ml_upscale.rs plugin

Usage: python ml_upscale_infer.py <input> <output> [params]

Models: realesrgan-x4, realesrgan-x2, swinir-restore
Counters: scale (downscale), block (pixelation)
"""

import sys
import os

sys.path.insert(0, os.path.dirname(__file__))

from inference import (
    load_model, resolve_model_path, read_image, write_image,
    img_to_tensor, tensor_to_img, process_tiled, process_video,
    is_video, pad_to_multiple, parse_params, MODEL_REGISTRY,
)


def upscale_frame(frame, session=None, tile_size=256, scale=4):
    """Upscale a single frame."""
    return process_tiled(frame, session, tile_size=tile_size, overlap=16, scale=scale)


def main():
    if len(sys.argv) < 3:
        print("Usage: ml_upscale_infer.py <input> <output> [key=val:key=val]", file=sys.stderr)
        sys.exit(1)

    input_path = sys.argv[1]
    output_path = sys.argv[2]
    params = parse_params(sys.argv[3] if len(sys.argv) > 3 else "")

    model_name = params.get("model", "realesrgan-x4")
    tile_size = int(params.get("tile", "256"))

    # Determine scale from model
    scale = 4
    if model_name in MODEL_REGISTRY:
        scale = MODEL_REGISTRY[model_name].get("scale", 4)
    if "x2" in model_name:
        scale = 2
    # Allow explicit override
    scale = int(params.get("scale", str(scale)))

    model_path = resolve_model_path(model_name)
    session = load_model(str(model_path))

    if is_video(input_path):
        process_video(
            input_path, output_path,
            upscale_frame,
            session=session, tile_size=tile_size, scale=scale,
        )
    else:
        img = read_image(input_path)
        padded, orig_h, orig_w = pad_to_multiple(img, 4)
        result = process_tiled(padded, session, tile_size=tile_size, overlap=16, scale=scale)
        result = result[:orig_h * scale, :orig_w * scale]
        write_image(output_path, result)

    print(f"  [ML] Upscaled {scale}x: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
