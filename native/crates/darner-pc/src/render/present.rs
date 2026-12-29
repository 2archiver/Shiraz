//! The end of a frame: which of the engine's contexts ends it, and whether it is time to say something in the log. (What the window shows then:
//! [`super::screen`].)
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use crate::title::get;

/// The graphics context, in the engine's thread-local data.
const CONTEXT: usize = 0x12a8;

pub(super) struct FrameEnd {
    frames: AtomicU64,
    /// Lines in the log every so many frames (`DARNER_PC_RENDER_EVERY`); none: by the time ([`due`]).
    every: Option<u64>,
    began: Instant,
    /// When there were some last, in milliseconds since `began`.
    said: AtomicU64,
}

/// Whether the many lines are due again, `now` and `said` in milliseconds since the start: every twenty seconds in the first ten minutes, and every
/// minute from then on. (By the frames it was, and they were nearly half of the log.)
fn due(now: u64, said: u64) -> bool {
    now.saturating_sub(said) >= if now < 600_000 { 20_000 } else { 60_000 }
}

impl FrameEnd {
    pub(super) fn new() -> FrameEnd {
        let every: Option<u64> = std::env::var("DARNER_PC_RENDER_EVERY").ok().and_then(|v| v.trim().parse().ok());
        FrameEnd { frames: AtomicU64::new(0), every, began: Instant::now(), said: AtomicU64::new(0) }
    }

    /// The graphics context of the calling thread.
    pub(super) fn context(&self) -> usize {
        match crate::engine::thread_block() {
            0 => 0,
            // SAFETY: the engine's data of a thread that draws.
            block => unsafe { get::<usize>(block + CONTEXT) },
        }
    }

    /// Whether this frame is one to say something after.
    pub(super) fn says(&self) -> bool {
        let frame = self.frames.fetch_add(1, Relaxed) + 1;
        if let Some(every) = self.every {
            return frame.is_multiple_of(every.max(1));
        }
        let now = self.began.elapsed().as_millis() as u64;
        let says = due(now, self.said.load(Relaxed));
        if says {
            self.said.store(now, Relaxed);
        }
        says
    }

    pub(super) fn line(&self) -> String {
        let frames = self.frames.load(Relaxed);
        format!("{frames} frames, {:.0} s", self.began.elapsed().as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_many_lines_come_less_often_after_a_while() {
        let (mut said, mut times) = (0, Vec::new());
        // Two hours at 60 frames a second.
        for now in (0..7_200_000).step_by(16) {
            if due(now, said) {
                said = now;
                times.push(now);
            }
        }
        assert!(times[0] >= 20_000 && times[1] - times[0] < 20_100);
        assert!((130..=145).contains(&times.len()), "{}", times.len());
    }
}
