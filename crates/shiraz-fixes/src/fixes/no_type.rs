//! A search for the type of an entry that finds nothing (`SHIRAZ_NO_TYPE`).
//!
//! One function (title+0x56ed70) asks three tables in turn for an entry and reads its type, a byte at +0eh. It allows for
//! no answer from the first two. The third one's it reads without a look, and where no table has the entry the title stops
//! with an access violation reading 0eh, reported on its title screen. The guard answers for the third table then, with an
//! entry whose type is 0ffh: no type.
//!
//! A second function makes the same search (title+0x28cdeb8) and reads the byte at +0fh without a look; where that is 0 it
//! gives 0, for nothing there. It gets an entry of zeros.
//!
//! On by default: it only acts where the title would end. `SHIRAZ_NO_TYPE=0` (or `off`) leaves the title's code.
//!
//! From Bedrock 0.9.1 (sanzaru-js, `guards/kind.rs`), with the first place from Suspect 2.3.0 and Polka (tomk134) and the
//! second from QFV 0.4.0 (all GPL-3.0-or-later).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use super::place::{self, DetourError};

/// The call of the third table's search.
const CALL: usize = 0x56_EDA6;
const CALL_IS: [u8; 5] = [0xE8, 0x75, 0xE4, 0x35, 0x02];
/// `mov al,[rax+0eh]`, right behind it.
const READ_IS: [u8; 3] = [0x8A, 0x40, 0x0E];
/// The second function's call, and `cmp byte [rax+0fh],0; jne +9; xor eax,eax` right behind it.
const SECOND_CALL: usize = 0x28C_DEB8;
const SECOND_CALL_IS: [u8; 5] = [0xE8, 0x63, 0xF3, 0xFF, 0xFF];
const SECOND_READ_IS: [u8; 8] = [0x80, 0x78, 0x0F, 0x00, 0x75, 0x09, 0x31, 0xC0];
/// The function called: `(table, which) -> entry`, null for none.
#[cfg(test)]
const SEARCH: usize = 0x28C_D220;

static NO_TYPE: [u8; 16] = [0xFF; 16];
static NOTHING: [u8; 16] = [0; 16];
static THIRD: AtomicUsize = AtomicUsize::new(0);
static NOT_FOUND: AtomicU64 = AtomicU64::new(0);

/// In place of the third table's search, at the first call.
extern "system" fn search(table: usize, which: usize) -> *const u8 {
    search_or(table, which, &NO_TYPE)
}

/// The same at the second.
extern "system" fn second_search(table: usize, which: usize) -> *const u8 {
    search_or(table, which, &NOTHING)
}

fn search_or(table: usize, which: usize, none: &'static [u8; 16]) -> *const u8 {
    // SAFETY: the title's own function, stored before the call came here, with the arguments it was called with.
    let third: extern "system" fn(usize, usize) -> *const u8 = unsafe { std::mem::transmute(THIRD.load(Ordering::Acquire)) };
    let entry = third(table, which);
    if !entry.is_null() {
        return entry;
    }
    if let Some(count) = super::guard::worth_a_line(&NOT_FOUND) {
        tracing::warn!(count, "no type: no table has the entry looked for, the title goes on as for one without a type");
    }
    none.as_ptr()
}

/// Puts it in the image at `base` if that is the build it is for and the switch has not turned it off. Before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, "SHIRAZ_NO_TYPE", "an entry that no table has is one without a type", put);
}

/// # Safety
/// The image is mapped at `base` and no title thread runs yet; for the build the addresses are from.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    let to = i32::from_le_bytes([CALL_IS[1], CALL_IS[2], CALL_IS[3], CALL_IS[4]]);
    // SAFETY: compared first. What stands in has the signature of the function the call names, and never goes away.
    unsafe {
        super::guard::compare(base, &[
            (CALL, &CALL_IS),
            (CALL + CALL_IS.len(), &READ_IS),
            (SECOND_CALL, &SECOND_CALL_IS),
            (SECOND_CALL + SECOND_CALL_IS.len(), &SECOND_READ_IS),
        ])?;
        THIRD.store((base + CALL + CALL_IS.len()).wrapping_add_signed(to as isize), Ordering::Release);
        place::call_site(base + CALL, &CALL_IS, search as *const () as usize)?;
        place::call_site(base + SECOND_CALL, &SECOND_CALL_IS, second_search as *const () as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_is_the_one_of_the_third_table() {
        let to = i32::from_le_bytes(CALL_IS[1..].try_into().unwrap());
        assert_eq!((CALL + 5).wrapping_add_signed(to as isize), SEARCH);
        let to = i32::from_le_bytes(SECOND_CALL_IS[1..].try_into().unwrap());
        assert_eq!((SECOND_CALL + 5).wrapping_add_signed(to as isize), SEARCH);
    }

    mod placed {
        use super::super::super::guard::testing::Image;
        use super::*;

        const ENTER: usize = 0x56_ED90;
        const SECOND_ENTER: usize = 0x28C_DEA0;

        /// The place in a function of the least that has it, and a search that finds only entry 7, at `table`.
        fn title() -> Image {
            let image = Image::new();
            image.write(ENTER, &[0x48, 0x83, 0xEC, 0x28, 0xEB, 0x10]); // sub rsp,28h; jmp CALL
            image.write(CALL, &CALL_IS);
            image.write(CALL + 5, &READ_IS);
            image.write(CALL + 8, &[0x48, 0x83, 0xC4, 0x28, 0xC3]); // add rsp,28h; ret
            image.write(SECOND_ENTER, &[0x48, 0x83, 0xEC, 0x28, 0xEB, 0x12]); // sub rsp,28h; jmp SECOND_CALL
            image.write(SECOND_CALL, &SECOND_CALL_IS);
            image.write(SECOND_CALL + 5, &SECOND_READ_IS);
            image.write(SECOND_CALL + 13, &[0x48, 0x83, 0xC4, 0x28, 0xC3]); // add rsp,28h; ret
            image.write(SECOND_CALL + 20, &[0x8B, 0x40, 0x04, 0x48, 0x83, 0xC4, 0x28, 0xC3]); // mov eax,[rax+4]; the same
            // xor eax,eax; cmp edx,7; jne out; mov rax,rcx; out: ret
            image.write(SEARCH, &[0x31, 0xC0, 0x83, 0xFA, 0x07, 0x75, 0x03, 0x48, 0x89, 0xC8, 0xC3]);
            image
        }

        #[test]
        fn an_entry_no_table_has_is_one_without_a_type_and_the_others_keep_theirs() {
            let image = title();
            // SAFETY: code of this test, in memory of its own.
            unsafe { put(image.base()) }.unwrap();
            // SAFETY: as above, with the signature it is written for.
            let kind: extern "system" fn(*const u8, u32) -> u8 = unsafe { std::mem::transmute(image.base() + ENTER) };
            let mut entry = [0u8; 16];
            entry[0x0E] = 3;
            let before = NOT_FOUND.load(Ordering::Relaxed);
            for _ in 0..3 {
                assert_eq!((kind(entry.as_ptr(), 7), kind(entry.as_ptr(), 8)), (3, 0xFF));
            }
            assert_eq!(NOT_FOUND.load(Ordering::Relaxed) - before, 3);
            // SAFETY: as above.
            let second: extern "system" fn(*const u8, u32) -> u32 = unsafe { std::mem::transmute(image.base() + SECOND_ENTER) };
            (entry[0x04], entry[0x0F]) = (5, 1);
            assert_eq!((second(entry.as_ptr(), 7), second(entry.as_ptr(), 8)), (5, 0));
            assert_eq!(NOT_FOUND.load(Ordering::Relaxed) - before, 4);
        }

        #[test]
        fn other_bytes_change_nothing() {
            let second = [(SECOND_CALL, SECOND_CALL + 1), (SECOND_CALL + 5, SECOND_CALL + 6)];
            for (at, differs) in [(CALL, CALL + 1), (CALL + 5, CALL + 6)].into_iter().chain(second) {
                let image = title();
                image.write(differs, &[0xCC]);
                let before = image.read(ENTER, 0x20);
                // SAFETY: as above.
                assert!(matches!(unsafe { put(image.base()) }, Err(DetourError::OtherCode(there)) if there == image.base() + at));
                assert_eq!(image.read(ENTER, 0x20), before);
            }
        }
    }
}
