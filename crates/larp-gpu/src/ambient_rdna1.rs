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

/// Shiraz 3.1 bounce light (F10 Picture, `SHIRAZ_BOUNCE_LIGHT`): the strength of the
/// light nearby surfaces seen on screen give each other, 0 (off, the default) to 1.5.
/// Written for Shiraz, on the inputs this stand-in already has (the light the
/// surfaces seen send out, kept at 320x180, and the depth): no other fork has
/// it. Off, the passes run exactly as before and the 320x180 copy is not made.
static BOUNCE: AtomicU32 = AtomicU32::new(0);

/// How far a bounce reaches, in metres.
const BOUNCE_RADIUS: f32 = 1.5;

/// The furthest the bounce light's strength goes.
pub const BOUNCE_MOST: f32 = 1.5;

/// Shiraz 3.5: whether the bounce light is on.
pub(crate) fn bounce_on() -> bool {
    bounce() > 0.0
}

fn bounce() -> f32 {
    f32::from_bits(BOUNCE.load(Ordering::Relaxed))
}

fn clamp_bounce(v: f64) -> f32 {
    if v.is_finite() { (v as f32).clamp(0.0, BOUNCE_MOST) } else { 0.0 }
}

/// Sets the bounce light's strength (0 off), from F10 or `SHIRAZ_BOUNCE_LIGHT`.
pub fn ask_bounce(v: f64) {
    let v = clamp_bounce(v);
    let was = f32::from_bits(BOUNCE.swap(v.to_bits(), Ordering::Relaxed));
    if was != v {
        tracing::info!(strength = v, "bounce light: strength set (0 is off)");
    }
}

/// For the settings menu: whether it runs, and what the ambient light's last
/// pass took on the card with it as it stands.
pub fn bounce_status() -> String {
    let us = TIMED_US.load(Ordering::Relaxed);
    let took = if us == 0 { String::new() } else { format!(" The light's last pass took {:.2} ms on the card.", us as f32 / 1000.0) };
    if !on() {
        "Unavailable: Shiraz's ray tracing off ambient light is not running.".to_owned()
    } else if bounce() <= 0.0 {
        format!("Off: the ambient light as before.{took}")
    } else {
        format!("{:.2}: nearby surfaces light each other, up to {BOUNCE_RADIUS} m.{took}", bounce())
    }
}

/// The card's time for the ambient light's last pass, timed every 16th frame so
/// turning the bounce light on and off shows what it costs. A timestamp pair read
/// back a frame or more later; microseconds, 0 not yet. Shiraz 3.2: the whole pass
/// after the title's probe resolve (`place`, `gather` and `raise`; 3.1 timed `raise`
/// alone), with the bounce light's own copy of the screen's light (`keep_near`) timed
/// apart.
static TIMED_US: AtomicU32 = AtomicU32::new(0);
static NEAR_US: AtomicU32 = AtomicU32::new(0);

/// What is timed: the pass after the probe resolve, and `keep_near`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Timed {
    Pass = 0,
    Near = 1,
}

struct Timer {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    ptr: *const u64,
    freq: u64,
}

// SAFETY: the heap and the mapped read-back buffer are only used under `TIMER`'s lock.
unsafe impl Send for Timer {}

/// The timer, and for each of [`Timed`]: frames seen, and whether a pair was resolved.
/// Then the bounce light's last tally read and whether one was copied.
struct Timing {
    timer: Option<Timer>,
    made: bool,
    frames: [u64; 2],
    has: [bool; 2],
    tally: [u32; TALLY_WORDS],
    tallied: bool,
}

static TIMER: Mutex<Timing> =
    Mutex::new(Timing { timer: None, made: false, frames: [0; 2], has: [false; 2], tally: [0; TALLY_WORDS], tallied: false });

/// Shiraz 3.3: the pixels the bounce light's last tally looked at (0: none, or no tally read
/// yet). The first long 3.2 log said 0% added and 0% brighter on every line, which a tally that
/// is never read says too.
static LOOKED: AtomicU32 = AtomicU32::new(0);

/// Where the bounce light's tally is copied in the read-back buffer, after the two stamp pairs.
const TALLY_AT: u64 = 32;
/// Shiraz 3.4: the tally's words: looked, added, brighter, then why the bounce light added
/// nothing (both long 3.3 logs said 0% added on High all session, with the tally read): the
/// pixels it reached (near enough, and room for samples), the samples it took, those it kept
/// (facing the pixel, within reach), and the depth looked at in tenths of a metre (to 200 m).
/// Shiraz 3.5: and the raw depth of the pixels looked at: how many read exactly 0 (a cleared
/// reversed depth, or one not written yet) and the largest read (as its bits).
/// Shiraz 3.5 too: the same two for the bounce light's own depth (`depth_b`).
const TALLY_WORDS: usize = 11;
/// Shiraz 3.4: the tally's bytes, the words rounded up to 16.
const TALLY_BYTES: u64 = 48;

fn make_timer() -> Option<Timer> {
    let h = host()?;
    let freq = h.graphics_timestamp_frequency()?;
    let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 4, NodeMask: 0 };
    let mut heap: Option<ID3D12QueryHeap> = None;
    // SAFETY: a valid device and query heap description.
    unsafe { h.device.CreateQueryHeap(&desc, &mut heap) }.ok()?;
    let back = h.read_back_buffer(crate::hostmem::Pool::Diagnostics, 256)?;
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: a read-back buffer, mapped for its life.
    unsafe { back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: (TALLY_AT + TALLY_BYTES) as usize }), Some(&mut ptr)) }.ok()?;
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

/// Starts timing `what` this frame (every 16th one); whether it did.
fn timer_begin(list: &ID3D12GraphicsCommandList, what: Timed) -> bool {
    let mut t = TIMER.lock().unwrap_or_else(|e| e.into_inner());
    let i = what as usize;
    t.frames[i] += 1;
    if t.frames[i] % 16 != 0 {
        return false;
    }
    if !t.made {
        t.made = true;
        t.timer = make_timer();
    }
    let has = t.has[i];
    let tallied = t.tallied;
    let Some(timer) = t.timer.as_ref() else { return false };
    let (ptr, freq, heap) = (timer.ptr, timer.freq, timer.heap.clone());
    let mut said = None;
    if has {
        // SAFETY: the mapped buffer holds the pair resolved 16 frames ago.
        let (a, b) = unsafe { (*ptr.add(2 * i), *ptr.add(2 * i + 1)) };
        if let Some(us) = stamp_us(a, b, freq) {
            if what == Timed::Pass {
                TIMED_US.store(us, Ordering::Relaxed);
                said = Some(us);
            } else {
                NEAR_US.store(us, Ordering::Relaxed);
            }
        }
    }
    let mut tally = None;
    if what == Timed::Pass && tallied {
        // SAFETY: the mapped buffer holds the tally copied 16 frames ago, its words.
        let now: [u32; TALLY_WORDS] = unsafe {
            let at = ptr.cast::<u8>().add(TALLY_AT as usize).cast::<u32>();
            std::array::from_fn(|i| *at.add(i))
        };
        tally = tally_since([t.tally[0], t.tally[1], t.tally[2]], [now[0], now[1], now[2]]);
        REACH.store(reach_since(&t.tally, &now).map_or(0, pack_reach), Ordering::Relaxed);
        if let Some((zero, most)) = raw_depth(&t.tally, &now) {
            RAW_DEPTH.store(((zero * 10000.0).round() as u64) << 32 | u64::from(most.to_bits()), Ordering::Relaxed);
        }
        if let Some((zero, most)) = raw_depth_at(&t.tally, &now, 9) {
            RAW_DEPTH_B.store(((zero * 10000.0).round() as u64) << 32 | u64::from(most.to_bits()), Ordering::Relaxed);
        }
        LOOKED.store(now[0].wrapping_sub(t.tally[0]), Ordering::Relaxed);
        t.tally = now;
    }
    // SAFETY: an open list and a live query heap.
    unsafe { list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 2 * i as u32) };
    drop(t);
    if let Some(us) = said {
        log_time(us, tally);
    }
    true
}

fn timer_end(list: &ID3D12GraphicsCommandList, what: Timed) {
    let mut t = TIMER.lock().unwrap_or_else(|e| e.into_inner());
    let i = what as usize;
    let Some(timer) = t.timer.as_ref() else { return };
    // SAFETY: an open list, a live query heap and read-back buffer.
    unsafe {
        list.EndQuery(&timer.heap, D3D12_QUERY_TYPE_TIMESTAMP, 2 * i as u32 + 1);
        list.ResolveQueryData(&timer.heap, D3D12_QUERY_TYPE_TIMESTAMP, 2 * i as u32, 2, &timer.back, 16 * i as u64);
    }
    t.has[i] = true;
}

/// Shiraz 3.2: copies the bounce light's tally into the read-back buffer, on a frame whose
/// pass was timed. `raise` wrote it as an unordered access view just before.
fn copy_tally(list: &HostList, tally: &ID3D12Resource) {
    let mut t = TIMER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(timer) = t.timer.as_ref() else { return };
    let global = |sync: [D3D12_BARRIER_SYNC; 2], access: [D3D12_BARRIER_ACCESS; 2]| D3D12_GLOBAL_BARRIER {
        SyncBefore: sync[0],
        SyncAfter: sync[1],
        AccessBefore: access[0],
        AccessAfter: access[1],
    };
    let before = global(
        [D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_SYNC_COPY],
        [D3D12_BARRIER_ACCESS_UNORDERED_ACCESS, D3D12_BARRIER_ACCESS_COPY_SOURCE],
    );
    let after = global(
        [D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_SYNC_COMPUTE_SHADING],
        [D3D12_BARRIER_ACCESS_COPY_SOURCE, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS],
    );
    let group = |g: &D3D12_GLOBAL_BARRIER| D3D12_BARRIER_GROUP {
        Type: D3D12_BARRIER_TYPE_GLOBAL,
        NumBarriers: 1,
        Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: g },
    };
    // SAFETY: an open list; the tally is kept alive by `list.keep` and the read-back
    // buffer by `TIMER`; the barriers live through each call.
    unsafe {
        list.list7.Barrier(&[group(&before)]);
        list.list.CopyBufferRegion(&timer.back, TALLY_AT, tally, 0, TALLY_BYTES);
        list.list7.Barrier(&[group(&after)]);
    }
    t.tallied = true;
}

/// The tally's counts since the last one read (they wrap), as the share of the pixels
/// looked at that the bounce light added light to, and that it made brighter in the end.
fn tally_since(was: [u32; 3], now: [u32; 3]) -> Option<[f32; 2]> {
    let [seen, added, shows] = [0, 1, 2].map(|i| now[i].wrapping_sub(was[i]));
    (seen > 0).then(|| [added as f32 / seen as f32, shows as f32 / seen as f32])
}

/// Shiraz 3.4: of the pixels looked at since the last read, the share the bounce light reached,
/// of the samples it took the share it kept, and the mean depth looked at in metres.
fn reach_since(was: &[u32; TALLY_WORDS], now: &[u32; TALLY_WORDS]) -> Option<[f32; 3]> {
    let d: [u32; TALLY_WORDS] = std::array::from_fn(|i| now[i].wrapping_sub(was[i]));
    (d[0] > 0).then(|| {
        [d[3] as f32 / d[0] as f32, if d[4] > 0 { d[5] as f32 / d[4] as f32 } else { 0.0 }, d[6] as f32 / d[0] as f32 / 10.0]
    })
}

/// Shiraz 3.4: [`reach_since`] in 16-bit hundredths, the first in the low bits.
fn pack_reach(r: [f32; 3]) -> u64 {
    let mut packed = 0u64;
    for (i, v) in r.into_iter().enumerate() {
        let hundredths = (v.max(0.0) * 100.0).round().min(65535.0) as u64;
        packed |= hundredths << (16 * i);
    }
    packed
}

/// Shiraz 3.5: of the pixels looked at since the last read, the share whose raw depth was 0, and
/// the largest raw depth read since the start.
fn raw_depth(was: &[u32; TALLY_WORDS], now: &[u32; TALLY_WORDS]) -> Option<(f32, f32)> {
    raw_depth_at(was, now, 7)
}

/// Shiraz 3.5: [`raw_depth`] from the pair of words at `at` (7 the ambient light's depth, 9 the
/// bounce light's).
fn raw_depth_at(was: &[u32; TALLY_WORDS], now: &[u32; TALLY_WORDS], at: usize) -> Option<(f32, f32)> {
    let looked = now[0].wrapping_sub(was[0]);
    (looked > 0).then(|| (now[at].wrapping_sub(was[at]) as f32 / looked as f32, f32::from_bits(now[at + 1])))
}

/// Shiraz 3.5: which texture the bounce light reads as depth, as last chosen
/// (`crate::draw`'s `add_indirect_light`): 0 none yet, 1 the ambient light's, 2 the upscaler's.
static BOUNCE_DEPTH_FROM: AtomicU32 = AtomicU32::new(0);

/// Shiraz 3.5: notes [`BOUNCE_DEPTH_FROM`].
pub(crate) fn note_bounce_depth(upscalers: bool) {
    BOUNCE_DEPTH_FROM.store(if upscalers { 2 } else { 1 }, Ordering::Relaxed);
}

fn bounce_depth_source() -> &'static str {
    match BOUNCE_DEPTH_FROM.load(Ordering::Relaxed) {
        1 => "the ambient light's",
        2 => "the upscaler's",
        _ => "none yet",
    }
}

/// Shiraz 3.5: the bounce light's own depth as [`RAW_DEPTH`].
static RAW_DEPTH_B: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Shiraz 3.5: the last [`raw_depth`]: the share at 0 in hundredths, then the largest's bits.
static RAW_DEPTH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Shiraz 3.4: the last [`reach_since`], packed in 16-bit hundredths (0 before any).
static REACH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Says the pass's time every 30 s, with the bounce light's strength and, with it on,
/// its cost and how much of the picture it reaches.
fn log_time(us: u32, tally: Option<[f32; 2]>) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed().as_secs() < 30) {
        return;
    }
    *last = Some(Instant::now());
    let near = NEAR_US.load(Ordering::Relaxed);
    if bounce() > 0.0 {
        let [added, shows] = tally.unwrap_or([0.0; 2]).map(|v| v * 100.0);
        let reach = REACH.load(Ordering::Relaxed);
        let part = |i: u32| ((reach >> (16 * i)) & 0xFFFF) as f32 / 100.0;
        let raw = RAW_DEPTH.load(Ordering::Relaxed);
        let (raw_zero, raw_most) = ((raw >> 32) as f32 / 100.0, f32::from_bits(raw as u32));
        let raw_b = RAW_DEPTH_B.load(Ordering::Relaxed);
        let (bounce_zero, bounce_most) = ((raw_b >> 32) as f32 / 100.0, f32::from_bits(raw_b as u32));
        tracing::info!(
            looked = LOOKED.load(Ordering::Relaxed),
            tally_read = tally.is_some(),
            ms = format_args!("{:.2}", us as f32 / 1000.0),
            bounce = bounce(),
            near_ms = format_args!("{:.2}", near as f32 / 1000.0),
            added_pct = format_args!("{added:.0}"),
            brighter_pct = format_args!("{shows:.0}"),
            reached_pct = format_args!("{:.0}", part(0) * 100.0),
            samples_kept_pct = format_args!("{:.0}", part(1) * 100.0),
            mean_depth_m = format_args!("{:.1}", part(2)),
            raw_depth_zero_pct = format_args!("{raw_zero:.0}"),
            raw_depth_most = format_args!("{raw_most:e}"),
            bounce_depth_zero_pct = format_args!("{bounce_zero:.0}"),
            bounce_depth_most = format_args!("{bounce_most:e}"),
            bounce_depth = bounce_depth_source(),
            "RT-off ambient light: its whole last pass on the card; the bounce light's own copy of the screen's light (near_ms); the share of the picture it added light to, and the share it made brighter in the end (more than 5%), of the pixels looked at (looked; tally_read=false: no tally came back); the share it reached (near enough, with room to look around), the share of its samples kept (facing the point, within reach) and the mean depth it looked at; of the ambient light's depth as read, the share at exactly 0 and the largest value; the same of the bounce light's own depth (Shiraz 3.5), and which texture that is"
        );
    } else {
        tracing::info!(
            ms = format_args!("{:.2}", us as f32 / 1000.0),
            bounce = bounce(),
            "RT-off ambient light: its whole last pass on the card (with the bounce light at this strength; 0 is off)"
        );
    }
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
// Shiraz 3.5: t1 is the bounce light's own depth (only `raise` reads it, with the bounce light on).
#define RS "RootConstants(num32BitConstants=17, b0), DescriptorTable(SRV(t0, flags=DESCRIPTORS_VOLATILE)), DescriptorTable(UAV(u0)), UAV(u1), UAV(u2), UAV(u3), UAV(u4), DescriptorTable(SRV(t1, flags=DESCRIPTORS_VOLATILE))"
#define CX 64
#define CY 36
#define CELLS (CX * CY)
#define PX 160
#define PY 90
// Shiraz 3.1 bounce light: the light the surfaces seen send out, at 320x180.
#define NX 320
#define NY 180
cbuffer Set : register(b0) {
    float level; float constant; float strength; float radius;
    float near; float tan_y; uint width; uint height;
    float follow; float most; float air; float jump;
    float fresh; float dt; float detail;
    float bounce; float bounce_radius;
};
Texture2D<float> depth : register(t0);
// Shiraz 3.5: the depth the bounce light reads, apart from the ambient light's (`depth`), so the
// ambient light comes out as it did whatever this one holds.
Texture2D<float> depth_b : register(t1);
RWStructuredBuffer<float4> cells : register(u1);
RWStructuredBuffer<float4> points : register(u2);
RWStructuredBuffer<float4> nearby : register(u3);
// Shiraz 3.2: a tally of every 256th pixel (16 x 16) of `raise` with the bounce light on: those
// looked at, those it added light to, and those it made brighter in the end (see `log_time`).
RWByteAddressBuffer tally : register(u4);
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float3 seen(int2 p, float2 size) {
    float d = depth.Load(int3(clamp(p, int2(0, 0), int2(size) - 1), 0));
    float z = min(near / max(d, 1e-7), 1000.0);
    float2 ndc = (float2(p) + 0.5) / size * 2.0 - 1.0;
    return float3(ndc.x * tan_y * size.x / size.y * z, -ndc.y * tan_y * z, z);
}

// Shiraz 3.5: `seen` from the bounce light's depth.
float3 seen_b(int2 p, float2 size) {
    float d = depth_b.Load(int3(clamp(p, int2(0, 0), int2(size) - 1), 0));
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
// Shiraz 3.1 bounce light: the same compressed light as `keep`, at NX x NY.
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void keep_near(uint3 at : SV_DispatchThreadID) {
    if (at.x >= NX || at.y >= NY) return;
    uint w, h;
    radiance.GetDimensions(w, h);
    float3 sum = 0;
    for (uint y = 0; y < 2; y++) for (uint x = 0; x < 2; x++) {
        uint2 p = min(uint2((float2(at.xy) + (float2(x, y) + 0.5) / 2.0) * float2(w, h) / float2(NX, NY)), uint2(w, h) - 1);
        float3 c = max(radiance[p], 0.0);
        c = any(isnan(c)) || any(isinf(c)) ? 0.0 : c;
        float lum = dot(c, LUMA);
        sum += c / (1.0 + lum / 18.0);
    }
    nearby[at.y * NX + at.x] = float4(sum / 4.0, 1.0);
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
    // Shiraz 3.1 bounce light (`SHIRAZ_BOUNCE_LIGHT`, off unless set): light from the
    // surfaces seen within `bounce_radius` metres that face this point, each sample's
    // light weighted by the cosine at this point and by distance. Nearby walls and floors
    // tint each other. Bounded by a share of the estimate so a sunlit wall cannot flood a
    // dark room.
    // Shiraz 3.2: made strong enough to see. 3.1 capped the reach at 64 pixels (about 30 cm
    // at 3 m), dropped samples more than about 20 cm apart in depth (most of a corner's other
    // wall), and was then mostly lost in the `max` with the title's own light below. Now: up to
    // 160 pixels, the distance weight alone rejects far samples, twice the weight, and up to
    // `bounce` times the estimate (High 1.5: a corner can reach 2.5 times the room's light).
    // Still raised to with `max`, never added on top of the title's light, so a frame's
    // result fed back as the next frame's history cannot build up.
    float3 alone = found;
    // Shiraz 3.4: for the tally, why it added nothing (reached, samples taken, kept).
    uint b_reach = 0, b_taken = 0, b_kept = 0;
    // Shiraz 3.5: the point and its facing from the bounce light's own depth (`depth_b`). In the
    // 3.4 logs the ambient light's depth read 200 m or more at every pixel, so the bounce light
    // never reached a pixel; the ambient light keeps reading `depth` as it did.
    float3 bc = c, bn = n;
    if (bounce > 0.0) {
        bc = seen_b(p, size);
        float3 bl = seen_b(p + int2(-1, 0), size), br = seen_b(p + int2(1, 0), size);
        float3 bu = seen_b(p + int2(0, -1), size), bd = seen_b(p + int2(0, 1), size);
        float3 bdx = abs(bl.z - bc.z) < abs(br.z - bc.z) ? bc - bl : br - bc;
        float3 bdy = abs(bu.z - bc.z) < abs(bd.z - bc.z) ? bc - bu : bd - bc;
        bn = normalize(cross(bdy, bdx) + float3(0, 0, -1e-9));
        if (dot(bn, bc) > 0.0) bn = -bn;
    }
    if (bounce > 0.0 && bc.z < 180.0) {
        float bpx = min(bounce_radius * size.y / (2.0 * tan_y * bc.z), 160.0);
        if (bpx >= 2.0) {
            b_reach = 1;
            float3 got = 0;
            const int M = 8;
            float inv_b2 = rcp(bounce_radius * bounce_radius);
            [unroll]
            for (int i = 0; i < M; i++) {
                float a = (i + bayer + 0.5) * (6.2831853 / M);
                float sa, ca;
                sincos(a, sa, ca);
                int2 q = p + int2(round(float2(ca, sa) * (sqrt((i + 0.5) / M) * bpx)));
                float3 sp = seen_b(q, size);
                b_taken++;
                if (sp.z >= 180.0) continue;
                float3 v = sp - bc;
                float vv = dot(v, v);
                float cosr = dot(bn, v) * rsqrt(vv + 1e-6);
                if (cosr <= 0.05) continue;
                float w = saturate(1.0 - vv * inv_b2);
                if (w > 0.0) b_kept++;
                int2 nq = clamp(int2((float2(q) + 0.5) / size * float2(NX, NY)), int2(0, 0), int2(NX, NY) - 1);
                got += nearby[nq.y * NX + nq.x].rgb * (cosr * w);
            }
            float3 add = scrub3(got * (2.0 / M)) * (bounce * level * open);
            float most_add = bounce * max(dot(found, LUMA), 0.02);
            add *= min(1.0, most_add / max(dot(add, LUMA), 1e-6));
            found += add;
        }
    }
    // Soft shadow fill so shadowed architectural undersides (bridges, awnings, canopies) stay readable.
    float3 floor_light = float3(0.028, 0.030, 0.033) * open;
    found = max(found, floor_light);
    alone = max(alone, floor_light);
    float3 was = scrub3(unpack(light[p]));
    if (is_probe_garbage(was)) was = 0.0;
    float bound = fresh > 0.0 ? lerp(1.0, most, saturate(cells[CELLS].a / fresh)) : most;
    // Scene-adaptive HDR bound (no hardcoded low ceiling): keeps outdoor bright
    // daylight & metallic white car paint crisp while capping indoor rooms cleanly.
    // Shiraz 3.2: bound by the estimate without the bounce light (the same as
    // `found` with it off), so the bounce light does not let the title's own go higher.
    float top = max(dot(alone, LUMA) * bound, 1e-6);
    float has = dot(was, LUMA);
    was *= min(1.0, top / max(has, 1e-6));
    float3 result = max(was, found);
    light[p] = pack(result);
    if (bounce > 0.0 && ((p.x | p.y) & 15) == 0) {
        uint _t;
        tally.InterlockedAdd(0, 1, _t);
        if (dot(found - alone, LUMA) > 0.01 * dot(alone, LUMA)) tally.InterlockedAdd(4, 1, _t);
        if (dot(result, LUMA) > 1.05 * dot(max(was, alone), LUMA)) tally.InterlockedAdd(8, 1, _t);
        tally.InterlockedAdd(12, b_reach, _t);
        tally.InterlockedAdd(16, b_taken, _t);
        tally.InterlockedAdd(20, b_kept, _t);
        tally.InterlockedAdd(24, uint(min(bc.z, 200.0) * 10.0), _t);
        // Shiraz 3.5: the raw depth, the ambient light's then the bounce light's.
        float raw = depth.Load(int3(clamp(int2(p), int2(0, 0), int2(size) - 1), 0));
        if (raw == 0.0) tally.InterlockedAdd(28, 1, _t);
        tally.InterlockedMax(32, asuint(max(raw, 0.0)), _t);
        float raw_b = depth_b.Load(int3(clamp(int2(p), int2(0, 0), int2(size) - 1), 0));
        if (raw_b == 0.0) tally.InterlockedAdd(36, 1, _t);
        tally.InterlockedMax(40, asuint(max(raw_b, 0.0)), _t);
    }
}
#endif
"#;

const CELLS: u64 = 64 * 36;
const CELL_BYTES: u64 = (2 * CELLS + 1) * 16;
const POINT_BYTES: u64 = 160 * 90 * 48;
/// Shiraz 3.1 bounce light: 320 x 180 float4.
const NEAR_BYTES: u64 = 320 * 180 * 16;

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
    /// Shiraz 3.1 bounce light: `keep_near` and its NX x NY light.
    keep_near: ID3D12PipelineState,
    nearby: ID3D12Resource,
    /// Shiraz 3.2: the bounce light's tally (`raise`, u4), [`TALLY_BYTES`].
    tally: ID3D12Resource,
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
    let keep_near = pipeline("KEEP", s!("keep_near"))?;
    let mean = pipeline("KEEP", s!("mean"))?;
    let place = pipeline("PLACE", s!("place"))?;
    let gather = pipeline("GATHER", s!("gather"))?;
    let raise = pipeline("RAISE", s!("raise"))?;
    let air = pipeline("AIR", s!("clear_air"))?;
    let reflect = pipeline("REFLECT", s!("cap_reflect"))?;
    let cells = h.uav_buffer(crate::hostmem::Pool::Copies, CELL_BYTES).ok_or_else(windows::core::Error::empty)?;
    let points = h.uav_buffer(crate::hostmem::Pool::Copies, POINT_BYTES).ok_or_else(windows::core::Error::empty)?;
    let nearby = h.uav_buffer(crate::hostmem::Pool::Copies, NEAR_BYTES).ok_or_else(windows::core::Error::empty)?;
    let tally = h.uav_buffer(crate::hostmem::Pool::Copies, TALLY_BYTES).ok_or_else(windows::core::Error::empty)?;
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
        keep_near,
        nearby,
        tally,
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
) -> [u32; 17] {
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
        if role == Role::Resolve { bounce() } else { 0.0f32 }.to_bits(),
        BOUNCE_RADIUS.to_bits(),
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
    /// Shiraz 3.5: the bounce light's own depth (Resolve only; `depth` where none is found).
    pub(crate) bounce_depth: Option<D3D12_GPU_DESCRIPTOR_HANDLE>,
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
    list.keep(&pass.nearby);
    list.keep(&pass.tally);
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
        l.SetComputeRoot32BitConstants(0, 17, words.as_ptr().cast(), 0);
        if let Some(depth) = views.depth {
            l.SetComputeRootDescriptorTable(1, depth);
        }
        if let Some(depth) = views.bounce_depth.or(views.depth) {
            l.SetComputeRootDescriptorTable(7, depth);
        }
        l.SetComputeRootDescriptorTable(2, views.image);
        l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(5, pass.nearby.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(6, pass.tally.GetGPUVirtualAddress());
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
                if bounce() > 0.0 {
                    // 320x180 at 8x4 a group.
                    let timed = timer_begin(l, Timed::Near);
                    run_scoped(&pass.keep_near, 40, 45, 1, &pass.nearby);
                    if timed {
                        timer_end(l, Timed::Near);
                    }
                }
                KEPT.store(true, Ordering::Relaxed);
            }
            Role::Air | Role::Alpha => run_global(&pass.air, dx, dy, dz),
            Role::Reflect => run_global(&pass.reflect, dx, dy, dz),
            Role::Resolve => {
                let timed = timer_begin(l, Timed::Pass);
                if constant == 0.0 {
                    run_scoped(&pass.place, 8, 9, 1, &pass.cells);
                    // LDS-tiled 8x8 threadgroups covering 160x90 -> 20x12 groups
                    run_scoped(&pass.gather, 20, 12, 1, &pass.points);
                }
                run_global(&pass.raise, dx, dy, dz);
                if timed {
                    timer_end(l, Timed::Pass);
                    if bounce() > 0.0 && constant == 0.0 {
                        copy_tally(list, &pass.tally);
                    }
                }
            }
        }
    }
    true
}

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
        assert_eq!(words.len(), 17);
        assert_eq!(f32::from_bits(words[14]), ambient_detail());
        assert!(SOURCE.contains("num32BitConstants=17"));
        assert!(SOURCE.contains("float fresh; float dt; float detail;"));
    }

    #[test]
    fn the_bounce_light_is_off_unless_asked_and_bounded() {
        assert_eq!(bounce(), 0.0);
        let words = pack_constants(Role::Resolve, 0.92, 0.0, 1.0, 0.6, 1280, 720, 33.0, 1.5, 1.5);
        assert_eq!(f32::from_bits(words[15]), 0.0);
        assert_eq!(f32::from_bits(words[16]), BOUNCE_RADIUS);
        assert_eq!(clamp_bounce(1.0), 1.0);
        assert_eq!(clamp_bounce(9.0), BOUNCE_MOST);
        assert_eq!(clamp_bounce(-1.0), 0.0);
        assert_eq!(clamp_bounce(f64::NAN), 0.0);
        assert!(SOURCE.contains("float bounce; float bounce_radius;"));
        assert!(SOURCE.contains("UAV(u3)"));
        assert!(SOURCE.contains("void keep_near("));
    }

    /// Shiraz 3.2: the bounce light reaches far enough to see, keeps the title's light bound
    /// by the estimate without it (so off is 3.1's picture exactly), and tallies what it does.
    #[test]
    fn the_bounce_light_reaches_and_tallies() {
        assert!(SOURCE.contains("UAV(u3), UAV(u4)"));
        assert!(SOURCE.contains("RWByteAddressBuffer tally : register(u4);"));
        assert!(SOURCE.contains("min(bounce_radius * size.y / (2.0 * tan_y * bc.z), 160.0)"));
        assert!(SOURCE.contains("float most_add = bounce * max(dot(found, LUMA), 0.02);"));
        assert!(SOURCE.contains("float3 alone = found;"));
        assert!(SOURCE.contains("float top = max(dot(alone, LUMA) * bound, 1e-6);"));
        assert!(SOURCE.contains("float3 result = max(was, found);"));
        // The bounce loop no longer drops samples by their depth alone.
        let bounce = &SOURCE[SOURCE.find("float3 alone = found;").unwrap()..SOURCE.find("float3 floor_light").unwrap()];
        assert!(!bounce.contains("smoothstep"));
    }

    #[test]
    fn stamps_and_tallies_read_back() {
        assert_eq!(stamp_us(1_000, 1_000 + 190, 1_000_000), Some(190));
        assert_eq!(stamp_us(5, 5, 1_000_000), None);
        assert_eq!(stamp_us(9, 5, 1_000_000), None);
        assert_eq!(stamp_us(0, 10, 0), None);
        assert_eq!(stamp_us(0, 60_000_000, 1_000_000), None);
        assert_eq!(tally_since([0; 3], [200, 50, 20]), Some([0.25, 0.1]));
        // Shiraz 3.4: why it added nothing.
        assert_eq!(reach_since(&[0; TALLY_WORDS], &[200, 0, 0, 100, 800, 200, 6000, 0, 0, 0, 0]), Some([0.5, 0.25, 3.0]));
        assert_eq!(reach_since(&[5; TALLY_WORDS], &[5; TALLY_WORDS]), None);
        assert_eq!(pack_reach([0.5, 0.25, 3.0]), 50 | (25 << 16) | (300 << 32));
        let mut now = [0; TALLY_WORDS];
        now[0] = 200;
        now[7] = 50;
        now[8] = 0.25f32.to_bits();
        assert_eq!(raw_depth(&[0; TALLY_WORDS], &now), Some((0.25, 0.25)));
        assert!(SOURCE.contains("tally.InterlockedMax(32, asuint(max(raw, 0.0)), _t);"));
        assert!(SOURCE.contains("tally.InterlockedAdd(24, uint(min(bc.z, 200.0) * 10.0), _t);"));
        now[9] = 20;
        now[10] = 0.5f32.to_bits();
        assert_eq!(raw_depth_at(&[0; TALLY_WORDS], &now, 9), Some((0.1, 0.5)));
        assert!(SOURCE.contains("DescriptorTable(SRV(t1, flags=DESCRIPTORS_VOLATILE))"));
        assert!(TALLY_BYTES >= 4 * TALLY_WORDS as u64 && TALLY_BYTES % 16 == 0 && TALLY_AT + TALLY_BYTES <= 256);
        assert_eq!(tally_since([u32::MAX - 99, 0, 0], [100, 50, 20]), Some([0.25, 0.1]));
        assert_eq!(tally_since([7, 7, 7], [7, 7, 7]), None);
    }

    /// Every pass of ours compiles (fxc, no card needed): a pass that does not
    /// leaves the whole ray tracing off ambient light out at run time.
    #[test]
    fn every_pass_compiles() {
        for (part, entry) in [
            ("KEEP", s!("keep")),
            ("KEEP", s!("keep_near")),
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

/// Shiraz 3.3: the bounce light's own pass (`raise`, the shader as it ships) run on WARP, the
/// software card, over a made-up room: a floor 1.5 m below the eye meeting a wall 4 m ahead, the
/// surfaces' light (`nearby`) bright everywhere and the title's own light (`light`) at nothing.
/// The first long 3.2 log said 0% added on every line, and the user saw no effect in 3.1 and 3.2:
/// this says whether the shader adds light where floor meets wall, and whether its tally counts.
#[cfg(all(test, windows))]
mod warp_bounce {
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

    /// Shiraz 3.6: the bounce light's depth as a depth-stencil texture ([`run_full`]): its depth,
    /// and whether only its stencil plane was made readable, as a title's view of that plane needs.
    #[derive(Clone, Copy)]
    struct Ds {
        depth: f32,
        stencil_only: bool,
    }

    /// Whether the device takes enhanced barriers (the layer's own, `crate::barriers`).
    fn enhanced_barriers(d: &ID3D12Device) -> bool {
        let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
        // SAFETY: a plain query into a struct of its size.
        unsafe {
            d.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS12,
                std::ptr::from_mut(&mut o).cast(),
                std::mem::size_of_val(&o) as u32,
            )
        }
        .is_ok()
            && o.EnhancedBarriersSupported.as_bool()
    }

    /// Shiraz 3.6: a depth-stencil texture like the one the title gives its upscaler in play
    /// (R32G8X24, format 19, depth-stencil use, 0x2), cleared on `list` to `depth` and `stencil`;
    /// left in the depth-write state.
    fn depth_stencil(d: &ID3D12Device, list: &ID3D12GraphicsCommandList, depth: f32, stencil: u8) -> ID3D12Resource {
        let mut r: Option<ID3D12Resource> = None;
        // SAFETY: a depth-stencil texture and a view of it on a live device; the view's heap is
        // kept to the end of the list's recording, the clear copies its handle.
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
                    Format: DXGI_FORMAT_R32G8X24_TYPELESS,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_DEPTH_WRITE,
                None,
                &mut r,
            )
            .expect("depth-stencil texture");
            let r = r.expect("depth-stencil texture");
            let heap: ID3D12DescriptorHeap = d
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
                    NumDescriptors: 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                    NodeMask: 0,
                })
                .expect("depth view heap");
            let at = heap.GetCPUDescriptorHandleForHeapStart();
            d.CreateDepthStencilView(
                &r,
                Some(&D3D12_DEPTH_STENCIL_VIEW_DESC {
                    Format: DXGI_FORMAT_D32_FLOAT_S8X24_UINT,
                    ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                }),
                at,
            );
            list.ClearDepthStencilView(at, D3D12_CLEAR_FLAG_DEPTH | D3D12_CLEAR_FLAG_STENCIL, depth, stencil, None);
            r
        }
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

    /// The light `raise` leaves (unpacked, as luminance) and its tally, with the bounce light at
    /// `bounce`.
    fn run(d: &ID3D12Device, bounce: f32) -> (Vec<f32>, [u32; 3]) {
        run_with(d, bounce, &room_depth(), &room_depth())
    }

    /// Shiraz 3.5: [`run`] with the ambient light's depth (`t0`) and the bounce light's (`t1`)
    /// given apart.
    fn run_with(d: &ID3D12Device, bounce: f32, ambient_depth: &[f32], bounce_depth: &[f32]) -> (Vec<f32>, [u32; 3]) {
        let (lum, t) = run_full(d, bounce, ambient_depth, bounce_depth, None);
        (lum, [t[0], t[1], t[2]])
    }

    /// Shiraz 3.6: [`run_with`] with its whole tally, and with the bounce light's depth (`ds`) a
    /// depth-stencil texture in the format the title gives its upscaler in play (R32G8X24, 19)
    /// cleared to that depth and stencil 7, read through the view the bounce light makes of it
    /// (`crate::draw`'s `bounce_depth`: [`crate::draw::depth_plane_format`] and
    /// [`crate::descriptor::host::texture_2d_srv_desc`]) instead of `bounce_depth`.
    fn run_full(
        d: &ID3D12Device,
        bounce: f32,
        ambient_depth: &[f32],
        bounce_depth: &[f32],
        ds: Option<Ds>,
    ) -> (Vec<f32>, [u32; TALLY_WORDS]) {
        let code = crate::host::compile(&format!("#define RAISE\n{SOURCE}"), s!("raise"), s!("cs_5_1")).expect("raise compiles");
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
            let depth_b = match ds {
                Some(ds) => depth_stencil(d, &list, ds.depth, 7),
                None => texture(d, DXGI_FORMAT_R32_FLOAT, false),
            };
            let depth_b_from = if ds.is_some() { D3D12_RESOURCE_STATE_DEPTH_WRITE } else { D3D12_RESOURCE_STATE_COPY_DEST };
            let stencil_only = ds.is_some_and(|ds| ds.stencil_only);
            // Shiraz 3.6: as the title may leave it, the stencil plane alone made readable (for its
            // own view of it) and the depth plane still in depth write; then the bounce light's
            // own barriers (`crate::draw::depth_plane_bracket_for`) around its pass.
            let around_pass = if stencil_only {
                use crate::barriers::{LAYOUT_DEPTH_STENCIL_WRITE, LAYOUT_SHADER_RESOURCE, record_textures, resolve_subresource_layout};
                let stencil_plane = [0, 1, 0, 1, 1, 1];
                let [stencil_read, _] = crate::barriers::around(&depth_b, stencil_plane, LAYOUT_DEPTH_STENCIL_WRITE, crate::barriers::ACCESS_SHADER_RESOURCE);
                record_textures(&list, &[stencil_read]);
                let depth_plane = resolve_subresource_layout([1, 1, 2], LAYOUT_DEPTH_STENCIL_WRITE, [(stencil_plane, LAYOUT_SHADER_RESOURCE)], 0);
                assert_eq!(depth_plane, Some(LAYOUT_DEPTH_STENCIL_WRITE), "the stencil plane's barrier moved the depth plane");
                let bracket = crate::draw::depth_plane_bracket_for(&depth_b, LAYOUT_DEPTH_STENCIL_WRITE, false);
                let bracket = bracket.expect("a direct list").expect("the depth plane needs moving");
                assert!(crate::draw::depth_plane_bracket_for(&depth_b, LAYOUT_DEPTH_STENCIL_WRITE, true).is_err());
                assert!(matches!(crate::draw::depth_plane_bracket_for(&depth_b, LAYOUT_SHADER_RESOURCE, false), Ok(None)));
                Some(bracket)
            } else {
                None
            };
            let light = texture(d, DXGI_FORMAT_R32_UINT, true);
            let to_bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
            let depth_up = upload(d, &to_bytes(ambient_depth));
            let depth_b_up = upload(d, &to_bytes(bounce_depth));
            let light_up = upload(d, &vec![0u8; (W * H * 4) as usize]);
            // The probe estimate: 0.5 of light everywhere, with no direction; the room's mean too.
            let mut cells = vec![0f32; (CELL_BYTES / 4) as usize];
            let at = (CELLS * 4) as usize;
            cells[at..at + 4].copy_from_slice(&[0.5, 0.5, 0.5, 1.0]);
            let mut points = vec![0f32; (POINT_BYTES / 4) as usize];
            for p in points.chunks_mut(4) {
                p[3] = 0.5;
            }
            let nearby = vec![1.0f32; (NEAR_BYTES / 4) as usize];
            let bufs: Vec<(ID3D12Resource, ID3D12Resource)> = [to_bytes(&cells), to_bytes(&points), to_bytes(&nearby), vec![0u8; TALLY_BYTES as usize]]
                .iter()
                .map(|b| (buffer(d, D3D12_HEAP_TYPE_DEFAULT, b.len() as u64, true), upload(d, b)))
                .collect();
            for (to, from) in &bufs {
                list.CopyResource(to, from);
            }
            let [dst, src] = footprint(&depth, &depth_up, DXGI_FORMAT_R32_FLOAT);
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            if ds.is_none() {
                let [dst, src] = footprint(&depth_b, &depth_b_up, DXGI_FORMAT_R32_FLOAT);
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            }
            let [dst, src] = footprint(&light, &light_up, DXGI_FORMAT_R32_UINT);
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            let mut barriers = vec![
                transition(&depth, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                transition(&light, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            ];
            if !stencil_only {
                barriers.push(transition(&depth_b, depth_b_from, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE));
            }
            for (b, _) in &bufs {
                barriers.push(transition(b, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS));
            }
            list.ResourceBarrier(&barriers);

            let heap: ID3D12DescriptorHeap = d
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 3,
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
            let b_format = if ds.is_some() { crate::draw::depth_plane_format(19) } else { DXGI_FORMAT_R32_FLOAT };
            d.CreateShaderResourceView(
                &depth_b,
                Some(&crate::descriptor::host::texture_2d_srv_desc(b_format)),
                D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + 2 * step },
            );
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            let words = [
                1.0f32.to_bits(),
                0.0f32.to_bits(),
                0.0f32.to_bits(),
                0.6f32.to_bits(),
                0.1f32.to_bits(),
                0.45f32.to_bits(),
                W,
                H,
                0.1f32.to_bits(),
                2.5f32.to_bits(),
                1.5f32.to_bits(),
                3.0f32.to_bits(),
                0.5f32.to_bits(),
                0.033f32.to_bits(),
                0.0f32.to_bits(),
                bounce.to_bits(),
                BOUNCE_RADIUS.to_bits(),
            ];
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, gpu);
            list.SetComputeRootDescriptorTable(2, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + step as u64 });
            list.SetComputeRootDescriptorTable(7, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + 2 * step as u64 });
            for (i, (b, _)) in bufs.iter().enumerate() {
                list.SetComputeRootUnorderedAccessView(3 + i as u32, b.GetGPUVirtualAddress());
            }
            list.SetPipelineState(&pso);
            if let Some([to, _]) = around_pass {
                crate::barriers::record_textures(&list, &[to]);
            }
            list.Dispatch(W.div_ceil(8), H.div_ceil(8), 1);
            if let Some([_, back]) = around_pass {
                crate::barriers::record_textures(&list, &[back]);
            }

            let back = buffer(d, D3D12_HEAP_TYPE_READBACK, (W * H * 4) as u64 + 16, false);
            let tally_back = buffer(d, D3D12_HEAP_TYPE_READBACK, TALLY_BYTES, false);
            list.ResourceBarrier(&[
                transition(&light, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
                transition(&bufs[3].0, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
            ]);
            let [src, dst] = footprint(&light, &back, DXGI_FORMAT_R32_UINT);
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            list.CopyBufferRegion(&tally_back, 0, &bufs[3].0, 0, TALLY_BYTES);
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
            let words = std::slice::from_raw_parts(p.cast::<u32>(), (W * H) as usize);
            let unpack = |v: u32| {
                let s = 2f32.powi((v >> 27) as i32 - 24);
                let rgb = [(v & 511) as f32 * s, ((v >> 9) & 511) as f32 * s, ((v >> 18) & 511) as f32 * s];
                0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
            };
            let lum: Vec<f32> = words.iter().map(|&v| unpack(v)).collect();
            back.Unmap(0, None);
            tally_back.Map(0, None, Some(&mut p)).expect("map");
            let t = std::slice::from_raw_parts(p.cast::<u32>(), TALLY_WORDS);
            println!("bounce tally on WARP: {t:?} (looked, added, brighter, reached, samples, kept, depth dm)");
            let tally: [u32; TALLY_WORDS] = std::array::from_fn(|i| t[i]);
            tally_back.Unmap(0, None);
            (lum, tally)
        }
    }

    #[test]
    fn the_bounce_light_adds_light_where_the_floor_meets_the_wall_on_warp() {
        let Some(d) = device() else {
            eprintln!("no WARP device: skipped");
            return;
        };
        let (off, tally_off) = run(&d, 0.0);
        let (on, tally_on) = run(&d, 1.5);
        let brighter = off.iter().zip(&on).filter(|(a, b)| **b > **a * 1.05).count();
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        // The corner's rows: the floor's last rows before the wall, in the middle columns.
        let row_of_corner = (0..H as usize)
            .find(|&y| {
                let ndc_y = (y as f32 + 0.5) / H as f32 * 2.0 - 1.0;
                ndc_y > 0.0 && 1.5 / (ndc_y * 0.45) < 4.0
            })
            .unwrap_or(0);
        let at = |v: &[f32], y: usize| v[y * W as usize + W as usize / 2];
        println!(
            "bounce on WARP: mean light {:.4} off, {:.4} on; {brighter} of {} pixels 5% brighter; at the corner (row \
             {row_of_corner}) {:.4} off, {:.4} on; tally off {tally_off:?}, on {tally_on:?} (looked, added, brighter)",
            mean(&off),
            mean(&on),
            W * H,
            at(&off, row_of_corner),
            at(&on, row_of_corner)
        );
        assert_eq!(tally_off, [0, 0, 0], "the tally counts only with the bounce light on");
        assert!(tally_on[0] > 0, "the tally looked at no pixel: {tally_on:?}");
        assert!(brighter > 0, "the bounce light made no pixel brighter in a corner");
        assert!(tally_on[1] > 0, "the tally counted no added light though pixels got brighter: {tally_on:?}");
        the_ambient_light_keeps_its_depth_and_the_bounce_light_reads_its_own(&d);
    }

    /// Shiraz 3.5: the ambient light reads its own depth (`t0`) and comes out the same whatever
    /// the bounce light's (`t1`) holds; with the ambient light's depth empty, as the 3.4 logs read
    /// it in play, the bounce light still adds light in the corner from its own depth. Run from
    /// the test above, on its thread: WARP's device is one per process, and a third test using it
    /// beside the crate's others crashed the parallel run (it passes one test at a time).
    fn the_ambient_light_keeps_its_depth_and_the_bounce_light_reads_its_own(d: &ID3D12Device) {
        let d = d.clone();
        let empty = vec![0f32; (W * H) as usize];
        let room = room_depth();
        // Bounce off: the bounce depth changes nothing, bit for bit.
        let (a, _) = run_with(&d, 0.0, &empty, &room);
        let (b, _) = run_with(&d, 0.0, &empty, &empty);
        assert_eq!(a, b, "with the bounce light off its depth changed the ambient light");
        let (a, _) = run_with(&d, 0.0, &room, &empty);
        let (b, _) = run_with(&d, 0.0, &room, &room);
        assert_eq!(a, b, "with the bounce light off its depth changed the ambient light");
        // Bounce on with only its own depth real: it adds light where 3.4 added none.
        let (as_34, tally_34) = run_with(&d, 1.5, &empty, &empty);
        let (with_own, tally_own) = run_with(&d, 1.5, &empty, &room);
        let brighter = as_34.iter().zip(&with_own).filter(|(a, b)| **b > **a * 1.05).count();
        println!("bounce depth on WARP: tally as 3.4 {tally_34:?}, with its own depth {tally_own:?}; {brighter} pixels 5% brighter");
        assert_eq!(tally_34[1], 0, "with an empty depth the bounce light added light: {tally_34:?}");
        assert!(tally_own[1] > 0, "with its own depth the bounce light added nothing: {tally_own:?}");
        assert!(brighter > 0, "with its own depth the bounce light made no pixel brighter");
        // Shiraz 3.6: in play the title gives its upscaler the ambient light's own depth texture,
        // a depth-stencil one (R32G8X24), and the bounce light makes its own view of that
        // texture's depth plane. Through that view it reads the depth itself, not zeros.
        let (_, t) = run_full(&d, 1.5, &empty, &empty, Some(Ds { depth: 0.25, stencil_only: false }));
        println!("bounce depth on WARP from a depth-stencil texture's depth plane: {t:?}");
        assert!(t[0] > 0, "the bounce light looked at nothing: {t:?}");
        assert_eq!(t[9], 0, "the bounce light read zeros from the depth plane: {t:?}");
        assert_eq!(f32::from_bits(t[10]), 0.25, "the bounce light read another depth than the one written: {t:?}");
        // And the ambient light's depth stays its own: still all zeros here.
        assert_eq!(t[7], t[0], "the ambient light's depth changed: {t:?}");
        // The title made only the stencil plane readable (for a view of it); the depth plane is
        // still in depth write. The bounce light's own barriers make it readable for its pass and
        // put it back, and it still reads the depth.
        if enhanced_barriers(&d) {
            let (_, t) = run_full(&d, 1.5, &empty, &empty, Some(Ds { depth: 0.25, stencil_only: true }));
            println!("bounce depth on WARP, the depth plane left in depth write: {t:?}");
            assert!(t[0] > 0, "the bounce light looked at nothing: {t:?}");
            assert_eq!(t[9], 0, "the bounce light read zeros from the depth plane: {t:?}");
            assert_eq!(f32::from_bits(t[10]), 0.25, "the bounce light read another depth than the one written: {t:?}");
        } else {
            eprintln!("WARP takes no enhanced barriers here: the depth plane left in depth write not run");
        }
    }
}
