//! Above 30 frames a second the game waits as long for a save's memory as at 30 (`SHIRAZ_SAVE_WAIT`).
//!
//! Who saves asks for a piece of memory and gives up after a number of frames: 100, which is 3.3 seconds on a console and 0.8 at 120 frames a second. On
//! a PC with little card memory to spare that is too short, and the save fails. The number of frames grows with the frame rate now. Below 30 frames a
//! second it stays as it is, which is longer than a console's.
//!
//! That the wait goes by frames is larp-more-better's find (`buffer_deadline.rs`, by way of Tequila), which counts milliseconds instead. That would make
//! the wait shorter for a slow PC, so this is another way.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use super::place::{self, DetourError};

const SWITCH: &str = "SHIRAZ_SAVE_WAIT";
/// Asks for the memory. Its first instructions: three registers kept.
const REQUEST: usize = 0x142_0E90;
const REQUEST_IS: [u8; 5] = [0x41, 0x57, 0x41, 0x56, 0x56];
/// The title's count of its frames.
const FRAMES: usize = 0xABB_EF44;
/// What the numbers are for, and the most that is allowed for.
const MEANT_FOR: u32 = 30;
const AT_MOST: u32 = 240;

type Request = unsafe extern "system" fn(usize, u64, u32, u32, u32);

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Frames a second: the most of the last looks.
static RATE: AtomicU32 = AtomicU32::new(60);

fn as_long(frames: u32, rate: u32) -> u32 {
    let rate = rate.clamp(MEANT_FOR, AT_MOST);
    (u64::from(frames) * u64::from(rate)).div_ceil(MEANT_FOR.into()).min(i32::MAX as u64) as u32
}

/// # Safety
/// Called by the title only, in place of [`REQUEST`].
unsafe extern "system" fn request(handle: usize, bytes: u64, kind: u32, category: u32, frames: u32) {
    // SAFETY: the title's function with its arguments; the number of frames may be any.
    unsafe { std::mem::transmute::<usize, Request>(ORIGINAL.load(Relaxed))(handle, bytes, kind, category, as_long(frames, RATE.load(Relaxed))) }
}

/// Looks how fast the frames come; now and then, on one thread.
pub(super) fn look(last: &mut Option<(Instant, u32)>) {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    // SAFETY: a word of the title's, for as long as it runs.
    let (now, frame) = (Instant::now(), unsafe { ((base + FRAMES) as *const u32).read_volatile() });
    if let Some((then, was)) = last.replace((now, frame)) {
        let rate = (f64::from(frame.wrapping_sub(was)) / now.duration_since(then).as_secs_f64().max(0.001)).ceil().min(1000.0) as u32;
        // (A faster rate counts at once; a slower one a little at a time, as a page of the menus is fast again right after a load.)
        RATE.store(rate.max(RATE.load(Relaxed).saturating_sub(5)), Relaxed);
    }
}

/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    // SAFETY: by contract; whole instructions, compared by the call.
    unsafe { place::detour(base + REQUEST, &REQUEST_IS[..], &[], request as *const () as usize, &ORIGINAL) }?;
    BASE.store(base, Relaxed);
    Ok(())
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, SWITCH, "a save waits as long for its memory at every frame rate", put);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_is_never_shorter_than_the_title_s_and_3_3_seconds_when_fast() {
        for (rate, frames) in [(0, 100), (10, 100), (30, 100), (47, 157), (60, 200), (144, 480), (1000, 800)] {
            assert_eq!(as_long(100, rate), frames, "{rate}");
        }
        assert_eq!((as_long(0, 120), as_long(u32::MAX, 120)), (0, i32::MAX as u32));
    }
}
