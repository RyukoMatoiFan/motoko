# Motoko

CLI image/video corruptor with FFmpeg backend.

## Requirements

- Rust toolchain
- FFmpeg/FFprobe in PATH

## Build

```bash
cargo build --release
```

## Usage

```bash
# Interactive mode
motoko

# List operations
motoko ops

# Corrupt files
motoko corrupt input.mp4 --out ./output --pipe "noise:strength=15 | h264:crf=38"

# Run YAML pipeline
motoko run pipelines/01_compression_heavy.yaml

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
- `--dry-run` — Preview without executing

## Pipelines

YAML configs in `pipelines/` for batch processing. Example:

```yaml
io:
  input: "./input"
  output: "./output"
  format: gif
  format_opts:
    fps: 12
    width: 960

pipeline:
  - op: scale
    params: { w: 480, h: 270 }
  - op: h264
    params: { crf: 32 }
```

## Plugins

Custom effects in `plugins/*.rs`. See [PLUGINS.md](plugins/PLUGINS.md).

## License

MIT
