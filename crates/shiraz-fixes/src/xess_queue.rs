//! XeSS frame generation makes its pictures on a queue of the card's for computing, while the card draws the next frame, for both renderers
//! (`SHIRAZ_XESS_FG_QUEUE`).
//!
//! Intel's swap chain computes its pictures on the queue it is made with. On the queue that draws, the next frame waits until they are done: some 8 ms of
//! each real frame on a GTX 1650. All of that is computing, so it can go beside the drawing. The library records it into lists for drawing though, and a
//! list only runs on a queue of its own kind; and it has lists that must stay as they are, for its uploads and for its presents on queues of its own. So
//! the device's calls that make lists are watched, and what is asked for from the places in the library that record the pictures is made for computing.
//! That goes for the one build of the library whose places are known (XeSS SDK 3.0.2, the one Shiraz brings); with any other nothing is changed and the
//! pictures are made on the queue that draws, as before. Whoever presents puts that queue behind the frame it is to read.
//!
//! LarpCity (JonasGMorsch, branch `feat/xefg-compute-queue`, f68eda88, GPL-3.0-or-later) found the places and measured it: on an RX 6800 generation cost
//! a real frame 3.7 ms on the queue that draws and 2.0 ms beside it. Nobody measured it on a GTX 16.
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

/// `D3D12_COMMAND_LIST_TYPE`: for drawing, for computing.
const DRAWS: i32 = 0;
const COMPUTES: i32 = 2;

/// A build of `libxess_fg.dll`, by its header's time and its size in memory, and the places in it that make what its pictures are recorded with (where the
/// calls come back to).
struct Build {
    time: u32,
    size: u32,
    places: [usize; 3],
}

/// Version 1.3.1.78 of XeSS SDK 3.0.2.
const KNOWN: Build = Build { time: 0x69CB_0F4D, size: 0x015E_D000, places: [0x20_A3E8, 0x20_A2E2, 0x20_FB32] };

type MakeAllocator = unsafe extern "system" fn(*mut c_void, i32, *const c_void, *mut *mut c_void) -> i32;
type MakeList = unsafe extern "system" fn(*mut c_void, u32, i32, *mut c_void, *mut c_void, *const c_void, *mut *mut c_void) -> i32;
type MakeList1 = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *const c_void, *mut *mut c_void) -> i32;

/// The device's own: `CreateCommandAllocator`, `CreateCommandList`, `CreateCommandList1`.
static OWN: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// Where the library is.
static LIBRARY: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static MARK: OnceLock<PathBuf> = OnceLock::new();
/// Which attempt this is ([`super::beside`]).
const TAKE: &str = "lost 1";

/// `folder`: where a file says that the card was lost with it, one for each `renderer`.
pub fn begins(folder: Option<&Path>, renderer: &str) {
    if let Some(folder) = folder {
        let _ = MARK.set(folder.join(format!("xess-queue-{renderer}.txt")));
    }
}

/// Whether to try a queue for computing at all.
pub fn wanted() -> bool {
    match std::env::var("SHIRAZ_XESS_FG_QUEUE").ok().as_deref().map(str::trim) {
        Some("0" | "off" | "draws") => return false,
        Some("1" | "on") => return true,
        _ => {}
    }
    if crate::careful::stands_back() {
        return false;
    }
    let lost = MARK.get().and_then(|mark| std::fs::read_to_string(mark).ok()).is_some_and(|said| said.trim() == TAKE);
    if lost {
        tracing::info!("XeSS frame generation: on the queue that draws, as the card was lost with one of its own before");
    }
    !lost
}

/// The card is lost: if the pictures had a queue of their own, the next starts do without.
pub fn card_lost() {
    if ON.load(Relaxed)
        && let Some(mark) = MARK.get()
    {
        let _ = std::fs::write(mark, TAKE);
    }
}

/// Before Intel's swap chain is made on a queue for computing, its library loaded at `library`: from now on its lists for that are made for computing.
/// `false`: this is another build of it, nothing is changed.
///
/// # Safety
/// `library` is where `libxess_fg.dll` is loaded, and stays; `slots` are the places of `CreateCommandAllocator`, `CreateCommandList` and
/// `CreateCommandList1` in the device's table of functions, which stay too.
pub unsafe fn begin(library: usize, slots: [*mut usize; 3]) -> bool {
    // SAFETY: a loaded library's header: where its second part is, the time in that and its size in memory.
    let (time, size) = unsafe {
        let head = library + ((library + 0x3C) as *const u32).read_unaligned() as usize;
        (((head + 0x08) as *const u32).read_unaligned(), ((head + 0x50) as *const u32).read_unaligned())
    };
    if (time, size) != (KNOWN.time, KNOWN.size) {
        tracing::info!("XeSS frame generation: on the queue that draws: this build of its library is not the known one ({time:#x}, {size:#x})");
        return false;
    }
    LIBRARY.store(library, Release);
    let ours = [allocator as *const () as usize, list as *const () as usize, list1 as *const () as usize];
    for ((slot, ours), own) in slots.into_iter().zip(ours).zip(&OWN) {
        // SAFETY: the caller's word.
        if !unsafe { replace(slot, ours, own) } {
            return false;
        }
    }
    ON.store(true, Release);
    true
}

/// Its swap chain could not be made on such a queue: all lists are what they are asked for again.
pub fn end() {
    ON.store(false, Release);
}

/// # Safety
/// A place in a table of functions that stays.
unsafe fn replace(slot: *mut usize, ours: usize, own: &AtomicUsize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut before = 0;
    // SAFETY: the caller's; the function that was there is kept before ours is, and one word is written at once.
    unsafe {
        let theirs = slot.read_volatile();
        if theirs == ours {
            return true;
        }
        if VirtualProtect(slot.cast(), size_of::<usize>(), PAGE_READWRITE, &mut before) == 0 {
            tracing::warn!("XeSS frame generation: on the queue that draws: the device's calls cannot be watched");
            return false;
        }
        own.store(theirs, Release);
        slot.write_volatile(ours);
        VirtualProtect(slot.cast(), size_of::<usize>(), before, &mut before);
    }
    true
}

/// The kind a list asked for as `kind` gets, if the call came back to one of `from` in the library at `library`.
fn kind_for(kind: i32, library: usize, from: &[usize]) -> i32 {
    // (The first frame in the library is who made the call.)
    let place = from.iter().find(|&&f| (library..library + KNOWN.size as usize).contains(&f));
    if kind == DRAWS && library != 0 && place.is_some_and(|f| KNOWN.places.contains(&(f - library))) { COMPUTES } else { kind }
}

fn asked_as(kind: i32) -> i32 {
    if kind != DRAWS || !ON.load(Acquire) {
        return kind;
    }
    let mut from = [std::ptr::null_mut::<c_void>(); 6];
    // SAFETY: room for as many as are asked for.
    let n = unsafe { RtlCaptureStackBackTrace(1, from.len() as u32, from.as_mut_ptr(), std::ptr::null_mut()) };
    kind_for(kind, LIBRARY.load(Acquire), &from.map(|f| f as usize)[..usize::from(n)])
}

unsafe extern "system" {
    fn RtlCaptureStackBackTrace(skip: u32, count: u32, trace: *mut *mut c_void, hash: *mut u32) -> u16;
}

unsafe extern "system" fn allocator(this: *mut c_void, kind: i32, id: *const c_void, out: *mut *mut c_void) -> i32 {
    // SAFETY (all three): the device's own function, kept before ours took its place, with its arguments.
    unsafe { std::mem::transmute::<usize, MakeAllocator>(OWN[0].load(Acquire))(this, asked_as(kind), id, out) }
}

unsafe extern "system" fn list(this: *mut c_void, node: u32, kind: i32, memory: *mut c_void, state: *mut c_void, id: *const c_void, out: *mut *mut c_void) -> i32 {
    unsafe { std::mem::transmute::<usize, MakeList>(OWN[1].load(Acquire))(this, node, asked_as(kind), memory, state, id, out) }
}

unsafe extern "system" fn list1(this: *mut c_void, node: u32, kind: i32, flags: i32, id: *const c_void, out: *mut *mut c_void) -> i32 {
    unsafe { std::mem::transmute::<usize, MakeList1>(OWN[2].load(Acquire))(this, node, asked_as(kind), flags, id, out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_records_the_pictures_is_made_for_computing() {
        let at = 0x7FF0_0000_0000;
        for place in KNOWN.places {
            assert_eq!(kind_for(DRAWS, at, &[0x1000, at + place, at + 5]), COMPUTES);
        }
        // Its uploads and presents, whoever is no part of it, another kind, and a place further up only.
        assert_eq!(kind_for(DRAWS, at, &[at + 0x1D_349F]), DRAWS);
        assert_eq!(kind_for(DRAWS, at, &[KNOWN.places[0], 7]), DRAWS);
        assert_eq!(kind_for(3, at, &[at + KNOWN.places[0]]), 3);
        assert_eq!(kind_for(DRAWS, at, &[at + 0x1D_349F, at + KNOWN.places[0]]), DRAWS);
        assert_eq!(kind_for(DRAWS, 0, &[KNOWN.places[0]]), DRAWS);
        assert_eq!(kind_for(DRAWS, at, &[]), DRAWS);
    }

    #[test]
    fn another_build_of_the_library_changes_nothing() {
        let mut library = vec![0u8; 0x200];
        library[0x3C] = 0x80;
        library[0x88..0x8C].copy_from_slice(&KNOWN.time.to_le_bytes());
        let mut slots = [1usize, 2, 3];
        let places = slots.each_mut().map(std::ptr::from_mut);
        // SAFETY: a header of the test's own.
        assert!(!unsafe { begin(library.as_ptr() as usize, places) });
        assert_eq!(slots, [1, 2, 3]);
        assert!(!ON.load(Relaxed));
    }
}
