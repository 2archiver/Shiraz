//! What both renderers look at some 20 times a second, whatever else runs: slow motion, how fast the player gets on, and the game's own waits for the
//! drive. And, once the world has been up for a minute, one line that says what of all that could be read, the traffic's fix included.
//!
//! In 3.9 slow motion and the roads were told from inside the traffic's fix, behind its first checks: when those did not pass, all three were silent
//! and nothing said why.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The player, and in him (as in all that stands in the world) his place.
const PLAYER: usize = 0xAB5_6E38;
const PLACE: usize = 0x70;

/// The world is up for so long before the one line.
const UP: Duration = Duration::from_secs(60);
/// The game's waits for the drive have a line as often as this, when there were any.
const EVERY: Duration = Duration::from_secs(60);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// One of the pages the game shows without a pause is up.
static PAGE: AtomicBool = AtomicBool::new(false);

pub(crate) fn a_page_is_up() -> bool {
    PAGE.load(Relaxed)
}

pub(crate) fn install(blake3_hex: &str, base: usize) {
    if blake3_hex == crate::BUILD {
        BASE.store(base, Relaxed);
    }
}

/// How often and how long the game held the world until what is round the player was off the drive.
#[derive(Default)]
struct Waits {
    since: Option<(Instant, usize)>,
    from: Option<Instant>,
    times: u32,
    all: Duration,
    longest: Duration,
    most: usize,
    slow: u32,
}

#[derive(Debug, PartialEq)]
struct Waited {
    times: u32,
    all: Duration,
    longest: Duration,
    most: usize,
    slow: u32,
}

impl Waits {
    /// `waits`: now, with so many reads in line, in slow motion or not. Some: what a minute had.
    fn look(&mut self, waits: bool, slow: bool, reads: usize, now: Instant) -> Option<Waited> {
        match (waits, &mut self.since) {
            (true, None) => {
                self.since = Some((now, reads));
                self.from.get_or_insert(now);
                self.slow += u32::from(slow);
            }
            (true, Some((_, most))) => *most = reads.max(*most),
            (false, Some((began, most))) => {
                let lasted = now.saturating_duration_since(*began);
                (self.times, self.all) = (self.times + 1, self.all + lasted);
                (self.longest, self.most) = (self.longest.max(lasted), self.most.max(*most));
                self.since = None;
            }
            (false, None) => {}
        }
        if waits || self.from.is_none_or(|from| now.saturating_duration_since(from) < EVERY) {
            return None;
        }
        let Waits { times, all, longest, most, slow, .. } = std::mem::take(self);
        Some(Waited { times, all, longest, most, slow })
    }
}

#[derive(Default)]
struct Looks {
    waits: Waits,
    /// For how long the world was up, and since the last look at it.
    up: Duration,
    last: Option<Instant>,
    said: bool,
}

/// A look. `screen`: what stands in the world's place, as [`crate::menus`] has the names; none: the world.
pub fn look(screen: Option<&str>, now: Instant) {
    static LOOKS: Mutex<Looks> = Mutex::new(Looks {
        waits: Waits { since: None, from: None, times: 0, all: Duration::ZERO, longest: Duration::ZERO, most: 0, slow: 0 },
        up: Duration::ZERO,
        last: None,
        said: false,
    });
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    PAGE.store(matches!(screen, Some(crate::menus::SETTINGS | crate::menus::PAUSE_PAGE)), Relaxed);
    let rate = crate::slow_motion::look(base, now);
    let place = crate::cars_in_view::pointer(base + PLAYER).and_then(|player| crate::cars_in_view::value::<16>(player + PLACE)).and_then(|bytes| crate::cars_in_view::place(crate::cars_in_view::words(&bytes)));
    if let Some(place) = place {
        crate::reads::frame(place, now);
    }
    // (Focus and the wheel slow the time down; should one of those stops go with it, it is no wait for the drive after all.)
    let slow = rate.is_some_and(|rate| (0.01..0.9).contains(&rate));
    let waits = screen == Some(crate::menus::WAITS_FOR_DRIVE);
    let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(Waited { times, all, longest, most, slow }) = looks.waits.look(waits, slow, crate::reads::waiting(), now) {
        tracing::info!(
            times,
            seconds = all.as_secs_f32(),
            longest_ms = longest.as_millis() as u64,
            most_reads = most,
            in_slow_motion = slow,
            "the game held the world until its files were off the drive (no menu, and nothing of Shiraz's): in the last minute"
        );
    }
    let last = looks.last.replace(now);
    if looks.said || screen.is_some() {
        return;
    }
    looks.up += last.map_or(Duration::ZERO, |last| now.saturating_duration_since(last).min(Duration::from_secs(1)));
    if looks.up >= UP {
        looks.said = true;
        let rate = rate.map_or_else(|| "cannot be read".into(), |rate| format!("{:.0} %", rate * 100.0));
        let place = if place.is_some() { "can" } else { "cannot" };
        tracing::info!("looked at while the world is up: the rate of time {rate}; the player's place {place} be read; {}; {}", crate::cars_in_view::told(), crate::settings_pages::told());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_s_waits_are_told_once_a_minute() {
        let (mut waits, now) = (Waits::default(), Instant::now());
        let mut at = |ms: u64, waiting, reads| waits.look(waiting, reads == 20, reads, now + Duration::from_millis(ms));
        assert_eq!(at(0, false, 0), None);
        for (ms, waiting, reads) in [(100, true, 300), (200, true, 950), (2100, false, 400), (5000, true, 20), (5500, false, 0), (60_000, false, 0)] {
            assert_eq!(at(ms, waiting, reads), None, "{ms}");
        }
        assert_eq!(at(60_200, false, 0), Some(Waited { times: 2, all: Duration::from_millis(2500), longest: Duration::from_secs(2), most: 950, slow: 1 }));
        assert_eq!(at(200_000, false, 0), None, "a minute without one has no line");
        // One that is still on is told when it is over.
        assert_eq!((at(200_100, true, 5), at(270_000, true, 5)), (None, None));
        assert_eq!(at(270_100, false, 0).map(|w| (w.times, w.longest)), Some((1, Duration::from_secs(70))));
    }
}
