//! Video memory residency priorities (`ID3D12Device1::SetResidencyPriority`).
//! Ported from the jaxe fork of this layer (GPL-3.0-or-later), its
//! `residency` module; Shiraz 1.9.7 takes it unchanged from vodka-rdna
//! (VGLALALA/vodka-rdna bdfbcd7a9, GPL-3.0), without that commit's AMD-only
//! `copyheaps` (so no heap here is made by it). Not to be confused with [`crate::residency`], which
//! pages read-only textures in asynchronously (`EnqueueMakeResident`); this
//! module only says which memory the system should evict first.
//!
//! By the system's own defaults (Microsoft's "Residency" page, "Default
//! priority algorithm") a heap or committed resource made with flags that
//! say it is a render target, a depth buffer or written by shaders starts at
//! `D3D12_RESIDENCY_PRIORITY_HIGH` (plus its size in 10 MB units), and every
//! other at `D3D12_RESIDENCY_PRIORITY_NORMAL`. A heap that may hold anything
//! (`D3D12_HEAP_FLAG_NONE`) says no such thing, and a placed resource has no
//! priority of its own. So when the card's memory runs short (8 to 16 GB
//! cards), the system's video memory manager treats the layer's card heaps
//! of buffers like cold streamed textures or upload memory, and may page
//! them out to the PC's memory, which every later frame pays for. The tiers
//! below, all in D3D12's guaranteed range (`LOW` to `HIGH`; `MAXIMUM` is not
//! guaranteed everywhere):
//!
//! - [`Priority::Critical`] (`HIGH`): committed render targets, depth
//!   textures and their twins, the sharpening and frame generation surfaces,
//!   and the card heaps of placed buffers (`crate::heaps`).
//! - [`Priority::Elevated`] (between `NORMAL` and `HIGH`): textures and
//!   buffers shaders write, buffers in the card's memory the CPU maps, and
//!   the heaps of buffers placed for shaders to write (vodka-rdna's `copyheaps`,
//!   `Host::uav_buffer_in_heap`).
//! - default `NORMAL`, untouched: read-only and streamed textures, so the
//!   system trims cold textures before hot targets.
//! - [`Priority::Low`] (`LOW`): upload, read-back and shared system memory.
//!
//! The alias pool's heaps (`crate::poolheap`) keep their own setting
//! (`LARP_RESIDENCY_ALIAS_POOL`, every heap at `HIGH`);
//! [`for_alias_heap_flags`] is jaxe's finer split, kept for reference.
//!
//! The priorities only matter when the system must evict: on a card with
//! room nothing changes but one call at each heap's or resource's making.
//! A placed resource has no priority of its own; its heap's counts. (jaxe
//! #9: runs on a 16 GB and an 8 GB card at or over the budget fell from
//! about 25 to 5 and from 20 to 10 frames a second and stayed there; that
//! the system moved the targets is inferred, not measured.)
//! On by default; `LARP_RESIDENCY_PRIORITY=0` (or off/false/no) turns it off.
//!
//! `LARP_RESIDENCY_TUNE=1` (default ON) raises the Elevated tier closer to
//! HIGH so that UAV textures/buffers and heaps of buffers shaders write are
//! harder for the driver to evict under VRAM pressure. Whether that reduces
//! frame spikes from re-uploads is a benchmark question, not an invariant.
//!
//! Shiraz 3.3, from Darner (TrustNo1/Darner, GPL-3.0; 5cc16033, 67f13888 and f53993eb of
//! 2026-12-22/23, by trustno1-coder, and the small copies' heaps of f0a800f8): the tiers above
//! put committed resources made as render targets, depth buffers or for unordered access at
//! `HIGH` flat or at the Elevated value, while Windows by itself gives those `HIGH` plus their
//! size: so the calls could only rank them lower, and on a full card they could leave it before
//! colder memory. [`set_resource`] now leaves any resource with one of those flags alone (but for
//! [`Priority::Low`]); the committed twins, written textures and written buffers are no longer
//! set. A heap says nothing of what lies in it, so heaps are still set, and a
//! [`Priority::Critical`] heap counts its size as Windows does (`HIGH` plus its size in 10 MB
//! steps), or it would rank under every target over 10 MB. The heap of the title's graphics
//! memory (`Host::uav_buffer_in_heap` and its mapped form), which draws read all through a frame,
//! is Critical (it was Elevated), and the heaps of small copies of memory the card owns
//! (`crate::ownedslab`) are [`Priority::Last`], over every target. Not measured in Darner either.
//!
//! This module has no frame-based LRU or eviction pass. The driver owns
//! eviction; this code only assigns priorities when a resource or heap is
//! made. Its counters therefore describe priority assignments, not actual
//! evictions or resident bytes (which `crate::cardmem` already accounts for).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Foundation::{E_NOINTERFACE, E_NOTIMPL};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESIDENCY_PRIORITY, D3D12_RESIDENCY_PRIORITY_HIGH, D3D12_RESIDENCY_PRIORITY_LOW, D3D12_RESIDENCY_PRIORITY_NORMAL,
    ID3D12Device, ID3D12Device1, ID3D12Heap, ID3D12Pageable, ID3D12Resource,
};
use windows::core::Interface;

/// Default Elevated: halfway between `D3D12_RESIDENCY_PRIORITY_NORMAL`
/// (`0x7800_0000`) and `D3D12_RESIDENCY_PRIORITY_HIGH` (`0xA001_0000`).
const PRIORITY_ELEVATED_DEFAULT: D3D12_RESIDENCY_PRIORITY =
    D3D12_RESIDENCY_PRIORITY(0x9000_0000_u32 as i32);

/// Tuned Elevated (`LARP_RESIDENCY_TUNE=1`, default ON): closer to HIGH so
/// the driver evicts UAV textures/buffers and heaps of buffers shaders write
/// less readily under VRAM pressure.
const PRIORITY_ELEVATED_TUNED: D3D12_RESIDENCY_PRIORITY =
    D3D12_RESIDENCY_PRIORITY(0x9800_0000_u32 as i32);

/// A residency tier for a committed resource or a heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Priority {
    /// Shiraz 3.3 (Darner 67f13888): `HIGH` plus the most Windows adds for size, over every
    /// target: the heaps of small copies of memory the card owns.
    Last,
    Critical,
    Elevated,
    /// Shiraz 4.1: as Windows ranks what is only read (`crate::resting`).
    Normal,
    Low,
}

/// Whether the tuning is active (`LARP_RESIDENCY_TUNE`, on unless 0).
fn tune_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = flag_on(std::env::var("LARP_RESIDENCY_TUNE").ok().as_deref());
        tracing::info!(
            on,
            "residency priority: elevated tier tuning (LARP_RESIDENCY_TUNE)"
        );
        on
    })
}

impl Priority {
    fn raw(self) -> D3D12_RESIDENCY_PRIORITY {
        match self {
            Self::Last => D3D12_RESIDENCY_PRIORITY(D3D12_RESIDENCY_PRIORITY_HIGH.0 | 0xFFFF),
            Self::Critical => D3D12_RESIDENCY_PRIORITY_HIGH,
            Self::Elevated => {
                if tune_enabled() {
                    PRIORITY_ELEVATED_TUNED
                } else {
                    PRIORITY_ELEVATED_DEFAULT
                }
            }
            Self::Normal => D3D12_RESIDENCY_PRIORITY_NORMAL,
            Self::Low => D3D12_RESIDENCY_PRIORITY_LOW,
        }
    }

    /// Shiraz 3.3 (Darner 67f13888): [`raw`](Self::raw) of a heap of `bytes`:
    /// [`Priority::Critical`] with the size in 10 MB steps in the low 16 bits, as Windows' own
    /// default has it.
    fn raw_of_heap(self, bytes: u64) -> D3D12_RESIDENCY_PRIORITY {
        let raw = self.raw();
        match self {
            Self::Critical => {
                let steps = bytes / 10_000_000;
                D3D12_RESIDENCY_PRIORITY(raw.0 | if steps > 0xFFFF { 0xFFFF } else { steps as i32 })
            }
            _ => raw,
        }
    }
}

/// Shiraz 3.3 (Darner 67f13888): whether Windows gives a resource of `flags` its highest default
/// (module comment): made as a render target, a depth buffer or for unordered access.
fn windows_high(flags: u32) -> bool {
    const ALLOW_RENDER_TARGET: u32 = 0x1;
    const ALLOW_DEPTH_STENCIL: u32 = 0x2;
    const ALLOW_UNORDERED_ACCESS: u32 = 0x4;
    flags & (ALLOW_RENDER_TARGET | ALLOW_DEPTH_STENCIL | ALLOW_UNORDERED_ACCESS) != 0
}

/// Cleared once the runtime says it has no `ID3D12Device1` or no
/// `SetResidencyPriority`.
static SUPPORTED: AtomicBool = AtomicBool::new(true);

/// Counters: priority calls made (resources + heaps), and per-tier counts.
/// [0] = total set_resource calls, [1] = total set_heap calls,
/// [2] = Critical assignments, [3] = Elevated assignments, [4] = Low assignments.
static RESIDENCY_COUNTERS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// Read the residency counters (for diagnostics / memory line).
#[allow(dead_code)]
pub(crate) fn counters() -> [u64; 5] {
    std::array::from_fn(|i| RESIDENCY_COUNTERS[i].load(Ordering::Relaxed))
}

fn flag_on(value: Option<&str>) -> bool {
    value.map(str::trim).is_none_or(|v| {
        v != "0"
            && !v.eq_ignore_ascii_case("off")
            && !v.eq_ignore_ascii_case("false")
            && !v.eq_ignore_ascii_case("no")
    })
}

/// Whether the priorities are set (`LARP_RESIDENCY_PRIORITY`, on unless 0).
fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = flag_on(std::env::var("LARP_RESIDENCY_PRIORITY").ok().as_deref());
        tracing::info!(
            on,
            "residency priority: card memory priorities by kind (LARP_RESIDENCY_PRIORITY)"
        );
        on
    })
}

/// Shiraz 3.4: whether 3.3's ranks are used (Darner 5cc16033, 67f13888, f53993eb, f0a800f8):
/// written resources left at Windows' own, heaps counting their size, the title's graphics
/// memory heaps Critical, the small copies' heaps last. Only with `SHIRAZ_DARNER_RANKS=1`;
/// otherwise 3.2's, as every Shiraz before 3.3. Both long 3.3 logs fell to 3 fps for minutes
/// with no more memory moved off the card than 3.2 logs that never went under 7 (inferred to be
/// these ranks, not proven), so 3.4 goes back to 3.2's and keeps this to compare.
pub(crate) fn darner_ranks() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("SHIRAZ_DARNER_RANKS").is_ok_and(|v| v.trim() == "1");
        tracing::info!(
            on,
            "residency priority: 3.3's ranks for written memory (SHIRAZ_DARNER_RANKS=1; off: 3.2's)"
        );
        on
    })
}

/// Shiraz 3.4: the tier of the heaps of the title's graphics memory (`Host::uav_buffer_in_heap`):
/// 3.2's Elevated, or 3.3's Critical with `SHIRAZ_DARNER_RANKS=1`.
///
/// Shiraz 3.6, from Vodka Continued d4c75ba (ClemEsBot1, GPL-3.0; after Darner pull request
/// 1180 by Baphomet, GPL-3.0-or-later): the card's copy of the title's graphics heap (the fed
/// heap, `crate::shadow::Shadow::fed_copy`, the only user of these heaps) is at `HIGH`, flat,
/// with none of 3.3's size steps, so it still ranks under every render target over 10 MB. At
/// Elevated (`0x9800_0000`) Windows most likely counts it with normal memory, which on the GTX 1650 had 1.2
/// to 1.8 GB moved to the PC's memory late in the long 3.4 log; Vodka Continued measured 47
/// instead of 61 fps on an RTX 4070 SUPER with that heap moved off. Only this rank is taken, not
/// the rest of 3.3's. `SHIRAZ_FED_HEAP_HIGH=0` keeps 3.5's Elevated.
pub(crate) fn graphics_memory_heap() -> Priority {
    if darner_ranks() || fed_heap_high() { Priority::Critical } else { Priority::Elevated }
}

fn fed_heap_high() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| fed_heap_high_wanted(std::env::var("SHIRAZ_FED_HEAP_HIGH").ok().as_deref()))
}

fn fed_heap_high_wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Shiraz 3.6: says once what the fed heap was made with, so a log's card memory line
/// (`crate::demoted::line`) can be read against it: at `HIGH` the heap counts in the "high and
/// up" figure there, so that figure staying under its size means most of it stayed on the card.
/// Windows tells a process nothing about one heap's place, so this is the closest a log can say.
pub(crate) fn note_graphics_memory_heap(bytes: u64) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let tier = graphics_memory_heap();
        tracing::info!(
            mb = bytes >> 20,
            tier = ?tier,
            "residency priority: the fed graphics heap ({} MB) is at {} (SHIRAZ_FED_HEAP_HIGH=0: 3.5's Elevated, likely \
             counted with normal memory); the card memory line's \"high and up\" moved figure staying under {} MB \
             means most of it stayed on the card",
            bytes >> 20,
            if tier == Priority::Critical { "HIGH, counted with render targets" } else { "Elevated" },
            bytes >> 20
        );
    });
}

/// The tier of a committed texture by its `D3D12_RESOURCE_FLAGS`, `None` to
/// leave a read-only or streamed texture at the default.
pub(crate) fn for_texture_flags(flags: u32) -> Option<Priority> {
    const ALLOW_RENDER_TARGET: u32 = 0x1;
    const ALLOW_DEPTH_STENCIL: u32 = 0x2;
    const ALLOW_UNORDERED_ACCESS: u32 = 0x4;
    if flags & (ALLOW_RENDER_TARGET | ALLOW_DEPTH_STENCIL) != 0 {
        Some(Priority::Critical)
    } else if flags & ALLOW_UNORDERED_ACCESS != 0 {
        Some(Priority::Elevated)
    } else {
        None
    }
}

/// The tier of a heap of the alias pool's host copies (`crate::poolheap`)
/// by the `D3D12_HEAP_FLAGS` it was made with: its heap of targets, or its
/// one heap (which holds the targets too), is critical; its heaps of other
/// textures and of buffers hold what its passes write.
///
/// Not used here yet: `crate::poolheap` keeps every heap of the pool at
/// `HIGH` (`LARP_RESIDENCY_ALIAS_POOL`), which this split would lower for
/// the heaps of other textures and of buffers on a resource heap tier 1 host.
#[allow(dead_code)]
pub(crate) fn for_alias_heap_flags(flags: u32) -> Priority {
    // `D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES`: in both `ALLOW_ONLY_BUFFERS`
    // and `ALLOW_ONLY_NON_RT_DS_TEXTURES`, in neither `ALLOW_ONLY_RT_DS_TEXTURES`
    // nor `NONE`.
    const DENY_RT_DS_TEXTURES: u32 = 0x40;
    if flags & DENY_RT_DS_TEXTURES != 0 {
        Priority::Elevated
    } else {
        Priority::Critical
    }
}

/// The raw value of `priority` for a heap made by another's code (D3D12
/// Memory Allocator's pools, `crate::texheap`), which sets it itself; 0
/// (no priority set) when the priorities are off or not supported.
///
/// Not used here yet: this layer's D3D12 Memory Allocator shim
/// (`d3d12ma/shim.cpp`) takes no priority for its pools.
#[allow(dead_code)]
pub(crate) fn raw_for_heaps(priority: Priority) -> i32 {
    if enabled() && SUPPORTED.load(Ordering::Relaxed) {
        priority.raw().0
    } else {
        0
    }
}

fn count(priority: Priority) {
    let tier = match priority {
        Priority::Last | Priority::Critical => 2,
        Priority::Elevated => 3,
        Priority::Normal | Priority::Low => 4,
    };
    RESIDENCY_COUNTERS[tier].fetch_add(1, Ordering::Relaxed);
}

/// Sets the priority of a committed resource (never a placed one: set its
/// heap's, [`set_heap`]), unless Windows' own is at least as high ([`windows_high`]).
pub(crate) fn set_resource(device: &ID3D12Device, resource: &ID3D12Resource, priority: Priority) {
    if !enabled() || !SUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: a live resource.
    if darner_ranks() && priority != Priority::Low && windows_high(unsafe { resource.GetDesc() }.Flags.0 as u32) {
        return;
    }
    RESIDENCY_COUNTERS[0].fetch_add(1, Ordering::Relaxed);
    count(priority);
    if let Ok(pageable) = resource.cast::<ID3D12Pageable>() {
        set_pageable(device, &pageable, priority, priority.raw());
    }
}

/// Sets the priority of a heap, for every resource placed in it.
pub(crate) fn set_heap(device: &ID3D12Device, heap: &ID3D12Heap, priority: Priority) {
    if !enabled() || !SUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    RESIDENCY_COUNTERS[1].fetch_add(1, Ordering::Relaxed);
    count(priority);
    if let Ok(pageable) = heap.cast::<ID3D12Pageable>() {
        // SAFETY: a live heap.
        let bytes = unsafe { heap.GetDesc() }.SizeInBytes;
        let raw = if darner_ranks() { priority.raw_of_heap(bytes) } else { priority.raw() };
        set_pageable(device, &pageable, priority, raw);
    }
}

fn set_pageable(device: &ID3D12Device, pageable: &ID3D12Pageable, priority: Priority, raw: D3D12_RESIDENCY_PRIORITY) {
    let Ok(device1) = device.cast::<ID3D12Device1>() else {
        if SUPPORTED.swap(false, Ordering::Relaxed) {
            tracing::info!("residency priority: no ID3D12Device1; the default priorities stay");
        }
        return;
    };
    let objects = [Some(pageable.clone())];
    let priorities = [raw];
    // SAFETY: one live object and one priority, as the counts say.
    match unsafe { device1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) } {
        Ok(()) => {}
        Err(e) if e.code() == E_NOTIMPL || e.code() == E_NOINTERFACE => {
            if SUPPORTED.swap(false, Ordering::Relaxed) {
                tracing::info!(error = %e, "residency priority: SetResidencyPriority not supported; the default priorities stay");
            }
        }
        Err(e) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Ordering::Relaxed) {
                tracing::debug!(error = %e, ?priority, "residency priority: SetResidencyPriority failed (said once)");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Priority, flag_on, for_texture_flags, windows_high};
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESIDENCY_PRIORITY_MAXIMUM, D3D12_RESIDENCY_PRIORITY_MINIMUM,
        D3D12_RESIDENCY_PRIORITY_NORMAL,
    };

    #[test]
    fn on_unless_turned_off() {
        assert!(flag_on(None));
        assert!(flag_on(Some("1")));
        assert!(flag_on(Some("")));
        for off in ["0", "off", "OFF", "false", "no", " 0 ", "off\r\n"] {
            assert!(!flag_on(Some(off)), "{off:?}");
        }
    }

    #[test]
    fn tiers_in_order_within_the_guaranteed_range() {
        let [min, low, normal, elevated, critical, max] = [
            D3D12_RESIDENCY_PRIORITY_MINIMUM,
            Priority::Low.raw(),
            D3D12_RESIDENCY_PRIORITY_NORMAL,
            Priority::Elevated.raw(),
            Priority::Critical.raw(),
            D3D12_RESIDENCY_PRIORITY_MAXIMUM,
        ]
        .map(|p| p.0 as u32);
        assert!(
            min < low && low < normal && normal < elevated && elevated < critical && critical < max
        );
    }

    #[test]
    fn alias_heap_tiers() {
        use super::for_alias_heap_flags;
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
            D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_NONE,
        };
        // The heap of targets, and the one heap that holds every kind.
        assert_eq!(
            for_alias_heap_flags(D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES.0 as u32),
            Priority::Critical
        );
        assert_eq!(
            for_alias_heap_flags(D3D12_HEAP_FLAG_NONE.0 as u32),
            Priority::Critical
        );
        assert_eq!(
            for_alias_heap_flags(D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES.0 as u32),
            Priority::Elevated
        );
        assert_eq!(
            for_alias_heap_flags(D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS.0 as u32),
            Priority::Elevated
        );
    }

    /// Shiraz 3.3 (Darner 67f13888's tests).
    #[test]
    fn heaps_count_their_size_and_targets_are_left_alone() {
        let critical = Priority::Critical.raw().0 as u32;
        let elevated = Priority::Elevated.raw().0 as u32;
        let max = D3D12_RESIDENCY_PRIORITY_MAXIMUM.0 as u32;
        let heap = |p: Priority, bytes| p.raw_of_heap(bytes).0 as u32;
        assert_eq!(heap(Priority::Critical, 128 << 20), critical + 13);
        assert_eq!(heap(Priority::Critical, u64::MAX), critical + 0xFFFF);
        assert_eq!(heap(Priority::Elevated, 128 << 20), elevated);
        assert_eq!(heap(Priority::Last, 16 << 20), critical + 0xFFFF);
        assert!(heap(Priority::Last, 0) < max);
        for flags in [1, 2, 4, 5, 6, 0x24] {
            assert!(windows_high(flags), "{flags:#x}");
        }
        for flags in [0, 8, 0x20] {
            assert!(!windows_high(flags), "{flags:#x}");
        }
    }

    #[test]
    fn texture_tiers() {
        assert_eq!(for_texture_flags(0), None);
        assert_eq!(for_texture_flags(0x8), None);
        assert_eq!(for_texture_flags(0x1), Some(Priority::Critical));
        assert_eq!(for_texture_flags(0x2 | 0x4), Some(Priority::Critical));
        assert_eq!(for_texture_flags(0x4), Some(Priority::Elevated));
    }
}

#[cfg(test)]
#[test]
fn the_fed_heap_is_high_unless_told_otherwise() {
    assert!(fed_heap_high_wanted(None));
    assert!(fed_heap_high_wanted(Some("1")));
    assert!(!fed_heap_high_wanted(Some("0")));
    assert!(!fed_heap_high_wanted(Some(" Off ")));
}
