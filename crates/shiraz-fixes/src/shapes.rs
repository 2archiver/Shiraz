//! Whether the game's shapes are drawn with vertex programs in the place of its mesh programs, and what that is worth on this card (`SHIRAZ_SHAPES`).
//!
//! The consoles draw the world with mesh programs: groups of up to 128 corners, which a card of a PC keeps room for until the last triangle of a group is
//! drawn. The studio wrote nearly all of them as vertex programs, and a tool of theirs wrapped them. Taken out again they go through the part of the card
//! that was made for corners. SlopFactory found it and measured 6 to 12 % of a frame on an RTX 5060 Ti, Visix 5 to 8 % more frames on an RTX 5070 laptop
//! (both GPL-3.0-or-later). Nobody measured a GTX 16, the first cards with mesh programs at all.
//!
//! So a PC that has both forms of its pipelines, as one has that played an earlier version, finds out while it is played ([`super::trial`]), once: stretches
//! of some seconds with the mesh programs between such with the vertex programs. Should the mesh programs be the faster ones there, they come back, for
//! good. What came of it stands in the log and in a file of ours, and is looked at again only when a version of Shiraz says so.
//!
//! If the card was lost while vertex programs were drawn with, twice in a row, the next starts go without ([`super::careful`]).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::trial::{LOOKS, Trial, Verdict};

/// Which attempt this is: another number once something changed that makes the last measurement worth nothing.
const TAKE: &str = "1";
/// The other way, for [`Trial`]: the usual one is nought.
const MESHES: u32 = 1;
const CHOICES: &[u32] = &[MESHES];
/// Played so long without a pause before the other pipelines are fetched.
const FETCHES: Duration = Duration::from_secs(40);

/// What an earlier run found out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Found {
    Nothing,
    Vertices,
    Meshes,
}

fn found(mark: Option<&str>) -> Found {
    let mut words = mark.unwrap_or_default().split_whitespace();
    match (words.next(), words.next()) {
        (Some("vertex"), Some(TAKE)) => Found::Vertices,
        (Some("mesh"), Some(TAKE)) => Found::Meshes,
        _ => Found::Nothing,
    }
}

static MARK: OnceLock<PathBuf> = OnceLock::new();
static FOUND: OnceLock<(Found, String)> = OnceLock::new();
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// For the next frame: mesh programs, where their pipelines are there.
static AS_MESHES: AtomicBool = AtomicBool::new(false);
static MEASURES: AtomicBool = AtomicBool::new(false);

/// The measuring of this run.
struct State {
    trial: Trial,
    since: Option<Instant>,
    /// The other form's pipelines were asked for; and are there.
    fetches: bool,
    there: bool,
}

/// `folder`: where a file of ours can be, one for each `renderer`. Before [`on`].
pub fn begins(folder: Option<&Path>, renderer: &str) {
    if let Some(folder) = folder {
        let _ = MARK.set(folder.join(format!("shapes-{renderer}.txt")));
    }
}

fn earlier() -> &'static (Found, String) {
    FOUND.get_or_init(|| {
        let said = MARK.get().and_then(|mark| std::fs::read_to_string(mark).ok());
        (found(said.as_deref()), said.unwrap_or_default().trim().to_owned())
    })
}

fn told() -> bool {
    std::env::var("SHIRAZ_SHAPES").is_ok_and(|v| !v.trim().is_empty())
}

/// Whether this run draws with vertex programs. `can`: the card's maker is one they were measured on.
pub fn on(can: bool) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let bench = crate::careful::benchmark();
        let on = !bench && crate::careful::new("SHIRAZ_SHAPES") && (told() || can && earlier().0 != Found::Meshes);
        let why = match earlier() {
            _ if bench => "Benchmark mode: as the game asks for them".to_owned(),
            _ if told() => "SHIRAZ_SHAPES says so".to_owned(),
            _ if !can => "only NVIDIA's cards were found to be faster with the other way".to_owned(),
            (Found::Nothing, _) => "nobody measured it on this PC yet".to_owned(),
            (_, said) => format!("measured on this PC before: {said}"),
        };
        tracing::info!("shapes: drawn with {} ({why})", if on { "vertex programs in the place of the game's mesh programs" } else { "the game's mesh programs" });
        on
    })
}

/// Measures from now on, if this run is one for that. `steady`: one run is to be like the other, nothing is tried.
pub fn measures(steady: bool) {
    if steady || told() || earlier().0 != Found::Nothing {
        return;
    }
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(State { trial: Trial::new(CHOICES, 0, true), since: None, fetches: false, there: false });
}

/// The other form's pipelines are there (`false`: too few of them to compare anything).
pub fn fetched(enough: bool) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if enough {
        if let Some(state) = state.as_mut() {
            state.there = true;
        }
    } else {
        *state = None;
        tracing::info!("shapes: nothing to compare with: this PC has too few of the mesh programs' pipelines");
    }
}

/// A frame ended. `true`, once: the other form's pipelines of what is drawn with now are wanted, and then [`fetched`].
pub fn frame(at: Instant, paused: bool) -> bool {
    let mut all = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(state) = all.as_mut() else { return false };
    if !state.there {
        if paused || crate::beside::measures() || crate::early::is_measured() || crate::workers::is_measured() {
            state.since = None;
        }
        let since = *state.since.get_or_insert(at);
        let wants = !state.fetches && !paused && at.saturating_duration_since(since) >= FETCHES;
        state.fetches |= wants;
        return wants;
    }
    // (Two things measured at a time say nothing of either.)
    let other = (crate::beside::measures() || crate::early::is_measured() || crate::workers::is_measured()) && !state.trial.going;
    let verdict = state.trial.frame(at, paused || other);
    AS_MESHES.store(state.trial.may(paused) == MESHES, Relaxed);
    MEASURES.store(state.trial.going, Relaxed);
    if let Some(verdict) = verdict {
        tells(&verdict);
        *all = None;
    }
    false
}

fn tells(v: &Verdict) {
    let worth = v.worth[0];
    let word = if v.kept == MESHES { "mesh" } else { "vertex" };
    let said = format!("the mesh programs took {} of a frame's time against the vertex programs, a frame {:.1} ms", worth.per_cent(), v.frame);
    if let Some(mark) = MARK.get() {
        let _ = std::fs::write(mark, format!("{word} {TAKE} {said}"));
    }
    tracing::info!("shapes: measured in play, {LOOKS} times each: {said}; kept: the {word} programs");
}

/// Whether this frame's shapes are to be drawn with the game's mesh programs, where their pipelines are there.
#[inline]
pub fn as_meshes() -> bool {
    AS_MESHES.load(Relaxed)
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
        assert_eq!(found(None), Found::Nothing);
        assert_eq!(found(Some("vertex 1 the mesh programs took +6.1 %")), Found::Vertices);
        assert_eq!(found(Some("mesh 1\n")), Found::Meshes);
        assert_eq!(found(Some("mesh 0 of an older version")), Found::Nothing);
        assert_eq!(found(Some("mesh")), Found::Nothing);
    }

    #[test]
    fn the_shorter_frames_decide() {
        // Frames of 80 ms with vertex programs, and with mesh programs of so many.
        let plays = |meshes: f32| {
            let mut trial = Trial::new(CHOICES, 0, true);
            let mut at = Instant::now();
            for n in 0..20_000 {
                let ms = if trial.may(false) == MESHES { meshes } else { 80.0 } * if n % 2 == 0 { 0.97 } else { 1.03 };
                at += Duration::from_secs_f32(ms / 1000.0);
                if let Some(verdict) = trial.frame(at, false) {
                    return (verdict.kept, (verdict.worth[0].by * 100.0).round() as i32);
                }
            }
            panic!("it never ended");
        };
        assert_eq!(plays(88.0), (0, 10));
        assert_eq!(plays(76.0), (MESHES, -5));
        // (No difference is no reason to leave the usual way.)
        assert_eq!(plays(80.0), (0, 0));
    }
}
