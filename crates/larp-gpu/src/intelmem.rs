//! Shiraz 3.9: the card memory Intel's runtimes work in (XeSS's upscaler, [`crate::xess`], and its
//! frame generation, [`crate::xefg`]) is made here and handed to them, as `xess_d3d12.h` and
//! `xefg_swapchain_d3d12.h` allow (`pTempBufferHeap`, `pTempTextureHeap`).
//!
//! What they make by themselves has Windows' own rank, that of a texture nobody has looked at for a
//! while. In the first 3.8 log (GTX 1650, 4 GB) the upscaler's mode changed in play: the picture
//! pool was made a second time beside the old one, Windows brought the process down to its budget,
//! and from then on about 430 MB of that rank which is none of Shiraz's lay in the PC's memory
//! (`gpucounters`: 1,097 MB of normal rank moved off the card, 668 MB of it known to Shiraz), as
//! much as the two runtimes hold (214 and 127 to 182 MB). They read and write it in every frame:
//! 29 ms on the card became 64 and stayed so, with half the draws. (That it was theirs is inferred
//! from the sums.) Heaps of Shiraz's rank with the render targets instead.
//!
//! Second, memory of ours can be used again. In the same log a new upscaler context took 1.98 s of
//! the 5.5 s the change stood still, its programs being built already (5 ms): it asked a full card
//! for memory. The old context's, let go of once the card is through with it, now waits a while for
//! the next one ([`give_back`]), first in line to be moved off the card as long.
//!
//! `SHIRAZ_XESS_OWN_MEMORY=0`: the runtimes make their own again.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::residency_priority::{Priority, set_heap};

/// What a heap is made up to.
const STEP: u64 = 64 << 10;
/// So long memory that was given back waits for another context.
const WAITS: Duration = Duration::from_secs(20);

fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("SHIRAZ_XESS_OWN_MEMORY")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
    })
}

/// A heap and its size.
struct Part(ID3D12Heap, u64);

/// The memory of one context: for its buffers, for its textures; none where it asks for none.
/// Whoever holds it lets the context go first.
pub(crate) struct Room([Option<Part>; 2]);

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Room {}
// SAFETY: as above.
unsafe impl Sync for Room {}

/// Whether heaps of `have` bytes hold what `asked` asks for.
fn holds(have: [u64; 2], asked: [u64; 2]) -> bool {
    have.iter().zip(asked).all(|(have, asked)| *have >= asked)
}

impl Room {
    /// Memory for `asked` bytes of buffers and of textures: what an earlier context gave back, where
    /// that is enough, or new. `None`: switched off, nothing asked for, or the card has none; the
    /// runtime then makes its own.
    pub(crate) fn of(device: &ID3D12Device, who: &'static str, asked: [u64; 2]) -> Option<Room> {
        if !on() || asked == [0, 0] {
            return None;
        }
        let kept = {
            let mut spare = spare();
            if spare.as_ref().is_some_and(|(room, _)| holds(room.sizes(), asked)) { spare.take() } else { None }
        };
        let again = kept.is_some();
        let room = match kept {
            Some((room, _)) => room,
            None => {
                let [buffers, textures] = asked;
                let buffers = part(device, buffers, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS)?;
                // (On cards whose heaps hold one kind each, textures no draw writes; those are what
                // compute programs use.)
                let kind = if any_kind(device) { D3D12_HEAP_FLAG_NONE } else { D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES };
                Room([buffers, part(device, textures, kind)?])
            }
        };
        room.rank(device, Priority::Critical);
        let [buffers, textures] = room.sizes();
        tracing::info!(
            runtime = who,
            buffers_mb = buffers as f64 / 1048576.0,
            textures_mb = textures as f64 / 1048576.0,
            again,
            "XeSS: works in memory of Shiraz's, ranked with the render targets (again: an earlier context's; \
             SHIRAZ_XESS_OWN_MEMORY=0 leaves it to Intel's runtime)"
        );
        Some(room)
    }

    fn sizes(&self) -> [u64; 2] {
        self.0.each_ref().map(|part| part.as_ref().map_or(0, |p| p.1))
    }

    /// The heaps as the runtimes take them: for buffers, for textures.
    pub(crate) fn raw(&self) -> [*mut c_void; 2] {
        self.0.each_ref().map(|part| part.as_ref().map_or(std::ptr::null_mut(), |p| p.0.as_raw()))
    }

    fn rank(&self, device: &ID3D12Device, priority: Priority) {
        for part in self.0.iter().flatten() {
            set_heap(device, &part.0, priority);
        }
    }
}

/// A heap of at least `bytes`; `Some(None)` for none asked, `None` where the card refuses.
fn part(device: &ID3D12Device, bytes: u64, kind: D3D12_HEAP_FLAGS) -> Option<Option<Part>> {
    if bytes == 0 {
        return Some(None);
    }
    let bytes = bytes.next_multiple_of(STEP);
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: bytes,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Alignment: 0,
        Flags: kind,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: a plain creation on a live device.
    let made = unsafe { device.CreateHeap(&desc, &mut heap) };
    match (made, heap) {
        (Ok(()), Some(heap)) => {
            crate::host::name(&heap, || "memory for Intel's XeSS".to_owned());
            Some(Some(Part(heap, bytes)))
        }
        (made, _) => {
            tracing::warn!(error = ?made.err(), bytes, "XeSS: no memory of Shiraz's for it; Intel's runtime makes its own");
            None
        }
    }
}

/// Whether a heap may hold resources of any kind.
fn any_kind(device: &ID3D12Device) -> bool {
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query with room for the answer.
    let asked = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    };
    asked.is_ok() && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0
}

/// What the last context gave back, and which giving back that was.
static SPARE: Mutex<Option<(Room, u64)>> = Mutex::new(None);
static GIVEN: AtomicU64 = AtomicU64::new(0);

fn spare() -> std::sync::MutexGuard<'static, Option<(Room, u64)>> {
    SPARE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The context of `room` is gone and the card is through with it: it waits [`WAITS`] for another
/// one, the first memory Windows is to move meanwhile, and then goes.
pub(crate) fn give_back(device: &ID3D12Device, room: Room) {
    room.rank(device, Priority::Low);
    let nth = GIVEN.fetch_add(1, Relaxed) + 1;
    let before = spare().replace((room, nth));
    // (Not under the lock: letting a heap go may take the driver a while.)
    drop(before);
    let waits = std::thread::Builder::new().name("shiraz-xess-memory".into()).spawn(move || {
        std::thread::sleep(WAITS);
        let gone = {
            let mut spare = spare();
            if spare.as_ref().is_some_and(|(_, n)| *n == nth) { spare.take() } else { None }
        };
        drop(gone);
    });
    if waits.is_err() {
        let gone = spare().take();
        drop(gone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_taken_again_only_where_both_parts_are_enough() {
        assert!(holds([64, 128], [64, 128]));
        assert!(holds([64, 128], [0, 100]));
        assert!(!holds([64, 128], [65, 1]));
        assert!(!holds([64, 128], [1, 129]));
        assert!(!holds([0, 128], [1, 1]));
    }
}
