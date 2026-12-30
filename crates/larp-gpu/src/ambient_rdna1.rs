// Shiraz: taken from AURA v1.0.3 (nogueiraaaabb/aura @ e0a28e2, GPL-3.0-or-later), unchanged but for
// this header. AURA's own note follows.
// Ported from Larp-Fall v3.0.0 (Fall3D2/Larp-Fall, GPL-3.0), crates/larp-gpu/src/ambient_rdna1.rs,
// itself adapted from Victory's ambient.rs. Used here for GTX 16xx (DXR tier 1.0) with LARP_SOFT_RT.
// The C++ helpers (cpp/src/d3d12_ambient_gi.cpp) are rewritten in Rust below (`pack_constants`, `dispatch_dims`).
//! Dynamic indirect diffuse light + depth crease AO + indoor volumetric air
//! clamp + missed reflection sky-probe clamp for pre-RDNA 2 GPUs without
//! hardware ray tracing (AMD RDNA 1 / RX 5700 XT, Vega, Polaris).
//!
//! Merges Victory-Dub (`ambient.rs`) breakthroughs with Larp-Fall RDNA 1 tuning:
//! - After `CS_CacheScreenSpaceRadiance`: soft-Reinhard compresses visible
//!   radiance into a 64x36 grid (`keep`) and tracks a clock-settled moving
//!   average (`mean`, parallel 64-lane `groupshared` reduction with instant
//!   `3.0x` scene-jump snap when walking into/out of interiors).
//! - After `CS_ScreenProbes_TemporalResolve`: computes directional first-order
//!   harmonics at 160x90 points using an LDS `groupshared` tiled `gather`
//!   (64x fewer global VRAM reads on RDNA 1), caps distant sky weight so windows
//!   never flood rooms, scrubs RT-off probe garbage (`is_probe_garbage`), and
//!   applies fast 8-sample `sincos`/`rsqrt` depth crease AO with silhouette
//!   `depth_jump` rejection (eliminating black speckled trails behind vehicles).
//! - After `CS_AccumulateLocalLightInscatteringVolume`: bounds indoor air
//!   inscattering (`clear_air`, `LARP_RDNA1_AMBIENT_AIR`, default `1.5`) and
//!   scrubs volumetric probe garbage.
//! - After indirect `CS_RayMiss_de6b91a6`: caps missed reflection sky-probe
//!   radiance (`cap_reflect`, `LARP_RDNA1_AMBIENT_REFLECT`, default `1.5`) and
//!   scrubs neon/NaN sparkles so glossy wooden floors & kitchen cabinets indoors
//!   never blow out to blinding white.
//!
//! Environment variables:
//! - `LARP_RDNA1_AMBIENT`: `0`/`off` (disabled), `<float>` (dynamic GI share,
//!   e.g. `0.85`), or `constant:<float>` (constant floor + depth crease AO).
//! - `LARP_RDNA1_AMBIENT_AIR`: `<float>` multiple of room light for indoor
//!   volumetric air clamp (default `1.5`, `0` disables).
//! - `LARP_RDNA1_AMBIENT_REFLECT`: `<float>` multiple of surrounding light for
//!   missed reflection rays (default `1.5`, `0` disables).
//! - `LARP_RDNA1_AMBIENT_SHADE`: `<strength>,<radius_m>` for depth crease AO
//!   (default `1.0,0.6`).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::s;

use crate::host::{HostList, host};

/// Programs of the title that this stand-in follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role {
    /// Resolves the diffuse light of screen probes (`CS_ScreenProbes_TemporalResolve`).
    Resolve,
    /// Caches visible surface radiance (`CS_CacheScreenSpaceRadiance`).
    Radiance,
    /// Accumulates local light inscattering into the volumetric air grid.
    Air,
    /// Gives missed reflection rays the sky probe's light (`CS_RayMiss_de6b91a6`,
    /// dispatched indirectly). Without RT, every reflection misses and paints
    /// indoor glossy wood/cabinets blinding white unless capped here.
    Reflect,
    /// Filters the light transparent surfaces and particles take from their
    /// 32x16x64 volume (`CS_SpatialFilterAlpha`). Without RT it holds the sky's
    /// light indoors too: dust, smoke and glass turn into white specks and a
    /// pale haze. Bounded like the air (`LARP_RDNA1_AMBIENT_ALPHA`). The idea is
    /// from `Androtim/MiniXS` (`ambient.rs`, itself from `lobomfz/VIctory-xmem`
    /// PR #186, GPL-3.0); here it reuses the air's bound instead of a pass of its own.
    Alpha,
}

/// Identifies the shader role from its container bytes (if ambient stand-in is active).
pub(crate) fn role(container: &[u8]) -> Option<Role> {
    if !on() {
        return None;
    }
    role_of(container)
}

fn role_of(container: &[u8]) -> Option<Role> {
    let has = |name: &[u8]| container.windows(name.len()).any(|w| w == name);
    if has(b"CS_ScreenProbes_TemporalResolve") {
        Some(Role::Resolve)
    } else if has(b"CS_CacheScreenSpaceRadiance") {
        Some(Role::Radiance)
    } else if has(b"CS_AccumulateLocalLightInscatteringVolume") {
        Some(Role::Air)
    } else if has(b"CS_SpatialFilterAlpha") {
        Some(Role::Alpha)
    } else if has(b"CS_RayMiss_de6b91a6") {
        Some(Role::Reflect)
    } else {
        None
    }
}

/// Root parameter slot and table offset (in dwords) for each texture.
pub(crate) const LIGHT: (usize, u64) = (1, 176);
pub(crate) const DEPTH: (usize, u64) = (0, 464);
pub(crate) const RADIANCE: (usize, u64) = (1, 16);
pub(crate) const AIR: (usize, u64) = (1, 32);
pub(crate) const REFLECT: (usize, u64) = (1, 104);
/// Where `CS_SpatialFilterAlpha` writes its volume (R11G11B10_FLOAT, 32x16x64).
pub(crate) const ALPHA: (usize, u64) = (1, 24);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Set {
    Off,
    Estimate(f32),
    Constant(f32),
}

fn parse(set: &str) -> Set {
    let set = set.trim();
    if set.is_empty() || set.eq_ignore_ascii_case("off") || set == "0" {
        return Set::Off;
    }
    let number = |t: &str| t.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
    match set.strip_prefix("constant:") {
        Some(level) => number(level).map_or(Set::Off, Set::Constant),
        None => number(set).map_or(Set::Off, Set::Estimate),
    }
}

fn set() -> Set {
    static SET: OnceLock<Set> = OnceLock::new();
    *SET.get_or_init(|| parse(&std::env::var("LARP_RDNA1_AMBIENT").unwrap_or_default()))
}

/// Whether the RDNA 1 ambient stand-in is enabled.
pub(crate) fn on() -> bool {
    set() != Set::Off
}

/// Indoor air inscattering cap as a multiple of surrounding room light.
/// Defaults to `1.5` when dynamic GI is active; set `LARP_RDNA1_AMBIENT_AIR=0` to disable.
fn air() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| match std::env::var("LARP_RDNA1_AMBIENT_AIR") {
        Ok(raw) => raw.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(1.5),
        Err(_) => 1.5,
    })
}

/// Transparent surfaces' and particles' light cap as a multiple of room light
/// (`LARP_RDNA1_AMBIENT_ALPHA`, `1.0` when unset, `0` disables).
fn alpha() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| match std::env::var("LARP_RDNA1_AMBIENT_ALPHA") {
        Ok(raw) => raw.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(1.0),
        Err(_) => 1.0,
    })
}

/// Missed reflection sky-probe cap as a multiple of surrounding pixel light.
/// Defaults to `1.5` when dynamic GI is active; set `LARP_RDNA1_AMBIENT_REFLECT=0` to disable.
fn reflect() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| match std::env::var("LARP_RDNA1_AMBIENT_REFLECT") {
        Ok(raw) => raw.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(1.5),
        Err(_) => 1.5,
    })
}

/// Shiraz 2.2: how far the title's own screen probe light may go over the estimate, as a
/// multiple of it (`SHIRAZ_GI_BOUND`, 2.5 when unset; 4 is AURA's and Shiraz 2.1's). With the
/// forced misses below DXR 1.1 every probe ray that leaves the screen takes the sky's light, so
/// a probe by a window can hold the sky indoors, bluish white, up to this bound. Not measured:
/// the bound is lowered to cut that, and outdoor shade can come out a little darker with it.
fn gi_bound() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| parse_bound(std::env::var("SHIRAZ_GI_BOUND").ok().as_deref()))
}

/// Shiraz 2.2: a little more indoor light. The estimate's strength (`LARP_RDNA1_AMBIENT`, 0.85
/// below DXR 1.1) is multiplied by `SHIRAZ_INDOOR_LIGHT` (1.08 unless set, about 0.92; `1` is the
/// 2.1 look). A `SHIRAZ_` switch, so changing it leaves the pipeline cache as it is.
fn indoor_light() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| parse_indoor(std::env::var("SHIRAZ_INDOOR_LIGHT").ok().as_deref()))
}

/// Shiraz 2.2: a little more shape in the RT-off ambient light (`SHIRAZ_AMBIENT_DETAIL`, 1 unless
/// set; `0` is the 2.1 look, values between blend). Only the resolve pass reads it, as a root
/// constant, so the game's pipeline cache is untouched. The overall level stays the same: the
/// directional part averages out over a surface's sides, and the pull toward the screen's mean
/// only moves light between places, not in or out.
fn ambient_detail() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| parse_detail(std::env::var("SHIRAZ_AMBIENT_DETAIL").ok().as_deref()))
}

fn parse_detail(raw: Option<&str>) -> f32 {
    raw.and_then(|r| r.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| v.clamp(0.0, 1.0))
}

fn parse_indoor(raw: Option<&str>) -> f32 {
    raw.and_then(|r| r.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map_or(1.08, |v| v.clamp(0.5, 1.5))
}

fn parse_bound(raw: Option<&str>) -> f32 {
    raw.and_then(|r| r.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v >= 1.0)
        .map_or(2.5, |v| v.min(16.0))
}

/// Timed every 16th frame: the whole pass after the title's probe resolve (`place`, `gather` and `raise`). A pair of timestamps, read back a frame or
/// more later.
struct Timer {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    ptr: *const u64,
    freq: u64,
}

// SAFETY: the heap and the mapped read-back buffer are only used under `TIMER`'s lock.
unsafe impl Send for Timer {}

/// The timer, the frames seen, and whether a pair was resolved.
struct Timing {
    timer: Option<Timer>,
    made: bool,
    frames: u64,
    has: bool,
}

static TIMER: Mutex<Timing> = Mutex::new(Timing { timer: None, made: false, frames: 0, has: false });

fn make_timer() -> Option<Timer> {
    let h = host()?;
    let freq = h.graphics_timestamp_frequency()?;
    let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 };
    let mut heap: Option<ID3D12QueryHeap> = None;
    // SAFETY: a valid device and query heap description.
    unsafe { h.device.CreateQueryHeap(&desc, &mut heap) }.ok()?;
    let back = h.read_back_buffer(crate::hostmem::Pool::Diagnostics, 256)?;
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: a read-back buffer, mapped for its life.
    unsafe { back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 16 }), Some(&mut ptr)) }.ok()?;
    Some(Timer { heap: heap?, back, ptr: ptr.cast(), freq })
}

/// Microseconds between two stamps, if they make sense.
fn stamp_us(a: u64, b: u64, freq: u64) -> Option<u32> {
    if b <= a || freq == 0 {
        return None;
    }
    let us = ((b - a) as f64 * 1e6 / freq as f64).round();
    (us < 50_000.0).then_some(us as u32)
}

/// Starts timing the pass this frame (every 16th one); whether it did.
fn timer_begin(list: &ID3D12GraphicsCommandList) -> bool {
    let mut t = TIMER.lock().unwrap_or_else(|e| e.into_inner());
    t.frames += 1;
    if t.frames % 16 != 0 {
        return false;
    }
    if !t.made {
        t.made = true;
        t.timer = make_timer();
    }
    let has = t.has;
    let Some(timer) = t.timer.as_ref() else { return false };
    let mut said = None;
    if has {
        // SAFETY: the mapped buffer holds the pair resolved 16 frames ago.
        let (a, b) = unsafe { (*timer.ptr, *timer.ptr.add(1)) };
        said = stamp_us(a, b, timer.freq);
    }
    // SAFETY: an open list and a live query heap.
    unsafe { list.EndQuery(&timer.heap, D3D12_QUERY_TYPE_TIMESTAMP, 0) };
    drop(t);
    if let Some(us) = said {
        log_time(us);
    }
    true
}

fn timer_end(list: &ID3D12GraphicsCommandList) {
    let mut t = TIMER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(timer) = t.timer.as_ref() else { return };
    // SAFETY: an open list, a live query heap and read-back buffer.
    unsafe {
        list.EndQuery(&timer.heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
        list.ResolveQueryData(&timer.heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &timer.back, 0);
    }
    t.has = true;
}

/// Says the pass's time every 30 s.
fn log_time(us: u32) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed().as_secs() < 30) {
        return;
    }
    *last = Some(Instant::now());
    tracing::info!(ms = format_args!("{:.2}", us as f32 / 1000.0), "RT-off ambient light: its whole last pass on the card");
}

/// Clock-based settling so walking from bright outdoors into a dark room snaps
/// immediately (`jump = 3.0`) and adapts smoothly regardless of FPS (250 ms tau).
fn frame_ms(role: Role) -> f32 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    static DT: AtomicU32 = AtomicU32::new(0x4204_0000); // 33.0 ms
    if role != Role::Radiance {
        return f32::from_bits(DT.load(Ordering::Relaxed));
    }
    let now = EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let last = LAST.swap(now, Ordering::Relaxed);
    let dt = match now.saturating_sub(last) {
        0 => 1.0,
        dt if last == 0 || dt > 1000 => 33.0,
        dt => dt as f32,
    };
    DT.store(dt.to_bits(), Ordering::Relaxed);
    dt
}

/// Strength and radius (in metres) of depth-based crease AO.
fn shade() -> [f32; 2] {
    static SET: OnceLock<[f32; 2]> = OnceLock::new();
    *SET.get_or_init(|| {
        let mut s = [1.0f32, 0.6f32];
        if let Ok(raw) = std::env::var("LARP_RDNA1_AMBIENT_SHADE") {
            for (to, v) in s.iter_mut().zip(raw.split(',')) {
                if let Ok(parsed) = v.trim().parse::<f32>()
                    && parsed.is_finite()
                    && parsed >= 0.0
                {
                    *to = parsed;
                }
            }
        }
        s
    })
}

const SOURCE: &str = r#"
// Depth SRV is VOLATILE: keep/mean/air/reflect do not bind a depth SRV.
#define RS "RootConstants(num32BitConstants=15, b0), DescriptorTable(SRV(t0, flags=DESCRIPTORS_VOLATILE)), DescriptorTable(UAV(u0)), UAV(u1), UAV(u2)"
#define CX 64
#define CY 36
#define CELLS (CX * CY)
#define PX 160
#define PY 90
cbuffer Set : register(b0) {
    float level; float constant; float strength; float radius;
    float near; float tan_y; uint width; uint height;
    float follow; float most; float air; float jump;
    float fresh; float dt; float detail;
};
Texture2D<float> depth : register(t0);
RWStructuredBuffer<float4> cells : register(u1);
RWStructuredBuffer<float4> points : register(u2);
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float3 seen(int2 p, float2 size) {
    float d = depth.Load(int3(clamp(p, int2(0, 0), int2(size) - 1), 0));
    float z = min(near / max(d, 1e-7), 1000.0);
    float2 ndc = (float2(p) + 0.5) / size * 2.0 - 1.0;
    return float3(ndc.x * tan_y * size.x / size.y * z, -ndc.y * tan_y * z, z);
}

#ifdef KEEP
RWTexture2D<float3> radiance : register(u0);
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void keep(uint3 at : SV_DispatchThreadID) {
    uint w, h;
    radiance.GetDimensions(w, h);
    float3 sum = 0;
    for (uint y = 0; y < 5; y++) for (uint x = 0; x < 5; x++) {
        uint2 p = uint2((float2(at.xy) + (float2(x, y) + 0.5) / 5.0) * float2(w, h) / float2(CX, CY));
        float3 c = max(radiance[p], 0.0);
        c = any(isnan(c)) || any(isinf(c)) ? 0.0 : c;
        // Soft Reinhard compression at 18.0 linear HDR: preserves true Miami
        // outdoor daylight HDR (so metallic/white vehicles stay bright white
        // instead of dark charcoal) while keeping sunlit window glints (100+)
        // from blowing out indoor diffuse bounce light.
        float lum = dot(c, LUMA);
        sum += c / (1.0 + lum / 18.0);
    }
    cells[at.y * CX + at.x] = float4(sum / 25.0, 1.0);
}
groupshared float3 gs_mean[64];
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void mean(uint tid : SV_GroupIndex) {
    float3 sum = 0;
    for (uint i = tid; i < CELLS; i += 64) sum += cells[i].rgb;
    gs_mean[tid] = sum;
    GroupMemoryBarrierWithGroupSync();
    if (tid < 32) gs_mean[tid] += gs_mean[tid + 32];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 16) gs_mean[tid] += gs_mean[tid + 16];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 8) gs_mean[tid] += gs_mean[tid + 8];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 4) gs_mean[tid] += gs_mean[tid + 4];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 2) gs_mean[tid] += gs_mean[tid + 2];
    GroupMemoryBarrierWithGroupSync();
    if (tid == 0) {
        float4 was = cells[CELLS];
        float3 now = (gs_mean[0] + gs_mean[1]) / CELLS;
        float a = max(dot(now, LUMA), 1e-5), b = max(dot(was.rgb, LUMA), 1e-5);
        bool jumped = jump > 0.0 && max(a / b, b / a) > jump;
        float age = was.a > 0.0 && !jumped ? was.a + dt : 0.001;
        cells[CELLS] = float4(was.a > 0.0 ? lerp(was.rgb, now, jumped ? 1.0 : follow) : now, age);
    }
}
#endif

#ifdef PLACE
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void place(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    float3 p = seen(int2((float2(at.xy) + 0.5) * size / float2(CX, CY)), size);
    // Cap cell solid-angle weight at 600.0: preserves natural bright outdoor sky
    // illumination (p.z = 10-50m -> weight 100-600) while preventing a tiny window
    // seen from inside a room from having weight 1,000,000 and flooding the room.
    // AURA: 600 still let a sunlit window (a street 25 m away) outweigh a
    // wall 3 m away about thirty to one and blow the room out; 100 (10 m)
    // keeps outdoors even (every far cell alike) and windows near the room's.
    float area_w = min(p.z * p.z, 100.0);
    cells[CELLS + 1 + at.y * CX + at.x] = float4(p, area_w);
}
#endif

#ifdef GATHER
// LDS-tiled gather (64x fewer global VRAM reads on RDNA 1 / Vega / Polaris).
groupshared float4 gs_pos[64];
groupshared float3 gs_lit[64];
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void gather(uint3 at : SV_DispatchThreadID, uint gid : SV_GroupIndex) {
    bool inside = at.x < PX && at.y < PY;
    float2 size = float2(width, height);
    uint2 clamped = min(at.xy, uint2(PX - 1, PY - 1));
    float3 p = seen(int2((float2(clamped) + 0.5) * size / float2(PX, PY)), size);
    float r2 = 0.25 + 0.0025 * p.z * p.z;
    float whole = 0;
    float3 toward = 0, light = 0, red = 0, green = 0, blue = 0;
    for (uint base = 0; base < CELLS; base += 64) {
        uint idx = base + gid;
        gs_pos[gid] = cells[CELLS + 1 + idx];
        gs_lit[gid] = cells[idx].rgb;
        GroupMemoryBarrierWithGroupSync();
        [unroll(4)]
        for (uint j = 0; j < 64; j++) {
            float4 c = gs_pos[j];
            float3 L = gs_lit[j];
            float3 d = c.xyz - p;
            float dd = dot(d, d);
            float w = c.w / (dd + r2);
            float3 wdir = (w * rsqrt(dd + 0.25 * r2)) * d;
            whole += w;
            toward += wdir;
            light += w * L;
            red += L.r * wdir;
            green += L.g * wdir;
            blue += L.b * wdir;
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (!inside) return;
    float inv = rcp(max(whole, 1e-6));
    light *= inv;
    toward *= inv;
    uint at0 = (at.y * PX + at.x) * 3;
    points[at0] = float4(red * inv - light.r * toward, light.r);
    points[at0 + 1] = float4(green * inv - light.g * toward, light.g);
    points[at0 + 2] = float4(blue * inv - light.b * toward, light.b);
}
#endif

#if defined(REFLECT) || defined(RAISE) || defined(AIR)
// 5-rule scrubber for uninitialized/corrupted RT-off screen-probe, reflection,
// and volumetric air garbage (magenta/violet/neon-green/cyan/lime sparkles)
// while keeping natural blue skies, foliage bounce, and warm indoor lamps intact.
bool is_probe_garbage(float3 c) {
    if (any(isnan(c)) || any(isinf(c))) return true;
    if (c.g < 0.78 * min(c.r, c.b) && max(c.r, c.b) > 0.015) return true;
    if (c.b > 3.5 * c.g && c.b > 1.35 * c.r && c.b > 0.015) return true;
    if (c.g > 1.42 * max(c.r, c.b) && c.g > 0.015) return true;
    if (c.r < 0.30 * min(c.g, c.b) && c.g > 0.85 * c.b && max(c.g, c.b) > 0.015) return true;
    if (c.b < 0.25 * min(c.r, c.g) && c.g > 0.88 * c.r && max(c.r, c.g) > 0.04) return true;
    return false;
}
#endif

#ifdef AIR
RWTexture3D<float3> scattered : register(u0);
[RootSignature(RS)]
[numthreads(8, 8, 2)]
void clear_air(uint3 at : SV_DispatchThreadID) {
    uint w, h, d;
    scattered.GetDimensions(w, h, d);
    if (at.x >= w || at.y >= h || at.z >= d) return;
    uint2 q = min(uint2((float2(at.xy) + 0.5) / float2(w, h) * float2(PX, PY)), uint2(PX - 1, PY - 1));
    uint at0 = (q.y * PX + q.x) * 3;
    float3 seen_there = float3(points[at0].w, points[at0 + 1].w, points[at0 + 2].w);
    float far = float(at.z) / float(d);
    float room_luma = dot(cells[CELLS].rgb, LUMA);
    float local_luma = dot(seen_there, LUMA);
    // Scene-adaptive indoor air clamp: tracks room brightness indoors without
    // dimming bright outdoor daylight atmosphere.
    float base_luma = lerp(min(room_luma, local_luma), local_luma, far);
    float cap = air * base_luma;
    float3 c = scattered[at];
    if (any(isnan(c)) || any(isinf(c))) {
        scattered[at] = 0.0;
        return;
    }
    c = max(c, 0.0);
    if (is_probe_garbage(c)) {
        scattered[at] = 0.0;
        return;
    }
    float has = dot(c, LUMA);
    if (has > cap && has > 1e-6) scattered[at] = c * (cap / has);
}
#endif

#ifdef REFLECT
RWTexture2D<float4> mirror : register(u0);
// Caps missed reflection sky-probe rays (CS_RayMiss_de6b91a6) to a multiple of
// surrounding room radiance so indoor glossy wooden floors & kitchen cabinets
// never blow out to blinding white when RT is off.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void cap_reflect(uint3 at : SV_DispatchThreadID) {
    if (at.x >= width || at.y >= height) return;
    float2 g = (float2(at.xy) + 0.5) / float2(width, height) * float2(PX, PY) - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float3 all = 0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        float2 b = float2(k & 1 ? f.x : 1 - f.x, k >> 1 ? f.y : 1 - f.y);
        uint at0 = (q.y * PX + q.x) * 3;
        all += b.x * b.y * float3(points[at0].w, points[at0 + 1].w, points[at0 + 2].w);
    }
    all = lerp(all, cells[CELLS].rgb, 0.20) * level;
    // Purely scene-adaptive cap (no hardcoded indoor ceiling): preserves bright
    // outdoor daylight sky reflections on metallic cars & windows while clamping
    // indoor glossy wood floors & cabinets to room radiance.
    float cap = max(dot(all, LUMA) * most, 1e-6);
    float4 c = mirror[at.xy];
    float3 rgb = max(c.rgb, 0.0);
    if (any(isnan(c.rgb)) || any(isinf(c.rgb)) || is_probe_garbage(rgb)) {
        mirror[at.xy] = float4(all, c.a);
        return;
    }
    float has = dot(rgb, LUMA);
    if (has > cap && has > 1e-6) {
        mirror[at.xy] = float4(rgb * (cap / has), c.a);
    }
}
#endif

#ifdef RAISE
RWTexture2D<uint> light : register(u0);
float3 unpack(uint v) {
    return float3(v & 511, (v >> 9) & 511, (v >> 18) & 511) * exp2(float(v >> 27) - 24.0);
}
uint pack(float3 c) {
    c = clamp(c, 0.0, 65408.0);
    float top = max(c.r, max(c.g, c.b));
    int e = clamp(int(floor(log2(max(top, 1e-9)))) + 16, 0, 31);
    float scale = exp2(float(24 - e));
    if (top * scale >= 511.5) { e = min(e + 1, 31); scale = exp2(float(24 - e)); }
    uint3 m = min(uint3(c * scale + 0.5), 511u);
    return m.r | (m.g << 9) | (m.b << 18) | (uint(e) << 27);
}
float scrub1(float x) {
    return (isnan(x) || isinf(x)) ? 0.0 : max(x, 0.0);
}
float3 scrub3(float3 v) {
    return float3(scrub1(v.x), scrub1(v.y), scrub1(v.z));
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void raise(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    if (at.x >= width || at.y >= height) return;
    int2 p = int2(at.xy);
    float3 c = seen(p, size);
    float3 l = seen(p + int2(-1, 0), size), r = seen(p + int2(1, 0), size);
    float3 u = seen(p + int2(0, -1), size), d = seen(p + int2(0, 1), size);
    float3 dx = abs(l.z - c.z) < abs(r.z - c.z) ? c - l : r - c;
    float3 dy = abs(u.z - c.z) < abs(d.z - c.z) ? c - u : d - c;
    float3 n = normalize(cross(dy, dx) + float3(0, 0, -1e-9));
    if (dot(n, c) > 0.0) n = -n;
    float open = 1.0;
    float px = min(radius * size.y / (2.0 * tan_y * c.z), 48.0);
    // Deterministic 2x2 Bayer phase (zero chaotic 1-pixel salt-and-pepper grain on car paint & foliage).
    float bayer = float(((p.x & 1) * 2 + (p.y & 1) * 3) & 3) * 0.25;
    if (strength > 0.0 && px >= 1.5 && c.z < 180.0) {
        float sum = 0.0;
        const int N = 8;
        float inv_r2 = rcp(radius * radius);
        [unroll]
        for (int i = 0; i < N; i++) {
            float a = (i + bayer) * (6.2831853 / N);
            float sa, ca;
            sincos(a, sa, ca);
            float2 o = float2(ca, sa) * (sqrt((i + 0.5) / N) * px);
            float3 sp = seen(p + int2(round(o)), size);
            // Ignore sky & distant background samples so thin palm leaves/branches never get dark halos.
            if (sp.z >= 180.0) continue;
            float3 v = sp - c;
            float vv = dot(v, v);
            float over = dot(v, n) - 0.012 * c.z - 0.025;
            float range_w = saturate(1.0 - vv * inv_r2);
            // Tight silhouette depth-jump rejection (prevents black speckles on car fenders, wheels & leaves).
            float depth_jump = abs(v.z) / max(0.055 * c.z, 0.14);
            range_w *= smoothstep(1.0, 0.0, depth_jump);
            sum += max(over, 0.0) * rsqrt(vv + 1e-6) * range_w;
        }
        float ao = saturate(1.0 - strength * 1.15 * sum / N);
        // Physical ambient floor so shadowed undersides (bridges/canopies) never collapse to solid black.
        open = lerp(0.55, 1.0, ao);
    }
    float3 found;
    if (constant > 0.0) {
        found = float3(1.0, 0.98, 0.94) * constant * open;
        float3 was = scrub3(unpack(light[p]));
        if (is_probe_garbage(was)) was = 0.0;
        float top = max(dot(found, LUMA) * most, 1e-6);
        float has = dot(was, LUMA);
        was *= min(1.0, top / max(has, 1e-6));
        light[p] = pack(max(was, found));
        return;
    }
    // Smooth depth-aware bilinear probe lookup (no random spatial dither noise on glossy car paint).
    float2 g = (float2(p) + 0.5) / size * float2(PX, PY) - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float4 sr = 0, sg = 0, sb = 0;
    float sum = 0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        float z = seen(int2((float2(q) + 0.5) * size / float2(PX, PY)), size).z;
        float2 b = float2(k & 1 ? f.x : 1 - f.x, k >> 1 ? f.y : 1 - f.y);
        float w = (b.x * b.y + 1e-3) / (0.02 + abs(z - c.z) / c.z);
        uint at0 = (q.y * PX + q.x) * 3;
        sr += w * points[at0];
        sg += w * points[at0 + 1];
        sb += w * points[at0 + 2];
        sum += w;
    }
    float3 all = float3(sr.w, sg.w, sb.w) / sum;
    // Shiraz 2.2 (SHIRAZ_AMBIENT_DETAIL): a little more of the light's direction (1.15 -> 1.3)
    // and a little less pull toward the whole screen's mean (0.22 -> 0.16), so walls, faces and
    // corners keep more of their own shape. detail = 0 is AURA's and Shiraz 2.1's exactly.
    float lean = lerp(1.15, 1.30, detail);
    found = all + lean * float3(dot(sr.xyz, n), dot(sg.xyz, n), dot(sb.xyz, n)) / sum;
    found = clamp(found, 0.25 * all, 2.2 * all);
    found = lerp(found, cells[CELLS].rgb, lerp(0.22, 0.16, detail)) * level * open;
    found = scrub3(found);
    // Soft shadow fill so shadowed architectural undersides (bridges, awnings, canopies) stay readable.
    float3 floor_light = float3(0.028, 0.030, 0.033) * open;
    found = max(found, floor_light);
    float3 was = scrub3(unpack(light[p]));
    if (is_probe_garbage(was)) was = 0.0;
    float bound = fresh > 0.0 ? lerp(1.0, most, saturate(cells[CELLS].a / fresh)) : most;
    // Scene-adaptive HDR bound (no hardcoded low ceiling): keeps outdoor bright
    // daylight & metallic white car paint crisp while capping indoor rooms cleanly.
    float top = max(dot(found, LUMA) * bound, 1e-6);
    float has = dot(was, LUMA);
    was *= min(1.0, top / max(has, 1e-6));
    light[p] = pack(max(was, found));
}
#endif
"#;

const CELLS: u64 = 64 * 36;
const CELL_BYTES: u64 = (2 * CELLS + 1) * 16;
const POINT_BYTES: u64 = 160 * 90 * 48;

struct Pass {
    root: ID3D12RootSignature,
    keep: ID3D12PipelineState,
    mean: ID3D12PipelineState,
    place: ID3D12PipelineState,
    gather: ID3D12PipelineState,
    raise: ID3D12PipelineState,
    air: ID3D12PipelineState,
    reflect: ID3D12PipelineState,
    cells: ID3D12Resource,
    points: ID3D12Resource,
}

// SAFETY: D3D12 pipeline states, root signatures, and default-heap resources are thread-safe.
unsafe impl Send for Pass {}
unsafe impl Sync for Pass {}

fn make() -> windows::core::Result<Pass> {
    let h = host().ok_or_else(windows::core::Error::empty)?;
    let device = &h.device;
    let mut root: Option<ID3D12RootSignature> = None;
    let mut pipeline = |part: &str, entry| -> windows::core::Result<ID3D12PipelineState> {
        let code = crate::host::compile(&format!("#define {part}\n{SOURCE}"), entry, s!("cs_5_1"))?;
        // SAFETY: root signature is embedded in the compiled shader blob.
        unsafe {
            if root.is_none() {
                root = Some(device.CreateRootSignature(0, &code)?);
            }
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            device.CreateComputePipelineState(&desc)
        }
    };
    let keep = pipeline("KEEP", s!("keep"))?;
    let mean = pipeline("KEEP", s!("mean"))?;
    let place = pipeline("PLACE", s!("place"))?;
    let gather = pipeline("GATHER", s!("gather"))?;
    let raise = pipeline("RAISE", s!("raise"))?;
    let air = pipeline("AIR", s!("clear_air"))?;
    let reflect = pipeline("REFLECT", s!("cap_reflect"))?;
    let cells = h.uav_buffer(crate::hostmem::Pool::Copies, CELL_BYTES).ok_or_else(windows::core::Error::empty)?;
    let points = h.uav_buffer(crate::hostmem::Pool::Copies, POINT_BYTES).ok_or_else(windows::core::Error::empty)?;
    Ok(Pass {
        root: root.ok_or_else(windows::core::Error::empty)?,
        keep,
        mean,
        place,
        gather,
        raise,
        air,
        reflect,
        cells,
        points,
    })
}

fn pass() -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| {
        make()
            .inspect_err(|error| tracing::warn!(%error, "RDNA1 ambient: dynamic GI passes unavailable"))
            .ok()
    })
    .as_ref()
}

/// Scoped UAV barrier for our internal `cells`/`points` buffers (avoids global
/// GPU pipeline flushes between `keep -> mean` and `place -> gather`).
fn buf_uav_barrier(list: &ID3D12GraphicsCommandList, res: &ID3D12Resource) {
    let barriers = [D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                pResource: std::mem::ManuallyDrop::new(Some(res.clone())),
            }),
        },
    }];
    // SAFETY: open command list; `res` is kept alive by `list.keep`.
    unsafe { list.ResourceBarrier(&barriers) };
    for b in barriers {
        drop(std::mem::ManuallyDrop::into_inner(
            unsafe { std::mem::ManuallyDrop::into_inner(b.Anonymous.UAV) }.pResource,
        ));
    }
}


/// Rust port of Larp-Fall's `larp_cpp_ambient_pack_constants`.
#[allow(clippy::too_many_arguments)]
fn pack_constants(
    role: Role,
    level: f32,
    constant: f32,
    shade_strength: f32,
    shade_radius: f32,
    width: u32,
    height: u32,
    dt_ms: f32,
    air_mult: f32,
    reflect_mult: f32,
) -> [u32; 15] {
    let safe_dt = if dt_ms > 0.0 && dt_ms.is_finite() { dt_ms } else { 33.0 };
    let follow = if role == Role::Radiance { 1.0 - (-safe_dt / 250.0).exp() } else { 0.04 };
    // Shiraz 2.2: the bound on the title's own probe light over the estimate is
    // `SHIRAZ_GI_BOUND` (2.5 unless set; AURA's 4.0 before).
    let most = match role {
        Role::Reflect => reflect_mult,
        Role::Resolve => gi_bound(),
        _ => 4.0,
    };
    [
        level.to_bits(),
        constant.to_bits(),
        shade_strength.to_bits(),
        shade_radius.to_bits(),
        0.1f32.to_bits(),
        0.45f32.to_bits(),
        width,
        height,
        follow.to_bits(),
        most.to_bits(),
        air_mult.to_bits(),
        3.0f32.to_bits(),
        0.5f32.to_bits(),
        (safe_dt / 1000.0).to_bits(),
        ambient_detail().to_bits(),
    ]
}

/// Rust port of Larp-Fall's `larp_cpp_ambient_dispatch_dims`.
fn dispatch_dims(role: Role, width: u32, height: u32, slices: u32) -> (u32, u32, u32) {
    match role {
        Role::Radiance => (8, 9, 1),
        Role::Air | Role::Alpha => (width.div_ceil(8), height.div_ceil(8), slices.div_ceil(2)),
        Role::Reflect | Role::Resolve => (width.div_ceil(8), height.div_ceil(8), 1),
    }
}

static KEPT: AtomicBool = AtomicBool::new(false);

pub(crate) struct Views {
    pub(crate) image: D3D12_GPU_DESCRIPTOR_HANDLE,
    pub(crate) depth: Option<D3D12_GPU_DESCRIPTOR_HANDLE>,
    pub(crate) size: [u32; 2],
    pub(crate) slices: u32,
}

pub(crate) fn after(list: &HostList, role: Role, views: &Views) -> bool {
    let Some(pass) = pass() else { return false };
    let (level, mut constant) = match set() {
        Set::Off => return false,
        Set::Estimate(level) => (level * indoor_light(), 0.0f32),
        Set::Constant(level) => (0.0, level),
    };
    let kept = KEPT.load(Ordering::Relaxed);
    if role == Role::Air && (!kept || constant > 0.0 || air() == 0.0) {
        return false;
    }
    if role == Role::Alpha && (!kept || constant > 0.0 || alpha() == 0.0) {
        return false;
    }
    if role == Role::Reflect && (!kept || constant > 0.0 || reflect() == 0.0) {
        return false;
    }
    // If Radiance hasn't populated cells yet, fall back to depth-shaded ambient + upper spike clamp
    // instead of leaving the entire scene pitch dark!
    if role == Role::Resolve && constant == 0.0 && !kept {
        constant = 0.09;
    }
    static SAID: Mutex<u32> = Mutex::new(0);
    {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if *said < 8 {
            *said += 1;
            // Shiraz 1.6.3: a status line, not a warning.
            tracing::info!(
                ?role,
                size = ?views.size,
                slices = views.slices,
                level,
                constant,
                kept,
                air = air(),
                reflect = reflect(),
                bound = gi_bound(),
                "RDNA1 dynamic GI active"
            );
        }
    }
    list.keep(&pass.cells);
    list.keep(&pass.points);
    let [strength, radius] = shade();
    let dt_ms = frame_ms(role);
    let cpp_role = role;
    let words = pack_constants(
        cpp_role,
        level,
        constant,
        strength,
        radius,
        views.size[0],
        views.size[1],
        dt_ms,
        if role == Role::Alpha { alpha() } else { air() },
        reflect(),
    );
    let (dx, dy, dz) = dispatch_dims(cpp_role, views.size[0], views.size[1], views.slices);
    let l = &list.list;
    crate::barriers::wait(list, crate::barriers::Wait::AmbientUav);
    // SAFETY: open command list with shader-visible descriptor heap bound;
    // views belong to that heap and buffers are kept alive by `list.keep`.
    unsafe {
        l.SetComputeRootSignature(&pass.root);
        l.SetComputeRoot32BitConstants(0, 15, words.as_ptr().cast(), 0);
        if let Some(depth) = views.depth {
            l.SetComputeRootDescriptorTable(1, depth);
        }
        l.SetComputeRootDescriptorTable(2, views.image);
        l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
        let run_scoped = |pso: &ID3D12PipelineState, x: u32, y: u32, z: u32, buf: &ID3D12Resource| {
            l.SetPipelineState(pso);
            l.Dispatch(x, y, z);
            buf_uav_barrier(l, buf);
        };
        let run_global = |pso: &ID3D12PipelineState, x: u32, y: u32, z: u32| {
            l.SetPipelineState(pso);
            l.Dispatch(x, y, z);
            crate::barriers::wait(list, crate::barriers::Wait::AmbientUav);
        };
        match role {
            Role::Radiance => {
                run_scoped(&pass.keep, dx, dy, dz, &pass.cells);
                run_scoped(&pass.mean, 1, 1, 1, &pass.cells);
                KEPT.store(true, Ordering::Relaxed);
            }
            Role::Air | Role::Alpha => run_global(&pass.air, dx, dy, dz),
            Role::Reflect => run_global(&pass.reflect, dx, dy, dz),
            Role::Resolve => {
                let timed = timer_begin(l);
                if constant == 0.0 {
                    run_scoped(&pass.place, 8, 9, 1, &pass.cells);
                    // LDS-tiled 8x8 threadgroups covering 160x90 -> 20x12 groups
                    run_scoped(&pass.gather, 20, 12, 1, &pass.points);
                }
                run_global(&pass.raise, dx, dy, dz);
                if timed {
                    timer_end(l);
                }
            }
        }
    }
    true
}

/// The passes as 4.1 had them, bounce light and all.
#[cfg(test)]
const BEFORE_4_2: &str = include_str!("ambient_rdna1/before_4_2.hlsl");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indoor_light_is_eight_percent_more_unless_set() {
        assert_eq!(parse_indoor(None), 1.08);
        assert_eq!(parse_indoor(Some("1")), 1.0);
        assert_eq!(parse_indoor(Some("0")), 1.08);
        assert_eq!(parse_indoor(Some("9")), 1.5);
        assert_eq!(parse_indoor(Some("0.1")), 0.5);
        assert_eq!(parse_indoor(Some("x")), 1.08);
    }

    #[test]
    fn the_probe_bound_is_two_and_a_half_unless_set() {
        assert_eq!(parse_bound(None), 2.5);
        assert_eq!(parse_bound(Some("4")), 4.0);
        assert_eq!(parse_bound(Some(" 3.5 ")), 3.5);
        assert_eq!(parse_bound(Some("0.5")), 2.5);
        assert_eq!(parse_bound(Some("nan")), 2.5);
        assert_eq!(parse_bound(Some("x")), 2.5);
        assert_eq!(parse_bound(Some("100")), 16.0);
        let words = pack_constants(Role::Resolve, 0.92, 0.0, 1.0, 0.6, 1280, 720, 33.0, 1.5, 1.5);
        assert_eq!(f32::from_bits(words[9]), gi_bound());
        let words = pack_constants(Role::Reflect, 0.92, 0.0, 1.0, 0.6, 1280, 720, 33.0, 1.5, 1.5);
        assert_eq!(f32::from_bits(words[9]), 1.5);
    }

    #[test]
    fn ambient_detail_is_on_unless_set_to_zero() {
        assert_eq!(parse_detail(None), 1.0);
        assert_eq!(parse_detail(Some("0")), 0.0);
        assert_eq!(parse_detail(Some(" 0.5 ")), 0.5);
        assert_eq!(parse_detail(Some("3")), 1.0);
        assert_eq!(parse_detail(Some("-1")), 0.0);
        assert_eq!(parse_detail(Some("x")), 1.0);
        let words = pack_constants(Role::Resolve, 0.92, 0.0, 1.0, 0.6, 1280, 720, 33.0, 1.5, 1.5);
        assert_eq!(words.len(), 15);
        assert_eq!(f32::from_bits(words[14]), ambient_detail());
        assert!(SOURCE.contains("num32BitConstants=15"));
        assert!(SOURCE.contains("float fresh; float dt; float detail;"));
    }

    #[test]
    fn stamps_read_back() {
        assert_eq!(stamp_us(1_000, 1_000 + 190, 1_000_000), Some(190));
        assert_eq!(stamp_us(5, 5, 1_000_000), None);
        assert_eq!(stamp_us(9, 5, 1_000_000), None);
        assert_eq!(stamp_us(0, 10, 0), None);
        assert_eq!(stamp_us(0, 60_000_000, 1_000_000), None);
    }

    /// Shiraz 4.2: with the bounce light gone the other passes are 4.1's, letter for letter; `raise` makes 4.1's picture (`warp_ambient`).
    #[test]
    fn without_the_bounce_light_the_other_passes_are_what_they_were() {
        let part = |s: &str, name: &str| {
            let from = s.find(name).unwrap_or_else(|| panic!("{name}"));
            s[from..from + s[from..].find("\n#endif").unwrap()].to_owned()
        };
        // (Git on Windows gives a file other ends of lines than the compiler gives a text in the code.)
        let before = BEFORE_4_2.replace("\r\n", "\n");
        for name in ["#ifdef PLACE", "#ifdef GATHER", "#if defined(REFLECT) || defined(RAISE)", "#ifdef AIR", "#ifdef REFLECT"] {
            assert_eq!(part(SOURCE, name), part(&before, name), "{name}");
        }
        let was = part(&before, "#ifdef KEEP");
        let (from, to) = (was.find("// Shiraz 3.1 bounce light").unwrap(), was.find("groupshared float3 gs_mean").unwrap());
        assert_eq!(part(SOURCE, "#ifdef KEEP"), format!("{}{}", &was[..from], &was[to..]));
        assert!(!SOURCE.contains("bounce_") && !SOURCE.contains("nearby"));
    }

    /// Every pass of ours compiles (fxc, no card needed): a pass that does not
    /// leaves the whole ray tracing off ambient light out at run time.
    #[test]
    fn every_pass_compiles() {
        for (part, entry) in [
            ("KEEP", s!("keep")),
            ("KEEP", s!("mean")),
            ("PLACE", s!("place")),
            ("GATHER", s!("gather")),
            ("RAISE", s!("raise")),
            ("AIR", s!("clear_air")),
            ("REFLECT", s!("cap_reflect")),
        ] {
            let source = format!("#define {part}\n{SOURCE}");
            // SAFETY: a static entry name.
            let name = unsafe { entry.to_string() }.unwrap_or_default();
            assert!(crate::host::compile(&source, entry, s!("cs_5_1")).is_ok(), "{part} {name}");
        }
    }

    #[test]
    fn parse_ambient_modes() {
        assert_eq!(parse(""), Set::Off);
        assert_eq!(parse("off"), Set::Off);
        assert_eq!(parse("0"), Set::Off);
        assert_eq!(parse("0.85"), Set::Estimate(0.85));
        assert_eq!(parse("constant:0.12"), Set::Constant(0.12));
    }

    #[test]
    fn detects_all_four_shader_roles() {
        assert_eq!(role_of(b"xxxCS_ScreenProbes_TemporalResolve_yyy"), Some(Role::Resolve));
        assert_eq!(role_of(b"xxxCS_CacheScreenSpaceRadiance_yyy"), Some(Role::Radiance));
        assert_eq!(role_of(b"xxxCS_AccumulateLocalLightInscatteringVolume_yyy"), Some(Role::Air));
        assert_eq!(role_of(b"sr_tracing:CS_RayMiss_de6b91a6"), Some(Role::Reflect));
        assert_eq!(role_of(b"..indirect_light_probes:CS_SpatialFilterAlpha_08e7839f_Wrapped.."), Some(Role::Alpha));
        assert_eq!(role_of(b"..CS_VarianceFilterAlpha_b92710bc_Wrapped.."), None);
        assert_eq!(role_of(b"unrelated_shader"), None);
    }
}

/// The ambient light's last pass (`raise`, the shader as it ships) run on WARP, the software card, over a made-up room, beside 4.1's with its bounce
/// light off: the same picture, bit for bit.
#[cfg(all(test, windows))]
mod warp_ambient {
    use super::*;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
    use windows::core::Interface;

    const W: u32 = 64;
    const H: u32 = 64;

    fn device() -> Option<ID3D12Device> {
        // SAFETY: a standalone WARP device.
        unsafe {
            let factory = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
            let adapter: IDXGIAdapter = factory.EnumWarpAdapter().ok()?;
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
            device
        }
    }

    fn buffer(d: &ID3D12Device, kind: D3D12_HEAP_TYPE, len: u64, uav: bool) -> ID3D12Resource {
        let mut r: Option<ID3D12Resource> = None;
        let state = match kind {
            D3D12_HEAP_TYPE_UPLOAD => D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_HEAP_TYPE_READBACK => D3D12_RESOURCE_STATE_COPY_DEST,
            _ => D3D12_RESOURCE_STATE_COMMON,
        };
        // SAFETY: a plain buffer on a live device.
        unsafe {
            d.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: len,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    Flags: if uav { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE },
                    ..Default::default()
                },
                state,
                None,
                &mut r,
            )
            .expect("buffer");
        }
        r.expect("buffer")
    }

    fn texture(d: &ID3D12Device, format: DXGI_FORMAT, uav: bool) -> ID3D12Resource {
        let mut r: Option<ID3D12Resource> = None;
        // SAFETY: a plain 2D texture on a live device.
        unsafe {
            d.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: W as u64,
                    Height: H,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: if uav { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE },
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut r,
            )
            .expect("texture");
        }
        r.expect("texture")
    }

    fn upload(d: &ID3D12Device, bytes: &[u8]) -> ID3D12Resource {
        let b = buffer(d, D3D12_HEAP_TYPE_UPLOAD, bytes.len() as u64, false);
        let mut p = std::ptr::null_mut();
        // SAFETY: an upload buffer of `bytes.len()` bytes, mapped for the copy.
        unsafe {
            b.Map(0, None, Some(&mut p)).expect("map");
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast::<u8>(), bytes.len());
            b.Unmap(0, None);
        }
        b
    }

    fn footprint(r: &ID3D12Resource, buffer: &ID3D12Resource, format: DXGI_FORMAT) -> [D3D12_TEXTURE_COPY_LOCATION; 2] {
        [
            D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(r.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            },
            D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: W, Height: H, Depth: 1, RowPitch: W * 4 },
                    },
                },
            },
        ]
    }

    fn transition(r: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(Some(r.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: from,
                    StateAfter: to,
                }),
            },
        }
    }

    /// The made-up room's depth as the title writes it (reversed, `near / z`).
    fn room_depth() -> Vec<f32> {
        let tan_y = 0.45f32;
        let mut d = Vec::with_capacity((W * H) as usize);
        for y in 0..H {
            for _x in 0..W {
                let ndc_y = (y as f32 + 0.5) / H as f32 * 2.0 - 1.0;
                let wall = 4.0f32;
                // Below the middle the eye's ray reaches the floor 1.5 m down at this distance.
                let floor = if ndc_y > 0.0 { 1.5 / (ndc_y * tan_y) } else { f32::INFINITY };
                d.push(0.1 / wall.min(floor));
            }
        }
        d
    }

    /// What the pass is given: strength of its shade, how much of the title's own light goes in, `detail`, and the seconds since the last jump.
    struct Given {
        depth: Vec<f32>,
        shade: f32,
        constant: f32,
        detail: f32,
        settled: f32,
    }

    /// The light `raise` leaves, as it is packed. `before`: 4.1's, with its bounce light off.
    fn run(d: &ID3D12Device, given: &Given, before: bool) -> Vec<u32> {
        let source = if before { BEFORE_4_2 } else { SOURCE };
        let code = crate::host::compile(&format!("#define RAISE\n{source}"), s!("raise"), s!("cs_5_1")).expect("raise compiles");
        // SAFETY: plain D3D12 calls on a live WARP device, the pass's own root signature (in its
        // code) and resources made here, waited for with a fence before they are read or dropped.
        unsafe {
            let root: ID3D12RootSignature = d.CreateRootSignature(0, &code).expect("root");
            let pso: ID3D12PipelineState = d
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                })
                .expect("pipeline");
            let queue: ID3D12CommandQueue = d
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("queue");
            let alloc: ID3D12CommandAllocator = d.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("allocator");
            let list: ID3D12GraphicsCommandList =
                d.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).expect("list");

            let depth = texture(d, DXGI_FORMAT_R32_FLOAT, false);
            let light = texture(d, DXGI_FORMAT_R32_UINT, true);
            let to_bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
            let depth_up = upload(d, &to_bytes(&given.depth));
            // The title's own light: dim to bright, some of it in colours the pass takes out.
            let own: Vec<u32> = (0..W * H).map(|i| (i * 7 % 512) | (i * 13 % 512) << 9 | (i * 5 % 512) << 18 | (12 + i % 7) << 27).collect();
            let light_up = upload(d, &own.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
            // The probe estimate: another light at each point, with a direction; the room's mean too.
            let mut cells = vec![0f32; (CELL_BYTES / 4) as usize];
            let at = (CELLS * 4) as usize;
            cells[at..at + 4].copy_from_slice(&[0.5, 0.45, 0.4, given.settled]);
            let points: Vec<f32> = (0..POINT_BYTES / 4).map(|i| if i % 4 == 3 { 0.1 + (i % 97) as f32 / 97.0 } else { (i % 11) as f32 / 22.0 - 0.25 }).collect();
            let bufs: Vec<(ID3D12Resource, ID3D12Resource)> = [to_bytes(&cells), to_bytes(&points), vec![0u8; 320 * 180 * 16], vec![0u8; 48]]
                .iter()
                .map(|b| (buffer(d, D3D12_HEAP_TYPE_DEFAULT, b.len() as u64, true), upload(d, b)))
                .collect();
            for (to, from) in &bufs {
                list.CopyResource(to, from);
            }
            let [dst, src] = footprint(&depth, &depth_up, DXGI_FORMAT_R32_FLOAT);
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            let [dst, src] = footprint(&light, &light_up, DXGI_FORMAT_R32_UINT);
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            let mut barriers = vec![
                transition(&depth, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                transition(&light, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            ];
            for (b, _) in &bufs {
                barriers.push(transition(b, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS));
            }
            list.ResourceBarrier(&barriers);

            let heap: ID3D12DescriptorHeap = d
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 2,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .expect("descriptors");
            let step = d.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();
            let gpu = heap.GetGPUDescriptorHandleForHeapStart();
            d.CreateShaderResourceView(
                &depth,
                Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_FLOAT,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                }),
                cpu,
            );
            d.CreateUnorderedAccessView(
                &light,
                None,
                Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_UINT,
                    ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                }),
                D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + step },
            );
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            let mut words = pack_constants(Role::Resolve, 0.92, given.constant, given.shade, 0.6, W, H, 33.0, 1.5, 1.5).to_vec();
            words[14] = given.detail.to_bits();
            if before {
                // (Its bounce light's strength and reach.)
                words.extend([0.0f32.to_bits(), 1.5f32.to_bits()]);
            }
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, gpu);
            list.SetComputeRootDescriptorTable(2, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + step as u64 });
            if before {
                list.SetComputeRootDescriptorTable(7, gpu);
            }
            for (i, (b, _)) in bufs.iter().enumerate().take(if before { 4 } else { 2 }) {
                list.SetComputeRootUnorderedAccessView(3 + i as u32, b.GetGPUVirtualAddress());
            }
            list.SetPipelineState(&pso);
            list.Dispatch(W.div_ceil(8), H.div_ceil(8), 1);

            let back = buffer(d, D3D12_HEAP_TYPE_READBACK, (W * H * 4) as u64 + 16, false);
            list.ResourceBarrier(&[
                transition(&light, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
            ]);
            let [src, dst] = footprint(&light, &back, DXGI_FORMAT_R32_UINT);
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            list.Close().expect("close");
            queue.ExecuteCommandLists(&[Some(list.cast().expect("command list"))]);
            let fence: ID3D12Fence = d.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("fence");
            let event = CreateEventW(None, false, false, None).expect("event");
            queue.Signal(&fence, 1).expect("signal");
            fence.SetEventOnCompletion(1, event).expect("fence event");
            WaitForSingleObject(event, INFINITE);
            let _ = windows::Win32::Foundation::CloseHandle(event);
            assert!(d.GetDeviceRemovedReason().is_ok(), "device removed: {:?}", d.GetDeviceRemovedReason());

            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).expect("map");
            let words = std::slice::from_raw_parts(p.cast::<u32>(), (W * H) as usize).to_vec();
            back.Unmap(0, None);
            words
        }
    }

    #[test]
    fn without_the_bounce_light_the_ambient_light_is_the_same_on_warp() {
        let Some(d) = device() else {
            eprintln!("no WARP device: skipped");
            return;
        };
        let empty = || vec![0f32; (W * H) as usize];
        let given = |depth, shade, constant, detail, settled| Given { depth, shade, constant, detail, settled };
        let mut pictures = Vec::new();
        for g in [
            given(room_depth(), 1.0, 0.0, 1.0, 5.0),
            // (As it is in play: the logs say that its depth reads 0 everywhere.)
            given(empty(), 1.0, 0.0, 1.0, 5.0),
            given(room_depth(), 0.0, 0.0, 0.0, 0.1),
            given(room_depth(), 1.0, 0.09, 1.0, 5.0),
        ] {
            let (before, now) = (run(&d, &g, true), run(&d, &g, false));
            assert!(before == now, "another picture: {} pixels", before.iter().zip(&now).filter(|(a, b)| a != b).count());
            pictures.push(now);
        }
        // (And it is a picture, another one for each.)
        assert!(pictures.iter().all(|p| p.iter().any(|&v| v != p[0])));
        assert!((1..pictures.len()).all(|i| pictures[i] != pictures[i - 1]));
        println!("the ambient light on WARP: {} pictures of {} pixels as 4.1's", pictures.len(), W * H);
    }
}
