//! The engine lights and computes beside its drawing again, and the card itself says how much of that is worth it, for both renderers (`SHIRAZ_BESIDE`).
//!
//! On the consoles the engine sends some of a frame's computing to queues of its own, and the card does it while it draws shapes: a card that waits for
//! triangles has little to do for its shading units. Every PC version of it since the first had that turned off without a word: they give the engine more
//! than its own five recording threads, each thread needs a second context for such work, and the engine has twelve contexts in all. On a processor with
//! twelve threads or fewer the sixth recording thread buys nothing where the card is the slow part, so there the engine keeps its five, and with them its
//! own way of computing ([`threads`]).
//!
//! How much it brings depends on the card (Tequila measured 1.2 of 24 ms on an RTX 4080 where the picture was left alone, and a loss with all of it beside
//! other work of its own; the first GTX 16 that was asked, a player's 1660 Ti, lost 1.5 % with all of it and 6 % with a part). So a PC begins without it, and it is measured where it is played: the engine has a word with a bit for each kind of work that may
//! go there, and reads it once a frame. While the game is played, stretches of a few seconds with all of that work beside the drawing, with the part of
//! it that was worth it elsewhere, and with none take turns, each compared with those of none before and behind it, so that a scene that grows heavier
//! counts for none of them. What made frames shorter stays ([`super::trial`]), and is what the next start begins with. It is looked at again until the same
//! has come out [`SURE`] times in a row: the looking has a price too, where it is no gain.
//!
//! In a pause nothing goes beside the drawing: the menu's pages leave stretches of the frame out ([`super::settings_pages`]), and nobody may wait for one.
//! If the card was lost while something did, the next starts of this version leave it be, with as many recording threads as before.
//!
//! The word, where it is handed over and which bits were worth it: Hustler V1 and Tequila (GPL-3.0-or-later). The turns, the measuring and the rest are Shiraz's.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::trial::{LOOKS, Trial};

/// Places in the one build. The kinds of work that may go beside the drawing: a word
/// for the frame that is prepared; the engine's call that copies it for the threads that record that frame, behind which nobody asks for the old one any
/// more, nor yet for the next.
const KINDS: usize = 0x76B_8FE0;
const HANDED: usize = 0x3D9_5E49;
const HANDED_BYTES: [u8; 5] = [0xE8, 0xE2, 0x36, 0x89, 0xFE];
/// The byte with the reasons for a pause.
const REASONS: usize = 0x744_6278;

/// All that the engine would have there, and what made frames shorter wherever it was measured.
const ALL: u32 = 0xDE4F;
const EARLY: u32 = 0x5C43;
const CHOICES: &[u32] = &[ALL, EARLY];

/// What came out so many times in a row is not measured any more.
const SURE: u32 = 3;

/// With so many processors or fewer the engine keeps its own five recording threads.
const FEW: usize = 12;

/// Which attempt this is: another number once the cause of a lost card was found.
const TAKE: &str = "1";
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);
/// Frames with something beside the drawing were handed over up to here: the kinds of the last one.
static LAST: AtomicU32 = AtomicU32::new(0);
/// Whether the engine has its own five recording threads for this.
static KEEPS: AtomicBool = AtomicBool::new(false);
static MEASURES: AtomicBool = AtomicBool::new(false);
static MARK: OnceLock<PathBuf> = OnceLock::new();
static ASKED: OnceLock<Asked> = OnceLock::new();
/// What came out last, and how many times in a row.
static CAME_OUT: Mutex<(u32, u32)> = Mutex::new((0, 0));

/// What `SHIRAZ_BESIDE` says: `0` nothing (and as many recording threads as before), `1` or `all`, `early`, or kinds of work (hexadecimal) for good;
/// else the card is asked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    No,
    Always(u32),
    Tries(u32),
    /// It said so often enough.
    Knows(u32),
}

fn asked(said: Option<&str>, mark: Option<&str>) -> Asked {
    match said.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => return Asked::No,
        Some("1" | "on" | "all" | "true" | "yes") => return Asked::Always(ALL),
        Some("early") => return Asked::Always(EARLY),
        Some(kinds) => {
            if let Ok(kinds) = u32::from_str_radix(kinds.trim_start_matches("0x"), 16) {
                return Asked::Always(kinds & ALL);
            }
        }
        None => {}
    }
    if mark.is_some_and(|mark| mark.split_whitespace().eq(["lost", TAKE])) {
        // (What a later version cured is tried again.)
        return Asked::No;
    }
    match kept(mark) {
        Some((kinds, times)) if times >= SURE => Asked::Knows(kinds),
        Some((kinds, _)) => Asked::Tries(kinds),
        None => Asked::Tries(0),
    }
}

/// What a mark of ours says was kept, and how many times in a row that came out (4.1 didn't write that).
fn kept(mark: Option<&str>) -> Option<(u32, u32)> {
    let mut words = mark?.split_whitespace();
    let kinds = words.next().filter(|&word| word == "kept").and_then(|_| u32::from_str_radix(words.next()?, 16).ok())?;
    Some((kinds & ALL, words.next().and_then(|times| times.parse().ok()).unwrap_or(1)))
}

/// `now` came out, behind what came out before.
fn again(before: (u32, u32), now: u32) -> (u32, u32) {
    (now, if before.0 == now { before.1.saturating_add(1) } else { 1 })
}

/// Before the engine gets its recording threads. `folder`: where a file of ours can be, one for each `renderer`. Another build is left alone.
pub fn begins(blake3_hex: &str, folder: Option<&Path>, renderer: &str) {
    crate::careful::begins(folder, renderer);
    crate::xess_queue::begins(folder, renderer);
    crate::workers::begins(folder, renderer);
    if blake3_hex != crate::BUILD {
        return;
    }
    let mark = folder.map(|folder| folder.join(format!("beside-the-drawing-{renderer}.txt")));
    let said = mark.as_deref().and_then(|mark| std::fs::read_to_string(mark).ok());
    let switch = std::env::var("SHIRAZ_BESIDE").ok();
    let _ = ASKED.set(if switch.is_none() && crate::careful::stands_back() { Asked::No } else { asked(switch.as_deref(), said.as_deref()) });
    if let Some(was) = kept(said.as_deref()) {
        *CAME_OUT.lock().unwrap_or_else(PoisonError::into_inner) = was;
    }
    if let Some(mark) = mark {
        let _ = MARK.set(mark);
    }
}

/// Whether the engine keeps its own five recording threads, on a PC with so many processors, for the sake of its work beside the drawing. (`queues`: whether
/// the renderer has a queue of the card's for that.)
pub fn threads(processors: usize, queues: bool) -> bool {
    let keeps = queues && processors <= FEW && ASKED.get().is_some_and(|asked| *asked != Asked::No);
    KEEPS.store(keeps, Relaxed);
    keeps
}

/// Where the engine's settings have a byte that says whether it computes beside its drawing at all.
pub const SETTING: usize = 0x4F0;

/// What that byte is to be, where the engine has `own` and the player `chose` something or nothing; none: as it is.
pub fn setting(own: bool, chose: Option<bool>) -> Option<bool> {
    if !KEEPS.load(Relaxed) {
        return None;
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::info!("work beside the drawing: the game's own setting was {}, the player's {chose:?}", if own { "on" } else { "off" }));
    Some(chose.unwrap_or(true))
}

/// Looks after it from now on. `steady`: one run is to be like the other, nothing is tried.
///
/// # Safety
/// The retail build's program is mapped at `base` (its hash), with its own five recording threads, and does not run yet.
pub unsafe fn install(base: usize, steady: bool) {
    if !KEEPS.load(Relaxed) {
        return;
    }
    let trial = match ASKED.get() {
        Some(&Asked::Always(kinds) | &Asked::Knows(kinds)) => Trial::new(CHOICES, kinds, false),
        Some(&Asked::Tries(kinds)) => Trial::new(CHOICES, kinds, !steady),
        _ => return,
    };
    let kept = trial.kept;
    *TRIAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(trial);
    BASE.store(base, Release);
    // SAFETY: the caller's word; the call's bytes are compared.
    match unsafe { super::fixes::place::call_after(base + HANDED, &HANDED_BYTES, handed_over, 0) } {
        Ok(()) => tracing::info!("work beside the drawing: on, as on the consoles; it begins with {} (SHIRAZ_BESIDE=0: off)", name(kept)),
        Err(e) => tracing::warn!("work beside the drawing: on, all of it, and never measured: {e}"),
    }
}

/// Behind the engine's call that hands a frame over: what may in the next one.
fn handed_over(_: usize, _: usize) {
    let base = BASE.load(Acquire);
    // SAFETY: a byte of the engine's own.
    let paused = unsafe { ((base + REASONS) as *const u8).read_volatile() } != 0;
    let mut trial = TRIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(trial) = trial.as_mut() else { return };
    // (Two things measured at a time say nothing of either.)
    let verdict = trial.frame(Instant::now(), paused || !trial.going && (crate::shapes::is_measured() || crate::early::is_measured() || crate::workers::is_measured()));
    let may = trial.may(paused);
    MEASURES.store(trial.going, Relaxed);
    LAST.store(may, Relaxed);
    // SAFETY: the engine's word, which others only read.
    unsafe { ((base + KINDS) as *mut u32).write_volatile(may) };
    if let Some(v) = verdict {
        let mut came_out = CAME_OUT.lock().unwrap_or_else(PoisonError::into_inner);
        *came_out = again(*came_out, v.kept);
        if let Some(mark) = MARK.get() {
            let _ = std::fs::write(mark, format!("kept {:x} {}", came_out.0, came_out.1));
        }
        if came_out.1 >= SURE {
            trial.is_done();
        }
        tracing::info!(
            "work beside the drawing: measured in play, {LOOKS} times each against none of it (a frame took {:.1} ms): all of it {} of a frame's time, the \
             early part {}; kept: {} (the same {} times in a row; {SURE} are enough)",
            v.frame,
            v.worth[0].per_cent(),
            v.worth[1].per_cent(),
            name(v.kept),
            came_out.1
        );
    }
}

/// Whether it is being measured now: nobody else may measure anything meanwhile.
pub(crate) fn measures() -> bool {
    MEASURES.load(Relaxed)
}

fn name(kinds: u32) -> String {
    match kinds {
        0 => "none".into(),
        ALL => "all of it".into(),
        EARLY => "the early part".into(),
        other => format!("{other:#x}"),
    }
}

/// The card is lost. If something ran beside the drawing, the next starts of this version leave that be.
pub fn card_lost() {
    crate::careful::badly();
    crate::xess_queue::card_lost();
    if LAST.load(Relaxed) != 0
        && let Some(mark) = MARK.get()
        && std::fs::write(mark, format!("lost {TAKE}")).is_ok()
    {
        tracing::warn!("work beside the drawing: the card was lost while there was some; the next starts go without it");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trial::{Verdict, Worth, mean};
    use std::time::Duration;

    /// Plays for `seconds`: a frame takes `ms(kinds, second)`.
    fn plays(trial: &mut Trial, from: &mut Instant, seconds: f32, ms: impl Fn(u32, f32) -> f32) -> Vec<Verdict> {
        let begun = *from;
        let mut said = Vec::new();
        let mut k = 0u32;
        while (*from - begun).as_secs_f32() < seconds {
            // (Some noise, always the same.)
            k = k.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = 1.0 + ((k >> 16) as f32 / 65_536.0 - 0.5) * 0.2;
            let took = ms(trial.may(false), (*from - begun).as_secs_f32()) * noise;
            *from += Duration::from_secs_f32(took / 1000.0);
            said.extend(trial.frame(*from, false));
        }
        said
    }

    #[test]
    fn what_makes_frames_shorter_stays() {
        let mut at = Instant::now();
        let mut trial = Trial::new(CHOICES, ALL, true);
        assert_eq!(trial.may(false), ALL);
        // The scene grows heavier all the while; the early part is worth 6 %, all of it 3.
        let ms = |kinds: u32, second: f32| (70.0 + second * 0.05) * match kinds { EARLY => 0.94, ALL => 0.97, _ => 1.0 };
        let said = plays(&mut trial, &mut at, 420.0, ms);
        assert_eq!(said.len(), 1);
        assert_eq!((said[0].kept, trial.may(false)), (EARLY, EARLY));
        assert!((said[0].worth[1].by + 0.06).abs() < 0.02 && (said[0].worth[0].by + 0.03).abs() < 0.02, "{:?}", said[0]);
        // A card of another kind: both cost something. Nothing is tried again before its time.
        assert!(plays(&mut trial, &mut at, 300.0, |_, _| 70.0).is_empty());
        let said = plays(&mut trial, &mut at, 900.0, |kinds, _| if kinds == 0 { 70.0 } else { 74.0 });
        assert_eq!((said.len(), said[0].kept, trial.may(false)), (1, 0, 0));
    }

    #[test]
    fn a_pause_has_nothing_beside_the_drawing_and_counts_for_nothing() {
        let mut at = Instant::now();
        let mut trial = Trial::new(CHOICES, ALL, true);
        assert_eq!(trial.may(true), 0);
        plays(&mut trial, &mut at, 80.0, |_, _| 50.0);
        assert!(trial.going);
        at += Duration::from_millis(20);
        assert!(trial.frame(at, true).is_none());
        assert_eq!((trial.now, trial.before, trial.tried, trial.frames.len()), (0, None, None, 0));
        // A loading screen, too.
        plays(&mut trial, &mut at, 5.0, |_, _| 50.0);
        at += Duration::from_secs(3);
        assert!(trial.frame(at, false).is_none());
        assert_eq!((trial.now, trial.before), (0, None));
        // What a run is told to have stays.
        let mut told = Trial::new(CHOICES, EARLY, false);
        assert!(plays(&mut told, &mut at, 900.0, |_, _| 50.0).is_empty());
        assert_eq!((told.may(false), told.may(true)), (EARLY, 0));
    }

    #[test]
    fn what_is_asked_for_and_what_the_last_run_left() {
        assert_eq!(asked(Some("0"), Some("kept 5c43")), Asked::No);
        assert_eq!(asked(Some(" 1 "), None), Asked::Always(ALL));
        assert_eq!(asked(Some("early"), None), Asked::Always(EARLY));
        assert_eq!(asked(Some("0x40"), None), Asked::Always(0x40));
        assert_eq!(asked(None, None), Asked::Tries(0));
        assert_eq!(asked(Some("maybe"), Some("kept 5c43\n")), Asked::Tries(EARLY));
        assert_eq!(asked(None, Some("kept 0")), Asked::Tries(0));
        assert_eq!(asked(None, Some("lost 1")), Asked::No);
        assert_eq!(asked(None, Some("lost 0.0")), Asked::Tries(0));
        // Three times the same, and it is known.
        assert_eq!(asked(None, Some("kept 5c43 2")), Asked::Tries(EARLY));
        assert_eq!(asked(None, Some("kept 5c43 3\n")), Asked::Knows(EARLY));
        assert_eq!(asked(None, Some("kept 0 7")), Asked::Knows(0));
        assert_eq!(asked(Some("1"), Some("kept 0 7")), Asked::Always(ALL));
        assert_eq!([again((0, 0), 0), again((0, 2), 0), again((0, 2), EARLY)], [(0, 1), (0, 3), (EARLY, 1)]);
    }

    #[test]
    fn a_few_comparisons_that_disagree_prove_nothing() {
        assert!(!Worth::of(&[-0.05, 0.04, -0.03, 0.06, -0.01, 0.02]).pays());
        assert!(Worth::of(&[-0.05, -0.04, -0.06, -0.05, 0.3]).pays());
        assert!(!Worth::of(&[]).pays());
        assert_eq!(mean(&mut [1.0; 30]), 1.0);
    }
}
