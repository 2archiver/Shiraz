//! Shiraz 3.9: the card's memory that Intel's libraries work in (XeSS as the upscaler, [`super::xess_sr`], and its frame generation, [`super::xess`])
//! is made here and handed to them, as `xess_d3d12.h` and `xefg_swapchain_d3d12.h` allow (`pTempBufferHeap`, `pTempTextureHeap`).
//!
//! What they make by themselves counts for Windows as a texture nobody has looked at for a while, so on a full card it is among the first to be put away,
//! and stays away: the card then reads and writes it over the bus in every picture. (Read from the first 3.8 log of Shiraz's other renderer on a GTX 1650:
//! after the upscaler's mode was changed in play about 430 MB of that rank lay outside, as much as the two hold, and a picture took 64 ms of the card and
//! not 29. That it was theirs is inferred from the sums.) Here it counts as what is drawn to ([`super::card::stays`]).
//!
//! What a context gives back waits a while for the next one, the first to be put away meanwhile: a change of the mode then asks a full card for nothing.
//!
//! `SHIRAZ_XESS_OWN_MEMORY=0`: they make their own.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

/// What a heap is made up to.
const STEP: u64 = 64 << 10;
/// So long memory that was given back waits for another context.
const WAITS: Duration = Duration::from_secs(20);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("SHIRAZ_XESS_OWN_MEMORY").is_ok_and(|v| v.trim() == "0"))
}

/// A heap and its size.
struct Part(ID3D12Heap, u64);

/// The memory of one context: for its buffers, for its textures; none where it asks for none. Whoever holds it lets the context go first.
pub(super) struct Room([Option<Part>; 2]);

// SAFETY: heaps may be used by any thread.
unsafe impl Send for Room {}

/// Whether heaps of `have` bytes hold what is `asked` for.
fn holds(have: [u64; 2], asked: [u64; 2]) -> bool {
    have.iter().zip(asked).all(|(have, asked)| *have >= asked)
}

impl Room {
    /// Memory for so many bytes of buffers and of textures: what an earlier context gave back, where that is enough, or new. None: switched off, nothing
    /// asked for, or the card has none; the library then makes its own.
    pub(super) fn of(device: &ID3D12Device, who: &str, asked: [u64; 2]) -> Option<Room> {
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
                // (Where a heap holds one kind only: textures no draw writes, which are what programs without draws use.)
                let kind = if any_kind(device) { D3D12_HEAP_FLAG_NONE } else { D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES };
                Room([buffers, part(device, textures, kind)?])
            }
        };
        for part in room.0.iter().flatten() {
            super::card::stays(device, &part.0, false);
        }
        let mb = room.sizes().map(|bytes| bytes as f64 / 1048576.0);
        tracing::info!(
            "XeSS: {who} works in {:.1} MiB for buffers and {:.1} MiB for textures of ours{}, which stay on the card with what is drawn to",
            mb[0],
            mb[1],
            if again { ", an earlier one's" } else { "" }
        );
        Some(room)
    }

    fn sizes(&self) -> [u64; 2] {
        self.0.each_ref().map(|part| part.as_ref().map_or(0, |p| p.1))
    }

    /// The heaps as the libraries take them: for buffers, for textures.
    pub(super) fn raw(&self) -> [*mut c_void; 2] {
        self.0.each_ref().map(|part| part.as_ref().map_or(std::ptr::null_mut(), |p| p.0.as_raw()))
    }

    /// The context is gone and the card is through with it: this waits [`WAITS`] for another one, and then goes.
    pub(super) fn give_back(self) {
        for part in self.0.iter().flatten() {
            let mut device: Option<ID3D12Device1> = None;
            // SAFETY: a live heap; both lists live for the call. (If it fails the heap counts as before.)
            unsafe {
                if part.0.GetDevice(&mut device).is_ok()
                    && let Some(device) = device
                {
                    let _ = device.SetResidencyPriority(1, &part.0.cast().ok(), &D3D12_RESIDENCY_PRIORITY_MINIMUM);
                }
            }
        }
        let nth = GIVEN.fetch_add(1, Relaxed) + 1;
        // (What goes does so after the lock: the driver may take a while.)
        let before = spare().replace((self, nth));
        drop(before);
        let waits = std::thread::Builder::new().name("xess-memory".into()).spawn(move || {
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
}

/// A heap of at least so many bytes; `Some(None)` for none asked, none where the card refuses.
fn part(device: &ID3D12Device, bytes: u64, kind: D3D12_HEAP_FLAGS) -> Option<Option<Part>> {
    if bytes == 0 {
        return Some(None);
    }
    let bytes = bytes.next_multiple_of(STEP);
    let properties = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_HEAP_DESC { SizeInBytes: bytes, Properties: properties, Alignment: 0, Flags: kind };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: a live device, a description that lives for the call and a place for the answer.
    match (unsafe { device.CreateHeap(&desc, &mut heap) }, heap) {
        (Ok(()), Some(heap)) => Some(Some(Part(heap, bytes))),
        (made, _) => {
            tracing::warn!("XeSS: no {} MiB of ours for it ({:?}): it makes its own", bytes >> 20, made.err());
            None
        }
    }
}

/// Whether a heap may hold things of any kind.
fn any_kind(device: &ID3D12Device) -> bool {
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    let size = size_of_val(&options) as u32;
    // SAFETY: a live device and a place for the answer.
    let asked = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size) };
    asked.is_ok() && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0
}

/// What the last context gave back, and which giving back that was.
static SPARE: Mutex<Option<(Room, u64)>> = Mutex::new(None);
static GIVEN: AtomicU64 = AtomicU64::new(0);

fn spare() -> std::sync::MutexGuard<'static, Option<(Room, u64)>> {
    SPARE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_taken_again_only_where_both_parts_are_enough() {
        assert!(holds([64, 128], [64, 128]) && holds([64, 128], [0, 100]));
        assert!(!holds([64, 128], [65, 1]) && !holds([64, 128], [1, 129]) && !holds([0, 128], [1, 1]));
    }

    #[test]
    fn given_back_memory_is_the_next_one_s() {
        let Some(gpu) = super::super::testgpu::Gpu::get() else { return };
        let device = gpu.device.clone();
        let one = Room::of(&device, "a test", [100_000, 1 << 20]).expect("memory");
        assert_eq!(one.sizes(), [131_072, 1 << 20]);
        let was = one.raw();
        one.give_back();
        let next = Room::of(&device, "a test", [65_536, 900_000]).expect("memory");
        assert_eq!(next.raw(), was);
        // (More than that is made anew, and what was there goes on waiting.)
        next.give_back();
        assert_ne!(Room::of(&device, "a test", [0, 2 << 20]).expect("memory").raw()[1], was[1]);
        assert!(Room::of(&device, "a test", [0, 0]).is_none());
    }
}
