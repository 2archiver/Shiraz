//! The doors in sight, however many (`SHIRAZ_MANY_DOORS`).
//!
//! For each picture the title goes through the doors and windows it sees, up to 350 of them, and counts them in a byte:
//! with more than 255 in sight the count is back at 0 before it reaches the last, and the loop has no end. The thread
//! never comes back and the picture stands still for good. It counts in the whole register now.
//!
//! On by default: with 255 or fewer nothing is another. `SHIRAZ_MANY_DOORS=0` (or `off`) leaves the title's code.
//!
//! From Mandy (`many_doors.rs`), after Coroq 1.6.0 (both GPL-3.0-or-later).

use super::code::Code;

/// What it goes by, left as it is: how many there are, the count at nought (all of its register), and where it is kept.
const KNOWN: [(usize, Code); 3] =
    [(0x4D_B3BC, Code::new(7, 0x9d57_922f_8fe7_510a)), (0x4D_B448, Code::new(3, 0xd828_a319_8d5a_33af)), (0x4D_B549, Code::new(5, 0x6827_31dc_27da_a092))];

/// Where the byte of the count is read, and what stands there now: the count, whole.
const PLACES: [(usize, Code, &[u8]); 2] = [
    // mov eax, r14d; nop.
    (0x4D_B4E2, Code::new(4, 0x5b9e_fb8c_a6f5_17c1), &[0x44, 0x89, 0xF0, 0x90]),
    // inc r14d; mov eax, r14d; nop.
    (0x4D_BD4E, Code::new(7, 0xa448_9b14_e956_f2f0), &[0x41, 0xFF, 0xC6, 0x44, 0x89, 0xF0, 0x90]),
];

/// # Safety
/// `base` is where the image of [`super::BUILD`] is mapped, and no title code runs yet.
unsafe fn place(base: usize) -> Result<(), String> {
    let all = KNOWN.iter().copied().chain(PLACES.iter().map(|&(rva, code, _)| (rva, code)));
    for (rva, code) in all {
        // SAFETY: the caller's: code of this image, only read.
        if unsafe { code.read(base + rva) }.is_none() {
            return Err(format!("title+{rva:#x} is not the code this is for"));
        }
    }
    // (The first alone changes nothing the title does: where the second is refused, all is as it was.)
    for (rva, code, new) in PLACES {
        // SAFETY: whole instructions of the same length, compared above; the register's upper part is nought where the
        // count begins, and nothing else in the loop writes it. No title code runs yet.
        unsafe { super::place::patch(base + rva, &code, new) }.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Has the title of build `blake3_hex` at `base` count them so, unless the switch has turned it off. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_MANY_DOORS") {
        tracing::info!("doors in sight: counted as the title does (SHIRAZ_MANY_DOORS)");
        return;
    }
    if blake3_hex != super::BUILD {
        return;
    }
    // SAFETY: the image is this build's (its hash), mapped at `base`; no title code runs yet.
    match unsafe { place(base) } {
        Ok(()) => tracing::debug!("doors in sight: each is gone through once, however many there are"),
        Err(e) => tracing::warn!("doors in sight: left as the title has it: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_in_is_as_long_as_what_it_replaces() {
        assert!(PLACES.iter().all(|(_, code, new)| code.length() == new.len()));
    }
}
