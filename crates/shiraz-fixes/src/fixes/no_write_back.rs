//! What a frame writes isn't pushed out of the processor's caches line by line (`SHIRAZ_SKIP_WRITE_BACK`).
//!
//! The console's card doesn't look into the processor's caches, so the game has a function that writes a range of memory back, one line of 64 bytes at a
//! time, and calls it for what a frame hands to the card: some 30 MB a frame, half a million lines. A PC's card does look there, so nothing comes of it
//! here. On processors that have the instruction (AMD's since Zen 2, Intel's newer ones) each line goes out to the memory all the same. On those without
//! it (a GTX 1650 laptop's Core i7-10750H) the layer has put a jump in its place, and the loop is walked through for nothing.
//!
//! The function now gives its answer, the address of the last byte, and is done. What was written before the call still goes ahead of what is written
//! behind it. It is left alone unless it does nothing but that loop, which is read out of the code itself.
//!
//! After LarpCity (`LARP_SKIP_WRITEBACK`, GPL-3.0-or-later), which leaves the loop out of its own hook; this changes the function. Only Default
//! needs it: Native has a function of its own in the place of this one.
use iced_x86::{Code, Decoder, DecoderOptions, Mnemonic, OpKind, Register};

use super::place::{self, DetourError};

/// The function. Its first instruction, five bytes long, has the answer in rax already, and may be a jump to one of ours by now.
const WRITE_BACK: usize = 0x04E4_B670;
const BEHIND_FIRST: usize = 5;
/// The next one: `and rcx, -64`; and what is there instead: `sfence; ret`.
const TO_ITS_LINE: [u8; 4] = [0x48, 0x83, 0xE1, 0xC0];
const DONE: [u8; 4] = [0x0F, 0xAE, 0xF8, 0xC3];
/// The rest of the function is no longer.
const LENGTH: usize = 48;

/// Whether `code`, which begins with [`TO_ITS_LINE`], does nothing but write back the lines from rcx up to rax, and ends.
fn is_only_the_loop(code: &[u8]) -> bool {
    let mut all = Decoder::with_ip(64, code, 0, DecoderOptions::NONE).into_iter().filter(|i| i.mnemonic() != Mnemonic::Nop);
    let mut next = || all.next().filter(|i| i.segment_prefix() == Register::None).unwrap_or_default();
    let (begins, line, on, ends, back, leaves) = (next(), next(), next(), next(), next(), next());
    let with = |i: &iced_x86::Instruction, what: Mnemonic, by: u64| {
        i.mnemonic() == what && i.op0_register() == Register::RCX && matches!(i.op1_kind(), OpKind::Immediate8to64 | OpKind::Immediate32to64) && i.immediate(1) == by
    };
    with(&begins, Mnemonic::And, 64u64.wrapping_neg())
        && line.code() == Code::Clwb_m8
        && (line.memory_base(), line.memory_index(), line.memory_displacement64()) == (Register::RCX, Register::None, 0)
        && with(&on, Mnemonic::Add, 64)
        && (ends.mnemonic(), ends.op0_register(), ends.op1_register()) == (Mnemonic::Cmp, Register::RCX, Register::RAX)
        && matches!(back.code(), Code::Jbe_rel8_64 | Code::Jbe_rel32_64)
        && back.near_branch_target() == line.ip()
        && leaves.code() == Code::Retnq
}

/// # Safety
/// The program of [`super::BUILD`] is mapped at `base` and nothing of it runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    let at = base + WRITE_BACK + BEHIND_FIRST;
    // SAFETY: by contract; the game's code goes on for far longer.
    if !is_only_the_loop(unsafe { std::slice::from_raw_parts(at as *const u8, LENGTH) }) {
        return Err(DetourError::OtherCode(at));
    }
    // SAFETY: as above; one instruction for two that fit into it, behind which the function returns as it did, with the same rax.
    unsafe { place::patch(at, &TO_ITS_LINE, &DONE) }
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    if crate::careful::new("SHIRAZ_SKIP_WRITE_BACK") {
        super::guard::install(blake3_hex, base, "SHIRAZ_SKIP_WRITE_BACK", "what a frame writes isn't written back line by line, for the card sees it as it is", put);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The loop, an instruction to a line.
    const LOOP: [&[u8]; 7] = [
        &TO_ITS_LINE,
        &[0x66, 0x0F, 0xAE, 0x31], // clwb [rcx]
        &[0x48, 0x83, 0xC1, 0x40], // add rcx, 64
        &[0x48, 0x39, 0xC1],       // cmp rcx, rax
        &[0x76, 0xF3],             // jbe
        &[0xC3],                   // ret
        &[0xCC; 16],
    ];

    fn with(at: usize, code: &[u8]) -> bool {
        let mut all = LOOP;
        all[at] = code;
        is_only_the_loop(&all.concat())
    }

    #[test]
    fn only_that_loop_is_left_out() {
        assert!(is_only_the_loop(&LOOP.concat()));
        assert!(with(0, &[0x48, 0x83, 0xE1, 0xC0, 0x0F, 0x1F, 0x40, 0x00]), "a gap before the loop");
        for (at, other) in [
            (0, &[0x48, 0x83, 0xE1, 0xE0][..]),       // lines of 32
            (1, &[0x66, 0x0F, 0xAE, 0x39]),           // clflushopt
            (1, &[0x66, 0x0F, 0xAE, 0x32]),           // [rdx]
            (2, &[0x48, 0x83, 0xC1, 0x20]),
            (3, &[0x48, 0x39, 0xD1]),                 // cmp rcx, rdx
            (4, &[0x72, 0xF3]),                       // jb
            (4, &[0x76, 0xF7]),                       // back to the add
            (5, &[0x0F, 0xAE, 0xF8, 0xC3]),           // a fence behind it
            (5, &[0x31, 0xC0, 0xC3]),                 // another answer
            (5, &[0xC2, 0x10, 0x00]),                 // ret 16
        ] {
            assert!(!with(at, other), "{at}: {other:02x?}");
        }
        assert!(!is_only_the_loop(&LOOP[..5].concat()) && !is_only_the_loop(&[]));
    }

    #[test]
    fn what_is_there_instead_keeps_the_answer() {
        let all: Vec<_> = Decoder::with_ip(64, &DONE, 0, DecoderOptions::NONE).into_iter().map(|i| i.code()).collect();
        assert_eq!(all, [Code::Sfence, Code::Retnq]);
    }
}
