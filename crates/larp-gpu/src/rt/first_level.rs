//! The top level a block of the title's structure memory begins with (`SHIRAZ_RAYS_IN_ORDER`).
//!
//! The title's lists are translated side by side. One that traces a top level can be recorded here before the one that
//! builds it, though the title sends the build first, and nothing here knows of a structure then. Until 3.9 such a
//! dispatch was given an empty structure of the layer's: every ray of it missed, for that frame, whatever the title had
//! built by the time the card came to it.
//!
//! It is given the title's own address now ([`super::before_its_build`]). A top level is built in place at that address,
//! so the order of the card alone says what the rays meet, as on the console. For the time before any build there, the
//! block has to begin with something a ray may be sent into: an empty top level, built there once, ahead of all lists of
//! the first submission after the block was made. The title learns the address after that one is in the queue
//! ([`begin`]), so no list that names the address can be sent ahead of it.
//!
//! On by default; `SHIRAZ_RAYS_IN_ORDER=0` gives the layer's empty structure as before. A Radeon leaves the dispatch out,
//! as before (`super::drop_unbuilt`). A card without ray tracing has no such block.
//!
//! The way is Bedrock's (sanzaru-js, 0.9.1, `crates/larp-gpu/src/rt/fresh.rs`, GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::host::HostList;
use crate::sparse::{Span, Sparse};

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("SHIRAZ_RAYS_IN_ORDER").is_ok_and(|v| matches!(v.trim(), "0" | "off")))
}

/// The empty top level at the start of a block. Whoever can still send a ray there holds it: the block, the heap slots
/// that show its address, and the lists that were given it.
pub(crate) struct FirstLevel {
    resource: ID3D12Resource,
    at: u64,
    /// The memory of its bytes in a reserved block, mapped for as long as this is held.
    _span: Option<Span>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for FirstLevel {}
// SAFETY: as above.
unsafe impl Sync for FirstLevel {}

impl FirstLevel {
    pub(super) fn resource(&self) -> &ID3D12Resource {
        &self.resource
    }

    /// `list` holds it until it is reset.
    pub(super) fn keep(self: &Arc<Self>, list: &HostList) {
        if list.first(Arc::as_ptr(self) as usize) {
            list.hold(Box::new(self.clone()));
        }
    }
}

/// What waits for the next submission.
struct Waiting<T> {
    some: AtomicBool,
    these: Mutex<Vec<T>>,
}

impl<T> Waiting<T> {
    const fn new() -> Self {
        Waiting { some: AtomicBool::new(false), these: Mutex::new(Vec::new()) }
    }

    fn put(&self, one: T) {
        let mut these = self.these.lock().unwrap_or_else(PoisonError::into_inner);
        these.push(one);
        self.some.store(true, Ordering::Release);
    }

    /// Each once. Without the lock where there is none, as at nearly every submission.
    fn take(&self) -> Vec<T> {
        if !self.some.load(Ordering::Acquire) {
            return Vec::new();
        }
        let mut these = self.these.lock().unwrap_or_else(PoisonError::into_inner);
        self.some.store(false, Ordering::Relaxed);
        std::mem::take(&mut *these)
    }
}

static WAITING: Waiting<Arc<FirstLevel>> = Waiting::new();
static BUILT: AtomicU64 = AtomicU64::new(0);

/// How many blocks began with one so far.
pub(crate) fn built() -> u64 {
    BUILT.load(Ordering::Relaxed)
}

/// Has the empty top level of a block just made (`width` bytes at `at` in `resource`) built. `None`, and the layer's
/// empty one serves as before, where it doesn't fit (`len` bytes) or there is no memory for it now.
pub(super) fn begin(
    len: u64, resource: &ID3D12Resource, sparse: Option<&Arc<Sparse>>, at: u64, width: u64,
) -> Option<Arc<FirstLevel>> {
    if !on() || len == 0 || width < len {
        return None;
    }
    let span = match sparse {
        Some(sparse) => Some(sparse.span(0, len)?),
        None => None,
    };
    let first = Arc::new(FirstLevel { resource: resource.clone(), at, _span: span });
    WAITING.put(first.clone());
    Some(first)
}

/// Those to go ahead of the submission being prepared. Asked before the memory of its lists is mapped
/// (`crate::sparse::send`), so that theirs is mapped by then.
pub(crate) fn take() -> Vec<Arc<FirstLevel>> {
    WAITING.take()
}

/// In a test: the address of the one instance an "empty" top level is made with there, out of every ray's way. Windows'
/// software card, as Windows Server 2025 has it, divides by the number of instances and ends the process at none.
#[cfg(test)]
pub(super) static OUT_OF_THE_WAY: AtomicU64 = AtomicU64::new(0);

/// What an empty top level is built from: no instances.
pub(super) fn inputs() -> D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
    let nothing = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
        Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        ..Default::default()
    };
    #[cfg(test)]
    if let one @ 1.. = OUT_OF_THE_WAY.load(Ordering::Relaxed) {
        let of = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: one };
        return D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS { NumDescs: 1, Anonymous: of, ..nothing };
    }
    nothing
}

/// Builds `these` on `list`, an open one that holds nothing else. They share a scratch buffer, so each waits for the one
/// before it, and what follows on the queue waits for the last.
pub(crate) fn record(list: &ID3D12GraphicsCommandList, these: &[Arc<FirstLevel>]) -> windows::core::Result<()> {
    let Some(ready) = super::made() else { return Ok(()) };
    let list = list.cast::<ID3D12GraphicsCommandList4>()?;
    let wait = [super::uav_barrier()];
    // SAFETY: an open list. The blocks and the scratch live until it has run, and nothing was built in the blocks yet.
    unsafe {
        list.ResourceBarrier(&wait);
        for one in these {
            let build = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                DestAccelerationStructureData: one.at,
                Inputs: inputs(),
                SourceAccelerationStructureData: 0,
                ScratchAccelerationStructureData: ready.empty_scratch.GetGPUVirtualAddress(),
            };
            list.BuildRaytracingAccelerationStructure(&build, None);
            list.ResourceBarrier(&wait);
        }
    }
    BUILT.fetch_add(these.len() as u64, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Waiting;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn each_goes_once() {
        let waiting = Waiting::new();
        assert!(waiting.take().is_empty());
        waiting.put(1);
        waiting.put(2);
        assert_eq!(waiting.take(), [1, 2]);
        assert!(waiting.take().is_empty());
    }

    /// Whoever knows an address finds that its empty top level was taken before, or is taken now.
    #[test]
    fn no_address_is_known_before_its_level_waits() {
        const BLOCKS: u64 = 20_000;
        let waiting = Waiting::new();
        let told = AtomicU64::new(0);
        std::thread::scope(|s| {
            s.spawn(|| {
                for at in 1..=BLOCKS {
                    waiting.put(at);
                    told.store(at, Ordering::Release);
                }
            });
            let mut built = 0;
            while built < BLOCKS {
                let traced = told.load(Ordering::Acquire);
                for at in waiting.take() {
                    assert_eq!(at, built + 1);
                    built = at;
                }
                assert!(built >= traced, "a list names {traced}, and {built} are built");
            }
        });
    }
}
