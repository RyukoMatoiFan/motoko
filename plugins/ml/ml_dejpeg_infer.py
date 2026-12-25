#!/usr/bin/env python3
"""
ML JPEG Artifact Removal Inference Script
Called by ml_dejpeg.rs plugin

Usage: python ml_dejpeg_infer.py <input> <output> [params]

Models: fbcnn
Counters: h264 (heavy compression), bitrate (low bitrate), posterize
"""

import sys
import os

sys.path.insert(0, os.path.dirname(__file__))

from inference import (
    load_model, resolve_model_path, process_image,
    process_tiled, process_video,
    is_video, parse_params, scalar_input,
)


def dejpeg_frame(frame, session=None, tile_size=512, quality_factor=None):
    """Remove JPEG artifacts from a single frame.

    If quality_factor is provided (0-1, where 0=worst quality, 1=best),
    it guides the FBCNN model on expected compression level.
    """
    inputs = session.get_inputs()
    extra = ()
    if len(inputs) == 2:
        qf = 0.5 if quality_factor is None else quality_factor
        extra = (scalar_input(inputs[1], qf),)
    return process_tiled(frame, session, tile_size=tile_size, multiple=8, extra_inputs=extra)


def main():
    if len(sys.argv) < 3:
        print("Usage: ml_dejpeg_infer.py <input> <output> [key=val:key=val]", file=sys.stderr)
        sys.exit(1)

    input_path = sys.argv[1]
    output_path = sys.argv[2]
    params = parse_params(sys.argv[3] if len(sys.argv) > 3 else "")

    model_name = params.get("model", "fbcnn")
    tile_size = int(params.get("tile", "512"))
    # Quality factor: 0.0 = very compressed (QF~5), 1.0 = lightly compressed (QF~95)
    quality_factor = float(params.get("qf", "0.5")) if "qf" in params else None

    model_path = resolve_model_path(model_name)
    session = load_model(str(model_path))

    process = process_video if is_video(input_path) else process_image
    process(input_path, output_path, dejpeg_frame, session=session, tile_size=tile_size, quality_factor=quality_factor)

    print(f"  [ML] De-JPEG'd: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
