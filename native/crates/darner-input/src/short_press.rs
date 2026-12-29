//! A pad's button that goes down and up again within one long frame reaches the game all the same.
//!
//! The pads are read once in a frame. At ten frames a second that is every 100 ms, and a quick press takes less: it was never seen, and the player
//! pressed again. A thread of ours looks at the pads every [`LOOK`] and keeps what went down since the last frame, which shows it. Two presses in one
//! frame show as down, up, down. What is held shows as it is, a trigger only at a level it had, and a press nobody asked for within a second is
//! forgotten. Default has the same for its pads (`gameinput/taps.rs`, after larpcity/larp e6e33d99); this is Shiraz's own.
//!
//! Not for PlayStation pads read by ourselves: their reports are all looked at as it is. `SHIRAZ_PAD_TAPS=0` turns it off.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::pad::PadState;

const LOOK: Duration = Duration::from_millis(5);
const FORGOTTEN: Duration = Duration::from_secs(1);
/// A trigger from here on is pulled, and under the other it is let go.
const PULLED: f32 = 0.25;
const LET_GO: f32 = 0.12;
/// The two triggers among the buttons.
const TRIGGERS: [u32; 2] = [1 << 30, 1 << 31];

/// What went down between two frames.
#[derive(Default)]
struct Kept {
    /// Down at the last look, and what a frame saw down that no look had seen.
    was: u32,
    credited: u32,
    /// Down in the frame before.
    shown: u32,
    /// Went down and no frame showed it yet; since when at the most, and how far the triggers went.
    waiting: u32,
    since: Option<Instant>,
    furthest: [f32; 2],
}

fn levels(pad: &PadState) -> [f32; 2] {
    [pad.left_trigger, pad.right_trigger]
}

fn down(pad: &PadState, was: u32) -> u32 {
    let mut all = pad.buttons & !(TRIGGERS[0] | TRIGGERS[1]);
    for (level, bit) in levels(pad).into_iter().zip(TRIGGERS) {
        if level >= if was & bit != 0 { LET_GO } else { PULLED } {
            all |= bit;
        }
    }
    all
}

impl Kept {
    fn look(&mut self, pad: &PadState, now: Instant) {
        let is = down(pad, self.was);
        let new = is & !self.was & !self.credited;
        for ((level, bit), furthest) in levels(pad).into_iter().zip(TRIGGERS).zip(&mut self.furthest) {
            if is & bit != 0 {
                *furthest = if new & bit != 0 { level } else { furthest.max(level) };
            }
        }
        (self.was, self.credited) = (is, 0);
        if new != 0 {
            self.waiting |= new;
            self.since = Some(now);
        }
    }

    /// What the frame that read `pad` shows. `ours`: something of ours has the input, and nothing waits for the game.
    fn frame(&mut self, mut pad: PadState, ours: bool, now: Instant) -> PadState {
        let is = down(&pad, self.shown);
        self.credited = is & !self.was;
        if ours || self.since.is_some_and(|s| now.saturating_duration_since(s) >= FORGOTTEN) {
            self.waiting = 0;
        }
        // The frame before showed it down: the next press needs an up first.
        let (press, lift) = (self.waiting & !self.shown, self.waiting & self.shown);
        self.waiting = lift;
        self.shown = (is | press) & !lift;
        let buttons = !(TRIGGERS[0] | TRIGGERS[1]);
        pad.buttons = (pad.buttons | press & buttons) & !(lift & buttons);
        for ((level, bit), furthest) in [&mut pad.left_trigger, &mut pad.right_trigger].into_iter().zip(TRIGGERS).zip(self.furthest) {
            if press & bit != 0 {
                *level = level.max(furthest);
            } else if lift & bit != 0 {
                *level = 0.0;
            }
        }
        pad
    }
}

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

fn on() -> bool {
    static ON: LazyLock<bool> = LazyLock::new(|| std::env::var("SHIRAZ_PAD_TAPS").map_or(true, |value| value.trim() != "0"));
    *ON
}

/// Begins to look at the pads, once they are looked for.
pub(crate) fn start() {
    if !on() {
        return;
    }
    let looking = std::thread::Builder::new().name("input: short presses".into()).spawn(|| {
        loop {
            std::thread::sleep(LOOK);
            if let Some(pad) = crate::pads::glance() {
                KEPT.lock().unwrap_or_else(PoisonError::into_inner).look(&pad, Instant::now());
            }
        }
    });
    if let Err(why) = looking {
        tracing::warn!(%why, "pads: a press shorter than a frame is not seen");
    }
}

/// What the frame that read `pad` shows; as it is where the pads are not the ones that are looked at (`others`).
pub(crate) fn frame(pad: PadState, ours: bool, others: bool) -> PadState {
    if others || !on() {
        return pad;
    }
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).frame(pad, ours, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::{A, MENU};

    const MS: Duration = Duration::from_millis(1);

    fn held(buttons: u32) -> PadState {
        PadState { buttons, ..PadState::REST }
    }

    fn pulled(right_trigger: f32) -> PadState {
        PadState { right_trigger, ..PadState::REST }
    }

    /// Looks every 5 ms from `from` to `to`, where `is` says what is held.
    fn looks(kept: &mut Kept, began: Instant, from: u32, to: u32, is: impl Fn(u32) -> PadState) {
        (from..to).step_by(5).for_each(|ms| kept.look(&is(ms), began + MS * ms));
    }

    #[test]
    fn a_press_within_a_long_frame_shows_in_the_next_and_only_there() {
        let began = Instant::now();
        for (tap, rest) in [(held(MENU), held(0)), (pulled(0.8), pulled(0.0))] {
            let mut kept = Kept::default();
            looks(&mut kept, began, 0, 100, |ms| if (30..80).contains(&ms) { tap } else { rest });
            assert_eq!(kept.frame(rest, false, began + MS * 100), tap);
            looks(&mut kept, began, 100, 200, |_| rest);
            assert_eq!(kept.frame(rest, false, began + MS * 200), rest);
        }
    }

    #[test]
    fn a_press_the_frame_saw_itself_is_one_press() {
        let began = Instant::now();
        let mut kept = Kept::default();
        // The frame reads it before a look does; and the other way round.
        assert_eq!(kept.frame(held(A), false, began), held(A));
        looks(&mut kept, began, 1, 100, |_| held(A));
        assert_eq!(kept.frame(held(A), false, began + MS * 100), held(A));
        looks(&mut kept, began, 100, 200, |ms| held(if ms < 150 { A } else { 0 }));
        assert_eq!(kept.frame(held(0), false, began + MS * 200), held(0));
        looks(&mut kept, began, 200, 300, |ms| held(if ms < 250 { 0 } else { A }));
        for n in 3..9 {
            assert_eq!(kept.frame(held(A), false, began + MS * (100 * n)), held(A));
            looks(&mut kept, began, 100 * n, 100 * n + 100, |_| held(A));
        }
    }

    #[test]
    fn two_presses_show_the_release_between_them() {
        let began = Instant::now();
        let mut kept = Kept::default();
        assert_eq!(kept.frame(held(A), false, began), held(A));
        looks(&mut kept, began, 1, 100, |ms| held(if (40..60).contains(&ms) { 0 } else { A }));
        let seen: Vec<_> = (1..4).map(|n| kept.frame(held(A), false, began + MS * (100 * n)).buttons).collect();
        assert_eq!(seen, [0, A, A]);
    }

    #[test]
    fn a_press_for_a_panel_of_ours_or_from_long_ago_is_not_the_games() {
        let began = Instant::now();
        let tap = |ms| held(if (10..50).contains(&ms) { A } else { 0 });
        let mut kept = Kept::default();
        looks(&mut kept, began, 0, 100, tap);
        assert_eq!(kept.frame(held(0), true, began + MS * 100), held(0));
        assert_eq!(kept.frame(held(0), false, began + MS * 200), held(0));
        let mut kept = Kept::default();
        looks(&mut kept, began, 0, 100, tap);
        assert_eq!(kept.frame(held(0), false, began + MS * 1_200), held(0));
    }
}
