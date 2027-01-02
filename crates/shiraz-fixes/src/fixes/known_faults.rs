//! Places where the title's own code reads through nothing, or stops itself, on a PC and not on the console, and goes
//! on with an answer the title has itself for "there is none" (Series X 1.0.2.1). On unless `SHIRAZ_FAULT_GUARD=0`;
//! `SHIRAZ_FAULT_GUARD_SKIP` names those to leave alone.
//!
//! Most are a lookup whose result is tested everywhere but at one place, and an object that another thread takes away
//! between the question and the use. On the console the threads keep other times, and freed memory keeps what it held.
//!
//! Nothing of the title is written, and nothing is done before the fault itself: the exception handler finds the
//! place in [`PLACES`], compares the title's code as it stands, the register that holds nothing and the address read,
//! and changes registers alone. Anything else stays a crash and is reported as one, and so is a place that comes back
//! without the title getting on. The handler only counts; [`notice`] has another thread say it.
//!
//! From Mandy classic 2.2.6 (`crates/leonida-loader/src/title_faults.rs`, GPL-3.0-or-later), whose handler of crashes asks it; here it has one of its own,
//! before all others, so that both renderers have the same. Twelve places more, a vehicle without its items, a part and a junction that are gone, are from
//! its 2.2.7 (8aa5ec8e3, 56024e93f, d12057681).

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::code::Code;
use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_BREAKPOINT};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, EXCEPTION_RECORD, ReadProcessMemory,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;


type Register = fn(&mut CONTEXT) -> &mut u64;

fn rax(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.Rax
}

fn rcx(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.Rcx
}

fn rdx(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.Rdx
}

fn rdi(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.Rdi
}

fn r8(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.R8
}

fn r12(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.R12
}

fn r14(ctx: &mut CONTEXT) -> &mut u64 {
    &mut ctx.R14
}

/// The search among entities at its first read: its registers are still those it begins with, and it holds nothing yet.
fn search_begins(ctx: &CONTEXT) -> bool {
    (ctx.R15, ctx.Rbx, ctx.Rbp) == (0x40, 0, 0)
}

/// `N` bytes of the title's at `at`, if they can be read.
fn number<const N: usize>(at: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    diagnostic_read(at as usize, &mut bytes).then_some(bytes)
}

/// How far the title's image goes at the least: its tables of functions are in it.
const IMAGE: usize = 0xAC0_0000;

/// What is wrong at a place.
enum Fault {
    /// A read through `register`, which holds `holds` (what the title made of nothing), at `field` behind it.
    Reads { register: Register, holds: u64, field: u64 },
    /// The same where the register may hold either of these.
    ReadsEither { register: Register, holds: [u64; 2], field: u64 },
    /// The same with nothing in the register, and only where this is so.
    ReadsWhere { register: Register, field: u64, so: fn(&CONTEXT) -> bool },
    /// A read somewhere behind this register, which holds nothing.
    ReadsFrom(Register),
    /// The call of an object's second function (`[rax + 8]`), where `rax` is no table of the title's.
    NoTable,
    /// A stop of the title's own (`int3`).
    Stop,
    /// The same, where the head of a list of free contexts (`eax`) says there is none. (`rsi` tells the way there from
    /// another to the same stop.)
    NoneFree,
}

/// Bytes read in the place of an object that is not there, on a boundary any of the title's reads can ask for.
#[repr(C, align(64))]
struct Bytes([f32; 0x180 / 4]);

/// Bounds, least and most, that hold nothing.
static NO_ROOM: Bytes = {
    let mut bounds = [0.; 0x180 / 4];
    (bounds[0], bounds[1], bounds[2]) = (1., 1., 1.);
    (bounds[4], bounds[5], bounds[6]) = (-1., -1., -1.);
    Bytes(bounds)
};
static ZEROS: Bytes = Bytes([0.; 0x180 / 4]);

/// The part with a vehicle's items as the title makes it new, before it fills it in from the vehicle's model: memory set to 0,
/// and then what +0x32fc90 writes (the list at 0x320) and, called by it, +0xb9850 and +0xb98f0 (the rest). Of that, what the
/// title reads where it gets this one ([`Answer::AsNew`]), and 0 for the rest.
#[repr(C, align(64))]
struct Items([u32; 0x330 / 4]);
static NEW_ITEMS: Items = {
    let mut items = [0; 0x330 / 4];
    items[0x64 / 4] = u32::MAX; // none of the looks its model has
    items[0x1a4 / 4] = 1000_f32.to_bits();
    Items(items)
};

/// How the title goes on.
enum Answer {
    /// At this place, `eax` with this in it where the title reads one there.
    At(usize, Option<u32>),
    /// At the first of these places if `eax` is 0, else at the second.
    ByAnswer(usize, usize),
    /// With the same read, of these bytes: the register then holds their address.
    Instead(&'static Bytes),
    /// With the same read, in [`NEW_ITEMS`]: as far into them as the register is behind nothing.
    AsNew,
    /// At this place, once the caller of the search for a name in a full set has been told that the name is not new.
    NameLeftOut(usize),
    /// At this place once this is so, which is asked for [`WAIT`] at the most; if it does not come, not at all.
    Wait { until: fn(&CONTEXT) -> bool, then: usize },
}

struct Place {
    /// Its name in `SHIRAZ_FAULT_GUARD_SKIP`; places of one cause share it.
    name: &'static str,
    /// The instruction that faults.
    at: usize,
    fault: Fault,
    answer: Answer,
    /// The code around the fault and where the title goes on.
    code: &'static [(usize, Code)],
    /// What happened, for the log.
    what: &'static str,
}

const fn reads(register: Register, field: u64) -> Fault {
    Fault::Reads { register, holds: 0, field }
}

const fn legs(at: usize, code: &'static [(usize, Code)]) -> Place {
    Place {
        name: "legs",
        at,
        fault: reads(rax, 0x28),
        answer: Answer::Instead(&ZEROS),
        code,
        what: "a character's shape was gone as its legs were set on the ground: height 0",
    }
}

/// A read of the part with a vehicle's items, which the title's lookup gives from 0x10 on: without one it gives 0x10.
const fn items(at: usize, field: u64, code: &'static [(usize, Code)], what: &'static str) -> Place {
    Place { name: "dirt", at, fault: Fault::Reads { register: rax, holds: 0x10, field }, answer: Answer::Instead(&ZEROS), code, what }
}

/// A read of that part as a vehicle's look is made and kept up, through a register that is `holds` behind where it would be.
const fn look(at: usize, register: Register, holds: u64, field: u64, code: &'static [(usize, Code)]) -> Place {
    let what = "a vehicle had not the part with its items as its look was asked for: as with a new one";
    Place { name: "look", at, fault: Fault::Reads { register, holds, field }, answer: Answer::AsNew, code, what }
}

/// Whether the parent in `rsi` has room for the object in `rdi` from its first matrix on: for this one frame its parts
/// then stand in a neighbour's place.
fn parent_has_room(ctx: &CONTEXT) -> bool {
    let room = |field: u64| number(ctx.Rsi + field).map(u32::from_le_bytes);
    if number(ctx.Rdi + 0x30) != Some([0xc_u8]) {
        return room(0x358).is_some_and(|room| room != 0);
    }
    let parts = number(ctx.Rdi + 0x110).map(u64::from_le_bytes).filter(|&parts| parts != 0);
    let count = parts.and_then(|parts| number(parts + 0x98)).map(u16::from_le_bytes);
    count.zip(room(0x364)).is_some_and(|(count, room)| u32::from(count) <= room)
}

const fn no_slot(at: usize, field: u64, code: &'static [(usize, Code)]) -> Place {
    Place {
        name: "slot",
        at,
        fault: Fault::ReadsWhere { register: r12, field, so: parent_has_room },
        answer: Answer::Instead(&ZEROS),
        code,
        what: "an object had no slot in its parent this frame: the first one",
    }
}

const PAIR: &[(usize, Code)] =
    &[(0x51c_350a, Code::new(38, 0xa2fe_3893_e16e_58ca)), (0x51c_3534, Code::new(17, 0x0c72_a106_9512_953b))];

/// What the head of the list of contexts has in its low half when none is free.
const NONE_FREE: u64 = 0x1_fffe;
const WAIT: Duration = Duration::from_secs(5);

/// Whether somebody asks for a kind who can take "none" for an answer. One cannot: who opens a pack registers the pack itself, makes an index of the
/// handle it gets back without a look, and writes there, outside of the array with "none". That one is known by where the lookup and its caller return
/// to: the title's code fixes both frames. (Mandy `d84b64cc7`)
fn none_is_an_answer(ctx: &CONTEXT) -> bool {
    /// How far behind the fault each returns to, and where on the stack that stands.
    const THE_PACK_ITSELF: [(u64, u64); 2] = [(0x38, 0x258_e252 - 0x56_edab), (0xc8, 0x1de_eaef - 0x56_edab)];
    !THE_PACK_ITSELF
        .iter()
        .all(|&(at, on)| number(ctx.Rsp.wrapping_add(at)).map(u64::from_le_bytes) == Some(ctx.Rip.wrapping_add(on)))
}

/// Whether the list of contexts of the pool in `rcx` has a free one now.
fn context_free(ctx: &CONTEXT) -> bool {
    let mut head = [0; 8];
    diagnostic_read((ctx.Rcx as usize).wrapping_add(0x20), &mut head)
        && u64::from_le_bytes(head) & 0xffff_ffff != NONE_FREE
}

/// A read of the way into a road junction, where the title has not looked whether the lookup found one.
const fn junction(at: usize, then: usize, code: &'static [(usize, Code)], what: &'static str) -> Place {
    Place { name: "junction", at, fault: reads(rax, 0x8c), answer: Answer::At(then, None), code, what }
}

/// A read of what is asked how fast it moves at a point: of an object of zeros the title says that it stands still. (Mandy a626b627b.)
const fn still(at: usize, field: u64, code: &'static [(usize, Code)]) -> Place {
    let what = "what was asked how fast it moves, as the ground under a wheel is, was gone: it stands still";
    Place { name: "still", at, fault: reads(r14, field), answer: Answer::Instead(&ZEROS), code, what }
}

static PLACES: [Place; 49] = [
    // What an object has of its own in one of the title's tables. The title asks by way of the object and has an answer for one that has nothing there,
    // which nearly all who ask look at; who asks for an object found by its number may come with none. (Mandy `5d09aae8b`)
    Place {
        name: "absent",
        at: 0x501_ee55,
        fault: reads(rcx, 0x58c),
        answer: Answer::At(0x501_ef2c, None),
        code: &[
            (0x501_ee50, Code::new(34, 0xbe29_c39d_6e0f_a50f)),
            (0x501_ef2c, Code::new(7, 0x820e_18a3_67db_85cf)),
            (0x501_eeae, Code::new(6, 0xad76_53aa_e1c4_d663)),
        ],
        what: "an object that was not there was asked for what it has in a table: nothing",
    },
    // A search among entities, as for each hit of an explosion or a shot. One of them has no model, and the search reads through it, as its first read: it
    // leaves by its own "none matches". (This and the next: Mandy's `script_guard.rs`)
    Place {
        name: "search",
        at: 0x4aa_d563,
        fault: Fault::ReadsWhere { register: r14, field: 8, so: search_begins },
        answer: Answer::At(0x4aa_d5e9, None),
        code: &[(0x4aa_d563, Code::new(9, 0x3bd4_e621_8ee8_7866)), (0x4aa_d5e9, Code::new(21, 0x8a61_714a_b8c6_6b6f))],
        what: "a search among the things in the world met one without a model: it does not match",
    },
    // Two questions in a row for a part of an object: the title looks whether there is one the first time alone, and the second time it was gone.
    Place {
        name: "twice",
        at: 0x19b_b7f5,
        fault: reads(rax, 0x9c),
        answer: Answer::At(0x19b_b7d1, None),
        code: &[(0x19b_b7c0, Code::new(59, 0x2ada_cffd_df3a_69d0))],
        what: "a part of an object went between two looks at it: as if it had none",
    },
    // The kind of a streamed object: three tables are asked for its number, and only the first two answers are tested.
    // Met at the end of the loading, on some PCs at every start. The caller asks a table with the kind; 255 is the one
    // number that table answers "none" for, and the caller then leaves by its own way out. (But for one caller.)
    Place {
        name: "kind",
        at: 0x56_edab,
        fault: Fault::ReadsWhere { register: rax, field: 0xe, so: none_is_an_answer },
        answer: Answer::At(0x56_edae, Some(0xff)),
        code: &[
            (0x56_eda1, Code::new(23, 0x6fbc_1b16_733c_4bdc)),
            (0x55a_ec90, Code::new(26, 0xb9f7_aff8_2f48_a7e7)),
        ],
        what: "a streamed object is in none of the three tables that know its kind: it has none",
    },
    // The size of such an object, asked of the same three tables. For one without a size the first two have the function answer 0, as it does here.
    // (After 4.1, with the next: Mandy `05a824376`, `de979ff8d`.)
    Place {
        name: "kind",
        at: 0x28c_debd,
        fault: reads(rax, 0xf),
        answer: Answer::Instead(&ZEROS),
        code: &[(0x28c_deb8, Code::new(13, 0x10f0_261d_d730_6937))],
        what: "a streamed object is in none of the three tables that know its size: 0",
    },
    // What an object hangs on, and that on another: as one of them moves or goes, the title goes up to the last and asks that one's object whether it
    // counts, without a look whether there still is one. With 0 the way up ends there and nothing is touched; what comes after does look.
    Place {
        name: "chain",
        at: 0x73_6546,
        fault: reads(rax, 0x1a),
        answer: Answer::Instead(&ZEROS),
        code: &[(0x73_6546, Code::new(4, 0x33f9_682b_7065_05d9))],
        what: "the last of the things that hang on each other had lost its object: the way up ends there",
    },
    // The ground under a character: the list of what the character touches is gone while its count is not yet 0. The
    // three searches in it answer as for a character that touches nothing.
    Place {
        name: "ground",
        at: 0x33a_e9a0,
        fault: reads(rcx, 0x8),
        answer: Answer::At(0x33a_e9d9, Some(0)),
        code: &[
            (0x33a_e999, Code::new(13, 0x0b10_2c3a_6d1e_63f9)),
            (0x33a_e9d3, Code::new(18, 0xe187_0399_b519_cbe2)),
        ],
        what: "a character's list of contacts was gone while its count was not: no ground",
    },
    Place {
        name: "ground",
        at: 0x33a_e356,
        fault: reads(rcx, 0x8),
        answer: Answer::At(0x33a_e309, Some(0)),
        code: &[
            (0x33a_e34f, Code::new(13, 0x0b10_2c3a_6d1e_63f9)),
            (0x33a_e304, Code::new(9, 0xe4c8_61e2_cf55_d2f1)),
        ],
        what: "a character's list of contacts was gone while its count was not: no ground",
    },
    Place {
        name: "ground",
        at: 0x33a_db05,
        fault: reads(rax, 0x30),
        answer: Answer::At(0x33a_dee9, None),
        code: &[
            (0x33a_daf5, Code::new(22, 0xbcf2_3255_4b55_43e0)),
            (0x33a_dee9, Code::new(11, 0x0949_e920_3832_50a2)),
        ],
        what: "a character's list of contacts was gone while its count was not: the first, as in an empty list",
    },
    // A search among the characters for one that is free: one just made has no tasks yet. It is not free.
    Place {
        name: "character",
        at: 0x4be_bb60,
        fault: reads(rax, 0x650),
        answer: Answer::At(0x4be_bbb1, None),
        code: &[
            (0x4be_bb55, Code::new(18, 0x4d38_6bf3_c7dc_3119)),
            (0x4be_bbb1, Code::new(13, 0x874a_5405_1e7e_2b41)),
        ],
        what: "a search for a free character met one that has no tasks yet: it is not free",
    },
    // Two short questions about a part of an entity, which is looked up and may not be there (any more). Without it they get
    // what an entity has that takes no part in either: the part is not active, and the character does not writhe.
    Place {
        name: "part",
        at: 0x69_af23,
        fault: reads(rax, 0x20),
        answer: Answer::At(0x69_af2a, Some(1)),
        code: &[(0x69_af10, Code::new(31, 0xb742_f129_6df3_a855))],
        what: "an entity was asked whether a part of it is inactive that it does not have: it is",
    },
    Place {
        name: "part",
        at: 0x44f_41a4,
        fault: reads(rax, 0xe5d),
        answer: Answer::At(0x44f_41af, Some(0)),
        code: &[(0x44f_4190, Code::new(40, 0x2edc_a7dc_b4d4_3e7f))],
        what: "a character was asked whether it writhes and had not the part that knows: it does not",
    },
    // The hash of the script's name that asks for it, where no script of the title's runs: a mod's host can ask so before the
    // world is there. 0 is what the title has for no name.
    Place {
        name: "nameless",
        at: 0x20f_36d9,
        fault: reads(rax, 0x2b8),
        answer: Answer::At(0x20f_36df, Some(0)),
        code: &[(0x20f_36c0, Code::new(37, 0x8a06_0e3a_bea3_3cbf))],
        what: "a script's name was asked for where no script ran: none",
    },
    // A walk over the rooms loaded, by their bounds: a place in the pool without its room. The bounds read instead are
    // those of nothing, their least past their most, which the title's next test passes over.
    Place {
        name: "interior",
        at: 0x50e_732e,
        fault: Fault::Reads { register: rax, holds: 0x70, field: 0 },
        answer: Answer::Instead(&NO_ROOM),
        code: &[(0x50e_7321, Code::new(41, 0x37a1_9d8a_6abf_e30f)), (0x50e_7610, Code::new(5, 0x8670_1411_c015_e3fc))],
        what: "a place in the pool of rooms had none: passed over",
    },
    // The legs of a character on uneven ground: how high its shape stands is read from the shape, which another thread
    // takes away while a character is put together anew. Six functions read it; without a shape it is 0. None of them
    // uses the register again.
    legs(0x202_1665, &[(0x202_1659, Code::new(17, 0xdfd3_8f8f_ed0c_8300))]),
    legs(0x340_a489, &[(0x340_a482, Code::new(12, 0x0de4_2586_d2b4_f8bc))]),
    legs(0xd_6458, &[(0xd_644c, Code::new(17, 0xd406_106a_73bd_30d8))]),
    legs(0xd_1823, &[(0xd_181c, Code::new(12, 0x0dff_a586_d2cc_99f4))]),
    legs(0xc_aa81, &[(0xc_aa76, Code::new(17, 0xcc0f_fa49_b339_4a33))]),
    legs(0x202_6fde, &[(0x202_6fd2, Code::new(17, 0xcb97_13ca_beac_2226))]),
    // Two fast bodies that may have met: one was taken away by another thread since the pair was noted. A pair that did
    // not meet is ended as it always is (its slot given back); of one that did, nothing is left to do.
    Place {
        name: "pair",
        at: 0x51c_3516,
        fault: reads(rdx, 0x156),
        answer: Answer::ByAnswer(0x51c_3534, 0x51c_3539),
        code: PAIR,
        what: "one of two fast bodies was gone before their meeting was worked out: no meeting",
    },
    Place {
        name: "pair",
        at: 0x51c_351f,
        fault: reads(r8, 0x156),
        answer: Answer::ByAnswer(0x51c_3534, 0x51c_3539),
        code: PAIR,
        what: "one of two fast bodies was gone before their meeting was worked out: no meeting",
    },
    // What was fixed to an object that broke in two goes over to its other half; one of the halves is gone already.
    // The title goes on to the next thing that was fixed to it.
    Place {
        name: "halves",
        at: 0x131_a8c5,
        fault: reads(rcx, 0),
        answer: Answer::At(0x131_ab2a, None),
        code: &[
            (0x131_a8c2, Code::new(12, 0xaa62_1d85_6bdd_61df)),
            (0x131_ab2a, Code::new(15, 0x5453_661f_fa67_a653)),
        ],
        what: "an object that broke was gone before what was fixed to it went over to its other half: left out",
    },
    Place {
        name: "halves",
        at: 0x131_a90e,
        fault: reads(rcx, 0),
        answer: Answer::At(0x131_ab2a, None),
        code: &[
            (0x131_a906, Code::new(11, 0xafdc_fee3_d693_4374)),
            (0x131_ab2a, Code::new(15, 0x5453_661f_fa67_a653)),
        ],
        what: "the other half of an object that broke was gone before what was fixed to it went over: left out",
    },
    // A queued job whose object was destroyed before its turn: its table of functions is no table. The title has a kind
    // of object it does not call there either; this one goes the same way.
    Place {
        name: "job",
        at: 0x27_efbe,
        fault: Fault::NoTable,
        answer: Answer::At(0x27_efc1, None),
        code: &[
            (0x27_efb1, Code::new(16, 0x500a_6b05_a3e9_1f2e)),
            (0x27_efc1, Code::new(11, 0x1f5b_4365_6c8f_5b4c)),
        ],
        what: "a queued job's object was destroyed before its turn: the job is left out",
    },
    // Stops of the title's own (`int3`), after which it goes on by itself where a debugger lets it.
    //
    // Its check for frames that take long: some slow ones in a row that no job explains, as where the card's memory is short. Nothing is wrong then. (Native
    // steps over it in its loader, too.)
    Place {
        name: "slow",
        at: 0x227_9daa,
        fault: Fault::Stop,
        answer: Answer::At(0x227_9dab, None),
        code: &[(0x227_9da5, Code::of(&[0xf6, 0xc3, 0x01, 0x74, 0x97, 0xcc, 0xeb, 0x94]))],
        what: "the game's own check for slow frames would have ended it: nothing was wrong",
    },
    // The world's paths for walkers are emptied while a piece of them is still loading or in use: the piece stays, as in
    // the two stores beside it, which look before they ask.
    Place {
        name: "paths",
        at: 0x1bb_686b,
        fault: Fault::Stop,
        answer: Answer::At(0x1bb_686c, None),
        code: &[
            (0x1bb_685e, Code::new(14, 0xbdce_55a8_7cff_f5c7)),
            (0x1bb_686c, Code::new(8, 0x6997_7fa9_61b8_61cf)),
        ],
        what: "a piece of the walkers' paths was still in use as they were emptied: it stays",
    },
    // A pool of the scripts' objects is taken down with some left in it. The title has cleared the pool's marks right
    // before it stops, and takes the pool down right after.
    Place {
        name: "scripts",
        at: 0x3dd_e8ad,
        fault: Fault::Stop,
        answer: Answer::At(0x3dd_e8ae, None),
        code: &[(0x3dd_e89c, Code::new(21, 0xc232_114e_57b0_9405))],
        what: "a pool of the scripts' objects still had some as the session ended: taken down all the same",
    },
    // The contexts of the frame's jobs are all taken: the title stops instead of waiting for one. The wait is here, and
    // the title then takes one as if it had just come. (`SHIRAZ_JOBPOOL_SCALE` gives it four times as many.)
    Place {
        name: "batch",
        at: 0x8f_67e7,
        fault: Fault::NoneFree,
        answer: Answer::Wait { until: context_free, then: 0x8f_660e },
        code: &[(0x8f_660e, Code::new(15, 0xf888_3876_4eeb_7d64)), (0x8f_67e7, Code::new(1, 0xaf64_814c_8603_04eb))],
        what: "the contexts of the frame's jobs were all taken: waited for one",
    },
    // The table of what a frame draws, looked in before it is made: no table, so nothing is found. (Where the table is
    // there and the entry is not, `SHIRAZ_LIST_SEARCH` has the search end.)
    Place {
        name: "table",
        at: 0x50e_b81a,
        fault: Fault::ReadsFrom(rdx),
        answer: Answer::At(0x50e_b910, None),
        code: &[
            (0x50e_b80f, Code::new(27, 0xe6b4_cc97_ae96_7ce1)),
            (0x50e_b910, Code::new(17, 0xa8cb_c5f5_ec1e_4f4e)),
        ],
        what: "the table of what the frame draws was not made yet: nothing found",
    },
    // Each frame one job notes the slot of every object in its parent's matrices, and later jobs look it up. The title
    // reads it unchecked for an object that is not in the list.
    no_slot(0x4f1_3bad, 4, &[(0x4f1_3b91, Code::new(34, 0x1798_756d_67d2_e669))]),
    no_slot(0x4f1_4120, 6, &[(0x4f1_4116, Code::new(16, 0xe873_8a17_9c3b_8d94))]),
    // A small set of names is full (27): the title stops. Its callers go on to their next name if this one is not new.
    Place {
        name: "names",
        at: 0x2b2_258f,
        fault: Fault::Stop,
        answer: Answer::NameLeftOut(0x2b2_26f6),
        code: &[(0x2b2_258f, Code::new(12, 0x6752_85fa_4bcc_cdfc)), (0x2b2_26f6, Code::new(13, 0x26d5_d98e_3dcc_2cd5))],
        what: "a set of names was full: the name is left out",
    },
    // The scripts' collector marks what is still in use. An object whose first word is empty, or has nothing but the mark (2) for which the function
    // leaves by its other way, has no kind to look up: it leaves here too.
    Place {
        name: "collector",
        at: 0x6e_03db,
        fault: Fault::ReadsEither { register: rax, holds: [0, 2], field: 8 },
        answer: Answer::At(0x6e_039a, None),
        code: &[
            (0x6e_03db, Code::new(4, 0xcabe_17da_68a2_95a4)),
            (0x6e_039a, Code::new(17, 0xd3ea_d9d8_62df_e0a1)),
        ],
        what: "the scripts' collector met an object without a kind: passed over",
    },
    // A thread shares its work on moving bodies with others, and its own part can end the sharing and take away what is shared before one of them has
    // begun. That one leaves as the title has it leave who comes when the work is over, and takes back what it had counted until here.
    Place {
        name: "helper",
        at: 0x4ba_e4fb,
        fault: reads(rdi, 0x170),
        answer: Answer::At(0x4ba_e5ff, None),
        code: &[
            (0x4ba_e4fb, Code::new(6, 0xaca6_f1d6_93cf_154c)),
            (0x4ba_e5ff, Code::new(6, 0x9397_ec04_b950_36fa)),
        ],
        what: "a thread came to help with moving bodies when that work was over and gone: it leaves again",
    },
    // The dirt on a vehicle. How it lies is left to chance, which begins at a number of the part with the vehicle's items,
    // and whether the vehicle gets any is asked of what that part names. The title reads both without a look whether there
    // is such a part. (A caller of it does look, for a use of its own, and goes on to here without one.) With 0 chance
    // begins at 1, which is what the title makes of a 0 there, and the title takes its own way for a vehicle that gets no
    // dirt: once as the dirt is made, and once as it is put on, right after. None of the three uses the register again.
    // (A vehicle that has the part is asked for it a second time. Should it be gone by then, 0 is no answer, for the title
    // reads through what it finds there: that stays a crash.)
    items(
        0x96_79b9,
        0x1c,
        &[(0x96_79b4, Code::new(21, 0x09d5_af8a_5123_2581))],
        "a vehicle had not the part with its items as its dirt was made: chance begins at 0",
    ),
    items(
        0x96_7af3,
        0x10,
        &[(0x96_7aee, Code::new(12, 0xc4ae_8afa_a933_2d19))],
        "a vehicle had not the part with its items as its dirt was made: it gets none",
    ),
    items(
        0x96_7c4e,
        0x10,
        &[(0x96_7c49, Code::new(12, 0x42f9_3310_7095_5756))],
        "a vehicle had not the part with its items as dirt was put on it: it gets none",
    ),
    // The look of such a vehicle. No report names these four. The first two follow for the same vehicle on one of the ways to the three above, where
    // the title makes its look right after its dirt; the last two read the part as the title keeps the look up, and whether it does that for such a
    // vehicle is not known. As the look is made the title takes some numbers of the part over, and leaves that out where it has no vehicle at all: so
    // it does here, and what was there before stays. The others find the part as the title makes it new: nothing named in it, none of its model's
    // looks, an empty list. The third goes on through the register to the function called next, which leaves at once for "none". (0 in the three
    // above is what a new part has there, too.) Other reads of the part stay a crash, as +0x37d850, +0x1f7f95d, +0x967b01 and +0x967c5c.
    Place {
        name: "look",
        at: 0x82_d167,
        fault: Fault::Reads { register: rdx, holds: 0x10, field: 0x54 },
        answer: Answer::At(0x82_d215, None),
        code: &[(0x82_d160, Code::new(10, 0x3c01_2317_8c5c_e6a5)), (0x82_d215, Code::new(12, 0x865e_42be_bd9c_4dcf))],
        what: "a vehicle had not the part with its items as its look was made: as it was before",
    },
    look(0x374_bb68, rdi, 0x10, 0x10, &[(0x374_bb63, Code::new(14, 0x546d_5a6d_b2c1_37e0))]),
    look(0x1d_b5c5, rcx, 0x60, 0x144, &[(0x1d_b5c0, Code::new(19, 0xe7d5_c515_048c_7cd4))]),
    look(0x4e6_80f7, rax, 0, 0x324, &[(0x4e6_80f2, Code::new(18, 0xee10_3957_43aa_17fe))]),
    // A walk over the parts of an object. The title looks whether a part is there for its first question and then reads what the part belongs to all the same.
    // Met right after a teleport out of a fight. It goes on to the next part, as where the part belongs to nothing.
    Place {
        name: "gone",
        at: 0xf4_e711,
        fault: reads(rax, 0x58),
        answer: Answer::At(0xf4_e887, None),
        code: &[
            (0xf4_e6ed, Code::new(39, 0x8082_ea3b_1b2b_cc2f)),
            (0xf4_e887, Code::new(11, 0x807d_ae4b_6e30_63a6)),
        ],
        what: "a part of an object was gone as the title went through them: the next one",
    },
    // How far a vehicle is from the junction it drives to, and when it will be there. The way into the junction is looked up, and is none once the junction
    // is no longer loaded, as after the player was put somewhere else. Others who ask look at the answer; this function reads it at once, at four places. The
    // first is about the time alone, which stays as the title set it at the start, and the distance is right. The next two leave by its "not known". The last
    // goes where the function itself goes for a vehicle that has no way in.
    junction(
        0x4f4_a401,
        0x4f4_a419,
        &[(0x4f4_a3e3, Code::new(54, 0xaf6f_dd43_f9a4_feec)), (0x4f4_a419, Code::new(5, 0xa239_e021_3023_331d))],
        "a vehicle's junction was gone as the time to it was worked out: no time",
    ),
    junction(
        0x4f4_a598,
        0x4f4_a4a3,
        &[(0x4f4_a593, Code::new(56, 0x2d84_589a_31a3_2e09)), (0x4f4_a4a3, Code::new(4, 0x2b8f_63ee_33d5_a5df))],
        "a vehicle's junction was gone as the way to it was worked out: not known",
    ),
    junction(
        0x4f4_a5bb,
        0x4f4_a4a3,
        &[(0x4f4_a593, Code::new(56, 0x2d84_589a_31a3_2e09)), (0x4f4_a4a3, Code::new(4, 0x2b8f_63ee_33d5_a5df))],
        "a vehicle's junction was gone as the time to it was worked out: not known",
    ),
    junction(
        0x4f4_a603,
        0x4f4_a742,
        &[(0x4f4_a5ee, Code::new(55, 0xacb3_67ff_494c_009a)), (0x4f4_a742, Code::new(7, 0x5236_6b1c_4c91_b3f1))],
        "a vehicle's junction was gone as the vehicle set out for it: as one without a way in",
    ),
    // How fast something moves at a point, which a vehicle asks of the ground under each wheel. It looks the ground up several times and tests all but the
    // last look, before which another thread may let the ground go. An object of zeros is fixed to nothing, is no part of another and has no body: the title
    // then answers 0 by its own way, as for ground that does not move, and gives back the lock it took right before the first of the two reads. The second
    // is the first one's for a thread that had the lock already.
    still(
        0x26_ea7a,
        0x38,
        &[
            (0x26_ea77, Code::new(16, 0x61b5_f8c4_0dd4_8f6a)),
            (0x26_e903, Code::new(21, 0xcef6_a12f_bbe9_7a73)),
            (0x26_e9f8, Code::new(20, 0x3ad2_e482_bec7_8bb8)),
            (0x26_ebd2, Code::new(18, 0xb7e6_50ec_7503_9344)),
        ],
    ),
    still(
        0x26_e903,
        0x156,
        &[
            (0x26_e903, Code::new(21, 0xcef6_a12f_bbe9_7a73)),
            (0x26_e9f8, Code::new(20, 0x3ad2_e482_bec7_8bb8)),
            (0x26_ebd2, Code::new(18, 0xb7e6_50ec_7503_9344)),
        ],
    ),
];

/// Where the known image is, 0 without it or with the guard off.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The places left alone, a bit each.
static SKIPPED: AtomicU64 = AtomicU64::new(0);
/// Answers so far at each place, and the places given up.
static COUNTS: [AtomicU64; PLACES.len()] = [const { AtomicU64::new(0) }; PLACES.len()];
static GIVEN_UP: AtomicU64 = AtomicU64::new(0);

/// The places whose names `skip` has (with commas between them), and the names it has that are none's.
fn skipped(skip: &str) -> (u64, Vec<&str>) {
    let names = || skip.split(',').map(str::trim).filter(|name| !name.is_empty());
    let named = |place: &Place| names().any(|name| name.eq_ignore_ascii_case(place.name));
    let bits = PLACES.iter().enumerate().filter(|(_, place)| named(place)).fold(0, |bits, (i, _)| bits | 1 << i);
    (bits, names().filter(|name| !PLACES.iter().any(|place| name.eq_ignore_ascii_case(place.name))).collect())
}

/// Answers from here on for the program of [`super::BUILD`] at `base`. Before any of its code runs.
pub(super) fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != super::BUILD || base == 0 {
        return;
    }
    if !super::switch::on_by_default("SHIRAZ_FAULT_GUARD") {
        tracing::info!("fault guard: known faults of the game end it as they would (SHIRAZ_FAULT_GUARD)");
        return;
    }
    let skip = std::env::var("SHIRAZ_FAULT_GUARD_SKIP").unwrap_or_default();
    let (bits, unknown) = skipped(&skip);
    if !unknown.is_empty() {
        tracing::warn!("fault guard: SHIRAZ_FAULT_GUARD_SKIP names none of its places: {}", unknown.join(", "));
    }
    SKIPPED.store(bits, Relaxed);
    BASE.store(base, Relaxed);
    // SAFETY: a handler that lives as long as the program; it is asked before those that write a crash down.
    if unsafe { AddVectoredExceptionHandler(1, Some(handler)) }.is_null() {
        BASE.store(0, Relaxed);
        tracing::warn!("fault guard: Windows takes no handler; known faults of the game end it as they would");
        return;
    }
    tracing::info!("fault guard: the game goes on at {} places where it is known to read through nothing or to stop itself (SHIRAZ_FAULT_GUARD)", PLACES.len());
}

/// Windows asks it at every fault of the program, on the thread that has it.
unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows' own, there for the call.
    let went_on = unsafe {
        let info = &*info;
        !info.ExceptionRecord.is_null() && !info.ContextRecord.is_null() && recover(&*info.ExceptionRecord, &mut *info.ContextRecord)
    };
    if went_on { EXCEPTION_CONTINUE_EXECUTION } else { EXCEPTION_CONTINUE_SEARCH }
}

/// Reads `bytes` from `address`; `false` where not all of it can be read. Windows looks: nothing faults here.
pub(super) fn diagnostic_read(address: usize, bytes: &mut [u8]) -> bool {
    if address == 0 || address.checked_add(bytes.len()).is_none() {
        return false;
    }
    let mut copied = 0;
    // SAFETY: a writable slice of ours; Windows checks the source.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), address as *const _, bytes.as_mut_ptr().cast(), bytes.len(), &mut copied) };
    ok != 0 && copied == bytes.len()
}

/// Whether `code` is at `at` now. No use of the heap.
fn stands(at: usize, code: &Code) -> bool {
    let mut found = [0u8; 64];
    found.get_mut(..code.length()).is_some_and(|found| diagnostic_read(at, found) && code.is(found))
}

/// For the exception handler: whether `ctx` now goes on past the fault. If not, nothing was changed.
fn recover(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = BASE.load(Relaxed);
    if base == 0 || !matches!(fault.ExceptionCode, EXCEPTION_ACCESS_VIOLATION | EXCEPTION_BREAKPOINT) {
        return false;
    }
    let at = (fault.ExceptionAddress as usize).wrapping_sub(base);
    let Some(i) = PLACES.iter().position(|place| place.at == at) else { return super::script_reads::recover(fault, ctx) };
    if SKIPPED.load(Relaxed) >> i & 1 != 0 {
        return false;
    }
    let before = *ctx;
    if !answer(&PLACES[i], base, fault, ctx, stands) {
        return false;
    }
    if !gets_on(i, Instant::now()) {
        GIVEN_UP.fetch_add(1, Relaxed);
        *ctx = before;
        return false;
    }
    COUNTS[i].fetch_add(1, Relaxed);
    true
}

/// Whether a read, at `address` where that is known, is what failed.
fn read_failed(fault: &EXCEPTION_RECORD, address: Option<usize>) -> bool {
    fault.ExceptionCode == EXCEPTION_ACCESS_VIOLATION
        && fault.NumberParameters == 2
        && fault.ExceptionInformation[0] == 0
        && address.is_none_or(|address| fault.ExceptionInformation[1] == address)
}

/// Whether `fault` is what is wrong at a place of the image at `base`.
fn is_the_fault(kind: &Fault, base: usize, fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    match *kind {
        Fault::Reads { register, holds, field } => {
            read_failed(fault, Some((holds + field) as usize)) && *register(ctx) == holds
        }
        Fault::ReadsEither { register, holds, field } => {
            let holds_now = *register(ctx);
            holds.contains(&holds_now) && read_failed(fault, Some((holds_now + field) as usize))
        }
        Fault::ReadsWhere { register, field, so } => {
            read_failed(fault, Some(field as usize)) && *register(ctx) == 0 && so(ctx)
        }
        Fault::ReadsFrom(register) => read_failed(fault, None) && *register(ctx) == 0,
        // (An address no pointer can have is told as the last one.)
        Fault::NoTable => {
            let slot = ctx.Rax.wrapping_add(8) as usize;
            (read_failed(fault, Some(slot)) || read_failed(fault, Some(usize::MAX)))
                && (ctx.Rax as usize).wrapping_sub(base) >= IMAGE
        }
        Fault::Stop => fault.ExceptionCode == EXCEPTION_BREAKPOINT,
        Fault::NoneFree => {
            fault.ExceptionCode == EXCEPTION_BREAKPOINT
                && ctx.Rax & 0xffff_ffff == NONE_FREE
                && ctx.Rsi == 0xffff_ffff_0000_0000
        }
    }
}

/// Has `ctx` go on with `place`'s answer, if the fault is the one it is for.
fn answer(
    place: &Place,
    base: usize,
    fault: &EXCEPTION_RECORD,
    ctx: &mut CONTEXT,
    stands: impl Fn(usize, &Code) -> bool,
) -> bool {
    // (After a stop the system may say either end of it for where the thread is.)
    let there = fault.ExceptionFlags == 0
        && (fault.ExceptionCode == EXCEPTION_BREAKPOINT || fault.ExceptionAddress as usize == ctx.Rip as usize);
    if !there
        || !is_the_fault(&place.fault, base, fault, ctx)
        || !place.code.iter().all(|(at, code)| stands(base + at, code))
    {
        return false;
    }
    match place.answer {
        Answer::At(at, value) => {
            if let Some(value) = value {
                ctx.Rax = value.into();
            }
            ctx.Rip = (base + at) as u64;
        }
        Answer::ByAnswer(none, some) => ctx.Rip = (base + if ctx.Rax as u32 == 0 { none } else { some }) as u64,
        Answer::Instead(bytes) => {
            let (Fault::Reads { register, .. } | Fault::ReadsWhere { register, .. }) = place.fault else { return false };
            *register(ctx) = bytes.0.as_ptr() as u64;
        }
        Answer::AsNew => {
            let Fault::Reads { register, holds, .. } = place.fault else { return false };
            *register(ctx) = &raw const NEW_ITEMS as u64 + holds;
        }
        // `rax` is where the answer goes, `rdx` the set's count of groups of 16 and `r9` the first of them.
        Answer::NameLeftOut(then) => {
            const SAID: usize = 17;
            if number::<SAID>(ctx.Rax).is_none() {
                return false;
            }
            let end = (ctx.Rdx as u32).wrapping_mul(16).to_le_bytes();
            let mut said = [0u8; SAID];
            said[..8].copy_from_slice(&ctx.R9.to_le_bytes());
            said[8..12].copy_from_slice(&end);
            said[12..16].copy_from_slice(&end);
            // SAFETY: the title's own place for it on this thread's stack, there a moment ago, which its next instructions fill in.
            unsafe { std::ptr::copy_nonoverlapping(said.as_ptr(), ctx.Rax as *mut u8, SAID) };
            ctx.Rip = (base + then) as u64;
        }
        Answer::Wait { until, then } => {
            let since = Instant::now();
            while !until(ctx) {
                if since.elapsed() >= WAIT {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            ctx.Rip = (base + then) as u64;
        }
    }
    true
}

/// More answers for one place of one thread within [`TIGHT`] are a loop that does not get on. A walk over the objects
/// around the player asks some hundreds of times in a frame.
const MOST: u32 = 4096;
const TIGHT: Duration = Duration::from_millis(100);

thread_local! {
    // (Plain data: nothing is run for it as a thread ends.) The place, since when, and how often.
    static REPEAT: Cell<(usize, Option<Instant>, u32)> = const { Cell::new((0, None, 0)) };
}

/// Counts an answer for `place` on this thread: false once it repeats without the title getting on.
pub(super) fn gets_on(place: usize, now: Instant) -> bool {
    REPEAT
        .try_with(|repeat| {
            let (last, since, times) = repeat.get();
            let again = last == place && since.is_some_and(|since| now.saturating_duration_since(since) < TIGHT);
            let (since, times) = if again { (since, times + 1) } else { (Some(now), 1) };
            repeat.set((place, since, times));
            times <= MOST
        })
        .unwrap_or(false)
}

/// The counts in words, `None` while there are none.
fn counts() -> Option<String> {
    let mut said: Vec<String> = Vec::new();
    for (place, count) in PLACES.iter().zip(&COUNTS) {
        let n = count.load(Relaxed);
        if n != 0 {
            said.push(format!("{} ({}, title+{:#x}, {n} times)", place.what, place.name, place.at));
        }
    }
    let given_up = GIVEN_UP.load(Relaxed);
    if given_up != 0 {
        said.push(format!("gave up {given_up} times"));
    }
    (!said.is_empty()).then(|| format!("fault guard: the title went on: {}", said.join("; ")))
}

/// What there is to say since the last time: the first eight of a place, then each doubling. For the one thread that
/// asks now and then.
pub(super) fn notice() -> Option<String> {
    static SAID: [AtomicU64; PLACES.len()] = [const { AtomicU64::new(0) }; PLACES.len()];
    let news = SAID.iter().zip(&COUNTS).any(|(said, n)| {
        let (said, n) = (said.load(Relaxed), n.load(Relaxed));
        n > said && (said < 8 || n >= 2 * said)
    });
    if !news {
        return None;
    }
    for (said, n) in SAID.iter().zip(&COUNTS) {
        said.store(n.load(Relaxed), Relaxed);
    }
    counts()
}

#[cfg(test)]
mod tests {
    use super::*;
    
    const BASE_AT: usize = 0x1_8000_0000;
    /// A pool of contexts whose first is free.
    static A_FREE_ONE: [u64; 5] = [0; 5];

    fn place(at: usize) -> &'static Place {
        PLACES.iter().find(|place| place.at == at).expect("a place of the table")
    }

    /// The fault `place` is for, with every other register at a value of its own.
    fn faulting(place: &Place) -> (EXCEPTION_RECORD, CONTEXT) {
        // SAFETY: numbers, pointers and arrays of bytes.
        let (mut fault, mut ctx): (EXCEPTION_RECORD, CONTEXT) = unsafe { std::mem::zeroed() };
        (ctx.Rax, ctx.Rcx, ctx.Rdx, ctx.R8) = (0x7777, 0x7777, 0x7777, 0x7777);
        ctx.Rip = (BASE_AT + place.at) as u64;
        fault.ExceptionAddress = ctx.Rip as *mut _;
        (fault.ExceptionCode, fault.NumberParameters) = (EXCEPTION_ACCESS_VIOLATION, 2);
        match place.fault {
            Fault::Reads { register, holds, field } => {
                *register(&mut ctx) = holds;
                fault.ExceptionInformation[1] = (holds + field) as usize;
            }
            Fault::ReadsEither { register, holds, field } => {
                *register(&mut ctx) = holds[0];
                fault.ExceptionInformation[1] = (holds[0] + field) as usize;
            }
            Fault::ReadsWhere { register, field, .. } => {
                if place.name == "search" {
                    ctx.R15 = 0x40;
                }
                *register(&mut ctx) = 0;
                fault.ExceptionInformation[1] = field as usize;
            }
            Fault::ReadsFrom(register) => *register(&mut ctx) = 0,
            Fault::NoTable => (ctx.Rax, fault.ExceptionInformation[1]) = (0, 8),
            Fault::Stop => (fault.ExceptionCode, fault.NumberParameters) = (EXCEPTION_BREAKPOINT, 1),
            Fault::NoneFree => {
                (fault.ExceptionCode, fault.NumberParameters) = (EXCEPTION_BREAKPOINT, 1);
                (ctx.Rax, ctx.Rsi) = (7 << 32 | NONE_FREE, 0xffff_ffff_0000_0000);
                ctx.Rcx = A_FREE_ONE.as_ptr() as u64;
            }
        }
        (fault, ctx)
    }

    fn there(_: usize, _: &Code) -> bool {
        true
    }

    /// Where the title goes on after the fault of the place at `at`, and what `rax` then is.
    fn goes_on(at: usize) -> (usize, u64) {
        let (fault, mut ctx) = faulting(place(at));
        assert!(answer(place(at), BASE_AT, &fault, &mut ctx, there), "{at:#x}");
        (ctx.Rip as usize - BASE_AT, ctx.Rax)
    }

    #[test]
    fn an_object_of_no_known_kind_has_the_title_s_kind_for_none() {
        assert_eq!(goes_on(0x56_edab), (0x56_edae, 0xff));
    }

    /// What is gone stands still, by the same read of an object that has no more than zeros as far as the title reads one.
    #[test]
    fn what_is_gone_stands_still() {
        for (at, field) in [(0x26_ea7a, 0x38), (0x26_e903, 0x156)] {
            let place = place(at);
            let asked = |holds: u64, address: u64, stands: fn(usize, &Code) -> bool| {
                let (mut fault, mut ctx) = faulting(place);
                (ctx.R14, fault.ExceptionInformation[1]) = (holds, address as usize);
                let goes = answer(place, BASE_AT, &fault, &mut ctx, stands);
                assert_eq!(ctx.Rip, (BASE_AT + at) as u64, "the same read again, or none");
                assert_eq!(ctx.R14, if goes { ZEROS.0.as_ptr() as u64 } else { holds });
                goes
            };
            assert!(asked(0, field, there), "{at:#x}");
            assert!(!asked(0, field + 8, there) && !asked(0x7777, 0x7777 + field, there), "{at:#x}: another read");
            assert!(!asked(0, field, |_, _| false), "{at:#x}: other code");
        }
        assert!(size_of::<Bytes>() > 0x156 && ZEROS.0.iter().all(|&number| number.to_bits() == 0));
    }

    /// A vehicle without the part with its items: the reads are 0x10 behind nothing, and find 0. Behind 0 itself, or in other
    /// code, they are another fault.
    #[test]
    fn a_vehicle_without_its_items_has_no_seed_and_gets_no_dirt() {
        for (at, field) in [(0x96_79b9, 0x1c), (0x96_7af3, 0x10), (0x96_7c4e, 0x10)] {
            let place = place(at);
            let asked = |holds: u64, address: u64, stands: fn(usize, &Code) -> bool| {
                let (mut fault, mut ctx) = faulting(place);
                (ctx.Rax, fault.ExceptionInformation[1]) = (holds, address as usize);
                let goes = answer(place, BASE_AT, &fault, &mut ctx, stands);
                assert_eq!(ctx.Rip, (BASE_AT + at) as u64, "the same read again, or none");
                assert_eq!(ctx.Rax, if goes { ZEROS.0.as_ptr() as u64 } else { holds });
                goes
            };
            assert!(asked(0x10, 0x10 + field, there), "{at:#x}");
            assert!(field as usize + 8 <= size_of::<Bytes>(), "{at:#x}: as far as there are zeros");
            assert!(!asked(0, field, there) && !asked(0, 0x10 + field, there), "{at:#x}: nothing itself");
            assert!(!asked(0x10, 0x10 + field, |_, _| false), "{at:#x}: other code");
        }
    }

    /// A vehicle without the part with its items, as its look is made and kept up: once the title leaves by the end it has, and
    /// then it reads the part as it would be new. Behind another number, or in other code, it is another fault.
    #[test]
    fn a_vehicle_without_its_items_looks_as_with_new_ones() {
        let new = &raw const NEW_ITEMS as u64;
        for (at, register, holds, field, goes) in [
            (0x82_d167, rdx as Register, 0x10, 0x54, None),
            (0x374_bb68, rdi, 0x10, 0x10, Some(new + 0x10)),
            (0x1d_b5c5, rcx, 0x60, 0x144, Some(new + 0x60)),
            (0x4e6_80f7, rax, 0, 0x324, Some(new)),
        ] {
            let place = place(at);
            let asked = |held: u64, address: u64, stands: fn(usize, &Code) -> bool| {
                let (mut fault, mut ctx) = faulting(place);
                *register(&mut ctx) = held;
                fault.ExceptionInformation[1] = address as usize;
                let answered = answer(place, BASE_AT, &fault, &mut ctx, stands);
                let on = if answered && goes.is_none() { 0x82_d215 } else { at };
                assert_eq!(ctx.Rip, (BASE_AT + on) as u64, "{at:#x}");
                assert_eq!(*register(&mut ctx), goes.filter(|_| answered).unwrap_or(held), "{at:#x}");
                answered
            };
            assert!(asked(holds, holds + field, there), "{at:#x}");
            for other in [holds + 0x10, holds ^ 0x40, 0x7777] {
                assert!(!asked(other, other + field, there) && !asked(other, holds + field, there), "{at:#x}: {other:#x}");
            }
            assert!(!asked(holds, holds + field, |_, _| false), "{at:#x}: other code");
        }
    }

    /// What those reads find, each at the field the title reads.
    #[test]
    fn new_items_are_none() {
        let word = |at: usize| NEW_ITEMS.0[at / 4];
        assert_eq!((word(0x10 + 0x10), word(0x10 + 0x14)), (0, 0), "+0x374bb68: nothing is named");
        assert_eq!(f32::from_bits(word(0x60 + 0x144)), 1000., "+0x1db5c5: how far away it changes");
        assert_eq!((word(0x60 + 0x130), word(0x60 + 0x4)), (0, u32::MAX), "+0x1db5cd, +0x3775906: no marks, and none of the looks");
        assert_eq!((word(0x324), word(0x328), word(0x32c)), (0, 0, 0), "+0x4e680f7, +0x4e680fd: a list with nothing in it");
        assert_eq!(size_of_val(&NEW_ITEMS.0), 0x330, "as far as is read");
    }

    /// A part that is gone, and the way into a junction that is: each goes on where the title does without one, and nowhere else.
    #[test]
    fn a_part_and_a_junction_that_are_gone_are_gone_without() {
        for (at, field, on) in [
            (0xf4_e711, 0x58, 0xf4_e887),
            (0x4f4_a401, 0x8c, 0x4f4_a419),
            (0x4f4_a598, 0x8c, 0x4f4_a4a3),
            (0x4f4_a5bb, 0x8c, 0x4f4_a4a3),
            (0x4f4_a603, 0x8c, 0x4f4_a742),
        ] {
            assert_eq!(goes_on(at), (on, 0));
            let place = place(at);
            for (holds, address) in [(0u64, field + 8), (0x7777, 0x7777 + field)] {
                let (mut fault, mut ctx) = faulting(place);
                (ctx.Rax, fault.ExceptionInformation[1]) = (holds, address as usize);
                assert!(!answer(place, BASE_AT, &fault, &mut ctx, there), "{at:#x}: {holds:#x} {address:#x}");
                assert_eq!(ctx.Rip, (BASE_AT + at) as u64);
            }
            let (fault, mut ctx) = faulting(place);
            assert!(!answer(place, BASE_AT, &fault, &mut ctx, |_, _| false), "{at:#x}: other code");
        }
    }

    /// The list of contacts is gone: the two that ask for the ground answer no, the search its first place.
    #[test]
    fn a_character_without_contacts_stands_on_nothing() {
        for (at, on) in [(0x33a_e9a0, 0x33a_e9d9), (0x33a_e356, 0x33a_e309), (0x33a_db05, 0x33a_dee9)] {
            assert_eq!(goes_on(at), (on, 0));
        }
    }

    #[test]
    fn a_character_without_tasks_is_not_free() {
        assert_eq!(goes_on(0x4be_bb60).0, 0x4be_bbb1, "the way out of the other tests, which clears the answer");
    }

    #[test]
    fn no_script_has_no_name() {
        assert_eq!(goes_on(0x20f_36d9), (0x20f_36df, 0));
    }

    #[test]
    fn a_part_that_is_not_there_is_inactive_and_does_not_writhe() {
        assert_eq!(goes_on(0x69_af23), (0x69_af2a, 1));
        assert_eq!(goes_on(0x44f_41a4), (0x44f_41af, 0));
    }

    /// The bounds of nothing are what the title's own test (least at most most, on each axis) passes over.
    #[test]
    fn a_missing_room_has_the_bounds_of_nothing() {
        let (at, bounds) = goes_on(0x50e_732e);
        assert_eq!((at, bounds % 16), (0x50e_732e, 0), "the same read again, on a boundary it can ask for");
        // SAFETY: the bytes the register now holds the address of.
        let bounds = unsafe { *(bounds as *const [[f32; 4]; 2]) };
        assert!((0..3).all(|axis| bounds[0][axis] > bounds[1][axis]));
    }

    #[test]
    fn a_shape_that_is_gone_stands_at_height_0() {
        let legs: Vec<_> = PLACES.iter().filter(|place| place.name == "legs").collect();
        assert_eq!(legs.len(), 6);
        for place in legs {
            let (at, shape) = goes_on(place.at);
            assert_eq!(at, place.at, "the same read again");
            // SAFETY: the bytes the register now holds the address of.
            assert_eq!(unsafe { *((shape + 0x28) as *const f32) }, 0.0);
        }
    }

    /// A pair that did not meet gives its slot back; one that did ends there.
    #[test]
    fn a_pair_without_one_of_its_bodies_ends_by_what_was_found() {
        for at in [0x51c_3516, 0x51c_351f] {
            for (found, on) in [(0, 0x51c_3534), (1, 0x51c_3539), (2, 0x51c_3539)] {
                let (fault, mut ctx) = faulting(place(at));
                ctx.Rax = 0xffff_ffff_0000_0000 | found;
                assert!(answer(place(at), BASE_AT, &fault, &mut ctx, there));
                assert_eq!(ctx.Rip, (BASE_AT + on) as u64);
            }
        }
    }

    #[test]
    fn a_half_that_is_gone_gets_nothing() {
        for at in [0x131_a8c5, 0x131_a90e] {
            assert_eq!(goes_on(at).0, 0x131_ab2a);
        }
    }

    /// Only where the table is no part of the title: a read that fails in one of its tables is something else.
    #[test]
    fn a_job_of_a_destroyed_object_is_left_out() {
        let place = place(0x27_efbe);
        let asked = |table: usize, address: usize| {
            let (mut fault, mut ctx) = faulting(place);
            (ctx.Rax, fault.ExceptionInformation[1]) = (table as u64, address);
            answer(place, BASE_AT, &fault, &mut ctx, there).then_some(ctx.Rip as usize - BASE_AT)
        };
        for (table, address) in [(0, 8), (0x1000_0170_0e05_e7a0, usize::MAX), (0x2_0000_0000, 0x2_0000_0008)] {
            assert_eq!(asked(table, address), Some(0x27_efc1), "{table:#x}");
        }
        assert_eq!(asked(BASE_AT + 0x600_0000, BASE_AT + 0x600_0008), None);
    }

    /// An object of the scripts with an empty first word, or the mark alone, and no other.
    #[test]
    fn an_object_without_a_kind_is_passed_over_by_the_collector() {
        let place = place(0x6e_03db);
        for (holds, goes) in [(0u64, true), (2, true), (1, false), (0x1_0000, false)] {
            let (mut fault, mut ctx) = faulting(place);
            (ctx.Rax, fault.ExceptionInformation[1]) = (holds, holds as usize + 8);
            assert_eq!(answer(place, BASE_AT, &fault, &mut ctx, there), goes, "{holds:#x}");
            assert_eq!(ctx.Rip as usize - BASE_AT, if goes { 0x6e_039a } else { place.at });
        }
        // A read of another field is another fault.
        let (mut fault, mut ctx) = faulting(place);
        fault.ExceptionInformation[1] = 0x10;
        assert!(!answer(place, BASE_AT, &fault, &mut ctx, there));
    }

    #[test]
    fn a_helper_that_comes_too_late_leaves_again() {
        assert_eq!(goes_on(0x4ba_e4fb).0, 0x4ba_e5ff);
    }

    #[test]
    fn a_stop_of_the_title_s_own_is_stepped_over() {
        for at in [0x1bb_686b, 0x3dd_e8ad] {
            assert_eq!(goes_on(at).0, at + 1);
        }
    }

    /// A pool of contexts whose head says none is free; another thread gives one back.
    #[test]
    fn a_context_is_waited_for() {
        let place = place(0x8f_67e7);
        let pool: [AtomicU64; 5] = std::array::from_fn(|_| AtomicU64::new(0));
        pool[4].store(7 << 32 | NONE_FREE, Relaxed);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(Duration::from_millis(30));
                pool[4].store(8 << 32 | 3, Relaxed);
            });
            let (fault, mut ctx) = faulting(place);
            ctx.Rcx = pool.as_ptr() as u64;
            assert!(answer(place, BASE_AT, &fault, &mut ctx, there));
            assert_eq!(ctx.Rip, (BASE_AT + 0x8f_660e) as u64);
        });
        assert_eq!(pool[4].load(Relaxed), 8 << 32 | 3, "the title takes it itself");
        // The other way to the same stop, with a context taken, is none of this.
        let (fault, mut ctx) = faulting(place);
        ctx.Rsi = 0;
        assert!(!answer(place, BASE_AT, &fault, &mut ctx, there));
    }

    #[test]
    fn a_table_that_is_not_there_has_nothing() {
        let place = place(0x50e_b81a);
        let (mut fault, mut ctx) = faulting(place);
        fault.ExceptionInformation[1] = 0x12_3450; // the place of a group, from nothing
        assert!(answer(place, BASE_AT, &fault, &mut ctx, there));
        assert_eq!(ctx.Rip, (BASE_AT + 0x50e_b910) as u64);
    }

    /// An object that is in none of its parent's slots stands in the first where its parts fit, and is a crash where not.
    #[test]
    fn an_object_without_a_slot_gets_the_first_where_it_fits() {
        let mut parts = [0u16; 0x50];
        parts[0x98 / 2] = 3;
        let (mut object, mut parent) = ([0u64; 0x24], [0u64; 0x6e]);
        object[0x110 / 8] = parts.as_ptr() as u64;
        for (kind, at, room, fits) in
            [(0xc, 0x4f1_4120, 3, true), (0xc, 0x4f1_4120, 2, false), (2, 0x4f1_3bad, 1, true), (2, 0x4f1_3bad, 0, false)]
        {
            object[0x30 / 8] = kind;
            (parent[0x358 / 8], parent[0x360 / 8]) = (room, room << 32);
            let (fault, mut ctx) = faulting(place(at));
            (ctx.Rdi, ctx.Rsi) = (object.as_ptr() as u64, parent.as_ptr() as u64);
            assert_eq!(answer(place(at), BASE_AT, &fault, &mut ctx, there), fits, "{kind:#x} {room}");
            assert_eq!(ctx.R12, if fits { ZEROS.0.as_ptr() as u64 } else { 0 });
        }
    }

    /// The caller hears that the name is there already, at the end of the set; a place for that which is not there is a crash.
    #[test]
    fn a_name_too_many_is_left_out() {
        let place = place(0x2b2_258f);
        let mut said = [0xffu8; 24];
        let (fault, mut ctx) = faulting(place);
        (ctx.Rax, ctx.Rdx, ctx.R9) = (said.as_mut_ptr() as u64, 2, 0x1234_5678);
        assert!(answer(place, BASE_AT, &fault, &mut ctx, there));
        assert_eq!(ctx.Rip, (BASE_AT + 0x2b2_26f6) as u64);
        assert_eq!(said[..8], 0x1234_5678_u64.to_le_bytes());
        assert_eq!((&said[8..12], &said[12..16], said[16]), (&[32, 0, 0, 0][..], &[32, 0, 0, 0][..], 0));
        assert_eq!(said[17..], [0xff; 7]);
        let (fault, mut ctx) = faulting(place);
        ctx.Rax = 0;
        assert!(!answer(place, BASE_AT, &fault, &mut ctx, there));
    }

    /// Every place: its own fault is answered, and no other.
    #[test]
    fn an_object_in_no_table_has_no_size_and_a_chain_ends_at_what_lost_its_object() {
        for (at, field) in [(0x28c_debd, 0xf), (0x73_6546, 0x1a)] {
            let (again, record) = goes_on(at);
            assert_eq!(again, at, "the same read again");
            // SAFETY: the bytes the register now holds the address of.
            assert_eq!(unsafe { *((record + field) as *const u8) }, 0);
        }
    }

    /// Whoever registers a pack itself would write outside of an array with "none": that stays the crash it was. (Mandy `d84b64cc7`)
    #[test]
    fn a_pack_itself_without_a_kind_stays_a_crash() {
        let place = place(0x56_edab);
        let asked = |lookup: usize, caller: usize| {
            let mut stack = [0u64; 0x1a];
            (stack[0x38 / 8], stack[0xc8 / 8]) = ((BASE_AT + lookup) as u64, (BASE_AT + caller) as u64);
            let (fault, mut ctx) = faulting(place);
            ctx.Rsp = stack.as_ptr() as u64;
            answer(place, BASE_AT, &fault, &mut ctx, there)
        };
        assert!(!asked(0x258_e252, 0x1de_eaef));
        assert!(asked(0x258_e252, 0x1de_f358) && asked(0x258_e252, 0x1de_f3d3) && asked(0x56_ed00, 0x1de_eaef));
    }

    #[test]
    fn any_other_fault_stays_a_crash() {
        // (Those that look at more of the title than registers have tests of their own.)
        let alone = |place: &&Place| !["slot", "names"].contains(&place.name);
        for place in PLACES.iter().filter(alone) {
            let (fault, ctx) = faulting(place);
            assert!(answer(place, BASE_AT, &fault, &mut { ctx }, there), "{:#x}", place.at);
            assert!(!answer(place, BASE_AT, &fault, &mut { ctx }, |_, _| false), "other code there");
            let refused = |change: &dyn Fn(&mut EXCEPTION_RECORD, &mut CONTEXT)| {
                let (mut fault, mut ctx) = faulting(place);
                change(&mut fault, &mut ctx);
                let before = (ctx.Rip, ctx.Rax, ctx.Rcx, ctx.Rdx, ctx.R8);
                assert!(!answer(place, BASE_AT, &fault, &mut ctx, there), "{:#x}", place.at);
                assert_eq!(before, (ctx.Rip, ctx.Rax, ctx.Rcx, ctx.Rdx, ctx.R8), "nothing changed");
            };
            refused(&|fault, _| fault.ExceptionFlags = 1);
            refused(&|fault, _| {
                let other = [EXCEPTION_ACCESS_VIOLATION, EXCEPTION_BREAKPOINT];
                fault.ExceptionCode = other[usize::from(fault.ExceptionCode == other[0])];
                fault.NumberParameters = 0;
            });
            if fault.ExceptionCode == EXCEPTION_ACCESS_VIOLATION {
                refused(&|_, ctx| ctx.Rip += 1);
                refused(&|fault, _| fault.ExceptionInformation[0] = 1); // a write
            }
            match place.fault {
                Fault::Reads { register, .. } | Fault::ReadsEither { register, .. } | Fault::ReadsWhere { register, .. } => {
                    refused(&|fault, _| fault.ExceptionInformation[1] += 8);
                    refused(&|_, ctx| *register(ctx) += 0x1000);
                }
                Fault::ReadsFrom(register) => refused(&|_, ctx| *register(ctx) += 0x1000),
                Fault::NoTable => refused(&|fault, _| fault.ExceptionInformation[1] += 8),
                Fault::Stop => {}
                Fault::NoneFree => refused(&|_, ctx| ctx.Rax += 1),
            }
        }
    }

    #[test]
    fn a_place_that_comes_back_without_end_is_given_up() {
        let start = Instant::now();
        assert!((0..MOST).all(|_| gets_on(usize::MAX, start)));
        assert!(!gets_on(usize::MAX, start));
        assert!(gets_on(usize::MAX, start + TIGHT), "one in a while is none");
    }

    #[test]
    fn the_places_to_leave_alone_go_by_their_names() {
        assert_eq!(skipped(""), (0, vec![]));
        let kinds = PLACES.iter().enumerate().filter(|(_, place)| place.name == "kind").fold(0, |bits, (i, _)| bits | 1 << i);
        assert_eq!((skipped(" Kind, ,nothing"), u64::count_ones(kinds)), ((kinds, vec!["nothing"]), 2), "both places of that name");
        assert!(PLACES.len() <= 64, "a bit each");
        for (i, place) in PLACES.iter().enumerate() {
            assert!(PLACES[..i].iter().all(|other| other.at != place.at), "{:#x} twice", place.at);
        }
    }
}
