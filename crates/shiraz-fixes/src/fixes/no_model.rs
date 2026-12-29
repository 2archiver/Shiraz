//! Whether a model is there, asked of no model (`SHIRAZ_NO_MODEL`).
//!
//! The title looks the model up in a table by its number. For the number that means no model it takes -1, reads 16 GB
//! behind the table, and ends there. It answers now what it says of a model that is not loaded.
//!
//! On by default: it only acts where the title would end. `SHIRAZ_NO_MODEL=0` (or `off`) leaves the title's code.
//!
//! From Mandy (`no_model.rs`), after Coroq 1.6.0 (both GPL-3.0-or-later).

use super::code::Code;

/// The question's beginning, where the number is looked at.
const ASKED: (usize, Code) = (0x4E6_8560, Code::new(38, 0x214d_6ba7_4d56_aa52));
/// Its end: the answer is in `ebx`.
const ANSWERS: (usize, Code) = (0x4E6_8593, Code::new(9, 0x3ab1_45d1_f702_a859));
/// Where it goes with the number of no model.
const NONE: (usize, Code) = (0x4E6_85C1, Code::new(7, 0x25e6_4044_d434_ac72));

/// `xor ebx, ebx; jmp` to the end; three no-ops.
const NOT_THERE: [u8; 7] = [0x31, 0xDB, 0xEB, (ANSWERS.0 as i64 - (NONE.0 as i64 + 4)) as u8, 0x90, 0x90, 0x90];

/// # Safety
/// `base` is where the image of [`super::BUILD`] is mapped, and no title code runs yet.
unsafe fn place(base: usize) -> Result<(), String> {
    for (rva, code) in [ASKED, ANSWERS] {
        // SAFETY: the caller's: code of this image, only read.
        if unsafe { code.read(base + rva) }.is_none() {
            return Err(format!("title+{rva:#x} is not the code this is for"));
        }
    }
    // SAFETY: whole instructions, compared by the call; they go to the question's own end with its answer where that takes
    // it, and the stack as it is there. No title code runs yet.
    unsafe { super::place::patch(base + NONE.0, &NONE.1, &NOT_THERE) }.map_err(|e| e.to_string())
}

/// Has the title of build `blake3_hex` at `base` answer so, unless the switch has turned it off. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_NO_MODEL") {
        tracing::info!("no model: asked about as the title does (SHIRAZ_NO_MODEL)");
        return;
    }
    if blake3_hex != super::BUILD {
        return;
    }
    // SAFETY: the image is this build's (its hash), mapped at `base`; no title code runs yet.
    match unsafe { place(base) } {
        Ok(()) => tracing::debug!("no model: said not to be there"),
        Err(e) => tracing::warn!("no model: left as the title has it: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_to_the_questions_own_end() {
        assert_eq!(NONE.1.length(), NOT_THERE.len());
        assert_eq!(NONE.0 as i64 + 4 + i64::from(NOT_THERE[3] as i8), ANSWERS.0 as i64);
    }
}
