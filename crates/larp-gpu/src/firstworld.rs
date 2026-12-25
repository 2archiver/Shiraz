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

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Reads left that count as loaded: the game keeps streaming as it plays.
pub const LEFT: usize = 16;
/// The longest a hold lasts, so that the game still gets into the world quickly.
pub const CAP: Duration = Duration::from_secs(15);
/// The most holds in a run.
pub const MOST: u32 = 2;

static ASKED: AtomicBool = AtomicBool::new(false);
static HOLDS: AtomicU32 = AtomicU32::new(0);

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
            "first world entry: waits for the game's streaming reads before the world starts \
             (Shiraz 3.4; SHIRAZ_FIRST_WORLD_WAIT=0 turns it off, never with Benchmark mode)"
        );
        on
    })
}

/// The screen watch saw the world come up: the next present holds, while holds are left.
pub fn ask() {
    if on() && HOLDS.load(Relaxed) < MOST {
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

/// Why a hold ends, if it does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Loaded,
    Cap,
}

fn end(waiting: usize, waited: Duration) -> Option<End> {
    if waiting <= LEFT {
        Some(End::Loaded)
    } else if waited >= CAP {
        Some(End::Cap)
    } else {
        None
    }
}

/// At the top of the title's present, on its presenting thread, before any lock.
pub(crate) fn at_present() {
    if !ASKED.swap(false, Relaxed) {
        return;
    }
    let hold = HOLDS.fetch_add(1, Relaxed) + 1;
    let start = Instant::now();
    let (at_start, oldest_ms) = crate::screentimes::reads_waiting();
    let why = loop {
        let (waiting, _) = crate::screentimes::reads_waiting();
        if let Some(why) = end(waiting, start.elapsed()) {
            break (why, waiting);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    tracing::info!(
        hold,
        waited_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        reads_at_start = at_start,
        oldest_read_ms_at_start = oldest_ms,
        reads_left = why.1,
        hit_cap = why.0 == End::Cap,
        "first world entry: held until the game's streaming reads were done"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_ends_once_the_reads_are_done_or_at_the_cap() {
        let s = Duration::from_secs;
        assert_eq!(end(0, s(0)), Some(End::Loaded));
        assert_eq!(end(LEFT, s(1)), Some(End::Loaded));
        assert_eq!(end(LEFT + 1, s(1)), None);
        assert_eq!(end(1500, CAP - Duration::from_millis(1)), None);
        assert_eq!(end(1500, CAP), Some(End::Cap));
        assert!(CAP <= s(15), "quick startup still gets into the world quickly");
    }
}
