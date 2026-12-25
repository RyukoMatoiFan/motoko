#!/usr/bin/env python3
"""
ML Frame Interpolation Inference Script
Called by ml_interpolate.rs plugin

Usage: python ml_interpolate_infer.py <input_video> <output_video> [params]

Models: rife-v4
Counters: drop_frames, strobe, fps (low framerate)

This script interpolates between existing frames to increase framerate
or fill in dropped frames. Only works on video files.
"""

import sys
import os

sys.path.insert(0, os.path.dirname(__file__))

import numpy as np
from inference import (
    load_model, resolve_model_path, img_to_tensor, infer, scalar_input,
    pad_to_multiple, parse_params, stream_video, is_video,
)


def interpolate_pair(frame0, frame1, session, timestep=0.5):
    f0, h, w = pad_to_multiple(frame0, 32)
    f1, _, _ = pad_to_multiple(frame1, 32)
    inputs = session.get_inputs()
    tensors = [img_to_tensor(f0), img_to_tensor(f1)]
    if len(inputs) == 1:
        tensors = [np.concatenate(tensors, axis=1)]
    elif len(inputs) == 3:
        tensors.append(scalar_input(inputs[2], timestep))
    return infer(session, *tensors)[:h, :w]


def intermediate_frames(left, right, session, factor):
    if factor == 1:
        return
    if factor not in (2, 4, 8):
        raise ValueError("Expected interpolation factor 2, 4 or 8")
    mid = interpolate_pair(left, right, session)
    yield from intermediate_frames(left, mid, session, factor // 2)
    yield mid
    yield from intermediate_frames(mid, right, session, factor // 2)


def process_video_interpolation(input_path, output_path, session, factor=2):
    def transform(frames):
        previous = next(frames, None)
        if previous is None:
            return
        for current in frames:
            yield previous
            yield from intermediate_frames(previous, current, session, factor)
            previous = current
        # Keep the last frame on screen for its original duration.
        for _ in range(factor):
            yield previous
    stream_video(input_path, output_path, transform, factor)


def main():
    if len(sys.argv) < 3:
        print("Usage: ml_interpolate_infer.py <input> <output> [key=val:key=val]", file=sys.stderr)
        sys.exit(1)

    input_path = sys.argv[1]
    output_path = sys.argv[2]
    params = parse_params(sys.argv[3] if len(sys.argv) > 3 else "")

    model_name = params.get("model", "rife-v4")
    factor = int(params.get("factor", "2"))

    # Validate factor
    if factor not in (2, 4, 8):
        print(f"Warning: factor={factor} unusual, using 2", file=sys.stderr)
        factor = 2

    model_path = resolve_model_path(model_name)
    session = load_model(str(model_path))

    if not is_video(input_path):
        print("Error: ml_interpolate only works on video files", file=sys.stderr)
        sys.exit(1)

    process_video_interpolation(input_path, output_path, session, factor=factor)
    print(f"  [ML] Interpolated {factor}x: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
