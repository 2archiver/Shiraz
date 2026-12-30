//! The engine lights and computes beside its drawing again, and the card itself says how much of that is worth it, for both renderers (`SHIRAZ_BESIDE`).
//!
//! On the consoles the engine sends some of a frame's computing to queues of its own, and the card does it while it draws shapes: a card that waits for
//! triangles has little to do for its shading units. Every PC version of it since the first had that turned off without a word: they give the engine more
//! than its own five recording threads, each thread needs a second context for such work, and the engine has twelve contexts in all. On a processor with
//! twelve threads or fewer the sixth recording thread buys nothing where the card is the slow part, so there the engine keeps its five, and with them its
//! own way of computing ([`threads`]).
//!
//! How much it brings depends on the card (Tequila measured 1.2 of 24 ms on an RTX 4080 where the picture was left alone, and a loss with all of it beside
//! other work of its own; nobody measured a GTX 16). So it is measured where it is played: the engine has a word with a bit for each kind of work that may
//! go there, and reads it once a frame. While the game is played, stretches of a few seconds with all of that work beside the drawing, with the part of
//! it that was worth it elsewhere, and with none take turns, each compared with those of none before and behind it, so that a scene that grows heavier
//! counts for none of them. What made frames shorter stays ([`Trial`]), is looked at again after a quarter of an hour, and is what the next start begins with.
//!
//! In a pause nothing goes beside the drawing: the menu's pages leave stretches of the frame out ([`super::settings_pages`]), and nobody may wait for one.
//! If the card was lost while something did, the next starts of this version leave it be, with as many recording threads as before.
//!
//! The word, where it is handed over and which bits were worth it: Hustler V1 and Tequila (GPL-3.0-or-later). The turns, the measuring and the rest are Shiraz's.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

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

/// With so many processors or fewer the engine keeps its own five recording threads.
const FEW: usize = 12;

/// Frames that are not counted behind a change: they were on their way already.
const SETTLES: u32 = 4;
/// A stretch has this many frames and lasts this long, at least.
const FRAMES: usize = 20;
const LASTS: Duration = Duration::from_millis(2500);
/// A frame that took longer is no frame of play.
const NO_FRAME: Duration = Duration::from_millis(400);
/// Play this long without a pause before the first look, and again after this much time.
const BEFORE: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(15 * 60);
/// Which attempt this is: another number once the cause of a lost card was found.
const TAKE: &str = "1";
/// So many comparisons for each choice.
const LOOKS: usize = 12;

/// A choice against none: the middle of what its comparisons said, as a part of a frame's time (less is better), and how sure that is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Worth {
    by: f32,
    give_or_take: f32,
}

impl Worth {
    fn of(said: &[f32]) -> Worth {
        let middle = |all: &mut Vec<f32>| {
            all.sort_by(f32::total_cmp);
            let n = all.len();
            if n == 0 { 0.0 } else { (all[(n - 1) / 2] + all[n / 2]) / 2.0 }
        };
        let by = middle(&mut said.to_vec());
        let apart = middle(&mut said.iter().map(|s| (s - by).abs()).collect());
        // (A median's standard error, by the median distance from it.)
        Worth { by, give_or_take: 1.858 * apart / (said.len().max(1) as f32).sqrt() }
    }

    fn pays(self) -> bool {
        self.by + self.give_or_take < 0.0
    }
}

/// What came out of a trial.
#[derive(Debug, PartialEq)]
struct Verdict {
    kept: u32,
    all: Worth,
    early: Worth,
    /// A frame with nothing beside the drawing, in milliseconds.
    frame: f32,
}

/// Whose turn it is, and what was seen so far.
struct Trial {
    /// What stays while nothing is tried.
    kept: u32,
    /// Since when the game is played without a pause, and when the next look begins (none: never).
    since: Option<Instant>,
    next: Option<Instant>,
    looks: bool,
    going: bool,
    /// The stretch: its choice, frames to leave out, the frames' milliseconds and its begin.
    now: u32,
    settles: u32,
    frames: Vec<f32>,
    begun: Option<Instant>,
    last: Option<Instant>,
    /// The stretch of none before this one, the choice behind it, and which comes next.
    before: Option<f32>,
    tried: Option<(u32, f32)>,
    turn: bool,
    said: [Vec<f32>; 2],
    plain: Vec<f32>,
}

impl Trial {
    fn new(kept: u32, tries: bool) -> Trial {
        Trial {
            kept,
            since: None,
            next: None,
            looks: tries,
            going: false,
            now: kept,
            settles: SETTLES,
            frames: Vec::new(),
            begun: None,
            last: None,
            before: None,
            tried: None,
            turn: false,
            said: [Vec::new(), Vec::new()],
            plain: Vec::new(),
        }
    }

    fn begins(&mut self, choice: u32) {
        self.now = choice;
        self.settles = SETTLES;
        self.frames.clear();
        self.begun = None;
    }

    /// A frame is handed over. What may go beside the drawing in the next one is [`Self::may`] then.
    fn frame(&mut self, at: Instant, paused: bool) -> Option<Verdict> {
        let took = self.last.replace(at).map(|last| at.saturating_duration_since(last));
        let Some(took) = took.filter(|&t| t < NO_FRAME && !paused) else {
            // Not play: what was begun is worth nothing, and the comparisons begin anew with a stretch of none.
            if self.going {
                (self.before, self.tried) = (None, None);
                self.begins(0);
            }
            if paused {
                self.since = None;
            }
            return None;
        };
        let since = *self.since.get_or_insert(at);
        if !self.going {
            let due = self.next.is_none_or(|next| at >= next) && at.saturating_duration_since(since) >= BEFORE;
            if self.looks && due {
                self.said = [Vec::new(), Vec::new()];
                self.plain.clear();
                (self.before, self.tried) = (None, None);
                self.going = true;
                self.begins(0);
            }
            return None;
        }
        if self.settles > 0 {
            self.settles -= 1;
            return None;
        }
        let begun = *self.begun.get_or_insert(at);
        self.frames.push(took.as_secs_f32() * 1000.0);
        if self.frames.len() < FRAMES || at.saturating_duration_since(begun) < LASTS {
            return None;
        }
        let mean = mean(&mut self.frames);
        if self.now != 0 {
            self.tried = Some((self.now, mean));
            self.begins(0);
            return None;
        }
        self.plain.push(mean);
        if let (Some(before), Some((choice, with))) = (self.before, self.tried.take()) {
            self.said[usize::from(choice != ALL)].push(2.0 * with / (before + mean) - 1.0);
        }
        self.before = Some(mean);
        if self.said.iter().all(|said| said.len() >= LOOKS) {
            let [all, early] = [0, 1].map(|k| Worth::of(&self.said[k]));
            let best = if early.by < all.by { (EARLY, early) } else { (ALL, all) };
            self.kept = if best.1.pays() { best.0 } else { 0 };
            let frame = Worth::of(&self.plain).by;
            self.said = [Vec::new(), Vec::new()];
            self.plain.clear();
            (self.going, self.next, self.before) = (false, Some(at + AGAIN), None);
            return Some(Verdict { kept: self.kept, all, early, frame });
        }
        self.turn = !self.turn;
        self.begins(if self.turn { ALL } else { EARLY });
        None
    }

    fn may(&self, paused: bool) -> u32 {
        if paused {
            0
        } else if self.going {
            self.now
        } else {
            self.kept
        }
    }
}

/// The frames of a stretch without its shortest and longest tenth.
fn mean(frames: &mut [f32]) -> f32 {
    frames.sort_by(f32::total_cmp);
    let cut = frames.len() / 10;
    let middle = &frames[cut..frames.len() - cut];
    middle.iter().sum::<f32>() / middle.len().max(1) as f32
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);
/// Frames with something beside the drawing were handed over up to here: the kinds of the last one.
static LAST: AtomicU32 = AtomicU32::new(0);
/// Whether the engine has its own five recording threads for this.
static KEEPS: AtomicBool = AtomicBool::new(false);
static MARK: OnceLock<PathBuf> = OnceLock::new();
static ASKED: OnceLock<Asked> = OnceLock::new();

/// What `SHIRAZ_BESIDE` says: `0` nothing (and as many recording threads as before), `1` or `all`, `early`, or kinds of work (hexadecimal) for good;
/// else the card is asked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    No,
    Always(u32),
    Tries(u32),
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
    match mark.map(str::trim).and_then(|mark| mark.split_once(' ')) {
        // (What a later version cured is tried again.)
        Some(("lost", version)) if version == TAKE => Asked::No,
        Some(("kept", kinds)) => Asked::Tries(u32::from_str_radix(kinds, 16).map_or(ALL, |kinds| kinds & ALL)),
        _ => Asked::Tries(ALL),
    }
}

/// Before the engine gets its recording threads. `folder`: where a file of ours can be, one for each `renderer`. Another build is left alone.
pub fn begins(blake3_hex: &str, folder: Option<&Path>, renderer: &str) {
    crate::careful::begins(folder, renderer);
    crate::xess_queue::begins(folder, renderer);
    if blake3_hex != crate::BUILD {
        return;
    }
    let mark = folder.map(|folder| folder.join(format!("beside-the-drawing-{renderer}.txt")));
    let said = mark.as_deref().and_then(|mark| std::fs::read_to_string(mark).ok());
    let switch = std::env::var("SHIRAZ_BESIDE").ok();
    let _ = ASKED.set(if switch.is_none() && crate::careful::stands_back() { Asked::No } else { asked(switch.as_deref(), said.as_deref()) });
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
        Some(&Asked::Always(kinds)) => Trial::new(kinds, false),
        Some(&Asked::Tries(kinds)) => Trial::new(kinds, !steady),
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
    let verdict = trial.frame(Instant::now(), paused);
    let may = trial.may(paused);
    LAST.store(may, Relaxed);
    // SAFETY: the engine's word, which others only read.
    unsafe { ((base + KINDS) as *mut u32).write_volatile(may) };
    if let Some(v) = verdict {
        if let Some(mark) = MARK.get() {
            let _ = std::fs::write(mark, format!("kept {:x}", v.kept));
        }
        let per_cent = |w: Worth| format!("{:+.1} % (give or take {:.1})", w.by * 100.0, w.give_or_take * 100.0);
        tracing::info!(
            "work beside the drawing: measured in play, {LOOKS} times each against none of it (a frame took {:.1} ms): all of it {} of a frame's time, the \
             early part {}; kept: {}",
            v.frame,
            per_cent(v.all),
            per_cent(v.early),
            name(v.kept)
        );
    }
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
        let mut trial = Trial::new(ALL, true);
        assert_eq!(trial.may(false), ALL);
        // The scene grows heavier all the while; the early part is worth 6 %, all of it 3.
        let ms = |kinds: u32, second: f32| (70.0 + second * 0.05) * match kinds { EARLY => 0.94, ALL => 0.97, _ => 1.0 };
        let said = plays(&mut trial, &mut at, 420.0, ms);
        assert_eq!(said.len(), 1);
        assert_eq!((said[0].kept, trial.may(false)), (EARLY, EARLY));
        assert!((said[0].early.by + 0.06).abs() < 0.02 && (said[0].all.by + 0.03).abs() < 0.02, "{:?}", said[0]);
        // A card of another kind: both cost something. Nothing is tried again before its time.
        assert!(plays(&mut trial, &mut at, 300.0, |_, _| 70.0).is_empty());
        let said = plays(&mut trial, &mut at, 900.0, |kinds, _| if kinds == 0 { 70.0 } else { 74.0 });
        assert_eq!((said.len(), said[0].kept, trial.may(false)), (1, 0, 0));
    }

    #[test]
    fn a_pause_has_nothing_beside_the_drawing_and_counts_for_nothing() {
        let mut at = Instant::now();
        let mut trial = Trial::new(ALL, true);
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
        let mut told = Trial::new(EARLY, false);
        assert!(plays(&mut told, &mut at, 900.0, |_, _| 50.0).is_empty());
        assert_eq!((told.may(false), told.may(true)), (EARLY, 0));
    }

    #[test]
    fn what_is_asked_for_and_what_the_last_run_left() {
        assert_eq!(asked(Some("0"), Some("kept 5c43")), Asked::No);
        assert_eq!(asked(Some(" 1 "), None), Asked::Always(ALL));
        assert_eq!(asked(Some("early"), None), Asked::Always(EARLY));
        assert_eq!(asked(Some("0x40"), None), Asked::Always(0x40));
        assert_eq!(asked(None, None), Asked::Tries(ALL));
        assert_eq!(asked(Some("maybe"), Some("kept 5c43\n")), Asked::Tries(EARLY));
        assert_eq!(asked(None, Some("kept 0")), Asked::Tries(0));
        assert_eq!(asked(None, Some("lost 1")), Asked::No);
        assert_eq!(asked(None, Some("lost 0.0")), Asked::Tries(ALL));
    }

    #[test]
    fn a_few_comparisons_that_disagree_prove_nothing() {
        assert!(!Worth::of(&[-0.05, 0.04, -0.03, 0.06, -0.01, 0.02]).pays());
        assert!(Worth::of(&[-0.05, -0.04, -0.06, -0.05, 0.3]).pays());
        assert!(!Worth::of(&[]).pays());
        assert_eq!(mean(&mut [1.0; 30]), 1.0);
    }
}
