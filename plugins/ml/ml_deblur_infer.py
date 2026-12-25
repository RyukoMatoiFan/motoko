#!/usr/bin/env python3
"""
ML Deblurring Inference Script
Called by ml_deblur.rs plugin

Usage: python ml_deblur_infer.py <input> <output> [params]

Models: nafnet-deblur
Counters: blur (Gaussian blur / defocus / motion blur)
"""

import sys
import os

sys.path.insert(0, os.path.dirname(__file__))

from inference import (
    load_model, resolve_model_path, process_image,
    process_tiled, process_video,
    is_video, parse_params,
)


def deblur_frame(frame, session=None, tile_size=512):
    """Deblur a single frame."""
    return process_tiled(frame, session, tile_size=tile_size, overlap=32, scale=1)


def main():
    if len(sys.argv) < 3:
        print("Usage: ml_deblur_infer.py <input> <output> [key=val:key=val]", file=sys.stderr)
        sys.exit(1)

    input_path = sys.argv[1]
    output_path = sys.argv[2]
    params = parse_params(sys.argv[3] if len(sys.argv) > 3 else "")

    model_name = params.get("model", "nafnet-deblur")
    tile_size = int(params.get("tile", "512"))

    model_path = resolve_model_path(model_name)
    session = load_model(str(model_path))

    process = process_video if is_video(input_path) else process_image
    process(input_path, output_path, deblur_frame, session=session, tile_size=tile_size)

    print(f"  [ML] Deblurred: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
