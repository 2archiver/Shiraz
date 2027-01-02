//! Two places where somebody else is gone by the time the game looks (`SHIRAZ_NOBODY_THERE`).
//!
//! - **The ground a wheel stands on.** For each wheel the physics asks how fast the ground under it moves, as on a boat or a train. It looks the ground up
//!   in a table four times and looks at the answer three times; where another thread empties the place before the fourth, the game ended (+0x26ea7a). Such
//!   a wheel stands on ground that does not move now, by the title's own way for that. (larp-more-better's find, by way of Tequila's `wheelguard.rs`)
//! - **Who a hit is for.** What hits a person makes a reaction, which goes to the part of the person that takes them. Not everybody has that, and the game
//!   read through nothing (+0x871cd2), as when a boat was pushed into people. The title can throw a reaction away, and does so here. (Darner's
//!   `lost_reaction.rs`)
//!
//! Both GPL-3.0-or-later.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use super::guard::worth_a_line;
use super::place::{self, DetourError};

const SWITCH: &str = "SHIRAZ_NOBODY_THERE";

/// `mov rdx, [rax+rcx]; mov ecx, [rsp+30h]`: the ground, and an argument of the call behind.
const GROUND: usize = 0x2C_7B38;
const GROUND_IS: [u8; 8] = [0x48, 0x8B, 0x14, 0x08, 0x8B, 0x4C, 0x24, 0x30];
/// Where the title goes on for a wheel whose ground does not move.
const STILL: usize = 0x2C_7812;

/// The same two reads (the way back is on the stack, 8 bytes), and with no ground the way back moves to `still`, as far from behind the call.
fn ground(still: i32) -> [u8; 23] {
    let [a, b, c, d] = still.to_le_bytes();
    [
        0x48, 0x8B, 0x14, 0x08, 0x8B, 0x4C, 0x24, 0x38, // the two reads
        0x48, 0x85, 0xD2, 0x74, 0x01, 0xC3, // test rdx, rdx; je +1; ret
        0x48, 0x81, 0x04, 0x24, a, b, c, d, 0xC3, // add qword ptr [rsp], still; ret
    ]
}
const TO_STILL: i32 = STILL as i32 - (GROUND as i32 + 5);

/// Hands a reaction (`held` holds it) to who is to have it.
const HAND: usize = 0x87_1CB0;
/// Its first instructions: five registers kept, and room on the stack.
const HAND_IS: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x60];
type Hand = unsafe extern "system" fn(usize, *mut *mut usize);

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static THROWN: AtomicU64 = AtomicU64::new(0);

/// # Safety
/// Called by the title only, in place of [`HAND`].
unsafe extern "system" fn hand(to: usize, held: *mut *mut usize) {
    // SAFETY: what is handed over is its receiver's alone from here on; with no receiver, nobody's. A reaction begins with its table of functions, whose
    // first takes it down (1: and gives its memory back). The title's function looks at `to` only where the holder has one.
    unsafe {
        if to == 0 && !held.is_null() && !(*held).is_null() {
            let reaction = held.replace(std::ptr::null_mut());
            std::mem::transmute::<usize, unsafe extern "system" fn(*mut usize, u32)>(*(*reaction as *const usize))(reaction, 1);
            if let Some(n) = worth_a_line(&THROWN) {
                tracing::info!("nobody there: a reaction was for somebody who cannot have one, and is thrown away ({n} so far; {SWITCH})");
            }
        }
        std::mem::transmute::<usize, Hand>(ORIGINAL.load(Relaxed))(to, held);
    }
}

/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    // SAFETY: by contract; whole instructions that are entered at their first alone, compared by the calls. At `STILL` the title uses no register that was
    // set since its own jump there.
    unsafe {
        let wheels = place::call_stub(base + GROUND, &GROUND_IS[..], &ground(TO_STILL));
        place::detour(base + HAND, &HAND_IS[..], &[], hand as *const () as usize, &ORIGINAL).and(wheels)
    }
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, SWITCH, "a wheel whose ground is gone, and a hit for nobody, end nothing", put);
}

#[cfg(test)]
mod tests {
    use super::super::guard::testing::Image;
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn the_way_out_is_the_title_s() {
        assert_eq!((GROUND + 5).wrapping_add_signed(TO_STILL as isize), STILL);
    }

    #[test]
    fn a_wheel_without_ground_stands_still() {
        // A function (ground, argument) -> answer: its frame, the two reads as the title has them, and two ways on.
        let image = Image::new();
        image.write(
            GROUND - 24,
            &[
                0x48, 0x83, 0xEC, 0x48, // sub rsp, 48h
                0x89, 0x54, 0x24, 0x30, // mov [rsp+30h], edx
                0x48, 0x89, 0x4C, 0x24, 0x28, // mov [rsp+28h], rcx
                0x48, 0x8D, 0x44, 0x24, 0x28, // lea rax, [rsp+28h]
                0x31, 0xC9, // xor ecx, ecx
                0x66, 0x0F, 0x1F, 0x00, // nop
            ],
        );
        image.write(GROUND, &GROUND_IS);
        image.write(GROUND + 8, &[0x48, 0x8D, 0x04, 0x0A, 0x48, 0x83, 0xC4, 0x48, 0xC3]); // rax = rdx + rcx
        image.write(STILL, &[0xB8, 0x77, 0, 0, 0, 0x48, 0x83, 0xC4, 0x48, 0xC3]); // eax = 77h
        // SAFETY: code of this test, in memory of its own.
        unsafe {
            place::call_stub(image.base() + GROUND, &GROUND_IS[..], &ground(TO_STILL)).unwrap();
            let run: extern "system" fn(u64, u32) -> u64 = std::mem::transmute(image.base() + GROUND - 24);
            assert_eq!((run(0x5000, 0x21), run(0, 0x21)), (0x5021, 0x77));
        }
    }

    static TAKEN_DOWN: AtomicU32 = AtomicU32::new(0);
    static GIVEN: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

    extern "system" fn take_down(_: *mut usize, and_its_memory: u32) {
        TAKEN_DOWN.fetch_add(and_its_memory, Relaxed);
    }

    unsafe extern "system" fn title_s(to: usize, held: *mut *mut usize) {
        GIVEN[0].store(to, Relaxed);
        // SAFETY: the test's holder, or none.
        GIVEN[1].store(if held.is_null() { 0 } else { unsafe { *held as usize } }, Relaxed);
    }

    #[test]
    fn a_reaction_for_nobody_is_thrown_away_and_any_other_is_handed_over() {
        ORIGINAL.store(title_s as *const () as usize, Relaxed);
        let table = [take_down as *const () as usize];
        let mut reaction = [table.as_ptr() as usize, 7];
        let reaction = reaction.as_mut_ptr();
        let mut held = reaction;
        let given = || [0, 1].map(|i: usize| GIVEN[i].load(Relaxed));
        // SAFETY: a holder and a reaction laid out as the title's.
        unsafe {
            hand(0x1234, &mut held);
            assert_eq!((TAKEN_DOWN.load(Relaxed), given()), (0, [0x1234, reaction as usize]));
            hand(0, &mut held);
            assert_eq!((TAKEN_DOWN.load(Relaxed), given(), held.is_null()), (1, [0, 0], true));
            hand(0, &mut held);
            hand(0, std::ptr::null_mut());
        }
        assert_eq!(TAKEN_DOWN.load(Relaxed), 1);
    }
}
