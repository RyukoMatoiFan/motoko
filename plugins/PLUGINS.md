# Motoko Plugin Development Guide

Motoko supports **runtime plugin system** - you can write custom effects in Rust without modifying Motoko's source code!

## Quick Start

1. **Create a plugin file:**
   ```bash
   cp plugins/template.rs plugins/myeffect.rs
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
2. Compiles them to dynamic libraries (`.dll`/`.so`/`.dylib`)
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

## Advanced: Using Rust Image Libraries

You can use Rust image processing crates for pixel-level manipulation:

```toml
# Add to your plugin's dependencies (Motoko handles this automatically)
```

```rust
use std::ffi::CStr;
use std::os::raw::c_char;

#[no_mangle]
pub extern "C" fn motoko_plugin_process(
    input_path: *const c_char,
    output_path: *const c_char,
    _params: *const c_char,
) -> i32 {
    let input = unsafe { CStr::from_ptr(input_path).to_str().unwrap() };
    let output = unsafe { CStr::from_ptr(output_path).to_str().unwrap() };

    // Note: For advanced image processing, you'll need to manually add dependencies
    // For now, we recommend using FFmpeg which is always available

    // Example with FFmpeg (recommended):
    std::process::Command::new("ffmpeg")
        .args(&["-i", input, "-vf", "hue=s=0", "-y", output])
        .output()
        .map(|o| if o.status.success() { 0 } else { 2 })
        .unwrap_or(3)
}
```

## Plugin Discovery

Motoko looks for plugins in:
- `./plugins/*.rs` (relative to current directory)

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
