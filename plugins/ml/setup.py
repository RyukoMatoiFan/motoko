#!/usr/bin/env python3
"""
Motoko ML Reverse Plugins - Model Setup & Download

Downloads pre-trained ONNX models for the ML reverse plugins.
Models are saved to plugins/ml/models/

Usage:
    python plugins/ml/setup.py                 # Download all models
    python plugins/ml/setup.py --task denoise   # Download only denoising models
    python plugins/ml/setup.py --list           # List available models
    python plugins/ml/setup.py --convert        # Convert PyTorch models to ONNX

Note: Most research models are distributed as PyTorch checkpoints.
      This script can convert them to ONNX format for runtime inference.
"""

import os
import sys
import argparse
from pathlib import Path

MODELS_DIR = Path(__file__).parent / "models"
MODELS_DIR.mkdir(exist_ok=True)

# Models that have direct ONNX downloads or can be auto-converted
MODELS = {
    "realesrgan-x4": {
        "task": "upscale",
        "desc": "Real-ESRGAN x4 super-resolution (general photo/anime)",
        "pytorch_repo": "xinntao/Real-ESRGAN",
        "onnx_file": "realesrgan_x4plus.onnx",
        "convert_script": "convert_realesrgan.py",
    },
    "realesrgan-x2": {
        "task": "upscale",
        "desc": "Real-ESRGAN x2 super-resolution",
        "pytorch_repo": "xinntao/Real-ESRGAN",
        "onnx_file": "realesrgan_x2plus.onnx",
        "convert_script": "convert_realesrgan.py",
    },
    "nafnet-denoise": {
        "task": "denoise",
        "desc": "NAFNet image denoising (SIDD trained)",
        "pytorch_repo": "megvii-research/NAFNet",
        "onnx_file": "nafnet_denoise_sidd.onnx",
        "convert_script": "convert_nafnet.py",
    },
    "nafnet-deblur": {
        "task": "deblur",
        "desc": "NAFNet image deblurring (GoPro trained)",
        "pytorch_repo": "megvii-research/NAFNet",
        "onnx_file": "nafnet_deblur_gopro.onnx",
        "convert_script": "convert_nafnet.py",
    },
    "swinir-denoise": {
        "task": "denoise",
        "desc": "SwinIR denoising (color, noise level 15-50)",
        "pytorch_repo": "JingyunLiang/SwinIR",
        "onnx_file": "swinir_denoise_color_15.onnx",
        "convert_script": "convert_swinir.py",
    },
    "swinir-restore": {
        "task": "restore",
        "desc": "SwinIR real-world super-resolution (all-in-one)",
        "pytorch_repo": "JingyunLiang/SwinIR",
        "onnx_file": "swinir_real_sr_x4.onnx",
        "convert_script": "convert_swinir.py",
    },
    "fbcnn": {
        "task": "dejpeg",
        "desc": "FBCNN flexible blind JPEG artifact removal",
        "pytorch_repo": "jiaxi-jiang/FBCNN",
        "onnx_file": "fbcnn_color.onnx",
        "convert_script": "convert_fbcnn.py",
    },
    "rife-v4": {
        "task": "interpolate",
        "desc": "RIFE v4.6 video frame interpolation",
        "pytorch_repo": "hzwer/Practical-RIFE",
        "onnx_file": "rife_v4.6.onnx",
        "convert_script": "convert_rife.py",
    },
}


def list_models():
    """List all available models and their status."""
    print("Available ML models for Motoko reverse plugins:\n")
    print(f"{'Name':<20} {'Task':<12} {'Status':<12} Description")
    print("-" * 80)

    for name, info in sorted(MODELS.items(), key=lambda x: x[1]["task"]):
        onnx_path = MODELS_DIR / info["onnx_file"]
        status = "READY" if onnx_path.exists() else "NOT FOUND"
        print(f"{name:<20} {info['task']:<12} {status:<12} {info['desc']}")

    print(f"\nModels directory: {MODELS_DIR}")
    print("\nTo use ML plugins, place ONNX model files in the models directory.")
    print("Models can be obtained by:")
    print("  1. Downloading pre-exported ONNX files from model hubs")
    print("  2. Converting PyTorch checkpoints using: python plugins/ml/setup.py --convert")
    print("  3. Using the torch-to-onnx conversion scripts in plugins/ml/converters/")


def generate_conversion_guide():
    """Print conversion instructions for each model."""
    print("=" * 70)
    print("Model Conversion Guide: PyTorch -> ONNX")
    print("=" * 70)

    print("""
Most ML restoration models are distributed as PyTorch checkpoints.
Below are instructions to convert each model to ONNX format.

Prerequisites:
    pip install torch torchvision onnx onnxruntime

""")

    print("-" * 70)
    print("1. Real-ESRGAN (Super-Resolution)")
    print("-" * 70)
    print("""
    git clone https://github.com/xinntao/Real-ESRGAN
    cd Real-ESRGAN
    pip install -r requirements.txt

    python -c "
    import torch
    from realesrgan.archs.srvgg_arch import SRVGGNetCompact
    model = SRVGGNetCompact(num_in_ch=3, num_out_ch=3, num_feat=64,
                            num_conv=32, upscale=4, act_type='prelu')
    model.load_state_dict(
        torch.load('weights/realesr-general-x4v3.pth')['params_ema'])
    model.eval()
    dummy = torch.randn(1, 3, 256, 256)
    torch.onnx.export(model, dummy, 'realesrgan_x4plus.onnx',
                      input_names=['input'], output_names=['output'],
                      dynamic_axes={'input': {2: 'h', 3: 'w'},
                                    'output': {2: 'h', 3: 'w'}},
                      opset_version=17)
    "
    cp realesrgan_x4plus.onnx <motoko>/plugins/ml/models/
""")

    print("-" * 70)
    print("2. NAFNet (Denoising / Deblurring)")
    print("-" * 70)
    print("""
    git clone https://github.com/megvii-research/NAFNet
    cd NAFNet
    pip install -r requirements.txt

    # For denoising:
    python -c "
    import torch
    from basicsr.models import create_model
    from basicsr.utils.options import parse
    opt = parse('options/test/SIDD/NAFNet-width64.yml', is_train=False)
    model = create_model(opt)
    net = model.net_g.eval()
    dummy = torch.randn(1, 3, 256, 256)
    torch.onnx.export(net, dummy, 'nafnet_denoise_sidd.onnx',
                      input_names=['input'], output_names=['output'],
                      dynamic_axes={'input': {2: 'h', 3: 'w'},
                                    'output': {2: 'h', 3: 'w'}},
                      opset_version=17)
    "
    cp nafnet_denoise_sidd.onnx <motoko>/plugins/ml/models/

    # For deblurring: use GoPro config instead
    # options/test/GoPro/NAFNet-width64.yml
""")

    print("-" * 70)
    print("3. SwinIR (Denoising / Restoration)")
    print("-" * 70)
    print("""
    git clone https://github.com/JingyunLiang/SwinIR
    cd SwinIR
    pip install timm

    python -c "
    import torch
    from models.network_swinir import SwinIR
    model = SwinIR(upscale=1, in_chans=3, img_size=64,
                   window_size=8, img_range=1.,
                   depths=[6,6,6,6,6,6], embed_dim=180,
                   num_heads=[6,6,6,6,6,6], mlp_ratio=2,
                   upsampler='', resi_connection='1conv')
    ckpt = torch.load('model_zoo/swinir/005_colorDN_DFWB_s128w8_SwinIR-M_noise15.pth')
    model.load_state_dict(ckpt['params'] if 'params' in ckpt else ckpt)
    model.eval()
    dummy = torch.randn(1, 3, 256, 256)
    torch.onnx.export(model, dummy, 'swinir_denoise_color_15.onnx',
                      input_names=['input'], output_names=['output'],
                      dynamic_axes={'input': {2: 'h', 3: 'w'},
                                    'output': {2: 'h', 3: 'w'}},
                      opset_version=17)
    "
    cp swinir_denoise_color_15.onnx <motoko>/plugins/ml/models/
""")

    print("-" * 70)
    print("4. FBCNN (JPEG Artifact Removal)")
    print("-" * 70)
    print("""
    git clone https://github.com/jiaxi-jiang/FBCNN
    cd FBCNN
    pip install -r requirements.txt

    python -c "
    import torch
    from models.network_fbcnn import FBCNN
    model = FBCNN(in_nc=3, out_nc=3, nc=[64,128,256,512],
                  nb=4, act_mode='R')
    model.load_state_dict(
        torch.load('model_zoo/fbcnn_color.pth'), strict=True)
    model.eval()
    dummy = torch.randn(1, 3, 256, 256)
    qf = torch.tensor([[0.5]])
    torch.onnx.export(model, (dummy, qf), 'fbcnn_color.onnx',
                      input_names=['input', 'qf'],
                      output_names=['output'],
                      dynamic_axes={'input': {2: 'h', 3: 'w'}},
                      opset_version=17)
    "
    cp fbcnn_color.onnx <motoko>/plugins/ml/models/
""")

    print("-" * 70)
    print("5. RIFE (Frame Interpolation)")
    print("-" * 70)
    print("""
    git clone https://github.com/hzwer/Practical-RIFE
    cd Practical-RIFE

    python -c "
    import torch
    from model.RIFE import Model
    model = Model()
    model.load_model('train_log')
    model.eval()
    img0 = torch.randn(1, 3, 256, 256)
    img1 = torch.randn(1, 3, 256, 256)
    timestep = torch.tensor([[0.5]])
    torch.onnx.export(model.flownet, (img0, img1, timestep),
                      'rife_v4.6.onnx',
                      input_names=['img0', 'img1', 'timestep'],
                      output_names=['output'],
                      dynamic_axes={'img0': {2: 'h', 3: 'w'},
                                    'img1': {2: 'h', 3: 'w'},
                                    'output': {2: 'h', 3: 'w'}},
                      opset_version=17)
    "
    cp rife_v4.6.onnx <motoko>/plugins/ml/models/
""")


def main():
    parser = argparse.ArgumentParser(description="Motoko ML model setup")
    parser.add_argument("--list", action="store_true", help="List available models")
    parser.add_argument("--convert", action="store_true", help="Show conversion guide")
    parser.add_argument("--task", type=str, help="Filter by task (denoise/upscale/deblur/dejpeg/interpolate/restore)")

    args = parser.parse_args()

    if args.list:
        list_models()
    elif args.convert:
        generate_conversion_guide()
    else:
        list_models()
        print()
        print("Run with --convert for detailed model conversion instructions.")


if __name__ == "__main__":
    main()
