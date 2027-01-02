//! Room in the two lists of what a frame gives back: records of the card's pools, and of its draws (`SHIRAZ_GIVE_BACK_ROOM`).
//!
//! Each has 40,000 places for one frame, and nobody looks whether one is left: a frame that gives back more writes over what lies behind, and the game
//! ends somewhere else later. Crowded streets come near it. The lists move to a block of ours with 262,144 places for a frame (4 MiB in all).
//!
//! The find and the places are the Coroq contributors' (`f0fef15e`), by way of Rum and Tequila (`release_lists.rs`); GPL-3.0-or-later.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use super::place::{self, DetourError};
use crate::loader::near_data;

const SWITCH: &str = "SHIRAZ_GIVE_BACK_ROOM";
const THEIRS: usize = 40_000;
const OURS: usize = 1 << 18;

/// The instructions that go by a list: an operation and the place it has the list's address, or the size of one frame's, in its last four bytes.
struct List {
    first: usize,
    /// How many the frame has given back so far.
    count: usize,
    address: [(usize, [u8; 3]); 2],
    size: [(usize, [u8; 3]); 2],
}

const LISTS: [List; 2] = [
    List {
        first: 0x8F2_3D30,
        count: 0x8FC_0174,
        address: [(0xB_44B5, [0x4C, 0x8D, 0x0D]), (0x524_4DC6, [0x48, 0x8D, 0x3D])],
        size: [(0xB_44D3, [0x4D, 0x69, 0xC0]), (0x524_4DE6, [0x48, 0x69, 0xC0])],
    },
    List {
        first: 0x8F7_1F50,
        count: 0x8FC_0178,
        address: [(0xB_4485, [0x4C, 0x8D, 0x05]), (0x524_4EA3, [0x48, 0x8D, 0x35])],
        size: [(0xB_449A, [0x48, 0x69, 0xD2]), (0x524_4EBD, [0x48, 0x69, 0xC0])],
    },
];

/// One frame's list: two words and an entry of four bytes for each place.
const fn frame(places: usize) -> usize {
    8 + 4 * places
}
/// A list is there twice: the frame that fills it, and the one that is given back.
const fn whole(places: usize) -> usize {
    2 * frame(places)
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicU32 = AtomicU32::new(0);

struct Change {
    at: usize,
    old: [u8; 7],
    new: [u8; 7],
}

fn instruction([a, b, c]: [u8; 3], value: i32) -> [u8; 7] {
    let [d, e, f, g] = value.to_le_bytes();
    [a, b, c, d, e, f, g]
}

/// Every instruction that changes, for a block of ours at `block`. None if it is out of their reach.
fn changes(base: usize, block: usize) -> Option<Vec<Change>> {
    let mut all = Vec::new();
    for (n, list) in LISTS.iter().enumerate() {
        for (at, operation) in list.address {
            let to = |to: usize| i32::try_from(to as i64 - (base + at + 7) as i64).ok().map(|far| instruction(operation, far));
            all.push(Change { at: base + at, old: to(base + list.first)?, new: to(block + n * whole(OURS))? });
        }
        for (at, operation) in list.size {
            all.push(Change { at: base + at, old: instruction(operation, frame(THEIRS) as i32), new: instruction(operation, frame(OURS) as i32) });
        }
    }
    Some(all)
}

/// All of them or none.
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    let block = near_data(base + LISTS[0].first, LISTS.len() * whole(OURS))?;
    let changes = changes(base, block).ok_or(DetourError::OtherCode(block))?;
    let sites: Vec<(usize, &[u8])> = changes.iter().map(|c| (c.at - base, &c.old[..])).collect();
    // SAFETY: this function's contract; whole instructions, each entered at its first byte alone.
    unsafe {
        super::guard::compare(base, &sites)?;
        for (done, change) in changes.iter().enumerate() {
            if let Err(e) = place::patch(change.at, &change.old[..], &change.new) {
                for back in &changes[..done] {
                    let _ = place::patch(back.at, &back.new[..], &back.old);
                }
                return Err(e);
            }
        }
    }
    BASE.store(base, Relaxed);
    Ok(())
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, SWITCH, "room for what a frame gives back: 262,144 places instead of 40,000", put);
}

/// The most a frame was seen to have given back, once it is past the title's own room. (Looked at now and then: most such frames go by unseen.)
pub(super) fn notice() -> Option<String> {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return None;
    }
    // SAFETY: two words of the title's, for as long as it runs.
    let now = LISTS.iter().map(|list| unsafe { ((base + list.count) as *const u32).read_volatile() }).max().unwrap_or(0);
    (now as usize > THEIRS && now > MOST.fetch_max(now, Relaxed))
        .then(|| format!("room for what a frame gives back: {now} in one frame, past the {THEIRS} the game has room for"))
}

#[cfg(test)]
mod tests {
    use super::super::guard::testing::Image;
    use super::*;

    #[test]
    fn the_lists_lie_as_they_are_laid_out() {
        // (The second begins right behind the first, and the counts behind both.)
        assert_eq!(LISTS[1].first - LISTS[0].first, whole(THEIRS) + 0x10);
        assert!(LISTS[1].first + whole(THEIRS) <= LISTS[0].count);
        assert_eq!(LISTS[1].count - LISTS[0].count, 4);
    }

    fn goes_to(image: &Image, at: usize) -> usize {
        (image.base() + at + 7).wrapping_add_signed(i32::from_le_bytes(image.read(at + 3, 4).try_into().unwrap()) as isize)
    }

    #[test]
    fn all_go_by_the_new_lists_or_none_does() {
        let image = Image::new();
        for change in changes(image.base(), image.base()).unwrap() {
            image.write(change.at - image.base(), &change.old);
        }
        let last = LISTS[1].size[1].0;
        image.write(last, &[0x49]);
        // SAFETY: an image of this test's, which nothing runs.
        assert!(unsafe { put(image.base()) }.is_err());
        assert_eq!(goes_to(&image, LISTS[0].address[0].0), image.base() + LISTS[0].first, "one is not known: nothing changes");
        image.write(last, &[0x48]);
        // SAFETY: as above.
        unsafe { put(image.base()) }.unwrap();
        let homes = [0, 1].map(|n: usize| LISTS[n].address.map(|(at, _)| goes_to(&image, at)));
        assert!(homes[0][0] == homes[0][1] && homes[1][0] == homes[1][1] && homes[1][0] - homes[0][0] == whole(OURS));
        for (at, _) in LISTS.iter().flat_map(|list| list.size) {
            assert_eq!(image.read(at + 3, 4), (frame(OURS) as i32).to_le_bytes());
        }
        // SAFETY: the block of ours, both lists of it.
        unsafe { ((homes[1][0] + whole(OURS) - 4) as *mut u32).write(7) };
    }
}
