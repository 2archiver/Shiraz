//! Shiraz: frame generation from the title's pictures alone, built in.
//!
//! A port of Veshiru's "FSR3" generator (GPL-3.0, 2archiver/veshiru:
//! `host_shaders/fsr3_optical_flow.comp`, `fsr3_frame_interpolation.comp`
//! and `present/fsr3_frame_gen.cpp`), which runs on the GTX 1650 that
//! Veshiru is tuned on. It needs no runtime download, no motion vectors,
//! no depth and no camera: an optical flow pass estimates motion between
//! the last picture and this one at a small size (at most 640x360), and an
//! interpolation pass warps both pictures toward the moment between them,
//! with colour-difference occlusion and an anti-flicker blend toward the
//! unwarped picture. It is cheaper and rougher than FSR's frame
//! generation: thin moving things and fast camera turns can smear.
//!
//! [`crate::dlssfg`] runs it as its third generator: it owns the pacing,
//! the pictures and the lists; this module owns the two compute passes and
//! the textures they keep between frames ([`Targets`]).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Threads in each direction of a group, as Veshiru's shaders.
const GROUP_DIM: u32 = 16;

/// Views in our heap, used as a ring: a dispatch writes four (three read,
/// one written), which last until its list has run. Our lists run a few
/// frames behind at most, and a frame dispatches at most four times.
const VIEWS: u32 = 256;

/// The flow pass's size: half the picture's, at most 640x360, as Veshiru's
/// `ComputeFlowExtent` at its default flow scale.
pub(crate) fn flow_size(picture: [u32; 2]) -> [u32; 2] {
    let (w, h) = (picture[0] as f32 * 0.5, picture[1] as f32 * 0.5);
    let cap = 1.0f32.min(640.0 / w.max(1.0)).min(360.0 / h.max(1.0));
    [((w * cap).round() as u32).max(1), ((h * cap).round() as u32).max(1)]
}

/// Why the generator was given up for the run, once it was.
static GIVEN_UP: OnceLock<String> = OnceLock::new();

/// Why it cannot run in this run, if it cannot.
pub(crate) fn given_up() -> Option<&'static String> {
    GIVEN_UP.get()
}

fn give_up(why: String) {
    if GIVEN_UP.set(why.clone()).is_ok() {
        tracing::warn!("optical flow frame generation: given up for the run: {why}");
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Params {
    inv_size: [f32; 2],
    size: [f32; 2],
    blend: f32,
    _pad: [f32; 3],
}

const CONSTANTS: u32 = (size_of::<Params>() / 4) as u32;
const _: () = assert!(CONSTANTS == 8);

const COMMON: &str = r#"
cbuffer Params : register(b0) {
    float2 g_inv_size;
    float2 g_size;
    float g_blend;
    float3 g_pad;
};

Texture2D<float4> g_current : register(t0);
Texture2D<float4> g_previous : register(t1);
Texture2D<float2> g_motion_in : register(t2);
SamplerState g_linear : register(s0);

float rgb2luma(float3 c) {
    return dot(saturate(c), float3(0.299, 0.587, 0.114));
}
"#;

/// Veshiru's `fsr3_optical_flow.comp`: per pixel of the flow size, the
/// offset into the last picture that best matches this one's luma, by a
/// diamond search of radius 2 then 1, with small motions faded out.
const FLOW: &str = r#"
RWTexture2D<float2> g_motion : register(u0);

#define TILE 16
#define BORDER 2
#define PADDED 20
groupshared float s_curr_luma[PADDED * PADDED];

float cached_luma(int2 local) {
    int2 p = local + int2(BORDER, BORDER);
    return s_curr_luma[p.y * PADDED + p.x];
}

[numthreads(16, 16, 1)]
void main(uint3 tid : SV_DispatchThreadID, uint3 gid : SV_GroupID, uint3 lid : SV_GroupThreadID) {
    int2 tile_origin = int2(gid.xy) * TILE;
    uint thread_id = lid.y * TILE + lid.x;
    for (uint i = thread_id; i < PADDED * PADDED; i += TILE * TILE) {
        int2 coord = tile_origin + int2(i % PADDED, i / PADDED) - int2(BORDER, BORDER);
        float2 tile_uv = (float2(coord) + 0.5) * g_inv_size;
        s_curr_luma[i] = rgb2luma(g_current.SampleLevel(g_linear, tile_uv, 0).rgb);
    }
    GroupMemoryBarrierWithGroupSync();

    int2 pixel = int2(tid.xy);
    if (pixel.x >= (int)g_size.x || pixel.y >= (int)g_size.y) {
        return;
    }
    float2 uv = (float2(pixel) + 0.5) * g_inv_size;
    float curr_luma = cached_luma(int2(lid.xy));
    float center_diff = abs(curr_luma - rgb2luma(g_previous.SampleLevel(g_linear, uv, 0).rgb));
    if (center_diff < 0.002) {
        g_motion[pixel] = float2(0.0, 0.0);
        return;
    }

    float2 best = float2(0.0, 0.0);
    float min_diff = center_diff;
    static const float2 large[4] = { float2(0.0, -2.0), float2(-2.0, 0.0), float2(2.0, 0.0), float2(0.0, 2.0) };
    [unroll] for (int a = 0; a < 4; ++a) {
        float luma = rgb2luma(g_previous.SampleLevel(g_linear, uv + large[a] * g_inv_size, 0).rgb);
        float d = abs(curr_luma - luma) + 0.04 * length(large[a]);
        if (d < min_diff) {
            min_diff = d;
            best = large[a];
        }
    }
    static const float2 small[4] = { float2(0.0, -1.0), float2(-1.0, 0.0), float2(1.0, 0.0), float2(0.0, 1.0) };
    float2 center = best;
    [unroll] for (int b = 0; b < 4; ++b) {
        float2 cand = center + small[b];
        float luma = rgb2luma(g_previous.SampleLevel(g_linear, uv + cand * g_inv_size, 0).rgb);
        float d = abs(curr_luma - luma) + 0.04 * length(cand);
        if (d < min_diff) {
            min_diff = d;
            best = cand;
        }
    }
    // Motions under about half a pixel are noise: faded to nothing.
    float len = length(best);
    if (len < 0.5) {
        best *= len * 2.0;
    }
    g_motion[pixel] = best;
}
"#;

/// Veshiru's `fsr3_frame_interpolation.comp`: per pixel of the picture, the
/// 3x3 median of the flow, both pictures warped toward `g_blend` along it,
/// blended with colour-difference occlusion, then toward the unwarped
/// blend where the motion is small (anti-flicker).
const INTERPOLATE: &str = r#"
RWTexture2D<float4> g_out : register(u0);

void sort5(inout float a[5]) {
    [unroll] for (int i = 1; i < 5; i++) {
        [unroll] for (int j = i; j > 0; j--) {
            float lo = min(a[j - 1], a[j]);
            float hi = max(a[j - 1], a[j]);
            a[j - 1] = lo;
            a[j] = hi;
        }
    }
}

float median9(float v[9]) {
    float lo[5] = { v[0], v[1], v[2], v[3], v[4] };
    sort5(lo);
    [unroll] for (int i = 5; i < 9; i++) {
        if (v[i] < lo[4]) {
            lo[4] = v[i];
            sort5(lo);
        }
    }
    return lo[4];
}

float2 motion_median(float2 uv, float2 texel) {
    float4 x0 = g_motion_in.GatherRed(g_linear, uv + float2(-0.5, -0.5) * texel);
    float4 x1 = g_motion_in.GatherRed(g_linear, uv + float2( 0.5, -0.5) * texel);
    float4 x2 = g_motion_in.GatherRed(g_linear, uv + float2(-0.5,  0.5) * texel);
    float4 x3 = g_motion_in.GatherRed(g_linear, uv + float2( 0.5,  0.5) * texel);
    float4 y0 = g_motion_in.GatherGreen(g_linear, uv + float2(-0.5, -0.5) * texel);
    float4 y1 = g_motion_in.GatherGreen(g_linear, uv + float2( 0.5, -0.5) * texel);
    float4 y2 = g_motion_in.GatherGreen(g_linear, uv + float2(-0.5,  0.5) * texel);
    float4 y3 = g_motion_in.GatherGreen(g_linear, uv + float2( 0.5,  0.5) * texel);
    float2 c = g_motion_in.SampleLevel(g_linear, uv, 0);
    float xs[9] = { x0.w, x1.w, x1.z, x0.x, c.x, x1.y, x2.x, x3.x, x3.y };
    float ys[9] = { y0.w, y1.w, y1.z, y0.x, c.y, y1.y, y2.x, y3.x, y3.y };
    return float2(median9(xs), median9(ys));
}

[numthreads(16, 16, 1)]
void main(uint3 tid : SV_DispatchThreadID) {
    int2 pixel = int2(tid.xy);
    if (pixel.x >= (int)g_size.x || pixel.y >= (int)g_size.y) {
        return;
    }
    float2 uv = (float2(pixel) + 0.5) * g_inv_size;
    uint mw, mh;
    g_motion_in.GetDimensions(mw, mh);
    float2 motion_size = float2(mw, mh);
    float2 motion = motion_median(uv, 1.0 / motion_size) / motion_size;

    float2 forward_uv = saturate(uv + motion * g_blend);
    float2 backward_uv = saturate(uv - motion * (1.0 - g_blend));
    float4 forward_color = g_previous.SampleLevel(g_linear, forward_uv, 0);
    float4 backward_color = g_current.SampleLevel(g_linear, backward_uv, 0);

    float3 color_diff = abs(forward_color.rgb - backward_color.rgb);
    float occlusion = saturate(dot(color_diff, float3(0.333, 0.333, 0.333)) * 2.0);
    float alpha = lerp(g_blend, 0.5, occlusion * 0.4);
    float4 interpolated = lerp(forward_color, backward_color, alpha);

    float magnitude = length(motion * g_size);
    float direct_weight = exp(-magnitude * 0.5);
    float4 center_color = lerp(g_previous.SampleLevel(g_linear, uv, 0), g_current.SampleLevel(g_linear, uv, 0), g_blend);
    g_out[pixel] = lerp(interpolated, center_color, direct_weight * 0.3);
}
"#;

fn source(pass: &str) -> String {
    format!("{COMMON}\n{pass}")
}

/// The heap, root signature and both pipelines, made once.
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    flow: ID3D12PipelineState,
    interpolate: ID3D12PipelineState,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| Pass::new(device).map_err(|e| give_up(format!("its shaders, heap or root signature ({e})"))).ok())
        .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        use windows::core::s;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        // t0..t2, then u0.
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
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 3,
            },
        ];
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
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
        let flow_code = crate::host::compile(&source(FLOW), s!("main"), s!("cs_5_1"))?;
        let interpolate_code = crate::host::compile(&source(INTERPOLATE), s!("main"), s!("cs_5_1"))?;
        // SAFETY: the descriptions point at live parameters, ranges, sampler
        // and code; the blob's bytes are used before it is dropped.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let pipeline = |code: &[u8]| -> windows::core::Result<ID3D12PipelineState> {
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                })
            };
            let flow = pipeline(&flow_code)?;
            let interpolate = pipeline(&interpolate_code)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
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
                flow,
                interpolate,
            })
        }
    }
}

/// Whether shaders on the host can load from `format` and store to it
/// through a typed unordered access view (the generated pictures are).
pub(crate) fn usable(device: &ID3D12Device, format: DXGI_FORMAT) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: format, ..Default::default() };
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut support).cast(), size_of_val(&support) as u32)
    };
    asked.is_ok()
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE.0 != 0
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0 != 0
        && support.Support2.0 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE.0 != 0
}

/// The state [`Targets::previous`] rests in between our lists.
pub(crate) const PREVIOUS_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// The state [`Targets::motion`] rests in between our lists.
pub(crate) const MOTION_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

/// What the generator keeps between frames: the last picture and the
/// motion it estimates.
pub(crate) struct Targets {
    pub(crate) previous: ID3D12Resource,
    motion: ID3D12Resource,
    flow: [u32; 2],
    /// The pictures' width, height and format.
    pub(crate) made_for: (u32, u32, i32),
    /// `previous` holds a picture of the title's, the one before this.
    pub(crate) has_previous: bool,
}

// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Targets {}

impl Targets {
    /// Ours for pictures of `size` and `format`, made with `make` (the
    /// frame generation's own texture maker, which counts them), or `None`
    /// and the generator given up where it cannot run on this host.
    pub(crate) fn new(
        size: [u32; 2],
        format: DXGI_FORMAT,
        make: impl Fn(&D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES) -> Option<ID3D12Resource>,
    ) -> Option<Targets> {
        let host = crate::host::host()?;
        if !usable(&host.device, format) {
            give_up(format!("the picture's format {} cannot be sampled and stored by shaders on this card", format.0));
            return None;
        }
        pass(&host.device)?;
        let picture = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size[0]),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };
        let flow = flow_size(size);
        let motion = D3D12_RESOURCE_DESC {
            Width: u64::from(flow[0]),
            Height: flow[1],
            Format: DXGI_FORMAT_R16G16_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..picture
        };
        let made = Targets {
            previous: make(&picture, PREVIOUS_REST)?,
            motion: make(&motion, MOTION_REST)?,
            flow,
            made_for: (size[0], size[1], format.0),
            has_previous: false,
        };
        tracing::info!(
            picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
            flow = format_args!("{}x{}", flow[0], flow[1]),
            "optical flow frame generation: targets made"
        );
        Some(made)
    }

    /// Records the flow pass from [`Targets::previous`] to `current`, then
    /// one interpolation into each of `outputs` at even steps between them.
    /// `current` must be readable by non-pixel shaders and each output in
    /// the unordered access state; ours are left in their states of rest.
    /// False where nothing was recorded.
    pub(crate) fn record(&self, list: &ID3D12GraphicsCommandList, current: &ID3D12Resource, outputs: &[ID3D12Resource]) -> bool {
        let Some(host) = crate::host::host() else { return false };
        let Some(pass) = pass(&host.device) else { return false };
        let format = DXGI_FORMAT(self.made_for.2);
        let size = [self.made_for.0, self.made_for.1];
        let srv = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
            },
        };
        let uav = |format: DXGI_FORMAT| D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
        };
        // Four views for a dispatch, from the ring.
        let table = |current: &ID3D12Resource, motion_in: Option<&ID3D12Resource>, out: &ID3D12Resource, out_format| {
            let slot = pass.next.fetch_add(1, Relaxed) % (VIEWS / 4) * 4;
            let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + at) * pass.step) as usize };
            // SAFETY: slots of our heap no list still reads (the ring is
            // longer than our lists run behind); live resources or a null
            // view with a full description.
            unsafe {
                host.device.CreateShaderResourceView(current, Some(&srv(format)), cpu(0));
                host.device.CreateShaderResourceView(&self.previous, Some(&srv(format)), cpu(1));
                host.device.CreateShaderResourceView(motion_in, Some(&srv(DXGI_FORMAT_R16G16_FLOAT)), cpu(2));
                host.device.CreateUnorderedAccessView(out, None::<&ID3D12Resource>, Some(&uav(out_format)), cpu(3));
            }
            D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) }
        };
        let params = |of: [u32; 2], blend: f32| Params {
            inv_size: [1.0 / of[0] as f32, 1.0 / of[1] as f32],
            size: [of[0] as f32, of[1] as f32],
            blend,
            _pad: [0.0; 3],
        };
        let transition = crate::host::transition;
        let flow_table = table(current, None, &self.motion, DXGI_FORMAT_R16G16_FLOAT);
        // SAFETY: an open list; our heap, root signature and pipelines live
        // for the process; the resources are kept alive by the caller until
        // the list has run, in the states the caller and this say.
        unsafe {
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(&pass.flow);
            let flow = params(self.flow, 0.0);
            list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const flow).cast(), 0);
            list.SetComputeRootDescriptorTable(1, flow_table);
            list.Dispatch(self.flow[0].div_ceil(GROUP_DIM), self.flow[1].div_ceil(GROUP_DIM), 1);
            list.ResourceBarrier(&[transition(&self.motion, MOTION_REST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            list.SetPipelineState(&pass.interpolate);
            let count = outputs.len() as f32;
            for (k, out) in outputs.iter().enumerate() {
                let at = table(current, Some(&self.motion), out, format);
                let p = params(size, (k as f32 + 1.0) / (count + 1.0));
                list.SetComputeRoot32BitConstants(0, CONSTANTS, (&raw const p).cast(), 0);
                list.SetComputeRootDescriptorTable(1, at);
                list.Dispatch(size[0].div_ceil(GROUP_DIM), size[1].div_ceil(GROUP_DIM), 1);
            }
            list.ResourceBarrier(&[transition(&self.motion, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, MOTION_REST)]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{FLOW, INTERPOLATE, flow_size, source};

    #[test]
    fn both_shaders_compile() {
        use windows::core::s;
        for (name, pass) in [("flow", FLOW), ("interpolate", INTERPOLATE)] {
            let code = crate::host::compile(&source(pass), s!("main"), s!("cs_5_1"))
                .unwrap_or_else(|e| panic!("the {name} shader failed to compile: {e}"));
            assert!(code.len() > 64, "the {name} shader's code is unexpectedly small");
        }
    }

    #[test]
    fn flow_size_is_half_capped_at_640_by_360() {
        assert_eq!(flow_size([1280, 720]), [640, 360]);
        assert_eq!(flow_size([1920, 1080]), [640, 360]);
        assert_eq!(flow_size([2560, 1440]), [640, 360]);
        assert_eq!(flow_size([1024, 576]), [512, 288]);
        assert_eq!(flow_size([1, 1]), [1, 1]);
    }
}
