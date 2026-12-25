# Motoko

CLI image/video corruptor and restorer with FFmpeg backend and optional ONNX-based ML inference plugins.

Motoko can **corrupt** media with FFmpeg effects and **reverse** corruption using eight built-in restoration filters and six optional ML plugins.

## Requirements

- Rust toolchain
- FFmpeg/FFprobe in PATH
- Python 3.8+ (optional, for ML reverse plugins)

## Build

```bash
cargo build --release
```

## Usage

```bash
# Interactive mode
motoko

# List all operations (built-in + plugins)
motoko ops

# Corrupt files
motoko corrupt input.mp4 --out ./output --pipe "noise:strength=15 | h264:crf=38"

# Reverse corruption (FFmpeg-based, works out of the box)
motoko corrupt noisy.jpg --out ./clean --pipe "rev_denoise:strength=10 | rev_deblur:s=1.5"

# Reverse corruption (ML-based, requires Python + ONNX models)
motoko corrupt damaged.jpg --out ./restored --pipe "ml_restore:mode=auto"

# Run YAML pipeline
motoko run examples/reverse_pipeline.yaml
motoko validate examples/ml_restore_pipeline.yaml

# Probe media info
motoko probe video.mp4
```

### Options

- `--out <dir>` — Output directory
- `--pipe "<ops>"` — Pipeline string
- `--recurse` — Process folders recursively
- `--format <fmt>` — Output format (mp4, gif, webm, png, jpg)
- `--seed <n>` — Random seed
- `--workers <n>` — Parallel workers (0 = auto)
- `--dry-run` — Preview without creating outputs, a manifest or a plugin cache
- `--no-manifest` disables the run log
- `--no-preserve-structure` flattens the output directory
- `--overwrite` replaces existing outputs. By default existing files are skipped.

`freeze` holds frames periodically. `scramble` rotates vertical strips. Effects that change playback duration mute audio.

## Corruption Ops

| Category | Ops |
|----------|-----|
| Basic | `noise`, `blur`, `block`, `scale`, `fps`, `h264` |
| Visual Quality | `tmix`, `denoise`, `unsharp`, `exposure_flicker`, `hue_shift`, `overlay_text`, `overlay_image` |
| Resolution/AR | `center_crop`, `crop_ar`, `pad`, `ar_jitter` |
| Codec | `bitrate`, `pixfmt`, `posterize` |
| Color | `grade`, `brightness`, `colormix` |
| Temporal | `strobe`, `drop_frames`, `dupe_frames`, `freeze`, `first_frame_blur`, `slowmo`, `tpad`, `scramble` |

## Reverse Mode Plugins

The eight `rev_*` filters run directly through FFmpeg. Adjacent built-ins share a filter graph. External plugins run in order between graphs, using temporary files.

```sh
motoko corrupt input.mp4 --out restored --pipe "noise:strength=10 | rev_denoise | ml_upscale:scale=2 | rev_deblur"
```

### FFmpeg-Based (no extra dependencies)

| Plugin | Counters | Method |
|--------|----------|--------|
| `rev_denoise` | `noise` | Non-Local Means / hqdn3d |
| `rev_deblur` | `blur` | Unsharp mask + Contrast Adaptive Sharpening |
| `rev_upscale` | `scale`, `block` | Lanczos upscale + sharpen |
| `rev_deblock` | `h264`, `bitrate` | Deblock / dering / deband |
| `rev_deband` | `posterize` | Deband + dithering |
| `rev_color` | `hue_shift`, `grade`, `brightness`, `colormix` | Inverse color correction |
| `rev_stabilize` | `exposure_flicker` | Deflicker + normalize |
| `rev_interpolate` | `drop_frames`, `strobe`, `fps` | Motion-compensated frame interpolation |

```bash
# Undo a known corruption chain (reverse order)
motoko corrupt damaged.mp4 --out fixed/ --pipe "rev_deblock:strength=strong | rev_denoise:s=8 | rev_deblur:s=1.2"
```

### ML-Based (Python + ONNX Runtime)

| Plugin | Counters | Model |
|--------|----------|-------|
| `ml_denoise` | `noise` | NAFNet / SwinIR |
| `ml_upscale` | `scale`, `block` | Real-ESRGAN |
| `ml_deblur` | `blur` | NAFNet |
| `ml_dejpeg` | `h264`, `bitrate`, `posterize` | FBCNN |
| `ml_interpolate` | `drop_frames`, `strobe`, `fps` | RIFE v4 |
| `ml_restore` | Any (blind) | SwinIR / FFmpeg fallback |

```bash
# Setup
pip install -r plugins/ml/requirements.txt
python plugins/ml/setup.py --list       # Available models
python plugins/ml/setup.py --convert    # PyTorch-to-ONNX guide

# ML restore (falls back to FFmpeg if no models found)
motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore:mode=auto"
```

The ML plugins are **inference-only wrappers** — they load pre-trained ONNX models and run forward passes. No training code or model weights are included. See [plugins/ml/README.md](plugins/ml/README.md) for model setup.

## Pipelines

Version 1 accepts flat keys and nested `params:` mappings. Both `validate` and `run` recognize discovered plugin names. Examples in `examples/`:

```yaml
# examples/reverse_pipeline.yaml
version: 1
io:
  input: "./input"
  output: "./output_restored"
  recurse: true
  include: ["*.png", "*.jpg", "*.mp4"]

pipeline:
  - op: rev_deblock
    strength: medium
    deband: true
  - op: rev_denoise
    strength: 10
    mode: nlmeans
  - op: rev_deblur
    strength: 1.2
    mode: combined
```

## Plugins

Motoko looks in `./plugins` first, then searches from the executable directory up through its parents. Only selected external Rust plugins require Cargo at runtime. To override a built-in restoration filter with a matching Rust source, pass `--prefer-plugins` to `corrupt` or `run`. See [PLUGINS.md](plugins/PLUGINS.md).

## Offline tests

With Cargo dependencies cached and Python dependencies plus pytest installed, run

```sh
cargo test --offline
python -m pytest -q plugins/ml/tests
```

Tests use simulated ONNX sessions and synthetic media. Install FFmpeg and ffprobe on PATH to include the media checks.

## License

MIT
