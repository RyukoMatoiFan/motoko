# Motoko Plugin Development Guide

Motoko supports **runtime plugin system** - you can write custom effects in Rust without modifying Motoko's source code!

## Quick Start

1. **Create a plugin file:**
   ```bash
   cp examples/plugins/template.rs plugins/myeffect.rs
   ```

2. **Edit your plugin:**
   - Implement the `motoko_plugin_process` function
   - Add your custom image/video processing logic

3. **Use it:**
   ```bash
   motoko corrupt input.jpg --out output/ --pipe "myeffect:intensity=2.0"
   ```

Motoko will automatically compile and load your plugin!

## How It Works

1. Motoko scans `./plugins/*.rs` for plugin source files
2. Compiles selected external plugins to dynamic libraries (`.dll`/`.so`/`.dylib`)
3. Caches compiled versions in `./plugins/.cache/`
4. Loads and executes them when used in pipelines

**Prerequisites:** Rust toolchain must be installed (`cargo` in PATH)

## Plugin Interface

Every plugin must export this function:

```rust
#[no_mangle]
pub extern "C" fn motoko_plugin_process(
    input_path: *const c_char,
    output_path: *const c_char,
    params: *const c_char,
) -> i32 {
    // Your code here
    // Return 0 on success, non-zero on error
}
```

### Parameters

- **`input_path`**: Path to the input file (image or video)
- **`output_path`**: Path where processed output should be written
- **`params`**: Parameter string in format `"key1=value1:key2=value2"`

### Return Values

- **`0`**: Success
- **Non-zero**: Error (e.g., `1` = param error, `2` = processing error)

## Examples

### Example 1: Simple Invert Filter

```rust
use std::ffi::CStr;
use std::os::raw::c_char;
use std::process::Command;

#[no_mangle]
pub extern "C" fn motoko_plugin_process(
    input_path: *const c_char,
    output_path: *const c_char,
    _params: *const c_char,
) -> i32 {
    let input = unsafe { CStr::from_ptr(input_path).to_str().unwrap() };
    let output = unsafe { CStr::from_ptr(output_path).to_str().unwrap() };

    let result = Command::new("ffmpeg")
        .args(&["-i", input, "-vf", "negate", "-y", output])
        .output()
        .unwrap();

    if result.status.success() { 0 } else { 2 }
}
```

Usage:
```bash
motoko corrupt video.mp4 --out out/ --pipe "invert"
```

### Example 2: Parametrized Brightness

```rust
#[no_mangle]
pub extern "C" fn motoko_plugin_process(
    input_path: *const c_char,
    output_path: *const c_char,
    params: *const c_char,
) -> i32 {
    let input = unsafe { CStr::from_ptr(input_path).to_str().unwrap() };
    let output = unsafe { CStr::from_ptr(output_path).to_str().unwrap() };
    let params = unsafe { CStr::from_ptr(params).to_str().unwrap() };

    // Parse brightness parameter
    let mut brightness = 0.0;
    for param in params.split(':') {
        if let Some(("brightness", val)) = param.split_once('=') {
            brightness = val.parse().unwrap_or(0.0);
        }
    }

    let filter = format!("eq=brightness={}", brightness);
    let result = Command::new("ffmpeg")
        .args(&["-i", input, "-vf", &filter, "-y", output])
        .output()
        .unwrap();

    if result.status.success() { 0 } else { 2 }
}
```

Usage:
```bash
motoko corrupt img.jpg --out out/ --pipe "bright:brightness=0.2"
```

### Example 3: Chaining with Built-in Ops

```bash
motoko corrupt input.mp4 --out out/ --pipe "noise:strength=10 | myeffect | blur:sigma=1.5"
```

## Plugin discovery and overrides

Motoko uses `./plugins` when present. Otherwise it checks the executable directory and each parent for a `plugins` directory. Names match case-insensitively. Only run trusted sources. External plugins are native code compiled with Cargo and `anyhow`.

The eight `rev_*` operations are built in. Their reference sources share filter builders with the core. Keep `plugins/common` alongside the wrappers. To use matching sources instead, pass `--prefer-plugins` to `corrupt` or `run`. Each external stage receives the previous stage's output. Consecutive built-ins run together.

```sh
motoko corrupt clip.mp4 --out restored --prefer-plugins --pipe "rev_deblock | rev_denoise"
motoko validate examples/ml_restore_pipeline.yaml
motoko run examples/reverse_pipeline.yaml
```

YAML steps accept flat options or a nested mapping such as `{op: ml_upscale, params: {scale: 2}}`. Validation and `corrupt --dry-run` discover sources without compiling them. Use `--no-manifest` and `--no-preserve-structure` on `corrupt` to disable logging and flatten output paths.

Set `MOTOKO_PYTHON` to select an interpreter. Otherwise the ML wrappers try the active virtual environment before PATH. Video inference streams RGB24 through FFmpeg.

## Offline tests

Run `cargo test --offline` with dependencies cached and `python -m pytest -q plugins/ml/tests` with the Python requirements and pytest installed. The tests use mock sessions and require no weights. FFmpeg and ffprobe enable synthetic media checks.

## Compilation Cache

Compiled plugins are cached in:
- `./plugins/.cache/`

Motoko automatically recompiles when the source file changes.

## Debugging

### View loaded plugins:
```bash
motoko ops
```

### Compilation errors:
If your plugin fails to compile, Motoko will show the error:
```
✗ Failed to load plugin 'myeffect': Compilation failed:
error[E0425]: cannot find value `x` in this scope
```

### Runtime errors:
Check the plugin's return value and use `eprintln!()` for debug output:
```rust
eprintln!("Debug: brightness value = {}", brightness);
```

## Tips

1. **Start simple**: Copy `examples/plugins/invert.rs` and modify incrementally
2. **Use FFmpeg**: It's already installed and very powerful
3. **Handle errors**: Always validate params and handle `Command` failures
4. **Test locally**: Create test input files before using on large batches
5. **Return codes**: Always return `0` on success, non-zero on any error

## Available FFmpeg Filters

Your plugins can use any FFmpeg video filter:
- `negate` - Invert colors
- `hue=s=0` - Grayscale
- `eq=brightness=0.2` - Adjust brightness
- `gblur=sigma=5` - Gaussian blur
- `rotate=45*PI/180` - Rotate
- `crop=w=500:h=500` - Crop
- `scale=1280:720` - Resize
- And many more: https://ffmpeg.org/ffmpeg-filters.html

## Reverse Mode Plugins

Motoko ships with **eight built-in FFmpeg filters and six optional ML plugins** that counter corruption effects.
These are split into two tiers:

### FFmpeg-Based (Zero Dependencies)

These use FFmpeg filters and work immediately with no additional setup:

| Plugin | Counters | Method | Key Params |
|--------|----------|--------|------------|
| `rev_denoise` | `noise` | Non-Local Means / hqdn3d | `strength=7`, `mode=nlmeans\|hqdn3d` |
| `rev_deblur` | `blur` | Unsharp mask + CAS | `strength=1.5`, `mode=unsharp\|cas\|combined` |
| `rev_upscale` | `scale`, `block` | Lanczos upscale + sharpen | `factor=2`, `w=1920`, `sharpen=0.3` |
| `rev_deblock` | `h264`, `bitrate` | deblock | `strength=weak\|medium\|strong`, `deband=true` |
| `rev_deband` | `posterize` | FFmpeg deband filter | `range=16`, `blur=true`, `dither=true` |
| `rev_color` | `hue_shift`, `grade`, `brightness`, `colormix` | Inverse color correction | `hue=-12`, `brightness=0.3`, `auto=true` |
| `rev_stabilize` | `exposure_flicker` | Deflicker + normalize | `size=5`, `mode=am`, `normalize=true` |
| `rev_interpolate` | `drop_frames`, `strobe`, `fps` | Motion-compensated interp | `fps=30`, `mode=mci\|blend` |

#### Usage Examples

```bash
# Undo Gaussian noise
motoko corrupt noisy.jpg --out clean/ --pipe "rev_denoise:strength=10"

# Undo blur + noise chain
motoko corrupt damaged.mp4 --out fixed/ --pipe "rev_denoise:s=8 | rev_deblur:s=1.5"

# Undo compression artifacts
motoko corrupt blocky.mp4 --out clean/ --pipe "rev_deblock:strength=strong:deband=true"

# Undo hue shift (apply inverse)
motoko corrupt shifted.jpg --out fixed/ --pipe "rev_color:hue=-12"

# Restore dropped frames
motoko corrupt choppy.mp4 --out smooth/ --pipe "rev_interpolate:fps=30:mode=mci"

# Full reverse pipeline (order matters - undo last effect first!)
motoko corrupt damaged.mp4 --out fixed/ --pipe "rev_deblock | rev_denoise:s=8 | rev_deblur:s=1.2"
```

### ML-Based (Neural Networks)

These use ONNX Runtime for state-of-the-art neural network restoration.
Requires Python 3.8+ and ONNX model files.

**Setup:**
```bash
pip install -r plugins/ml/requirements.txt
python plugins/ml/setup.py --list      # See available models
python plugins/ml/setup.py --convert   # Model conversion guide
```

| Plugin | Counters | Model | Key Params |
|--------|----------|-------|------------|
| `ml_denoise` | `noise` | NAFNet / SwinIR | `model=nafnet-denoise`, `tile=512` |
| `ml_upscale` | `scale`, `block` | Real-ESRGAN | `model=realesrgan-x4`, `scale=4` |
| `ml_deblur` | `blur` | NAFNet | `model=nafnet-deblur`, `tile=512` |
| `ml_dejpeg` | `h264`, `bitrate`, `posterize` | FBCNN | `model=fbcnn`, `qf=0.5` |
| `ml_interpolate` | `drop_frames`, `strobe`, `fps` | RIFE v4 | `model=rife-v4`, `factor=2` |
| `ml_restore` | Any (blind) | SwinIR / FFmpeg fallback | `mode=auto`, `stages=denoise,sharpen` |

#### Usage Examples

```bash
# Neural denoising (best quality)
motoko corrupt noisy.jpg --out clean/ --pipe "ml_denoise:model=nafnet-denoise"

# 4x super-resolution with Real-ESRGAN
motoko corrupt small.jpg --out big/ --pipe "ml_upscale:model=realesrgan-x4"

# Blind restoration (auto-detects and fixes mixed corruption)
motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore:mode=auto"

# ML restore with FFmpeg fallback (no models needed)
motoko corrupt damaged.jpg --out fixed/ --pipe "ml_restore:mode=ffmpeg:stages=denoise,deblock,sharpen"
```

### Corruption-to-Reverse Mapping

| Corruption Op | FFmpeg Reverse | ML Reverse |
|---------------|---------------|------------|
| `noise` | `rev_denoise` | `ml_denoise` |
| `blur` | `rev_deblur` | `ml_deblur` |
| `block` | `rev_upscale` | `ml_upscale` |
| `scale` (down) | `rev_upscale` | `ml_upscale` |
| `h264` (high CRF) | `rev_deblock` | `ml_dejpeg` |
| `bitrate` (low) | `rev_deblock` | `ml_dejpeg` |
| `posterize` | `rev_deband` | `ml_dejpeg` |
| `hue_shift` | `rev_color` | - |
| `grade` | `rev_color` | - |
| `brightness` | `rev_color` | - |
| `colormix` | `rev_color` | - |
| `exposure_flicker` | `rev_stabilize` | - |
| `drop_frames` | `rev_interpolate` | `ml_interpolate` |
| `strobe` | `rev_interpolate` | `ml_interpolate` |
| `fps` (low) | `rev_interpolate` | `ml_interpolate` |
| Mixed/unknown | - | `ml_restore` |

## Sharing Plugins

Share your plugins with others:
1. Publish the `.rs` file on GitHub
2. Users copy it to their `./plugins/` folder
3. Motoko auto-compiles on first use

## Troubleshooting

### "Rust toolchain not installed"
Install Rust from https://rustup.rs/

### "Plugin not found"
- Check file is in `./plugins/`
- Ensure filename matches plugin name (e.g., `invert.rs` → use `invert` in pipe)
- Run `motoko ops` to see loaded plugins

### "Compilation failed"
- Check Rust syntax errors in the output
- Ensure `#[no_mangle]` is present
- Function signature must match exactly

### "Plugin crashed"
- Check return values are `0` for success
- Validate all params before using
- Test with simple inputs first
