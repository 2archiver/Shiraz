//! The display planes of a present, drawn into the window's back buffer.
//!
//! The title hands the display one or two planes with each present
//! (`frame_end`): its back buffer, and, where its video settings ask for a
//! user interface of its own size (its Series S preset does), a second
//! back buffer that its HUD phase draws the whole interface into: start
//! screen, menus, map, HUD (`pass_rphase_hud_postfx_q`; with one plane it
//! draws the interface into a target of its own and lays that over its
//! back buffer itself). Each plane covers the whole screen (the placement
//! it passes is the constant 0, 0, 1, 1) whatever its size, and the
//! console's display lays them over each other.
//!
//! The window's back buffer has the first plane's resolution. Later planes
//! are sampled over the full buffer and blended in the order the title
//! gives them, so a 4K interface scales to a 1080p scene. The interface is
//! premultiplied by its alpha when drawn into its cleared target, so the
//! composition uses blend factors one and one minus source alpha.
//!
//! Not read in the title: the blend its own one-plane path uses for the
//! same picture, and the order under an HDR output mode, where `frame_end`
//! gives the interface first (the layer reports no such mode).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const SOURCE: &str = r#"
Texture2D<float4> plane : register(t0);
SamplerState stretch : register(s0);
cbuffer Params : register(b0) {
    float paper_white_nits;
    uint flags;
    float exposure_mul;
    float moved_x;
    float moved_y;
};
struct Corner {
    float4 at : SV_Position;
    float2 uv : TEXCOORD0;
    // The health bar's rows that are in the interface (health_bar.hlsl).
    nointerpolation uint rows : TEXCOORD1;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    c.uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(c.uv.x * 2.0 - 1.0, 1.0 - c.uv.y * 2.0, 0.0, 1.0);
    c.rows = 0;
    if (moved_x + moved_y > 0.0)
        c.rows = hb_rows(plane, stretch);
    return c;
}
float3 pq_to_linear(float3 pq) {
    float3 p = pow(max(pq, 0.0), 1.0 / 78.84375);
    float3 num = max(p - 0.8359375, 0.0);
    float3 den = max(18.8515625 - 18.6875 * p, 1e-6);
    return pow(num / den, 1.0 / 0.1593017578125) * 10000.0;
}
float3 linear_to_pq(float3 nits) {
    float3 y = saturate(nits / 10000.0);
    float3 p = pow(y, 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p), 78.84375);
}
float4 texel(Corner c) : SV_Target {
    float4 col = hb_sample(plane, stretch, c.uv, c.rows, float2(moved_x, moved_y));
    // flags & 2: SDR UI plane over HDR10 PQ back buffer (un-premultiply before sRGB->PQ, then re-premultiply)
    if ((flags & 2u) != 0u) {
        float alpha = saturate(col.a);
        float3 straight = col.rgb / max(alpha, 1e-4);
        float3 lin709 = pow(saturate(straight), 2.2);
        float3 lin2020 = float3(
            0.6274039 * lin709.r + 0.3292830 * lin709.g + 0.0433131 * lin709.b,
            0.0690973 * lin709.r + 0.9195404 * lin709.g + 0.0113623 * lin709.b,
            0.0163914 * lin709.r + 0.0880133 * lin709.g + 0.8955953 * lin709.b
        );
        col.rgb = linear_to_pq(lin2020 * paper_white_nits) * alpha;
        col.a = alpha;
        return col;
    }
    // Shiraz's brightness slider (`exposure`): 1.0 unless it is set, and
    // only on the scene, drawn without blending.
    if (exposure_mul != 1.0) {
        if ((flags & 1u) != 0u) {
            col.rgb = linear_to_pq(pq_to_linear(col.rgb) * exposure_mul);
        } else {
            float3 lin = pow(max(col.rgb, 0.0), 2.2) * exposure_mul;
            col.rgb = pow(saturate(lin), 1.0 / 2.2);
        }
    }
    return col;
}
"#;

/// The whole of the shaders' text.
fn source() -> String {
    format!("{}\n{SOURCE}", crate::hud_layout::HLSL)
}

/// Views of planes, in a heap of ours used as a ring: a view lasts until
/// its list has run, and a present records one for each plane it draws.
const VIEWS: u32 = 64;

/// What the planes are drawn with: the heap of their views, the root
/// signature, and a pipeline for each back buffer format, blending or not
/// (`None`: the host refused).
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, bool, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| match Pass::new(device) {
        Ok(pass) => Some(pass),
        Err(e) => {
            tracing::warn!(error = %e, "present planes: nothing to draw them with, only the first is shown, if it has the window's size");
            None
        }
    })
    .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Num32BitValues: 5,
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
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the description points at the live parameter, range and
        // sampler; the blob's bytes are used before it is dropped; plain
        // heap creation and queries.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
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
                made: Mutex::default(),
            })
        }
    }

    /// The pipeline that draws into a target of `format`, blending over it
    /// (`blend`) or not.
    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT, blend: bool) -> Option<ID3D12PipelineState> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, pipeline)) = made.iter().find(|m| (m.0, m.1) == (format.0, blend)) {
            return pipeline.clone();
        }
        let pipeline = match self.make(device, format, blend) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                tracing::warn!(error = %e, format = format.0, blend, "present planes: no pipeline to draw one, it is not shown");
                None
            }
        };
        made.push((format.0, blend, pipeline.clone()));
        pipeline
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT, blend: bool) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let source = source();
        let vs = crate::host::compile(&source, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(&source, s!("texel"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: blend.into(),
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call.
        unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            device.CreateGraphicsPipelineState(&desc)
        }
    }
}

/// Records into `list`, a list of the layer's own, the draw of `plane`
/// over all of `back`: `back` a render target of `size` and `format`,
/// `plane` readable by pixel shaders and viewed as `viewed`; blended over
/// what `back` holds (`blend`) or in place of it. The draw sets the list's
/// descriptor heap, root signature, pipeline, target, viewport, scissor
/// and topology and puts none of them back. False if nothing was drawn.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    blend: bool,
) -> bool {
    draw(host, list, back, size, format, plane, viewed, blend, 1.0)
}

/// [`record`] with a multiplier on the plane's linear light (1.0: none).
#[allow(clippy::too_many_arguments)]
fn draw(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    blend: bool,
    exposure_mul: f32,
) -> bool {
    let Some(pass) = pass(&host.device) else { return false };
    let hdr = crate::hdr::hdr_active();
    let flags: u32 = if hdr && blend { 2 } else if hdr { 1 } else { 0 };
    // (Only the interface is drawn with blending, and only of it anything moves.)
    let [right, down] = if blend { crate::hud_layout::moved() } else { [0.0; 2] };
    let constants = [crate::hdr::paper_white().to_bits(), flags, exposure_mul.to_bits(), right.to_bits(), down.to_bits()];
    let target = host.rtv(0, Some(back), None);
    pass.record(&host.device, list, target, size, format, plane, viewed, blend, constants)
}

impl Pass {
    /// The draw of [`draw`] into `target`.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        target: D3D12_CPU_DESCRIPTOR_HANDLE,
        size: [u32; 2],
        format: DXGI_FORMAT,
        plane: &ID3D12Resource,
        viewed: DXGI_FORMAT,
        blend: bool,
        constants: [u32; 5],
    ) -> bool {
        let Some(pipeline) = self.pipeline(device, format, blend) else { return false };
        let slot = self.next.fetch_add(1, Ordering::Relaxed) % VIEWS;
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: viewed,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
            },
        };
        let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.cpu + (slot * self.step) as usize };
        let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.gpu + u64::from(slot * self.step) };
        // SAFETY: an open list; a slot of our heap; live resources and objects
        // (the pass's own live as long as the process).
        unsafe {
            device.CreateShaderResourceView(plane, Some(&view), cpu);
            crate::shows::wrote(cpu, Some(plane), "as a pass's view of a plane");
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRootDescriptorTable(0, gpu);
            list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
            list.OMSetRenderTargets(1, Some(&target), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: size[0] as f32,
                Height: size[1] as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: size[0] as i32, bottom: size[1] as i32 }]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
            list.DrawInstanced(3, 1, 0, 0);
        }
        true
    }
}

/// Shiraz's brightness slider at present: where an offset is set
/// (`crate::exposure`), copies the picture `back` holds into a texture of
/// ours and draws it back over all of `back` with the offset. `state` is
/// `back`'s state on the list; `back` is left a render target, the state
/// the interface planes are drawn in, and `state` says so. Nothing is
/// recorded with the slider at 0. False if nothing was drawn (the picture
/// stays as it was).
pub(crate) fn expose(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    state: &mut D3D12_RESOURCE_STATES,
) -> bool {
    if !crate::exposure::active() {
        return false;
    }
    let Some(scratch) = scratch(&host.device, back) else { return false };
    let to = |state: &mut D3D12_RESOURCE_STATES, next: D3D12_RESOURCE_STATES| {
        if *state != next {
            // SAFETY: an open list and `back` in the state the caller gave.
            unsafe { list.ResourceBarrier(&[crate::host::transition(back, *state, next)]) };
            *state = next;
        }
    };
    to(&mut *state, D3D12_RESOURCE_STATE_COPY_SOURCE);
    // SAFETY: an open list; `scratch` ours, at rest in COPY_DEST, made from
    // `back`'s own description so the copy's formats and sizes match.
    unsafe {
        list.CopyResource(&scratch, back);
        list.ResourceBarrier(&[crate::host::transition(
            &scratch,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )]);
    }
    to(&mut *state, D3D12_RESOURCE_STATE_RENDER_TARGET);
    let drawn = draw(host, list, back, size, format, &scratch, format, false, crate::exposure::multiplier());
    // SAFETY: as above; back to its rest.
    unsafe {
        list.ResourceBarrier(&[crate::host::transition(
            &scratch,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        )]);
    }
    if !drawn {
        // The draw failed before touching `back`: it still holds the picture.
        static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !ONCE.swap(true, Ordering::Relaxed) {
            tracing::warn!("brightness: no pipeline to draw the offset, the picture is shown unchanged (said once)");
        }
    }
    drawn
}

/// The texture the picture is copied to for the brightness slider: one of
/// `back`'s size and format, made again when those change. The ones it
/// replaces are kept a while, as a list still in flight may read them.
fn scratch(device: &ID3D12Device, back: &ID3D12Resource) -> Option<ID3D12Resource> {
    struct Kept {
        now: Option<(ID3D12Resource, u64, u32, i32)>,
        old: Vec<ID3D12Resource>,
    }
    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Kept {}
    static KEPT: Mutex<Kept> = Mutex::new(Kept { now: None, old: Vec::new() });
    // SAFETY: a live resource.
    let mut desc = unsafe { back.GetDesc() };
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((texture, width, height, format)) = &kept.now {
        if (*width, *height, *format) == (desc.Width, desc.Height, desc.Format.0) {
            return Some(texture.clone());
        }
    }
    desc.Flags = D3D12_RESOURCE_FLAG_NONE;
    desc.MipLevels = 1;
    desc.DepthOrArraySize = 1;
    desc.SampleDesc = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation from live descriptions.
    let result = unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
    };
    let made = match result.ok().and(made) {
        Some(made) => made,
        None => {
            static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !ONCE.swap(true, Ordering::Relaxed) {
                tracing::warn!(width = desc.Width, height = desc.Height, format = desc.Format.0, "brightness: no texture for the offset, the picture is shown unchanged (said once)");
            }
            return None;
        }
    };
    tracing::info!(width = desc.Width, height = desc.Height, format = desc.Format.0, "brightness: texture made for the offset");
    if let Some((texture, ..)) = kept.now.take() {
        kept.old.push(texture);
        if kept.old.len() > 2 {
            kept.old.remove(0);
        }
    }
    kept.now = Some((made.clone(), desc.Width, desc.Height, desc.Format.0));
    Some(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud_layout::health_bar::{moved, scene};
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::core::Interface;

    /// The runner's software card, and what a picture needs on it.
    struct Card {
        device: ID3D12Device,
        queue: ID3D12CommandQueue,
    }

    impl Card {
        fn get() -> Option<Card> {
            // SAFETY: a device of its own on WARP, and its queue.
            unsafe {
                let factory = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
                let adapter: IDXGIAdapter = factory.EnumWarpAdapter().ok()?;
                let mut device: Option<ID3D12Device> = None;
                D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
                let device = device?;
                let queue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).ok()?;
                Some(Card { device, queue })
            }
        }

        fn made(&self, heap: D3D12_HEAP_TYPE, desc: D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
            let mut made = None;
            // SAFETY: a committed resource on a live device.
            unsafe {
                let heap = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
                self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made).unwrap();
            }
            made.unwrap()
        }

        fn buffer(&self, heap: D3D12_HEAP_TYPE, bytes: u64, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            self.made(heap, desc, state)
        }

        fn texture(&self, [width, height]: [u32; 2], flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width.into(),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            self.made(D3D12_HEAP_TYPE_DEFAULT, desc, state)
        }

        /// What `put` records, done when this returns.
        fn run(&self, put: impl FnOnce(&ID3D12GraphicsCommandList)) {
            // SAFETY: a list of its own, run and waited for before anything it names goes.
            unsafe {
                let allocator: ID3D12CommandAllocator = self.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList = self.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
                put(&list);
                list.Close().unwrap();
                self.queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
                let fence: ID3D12Fence = self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
                self.queue.Signal(&fence, 1).unwrap();
                // (With no event it returns when the fence is there.)
                fence.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default()).unwrap();
            }
        }
    }

    /// Where a copy takes a texture, or the rows of a buffer that hold one.
    fn place(r: &ID3D12Resource, rows: Option<[u32; 2]>) -> D3D12_TEXTURE_COPY_LOCATION {
        let (kind, what) = match rows {
            None => (D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 }),
            Some([width, height]) => {
                let rows = D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R8G8B8A8_UNORM, Width: width, Height: height, Depth: 1, RowPitch: pitch(width) };
                let what = D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: rows } };
                (D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, what)
            }
        };
        // SAFETY: a borrowed pointer nobody releases.
        D3D12_TEXTURE_COPY_LOCATION { pResource: unsafe { std::mem::transmute_copy(r) }, Type: kind, Anonymous: what }
    }

    fn pitch(width: u32) -> u32 {
        (4 * width).next_multiple_of(256)
    }

    /// While F9's panel would cover them, the health bar's rows are below it, and nothing else of the interface moves: no radar, no text, no page
    /// whose title or clock stands in the bar's place.
    #[test]
    fn only_the_health_bar_makes_room_for_f9() {
        let Some(card) = Card::get() else { return };
        let pass = Pass::new(&card.device).unwrap();
        let read = D3D12_RESOURCE_STATE_COPY_DEST;
        for shows in scene::ALL {
            let [width, height] = scene::PLANE;
            let from = card.buffer(D3D12_HEAP_TYPE_UPLOAD, u64::from(pitch(width) * height), D3D12_RESOURCE_STATE_GENERIC_READ);
            let plane = card.texture(scene::PLANE, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COMMON);
            // SAFETY: rows inside the mapped buffer.
            unsafe {
                let mut p = std::ptr::null_mut();
                from.Map(0, None, Some(&mut p)).unwrap();
                for y in 0..height {
                    for x in 0..width {
                        p.cast::<u8>().add((pitch(width) * y + 4 * x) as usize).cast::<u32>().write(scene::texel(shows, x, y));
                    }
                }
            }
            // (A texture in no state is copied into, and read by shaders in the next list, without a barrier.)
            card.run(|l| unsafe { l.CopyTextureRegion(&place(&plane, None), 0, 0, 0, &place(&from, Some(scene::PLANE)), None) });
            let look = |name: &str, [right, down]: [f32; 2]| {
                let [width, height] = scene::OUTPUT;
                let back = card.texture(scene::OUTPUT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_RENDER_TARGET);
                let bytes = u64::from(pitch(width) * height);
                let into = card.buffer(D3D12_HEAP_TYPE_READBACK, bytes, read);
                // SAFETY: a heap of one view, alive until the list has run.
                let heap: ID3D12DescriptorHeap = unsafe {
                    card.device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() })
                }
                .unwrap();
                // SAFETY: the view of a live target in it.
                let target = unsafe {
                    let target = heap.GetCPUDescriptorHandleForHeapStart();
                    card.device.CreateRenderTargetView(&back, None, target);
                    target
                };
                let constants = [80.0f32.to_bits(), 0, 1.0f32.to_bits(), right.to_bits(), down.to_bits()];
                let format = DXGI_FORMAT_R8G8B8A8_UNORM;
                // SAFETY: live resources, in the states the list takes them in.
                card.run(|l| unsafe {
                    l.ClearRenderTargetView(target, &[0.0, 0.0, 0.0, 1.0], None);
                    assert!(pass.record(&card.device, l, target, scene::OUTPUT, format, &plane, format, true, constants));
                    l.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                                pResource: std::mem::transmute_copy(&back),
                                Subresource: 0,
                                StateBefore: D3D12_RESOURCE_STATE_RENDER_TARGET,
                                StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE,
                            }),
                        },
                        ..Default::default()
                    }]);
                    l.CopyTextureRegion(&place(&into, Some(scene::OUTPUT)), 0, 0, 0, &place(&back, None), None);
                });
                // SAFETY: the mapped buffer's bytes, copied out.
                let rows = unsafe {
                    let mut p = std::ptr::null_mut();
                    into.Map(0, None, Some(&mut p)).unwrap();
                    std::slice::from_raw_parts(p.cast::<u32>(), bytes as usize / 4).to_vec()
                };
                let pixel = move |x: u32, y: u32| rows[(pitch(width) / 4 * y + x) as usize];
                scene::picture("default", shows, name, &pixel);
                pixel
            };
            let before = look("f9-off", [0.0; 2]);
            let after = look("f9-on", moved(2.0, false, scene::PANEL, scene::OUTPUT).unwrap());
            scene::check(shows, before, after);
        }
    }
}
