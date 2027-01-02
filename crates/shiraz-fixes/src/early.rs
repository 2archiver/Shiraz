//! Whether what the game writes for a frame goes to the card ahead of the frame, beside what the card is at, and what that is worth (`SHIRAZ_EARLY_COPIES`).
//!
//! A console's processor and card share one memory. On a PC what the processor writes for a frame has to go over the bus first, some 30 MB a frame here.
//! Shiraz sent it with the lists that read it, on the queue that draws. In the first 4.1 logs of a GTX 1660 Ti that took the card 4 to 6 ms of each frame,
//! a tenth of its work, in which it drew nothing. A card has a part of its own for copies, which works while it draws. So the bytes now go there as soon as
//! the game says that it is done with them, and are mostly there before the card gets to the frame.
//!
//! How much of it is there in time depends on the PC. So it is measured while the game is played ([`super::trial`]), once: stretches of some seconds as it
//! was between such as it is now. Should the old way be the faster one, it comes back, for good.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::trial::{LOOKS, Trial, Verdict};

/// Which attempt this is: another number once something changed that makes the last measurement worth nothing.
const TAKE: &str = "1";
/// The other way, for [`Trial`]: the usual one is nought.
const WITH_LISTS: u32 = 1;
const CHOICES: &[u32] = &[WITH_LISTS];

static MARK: OnceLock<PathBuf> = OnceLock::new();
static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);
/// For the next frame.
static NOW: AtomicBool = AtomicBool::new(false);
static MEASURES: AtomicBool = AtomicBool::new(false);

/// What an earlier run found out: whether early was the faster way.
fn found(mark: &str) -> Option<bool> {
    let mut words = mark.split_whitespace();
    match (words.next(), words.next()) {
        (Some("early"), Some(TAKE)) => Some(true),
        (Some("lists"), Some(TAKE)) => Some(false),
        _ => None,
    }
}

/// Before the first frame. `folder`: where a file of ours can be. `can`: the card copies beside what it draws. `steady`: one run is to be like the other,
/// nothing is tried. Whether any of it is to be made ready.
pub fn begins(folder: Option<&Path>, can: bool, steady: bool) -> bool {
    if let Some(folder) = folder {
        let _ = MARK.set(folder.join("early-copies.txt"));
    }
    let told = std::env::var("SHIRAZ_EARLY_COPIES").is_ok_and(|v| !v.trim().is_empty());
    let said = MARK.get().and_then(|mark| std::fs::read_to_string(mark).ok()).unwrap_or_default();
    let before = found(&said);
    let on = crate::careful::new("SHIRAZ_EARLY_COPIES") && (told || can && before != Some(false));
    let why = match before {
        _ if told => "SHIRAZ_EARLY_COPIES says so".to_owned(),
        _ if !can => "only on NVIDIA's cards so far".to_owned(),
        None => "nobody measured it on this PC yet".to_owned(),
        Some(_) => format!("measured on this PC before: {}", said.trim()),
    };
    tracing::info!("early copies: what the game writes for a frame goes to the card {} ({why})", if on { "ahead of it, beside the drawing" } else { "with its lists" });
    NOW.store(on, Relaxed);
    if on && !told && !steady && before.is_none() {
        *TRIAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(Trial::new(CHOICES, 0, true));
    }
    on
}

/// A frame ended.
pub fn frame(at: Instant, paused: bool) {
    let mut all = TRIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(trial) = all.as_mut() else { return };
    // (Two things measured at a time say nothing of either.)
    let other = (crate::beside::measures() || crate::shapes::is_measured() || crate::workers::is_measured()) && !trial.going;
    let verdict = trial.frame(at, paused || other);
    NOW.store(trial.may(paused) != WITH_LISTS, Relaxed);
    MEASURES.store(trial.going, Relaxed);
    if let Some(verdict) = verdict {
        tells(&verdict);
        *all = None;
    }
}

fn tells(v: &Verdict) {
    let early = v.kept != WITH_LISTS;
    let said = format!("with its lists took {} of a frame's time against early, a frame {:.1} ms", v.worth[0].per_cent(), v.frame);
    if let Some(mark) = MARK.get() {
        let _ = std::fs::write(mark, format!("{} {TAKE} {said}", if early { "early" } else { "lists" }));
    }
    tracing::info!("early copies: measured in play, {LOOKS} times each: {said}; kept: {}", if early { "early" } else { "with its lists" });
}

/// Whether what is written now goes early.
#[inline]
pub fn now() -> bool {
    NOW.load(Relaxed)
}

/// Whether it is being measured now.
pub(crate) fn is_measured() -> bool {
    MEASURES.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_earlier_run_found_out() {
        assert_eq!(found(""), None);
        assert_eq!(found("early 1 with its lists took +5.0 %"), Some(true));
        assert_eq!(found("lists 1\n"), Some(false));
        assert_eq!(found("lists 0 of an older version"), None);
    }
}
