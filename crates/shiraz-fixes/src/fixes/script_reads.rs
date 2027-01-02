//! A script that reads, copies or writes through nothing goes on (Series X 1.0.2.1). On unless `SHIRAZ_SCRIPT_READS=0`.
//!
//! The title's script interpreter goes by addresses its scripts hold and does not look whether there is one. A script that starts while a save or a
//! mission loads can hold that of something that is not there yet, or no longer, and the game then ended (+0x3de5030, +0x3de527d, +0x3de915c and
//! +0x3de6491 in players' reports).
//!
//! - A read whose value goes on the script's stack and nowhere else ([`READS`]) gives 0, as if the memory were there and empty. Two kinds compare a
//!   number with a list's length: with 0 for that, the interpreter takes its own way for "no such entry".
//! - A copy of a few bytes onto the script's stack ([`COPIES`]) leaves zeros there.
//! - A number written to a field of an object that is not there is written nowhere.
//!
//! Nothing of the engine's own goes on with such a 0. Everything else the interpreter does through nothing stays a crash, and so does a place that
//! comes back without the script getting on. [`known_faults`](super::known_faults)' handler asks [`recover`].
//!
//! The reads' places are from the Coroq contributors, the reads' bytes as LarpCity has them (`empty_reads.rs`), the copies from Mandy
//! (`script_reads.rs`), the writes from Darner (`script_null.rs`); all GPL-3.0-or-later.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::known_faults::{diagnostic_read, gets_on};

const SWITCH: &str = "SHIRAZ_SCRIPT_READS";
/// Windows maps nothing in a process's first 64 KiB.
const NOTHING_BELOW: usize = 0x1_0000;

/// The interpreter's reads: the instruction, and where it stands.
const READS: &[(&[u8], &[usize])] = &[
    (&[0x8b, 0x12], &[0x3de_5030]),
    (&[0x0f, 0xb6, 0x12], &[0x3de_45d8]),
    (&[0x0f, 0xb7, 0x12], &[0x3de_4ae7]),
    (&[0x0f, 0xbe, 0x12], &[0x3de_4412]),
    (&[0x0f, 0xbf, 0x12], &[0x3de_475c]),
    (&[0x48, 0x8b, 0x12], &[0x3de_5553]),
    (&[0x3b, 0x4a, 0x08], &[0x3de_52cb]),
    (&[0x3b, 0x50, 0x08], &[0x3de_27ee, 0x3de_29d2, 0x3de_2c30, 0x3de_2f54, 0x3de_39f1, 0x3de_9530]),
    (&[0x8b, 0x52, 0x08], &[0x3de_915c, 0x3de_916c]),
    (&[0x8b, 0x04, 0x10], &[0x3de_683b]),
    (&[0x8b, 0x0c, 0x11], &[0x3de_3655, 0x3de_4797]),
    (&[0x0f, 0xb6, 0x0c, 0x11], &[0x3de_2b48, 0x3de_39b5]),
    (&[0x0f, 0xb7, 0x0c, 0x11], &[0x3de_312e, 0x3de_6dc8]),
    (&[0x0f, 0xbe, 0x0c, 0x11], &[0x3de_2963, 0x3de_61cd]),
    (&[0x0f, 0xbf, 0x0c, 0x11], &[0x3de_2dd7, 0x3de_508d]),
    (&[0x48, 0x8b, 0x04, 0x10], &[0x3de_6899]),
    (&[0x48, 0x8b, 0x0c, 0x11], &[0x3de_460a, 0x3de_5401]),
    (&[0x8b, 0x44, 0x10, 0x08], &[0x3de_62ca]),
    (&[0x8b, 0x4c, 0x11, 0x08], &[0x3de_298c, 0x3de_6d94]),
    (&[0x8b, 0x4c, 0x11, 0x18], &[0x3de_53eb]),
    (&[0x0f, 0xb6, 0x4c, 0x11, 0x08], &[0x3de_527d, 0x3de_8e27]),
    (&[0x0f, 0xb6, 0x4c, 0x11, 0x18], &[0x3de_49a5]),
    (&[0x0f, 0xb7, 0x4c, 0x11, 0x08], &[0x3de_792b, 0x3de_9724]),
    (&[0x0f, 0xb7, 0x4c, 0x11, 0x18], &[0x3de_4f10]),
    (&[0x0f, 0xbe, 0x4c, 0x11, 0x08], &[0x3de_64b2, 0x3de_8a50]),
    (&[0x0f, 0xbe, 0x4c, 0x11, 0x18], &[0x3de_498e]),
    (&[0x0f, 0xbf, 0x4c, 0x11, 0x08], &[0x3de_45c6, 0x3de_922e]),
    (&[0x0f, 0xbf, 0x4c, 0x11, 0x18], &[0x3de_4ad5]),
    (&[0x48, 0x8b, 0x44, 0x10, 0x08], &[0x3de_531d]),
    (&[0x48, 0x8b, 0x4c, 0x11, 0x08], &[0x3de_2b7b, 0x3de_5770]),
    (&[0x48, 0x8b, 0x4c, 0x11, 0x18], &[0x3de_591f]),
];
/// How many bytes an instruction of them has at the most.
const LONGEST: usize = 6;

/// The interpreter's copies onto the script's stack: from where on the call of each is looked for, and up to where it ends at the most.
const COPIES: [(usize, usize); 2] = [(0x3de_6489, 0x3de_6491), (0x3de_78fc, 0x3de_7913)];
/// Where each goes on behind its call, 0 where none was found.
static BEHIND: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// The most a script's instruction copies: its count has 16 bits.
const MOST_COPIED: u64 = 0xffff;

/// The interpreter's own code.
const INTERPRETER: std::ops::Range<usize> = 0x3de_2550..0x3de_9bab;

/// Where the known image is, 0 without it or switched off.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Answers so far: reads, copies, writes; the places given up, and the place of the last answer.
static ANSWERED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static GIVEN_UP: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicUsize = AtomicUsize::new(0);

/// What an instruction of [`READS`] does: the register it is about (0 `rax`, 1 `rcx`, 2 `rdx`), and whether it only compares it.
fn about(code: &[u8]) -> (u8, bool) {
    let code = if code[0] == 0x48 { &code[1..] } else { code };
    let (compares, address) = match code[0] {
        0x0f => (false, code[2]),
        opcode => (opcode == 0x3b, code[1]),
    };
    (address >> 3 & 7, compares)
}

/// The flags a compare sets, and those of a compare of `number` with 0: nothing is borrowed and nothing overflows.
const COMPARED: u32 = 0x8d5;
fn compared_with_zero(number: u32) -> u32 {
    u32::from((number as u8).count_ones().is_multiple_of(2)) << 2 | u32::from(number == 0) << 6 | (number >> 31) << 7
}

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    diagnostic_read(at, &mut bytes).then_some(bytes)
}

fn word(at: usize) -> Option<usize> {
    read(at).map(usize::from_le_bytes)
}

/// Whether `fault` is a read (or a write) by the instruction at hand where Windows maps nothing.
fn through_nothing(fault: &EXCEPTION_RECORD, ctx: &CONTEXT, writes: bool) -> bool {
    fault.ExceptionCode == EXCEPTION_ACCESS_VIOLATION
        && fault.ExceptionFlags == 0
        && fault.NumberParameters == 2
        && fault.ExceptionInformation[0] == usize::from(writes)
        && fault.ExceptionInformation[1] < NOTHING_BELOW
        && fault.ExceptionAddress as usize == ctx.Rip as usize
}

/// Where the first call in `code` ends: a direct one or one through a pointer.
fn first_call(code: &[u8]) -> Option<usize> {
    use iced_x86::{Decoder, DecoderOptions, Mnemonic};
    let mut behind = 0;
    for i in Decoder::new(64, code, DecoderOptions::NONE).iter() {
        if i.is_invalid() {
            return None;
        }
        behind += i.len();
        match i.mnemonic() {
            Mnemonic::Call => return Some(behind),
            Mnemonic::Ret | Mnemonic::Jmp => return None,
            _ => {}
        }
    }
    None
}

/// Answers from here on for the program of [`super::BUILD`] at `base`. Before any of its code runs.
pub(super) fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != super::BUILD || base == 0 {
        return;
    }
    if !crate::careful::new(SWITCH) {
        tracing::info!("script reads: a script that reads through nothing ends the game as it would ({SWITCH}=0)");
        return;
    }
    let known = READS.iter().all(|(code, places)| {
        places.iter().all(|at| {
            let mut found = [0u8; LONGEST];
            diagnostic_read(base + at, &mut found[..code.len()]) && found[..code.len()] == **code
        })
    });
    if !known {
        tracing::warn!("script reads: the interpreter is not the one known; a script that reads through nothing ends the game");
        return;
    }
    for ((from, until), behind) in COPIES.iter().zip(&BEHIND) {
        let mut code = [0u8; 32];
        let code = &mut code[..until - from];
        let call = if diagnostic_read(base + from, code) { first_call(code) } else { None };
        behind.store(call.map_or(0, |call| from + call), Relaxed);
    }
    BASE.store(base, Relaxed);
    let places: usize = READS.iter().map(|(_, places)| places.len()).sum();
    tracing::info!("script reads: a script that reads, copies or writes through nothing goes on, at {places} reads and {} copies ({SWITCH})", BEHIND.iter().filter(|b| b.load(Relaxed) != 0).count());
}

/// For the exception handler: whether `ctx` now goes on past the fault. If not, nothing was changed.
pub(super) fn recover(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return false;
    }
    let before = *ctx;
    let Some((kind, place)) = answer(base, fault, ctx) else {
        *ctx = before;
        return false;
    };
    // (A number no place of `known_faults` has: those go by their place in its table.)
    if !gets_on(place, Instant::now()) {
        GIVEN_UP.fetch_add(1, Relaxed);
        *ctx = before;
        return false;
    }
    LAST.store(place, Relaxed);
    ANSWERED[kind].fetch_add(1, Relaxed);
    true
}

/// Has `ctx` go on, if the fault is one of the three kinds: which, and where.
fn answer(base: usize, fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> Option<(usize, usize)> {
    if through_nothing(fault, ctx, true) {
        return left_out(base, fault, ctx).map(|place| (2, place));
    }
    if !through_nothing(fault, ctx, false) {
        return None;
    }
    if let Some(place) = zero(base, ctx) {
        return Some((0, place));
    }
    emptied(base, fault.ExceptionInformation[1], ctx).map(|place| (1, place))
}

fn zero(base: usize, ctx: &mut CONTEXT) -> Option<usize> {
    let place = (ctx.Rip as usize).checked_sub(base)?;
    let (code, _) = READS.iter().find(|(_, places)| places.contains(&place))?;
    let (register, compares) = about(code);
    let register = match register {
        0 => &mut ctx.Rax,
        1 => &mut ctx.Rcx,
        2 => &mut ctx.Rdx,
        _ => return None,
    };
    if compares {
        ctx.EFlags = ctx.EFlags & !COMPARED | compared_with_zero(*register as u32);
    } else {
        *register = 0;
    }
    ctx.Rip += code.len() as u64;
    Some(place)
}

/// A copy from nothing, in the C library's `memcpy` before it has read or changed anything: it keeps nothing on the stack and has its arguments where
/// they came until its first read. Where one is not so, this is none.
fn emptied(base: usize, address: usize, ctx: &mut CONTEXT) -> Option<usize> {
    let back = word(ctx.Rsp as usize)?;
    let place = back.checked_sub(base)?;
    let (to, from, count) = (ctx.Rax, ctx.Rdx, ctx.R8);
    let sound = place != 0
        && BEHIND.iter().any(|b| b.load(Relaxed) == place)
        && (1..=MOST_COPIED).contains(&count)
        && (from..from.checked_add(count)?).contains(&(address as u64))
        && from < NOTHING_BELOW as u64
        && to >= NOTHING_BELOW as u64;
    if !sound {
        return None;
    }
    const ZEROS: [u8; 256] = [0; 256];
    let mut done = 0;
    while done < count {
        let (some, mut written) = ((count - done).min(ZEROS.len() as u64) as usize, 0);
        // SAFETY: `ZEROS` has that many, and the system refuses an address that is none.
        let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), (to + done) as *const _, ZEROS.as_ptr().cast(), some, &mut written) };
        if ok == 0 || written != some {
            return None;
        }
        done += some as u64;
    }
    // As the library's copy returns: its first argument, behind the call.
    (ctx.Rax, ctx.Rip) = (to, back as u64);
    ctx.Rsp += 8;
    Some(place)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    RaxRdx,
    RdxR8,
    RcxR8,
}

/// The length of a step's `mov` of a number to `[object + field + n]`, `n`, and which registers hold the object and the field. (Not those that go on
/// to note where an object was written: that is by the address.)
fn field_write(b: [u8; 6]) -> Option<(u64, usize, Holds)> {
    let (opcode, near, far, holds) = match b {
        [0x88, ..] => (1, [0x0c, 0x10], [0x4c, 0x10], Holds::RaxRdx),
        [0x66, 0x42, 0x89, ..] => (3, [0x0c, 0x02], [0x4c, 0x02], Holds::RdxR8),
        [0x42, 0x89, ..] => (2, [0x0c, 0x02], [0x4c, 0x02], Holds::RdxR8),
        [0x4a, 0x89, ..] => (2, [0x14, 0x01], [0x54, 0x01], Holds::RcxR8),
        _ => return None,
    };
    let rest = &b[opcode..];
    if rest[..2] == near {
        return Some((opcode as u64 + 2, 0, holds));
    }
    let n = *rest.get(2)?;
    (rest[..2] == far && n < 0x80).then_some((opcode as u64 + 3, n.into(), holds))
}

/// Leaves out what a script writes to a field of an object that is not there.
fn left_out(base: usize, fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> Option<usize> {
    let place = (ctx.Rip as usize).checked_sub(base).filter(|at| INTERPRETER.contains(at))?;
    let (length, field, holds) = field_write(read(ctx.Rip as usize)?)?;
    let (object, index) = match holds {
        Holds::RaxRdx => (ctx.Rax, ctx.Rdx),
        Holds::RdxR8 => (ctx.Rdx, ctx.R8),
        Holds::RcxR8 => (ctx.Rcx, ctx.R8),
    };
    if object != 0 || index > 0xffff || fault.ExceptionInformation[1] != index as usize + field {
        return None;
    }
    // The object lies below what is written on the script's stack; the step takes both off by itself.
    let top = word(ctx.R13 as usize)?;
    if word(top.checked_sub(16)?) != Some(0) {
        return None;
    }
    ctx.Rip += length;
    Some(place)
}

/// What there is to say since the last time: the first eight, then each doubling.
pub(super) fn notice() -> Option<String> {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let [reads, copies, writes] = [0, 1, 2].map(|i: usize| ANSWERED[i].load(Relaxed));
    let (now, said) = (reads + copies + writes, SAID.load(Relaxed));
    if now <= said || (said >= 8 && now < 2 * said) {
        return None;
    }
    SAID.store(now, Relaxed);
    Some(format!(
        "script reads: scripts went on past something that is not there: {reads} reads and {copies} copies gave 0, {writes} writes left out, gave up \
         {} times; last at title+{:#x}. If a mission does not go on, load the last save",
        GIVEN_UP.load(Relaxed),
        LAST.load(Relaxed)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_AT: usize = 0x1_8000_0000;

    fn faulting(at: usize, writes: bool, address: usize) -> (EXCEPTION_RECORD, CONTEXT) {
        // SAFETY: numbers, pointers and arrays of bytes.
        let (mut fault, mut ctx): (EXCEPTION_RECORD, CONTEXT) = unsafe { std::mem::zeroed() };
        (fault.ExceptionCode, fault.NumberParameters) = (EXCEPTION_ACCESS_VIOLATION, 2);
        (fault.ExceptionInformation[0], fault.ExceptionInformation[1]) = (usize::from(writes), address);
        fault.ExceptionAddress = at as *mut _;
        ctx.Rip = at as u64;
        (fault, ctx)
    }

    /// Each instruction is what the decoder says it is: a load of the register it is about, or a compare of it with memory.
    #[test]
    fn the_reads_are_loads_and_compares_of_the_register_they_are_about() {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic, OpKind, Register};
        let mut places = 0;
        for (code, at) in READS {
            let i = Decoder::new(64, code, DecoderOptions::NONE).decode();
            let (register, compares) = about(code);
            assert_eq!(i.len(), code.len());
            assert_eq!((i.op0_kind(), i.op1_kind()), (OpKind::Register, OpKind::Memory));
            assert_eq!(i.op0_register().full_register(), [Register::RAX, Register::RCX, Register::RDX][usize::from(register)]);
            assert_eq!(i.mnemonic() == Mnemonic::Cmp, compares);
            assert!(compares || matches!(i.mnemonic(), Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsx));
            assert!(at.iter().all(|at| INTERPRETER.contains(at)));
            places += at.len();
        }
        assert_eq!(places, 49);
    }

    #[test]
    fn a_read_through_nothing_gives_0_and_any_other_is_left() {
        let (fault, mut ctx) = faulting(BASE_AT + 0x3de_527d, false, 0x2c);
        (ctx.Rcx, ctx.Rdx) = (0x7777, 0x24);
        assert_eq!(answer(BASE_AT, &fault, &mut ctx), Some((0, 0x3de_527d)));
        assert_eq!((ctx.Rcx, ctx.Rip as usize), (0, BASE_AT + 0x3de_527d + 5));
        // Another place, an address that may be there, and a write.
        for (at, writes, address) in [(0x3de_527e, false, 0x2c), (0x3de_527d, false, NOTHING_BELOW), (0x3de_527d, true, 0x2c)] {
            let (fault, mut ctx) = faulting(BASE_AT + at, writes, address);
            assert_eq!(answer(BASE_AT, &fault, &mut ctx), None);
            assert_eq!(ctx.Rip as usize, BASE_AT + at);
        }
    }

    /// The branch behind is `jae`: a number is never below a length of 0.
    #[test]
    fn a_list_that_is_not_there_has_a_length_of_0() {
        for number in [0u32, 1, 3, 0x80, 0x8000_0000, u32::MAX] {
            let (fault, mut ctx) = faulting(BASE_AT + 0x3de_27ee, false, 8);
            (ctx.Rdx, ctx.EFlags) = (number.into(), 0x202 | COMPARED);
            assert!(answer(BASE_AT, &fault, &mut ctx).is_some());
            assert_eq!(ctx.Rdx, u64::from(number), "a compare changes nothing but the flags");
            let flags: u64;
            // SAFETY: a compare and the flags it leaves.
            unsafe { std::arch::asm!("cmp {n:e}, 0", "pushfq", "pop {f}", n = in(reg) number, f = out(reg) flags) };
            assert_eq!(ctx.EFlags & COMPARED, flags as u32 & COMPARED, "{number:#x}");
        }
    }

    #[test]
    fn a_copy_from_nothing_leaves_zeros_and_returns() {
        const BACK: usize = 0x3de_6491;
        BEHIND[0].store(BACK, Relaxed);
        let mut to = [7u8; 600];
        let stack = [BASE_AT + BACK, 5];
        let asked = |count: u64, from: u64, back: usize, to: &mut [u8; 600]| {
            let stack = [back, stack[1]];
            let (fault, mut ctx) = faulting(0x7ff0_0000_1000, false, 0x40);
            (ctx.Rax, ctx.Rdx, ctx.R8, ctx.Rsp) = (to.as_mut_ptr() as u64, from, count, stack.as_ptr() as u64);
            let went = answer(BASE_AT, &fault, &mut ctx);
            let on = (ctx.Rip as usize, ctx.Rsp - stack.as_ptr() as u64);
            (went, on)
        };
        for (count, from, back) in [(0, 0x40, stack[0]), (500, 0x41, stack[0]), (500, 0x40, stack[0] + 1)] {
            assert_eq!(asked(count, from, back, &mut to).0, None);
            assert_eq!(std::hint::black_box(to), [7; 600]);
        }
        assert_eq!(asked(500, 0x40, stack[0], &mut to), (Some((1, BACK)), (stack[0], 8)));
        let to = std::hint::black_box(to);
        assert!(to[..500].iter().all(|b| *b == 0) && to[500..].iter().all(|b| *b == 7));
    }

    #[test]
    fn what_is_written_to_an_object_that_is_not_there_is_left_out() {
        const AT: usize = 0x3de_5f4f;
        let image = [0x42u8, 0x89, 0x4c, 0x02, 0x08, 0xe9, 0, 0];
        let base = image.as_ptr() as usize - AT;
        let asked = |object: usize, rdx: u64, address: usize| {
            let stack = [7usize, object, 5];
            let top = [stack.as_ptr().wrapping_add(3) as usize];
            let (fault, mut ctx) = faulting(base + AT, true, address);
            (ctx.R13, ctx.R8, ctx.Rdx) = (top.as_ptr() as u64, 0x28, rdx);
            let went = answer(base, &fault, &mut ctx);
            std::hint::black_box((&stack, &top));
            (went, ctx.Rip as usize - base - AT)
        };
        assert_eq!(asked(0, 0, 0x30), (Some((2, AT)), 5));
        assert_eq!(asked(0, 0, 0x31).0, None, "another address");
        assert_eq!(asked(0, 0x1000, 0x30).0, None, "an object that is there");
        assert_eq!(asked(1, 0, 0x30).0, None, "a stack that has one");
    }

    #[test]
    fn a_call_is_found_by_its_end() {
        assert_eq!(first_call(&[0x48, 0x89, 0xC1, 0xE8, 1, 2, 3, 4]), Some(8));
        assert_eq!(first_call(&[0x48, 0x89, 0xC1, 0xFF, 0x15, 1, 2, 3, 4, 0x90]), Some(9));
        assert_eq!(first_call(&[0xC3, 0xE8, 1, 2, 3, 4]), None);
        assert_eq!(first_call(&[0x48, 0x89, 0xC1]), None);
    }
}
