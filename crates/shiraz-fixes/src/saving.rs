//! A save the game is making is let end when its window is closed or Stop is pressed (Shiraz 4.1).
//!
//! The game makes a save over many of its updates. Whoever closed it meanwhile lost that save: only what the game had handed to the disk was waited for,
//! and the save before it stayed. So before the game is put aside it is asked whether it makes one, with its own function for scripts, on the thread and at
//! the moment where those run ([`scripts_ran`]); and while it does, the end waits ([`let_end`]), [`MOST`] at the most: the launcher ends the game itself
//! after eight seconds.
//!
//! Nobody waits where nobody can answer: a game that stands still, or shows a menu in which no scripts run, ends as before.
//! `SHIRAZ_SAVE_LET_END=0`: always so.
//!
//! That it is so and which function answers is from Mandy classic (c8bfdef05, GPL-3.0-or-later); the rest was written here.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::fixes::code::Code;

/// The game's function for scripts that says whether it is making a save, and its code.
const IS_SAVING: (usize, Code) = (0x446_00C0, Code::new(77, 0x4c2e_7b10_5f0b_80ab));

/// The most the end waits for a save, all in all, and for one answer.
const MOST: Duration = Duration::from_secs(4);
const ANSWERS_IN: Duration = Duration::from_secs(1);
/// Scripts ran within so long: they still do. (A frame at 5 a second is 200 ms.)
const LATELY: Duration = Duration::from_millis(600);
const LOOK: Duration = Duration::from_millis(50);

const NOBODY_ASKS: u8 = 0;
const ASKED: u8 = 1;
const NO: u8 = 2;
const YES: u8 = 3;

static ENTRY: AtomicUsize = AtomicUsize::new(0);
static QUESTION: AtomicU8 = AtomicU8::new(NOBODY_ASKS);
/// When scripts ran last, in milliseconds of [`now`], and one more; 0: never.
static RAN: AtomicU64 = AtomicU64::new(0);

/// What the game's functions for scripts are called with.
#[repr(C)]
struct Call {
    arguments: *mut u64,
    results: *mut u64,
    count: i32,
    rest: [u32; 23],
}

#[repr(C, align(16))]
struct Slots([u64; 32]);

fn now() -> u64 {
    static SINCE: OnceLock<Instant> = OnceLock::new();
    SINCE.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Asks the game.
///
/// # Safety
/// `entry` is the game's function of [`IS_SAVING`], and this a thread and a moment in which scripts run.
unsafe fn asks(entry: usize) -> bool {
    let (mut arguments, mut results) = (Slots([0; 32]), Slots([0; 32]));
    let mut call = Call { arguments: arguments.0.as_mut_ptr(), results: results.0.as_mut_ptr(), count: 0, rest: [0; 23] };
    // SAFETY: by contract; what it is called with lives through the call.
    unsafe {
        let is_saving: unsafe extern "system" fn(*mut Call) = std::mem::transmute(entry);
        is_saving(&mut call);
    }
    results.0[0] != 0
}

/// After each update of the game's scripts, on the thread that ran it. The renderer calls it: it has the hook.
pub fn scripts_ran() {
    crate::careful::plays();
    let entry = ENTRY.load(Acquire);
    if entry == 0 {
        return;
    }
    RAN.store(now() + 1, Relaxed);
    if QUESTION.load(Relaxed) == ASKED {
        // SAFETY: compared when it was stored; scripts ran here a moment ago.
        let answer = if unsafe { asks(entry) } { YES } else { NO };
        // (Only while somebody still wants to know.)
        let _ = QUESTION.compare_exchange(ASKED, answer, AcqRel, Relaxed);
    }
}

/// What became of the save there was as the game had to end.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ended {
    /// The game made none, or could not be asked.
    None,
    Done,
    /// The time was over, or the game no longer answered.
    Unknown,
}

/// Before the game is put aside, on a thread of ours: a save it is making is let end.
pub fn let_end() {
    crate::careful::in_good_order();
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ENTRY.load(Acquire) == 0 || ONCE.swap(true, AcqRel) {
        return;
    }
    let began = Instant::now();
    match waits(MOST, ANSWERS_IN) {
        Ended::None => {}
        Ended::Done => tracing::info!("saves: the save the game was making was waited for ({:.1} s)", began.elapsed().as_secs_f64()),
        Ended::Unknown => tracing::warn!("saves: the game was making a save and did not come to its end in {:.1} s: it may be lost, the one before it is there", began.elapsed().as_secs_f64()),
    }
}

fn waits(most: Duration, answers_in: Duration) -> Ended {
    let (began, mut was) = (Instant::now(), false);
    loop {
        let ran = RAN.load(Relaxed);
        if !was && (ran == 0 || now().saturating_sub(ran) > LATELY.as_millis() as u64) {
            return Ended::None;
        }
        QUESTION.store(ASKED, Release);
        let asked = Instant::now();
        let answer = loop {
            match QUESTION.load(Acquire) {
                ASKED if asked.elapsed() < answers_in && began.elapsed() < most => std::thread::sleep(Duration::from_millis(5)),
                answer => break answer,
            }
        };
        QUESTION.store(NOBODY_ASKS, Release);
        match answer {
            YES if began.elapsed() < most => was = true,
            NO => return if was { Ended::Done } else { Ended::None },
            _ => return if was || answer == YES { Ended::Unknown } else { Ended::None },
        }
        std::thread::sleep(LOOK);
    }
}

/// Before the game runs.
pub(crate) fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != crate::fixes::BUILD {
        return;
    }
    if !crate::careful::new("SHIRAZ_SAVE_LET_END") {
        tracing::info!("saves: one the game is making as it is closed is not waited for (SHIRAZ_SAVE_LET_END)");
        return;
    }
    // SAFETY: inside the program of this build, mapped at `base`.
    if unsafe { IS_SAVING.1.read(base + IS_SAVING.0) }.is_none() {
        tracing::warn!("saves: the game's own word on whether it saves is not where it was: a save it is making as it is closed is not waited for");
        return;
    }
    ENTRY.store(base + IS_SAVING.0, Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    static SAVES_FOR: AtomicU32 = AtomicU32::new(0);

    /// The game's side: a save for so many more questions.
    unsafe extern "system" fn is_saving(call: *mut Call) {
        // SAFETY: what `asks` gave.
        let call = unsafe { &mut *call };
        assert_eq!(call.count, 0);
        let left = SAVES_FOR.load(Relaxed);
        SAVES_FOR.store(left.saturating_sub(1), Relaxed);
        // SAFETY: the first of its results.
        unsafe { *call.results = u64::from(left > 0) };
    }

    /// (One test: there is one game in a program.)
    #[test]
    fn a_save_under_way_is_waited_for_and_nothing_else_is() {
        let began = Instant::now();
        assert_eq!(waits(MOST, ANSWERS_IN), Ended::None, "no scripts ran yet");
        ENTRY.store(is_saving as *const () as usize, Release);
        // The game's updates, for as long as this says.
        static RUNS: AtomicBool = AtomicBool::new(true);
        let game = std::thread::spawn(|| {
            while RUNS.load(Relaxed) {
                scripts_ran();
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        while RAN.load(Relaxed) == 0 {
            std::thread::yield_now();
        }
        assert_eq!(waits(MOST, ANSWERS_IN), Ended::None, "it makes none");
        assert!(began.elapsed() < Duration::from_secs(2));
        SAVES_FOR.store(4, Relaxed);
        assert_eq!(waits(MOST, ANSWERS_IN), Ended::Done);
        assert_eq!(SAVES_FOR.load(Relaxed), 0);
        // One that never ends holds nobody up for good.
        SAVES_FOR.store(u32::MAX, Relaxed);
        let began = Instant::now();
        assert_eq!(waits(Duration::from_millis(300), ANSWERS_IN), Ended::Unknown);
        assert!(began.elapsed() < Duration::from_secs(1));
        // Nor does a game that stands still while it saves; and one that stood still before is not asked.
        RUNS.store(false, Relaxed);
        game.join().unwrap();
        assert_eq!(QUESTION.load(Relaxed), NOBODY_ASKS);
        RAN.store(now() + 1, Relaxed);
        let began = Instant::now();
        assert_eq!(waits(MOST, Duration::from_millis(100)), Ended::None);
        assert!(began.elapsed() < Duration::from_secs(1));
        ENTRY.store(0, Release);
    }
}
