# Open-Frame-gen NanoModel weights

`crates/larp-gpu/src/neuralfg_weights.bin` holds the BatchNorm-folded FP16 weights of
Open-Frame-gen's NanoModel v17 (`checkpoints/nano_v17_best.pth`, about 88K parameters,
87,995 little-endian half floats), from https://github.com/Deadly-pro/Open-Frame-gen.

They are the same values Veshiru embeds in
`src/video_core/renderer_vulkan/present/open_frame_gen_weights.cpp` (2archiver/veshiru),
taken out of that C++ array byte for byte. SHA-256 of the file:
`306d7d38f46a9cfdc2f27b65c145cff268d8fde7802b4fdd5c576054e5201feb`.

The model and weights are under the MIT License (LICENSE.txt in this folder), with portions
adapted from RIFE / Practical-RIFE (MIT). Shiraz's HLSL port of the shaders
(`crates/larp-gpu/src/neuralfg.rs`) is adapted from Veshiru's Vulkan port (GPL-3.0-or-later).
