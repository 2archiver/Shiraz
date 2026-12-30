//! Which of some ways to do a thing makes frames shorter on this card, found out while the game is played ([`super::beside`], [`super::shapes`]).
//!
//! Stretches of a few seconds, one with each way and one with the usual one between any two, take turns. Each is compared with the usual ones before and
//! behind it, so that a scene that grows heavier counts for none of them. What the frames say, not a guess of ours, decides what stays.
use std::time::{Duration, Instant};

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
/// So many comparisons for each choice.
pub(crate) const LOOKS: usize = 12;

/// A choice against none: the middle of what its comparisons said, as a part of a frame's time (less is better), and how sure that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Worth {
    pub(crate) by: f32,
    pub(crate) give_or_take: f32,
}

impl Worth {
    pub(crate) fn of(said: &[f32]) -> Worth {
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

    pub(crate) fn pays(self) -> bool {
        self.by + self.give_or_take < 0.0
    }

    pub(crate) fn per_cent(self) -> String {
        format!("{:+.1} % (give or take {:.1})", self.by * 100.0, self.give_or_take * 100.0)
    }
}

/// What came out of a trial.
#[derive(Debug, PartialEq)]
pub(crate) struct Verdict {
    pub(crate) kept: u32,
    /// Each choice against the usual way.
    pub(crate) worth: Vec<Worth>,
    /// A frame of the usual way, in milliseconds.
    pub(crate) frame: f32,
}

/// Whose turn it is, and what was seen so far.
pub(crate) struct Trial {
    /// The ways there are but the usual one, which is nought.
    choices: &'static [u32],
    /// What stays while nothing is tried.
    pub(crate) kept: u32,
    /// Since when the game is played without a pause, and when the next look begins (none: never).
    since: Option<Instant>,
    next: Option<Instant>,
    looks: bool,
    pub(crate) going: bool,
    /// The stretch: its choice, frames to leave out, the frames' milliseconds and its begin.
    pub(crate) now: u32,
    settles: u32,
    pub(crate) frames: Vec<f32>,
    begun: Option<Instant>,
    last: Option<Instant>,
    /// The usual stretch before this one, the choice behind it, and which comes next.
    pub(crate) before: Option<f32>,
    pub(crate) tried: Option<(u32, f32)>,
    turn: usize,
    said: Vec<Vec<f32>>,
    plain: Vec<f32>,
}

impl Trial {
    pub(crate) fn new(choices: &'static [u32], kept: u32, tries: bool) -> Trial {
        Trial {
            choices,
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
            turn: 0,
            said: vec![Vec::new(); choices.len()],
            plain: Vec::new(),
        }
    }

    fn begins(&mut self, choice: u32) {
        self.now = choice;
        self.settles = SETTLES;
        self.frames.clear();
        self.begun = None;
    }

    /// A frame is handed over. The way of the next one is [`Self::may`] then.
    pub(crate) fn frame(&mut self, at: Instant, paused: bool) -> Option<Verdict> {
        let took = self.last.replace(at).map(|last| at.saturating_duration_since(last));
        let Some(took) = took.filter(|&t| t < NO_FRAME && !paused) else {
            // Not play: what was begun is worth nothing, and the comparisons begin anew with a usual stretch.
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
                self.said.iter_mut().for_each(Vec::clear);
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
            let at = self.choices.iter().position(|&c| c == choice).unwrap_or(0);
            self.said[at].push(2.0 * with / (before + mean) - 1.0);
        }
        self.before = Some(mean);
        if self.said.iter().all(|said| said.len() >= LOOKS) {
            let worth: Vec<Worth> = self.said.iter().map(|said| Worth::of(said)).collect();
            let best = self.choices.iter().zip(&worth).min_by(|a, b| a.1.by.total_cmp(&b.1.by));
            self.kept = best.filter(|(_, worth)| worth.pays()).map_or(0, |(&choice, _)| choice);
            let frame = Worth::of(&self.plain).by;
            self.said.iter_mut().for_each(Vec::clear);
            self.plain.clear();
            (self.going, self.next, self.before) = (false, Some(at + AGAIN), None);
            return Some(Verdict { kept: self.kept, worth, frame });
        }
        let choice = self.choices[self.turn % self.choices.len()];
        self.turn += 1;
        self.begins(choice);
        None
    }

    /// Nothing is looked at any more: what is kept stays.
    pub(crate) fn is_done(&mut self) {
        self.looks = false;
    }

    pub(crate) fn may(&self, paused: bool) -> u32 {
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
pub(crate) fn mean(frames: &mut [f32]) -> f32 {
    frames.sort_by(f32::total_cmp);
    let cut = frames.len() / 10;
    let middle = &frames[cut..frames.len() - cut];
    middle.iter().sum::<f32>() / middle.len().max(1) as f32
}

