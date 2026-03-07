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
import cv2
from inference import (
    load_model, resolve_model_path, img_to_tensor, tensor_to_img,
    pad_to_multiple, parse_params,
)
import subprocess


def interpolate_pair(frame0, frame1, session, timestep=0.5):
    """Interpolate a single frame between frame0 and frame1.

    Args:
        frame0, frame1: RGB float32 images [H, W, 3]
        session: ONNX session for RIFE model
        timestep: Temporal position 0-1 (0.5 = midpoint)

    Returns:
        Interpolated frame [H, W, 3] float32
    """
    h, w = frame0.shape[:2]

    # Pad to multiple of 32 (RIFE requirement)
    pad_h = ((h + 31) // 32) * 32
    pad_w = ((w + 31) // 32) * 32

    f0 = np.zeros((pad_h, pad_w, 3), dtype=np.float32)
    f1 = np.zeros((pad_h, pad_w, 3), dtype=np.float32)
    f0[:h, :w] = frame0
    f1[:h, :w] = frame1

    t0 = img_to_tensor(f0)
    t1 = img_to_tensor(f1)
    ts = np.array([[timestep]], dtype=np.float32)

    input_names = [inp.name for inp in session.get_inputs()]

    if len(input_names) >= 3:
        # RIFE style: img0, img1, timestep
        result = session.run(None, {
            input_names[0]: t0,
            input_names[1]: t1,
            input_names[2]: ts,
        })[0]
    elif len(input_names) == 1:
        # Concatenated input style: [img0, img1] along channel dim
        combined = np.concatenate([t0, t1], axis=1)
        result = session.run(None, {input_names[0]: combined})[0]
    else:
        # Two inputs, no timestep
        result = session.run(None, {
            input_names[0]: t0,
            input_names[1]: t1,
        })[0]

    out = tensor_to_img(result)
    return out[:h, :w]


def process_video_interpolation(input_path, output_path, session, factor=2):
    """Increase video framerate by interpolating frames.

    Args:
        input_path: Input video
        output_path: Output video
        session: ONNX session
        factor: Frame rate multiplier (2 = double FPS, 4 = quadruple)
    """
    cap = cv2.VideoCapture(input_path)
    if not cap.isOpened():
        raise ValueError(f"Cannot open video: {input_path}")

    fps = cap.get(cv2.CAP_PROP_FPS)
    width = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
    height = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    total = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
    new_fps = fps * factor

    fourcc = cv2.VideoWriter_fourcc(*"mp4v")
    writer = cv2.VideoWriter(output_path, fourcc, new_fps, (width, height))

    # Read first frame
    ret, prev_bgr = cap.read()
    if not ret:
        raise ValueError("Cannot read first frame")

    prev_rgb = cv2.cvtColor(prev_bgr, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0

    # Write first frame
    writer.write(prev_bgr)

    frame_idx = 1
    while True:
        ret, curr_bgr = cap.read()
        if not ret:
            break

        curr_rgb = cv2.cvtColor(curr_bgr, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0

        # Interpolate intermediate frames
        for i in range(1, factor):
            t = i / factor
            interp = interpolate_pair(prev_rgb, curr_rgb, session, timestep=t)
            interp_bgr = cv2.cvtColor(
                np.clip(interp * 255, 0, 255).astype(np.uint8),
                cv2.COLOR_RGB2BGR,
            )
            writer.write(interp_bgr)

        # Write original frame
        writer.write(curr_bgr)

        prev_rgb = curr_rgb
        frame_idx += 1

        if frame_idx % 30 == 0:
            print(f"  [ML] Frame {frame_idx}/{total} ({factor}x interpolation)", file=sys.stderr)

    cap.release()
    writer.release()

    # Re-mux with ffmpeg to get proper container + copy audio
    temp_path = output_path + ".tmp.mp4"
    os.rename(output_path, temp_path)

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

    ext = os.path.splitext(input_path)[1].lower()
    if ext not in (".mp4", ".mov", ".mkv", ".webm", ".avi"):
        print("Error: ml_interpolate only works on video files", file=sys.stderr)
        sys.exit(1)

    process_video_interpolation(input_path, output_path, session, factor=factor)
    print(f"  [ML] Interpolated {factor}x: {output_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
