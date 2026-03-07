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

import numpy as np
from inference import (
    load_model, resolve_model_path, read_image, write_image,
    img_to_tensor, tensor_to_img, process_tiled, process_video,
    is_video, pad_to_multiple, parse_params,
)


def dejpeg_frame(frame, session=None, tile_size=512, quality_factor=None):
    """Remove JPEG artifacts from a single frame.

    If quality_factor is provided (0-1, where 0=worst quality, 1=best),
    it guides the FBCNN model on expected compression level.
    """
    input_name = session.get_inputs()[0].name
    input_names = [inp.name for inp in session.get_inputs()]

    # Check if model accepts quality factor as second input (FBCNN)
    if len(input_names) >= 2 and quality_factor is not None:
        # FBCNN-style: pass quality factor
        padded, orig_h, orig_w = pad_to_multiple(frame, 8)
        tensor = img_to_tensor(padded)
        qf = np.array([[quality_factor]], dtype=np.float32)
        result = session.run(None, {input_names[0]: tensor, input_names[1]: qf})[0]
        result = tensor_to_img(result)
        return result[:orig_h, :orig_w]
    else:
        # Standard single-input model
        return process_tiled(frame, session, tile_size=tile_size, overlap=32, scale=1)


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

    if is_video(input_path):
        process_video(
            input_path, output_path,
            dejpeg_frame,
            session=session, tile_size=tile_size, quality_factor=quality_factor,
        )
    else:
        img = read_image(input_path)
        result = dejpeg_frame(img, session=session, tile_size=tile_size,
                              quality_factor=quality_factor)
        write_image(output_path, result)

    print(f"  [ML] De-JPEG'd: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
