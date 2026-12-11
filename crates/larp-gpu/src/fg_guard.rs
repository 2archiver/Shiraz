//! Shiraz: when the layer's own frame generation (FSR, shown by
//! [`crate::dlssfg`]'s pacer) steps aside for a frame, ported from Veshiru's
//! `FrameGenPacer` (`2archiver/Veshiru`, `frame_gen_pacer.cpp`, GPL-3.0-or-later),
//! which was tuned on the same GTX 1650 4 GB laptop.
//!
//! Three rules, from the time between the title's presents (its real frames):
//!
//! - A frame 400 ms or more after the last is a loading screen, a pause or a
//!   cut: nothing is generated across it and everything measured is let go.
//! - A frame more than 100 ms after the last is a hitch (a shader compile, a
//!   streaming stall): nothing is generated across it, since a picture
//!   between two frames that far apart is mostly guessed. Three in a row are
//!   treated as a stall.
//! - Optional (`LARP_FG_MIN_FPS`, 0 or unset: off): below that many real
//!   frames a second, held for 1.2 s, generation stands aside. Veshiru's logs
//!   on the 1650 show frame generation below about 30 real FPS costing more
//!   than it gives. It is tried again once the real rate, without
//!   generation's own cost, is 15 % above the floor, after a wait that grows
//!   with each try that failed (4, 8, 16, then 24 s); ten seconds above the
//!   floor forgets the failures.
//!
//! The rest of Veshiru's pacer (probing 2x to 4x against a target rate)
//! has nothing to do here: FSR generates one frame to each of the title's.

use std::time::{Duration, Instant};

/// A frame this long after the last: a loading screen, pause or cut.
const STALL: Duration = Duration::from_millis(400);
/// A frame longer than this after the last: a hitch (Veshiru's 10 FPS floor).
const HITCH: Duration = Duration::from_millis(100);
/// Hitches in a row that are a stall.
const HITCHES_TO_STALL: u32 = 3;
/// The weight of a new frame in the smoothed time between frames.
const SMOOTHING: f32 = 0.25;
/// How long the rate must stay under the floor before generation stands aside.
const SLOWDOWN: Duration = Duration::from_millis(1200);
/// How far over the floor the plain rate must be to try generation again
/// (room for generation's own cost).
const RESUME_HEADROOM: f32 = 1.15;
/// How long the rate must stay over that before generation is tried again.
const RESUME_HOLD: Duration = Duration::from_millis(1000);
/// Above the floor this long, the failed tries are forgotten.
const FORGIVE: Duration = Duration::from_secs(10);
/// Failed tries counted, at most.
const MOST_FAILURES: u32 = 4;

fn backoff(failures: u32) -> Duration {
    Duration::from_secs(match failures {
        0 | 1 => 4,
        2 => 8,
        3 => 16,
        _ => 24,
    })
}

/// What to do with the title's frame just presented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    /// Generate as usual.
    Generate,
    /// Present it as it is: a stall or a hitch before it, or the first frame.
    Jump,
    /// Present it as it is: the real rate is under the floor.
    Slow,
}

#[derive(Debug)]
pub(crate) struct Guard {
    /// Real frames a second under which generation stands aside; 0: never.
    floor: f32,
    last: Option<Instant>,
    /// Smoothed seconds between real frames; 0 while unknown.
    smoothed: f32,
    hitches: u32,
    /// Since when the rate has been under the floor while generating.
    under_since: Option<Instant>,
    /// Standing aside for the floor: not before this, and since when the
    /// rate has been over the floor with room to spare.
    aside_until: Option<Instant>,
    over_since: Option<Instant>,
    /// Since when generation has run over the floor.
    good_since: Option<Instant>,
    failures: u32,
}

/// The floor from `LARP_FG_MIN_FPS` (0 when unset or not a number).
pub(crate) fn floor_from_env() -> f32 {
    std::env::var("LARP_FG_MIN_FPS")
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.0)
}

impl Guard {
    pub(crate) fn new(floor: f32) -> Guard {
        Guard {
            floor,
            last: None,
            smoothed: 0.0,
            hitches: 0,
            under_since: None,
            aside_until: None,
            over_since: None,
            good_since: None,
            failures: 0,
        }
    }

    /// The floor in real frames a second (0: off).
    pub(crate) fn floor(&self) -> f32 {
        self.floor
    }

    /// Whether generation stands aside for the floor right now.
    pub(crate) fn slow(&self) -> bool {
        self.aside_until.is_some()
    }

    /// The smoothed real rate, or 0 while unknown.
    pub(crate) fn rate(&self) -> f32 {
        if self.smoothed > 0.0 { 1.0 / self.smoothed } else { 0.0 }
    }

    fn forget(&mut self) {
        self.smoothed = 0.0;
        self.hitches = 0;
        self.under_since = None;
        self.over_since = None;
        self.good_since = None;
    }

    /// Called at each of the title's presents, at `now`.
    pub(crate) fn plan(&mut self, now: Instant) -> Plan {
        let Some(last) = self.last.replace(now) else { return Plan::Jump };
        let step = now.saturating_duration_since(last);
        if step.is_zero() {
            return Plan::Jump;
        }
        if step >= STALL {
            self.forget();
            return Plan::Jump;
        }
        if step > HITCH {
            self.hitches += 1;
            if self.hitches >= HITCHES_TO_STALL || self.smoothed <= 0.0 {
                self.forget();
            }
            // Not counted in the smoothed rate: one hitch is not the scene's rate.
            return Plan::Jump;
        }
        self.hitches = 0;
        let seconds = step.as_secs_f32();
        self.smoothed = if self.smoothed > 0.0 { self.smoothed + (seconds - self.smoothed) * SMOOTHING } else { seconds };
        if self.floor <= 0.0 {
            return Plan::Generate;
        }
        let rate = self.rate();
        if let Some(until) = self.aside_until {
            if rate >= self.floor * RESUME_HEADROOM {
                let since = *self.over_since.get_or_insert(now);
                if now >= until && now.duration_since(since) >= RESUME_HOLD {
                    self.aside_until = None;
                    self.over_since = None;
                    self.under_since = None;
                    self.good_since = None;
                    return Plan::Generate;
                }
            } else {
                self.over_since = None;
            }
            return Plan::Slow;
        }
        if rate < self.floor {
            self.good_since = None;
            let since = *self.under_since.get_or_insert(now);
            if now.duration_since(since) >= SLOWDOWN {
                self.failures = (self.failures + 1).min(MOST_FAILURES);
                self.aside_until = Some(now + backoff(self.failures));
                self.under_since = None;
                self.over_since = None;
                return Plan::Slow;
            }
        } else {
            self.under_since = None;
            let since = *self.good_since.get_or_insert(now);
            if now.duration_since(since) >= FORGIVE {
                self.failures = 0;
            }
        }
        Plan::Generate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presents `frames` frames `ms` apart from `at`, returning the plans and the time after.
    fn run(guard: &mut Guard, at: &mut Instant, ms: u64, frames: usize) -> Vec<Plan> {
        (0..frames)
            .map(|_| {
                *at += Duration::from_millis(ms);
                guard.plan(*at)
            })
            .collect()
    }

    #[test]
    fn first_frame_jumps_then_generates() {
        let mut g = Guard::new(0.0);
        let mut at = Instant::now();
        assert_eq!(g.plan(at), Plan::Jump);
        assert!(run(&mut g, &mut at, 33, 10).iter().all(|p| *p == Plan::Generate));
    }

    #[test]
    fn hitch_skips_one_frame_and_keeps_rate() {
        let mut g = Guard::new(0.0);
        let mut at = Instant::now();
        g.plan(at);
        run(&mut g, &mut at, 33, 30);
        let rate = g.rate();
        assert_eq!(run(&mut g, &mut at, 200, 1), vec![Plan::Jump]);
        assert!((g.rate() - rate).abs() < 0.01);
        assert_eq!(run(&mut g, &mut at, 33, 1), vec![Plan::Generate]);
    }

    #[test]
    fn stall_forgets_rate() {
        let mut g = Guard::new(0.0);
        let mut at = Instant::now();
        g.plan(at);
        run(&mut g, &mut at, 33, 30);
        assert_eq!(run(&mut g, &mut at, 900, 1), vec![Plan::Jump]);
        assert_eq!(g.rate(), 0.0);
        assert_eq!(run(&mut g, &mut at, 33, 1), vec![Plan::Generate]);
    }

    #[test]
    fn three_hitches_in_a_row_are_a_stall() {
        let mut g = Guard::new(0.0);
        let mut at = Instant::now();
        g.plan(at);
        run(&mut g, &mut at, 33, 30);
        run(&mut g, &mut at, 150, 3);
        assert_eq!(g.rate(), 0.0);
    }

    #[test]
    fn floor_off_never_slow() {
        let mut g = Guard::new(0.0);
        let mut at = Instant::now();
        g.plan(at);
        assert!(run(&mut g, &mut at, 60, 200).iter().all(|p| *p == Plan::Generate));
    }

    #[test]
    fn under_floor_stands_aside_after_hold() {
        let mut g = Guard::new(25.0);
        let mut at = Instant::now();
        g.plan(at);
        // 20 FPS: generates until 1.2 s under the floor have passed.
        let plans = run(&mut g, &mut at, 50, 40);
        let first_slow = plans.iter().position(|p| *p == Plan::Slow).expect("stands aside");
        assert!((20..=26).contains(&first_slow), "stood aside at frame {first_slow}");
        assert!(plans[first_slow..].iter().all(|p| *p == Plan::Slow));
        assert!(g.slow());
    }

    #[test]
    fn resumes_with_headroom_after_backoff_and_backs_off_longer() {
        let mut g = Guard::new(25.0);
        let mut at = Instant::now();
        g.plan(at);
        run(&mut g, &mut at, 50, 30);
        assert!(g.slow());
        // 26 FPS plain: over the floor but not by 15 %: stays aside.
        assert!(run(&mut g, &mut at, 38, 200).iter().all(|p| *p == Plan::Slow));
        // 33 FPS plain: back after the 4 s wait (already passed) and 1 s held.
        let plans = run(&mut g, &mut at, 30, 60);
        let back = plans.iter().position(|p| *p == Plan::Generate).expect("resumes");
        assert!(back <= 45, "resumed at frame {back}");
        assert!(!g.slow());
        // Under again: the second try waits 8 s.
        let plans = run(&mut g, &mut at, 50, 30);
        let slow_from = plans.iter().position(|p| *p == Plan::Slow).expect("stands aside again");
        let after_slow = 30 - slow_from - 1;
        let plans = run(&mut g, &mut at, 30, 400);
        let back = plans.iter().position(|p| *p == Plan::Generate).expect("resumes again");
        let waited = Duration::from_millis(50 * after_slow as u64 + 30 * (back as u64 + 1));
        assert!(waited >= Duration::from_secs(8), "waited {waited:?}");
        assert!(waited <= Duration::from_secs(10), "waited {waited:?}");
    }

    #[test]
    fn hitch_does_not_count_toward_floor() {
        let mut g = Guard::new(25.0);
        let mut at = Instant::now();
        g.plan(at);
        run(&mut g, &mut at, 33, 30);
        for _ in 0..10 {
            run(&mut g, &mut at, 33, 5);
            assert_eq!(run(&mut g, &mut at, 250, 1), vec![Plan::Jump]);
        }
        assert!(!g.slow());
    }

    #[test]
    fn env_floor_parses() {
        // Only the parser: the variable itself is the process's.
        assert_eq!("25".trim().parse::<f32>().ok(), Some(25.0));
    }
}
