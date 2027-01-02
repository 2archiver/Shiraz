//! The water at the shore and in pools keeps its pace at any frame rate (`SHIRAZ_WATER_CLOCK`).
//!
//! The game moves small water on by a thirtieth of a second in each frame, whatever that frame took: the console draws thirty a second. At 60 its waves
//! run twice as fast. The number stands in the function of one water's two passes, which hands it to both: to the first as it is, to the second by its
//! address. They get the time since the last frame's water here: a thirtieth at the most, as after a pause or below 30 frames a second, where the water
//! stays as it was.
//!
//! Found by OreoFR for Mandy (762c88a6f, `water_clock.rs`, GPL-3.0-or-later).
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use super::place::{self, DetourError};
use super::tables::CallSite;

/// Where a frame's waters are done, both of them; and where one's first pass and its second are given the time.
const FRAME: CallSite = CallSite { rva: 0x0262_66F3, target: 0x02E7_86F0 };
const FIRST: CallSite = CallSite { rva: 0x00AA_2A63, target: 0x0088_D4F0 };
const SECOND: CallSite = CallSite { rva: 0x00AA_2A9A, target: 0x00AA_2D40 };

/// The game's step, in seconds: the most there is. And the least: two frames that begin at once.
const THIRTIETH: f32 = 1.0 / 30.0;
const LEAST: f32 = 0.001;

/// The step of the frame at hand (the bits of an `f32`). Its waters are recorded by the thread that set it.
static STEP: AtomicU32 = AtomicU32::new(THIRTIETH.to_bits());
static FRAME_IS: AtomicUsize = AtomicUsize::new(0);
static FIRST_IS: AtomicUsize = AtomicUsize::new(0);
static SECOND_IS: AtomicUsize = AtomicUsize::new(0);

/// How far the water goes on `now`, if it was last done at `before`.
fn step(before: Option<Instant>, now: Instant) -> f32 {
    before.map_or(THIRTIETH, |at| now.saturating_duration_since(at).as_secs_f32()).clamp(LEAST, THIRTIETH)
}

extern "system" fn frame(waters: usize, list: usize) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let before = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(now);
    STEP.store(step(before, now).to_bits(), Relaxed);
    // SAFETY: the function this stands in for, with its arguments.
    unsafe { std::mem::transmute::<usize, extern "system" fn(usize, usize)>(FRAME_IS.load(Relaxed))(waters, list) }
}

/// Its fourth argument is the time.
#[unsafe(naked)]
extern "system" fn first() {
    core::arch::naked_asm!("movss xmm3, dword ptr [rip + {step}]", "jmp qword ptr [rip + {first}]", step = sym STEP, first = sym FIRST_IS)
}

/// Its fourth argument is where the time stands, a number of the caller's own.
#[unsafe(naked)]
extern "system" fn second() {
    core::arch::naked_asm!(
        "mov eax, dword ptr [rip + {step}]",
        "mov dword ptr [r9], eax",
        "jmp qword ptr [rip + {second}]",
        step = sym STEP,
        second = sym SECOND_IS,
    )
}

/// # Safety
/// The program of [`super::BUILD`] is mapped at `base` and nothing of it runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    // (The frame's first: without it the other two hand on the game's own thirtieth.)
    for (site, is, ours) in [
        (FRAME, &FRAME_IS, frame as *const () as usize),
        (FIRST, &FIRST_IS, first as *const () as usize),
        (SECOND, &SECOND_IS, second as *const () as usize),
    ] {
        is.store(base + site.target, Relaxed);
        // SAFETY: by contract; one direct call, compared, of the function ours goes on to with the same arguments but for the time.
        unsafe { place::call_site(base + site.rva, &site.bytes(), ours) }?;
    }
    Ok(())
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, "SHIRAZ_WATER_CLOCK", "water at the shore goes on by the time a frame took", put);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ten_seconds_of_water_take_ten_seconds_at_any_frame_rate() {
        for fps in [30u32, 48, 60, 144, 300] {
            let begins = Instant::now();
            let at = |n: u32| begins + Duration::from_secs(10) * n / (10 * fps);
            let all: f32 = (1..=10 * fps).map(|n| step(Some(at(n - 1)), at(n))).sum();
            assert!((all - 10.0).abs() < 0.02, "{fps}: {all}");
        }
        let now = Instant::now();
        assert_eq!([step(None, now), step(Some(now), now + Duration::from_secs(3)), step(Some(now), now)], [THIRTIETH, THIRTIETH, LEAST]);
    }

    #[test]
    fn both_passes_get_the_step() {
        extern "system" fn takes(_: usize, _: usize, _: usize, time: f32) -> u32 {
            time.to_bits()
        }
        extern "system" fn reads(_: usize, _: usize, _: usize, time: *const u32) -> u32 {
            // SAFETY: the test's own number.
            unsafe { *time }
        }
        let mine = 0.0125f32.to_bits();
        FIRST_IS.store(takes as *const () as usize, Relaxed);
        SECOND_IS.store(reads as *const () as usize, Relaxed);
        STEP.store(mine, Relaxed);
        let mut theirs = THIRTIETH.to_bits();
        // SAFETY: `first` and `second` go on to the two above with these arguments.
        let got = unsafe {
            let first = std::mem::transmute::<*const (), extern "system" fn(usize, usize, usize, f32) -> u32>(first as *const ());
            let second = std::mem::transmute::<*const (), extern "system" fn(usize, usize, usize, *mut u32) -> u32>(second as *const ());
            [first(1, 2, 3, THIRTIETH), second(1, 2, 3, &mut theirs)]
        };
        assert_eq!((got, theirs), ([mine; 2], mine));
    }
}
