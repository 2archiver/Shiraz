//! More room in three pools the game sets up once and never asks whether they are full (`SHIRAZ_MORE_ROOM`).
//!
//! - **Lists of what stands in the world**, outdoors, in each interior and each room: 25,000 places, now 50,000 (1.9 MiB more). A list that grows has its
//!   old and its new length for a moment; with too little left the game stops itself (+0x43585c, +0x7627ec, +0x122643f). Found by Mandy (`list_room.rs`).
//! - **Objects that are there in full**, as all near the player are: 1,500 places, now 3,000 (2.7 MiB). Stops at +0x515566b.
//! - **Things by name**: 40,000 places, now 60,000 (0.3 MiB). Stops at +0x3e425da. Both found by Darner (`object_room.rs`).
//!
//! Long draw distances, and traffic and crowds at 100 %, fill them soonest. All GPL-3.0-or-later. Native has the last two of its own, and is left with them.

use super::place::{self, DetourError};
use super::tables::CallSite;

const SWITCH: &str = "SHIRAZ_MORE_ROOM";

/// Where the title writes how many places the pool of lists has, and asks for that many bytes, 80 for each.
const LISTS_AT: usize = 0x05AD_7A27;
/// The two other pools ask by name how many places they are to have.
const ASKS: usize = 0x050C_EF40;
const OBJECTS: CallSite = CallSite { rva: 0x05BB_10E0, target: ASKS };
const NAMES: CallSite = CallSite { rva: 0x05DC_1020, target: ASKS };

/// `mov dword ptr [rcx], places; mov rsi, rcx; mov edx, bytes`. The bytes are made of the places: with fewer, the title would write behind them.
const fn lists(places: u32) -> [u8; 14] {
    let ([a, b, c, d], [e, f, g, h]) = (places.to_le_bytes(), (places * 80).to_le_bytes());
    [0xC7, 0x01, a, b, c, d, 0x48, 0x89, 0xCE, 0xBA, e, f, g, h]
}

/// `mov eax, places`: the answer in place of the question.
const fn says(places: u32) -> [u8; 5] {
    let [a, b, c, d] = places.to_le_bytes();
    [0xB8, a, b, c, d]
}

/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    // SAFETY: by contract; three whole instructions, and two calls that are answered here. Each is compared by the one that writes it.
    unsafe {
        place::patch(base + LISTS_AT, &lists(25_000)[..], &lists(50_000))?;
        for (site, places) in [(OBJECTS, 3_000), (NAMES, 60_000)] {
            let at = base + site.rva;
            // (Native answers there already.)
            if (at as *const [u8; 5]).read_unaligned() != says(places) {
                place::patch(at, &site.bytes()[..], &says(places))?;
            }
        }
    }
    Ok(())
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, SWITCH, "more room for what stands in the world, for near objects and for things by name", put);
}

#[cfg(test)]
mod tests {
    use super::super::guard::testing::Image;
    use super::*;

    #[test]
    fn the_places_grow_with_their_bytes_and_stay_under_what_a_handle_can_say() {
        let n = |code: &[u8], at: usize| u32::from_le_bytes(code[at..at + 4].try_into().unwrap());
        assert_eq!((n(&lists(25_000), 2), n(&lists(25_000), 10)), (25_000, 2_000_000));
        assert_eq!((n(&lists(50_000), 2), n(&lists(50_000), 10)), (50_000, 4_000_000));
        // The calls as the title has them.
        assert_eq!(OBJECTS.bytes(), [0xE8, 0x5B, 0xDE, 0x51, 0xFF]);
        assert_eq!(NAMES.bytes(), [0xE8, 0x1B, 0xDF, 0x30, 0xFF]);
    }

    #[test]
    fn a_pool_that_has_its_room_already_is_left() {
        for names_done in [false, true] {
            let image = Image::new();
            image.write(LISTS_AT, &lists(25_000));
            image.write(OBJECTS.rva, &OBJECTS.bytes());
            image.write(NAMES.rva, &if names_done { says(60_000) } else { NAMES.bytes() });
            // SAFETY: an image of this test's, which nothing runs.
            unsafe { put(image.base()) }.unwrap();
            assert_eq!(image.read(LISTS_AT, 14), lists(50_000));
            assert_eq!((image.read(OBJECTS.rva, 5), image.read(NAMES.rva, 5)), (says(3_000).to_vec(), says(60_000).to_vec()));
        }
    }
}
