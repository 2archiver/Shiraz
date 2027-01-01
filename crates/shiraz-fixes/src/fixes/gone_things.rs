//! Things that are gone when the title asks for them, and lists with no free place (`SHIRAZ_GONE_THINGS`, `SHIRAZ_FULL_LISTS`, `SHIRAZ_GIVEN_BACK`).
//!
//! Like [`super::known_faults`], but where a look before costs nothing and the fault itself comes too late to go on from, or never comes:
//!
//! - **Gone** (`SHIRAZ_GONE_THINGS`): a model, looks, a person, a vehicle, an object's table of functions, a description, a part something hangs on, a
//!   set of records, one of two bodies that met. The title uses what its lookup answers without a look, and ends where the answer is none. Each now goes
//!   the way the title has itself for none, or gets an empty record: a person or vehicle that is not there is one that is leaving already.
//! - **Full** (`SHIRAZ_FULL_LISTS`): two searches that go on to an empty place, which a full table does not have, so without end; and four places where
//!   a list with no room stops the title. The searches end where they began, and who asks is turned away and asks again, as the title does elsewhere.
//! - **Given back** (`SHIRAZ_GIVEN_BACK`): two threads went over the list of things given back at once and both freed the same one. One at a time now;
//!   who waits for 5 seconds goes on, and nobody waits after that.
//!
//! On by default: each acts only where the title would end, stand still or free something twice. Code that is not the one expected is left alone.
//!
//! The finds, the places and the instructions are VIcious Cycle 4.0's (BvtterFvcker, `cpp/app/titleguards.cpp`, GPL-3.0). Written again for Shiraz, and
//! held against theirs byte for byte by a test.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::time::{Duration, Instant};

use super::code::Code as Theirs;
use super::place;
use super::tables::CallSite;

/// What was missing, for the log.
#[derive(Clone, Copy)]
enum What {
    Object,
    Functions,
    Description,
    Part,
    Table,
    Link,
    Records,
    Fade,
    Body,
    Model,
    Looks,
    Leaving,
    Room,
}
const WHATS: [&str; 13] = [
    "objects that were gone",
    "objects without functions",
    "descriptions",
    "parts something hangs on",
    "searches of a full table",
    "ends of a chain",
    "sets of records",
    "looks to fade from",
    "bodies that met",
    "models",
    "looks",
    "people or vehicles",
    "places in a full list",
];
static TIMES: [AtomicU32; WHATS.len()] = [const { AtomicU32::new(0) }; WHATS.len()];

fn met(what: What) {
    TIMES[what as usize].fetch_add(1, Relaxed);
}

/// A piece of code that runs in the place of some of the title's: called there, so that the way back is on the stack until [`Piece::leave`], and a
/// `ret` goes on behind them.
#[derive(Default)]
struct Piece {
    bytes: Vec<u8>,
    /// Where the title is, and the first of the counts ([`TIMES`]).
    base: u64,
    counts: u64,
}

const JE: u8 = 0x74;
const JNE: u8 = 0x75;
const JBE: u8 = 0x76;
const JAE: u8 = 0x73;
const JS: u8 = 0x78;

impl Piece {
    fn op(&mut self, bytes: &[u8]) -> &mut Self {
        self.bytes.extend_from_slice(bytes);
        self
    }

    /// A short jump, to where [`Piece::here`] is told its number.
    fn jump(&mut self, on: u8) -> usize {
        self.op(&[on, 0]);
        self.bytes.len()
    }

    fn here(&mut self, from: usize) -> &mut Self {
        let far = self.bytes.len() - from;
        assert!(far <= 0x7F, "a short jump goes no further");
        self.bytes[from - 1] = far as u8;
        self
    }

    /// `lock inc` of a count; `rax` is lost, or kept.
    fn counted(&mut self, what: What, keep: bool) -> &mut Self {
        if keep {
            self.op(&[0x50]);
        }
        let at = self.counts + 4 * what as u64;
        self.op(&[0x48, 0xB8]).op(&at.to_le_bytes()).op(&[0xF0, 0xFF, 0x00]);
        if keep {
            self.op(&[0x58]);
        }
        self
    }

    /// The way back off the stack.
    fn leave(&mut self) -> &mut Self {
        self.op(&[0x48, 0x83, 0xC4, 0x08])
    }

    /// On in the title, with every register as it is.
    fn go(&mut self, rva: u64) -> &mut Self {
        let to = self.base + rva;
        self.op(&place::jump_to(to as usize))
    }

    fn ret(&mut self) -> &mut Self {
        self.op(&[0xC3])
    }
}

/// A place of the title's, what is there, and what runs there instead.
struct Place {
    rva: usize,
    old: Theirs,
    write: fn(&mut Piece),
}

/// Things taken apart one by one from a list: taking one apart can take others with it, and the title stops at one that went (`int3`). Out by the
/// function's own end, with 0.
fn object_gone(c: &mut Piece) {
    c.op(&[0x84, 0xC0]); // test al, al
    let gone = c.jump(JE);
    c.ret().here(gone).counted(What::Object, false).leave();
    c.op(&[0x31, 0xC0, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E]).ret(); // xor eax, eax; add rsp, 30h; pop rbx, rdi, rsi
}

/// A call through an object's table of functions: none of no object, or of one whose table is gone.
fn no_functions(c: &mut Piece) {
    c.op(&[0x48, 0x85, 0xC9]); // test rcx, rcx
    let object = c.jump(JE);
    c.op(&[0x48, 0x8B, 0x01, 0x48, 0x85, 0xC0]); // mov rax, [rcx]; test rax, rax
    let table = c.jump(JE);
    c.op(&[0xBA, 1, 0, 0, 0, 0xFF, 0x20]); // mov edx, 1; jmp [rax] (it returns behind the call)
    c.here(object).here(table).counted(What::Functions, false).ret();
}

/// The same where the call is the function's last step.
fn no_functions_at_the_end(c: &mut Piece) {
    c.op(&[0x48, 0x8B, 0x02, 0x48, 0x89, 0xD1, 0xBA, 1, 0, 0, 0, 0x48, 0x85, 0xC0]); // mov rax, [rdx]; mov rcx, rdx; mov edx, 1; test rax, rax
    let table = c.jump(JE);
    c.ret().here(table).counted(What::Functions, false).leave().ret();
}

/// A description (`rcx`) unpacked to `rdx`: an empty one of none, and out by the function's own end.
fn no_description(c: &mut Piece) {
    c.op(&[0x48, 0x85, 0xC9]); // test rcx, rcx
    let none = c.jump(JE);
    c.op(&[0x44, 0x0F, 0xB6, 0x49, 0x08]).ret(); // movzx r9d, byte [rcx+8]
    c.here(none).counted(What::Description, false).leave();
    c.op(&[0x31, 0xC0, 0x48, 0x89, 0x02, 0x48, 0x89, 0x42, 0x08, 0x48, 0x89, 0x42, 0x18]); // [rdx], [rdx+8], [rdx+18h] = 0
    c.op(&[0x5B, 0x5F, 0x5E, 0x41, 0x5E, 0x41, 0x5F]).ret();
}

/// The part of a skeleton a bone hangs on: without one, the title's own way for what came off.
fn part_gone(c: &mut Piece) {
    c.op(&[0x48, 0x85, 0xC0]); // test rax, rax
    let gone = c.jump(JE);
    c.op(&[0x48, 0x89, 0xC3, 0x48, 0x8B, 0x00, 0x31, 0xD2, 0x48, 0x89, 0xD9, 0xFF, 0x60, 0x48]); // rbx, rcx = it; edx = 0; jmp [[it]+48h]
    c.here(gone).counted(What::Part, false).leave().go(0x73_5BD8);
}

/// A search from group to group (`ecx`, of `edx` + 1, from the key in `ebp` on): once around, the key is not there.
fn full_table(c: &mut Piece) {
    let empty = c.jump(JNE);
    c.op(&[0x44, 0x8D, 0x41, 0x01, 0x41, 0x31, 0xE8, 0x41, 0x21, 0xD0]); // r8d = ((ecx + 1) ^ ebp) & edx
    let around = c.jump(JE);
    c.op(&[0xFF, 0xC1]).leave().go(0x1_C607); // inc ecx
    c.here(around).counted(What::Table, true).here(empty).leave().go(0x1_C665);
}

/// Another (`r10d`, of `r8d` + 1, from the key in `edx` past its low 7 bits).
fn another_full_table(c: &mut Piece) {
    c.op(&[0x41, 0xFF, 0xC2, 0x41, 0x89, 0xD3, 0x41, 0xC1, 0xEB, 0x07]); // inc r10d; r11d = edx >> 7
    c.op(&[0x45, 0x31, 0xD3, 0x45, 0x21, 0xC3]); // r11d = (r11d ^ r10d) & r8d
    let around = c.jump(JE);
    c.leave().go(0x73B1).here(around).counted(What::Table, true).leave().go(0x7404);
}

/// Two stretches side by side made one: the neighbours' links are written where there are neighbours (-1: none).
fn link_before(c: &mut Piece) {
    c.op(&[0x45, 0x85, 0xDB]); // test r11d, r11d
    let none = c.jump(JS);
    c.op(&[0x45, 0x89, 0xDB, 0x4F, 0x8D, 0x1C, 0x9B, 0x66, 0x42, 0x89, 0x4C, 0x98, 0x02]).ret(); // [rax + r11 * 20 + 2] = cx
    c.here(none).counted(What::Link, true).ret();
}
fn link_behind(c: &mut Piece) {
    c.op(&[0x85, 0xD2]); // test edx, edx
    let none = c.jump(JS);
    c.op(&[0x89, 0xD2, 0x48, 0x8D, 0x14, 0x92, 0x66, 0x89, 0x4C, 0x90, 0x06]).ret(); // [rax + rdx * 20 + 6] = cx
    c.here(none).counted(What::Link, true).ret();
}
fn link_over(c: &mut Piece) {
    c.op(&[0x4D, 0x89, 0xC8, 0x85, 0xC9]); // mov r8, r9; test ecx, ecx
    let none = c.jump(JS);
    c.op(&[0x89, 0xC9, 0x48, 0x8D, 0x0C, 0x89, 0x66, 0x89, 0x14, 0x88]).ret(); // [rax + rcx * 20] = dx
    c.here(none).counted(What::Link, true).ret();
}

/// A draw that was put down keeps the sets of records it draws with, and gives them back when it is thrown away: none of no set.
fn no_records(c: &mut Piece) {
    c.op(&[0x49, 0x8B, 0x46, 0x30, 0x31, 0xC9, 0x48, 0x85, 0xC0]); // rax = [r14+30h]; ecx = 0; test rax, rax
    let none = c.jump(JE);
    c.op(&[0x48, 0x8B, 0x48, 0x10]).ret(); // rcx = [rax+10h]
    c.here(none).counted(What::Records, false).ret();
}
fn no_records_back(c: &mut Piece) {
    c.op(&[0x48, 0x8B, 0x41, 0x28, 0x31, 0xC9, 0x48, 0x85, 0xC0]); // rax = [rcx+28h]; the same
    let none = c.jump(JE);
    c.op(&[0x48, 0x8B, 0x48, 0x30]).ret(); // rcx = [rax+30h]
    c.here(none).counted(What::Records, false).ret();
}

/// A thing's shadow fades with the thing, or with who carries it. Where that one has no looks it fades with nobody: on where all go that don't fade.
fn no_fade(c: &mut Piece) {
    c.op(&[0x45, 0x84, 0xFF, 0x4C, 0x0F, 0x44, 0xE3]); // test r15b, r15b; cmove r12, rbx
    c.op(&[0x49, 0x8B, 0x44, 0x24, 0x28, 0x48, 0x85, 0xC0]); // rax = [r12+28h]; test rax, rax
    let none = c.jump(JE);
    c.op(&[0x4C, 0x8D, 0xAF, 0xC4, 0, 0, 0]).ret(); // lea r13, [rdi+0C4h]
    c.here(none).counted(What::Fade, false).leave().go(0x8_F2CD);
}

/// The size of a level of a texture from where the one before it ends: the first has none before it, and the title read 8 GB away.
fn first_level(c: &mut Piece) {
    c.op(&[0x80, 0x7C, 0x24, 0x36, 0x00]); // cmp byte [rsp+36h], 0 (2Eh before the call)
    let out = c.jump(JE);
    c.op(&[0x45, 0x85, 0xF6]); // test r14d, r14d
    let first = c.jump(JE);
    c.op(&[0x45, 0x8D, 0x46, 0xFF, 0x66, 0x47, 0x2B, 0x4C, 0x47, 0x18]); // r9w -= [r15 + (r14 - 1) * 2 + 18h]
    c.here(out).ret();
    c.here(first).op(&[0x66, 0x45, 0x31, 0xC9]).ret(); // r9w = 0
}

/// Bodies that met, taken by several threads in turn: the walk to this thread's next pair ends where the chain does, also when more were counted.
fn pairs_end(c: &mut Piece) {
    c.op(&[0x66, 0x85, 0xED]); // test bp, bp
    let none = c.jump(JE);
    c.op(&[0x89, 0xC1, 0x44, 0x29, 0xF1]); // ecx = eax - r14d
    let there = c.jump(JBE);
    let next = c.bytes.len();
    c.op(&[0x0F, 0xB7, 0xD5, 0x48, 0x8D, 0x14, 0xD2, 0xC1, 0xE2, 0x04]); // edx = bp * 90h
    c.op(&[0x0F, 0xB7, 0x6C, 0x13, 0x4E, 0x66, 0x85, 0xED]); // ebp = word [rbx+rdx+4Eh]
    let ends = c.jump(JE);
    c.op(&[0xFF, 0xC9]); // dec ecx
    let on = c.jump(JNE);
    c.bytes[on - 1] = (next as i64 - on as i64) as i8 as u8;
    c.op(&[0x41, 0x89, 0xC6]).here(there).leave().go(0x57_3839); // r14d = eax
    c.here(none).here(ends).leave().go(0x57_386C);
}

/// Both bodies of such a pair (`r14`), looked up by number and turn: on without the pair where one is gone.
fn both_bodies(c: &mut Piece) {
    c.leave().op(&[0x4C, 0x89, 0x94, 0x24, 0xF0, 0, 0, 0, 0x45, 0x31, 0xE4]); // [rsp+0F0h] = r10; r12d = 0
    c.op(&[0x48, 0x85, 0xD2]); // test rdx, rdx
    let mut gone = vec![c.jump(JE)];
    c.op(&[0x44, 0x8B, 0x4A, 0x24, 0x4C, 0x8B, 0x5A, 0x28]); // r9d = how many; r11 = the bodies
    for second in [false, true] {
        if second {
            c.op(&[0x41, 0x8B, 0x06]); // eax = [r14]
        }
        c.op(&[0x0F, 0xB7, 0xC8, 0x44, 0x39, 0xC9]); // ecx = ax; cmp ecx, r9d
        gone.push(c.jump(JAE));
        c.op(&[0xC1, 0xE8, 0x10, 0xC1, 0xE1, 0x04, 0x66, 0x41, 0x39, 0x44, 0x0B, 0x08]); // the turn: eax >> 16 against [r11 + ecx * 16 + 8]
        gone.push(c.jump(JNE));
        c.op(if second { &[0x4D, 0x8B, 0x2C, 0x0B, 0x4D, 0x85, 0xED] } else { &[0x4D, 0x8B, 0x3C, 0x0B, 0x4D, 0x85, 0xFF] }); // r13 or r15 = it; test
        gone.push(c.jump(JE));
    }
    c.go(0x2F_EB95);
    for from in gone {
        c.here(from);
    }
    c.counted(What::Body, false).go(0x2F_F167);
}

/// The body a hit moves (`ecx`): its number is one there is.
fn body_hit(c: &mut Piece) {
    c.op(&[0x0F, 0xB7, 0xC1, 0x89, 0xCA, 0x3B, 0x46, 0x24]); // eax = cx; edx = ecx; cmp eax, [rsi+24h]
    let gone = c.jump(JAE);
    c.ret().here(gone).counted(What::Body, false).leave().go(0x51C_3539);
}

const GONE: &[Place] = &[
    Place { rva: 0x81_0BBE, old: Theirs::new(5, 0xeeec_b15a_7e6e_15d9), write: object_gone },
    Place { rva: 0x10_8234, old: Theirs::new(10, 0xd0ab_a09c_9b7b_6429), write: no_functions },
    Place { rva: 0x10_7D05, old: Theirs::new(11, 0x3569_792b_7073_d393), write: no_functions_at_the_end },
    Place { rva: 0x10_8557, old: Theirs::new(5, 0xa308_e217_5d2f_ca8f), write: no_description },
    Place { rva: 0x73_5A3B, old: Theirs::new(14, 0x2dfe_4560_722e_e53e), write: part_gone },
    Place { rva: 0xAD_5335, old: Theirs::new(13, 0xaf51_e934_d552_a9f2), write: link_before },
    Place { rva: 0xAD_5352, old: Theirs::new(11, 0xb74a_411f_bdde_f224), write: link_behind },
    Place { rva: 0xAD_5387, old: Theirs::new(13, 0xa002_fa2d_626c_7062), write: link_over },
    Place { rva: 0x4E4_E055, old: Theirs::new(8, 0x33e5_edad_cfab_9646), write: no_records },
    Place { rva: 0x4DD_1CC1, old: Theirs::new(8, 0x4cb8_ca3c_a0fb_ddec), write: no_records_back },
    Place { rva: 0x8_F25B, old: Theirs::new(19, 0x1ac2_f938_e43e_3645), write: no_fade },
    Place { rva: 0xF_D188, old: Theirs::new(17, 0xb305_8b4b_6d8c_99d5), write: first_level },
    Place { rva: 0x57_381C, old: Theirs::new(7, 0x7277_aff2_e966_e083), write: pairs_end },
    Place { rva: 0x2F_EB48, old: Theirs::new(6, 0xdc86_9e86_41ef_0b09), write: both_bodies },
    Place { rva: 0x51C_3608, old: Theirs::new(5, 0x7b17_ed30_b55d_3d2d), write: body_hit },
];
const FULL: &[Place] = &[
    Place { rva: 0x1_C654, old: Theirs::new(6, 0xf179_ee50_b88e_2ad5), write: full_table },
    Place { rva: 0x73FD, old: Theirs::new(5, 0xa63a_c33e_2de2_6bf3), write: another_full_table },
];

/// Where the title is, for the lookups.
static BASE: AtomicUsize = AtomicUsize::new(0);

/// Lookups by number (`edx` and the rest unused) whose answer is used without a look: of a model, of a thing's looks, of a person, of a vehicle.
const MODEL: CallSite = CallSite { rva: 0x62_5698, target: 0x4EF_6280 };
const LOOKS: CallSite = CallSite { rva: 0x542_FC04, target: 0x4E6_8150 };
const PERSON: CallSite = CallSite { rva: 0x24A_5EE9, target: 0x4E5_9150 };
const VEHICLES: [CallSite; 2] = [CallSite { rva: 0x236_3D47, target: 0x4DB_6340 }, CallSite { rva: 0x236_3D81, target: 0x4DB_6340 }];

fn found(lookup: &CallSite, number: u32) -> usize {
    // SAFETY: the title's own function of one number, with the number it was called with; the base is set before the calls are.
    unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(BASE.load(Relaxed) + lookup.target)(number) }
}

/// An empty record. The title reads it and sets a few bits in it, from any thread: nothing else has its address.
#[repr(C, align(16))]
struct Empty<const N: usize>([AtomicU32; N]);
static NO_MODEL: Empty<{ 0xC0 / 4 }> = Empty([const { AtomicU32::new(0) }; 0xC0 / 4]);
static NO_LOOKS: Empty<{ 0x1000 / 4 }> = Empty([const { AtomicU32::new(0) }; 0x1000 / 4]);
static LEAVING: Empty<{ 0x6B0 / 4 }> = Empty([const { AtomicU32::new(0) }; 0x6B0 / 4]);

extern "system" fn model(number: u32) -> usize {
    match found(&MODEL, number) {
        0 => {
            met(What::Model);
            NO_MODEL.0.as_ptr() as usize
        }
        it => it,
    }
}

extern "system" fn looks(number: u32) -> usize {
    match found(&LOOKS, number) {
        0 => {
            met(What::Looks);
            NO_LOOKS.0.as_ptr() as usize
        }
        it => it,
    }
}

/// The record of one that is leaving already, which is how the title has it leave one alone.
fn leaving() -> usize {
    LEAVING.0[0x14 / 4].store(1, Relaxed);
    LEAVING.0[0x6A0 / 4].store(0xA, Relaxed);
    met(What::Leaving);
    LEAVING.0.as_ptr() as usize
}

extern "system" fn person(number: u32) -> usize {
    match found(&PERSON, number) {
        0 => leaving(),
        it => it,
    }
}

extern "system" fn vehicle(number: u32) -> usize {
    match found(&VEHICLES[0], number) {
        0 => leaving(),
        it => it,
    }
}

/// A flag set on an object: none on no object. (`mov [rcx], dl; ret` and five bytes nobody runs.)
const FLAG: (usize, Theirs, [u8; 8]) = (0x43_B750, Theirs::new(8, FLAG_IS), [0x48, 0x85, 0xC9, 0x74, 0x02, 0x88, 0x11, 0xC3]);

/// Where a list with no room stops the title (`int3`), and the way out each has in the same function.
const TURNED_AWAY: [(usize, Theirs, &[u8]); 3] = [
    // xor eax, eax; jmp to the end
    (0x3E4_25DA, Theirs::new(10, NO_ROOM_IS[0]), &[0x31, 0xC0, 0xE9, 0xFF, 0x02, 0, 0, 0xCC, 0xCC, 0xCC]),
    // jmp 7 back
    (0x3E4_2A8D, Theirs::new(3, NO_ROOM_IS[1]), &[0xEB, 0xF7, 0xCC]),
    // xor ecx, ecx; jmp 23 back
    (0x515_566B, Theirs::new(8, NO_ROOM_IS[2]), &[0x31, 0xC9, 0xEB, 0xE5, 0xCC, 0xCC, 0xCC, 0xCC]),
];

const FLAG_IS: u64 = 0x358c_ade2_e0cb_d1dd;
const NO_ROOM_IS: [u64; 3] = [0x3b84_9943_03ec_6e0e, 0x7ad5_a21c_2d7d_5c48, 0xd49a_4e21_999e_ed2a];

/// Files asked for together: what asks has their names and how many they are.
#[repr(C)]
struct Wanted {
    names: usize,
    many: u32,
}
/// The pool the title notes each of them in, and where its address is.
#[repr(C)]
struct Pool {
    memory: usize,
    wide: u32,
    places: u32,
    taken: AtomicU32,
}
const NOTED_IN: usize = 0x98C_C210;
const ASKS: usize = 0x3E4_29C0;
const ASKS_IS: Theirs = Theirs::new(6, 0xd61a_03a0_d462_0581);
static ASK: AtomicUsize = AtomicUsize::new(0);
/// How many are being noted now, by all threads.
static COMING: AtomicU32 = AtomicU32::new(0);

/// In place of the function that asks for files: it stops the title in the middle of noting them where the pool is full. Counted before, and not asked
/// for where they don't fit; 0 is its own answer for "not now".
///
/// # Safety
/// Called by the title only, with that function's arguments.
unsafe extern "system" fn asks(wanted: *const Wanted, flags: u32, how: u32, now: u8) -> usize {
    // SAFETY: the title's, by contract.
    let many = unsafe { (*wanted).many };
    let all = COMING.fetch_add(many, AcqRel).saturating_add(many);
    // SAFETY: the title's word for the pool's address, 0 until it is made, and then the pool for good.
    let pool = unsafe { ((BASE.load(Relaxed) + NOTED_IN) as *const *const Pool).read_volatile().as_ref() };
    let fits = pool.is_none_or(|pool| all <= pool.places.saturating_sub(pool.taken.load(Acquire)));
    let made = if fits {
        // SAFETY: the title's function with the title's arguments.
        unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(*const Wanted, u32, u32, u8) -> usize>(ASK.load(Acquire))(wanted, flags, how, now) }
    } else {
        met(What::Room);
        0
    };
    COMING.fetch_sub(many, AcqRel);
    made
}

const GIVEN_BACK: usize = 0x9D_CAC0;
const GIVEN_BACK_IS: Theirs = Theirs::new(6, 0xfe94_e744_7ef0_8d04);
static GO_OVER: AtomicUsize = AtomicUsize::new(0);
/// The thread that goes over them, 0 for none; and how often another waited.
static INSIDE: AtomicU32 = AtomicU32::new(0);
static WAITED: AtomicU64 = AtomicU64::new(0);

/// One thread at a time goes over what was given back.
///
/// # Safety
/// Called by the title only.
unsafe extern "system" fn go_over() {
    static NO_MORE: AtomicBool = AtomicBool::new(false);
    // SAFETY: always sound.
    let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let alone = || INSIDE.compare_exchange(0, me, Acquire, Relaxed).is_ok();
    let mut mine = alone();
    if !mine && INSIDE.load(Relaxed) != me && !NO_MORE.load(Relaxed) {
        WAITED.fetch_add(1, Relaxed);
        let since = Instant::now();
        let mut turns = 0u32;
        while !mine && since.elapsed() < Duration::from_secs(5) {
            if turns < 64 { std::thread::yield_now() } else { std::thread::sleep(Duration::from_millis(1)) }
            turns += 1;
            mine = alone();
        }
        if !mine {
            NO_MORE.store(true, Relaxed);
            tracing::warn!("given back: a thread went over the things given back for 5 s; nobody waits for it any more in this run (SHIRAZ_GIVEN_BACK)");
        }
    }
    // SAFETY: the title's own function, stored as it was placed.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn()>(GO_OVER.load(Acquire))() };
    if mine {
        INSIDE.store(0, Release);
    }
}

/// Writes `places` in memory of their own and has the title call them. How many are in place.
///
/// # Safety
/// The title of [`super::BUILD`] is mapped at `base`, and none of its code runs yet.
unsafe fn put(base: usize, places: &[Place]) -> usize {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc, VirtualProtect};
    let pieces: Vec<Vec<u8>> = places.iter().map(|place| piece(place, base as u64, TIMES.as_ptr() as u64)).collect();
    let room: usize = pieces.iter().map(|piece| piece.len().next_multiple_of(16)).sum();
    // SAFETY: new memory of our own, for as long as the program runs, written before it can run and never after.
    let memory = unsafe { VirtualAlloc(std::ptr::null(), room, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) } as usize;
    if memory == 0 {
        return 0;
    }
    let mut at = memory;
    let starts: Vec<usize> = pieces
        .iter()
        .map(|piece| {
            let here = at;
            // SAFETY: inside `room`.
            unsafe { std::ptr::copy_nonoverlapping(piece.as_ptr(), here as *mut u8, piece.len()) };
            at += piece.len().next_multiple_of(16);
            here
        })
        .collect();
    let mut was = 0;
    // SAFETY: the memory above.
    if unsafe { VirtualProtect(memory as _, room, PAGE_EXECUTE_READ, &mut was) } == 0 {
        return 0;
    }
    let mut there = 0;
    for (place, start) in places.iter().zip(starts) {
        // SAFETY: whole instructions of this build that are entered at their first alone, compared by the call; what runs instead does what they did and
        // keeps the registers, or goes on where the title goes for nothing there. No title code runs yet.
        match unsafe { place::call_stub(base + place.rva, &place.old, &place::jump_to(start)) } {
            Ok(()) => there += 1,
            Err(e) => tracing::debug!("gone things: title+{:#x} stays as it is: {e}", place.rva),
        }
    }
    there
}

fn piece(place: &Place, base: u64, counts: u64) -> Vec<u8> {
    let mut piece = Piece { bytes: Vec::new(), base, counts };
    (place.write)(&mut piece);
    piece.bytes
}

/// Puts all in place in the title of build `blake3_hex` at `base`, but what its switch has turned off. Before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != super::BUILD {
        return;
    }
    BASE.store(base, Relaxed);
    let said = |what: &str, switch: &str, there: usize, of: usize| {
        if there == of { tracing::info!("hook: {what} ({switch})") } else { tracing::warn!("{what}: {there} of {of} places, the others are as the title has them ({switch})") }
    };
    if crate::careful::new("SHIRAZ_GONE_THINGS") {
        // SAFETY: this build's places, before its code runs. The calls name their functions, and what stands in for each takes and gives the same.
        let there = unsafe {
            let calls = [
                (&MODEL, model as *const () as usize),
                (&LOOKS, looks as *const () as usize),
                (&PERSON, person as *const () as usize),
                (&VEHICLES[0], vehicle as *const () as usize),
                (&VEHICLES[1], vehicle as *const () as usize),
            ];
            put(base, GONE)
                + calls.iter().filter(|(site, hook)| place::call_site(base + site.rva, &site.bytes(), *hook).is_ok()).count()
                + usize::from(place::patch(base + FLAG.0, &FLAG.1, &FLAG.2).is_ok())
        };
        said("what is gone when the game asks for it counts as gone", "SHIRAZ_GONE_THINGS", there, GONE.len() + 6);
    }
    if crate::careful::new("SHIRAZ_FULL_LISTS") {
        // SAFETY: as above. The three ways out are the functions' own, and go together with the count before them or not at all.
        let there = unsafe {
            let known = TURNED_AWAY.iter().all(|(at, old, _)| old.read(base + at).is_some()) && ASKS_IS.read(base + ASKS).is_some();
            let gates = known && place::detour(base + ASKS, &ASKS_IS, &[], asks as *const () as usize, &ASK).is_ok();
            put(base, FULL)
                + usize::from(gates)
                + if gates { TURNED_AWAY.iter().filter(|(at, old, new)| place::patch(base + at, old, new).is_ok()).count() } else { 0 }
        };
        said("a full list turns away what comes, and a search of one ends", "SHIRAZ_FULL_LISTS", there, FULL.len() + 1 + TURNED_AWAY.len());
    }
    if crate::careful::new("SHIRAZ_GIVEN_BACK") {
        // SAFETY: as above: whole instructions of a function without arguments or answer.
        let there = unsafe { place::detour(base + GIVEN_BACK, &GIVEN_BACK_IS, &[], go_over as *const () as usize, &GO_OVER) }.is_ok();
        said("one thread at a time goes over the things given back", "SHIRAZ_GIVEN_BACK", usize::from(there), 1);
    }
}

/// What was met since, for the log: when it is twice as much as the last time.
pub fn notice() -> Option<String> {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let times: Vec<u32> = TIMES.iter().map(|n| n.load(Relaxed)).collect();
    let (said, waited) = (SAID.load(Relaxed), WAITED.load(Relaxed));
    let n = times.iter().map(|&n| u64::from(n)).sum::<u64>() + waited;
    if n == said || n < 2 * said {
        return None;
    }
    SAID.store(n, Relaxed);
    let mut met: Vec<String> = times.iter().zip(WHATS).filter(|(n, _)| **n != 0).map(|(n, what)| format!("{what} {n}")).collect();
    if waited != 0 {
        met.push(format!("threads that waited to go over what was given back {waited}"));
    }
    Some(format!("gone things: the game went on where it would have ended or stood still: {}", met.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every piece is VIcious Cycle 4.0's, byte for byte (built from its source, for a title at 0x140000000 and a count at 0x1122334455667788).
    #[test]
    fn the_pieces_are_the_ones_they_come_from() {
        const THEIRS: [(usize, Theirs); 17] = [
            (0x81_0BBE, Theirs::new(32, 0x2ac3_4087_e5d6_f2b2)),
            (0x10_8234, Theirs::new(34, 0xbca7_6979_79fb_61fc)),
            (0x10_7D05, Theirs::new(35, 0x538c_b0d7_48de_7eb7)),
            (0x10_8557, Theirs::new(49, 0x3e85_3f24_1ad2_b13c)),
            (0x73_5A3B, Theirs::new(50, 0xe636_e336_ecb0_0718)),
            (0x1_C654, Theirs::new(67, 0xe096_d051_480b_bbc3)),
            (0x73FD, Theirs::new(69, 0xe8fa_9ccf_3ccc_3015)),
            (0xAD_5335, Theirs::new(35, 0x52d9_3baa_2ac3_69fe)),
            (0xAD_5352, Theirs::new(32, 0x8fa3_3898_8eee_4ea8)),
            (0xAD_5387, Theirs::new(34, 0x8aa3_5268_a1d5_07ec)),
            (0x4E4_E055, Theirs::new(30, 0xb759_a679_0ec5_2071)),
            (0x4DD_1CC1, Theirs::new(30, 0x7541_4531_896d_218b)),
            (0x8_F25B, Theirs::new(56, 0x4ce0_6a4d_153c_d5b3)),
            (0x57_381C, Theirs::new(75, 0x9006_28a5_87ad_ecb5)),
            (0x2F_EB48, Theirs::new(134, 0x3e09_03a6_5fd4_979a)),
            (0x51C_3608, Theirs::new(42, 0x92c5_09a4_c23a_7e19)),
            (0xF_D188, Theirs::new(28, 0x9723_a23e_3970_a8ac)),
        ];
        for place in GONE.iter().chain(FULL) {
            let of = THEIRS.iter().find(|(rva, _)| *rva == place.rva).unwrap().1;
            // (Each of theirs is made with one count for all: of the count's number in ours, its place among the others is taken off.)
            let same = (0..WHATS.len() as u64).any(|n| of.is(&piece(place, 0x1_4000_0000, 0x1122_3344_5566_7788 - 4 * n)));
            assert!(same, "title+{:#x}", place.rva);
        }
    }

    #[test]
    fn a_call_or_a_jump_fits_over_what_was_there() {
        for place in GONE.iter().chain(FULL) {
            assert!((5..=19).contains(&place.old.length()), "title+{:#x}", place.rva);
        }
        assert_eq!(FLAG.1.length(), FLAG.2.len());
        for (_, old, new) in TURNED_AWAY {
            assert_eq!(old.length(), new.len());
        }
        // The title's own calls, as its code has them.
        assert_eq!(MODEL.bytes(), [0xE8, 0xE3, 0x0B, 0x8D, 0x04]);
        assert_eq!(LOOKS.bytes(), [0xE8, 0x47, 0x85, 0xA3, 0xFF]);
        assert_eq!(PERSON.bytes(), [0xE8, 0x62, 0x32, 0x9B, 0x02]);
        assert_eq!(VEHICLES.map(|site| site.bytes()[1]), [0xF4, 0xBA]);
    }

    mod run {
        use super::super::super::guard::testing::Image;
        use super::*;

        fn placed(places: &[Place], title: &[(usize, &[u8])]) -> Image {
            let image = Image::new();
            for (at, bytes) in title {
                image.write(*at, bytes);
            }
            // SAFETY: code of this test, in memory of its own.
            assert_eq!(unsafe { put(image.base(), places) }, places.len());
            image
        }

        #[test]
        fn an_object_without_functions_is_passed_by_and_another_is_asked() {
            const AT: usize = 0x10_8234;
            // (what the title has there; then add rsp, 28h; ret, and before it sub rsp, 28h; jmp)
            let image = placed(&GONE[1..2], &[
                (AT - 0x20, &[0x48, 0x83, 0xEC, 0x28, 0xEB, 0x1A]),
                (AT, &[0x48, 0x8B, 0x01, 0xBA, 1, 0, 0, 0, 0xFF, 0x10, 0x48, 0x83, 0xC4, 0x28, 0xC3]),
            ]);
            extern "system" fn asked(object: *mut u64, with: u32) {
                // SAFETY: the test's object.
                unsafe { *object.add(1) += u64::from(with) };
            }
            // SAFETY: the code above, with the signature it is written for.
            let call: extern "system" fn(*mut u64) = unsafe { std::mem::transmute(image.base() + AT - 0x20) };
            let table = [asked as *const () as u64];
            let (mut whole, mut without) = ([table.as_ptr() as u64, 0], [0u64, 0]);
            let before = TIMES[What::Functions as usize].load(Relaxed);
            call(whole.as_mut_ptr());
            assert_eq!((whole[1], TIMES[What::Functions as usize].load(Relaxed) - before), (1, 0));
            call(without.as_mut_ptr());
            call(std::ptr::null_mut());
            assert_eq!((without[1], TIMES[What::Functions as usize].load(Relaxed) - before), (0, 2));
        }

        #[test]
        fn a_link_to_nowhere_is_not_written() {
            const AT: usize = 0xAD_5352;
            // mov rax, r8; xchg rcx, rdx ... the title's: edx the entry, cx what is written, rax the entries.
            let image = placed(&GONE[6..7], &[
                (AT - 0x10, &[0x4C, 0x89, 0xC0, 0xEB, 0x0B]), // mov rax, r8; jmp AT
                (AT, &[0x89, 0xD2, 0x48, 0x8D, 0x14, 0x92, 0x66, 0x89, 0x4C, 0x90, 0x06, 0xC3]),
            ]);
            // SAFETY: as above.
            let write: extern "system" fn(u16, i32, *mut u16) = unsafe { std::mem::transmute(image.base() + AT - 0x10) };
            let mut entries = [0u16; 30];
            write(7, 2, entries.as_mut_ptr());
            assert_eq!((entries[23], entries.iter().filter(|&&n| n != 0).count()), (7, 1));
            write(9, -1, entries.as_mut_ptr());
            assert_eq!(entries.iter().filter(|&&n| n != 0).count(), 1);
        }

        #[test]
        fn other_code_is_left_alone() {
            let image = Image::new();
            image.write(GONE[0].rva, &[0x90; 16]);
            // SAFETY: as above.
            assert_eq!(unsafe { put(image.base(), &GONE[..1]) }, 0);
            assert_eq!(image.read(GONE[0].rva, 16), [0x90; 16]);
        }
    }
}
