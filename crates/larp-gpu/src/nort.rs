//! Shiraz: defaults for a card below DXR tier 1.1.
//!
//! VODKA translates the title's ray walks into host ray queries, which need DXR tier 1.1. A card
//! without it (GTX 16 at tier 1.0; the GTX 1650, which has no DXR at all) gets no host
//! structures, and every program translated with host queries is dropped (`crate::rt`): its
//! outputs keep whatever memory they held. The title's lighting reads those outputs, so rooms go
//! dark, and glossy surfaces (eyes, phone glass, floors) pick up stale or sky-only reflections.
//!
//! Below tier 1.1 this turns on, unless each is already set:
//! - `LARP_SOFT_RT=1` and `LARP_SOFT_RT_MISS=1`: the walks stay as translated and every ray misses,
//!   so those programs run and write a miss instead of being dropped (`larp_shader::soft_rt`).
//! - `LARP_RDNA1_AMBIENT=0.85`: the ambient stand-in estimates the indirect light that ray-traced
//!   GI would have given, and caps missed reflections (`crate::ambient_rdna1`).
//! - `LARP_FG_MIN_FPS=25`: frame generation, when it is on, stands aside under 25 real frames a
//!   second (`crate::fg_guard`, from Veshiru). Cards this old are the ones that drop that low.
//!
//! With the experimental `SHIRAZ_CONSOLE_BVH=1` (`larp_shader::console_bvh`) the forced misses and
//! the ambient stand-in are left off, since rays then walk the console builder's real structures.
//!
//! Where no device can be made to ask, they are set too.
//!
//! `SHIRAZ_NO_RT_DEFAULTS=0` leaves all of them as the environment has them. The first three ideas
//! and their code come from AURA (`nogueiraaaabb/aura`) and Larp-Fall, GPL-3.0.

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS5, D3D12_FEATURE_D3D12_OPTIONS12, D3D12_FEATURE_DATA_D3D12_OPTIONS5,
    D3D12_FEATURE_DATA_D3D12_OPTIONS12, D3D12_RAYTRACING_TIER_1_1, D3D12CreateDevice, ID3D12Device,
};

/// The switches set below tier 1.1, with their values.
pub const DEFAULTS: [(&str, &str); 4] = [
    ("LARP_SOFT_RT", "1"),
    ("LARP_SOFT_RT_MISS", "1"),
    ("LARP_RDNA1_AMBIENT", "0.85"),
    ("LARP_FG_MIN_FPS", "25"),
];

/// The ray-tracing tier of the default adapter (the one `crate::host` makes its device on), as
/// D3D12 numbers it (10 is 1.0, 11 is 1.1); 0 without DXR. `None` when no device could be made.
fn default_adapter_tier() -> Option<i32> {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain D3D12 calls; the device is let go of before this returns.
    unsafe {
        // The adapter the host device is made on (Shiraz: the high-performance one).
        let device = match crate::host::preferred_device(D3D_FEATURE_LEVEL_12_0) {
            Some(device) => device,
            None => {
                D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
                device?
            }
        };
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let asked = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS5,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        );
        Some(if asked.is_ok() { options.RaytracingTier.0 } else { 0 })
    }
}

/// Makes a device on the default adapter at feature level 11.0 and lets it go: `Ok` with the
/// adapter's ray-tracing tier, or the error D3D12 gave. For `SHIRAZ_PROBE_D3D12=1` (CI checks
/// that the built program makes a device with no `D3D12\` folder beside it).
pub fn probe_device() -> Result<(i32, bool, String), String> {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain D3D12 calls; the device is let go of before this returns.
    unsafe {
        let device = match crate::host::preferred_device(D3D_FEATURE_LEVEL_11_0) {
            Some(device) => device,
            None => {
                D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device)
                    .map_err(|e| format!("{:#010X} {}", e.code().0, e.message()))?;
                device.ok_or("no device returned")?
            }
        };
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let asked = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS5,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        );
        let tier = if asked.is_ok() { options.RaytracingTier.0 } else { 0 };
        let mut twelve = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
        let enhanced = device
            .CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS12, (&raw mut twelve).cast(), size_of_val(&twelve) as u32)
            .is_ok()
            && twelve.EnhancedBarriersSupported.as_bool();
        let file = crate::host::runtime_file().unwrap_or_else(|| "none loaded".to_owned());
        Ok((tier, enhanced, file))
    }
}

/// Whether a value turns a switch off.
fn off(value: &std::ffi::OsStr) -> bool {
    value.to_str().is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Sets [`DEFAULTS`] that are not already set when the default adapter is below DXR tier 1.1.
/// Returns a line to log once logging is up (this runs before it, and before any thread that
/// reads the environment is started).
///
/// # Safety
/// Call before any other thread exists (it sets environment variables).
pub unsafe fn apply_defaults() -> Option<String> {
    // No device to ask: take the card as one without ray tracing. On a card
    // that has it this only costs ray-traced light; guessing the other way
    // drops every ray-traced program on a card that has none.
    let (tier, shown) = match default_adapter_tier() {
        Some(tier) => {
            crate::bench::note_tier(tier);
            (tier, format!("{}.{}", tier / 10, tier % 10))
        }
        None => (0, "unknown (no D3D12 device to ask)".to_owned()),
    };
    // Shiraz Benchmark mode needs hardware ray tracing (Activity.wtf's G2).
    let bench = if !crate::bench::on() {
        ""
    } else if tier >= D3D12_RAYTRACING_TIER_1_1.0 {
        "; Benchmark mode: hardware ray tracing on (G2)"
    } else {
        "; Benchmark mode: this card has no DXR 1.1 ray tracing, so G2 is N/A-CARD on it, which is not a pass"
    };
    if std::env::var_os("SHIRAZ_NO_RT_DEFAULTS").is_some_and(|v| off(&v)) {
        return Some(format!("Shiraz no-RT defaults: off (SHIRAZ_NO_RT_DEFAULTS=0){bench}"));
    }
    // Shiraz 1.7.1: the launcher's Hardware ray tracing setting, off on a card that has it
    // (`SHIRAZ_FORCE_NO_RT=1`): the no-RT path below runs as on a card without it. Benchmark
    // mode keeps hardware ray tracing.
    let forced = !crate::bench::on()
        && std::env::var_os("SHIRAZ_FORCE_NO_RT").is_some_and(|v| {
            v.to_str().is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
        });
    if tier >= D3D12_RAYTRACING_TIER_1_1.0 && !forced {
        return Some(format!("Shiraz no-RT defaults: not needed, the card's ray-tracing tier is {shown}{bench}"));
    }
    // Experimental `SHIRAZ_CONSOLE_BVH=1`: rays walk real structures, so no forced misses and no
    // ambient stand-in for the light they now give (`larp_shader::console_bvh`).
    let console_bvh = std::env::var_os("SHIRAZ_CONSOLE_BVH").is_some_and(|v| {
        v.to_str().is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    });
    let mut set = Vec::new();
    for (key, value) in DEFAULTS {
        if console_bvh && matches!(key, "LARP_SOFT_RT_MISS" | "LARP_RDNA1_AMBIENT") {
            continue;
        }
        if std::env::var_os(key).is_none() {
            // SAFETY: the caller's: no other thread exists yet.
            unsafe { std::env::set_var(key, value) };
            set.push(format!("{key}={value}"));
        }
    }
    Some(format!(
        "Shiraz no-RT defaults: the card's ray-tracing tier is {shown}{}; set {} (already set ones kept){bench}",
        if forced { ", hardware ray tracing turned off in the launcher" } else { " (below 1.1)" },
        if set.is_empty() { "nothing".to_owned() } else { set.join(" ") }
    ))
}

/// Shiraz 3.6, for `apps/larp`'s `ray_scene` (after Coroq 1.5.1's `title_structures_unused`,
/// GPL-3.0-or-later): whether nothing reads the title's ray-tracing scene in this run. True only
/// once the host device is made and it has no inline ray queries (below DXR tier 1.1, so no host
/// structures are built: `crate::bvh`'s calls make nothing), every ray of a translated walk
/// misses (`LARP_SOFT_RT_MISS`, set by [`crate::nort`] below tier 1.1) and the experimental
/// `SHIRAZ_CONSOLE_BVH` (rays over the console builder's structures) is off. Shiraz's own light
/// without rays (`crate::ambient_rdna1`, the bounce light) reads depth and the frame's targets,
/// never a structure. False until the host is made, so the title works as before then.
pub fn title_structures_unused() -> bool {
    static UNUSED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if let Some(&unused) = UNUSED.get() {
        return unused;
    }
    let Some(host) = crate::host::made_host() else {
        return false;
    };
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    // SAFETY: a plain query of the live device into a struct of its size.
    let asked = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS5,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        )
    };
    let tier = if asked.is_ok() { options.RaytracingTier.0 } else { 0 };
    *UNUSED.get_or_init(|| structures_unused(tier, larp_shader::soft_rt_miss(), larp_shader::console_bvh()))
}

fn structures_unused(tier: i32, every_ray_misses: bool, console_bvh: bool) -> bool {
    tier < D3D12_RAYTRACING_TIER_1_1.0 && every_ray_misses && !console_bvh
}

#[cfg(test)]
#[test]
fn the_scene_is_unused_only_without_queries_and_with_every_ray_a_miss() {
    assert!(structures_unused(0, true, false));
    assert!(structures_unused(10, true, false));
    assert!(!structures_unused(11, true, false));
    assert!(!structures_unused(0, false, false));
    assert!(!structures_unused(0, true, true));
}
