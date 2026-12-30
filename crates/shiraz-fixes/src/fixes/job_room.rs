//! More room for the game's jobs that somebody waits for.
//!
//! A job is written down in a pool of 448 places before it goes into a queue; where that one is full [`super::spare_jobs`] has places of its own. Most jobs
//! somebody waits for take a place in a second pool as well, and there the game stops itself at once if none is free (+0x54d4e). While something large is
//! loaded the workers make models, and each starts jobs of its own on the way: with more jobs written down than before this one is the next to be full. It
//! has four times the places now. The number is in the game's list of pools, so what that says is asked first. `SHIRAZ_JOB_ROOM=0`: as the game has it.
//!
//! From Darner 284e2daf (`engine/job_room.rs`, GPL-3.0-or-later), which has both pools so. Here for both renderers.

use std::sync::atomic::{AtomicUsize, Ordering::*};

use super::place::{self, DetourError};

/// Where the game asks its list of pools how many places there are for what is waited for.
const WAITED_AT: usize = 0x05B7_B080;
const WAITED_ASKS: [u8; 5] = [0xE8, 0xBB, 0x3E, 0x55, 0xFF];
/// The look into that list: the list, its length, the pool's name as a number, what is said if it is not there.
const LIST: usize = 0x050C_EF40;
type Places = unsafe extern "system" fn(*const usize, u32, u32, u32) -> u32;

/// As many times the places.
const TIMES: u32 = 4;
/// A handle has 17 bits for the place; the last two numbers mean something else.
const HANDLE: u32 = 0x1_FFFE;

static ASKS: AtomicUsize = AtomicUsize::new(0);

/// How many places a pool gets that would have `own`. Never fewer.
fn room(own: u32) -> u32 {
    own.saturating_mul(TIMES).min(HANDLE - 1).max(own)
}

unsafe extern "system" fn waited(list: *const usize, length: u32, name: u32, without: u32) -> u32 {
    // SAFETY: stored before the game could call; the function there has this signature, and gets what it was called with.
    room(unsafe { std::mem::transmute::<usize, Places>(ASKS.load(Acquire))(list, length, name, without) })
}

/// # Safety
/// The program of [`super::BUILD`] is mapped at `base` and nothing of it runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    ASKS.store(base + LIST, Release);
    // SAFETY: by contract; the bytes are compared, and ours takes and gives what the game's does.
    unsafe { place::call_site(base + WAITED_AT, &WAITED_ASKS, waited as *const () as usize) }
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    if !crate::careful::new("SHIRAZ_JOB_ROOM") {
        return;
    }
    super::guard::install(blake3_hex, base, "SHIRAZ_JOB_ROOM", "four times the places for jobs that are waited for", put);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_gets_more_places_and_never_fewer() {
        assert_eq!([0, 1024, 100_000, u32::MAX].map(room), [0, 4096, 0x1_FFFD, u32::MAX]);
    }

    #[test]
    fn the_place_asks_the_games_list() {
        assert_eq!(WAITED_ASKS[0], 0xE8);
        let by = i32::from_le_bytes(WAITED_ASKS[1..].try_into().unwrap());
        assert_eq!((WAITED_AT + 5).wrapping_add_signed(by as isize), LIST);
    }
}
