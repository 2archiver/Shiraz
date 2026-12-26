//! Shiraz 3.4: the first entry into the world waits for the disk (on by default,
//! `SHIRAZ_FIRST_WORLD_WAIT=0` turns it off; never with Benchmark mode).
//!
//! On the user's GTX 1650 laptop, with the game on a hard disk, the player sometimes starts on top
//! of their own car on the first load after the game starts, and the police then arrest them;
//! later loads are fine. In every recent log (3.0 to 3.2) the first entry into the world came with
//! 600 to 1,800 of the game's streaming reads still waiting, the oldest up to 3.5 s old, where
//! later entries often had none. The idea, not proven: the game places the player and the car
//! before the ground and the car have loaded on a cold disk. So, at the first entries into the
//! world (`larp_hle::screentimes` asks, [`ask`]), the title's next present waits on its own
//! presenting thread, before it takes any lock, until at most [`LEFT`] reads wait or [`CAP`]
//! has passed. The game holds still meanwhile (it waits for its presents); the reads go on in
//! the layer's own read workers, and the window's own thread keeps it answering.
//!
//! One line each time: how long it waited, the reads at the start and left at the end, and
//! whether it stopped at the cap.
//!
//! Shiraz 3.6: the user was still put inside their car on 3.5's first load. In that log
//! (2026-12-27 log2) the two holds came on the first, near-empty world frames, and 3.5 took the
//! first cutscene after them as the end of the first load: the game's own scripted camera came
//! 11 s later with 4,910 reads waiting and handed the player control 24 s after that with 542
//! still waiting, the oldest 25 s old, unheld. So now the first load's first scripted camera is
//! held where it starts and where it hands back to the world ([`ask`] from
//! `larp_hle::screentimes`), before the first load counts as over. A hold also ends once the
//! reads stop going down for [`STALLED`] (a read stuck on the disk would otherwise keep every
//! hold to its cap), and all of a run's holds together last at most [`BUDGET`]. The hold's line
//! now says how far the game's own clock went on meanwhile (`crate::gamespeed`): near nothing if
//! the game's step really stands still while its present waits, which is inferred from its
//! 1/15 s step cap and not yet shown.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Reads left that count as loaded: the game keeps streaming as it plays.
pub const LEFT: usize = 16;
/// The longest a hold lasts, so that the game still gets into the world quickly.
pub const CAP: Duration = Duration::from_secs(15);
/// The most holds in a run: two at the first world entries, two at the first scripted camera.
pub const MOST: u32 = 4;
/// All of a run's holds together, so that startup stays quick.
pub const BUDGET: Duration = Duration::from_secs(30);
/// A hold ends once the reads waiting have not gone below their lowest for this long.
pub const STALLED: Duration = Duration::from_secs(4);

static ASKED: AtomicBool = AtomicBool::new(false);
static HOLDS: AtomicU32 = AtomicU32::new(0);
/// Milliseconds held so far this run.
static HELD_MS: AtomicU64 = AtomicU64::new(0);

/// Whether the switch is on: `1`, `on`, `true` or `yes`, and never in Benchmark mode.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("SHIRAZ_FIRST_WORLD_WAIT").ok();
        // On by default (the user: fixes are normal behavior); `0` turns it off.
        let on = !crate::texheap::switch_off(asked.as_deref()) && !crate::bench::on();
        tracing::info!(
            on,
            left = LEFT,
            cap_s = CAP.as_secs(),
            most = MOST,
            budget_s = BUDGET.as_secs(),
            "first world entry: waits for the game's streaming reads before the world starts \
             and at the first load's first scripted camera (Shiraz 3.4, 3.6; SHIRAZ_FIRST_WORLD_WAIT=0 turns it \
             off, never with Benchmark mode)"
        );
        on
    })
}

/// The screen watch saw the world come up, or the first load's first scripted camera start or
/// end: the next present holds, while holds and time are left.
pub fn ask() {
    if on() && HOLDS.load(Relaxed) < MOST && HELD_MS.load(Relaxed) < BUDGET.as_millis() as u64 {
        ASKED.store(true, Relaxed);
    }
}

/// Shiraz 3.5: the first load is over, so no hold comes again this run. In the long 3.4 log the
/// second hold came 13 minutes into play, after one of the game's own short pauses, and froze
/// the picture for 3.9 s; the holds are only for the first load after the game starts.
pub fn first_load_over() {
    static SAID: AtomicBool = AtomicBool::new(false);
    HOLDS.store(MOST, Relaxed);
    ASKED.store(false, Relaxed);
    if on() && !SAID.swap(true, Relaxed) {
        tracing::info!("first world entry: the first load is over (the game is in play), no more holds this run");
    }
}

/// Shiraz 3.6: as [`first_load_over`], but a hold already asked for still comes (the one where
/// the first load's scripted camera hands the player control).
pub fn first_load_over_after_hold() {
    let asked = ASKED.load(Relaxed);
    first_load_over();
    if asked {
        ASKED.store(true, Relaxed);
    }
}

/// Why a hold ends, if it does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Loaded,
    Stalled,
    Cap,
}

/// `waiting` reads now, `waited` into the hold, `cap` its longest (the cap or what is left of the
/// budget), `since_lower`: how long since the reads were last lower than ever in this hold.
fn end(waiting: usize, waited: Duration, cap: Duration, since_lower: Duration) -> Option<End> {
    if waiting <= LEFT {
        Some(End::Loaded)
    } else if waited >= cap {
        Some(End::Cap)
    } else if since_lower >= STALLED {
        Some(End::Stalled)
    } else {
        None
    }
}

/// This hold's longest: [`CAP`], or what is left of [`BUDGET`].
fn cap_now(held_ms: u64) -> Duration {
    CAP.min(BUDGET.saturating_sub(Duration::from_millis(held_ms)))
}

/// At the top of the title's present, on its presenting thread, before any lock.
pub(crate) fn at_present() {
    if !ASKED.swap(false, Relaxed) {
        return;
    }
    let hold = HOLDS.fetch_add(1, Relaxed) + 1;
    let start = Instant::now();
    let cap = cap_now(HELD_MS.load(Relaxed));
    let game_at_start = crate::gamespeed::game_time_us();
    let (at_start, oldest_ms) = crate::screentimes::reads_waiting();
    let (mut lowest, mut lower_at) = (at_start, start);
    let why = loop {
        let (waiting, _) = crate::screentimes::reads_waiting();
        let now = Instant::now();
        if waiting < lowest {
            (lowest, lower_at) = (waiting, now);
        }
        if let Some(why) = end(waiting, now - start, cap, now - lower_at) {
            break (why, waiting);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let waited_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    HELD_MS.fetch_add(waited_ms, Relaxed);
    let game_ms = game_at_start.zip(crate::gamespeed::game_time_us()).map(|(a, b)| b.saturating_sub(a) / 1000);
    tracing::info!(
        hold,
        waited_ms,
        reads_at_start = at_start,
        oldest_read_ms_at_start = oldest_ms,
        reads_left = why.1,
        hit_cap = why.0 == End::Cap,
        stalled = why.0 == End::Stalled,
        game_clock_ms_meanwhile = ?game_ms,
        held_ms_this_run = HELD_MS.load(Relaxed),
        "first world entry: held until the game's streaming reads were done"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_ends_once_the_reads_are_done_stuck_or_at_the_cap() {
        let s = Duration::from_secs;
        let ms = Duration::from_millis;
        assert_eq!(end(0, s(0), CAP, s(0)), Some(End::Loaded));
        assert_eq!(end(LEFT, s(1), CAP, s(0)), Some(End::Loaded));
        assert_eq!(end(LEFT + 1, s(1), CAP, s(0)), None);
        assert_eq!(end(1500, CAP - ms(1), CAP, s(1)), None);
        assert_eq!(end(1500, CAP, CAP, s(0)), Some(End::Cap));
        // The 3.5 log's handover: 542 reads, the oldest 25 s old: a stuck read ends it early.
        assert_eq!(end(540, s(5), CAP, STALLED), Some(End::Stalled));
        assert_eq!(end(540, s(5), CAP, STALLED - ms(1)), None);
        assert!(CAP <= s(15), "quick startup still gets into the world quickly");
        // The 3.5 log's first load held 5.7 s and 2.3 s: 22 s left for the scripted camera.
        assert_eq!(cap_now(8_000), CAP);
        assert_eq!(cap_now(20_000), s(10));
        assert_eq!(cap_now(31_000), s(0));
    }
}
