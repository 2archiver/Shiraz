//! Shiraz: neural frame generation, built in.
//!
//! Open-Frame-gen's NanoModel (Deadly-pro/Open-Frame-gen, MIT; about 88K
//! parameters), as Veshiru runs it on the GTX 1650 (2archiver/veshiru,
//! GPL-3.0: `host_shaders/open_frame_gen_*.comp` and
//! `present/open_frame_gen.cpp`), ported from Vulkan compute to D3D12 HLSL.
//! A small U-Net reads the last picture and this one at a quarter of a
//! base size (at most 640x368), and estimates the motion between them and
//! an occlusion mask; a warp pass then moves both pictures toward the
//! moment between them, blends them by the mask, and sharpens within each
//! pixel's neighbours. It needs no runtime download, no motion vectors,
//! no depth and no camera.
//!
//! The network, as Veshiru dispatches it:
//!
//! ```text
//! prep      both pictures, 2x2 averaged          -> xs   6 x base/2
//! e1        depthwise 3x3 /2, pointwise 6->48    -> s1  48 x base/4
//! e2        depthwise 3x3 /2, pointwise 48->96   -> s2  96 x base/8
//! e3        depthwise 3x3 /2, pointwise 96->128  -> s3 128 x base/16
//! bottleneck depthwise 3x3, pointwise 128->96, squeeze-excitation
//! d1        cat(s3), depthwise, pointwise 224->96         at base/16
//! d2        up 2x, cat(s2), depthwise, pointwise 192->64  at base/8
//! d3        up 2x, cat(s1), depthwise, pointwise 112->32  at base/4
//! head      3x3 32->32, then 3x3 32->3: flow x, flow y, mask
//! warp      per output picture, at the blend between the two
//! ```
//!
//! [`crate::dlssfg`] runs it as its fourth generator, as it runs
//! [`crate::flowfg`]: it owns the pacing, the pictures and the lists.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// The weights, 87,995 little-endian half floats (see
/// `third-party/open-frame-gen`).
static WEIGHTS: &[u8] = include_bytes!("neuralfg_weights.bin");
const WEIGHT_COUNT: usize = 87_995;

// Offsets into the weights, in floats (Veshiru's `open_frame_gen_weights.h`).
const E1_DW_W: u32 = 0;
const E1_DW_B: u32 = 54;
const E1_PW_W: u32 = 60;
const E1_PW_B: u32 = 348;
const E2_DW_W: u32 = 396;
const E2_DW_B: u32 = 828;
const E2_PW_W: u32 = 876;
const E2_PW_B: u32 = 5484;
const E3_DW_W: u32 = 5580;
const E3_DW_B: u32 = 6444;
const E3_PW_W: u32 = 6540;
const E3_PW_B: u32 = 18828;
const BTN_DW_W: u32 = 18956;
const BTN_DW_B: u32 = 20108;
const BTN_PW_W: u32 = 20236;
const BTN_PW_B: u32 = 32524;
const D1_DW_W: u32 = 32620;
const D1_DW_B: u32 = 34636;
const D1_PW_W: u32 = 34860;
const D1_PW_B: u32 = 56364;
const D2_DW_W: u32 = 56460;
const D2_DW_B: u32 = 58188;
const D2_PW_W: u32 = 58380;
const D2_PW_B: u32 = 70668;
const D3_DW_W: u32 = 70732;
const D3_DW_B: u32 = 71740;
const D3_PW_W: u32 = 71852;
const D3_PW_B: u32 = 75436;
const SE_FC0_W: u32 = 75468;
const SE_FC0_B: u32 = 76620;
const SE_FC2_W: u32 = 76632;
const SE_FC2_B: u32 = 77784;
const HEAD0_W: u32 = 77880;
const HEAD0_B: u32 = 87096;
const HEAD2_W: u32 = 87128;
const HEAD2_B: u32 = 87992;

/// The warp's sharpening, as Veshiru's.
const SHARPNESS: f32 = 0.35;

/// Views in our heap, used as a ring of tables of four, as `crate::flowfg`'s.
const VIEWS: u32 = 256;

/// Root constants: three `uint4`s, read by each pass as it needs.
const CONSTANTS: u32 = 12;

/// An IEEE half float's bits as a float.
fn half(h: u16) -> f32 {
    let sign = u32::from(h & 0x8000) << 16;
    let exp = u32::from((h >> 10) & 0x1F);
    let mant = u32::from(h & 0x03FF);
    let bits = match (exp, mant) {
        (0, 0) => sign,
        (0, _) => {
            // Subnormal: normalise.
            let (mut e, mut m) = (1i32, mant);
            while m & 0x0400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (((e + 127 - 15) as u32) << 23) | ((m & 0x03FF) << 13)
        }
        (31, _) => sign | 0x7F80_0000 | (mant << 13),
        _ => sign | ((exp + 127 - 15) << 23) | (mant << 13),
    };
    f32::from_bits(bits)
}

/// The weights as floats.
fn weights() -> Vec<f32> {
    WEIGHTS
        .chunks_exact(2)
        .map(|b| half(u16::from_le_bytes([b[0], b[1]])))
        .collect()
}

/// The network's base size for pictures of `size`: half the picture, held
/// to 640x360 (Veshiru's cap for cards of 6 GB or less), each side then
/// rounded up to a multiple of 16 and at least 64 (Veshiru's
/// `ComputeNanoExtent` at a flow scale of one half).
pub(crate) fn base_size(size: [u32; 2]) -> [u32; 2] {
    let (w, h) = (size[0] as f32 * 0.5, size[1] as f32 * 0.5);
    let cap = 1.0f32.min(640.0 / w.max(1.0)).min(360.0 / h.max(1.0));
    let side = |v: f32| ((v * cap).round() as u32).next_multiple_of(16).max(64);
    [side(w), side(h)]
}

/// Why the generator was given up for the run, once it was.
static GIVEN_UP: OnceLock<String> = OnceLock::new();

/// Why it cannot run in this run, if it cannot.
pub(crate) fn given_up() -> Option<&'static String> {
    GIVEN_UP.get()
}

fn give_up(why: String) {
    if GIVEN_UP.set(why.clone()).is_ok() {
        tracing::warn!("neural frame generation: given up for the run: {why}");
    }
}

/// Bindings every pass shares. The three buffers are root views; the
/// textures a table.
const COMMON: &str = r#"
cbuffer C : register(b0) {
    uint4 c0;
    uint4 c1;
    uint4 c2;
};

RWStructuredBuffer<float> in_a : register(u0);
RWStructuredBuffer<float> in_b : register(u1);
RWStructuredBuffer<float> out_buf : register(u2);
StructuredBuffer<float> weights : register(t3);

Texture2D<float4> prev_frame : register(t0);
Texture2D<float4> curr_frame : register(t1);
Texture2D<float4> flow_mask : register(t2);
RWTexture2D<float4> out_image : register(u3);
SamplerState linear_clamp : register(s0);

float leaky(float v) {
    return v >= 0.0 ? v : v * 0.1;
}
"#;

/// `open_frame_gen_prep.comp`: both pictures averaged 2x2 into six planes.
/// c0 = (out_w, out_h, is_scrgb_hdr).
const PREP: &str = r#"
float3 normalize_sample(float3 c) {
    if (c0.z != 0) {
        float3 pos = max(c, 0.0);
        return sqrt(pos / (1.0 + pos));
    }
    return saturate(c);
}

[numthreads(16, 16, 1)]
void main(uint3 gid : SV_DispatchThreadID) {
    uint x = gid.x;
    uint y = gid.y;
    uint out_w = c0.x;
    uint out_h = c0.y;
    if (x >= out_w || y >= out_h) {
        return;
    }
    float2 inv_full = 1.0 / float2(out_w * 2, out_h * 2);
    float2 uv00 = (float2(x * 2, y * 2) + 0.5) * inv_full;
    float2 uv10 = (float2(x * 2 + 1, y * 2) + 0.5) * inv_full;
    float2 uv01 = (float2(x * 2, y * 2 + 1) + 0.5) * inv_full;
    float2 uv11 = (float2(x * 2 + 1, y * 2 + 1) + 0.5) * inv_full;
    float3 p = 0.25 * (normalize_sample(prev_frame.SampleLevel(linear_clamp, uv00, 0).rgb) +
                       normalize_sample(prev_frame.SampleLevel(linear_clamp, uv10, 0).rgb) +
                       normalize_sample(prev_frame.SampleLevel(linear_clamp, uv01, 0).rgb) +
                       normalize_sample(prev_frame.SampleLevel(linear_clamp, uv11, 0).rgb));
    float3 c = 0.25 * (normalize_sample(curr_frame.SampleLevel(linear_clamp, uv00, 0).rgb) +
                       normalize_sample(curr_frame.SampleLevel(linear_clamp, uv10, 0).rgb) +
                       normalize_sample(curr_frame.SampleLevel(linear_clamp, uv01, 0).rgb) +
                       normalize_sample(curr_frame.SampleLevel(linear_clamp, uv11, 0).rgb));
    uint plane = out_w * out_h;
    uint idx = y * out_w + x;
    out_buf[0 * plane + idx] = p.r;
    out_buf[1 * plane + idx] = p.g;
    out_buf[2 * plane + idx] = p.b;
    out_buf[3 * plane + idx] = c.r;
    out_buf[4 * plane + idx] = c.g;
    out_buf[5 * plane + idx] = c.b;
}
"#;

/// `open_frame_gen_dw3x3.comp`: a depthwise 3x3 with LeakyReLU, one channel
/// per group layer. c0 = (in_w, in_h, out_w, out_h), c1 = (stride, mode,
/// ch_a, w_offset), c2.x = b_offset. Mode 0 reads `in_a`; 1 `in_a` then
/// `in_b` by channel; 2 `in_a` upsampled 2x (bilinear, PyTorch's
/// align_corners=False) then `in_b`.
const DW3X3: &str = r#"
groupshared float s_k[9];
groupshared float s_b;
groupshared float s_tile[1089];
groupshared float s_coarse[100];

[numthreads(16, 16, 1)]
void main(uint3 gid : SV_DispatchThreadID, uint3 group : SV_GroupID, uint3 local : SV_GroupThreadID,
          uint tid : SV_GroupIndex) {
    uint in_w = c0.x;
    uint in_h = c0.y;
    uint out_w = c0.z;
    uint out_h = c0.w;
    uint stride = c1.x;
    uint mode = c1.y;
    uint ch_a = c1.z;
    uint w_offset = c1.w;
    uint b_offset = c2.x;
    uint c = group.z;
    uint lx = local.x;
    uint ly = local.y;
    uint ox = gid.x;
    uint oy = gid.y;

    if (tid < 9) {
        s_k[tid] = weights[w_offset + c * 9 + tid];
    }
    if (tid == 0) {
        s_b = weights[b_offset + c];
    }

    // Every barrier is outside the branches (the stride, the mode and the
    // channel are the same across the group, but FXC is not told so).
    bool coarse = stride == 1 && mode == 2 && c < ch_a;
    uint aw = max(1u, in_w >> 1);
    uint ah = max(1u, in_h >> 1);
    int cx0 = int(group.x * 8) - 1;
    int cy0 = int(group.y * 8) - 1;
    if (coarse && tid < 100) {
        // The 10x10 coarse patch of in_a, for the bilinear 2x.
        uint ty = tid / 10;
        uint tx = tid - ty * 10;
        uint sx = uint(clamp(cx0 + int(tx), 0, int(aw) - 1));
        uint sy = uint(clamp(cy0 + int(ty), 0, int(ah) - 1));
        s_coarse[tid] = in_a[c * ah * aw + sy * aw + sx];
    }
    GroupMemoryBarrierWithGroupSync();

    if (stride == 1) {
        // The 18x18 tile: 16x16 outputs and a one-pixel halo.
        int tile_x0 = int(group.x * 16) - 1;
        int tile_y0 = int(group.y * 16) - 1;
        bool use_b = mode != 0 && c >= ch_a;
        uint src_c = use_b ? c - ch_a : c;
        uint base = src_c * in_h * in_w;
        for (uint idx = tid; idx < 324; idx += 256) {
            uint ty = idx / 18;
            uint tx = idx - ty * 18;
            int ix = tile_x0 + int(tx);
            int iy = tile_y0 + int(ty);
            float v = 0.0;
            if (ix >= 0 && iy >= 0 && ix < int(in_w) && iy < int(in_h)) {
                if (coarse) {
                    // PyTorch's bilinear 2x, align_corners=False.
                    float sx = clamp((float(ix) + 0.5) * 0.5 - 0.5, 0.0, float(aw - 1));
                    float sy = clamp((float(iy) + 0.5) * 0.5 - 0.5, 0.0, float(ah - 1));
                    int x0 = int(floor(sx));
                    int y0 = int(floor(sy));
                    int x1 = min(x0 + 1, int(aw) - 1);
                    int y1 = min(y0 + 1, int(ah) - 1);
                    float fx = sx - float(x0);
                    float fy = sy - float(y0);
                    uint lx0 = uint(x0 - cx0);
                    uint ly0 = uint(y0 - cy0);
                    uint lx1 = uint(x1 - cx0);
                    uint ly1 = uint(y1 - cy0);
                    float v00 = s_coarse[ly0 * 10 + lx0];
                    float v10 = s_coarse[ly0 * 10 + lx1];
                    float v01 = s_coarse[ly1 * 10 + lx0];
                    float v11 = s_coarse[ly1 * 10 + lx1];
                    v = lerp(lerp(v00, v10, fx), lerp(v01, v11, fx), fy);
                } else {
                    uint off = base + uint(iy) * in_w + uint(ix);
                    v = use_b ? in_b[off] : in_a[off];
                }
            }
            s_tile[idx] = v;
        }
    } else {
        // Stride 2 (the encoder's downsampling, mode 0): the 33x33 tile.
        int tile_x0 = int(group.x * 32) - 1;
        int tile_y0 = int(group.y * 32) - 1;
        uint base = c * in_h * in_w;
        for (uint idx = tid; idx < 1089; idx += 256) {
            uint ty = idx / 33;
            uint tx = idx - ty * 33;
            int ix = tile_x0 + int(tx);
            int iy = tile_y0 + int(ty);
            float v = 0.0;
            if (ix >= 0 && iy >= 0 && ix < int(in_w) && iy < int(in_h)) {
                v = in_a[base + uint(iy) * in_w + uint(ix)];
            }
            s_tile[idx] = v;
        }
    }
    GroupMemoryBarrierWithGroupSync();

    uint row = stride == 1 ? 18 : 33;
    uint r0 = stride == 1 ? ly * 18 + lx : (ly * 2) * 33 + (lx * 2);
    uint r1 = r0 + row;
    uint r2 = r1 + row;
    float sum = s_b + s_k[0] * s_tile[r0] + s_k[1] * s_tile[r0 + 1] + s_k[2] * s_tile[r0 + 2] +
                s_k[3] * s_tile[r1] + s_k[4] * s_tile[r1 + 1] + s_k[5] * s_tile[r1 + 2] +
                s_k[6] * s_tile[r2] + s_k[7] * s_tile[r2 + 1] + s_k[8] * s_tile[r2 + 2];
    if (ox < out_w && oy < out_h) {
        out_buf[(c * out_h + oy) * out_w + ox] = leaky(sum);
    }
}
"#;

/// `open_frame_gen_pw1x1.comp`: a pointwise 1x1 with LeakyReLU, an 8x8
/// tile across 16 output channels per group. c0 = (width, height, in_ch,
/// out_ch), c1 = (w_offset, b_offset).
const PW1X1: &str = r#"
groupshared float s_in[32][64];
groupshared float s_w[16][32];
groupshared float s_bias[16];

[numthreads(8, 8, 4)]
void main(uint3 group : SV_GroupID, uint3 local : SV_GroupThreadID, uint tid : SV_GroupIndex) {
    uint width = c0.x;
    uint height = c0.y;
    uint in_ch = c0.z;
    uint out_ch = c0.w;
    uint w_offset = c1.x;
    uint b_offset = c1.y;
    uint lx = local.x;
    uint ly = local.y;
    uint lz = local.z;
    uint ox = group.x * 8 + lx;
    uint oy = group.y * 8 + ly;
    uint px = ly * 8 + lx;
    uint oc_base = group.z * 16;
    uint oc0 = oc_base + lz * 4;

    if (tid < 16) {
        uint g_oc = oc_base + tid;
        s_bias[tid] = g_oc < out_ch ? weights[b_offset + g_oc] : 0.0;
    }
    GroupMemoryBarrierWithGroupSync();

    bool valid_px = ox < width && oy < height;
    uint plane = width * height;
    uint px_idx = oy * width + ox;

    float sum0 = s_bias[lz * 4 + 0];
    float sum1 = s_bias[lz * 4 + 1];
    float sum2 = s_bias[lz * 4 + 2];
    float sum3 = s_bias[lz * 4 + 3];

    for (uint ic_base = 0; ic_base < in_ch; ic_base += 32) {
        uint count = min(32u, in_ch - ic_base);
        [unroll] for (uint st = 0; st < 8; st++) {
            uint k = lz * 8 + st;
            s_in[k][px] = (valid_px && k < count) ? in_a[(ic_base + k) * plane + px_idx] : 0.0;
        }
        [unroll] for (uint half_at = 0; half_at < 2; half_at++) {
            uint idx = tid + half_at * 256;
            uint w_oc = idx >> 5;
            uint w_k = idx & 31;
            uint g_oc = oc_base + w_oc;
            uint g_ic = ic_base + w_k;
            s_w[w_oc][w_k] = (g_oc < out_ch && g_ic < in_ch) ? weights[w_offset + g_oc * in_ch + g_ic] : 0.0;
        }
        GroupMemoryBarrierWithGroupSync();

        if (valid_px) {
            uint w0 = lz * 4;
            for (uint k = 0; k < count; k++) {
                float v = s_in[k][px];
                sum0 += s_w[w0 + 0][k] * v;
                sum1 += s_w[w0 + 1][k] * v;
                sum2 += s_w[w0 + 2][k] * v;
                sum3 += s_w[w0 + 3][k] * v;
            }
        }
        GroupMemoryBarrierWithGroupSync();
    }

    if (valid_px) {
        if (oc0 + 0 < out_ch) {
            out_buf[(oc0 + 0) * plane + px_idx] = leaky(sum0);
        }
        if (oc0 + 1 < out_ch) {
            out_buf[(oc0 + 1) * plane + px_idx] = leaky(sum1);
        }
        if (oc0 + 2 < out_ch) {
            out_buf[(oc0 + 2) * plane + px_idx] = leaky(sum2);
        }
        if (oc0 + 3 < out_ch) {
            out_buf[(oc0 + 3) * plane + px_idx] = leaky(sum3);
        }
    }
}
"#;

/// `open_frame_gen_se.comp`: squeeze-and-excitation over the 96
/// bottleneck channels, in place in `in_a`. One group. c0 = (plane,
/// fc0_w, fc0_b, fc2_w), c1.x = fc2_b.
const SE: &str = r#"
groupshared float s_partial[32][8];
groupshared float s_mean[96];
groupshared float s_mid[12];
groupshared float s_scale[96];

[numthreads(8, 32, 1)]
void main(uint3 local : SV_GroupThreadID, uint tid : SV_GroupIndex) {
    uint plane_size = c0.x;
    uint fc0_w = c0.y;
    uint fc0_b = c0.z;
    uint fc2_w = c0.w;
    uint fc2_b = c1.x;
    uint lx = local.x;
    uint ly = local.y;
    float inv_plane = 1.0 / float(max(1u, plane_size));

    [unroll] for (uint k = 0; k < 3; k++) {
        uint c = ly + k * 32;
        uint base = c * plane_size;
        float acc = 0.0;
        for (uint i = lx; i < plane_size; i += 8) {
            acc += in_a[base + i];
        }
        s_partial[ly][lx] = acc;
        GroupMemoryBarrierWithGroupSync();
        if (lx == 0) {
            float sum = s_partial[ly][0] + s_partial[ly][1] + s_partial[ly][2] + s_partial[ly][3] +
                        s_partial[ly][4] + s_partial[ly][5] + s_partial[ly][6] + s_partial[ly][7];
            s_mean[c] = sum * inv_plane;
        }
        GroupMemoryBarrierWithGroupSync();
    }

    if (tid < 12) {
        float m = weights[fc0_b + tid];
        uint w_row = fc0_w + tid * 96;
        for (uint j = 0; j < 96; j++) {
            m += weights[w_row + j] * s_mean[j];
        }
        s_mid[tid] = max(0.0, m);
    }
    GroupMemoryBarrierWithGroupSync();

    if (tid < 96) {
        float logit = weights[fc2_b + tid];
        uint w2_row = fc2_w + tid * 12;
        [unroll] for (uint m = 0; m < 12; m++) {
            logit += weights[w2_row + m] * s_mid[m];
        }
        s_scale[tid] = 1.0 / (1.0 + exp(-logit));
    }
    GroupMemoryBarrierWithGroupSync();

    [unroll] for (uint k2 = 0; k2 < 3; k2++) {
        uint c = ly + k2 * 32;
        uint base = c * plane_size;
        float scale = s_scale[c];
        for (uint i = lx; i < plane_size; i += 8) {
            in_a[base + i] *= scale;
        }
    }
}
"#;

/// `open_frame_gen_head.comp`: the head's 3x3 convolutions over 32
/// channels. Mode 0: 32 -> 32 with LeakyReLU into `out_buf`; mode 1:
/// 32 -> 3 into the flow and mask texture (flow in picture units, mask by
/// a sigmoid). c0 = (width, height, mode, w_offset), c1 = (b_offset,
/// flow_norm_x bits, flow_norm_y bits).
const HEAD: &str = r#"
groupshared float s_in[100];
groupshared float s_k[4][9];
groupshared float s_bias[4];
groupshared float s_out[64][3];

[numthreads(8, 8, 4)]
void main(uint3 group : SV_GroupID, uint3 local : SV_GroupThreadID, uint tid : SV_GroupIndex) {
    uint width = c0.x;
    uint height = c0.y;
    uint mode = c0.z;
    uint w_offset = c0.w;
    uint b_offset = c1.x;
    float flow_norm_x = asfloat(c1.y);
    float flow_norm_y = asfloat(c1.z);
    uint lx = local.x;
    uint ly = local.y;
    uint lz = local.z;
    uint ox = group.x * 8 + lx;
    uint oy = group.y * 8 + ly;
    int tile_x0 = int(group.x * 8) - 1;
    int tile_y0 = int(group.y * 8) - 1;
    uint oc_base = mode == 0 ? group.z * 4 : 0;
    uint oc_count = mode == 0 ? 4 : 3;
    uint oc = oc_base + lz;
    bool active_ch = lz < oc_count;

    if (tid < oc_count) {
        s_bias[tid] = weights[b_offset + oc_base + tid];
    }
    GroupMemoryBarrierWithGroupSync();

    float sum = active_ch ? s_bias[lz] : 0.0;

    for (uint ic = 0; ic < 32; ic++) {
        if (tid < 100) {
            uint ty = tid / 10;
            uint tx = tid - ty * 10;
            int ix = tile_x0 + int(tx);
            int iy = tile_y0 + int(ty);
            float v = 0.0;
            if (ix >= 0 && iy >= 0 && ix < int(width) && iy < int(height)) {
                v = in_a[(ic * height + uint(iy)) * width + uint(ix)];
            }
            s_in[tid] = v;
        } else if (tid < 100 + oc_count * 9) {
            uint k_idx = tid - 100;
            uint ch = k_idx / 9;
            uint tap = k_idx - ch * 9;
            s_k[ch][tap] = weights[w_offset + (oc_base + ch) * 288 + ic * 9 + tap];
        }
        GroupMemoryBarrierWithGroupSync();

        if (active_ch && ox < width && oy < height) {
            uint row0 = ly * 10 + lx;
            uint row1 = row0 + 10;
            uint row2 = row1 + 10;
            sum += s_k[lz][0] * s_in[row0] + s_k[lz][1] * s_in[row0 + 1] + s_k[lz][2] * s_in[row0 + 2] +
                   s_k[lz][3] * s_in[row1] + s_k[lz][4] * s_in[row1 + 1] + s_k[lz][5] * s_in[row1 + 2] +
                   s_k[lz][6] * s_in[row2] + s_k[lz][7] * s_in[row2 + 1] + s_k[lz][8] * s_in[row2 + 2];
        }
        GroupMemoryBarrierWithGroupSync();
    }

    if (mode != 0 && active_ch) {
        s_out[ly * 8 + lx][lz] = sum;
    }
    GroupMemoryBarrierWithGroupSync();
    if (mode == 0) {
        if (ox < width && oy < height) {
            out_buf[(oc * height + oy) * width + ox] = leaky(sum);
        }
    } else {
        if (lz == 0 && ox < width && oy < height) {
            uint px = ly * 8 + lx;
            float2 flow_uv = float2(s_out[px][0] * flow_norm_x, s_out[px][1] * flow_norm_y);
            float mask = 1.0 / (1.0 + exp(-s_out[px][2]));
            out_image[uint2(ox, oy)] = float4(flow_uv, mask, 1.0);
        }
    }
}
"#;

/// `open_frame_gen_warp.comp`: both pictures warped toward the blend
/// along the flow, mixed by the mask, then a five-tap sharpening held to
/// the warped neighbours' range. c0 = (inv_w, inv_h, w, h) as float bits,
/// c1 = (blend, sharpness) as float bits.
const WARP: &str = r#"
float3 warp_fetch(Texture2D<float4> tex, float2 uv) {
    return tex.SampleLevel(linear_clamp, saturate(uv), 0).rgb;
}

[numthreads(16, 16, 1)]
void main(uint3 gid : SV_DispatchThreadID) {
    float2 inv_size = float2(asfloat(c0.x), asfloat(c0.y));
    float2 size = float2(asfloat(c0.z), asfloat(c0.w));
    float blend = asfloat(c1.x);
    float sharpness = asfloat(c1.y);
    int2 px = int2(gid.xy);
    if (px.x >= int(size.x) || px.y >= int(size.y)) {
        return;
    }
    float2 uv = (float2(px) + 0.5) * inv_size;
    float3 fm = flow_mask.SampleLevel(linear_clamp, uv, 0).xyz;
    float2 flow_uv = fm.xy;
    float mask = saturate(fm.z);

    float2 uv0 = uv + flow_uv * blend;
    float2 uv1 = uv + flow_uv * (blend - 1.0);
    float4 s0 = prev_frame.SampleLevel(linear_clamp, saturate(uv0), 0);
    float4 s1 = curr_frame.SampleLevel(linear_clamp, saturate(uv1), 0);
    float3 color = lerp(s1.rgb, s0.rgb, mask);

    if (sharpness > 0.0) {
        float2 dx = float2(inv_size.x, 0.0);
        float2 dy = float2(0.0, inv_size.y);
        float3 n = lerp(warp_fetch(curr_frame, uv1 - dy), warp_fetch(prev_frame, uv0 - dy), mask);
        float3 s = lerp(warp_fetch(curr_frame, uv1 + dy), warp_fetch(prev_frame, uv0 + dy), mask);
        float3 e = lerp(warp_fetch(curr_frame, uv1 + dx), warp_fetch(prev_frame, uv0 + dx), mask);
        float3 w = lerp(warp_fetch(curr_frame, uv1 - dx), warp_fetch(prev_frame, uv0 - dx), mask);
        float3 mn = min(min(min(n, s), min(e, w)), color);
        float3 mx = max(max(max(n, s), max(e, w)), color);
        float3 avg = 0.25 * (n + s + e + w);
        color = clamp(color + (color - avg) * sharpness, mn, mx);
    }

    float alpha = lerp(s1.a, s0.a, mask);
    out_image[px] = float4(color, alpha);
}
"#;

/// The passes, by name, in [`Pass`]'s order.
const PASSES: [(&str, &str); 6] = [
    ("prep", PREP),
    ("depthwise", DW3X3),
    ("pointwise", PW1X1),
    ("squeeze-excitation", SE),
    ("head", HEAD),
    ("warp", WARP),
];

fn source(pass: &str) -> String {
    format!("{COMMON}\n{pass}")
}

/// The heap, root signature and pipelines, made once.
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    /// prep, depthwise, pointwise, squeeze-excitation, head, warp.
    pipelines: [ID3D12PipelineState; 6],
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

const PREP_AT: usize = 0;
const DW_AT: usize = 1;
const PW_AT: usize = 2;
const SE_AT: usize = 3;
const HEAD_AT: usize = 4;
const WARP_AT: usize = 5;

// Root parameters.
const ROOT_CONSTANTS: u32 = 0;
const ROOT_IN_A: u32 = 1;
const ROOT_IN_B: u32 = 2;
const ROOT_OUT: u32 = 3;
const ROOT_WEIGHTS: u32 = 4;
const ROOT_TABLE: u32 = 5;

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| {
        Pass::new(device)
            .map_err(|e| give_up(format!("its shaders, heap or root signature ({e})")))
            .ok()
    })
    .as_ref()
}

fn root_view(kind: D3D12_ROOT_PARAMETER_TYPE, register: u32) -> D3D12_ROOT_PARAMETER {
    D3D12_ROOT_PARAMETER {
        ParameterType: kind,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR {
                ShaderRegister: register,
                RegisterSpace: 0,
            },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        use windows::core::s;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        // t0..t2, then u3.
        let ranges = [
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 3,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            },
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 1,
                BaseShaderRegister: 3,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 3,
            },
        ];
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
            root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
            root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 1),
            root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 2),
            root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MipLODBias: 0.0,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            BorderColor: D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
            MinLOD: 0.0,
            MaxLOD: 0.0,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let mut codes = Vec::with_capacity(PASSES.len());
        for (_, code) in PASSES {
            codes.push(crate::host::compile(
                &source(code),
                s!("main"),
                s!("cs_5_1"),
            )?);
        }
        // SAFETY: the descriptions point at live parameters, ranges, sampler
        // and code; the blob's bytes are used before it is dropped.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(
                blob.GetBufferPointer().cast::<u8>(),
                blob.GetBufferSize(),
            );
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let pipeline = |code: &[u8]| -> windows::core::Result<ID3D12PipelineState> {
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                })
            };
            let pipelines = [
                pipeline(&codes[PREP_AT])?,
                pipeline(&codes[DW_AT])?,
                pipeline(&codes[PW_AT])?,
                pipeline(&codes[SE_AT])?,
                pipeline(&codes[HEAD_AT])?,
                pipeline(&codes[WARP_AT])?,
            ];
            let views: ID3D12DescriptorHeap =
                device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: VIEWS,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                pipelines,
            })
        }
    }
}

/// The state [`Targets::previous`] rests in between our lists.
pub(crate) const PREVIOUS_REST: D3D12_RESOURCE_STATES =
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// The state the flow and mask texture rests in between our lists.
const FLOW_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

/// The network's working buffers: each made in the common state, which a
/// buffer leaves for what a list uses it as and returns to when the list
/// has run (D3D12's implicit promotion and decay of buffers).
struct Buffers {
    xs: ID3D12Resource,
    s1: ID3D12Resource,
    s2: ID3D12Resource,
    s3: ID3D12Resource,
    scratch_a: ID3D12Resource,
    scratch_b: ID3D12Resource,
    weights: ID3D12Resource,
    /// The weights' upload, kept: our first list copies from it.
    upload: ID3D12Resource,
}

/// What the generator keeps between frames.
pub(crate) struct Targets {
    pub(crate) previous: ID3D12Resource,
    flow: ID3D12Resource,
    buffers: Buffers,
    base: [u32; 2],
    /// The weights are in `buffers.weights` (copied on a list that ran).
    weights_in: bool,
    /// The list being made copies the weights ([`Targets::record`]).
    copy_sent: AtomicBool,
    /// The pictures' width, height and format.
    pub(crate) made_for: (u32, u32, i32),
    /// `previous` holds a picture of the title's, the one before this.
    pub(crate) has_previous: bool,
}

// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Targets {}

fn buffer_desc(bytes: u64, uav: bool) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes.max(4),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: if uav {
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
        } else {
            D3D12_RESOURCE_FLAG_NONE
        },
        ..Default::default()
    }
}

/// An upload buffer holding the weights as floats.
fn weights_upload(device: &ID3D12Device) -> Option<ID3D12Resource> {
    let floats = weights();
    let bytes = (floats.len() * 4) as u64;
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of an upload buffer, mapped, written with as
    // many bytes as it holds, and unmapped.
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &buffer_desc(bytes, false),
                D3D12_RESOURCE_STATE_GENERIC_READ,
                None,
                &mut made,
            )
            .ok()?;
        let made = made?;
        let mut data = std::ptr::null_mut();
        made.Map(0, None, Some(&mut data)).ok()?;
        std::ptr::copy_nonoverlapping(
            floats.as_ptr().cast::<u8>(),
            data.cast::<u8>(),
            bytes as usize,
        );
        made.Unmap(0, None);
        crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, &made);
        Some(made)
    }
}

impl Targets {
    /// Ours for pictures of `size` and `format`, made with `make` (the
    /// frame generation's own resource maker, which counts them), or
    /// `None` and the generator given up where it cannot run on this host.
    pub(crate) fn new(
        size: [u32; 2],
        format: DXGI_FORMAT,
        make: impl Fn(&D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES) -> Option<ID3D12Resource>,
    ) -> Option<Targets> {
        let host = crate::host::host()?;
        if !crate::flowfg::usable(&host.device, format) {
            give_up(format!(
                "the picture's format {} cannot be sampled and stored by shaders on this card",
                format.0
            ));
            return None;
        }
        pass(&host.device)?;
        let base = base_size(size);
        let [w2, h2] = [base[0] / 2, base[1] / 2];
        let [w4, h4] = [base[0] / 4, base[1] / 4];
        let p = |w: u32, h: u32| u64::from(w) * u64::from(h);
        let (p2, p4, p8, p16) = (
            p(w2, h2),
            p(w4, h4),
            p(base[0] / 8, base[1] / 8),
            p(base[0] / 16, base[1] / 16),
        );
        let floats = |n: u64| make(&buffer_desc(n * 4, true), D3D12_RESOURCE_STATE_COMMON);
        let picture = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size[0]),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };
        let flow = D3D12_RESOURCE_DESC {
            Width: u64::from(w4),
            Height: h4,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..picture
        };
        let Some(upload) = weights_upload(&host.device) else {
            give_up("no upload buffer for its weights".to_owned());
            return None;
        };
        let buffers = Buffers {
            xs: floats(6 * p2)?,
            s1: floats(48 * p4)?,
            s2: floats(96 * p8)?,
            s3: floats(128 * p16)?,
            scratch_a: floats((112 * p4).max(192 * p8).max(224 * p16))?,
            scratch_b: floats((32 * p4).max(64 * p8).max(96 * p16))?,
            weights: make(
                &buffer_desc(WEIGHT_COUNT as u64 * 4, false),
                D3D12_RESOURCE_STATE_COMMON,
            )?,
            upload,
        };
        let made = Targets {
            previous: make(&picture, PREVIOUS_REST)?,
            flow: make(&flow, FLOW_REST)?,
            buffers,
            base,
            weights_in: false,
            copy_sent: AtomicBool::new(false),
            made_for: (size[0], size[1], format.0),
            has_previous: false,
        };
        tracing::info!(
            picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
            base = format_args!("{}x{}", base[0], base[1]),
            "neural frame generation (Open-Frame-gen NanoModel): targets made"
        );
        Some(made)
    }

    /// The list [`Targets::record`] recorded into ran (`ran`) or did not:
    /// the weights it copied are in place only if it ran.
    pub(crate) fn ran(&mut self, ran: bool) {
        if std::mem::take(self.copy_sent.get_mut()) && ran {
            self.weights_in = true;
        }
    }

    /// Records the network from [`Targets::previous`] to `current`, then
    /// one warp into each of `outputs` at even steps between them.
    /// `current` must be readable by non-pixel shaders and each output in
    /// the unordered access state; ours are left in their states of rest.
    /// False where nothing was recorded.
    pub(crate) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        current: &ID3D12Resource,
        outputs: &[ID3D12Resource],
    ) -> bool {
        let Some(host) = crate::host::host() else {
            return false;
        };
        let Some(pass) = pass(&host.device) else {
            return false;
        };
        let format = DXGI_FORMAT(self.made_for.2);
        let size = [self.made_for.0, self.made_for.1];
        let b = &self.buffers;
        let srv = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        let uav = |format: DXGI_FORMAT| D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        };
        // Four views from the ring: older picture, newer picture, flow (or
        // a null view), the image written.
        let table = |flow_in: bool, out: &ID3D12Resource, out_format| {
            let slot = pass.next.fetch_add(1, Relaxed) % (VIEWS / 4) * 4;
            let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: pass.cpu + ((slot + at) * pass.step) as usize,
            };
            // SAFETY: slots of our heap no list still reads (the ring is
            // longer than our lists run behind); live resources or a null
            // view with a full description.
            unsafe {
                host.device
                    .CreateShaderResourceView(&self.previous, Some(&srv(format)), cpu(0));
                host.device
                    .CreateShaderResourceView(current, Some(&srv(format)), cpu(1));
                host.device.CreateShaderResourceView(
                    flow_in.then_some(&self.flow),
                    Some(&srv(DXGI_FORMAT_R16G16B16A16_FLOAT)),
                    cpu(2),
                );
                host.device.CreateUnorderedAccessView(
                    out,
                    None::<&ID3D12Resource>,
                    Some(&uav(out_format)),
                    cpu(3),
                );
            }
            D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: pass.gpu + u64::from(slot * pass.step),
            }
        };
        let gpu = |r: &ID3D12Resource| {
            // SAFETY: a live buffer.
            unsafe { r.GetGPUVirtualAddress() }
        };
        let base = self.base;
        let [w2, h2] = [base[0] / 2, base[1] / 2];
        let [w4, h4] = [base[0] / 4, base[1] / 4];
        let [w8, h8] = [base[0] / 8, base[1] / 8];
        let [w16, h16] = [base[0] / 16, base[1] / 16];
        let transition = crate::host::transition;
        let hdr = u32::from(format == DXGI_FORMAT_R16G16B16A16_FLOAT);
        // The image table for the network's passes (the prep reads both
        // pictures; the head's last pass writes the flow).
        let net_table = table(false, &self.flow, DXGI_FORMAT_R16G16B16A16_FLOAT);
        // SAFETY: an open list; our heap, root signature and pipelines live
        // for the process; the resources are kept alive by the caller (ours
        // in `self`) until the list has run, in the states the caller and
        // this say.
        unsafe {
            let uav_barrier = || {
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                            pResource: std::mem::ManuallyDrop::new(None),
                        }),
                    },
                }]);
            };
            if !self.weights_in {
                self.copy_sent.store(true, Relaxed);
                list.CopyBufferRegion(&b.weights, 0, &b.upload, 0, WEIGHT_COUNT as u64 * 4);
                list.ResourceBarrier(&[transition(
                    &b.weights,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                )]);
            }
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetComputeRootShaderResourceView(ROOT_WEIGHTS, gpu(&b.weights));
            list.SetComputeRootDescriptorTable(ROOT_TABLE, net_table);
            let constants = |c: [u32; 12]| {
                list.SetComputeRoot32BitConstants(ROOT_CONSTANTS, CONSTANTS, c.as_ptr().cast(), 0)
            };
            let views = |a: &ID3D12Resource, bb: &ID3D12Resource, out: &ID3D12Resource| {
                list.SetComputeRootUnorderedAccessView(ROOT_IN_A, gpu(a));
                list.SetComputeRootUnorderedAccessView(ROOT_IN_B, gpu(bb));
                list.SetComputeRootUnorderedAccessView(ROOT_OUT, gpu(out));
            };
            let dw = |a: &ID3D12Resource,
                      bb: &ID3D12Resource,
                      out: &ID3D12Resource,
                      [in_w, in_h, out_w, out_h]: [u32; 4],
                      ch: u32,
                      [stride, mode, ch_a]: [u32; 3],
                      [w_off, b_off]: [u32; 2]| {
                list.SetPipelineState(&pass.pipelines[DW_AT]);
                views(a, bb, out);
                constants([
                    in_w, in_h, out_w, out_h, stride, mode, ch_a, w_off, b_off, 0, 0, 0,
                ]);
                list.Dispatch(out_w.div_ceil(16), out_h.div_ceil(16), ch);
                uav_barrier();
            };
            let pw = |a: &ID3D12Resource,
                      out: &ID3D12Resource,
                      [w, h]: [u32; 2],
                      in_ch: u32,
                      out_ch: u32,
                      [w_off, b_off]: [u32; 2]| {
                list.SetPipelineState(&pass.pipelines[PW_AT]);
                views(a, a, out);
                constants([w, h, in_ch, out_ch, w_off, b_off, 0, 0, 0, 0, 0, 0]);
                list.Dispatch(w.div_ceil(8), h.div_ceil(8), out_ch.div_ceil(16));
                uav_barrier();
            };
            // 1. Both pictures, 2x2 averaged, into xs.
            list.SetPipelineState(&pass.pipelines[PREP_AT]);
            views(&b.xs, &b.xs, &b.xs);
            constants([w2, h2, hdr, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            list.Dispatch(w2.div_ceil(16), h2.div_ceil(16), 1);
            uav_barrier();
            // 2. Encoder.
            dw(
                &b.xs,
                &b.xs,
                &b.scratch_a,
                [w2, h2, w4, h4],
                6,
                [2, 0, 0],
                [E1_DW_W, E1_DW_B],
            );
            pw(&b.scratch_a, &b.s1, [w4, h4], 6, 48, [E1_PW_W, E1_PW_B]);
            dw(
                &b.s1,
                &b.s1,
                &b.scratch_a,
                [w4, h4, w8, h8],
                48,
                [2, 0, 0],
                [E2_DW_W, E2_DW_B],
            );
            pw(&b.scratch_a, &b.s2, [w8, h8], 48, 96, [E2_PW_W, E2_PW_B]);
            dw(
                &b.s2,
                &b.s2,
                &b.scratch_a,
                [w8, h8, w16, h16],
                96,
                [2, 0, 0],
                [E3_DW_W, E3_DW_B],
            );
            pw(&b.scratch_a, &b.s3, [w16, h16], 96, 128, [E3_PW_W, E3_PW_B]);
            // 3. Bottleneck and squeeze-excitation.
            dw(
                &b.s3,
                &b.s3,
                &b.scratch_a,
                [w16, h16, w16, h16],
                128,
                [1, 0, 0],
                [BTN_DW_W, BTN_DW_B],
            );
            pw(
                &b.scratch_a,
                &b.scratch_b,
                [w16, h16],
                128,
                96,
                [BTN_PW_W, BTN_PW_B],
            );
            list.SetPipelineState(&pass.pipelines[SE_AT]);
            views(&b.scratch_b, &b.scratch_b, &b.scratch_b);
            constants([
                w16 * h16,
                SE_FC0_W,
                SE_FC0_B,
                SE_FC2_W,
                SE_FC2_B,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ]);
            list.Dispatch(1, 1, 1);
            uav_barrier();
            // 4. Decoder.
            dw(
                &b.scratch_b,
                &b.s3,
                &b.scratch_a,
                [w16, h16, w16, h16],
                224,
                [1, 1, 96],
                [D1_DW_W, D1_DW_B],
            );
            pw(
                &b.scratch_a,
                &b.scratch_b,
                [w16, h16],
                224,
                96,
                [D1_PW_W, D1_PW_B],
            );
            dw(
                &b.scratch_b,
                &b.s2,
                &b.scratch_a,
                [w8, h8, w8, h8],
                192,
                [1, 2, 96],
                [D2_DW_W, D2_DW_B],
            );
            pw(
                &b.scratch_a,
                &b.scratch_b,
                [w8, h8],
                192,
                64,
                [D2_PW_W, D2_PW_B],
            );
            dw(
                &b.scratch_b,
                &b.s1,
                &b.scratch_a,
                [w4, h4, w4, h4],
                112,
                [1, 2, 64],
                [D3_DW_W, D3_DW_B],
            );
            pw(
                &b.scratch_a,
                &b.scratch_b,
                [w4, h4],
                112,
                32,
                [D3_PW_W, D3_PW_B],
            );
            // 5. Head: 32 -> 32, then 32 -> flow and mask.
            list.SetPipelineState(&pass.pipelines[HEAD_AT]);
            views(&b.scratch_b, &b.scratch_b, &b.scratch_a);
            constants([w4, h4, 0, HEAD0_W, HEAD0_B, 0, 0, 0, 0, 0, 0, 0]);
            list.Dispatch(w4.div_ceil(8), h4.div_ceil(8), 8);
            uav_barrier();
            let norm_x = 4.0f32 / (base[0].saturating_sub(1).max(1)) as f32;
            let norm_y = 4.0f32 / (base[1].saturating_sub(1).max(1)) as f32;
            views(&b.scratch_a, &b.scratch_a, &b.scratch_b);
            constants([
                w4,
                h4,
                1,
                HEAD2_W,
                HEAD2_B,
                norm_x.to_bits(),
                norm_y.to_bits(),
                0,
                0,
                0,
                0,
                0,
            ]);
            list.Dispatch(w4.div_ceil(8), h4.div_ceil(8), 1);
            list.ResourceBarrier(&[transition(
                &self.flow,
                FLOW_REST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            )]);
            // 6. A warp into each output.
            list.SetPipelineState(&pass.pipelines[WARP_AT]);
            let count = outputs.len() as f32;
            for (k, out) in outputs.iter().enumerate() {
                let at = table(true, out, format);
                let blend = (k as f32 + 1.0) / (count + 1.0);
                list.SetComputeRootDescriptorTable(ROOT_TABLE, at);
                constants([
                    (1.0 / size[0] as f32).to_bits(),
                    (1.0 / size[1] as f32).to_bits(),
                    (size[0] as f32).to_bits(),
                    (size[1] as f32).to_bits(),
                    blend.to_bits(),
                    SHARPNESS.to_bits(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ]);
                list.Dispatch(size[0].div_ceil(16), size[1].div_ceil(16), 1);
            }
            list.ResourceBarrier(&[transition(
                &self.flow,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                FLOW_REST,
            )]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{PASSES, WEIGHT_COUNT, WEIGHTS, base_size, half, source, weights};

    #[cfg(windows)]
    #[test]
    fn every_shader_compiles() {
        use windows::core::s;
        for (name, pass) in PASSES {
            let code = crate::host::compile(&source(pass), s!("main"), s!("cs_5_1"))
                .unwrap_or_else(|e| panic!("the {name} shader failed to compile: {e}"));
            assert!(
                code.len() > 64,
                "the {name} shader's code is unexpectedly small"
            );
        }
    }

    #[test]
    fn weights_are_the_models() {
        assert_eq!(WEIGHTS.len(), WEIGHT_COUNT * 2);
        let w = weights();
        assert_eq!(w.len(), WEIGHT_COUNT);
        assert!(w.iter().all(|v| v.is_finite()));
        // The first weight, 0x4633 as Veshiru's array holds it.
        assert_eq!(w[0], half(0x4633));
        assert!((w[0] - 6.1992188).abs() < 1e-6, "{}", w[0]);
    }

    #[test]
    fn half_floats_decode() {
        assert_eq!(half(0x0000), 0.0);
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0xC000), -2.0);
        assert_eq!(half(0x7BFF), 65504.0);
        assert_eq!(half(0x0001), 2.0f32.powi(-24));
        assert!(half(0x7C00).is_infinite());
    }

    #[test]
    fn base_size_is_capped_and_on_sixteens() {
        assert_eq!(base_size([1280, 720]), [640, 368]);
        assert_eq!(base_size([1920, 1080]), [640, 368]);
        assert_eq!(base_size([1920, 1200]), [576, 368]);
        assert_eq!(base_size([800, 600]), [400, 304]);
        assert_eq!(base_size([64, 64]), [64, 64]);
    }
}
