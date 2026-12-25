"""Offline fixtures exercise the model contracts without downloading weights."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace

import cv2
import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import inference as ml
from ml_dejpeg_infer import dejpeg_frame
from ml_interpolate_infer import intermediate_frames, process_video_interpolation


class Session:
    def __init__(self, names=("rgb",), half=False, scale=1):
        self.dtype = np.float16 if half else np.float32
        self.inputs = [SimpleNamespace(name=name, type="tensor(float16)" if half else "tensor(float)",
                                       shape=[1, 1]) for name in names]
        self.calls = []
        self.scale = scale

    def get_inputs(self):
        return self.inputs

    def run(self, outputs, feed):
        assert set(feed) == {spec.name for spec in self.inputs}
        assert all(t.dtype == self.dtype for t in feed.values())
        self.calls.append(feed)
        image = feed["rgb"]
        if "right" in feed:
            if "t" in feed:
                assert feed["t"].item() == 0.5
            image = (image + feed["right"]) / 2
        return [image.repeat(self.scale, 2).repeat(self.scale, 3)]


def test_params_tensor_and_padding():
    assert ml.parse_params("") == {}
    model = "\\".join(["C:", "dir", "m.onnx"])
    assert ml.parse_params(f"model={model}:qf=0.3") == {"model": model, "qf": "0.3"}
    image = np.arange(30, dtype=np.float32).reshape(2, 5, 3)
    assert ml.img_to_tensor(image).shape == (1, 3, 2, 5)
    np.testing.assert_array_equal(ml.tensor_to_img(ml.img_to_tensor(image)), image)
    padded, h, w = ml.pad_to_multiple(image, 4)
    assert (h, w) == (2, 5)
    np.testing.assert_array_equal(padded, np.pad(image, ((0, 2), (0, 3), (0, 0)), "reflect"))


@pytest.mark.parametrize("size,calls", [((100, 100), 1), ((513, 300), 2), ((300, 513), 2)])
@pytest.mark.parametrize("scale,half", [(1, False), (2, True)])
def test_tiling(size, calls, scale, half):
    img = np.random.default_rng(42).uniform(.1, 1, (*size, 3)).astype(np.float32)
    session = Session(half=half, scale=scale)
    result = ml.process_tiled(img, session, scale=scale)
    assert len(session.calls) == calls
    assert result.dtype == np.float32
    assert all(call["rgb"].min() > 0 for call in session.calls)
    np.testing.assert_allclose(result, img.repeat(scale, 0).repeat(scale, 1), atol=0.0003)
    if calls == 1:
        assert session.calls[0]["rgb"].shape == (1, 3, 112, 112)
    elif size[0] == 513:
        tile = session.calls[-1]["rgb"]
        np.testing.assert_array_equal(tile[:, :, 33, :], tile[:, :, 31, :])


@pytest.mark.parametrize("qf", [None, .25, 0])
def test_fbcnn(qf):
    session = Session(("rgb", "qf"), half=True)
    img = np.ones((100, 100, 3), np.float32)
    np.testing.assert_array_equal(dejpeg_frame(img, session, 64, qf), img)
    assert len(session.calls) == 9
    for call in session.calls:
        assert call["qf"].item() == (.5 if qf is None else qf)
        assert call["rgb"].shape[-2:] == (64, 64)


@pytest.mark.parametrize("names", [("rgb", "right"), ("rgb", "right", "t")])
@pytest.mark.parametrize("factor", [2, 4, 8])
def test_rife(names, factor):
    session = Session(names, half=True)
    img = np.zeros((17, 35, 3), np.float32)
    frames = list(intermediate_frames(img, img + 1, session, factor))
    assert len(frames) == len(session.calls) == factor - 1
    for i, frame in enumerate(frames, 1):
        assert frame.shape == img.shape
        np.testing.assert_array_equal(frame, img + i / factor)


@pytest.mark.parametrize("dtype", [np.uint8, np.uint16])
def test_unicode_alpha(tmp_path, dtype):
    src, dst = tmp_path / "猫 исходник.png", tmp_path / "結果.png"
    img = np.random.default_rng(7).random((19, 17, 4), dtype=np.float32)
    ml.write_image(src, img, dtype)
    original = ml.read_image(src)
    np.testing.assert_allclose(original, img, atol=1 / np.iinfo(dtype).max)
    ml.process_image(src, dst, ml.process_tiled, session=Session(scale=2), scale=2)
    result = ml.read_image(dst)
    assert result.shape == (38, 34, 4)
    assert cv2.imdecode(np.fromfile(dst, np.uint8), -1).dtype == dtype
    np.testing.assert_allclose(result[:, :, 3], cv2.resize(original[:, :, 3], (34, 38)),
                               atol=1 / np.iinfo(dtype).max)
    np.testing.assert_array_equal(result[::2, ::2, :3], original[:, :, :3])


@pytest.fixture
def clip(tmp_path):
    if not all(map(shutil.which, ["ffmpeg", "ffprobe"])):
        pytest.skip("Requires FFmpeg and ffprobe")
    src = tmp_path / "тест.mp4"
    subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=s=66x50:r=6:d=1",
                    "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "libx264", "-c:a", "aac", src],
                   stdin=subprocess.DEVNULL, check=True)
    return src


@pytest.mark.parametrize("ext,factor", [("mp4", 1), ("webm", 1), ("mkv", 4)])
def test_rgb_pipe(clip, ext, factor):
    dst = clip.with_name("result." + ext)
    if factor == 1:
        session = Session()
        ml.process_video(clip, dst, ml.process_tiled, session=session)
        assert len(session.calls) == 6
        assert session.calls[0]["rgb"].shape == (1, 3, 64, 80)
    else:
        process_video_interpolation(clip, dst, Session(("rgb", "right", "t")), factor)
    streams = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-count_frames", "-show_streams", "-of", "json", dst
    ], stdin=subprocess.DEVNULL))["streams"]
    video, audio = streams
    assert (video["width"], video["height"]) == (66, 50)
    assert int(video["nb_read_frames"]) == 6 * factor
    assert video["codec_name"] == ("vp9" if ext == "webm" else "h264")
    assert audio["codec_name"] == ("opus" if ext == "webm" else "aac")


def test_encoder_failure(clip):
    with pytest.raises((subprocess.CalledProcessError, BrokenPipeError, OSError)):
        ml.process_video(clip, clip.with_suffix(".invalid"), lambda x: x)


def test_model_list_filters_task(tmp_path, capsys, monkeypatch):
    import runpy
    setup = runpy.run_path(str(Path(ml.__file__).with_name("setup.py")))
    monkeypatch.setitem(setup["main"].__globals__, "MODELS_DIR", tmp_path)
    monkeypatch.setattr(sys, "argv", ["setup.py", "--list", "--task", "upscale"])
    setup["main"]()
    listing = capsys.readouterr().out
    for name, info in setup["MODELS"].items():
        assert (name in listing) == (info["task"] == "upscale")


@pytest.mark.skipif(not shutil.which("ffmpeg"), reason="requires FFmpeg")
def test_restore_fallback_preserves_alpha(tmp_path):
    from ml_restore_infer import multi_stage_restore

    src, dst = tmp_path / "source.png", tmp_path / "restored.png"
    pixels = np.random.default_rng(42).random((64, 64, 4), dtype=np.float32)
    ml.write_image(src, pixels, np.uint16)
    multi_stage_restore(str(src), str(dst), {"stages": "denoise,deblock,sharpen"})
    np.testing.assert_array_equal(ml.read_image(dst)[:, :, 3], ml.read_image(src)[:, :, 3])
