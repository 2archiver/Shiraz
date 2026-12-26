//! Shiraz 3.6: the memory XeSS and XeSS frame generation take for a frame's own work, in heaps
//! Shiraz makes and hands them (`pTempBufferHeap` and `pTempTextureHeap` of their init
//! parameters, both optional: left empty, each library makes its own), one step above the normal
//! residency priority.
//!
//! Left to themselves both libraries make those heaps with nothing to raise them: by Windows'
//! default rules a heap starts at the normal priority, with the game's streamed textures. In the
//! long 3.5 logs frame times at like draw counts grew with the normal priority memory Windows had
//! moved off the card beyond the streamed textures (none of it: 63 to 79 ms a frame; about 700
//! MB: 120 to 134 ms in the second log), and Darner Native and VODKA 0.9.1, with frame generation
//! off, slowed far less over a session on the same PC. That the libraries' own memory is the
//! memory that matters is inferred, not shown: the logs can't say which allocations Windows moved.
//!
//! One step above normal (`0x7801_0000`) and not high: Windows moves the lowest priority first,
//! so these heaps go after the streamed textures and before anything at the elevated or high
//! priority. Raising them can't make Windows move high priority memory sooner; at worst more
//! streamed textures wait in the PC's memory, and in the second 3.5 log frames held with about 1
//! GB of them there. Still, as 3.3's fall to 3 fps is suspected to come from ranking too much
//! memory high, every heap made here goes back to the normal priority by itself, for the rest of
//! the run and with one log line, once Windows moves more than [`FALL_BACK_HIGH_MB`] of the high
//! and higher priorities off the card (the long 3.5 logs moved at most 173 MB of it), or frames
//! take [`FALL_BACK_FRAME_MS`] or more in play for [`FALL_BACK_CHECKS`] checks in a row. None is
//! made when a library's two heaps together pass an eighth of the card's budget.
//!
//! The libraries' rules: both heaps of `D3D12_HEAP_TYPE_DEFAULT`, never read by the processor, at
//! offset 0, at least the sizes the library gives (`xessGetProperties` for the output size,
//! `xefgSwapChainGetProperties`), alive as long as the context. XeSS gets a new context for every
//! new size or mode the title asks for, so its heaps live and go with that context; frame
//! generation's swap chain lives for the run, and F10 only turns its generation on and off. Where
//! a heap can't be made, or a library refuses the ones given, it is initialised again without
//! them and makes its own, as in 3.5. Off unless `SHIRAZ_UPSCALER_HEAPS=1`: both make their own, as in 3.5.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

/// One step above `D3D12_RESIDENCY_PRIORITY_NORMAL` (`0x7800_0000`).
const ABOVE_NORMAL: D3D12_RESIDENCY_PRIORITY = D3D12_RESIDENCY_PRIORITY(0x7801_0000);

/// High and higher priority memory moved off the card past which the heaps go back to normal.
const FALL_BACK_HIGH_MB: u64 = 400;
/// Frame times in play past which, [`FALL_BACK_CHECKS`] checks in a row, they go back. The long
/// 3.5 logs had at most about 190 ms a frame; 3.3's fall was about 300.
const FALL_BACK_FRAME_MS: u64 = 250;
const FALL_BACK_CHECKS: u32 = 2;
/// Draws a frame that count as play for the frame time check.
const IN_PLAY_DRAWS: u64 = 500;

/// The heaps made and raised, with their bytes.
static RAISED: Mutex<Vec<(ID3D12Heap, u64)>> = Mutex::new(Vec::new());
static RAISED_BYTES: AtomicU64 = AtomicU64::new(0);
static FELL_BACK: AtomicBool = AtomicBool::new(false);
static SLOW_CHECKS: AtomicU32 = AtomicU32::new(0);
/// The frame line's last ms a frame (upper half) and draws a frame (lower half).
static LAST_FRAME: AtomicU64 = AtomicU64::new(0);

/// `SHIRAZ_UPSCALER_HEAPS=1` turns it on.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        // (Off unless asked for: in 3.6 this renderer is only the fall-back, and the raised heaps can go past a 4 GB card's budget.)
        let on = std::env::var("SHIRAZ_UPSCALER_HEAPS").is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true" | "yes"));
        tracing::info!(
            on,
            "XeSS and XeSS frame generation: their memory for a frame's own work in heaps Shiraz makes, one step \
             above the normal residency priority (Shiraz 3.6; off unless SHIRAZ_UPSCALER_HEAPS=1)"
        );
        on
    })
}

/// The two heaps handed to a library, where they were made; empty, the library makes its own.
#[derive(Default)]
pub(crate) struct Heaps {
    buffers: Option<ID3D12Heap>,
    textures: Option<ID3D12Heap>,
}

impl Heaps {
    pub(crate) fn is_empty(&self) -> bool {
        self.buffers.is_none() && self.textures.is_none()
    }

    pub(crate) fn buffers_raw(&self) -> *mut std::ffi::c_void {
        self.buffers.as_ref().map_or(std::ptr::null_mut(), Interface::as_raw)
    }

    pub(crate) fn textures_raw(&self) -> *mut std::ffi::c_void {
        self.textures.as_ref().map_or(std::ptr::null_mut(), Interface::as_raw)
    }
}

/// Whether a library's two heaps of `bytes` together fit: an eighth of `budget`.
fn fits(bytes: u64, budget: u64) -> bool {
    bytes > 0 && budget > 0 && bytes <= budget / 8
}

/// Heaps of `buffer_bytes` and `texture_bytes` for `who`, as its properties ask, raised one step
/// above normal; empty where it's off, it fell back, the figures say nothing, the two pass the
/// limit or one can't be made.
pub(crate) fn make(device: &ID3D12Device, who: &'static str, buffer_bytes: u64, texture_bytes: u64) -> Heaps {
    if !on() || FELL_BACK.load(Relaxed) {
        return Heaps::default();
    }
    let budget = crate::cardmem::figures().map_or(0, |f| f.budget);
    let all = buffer_bytes.saturating_add(texture_bytes);
    if !fits(all, budget) {
        tracing::info!(
            who,
            mb = all >> 20,
            budget_mb = budget >> 20,
            "upscaler heaps: left to the library (it asks none, the card's budget isn't known, or they would pass an \
             eighth of it)"
        );
        return Heaps::default();
    }
    // Textures: every kind on a card of the second resource heap tier (the GTX 1650's), else those
    // no draw targets, the kind a compute library places.
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a structure of the size given.
    let tier2 = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    }
    .is_ok()
        && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0;
    let texture_flags = if tier2 { D3D12_HEAP_FLAG_NONE } else { D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES };
    let heap = |bytes: u64, flags: D3D12_HEAP_FLAGS| -> Option<ID3D12Heap> {
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: bytes.next_multiple_of(64 << 10),
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: 0,
            Flags: flags,
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: a plain creation on a live device.
        unsafe { device.CreateHeap(&desc, &mut heap) }.ok()?;
        heap
    };
    let buffers = if buffer_bytes > 0 { heap(buffer_bytes, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS) } else { None };
    let textures = if texture_bytes > 0 { heap(texture_bytes, texture_flags) } else { None };
    if (buffer_bytes > 0 && buffers.is_none()) || (texture_bytes > 0 && textures.is_none()) {
        tracing::warn!(who, "upscaler heaps: one could not be made; left to the library");
        return Heaps::default();
    }
    let mut raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
    for (h, bytes) in [(&buffers, buffer_bytes), (&textures, texture_bytes)] {
        let Some(h) = h else { continue };
        crate::hostmem::heap(crate::hostmem::Pool::FrameGen, h);
        set(device, h, ABOVE_NORMAL);
        raised.push((h.clone(), bytes));
        RAISED_BYTES.fetch_add(bytes, Relaxed);
    }
    tracing::info!(
        who,
        buffers_mb = buffer_bytes >> 20,
        textures_mb = texture_bytes >> 20,
        raised_mb = RAISED_BYTES.load(Relaxed) >> 20,
        "upscaler heaps: made for the library, one step above the normal priority"
    );
    Heaps { buffers, textures }
}

fn set(device: &ID3D12Device, heap: &ID3D12Heap, priority: D3D12_RESIDENCY_PRIORITY) {
    let (Ok(device1), Ok(pageable)) = (device.cast::<ID3D12Device1>(), heap.cast::<ID3D12Pageable>()) else { return };
    let objects = [Some(pageable)];
    let priorities = [priority];
    // SAFETY: one live object and one priority.
    let _ = unsafe { device1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
}

/// The library's context is gone, or it refused `heaps`: they leave the list and go with their
/// last reference.
pub(crate) fn gone(heaps: Heaps) {
    let mut raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
    for h in [&heaps.buffers, &heaps.textures].into_iter().flatten() {
        if let Some(at) = raised.iter().position(|(r, _)| r.as_raw() == h.as_raw()) {
            let (_, bytes) = raised.swap_remove(at);
            RAISED_BYTES.fetch_sub(bytes, Relaxed);
        }
    }
}

/// The frame line's figures (`crate::host`'s meter): ms a frame, draws a frame.
pub(crate) fn note_frame(ms: f64, draws: f64) {
    let ms = ms.clamp(0.0, f64::from(u32::MAX)) as u64;
    let draws = draws.clamp(0.0, f64::from(u32::MAX)) as u64;
    LAST_FRAME.store(ms << 32 | draws, Relaxed);
}

/// With the 30 s card memory line: Windows' high and higher priority memory moved off the card,
/// in MB, where known. Puts every raised heap back to normal, once ([`should_fall_back`]).
pub(crate) fn check(high_moved_mb: Option<u64>) {
    if FELL_BACK.load(Relaxed) || RAISED_BYTES.load(Relaxed) == 0 {
        return;
    }
    let frame = LAST_FRAME.load(Relaxed);
    let (ms, draws) = (frame >> 32, frame & u64::from(u32::MAX));
    let checks = if ms >= FALL_BACK_FRAME_MS && draws >= IN_PLAY_DRAWS {
        SLOW_CHECKS.fetch_add(1, Relaxed) + 1
    } else {
        SLOW_CHECKS.store(0, Relaxed);
        0
    };
    if !should_fall_back(high_moved_mb, checks) || FELL_BACK.swap(true, Relaxed) {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    let raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
    for (h, _) in raised.iter() {
        set(&host.device, h, D3D12_RESIDENCY_PRIORITY_NORMAL);
    }
    tracing::warn!(
        high_moved_mb,
        ms_a_frame = ms,
        heaps = raised.len(),
        mb = RAISED_BYTES.load(Relaxed) >> 20,
        "upscaler heaps: back to the normal priority for the rest of the run (Windows moved high priority memory off \
         the card, or frames stayed slow)"
    );
}

/// Whether the raised heaps go back to normal: too much high priority memory moved, or frames slow
/// for [`FALL_BACK_CHECKS`] checks in a row.
fn should_fall_back(high_moved_mb: Option<u64>, slow_checks: u32) -> bool {
    high_moved_mb.is_some_and(|mb| mb > FALL_BACK_HIGH_MB) || slow_checks >= FALL_BACK_CHECKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heaps_fit_an_eighth_of_the_budget_and_go_back_when_the_card_struggles() {
        let mb = 1u64 << 20;
        assert!(fits(300 * mb, 3344 * mb));
        assert!(!fits(500 * mb, 3344 * mb));
        assert!(!fits(0, 3344 * mb));
        assert!(!fits(100 * mb, 0));
        // The long 3.5 logs: at most 173 MB of high priority moved, frames at most about 190 ms.
        assert!(!should_fall_back(Some(173), 0));
        assert!(should_fall_back(Some(401), 0));
        assert!(!should_fall_back(None, 1));
        assert!(should_fall_back(None, 2));
        assert!(ABOVE_NORMAL.0 > D3D12_RESIDENCY_PRIORITY_NORMAL.0);
        assert!((ABOVE_NORMAL.0 as u32) < 0x9000_0000, "below the layer's elevated priority");
    }
}
