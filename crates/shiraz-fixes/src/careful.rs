//! What is new in a version of Shiraz stands back by itself where the game keeps ending badly with it (Shiraz's own, for both renderers).
//!
//! Each part that is new in 4.1 falls back where it can see that something is wrong: a place that isn't as it should be, memory that can't be made, a card
//! that says a job left out has something to do. What none of them can see is a crash or a card that hangs. So a file says that the game runs, and that it
//! ran well: it was closed in good order, or played for [`WELL`]. After [`BAD`] starts in a row that ended otherwise, the next ones go without all that
//! asks [`new`], as the version before did. If one of those ends badly as well, the new parts are not to blame and come back; else they are tried again
//! after [`WITHOUT`] starts, and one more bad end is enough then. `SHIRAZ_CAREFUL=0`: nothing of this; a part whose own switch says `1` is there anyway.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::switch;

/// Which new parts these are: another number with the next ones.
const TAKE: u32 = 43;
const BAD: u32 = 2;
const WITHOUT: u32 = 5;
const WELL: Duration = Duration::from_secs(15 * 60);
/// Scripts that did not run for longer: that was no play.
const GAP: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Starts {
    /// Bad ends in a row, with the new parts.
    bad: u32,
    /// Starts still to go without them.
    without: u32,
    /// One runs, or ended without a word.
    runs: bool,
}

impl Starts {
    fn read(said: &str) -> Starts {
        let mut words = said.split_whitespace();
        let mut number = || words.next().and_then(|w| w.parse::<u32>().ok());
        match (number(), number(), number(), number()) {
            (Some(TAKE), Some(bad), Some(without), Some(runs)) => Starts { bad: bad.min(BAD), without: without.min(WITHOUT), runs: runs != 0 },
            _ => Starts::default(),
        }
    }

    fn words(self) -> String {
        format!("{TAKE} {} {} {}\n", self.bad, self.without, u8::from(self.runs))
    }

    /// A start, after what the last one left.
    fn begins(mut self) -> Starts {
        if self.runs {
            if self.without != 0 {
                self = Starts::default();
            } else {
                self.bad += 1;
            }
        }
        if self.bad >= BAD {
            (self.bad, self.without) = (BAD - 1, WITHOUT);
        }
        self.runs = true;
        self
    }

    /// This one was fine. `played`: it was played long enough to say so of the new parts.
    fn ends_well(mut self, played: bool) -> Starts {
        if self.runs {
            self.runs = false;
            if self.without != 0 {
                self.without -= 1;
            } else if played {
                self.bad = 0;
            }
        }
        self
    }
}

struct Run {
    file: PathBuf,
    starts: Starts,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static STANDS_BACK: AtomicBool = AtomicBool::new(false);
/// Milliseconds played; from [`WELL`] on nobody counts.
static PLAYED: AtomicU64 = AtomicU64::new(0);

/// Whether this is a run in Benchmark mode (`SHIRAZ_BENCHMARK`, docs/BENCHMARK.md). There all of the game's work is done as the game asks for it, also
/// where the card says that nothing comes of it, and its shapes are drawn with its mesh programs: the rubric counts the calls, not the pixels.
pub fn benchmark() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SHIRAZ_BENCHMARK").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes")))
}

/// Before anything that is new begins. `folder`: where a file of ours can be, one for each `renderer`.
pub(crate) fn begins(folder: Option<&Path>, renderer: &str) {
    let Some(folder) = folder.filter(|_| switch::on_by_default("SHIRAZ_CAREFUL")) else { return };
    let file = folder.join(format!("new-parts-{renderer}.txt"));
    let before = std::fs::read_to_string(&file).map(|said| Starts::read(&said)).unwrap_or_default();
    let starts = before.begins();
    if std::fs::write(&file, starts.words()).is_err() {
        return;
    }
    STANDS_BACK.store(starts.without != 0, Relaxed);
    if starts.without != 0 {
        tracing::warn!(
            "what is new in this version stands back for this start ({} more after it): the game ended badly {BAD} times in a row with it (SHIRAZ_CAREFUL=0: never)",
            starts.without - 1
        );
    } else if before.runs {
        tracing::info!("the last start did not end in good order; what is new in this version {}", if before.without != 0 { "was not there, and is back" } else { "stays, once more" });
    }
    *RUN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Run { file, starts });
}

/// Whether a part that is new in this version is there: unless its switch says no, or the game kept ending badly with the new ones.
pub fn new(switch: &str) -> bool {
    if STANDS_BACK.load(Relaxed) { std::env::var(switch).is_ok_and(|v| !v.trim().is_empty()) && switch::on_by_default(switch) } else { switch::on_by_default(switch) }
}

pub(crate) fn stands_back() -> bool {
    STANDS_BACK.load(Relaxed)
}

fn says(change: impl FnOnce(Starts) -> Starts) {
    if let Some(run) = RUN.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        let after = change(run.starts);
        if after != run.starts && std::fs::write(&run.file, after.words()).is_ok() {
            run.starts = after;
        }
    }
}

/// The game is closed by the player, by Stop in the launcher, or by itself.
pub fn in_good_order() {
    says(|starts| starts.ends_well(false));
}

/// The card is lost, or the game stands still for good: that counts however long it was played.
pub(crate) fn badly() {
    says(|starts| Starts { runs: true, ..starts });
}

/// After each update of the game's scripts, on the one thread they run on.
pub(crate) fn plays() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static SINCE: OnceLock<Instant> = OnceLock::new();
    let played = PLAYED.load(Relaxed);
    if played >= WELL.as_millis() as u64 {
        return;
    }
    let now = SINCE.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let took = now.saturating_sub(LAST.swap(now, Relaxed));
    if took > GAP.as_millis() as u64 {
        return;
    }
    PLAYED.store(played + took, Relaxed);
    if played + took >= WELL.as_millis() as u64 {
        says(|starts| starts.ends_well(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_bad_ends_in_a_row_are_enough() {
        let first = Starts::default().begins();
        assert_eq!(first, Starts { bad: 0, without: 0, runs: true });
        let second = first.begins();
        assert_eq!((second.bad, second.without), (1, 0));
        let third = second.begins();
        assert_eq!((third.bad, third.without), (1, WITHOUT));
        // All is well without the new parts: they are tried again later, and one bad end is enough then.
        let mut at = third;
        for left in (1..WITHOUT).rev() {
            at = at.ends_well(true).begins();
            assert_eq!(at.without, left);
        }
        at = at.ends_well(false).begins();
        assert_eq!((at.bad, at.without), (1, 0));
        assert_eq!(at.begins().without, WITHOUT);
        // Or they are fine after all.
        assert_eq!(at.ends_well(true), Starts::default());
    }

    #[test]
    fn a_bad_end_without_the_new_parts_was_not_theirs() {
        let without = Starts { bad: 1, without: 3, runs: true };
        assert_eq!(without.begins(), Starts { runs: true, ..Starts::default() });
    }

    #[test]
    fn closing_the_game_early_says_nothing_of_them_and_nothing_twice() {
        let at = Starts { bad: 1, without: 0, runs: true }.ends_well(false);
        assert_eq!(at, Starts { bad: 1, without: 0, runs: false });
        assert_eq!(at.begins().bad, 1);
        let without = Starts { bad: 1, without: 3, runs: true }.ends_well(true);
        assert_eq!(without.ends_well(false), without);
    }

    #[test]
    fn what_the_file_says_is_read_back_and_another_versions_is_not() {
        let at = Starts { bad: 1, without: 4, runs: true };
        assert_eq!(Starts::read(&at.words()), at);
        for odd in ["", "40 1 4 1", "41 1", "x y z", "41 a 4 1"] {
            assert_eq!(Starts::read(odd), Starts::default(), "{odd:?}");
        }
    }
}
