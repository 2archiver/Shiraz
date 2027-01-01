//! How long the draws of a frame may stand for shaders that are still being made (both renderers).
//!
//! Each frame had a limit for that, and a street nobody has been to brings new shaders in one frame after the other: in a 4.0 log of a GTX 1660 Ti nine
//! frames in a row took a second each, the limit of then. With a quarter of a second it would still have been two seconds at four frames a second. So the
//! limit is for a stretch of time: what was spent comes back at an eighth of the speed of the clock. Meanwhile a frame has [`FLOOR`], which is enough for
//! shaders that only have to come from the disk, and what isn't there by then is drawn some frames later.
use std::time::{Duration, Instant};

/// What a frame may always wait. (It takes the card 40 to 100 ms on the PCs this is for.)
pub const FLOOR: Duration = Duration::from_millis(20);
/// One part of so many of the time that goes by is given back.
const BACK: u32 = 8;

pub struct Patience {
    frame: u64,
    in_frame: Duration,
    /// What was spent of the limit and has not come back, as of `at`.
    gone: Duration,
    at: Option<Instant>,
}

impl Patience {
    pub const fn new() -> Self {
        Patience { frame: u64::MAX, in_frame: Duration::ZERO, gone: Duration::ZERO, at: None }
    }

    fn goes_on(&mut self, frame: u64, now: Instant) {
        if self.frame != frame {
            (self.frame, self.in_frame) = (frame, Duration::ZERO);
        }
        let went = self.at.map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        self.gone = self.gone.saturating_sub(went / BACK);
        self.at = Some(now);
    }

    /// What a draw of `frame` may wait now, where a frame may wait `most`.
    pub fn left(&mut self, frame: u64, now: Instant, most: Duration) -> Duration {
        self.goes_on(frame, now);
        most.saturating_sub(self.gone.max(self.in_frame)).max(FLOOR.min(most).saturating_sub(self.in_frame))
    }

    /// A draw of `frame` waited `so_long`, until `now`, where a frame may wait `most`.
    pub fn spent(&mut self, frame: u64, now: Instant, so_long: Duration, most: Duration) {
        self.goes_on(frame, now);
        self.in_frame += so_long;
        self.gone = (self.gone + so_long).min(most);
    }
}

impl Default for Patience {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOST: Duration = Duration::from_millis(250);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_draws_of_a_frame_share_their_limit() {
        let (mut p, now) = (Patience::new(), Instant::now());
        assert_eq!(p.left(7, now, MOST), MOST);
        p.spent(7, now, ms(200), MOST);
        assert_eq!(p.left(7, now, MOST), ms(50));
        p.spent(7, now, ms(50), MOST);
        assert_eq!(p.left(7, now, MOST), Duration::ZERO);
    }

    #[test]
    fn a_street_of_new_shaders_stands_still_once() {
        let (mut p, mut now) = (Patience::new(), Instant::now());
        let mut stood = Duration::ZERO;
        // Forty frames of 60 ms, and each has a shader that takes the driver a second.
        for frame in 0..40 {
            let left = p.left(frame, now, MOST);
            now += left;
            p.spent(frame, now, left, MOST);
            stood += left;
            assert!(frame == 0 || left <= ms(40), "{left:?} in frame {frame}");
            now += ms(60);
        }
        assert!(stood < ms(1300), "{stood:?}");
        // Quiet for two seconds: the whole limit is back.
        now += ms(2000);
        assert_eq!(p.left(41, now, MOST), MOST);
    }

    #[test]
    fn what_comes_from_the_disk_is_always_waited_for() {
        let (mut p, now) = (Patience::new(), Instant::now());
        p.spent(1, now, ms(250), MOST);
        assert_eq!(p.left(2, now, MOST), FLOOR);
        p.spent(2, now, ms(15), MOST);
        assert_eq!(p.left(2, now, MOST), ms(5));
    }
}
