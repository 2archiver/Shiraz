//! Shiraz 3.9: the reads of the game's files on a hard disk, for both renderers: in which order they start, and how long they wait on the road.
//!
//! The console reads from a drive without moving parts. A hard disk has an arm, and where thousands of reads wait (driving through the city: 1,300 to
//! 6,400 of them in the logs of a GTX 1650 laptop, the worst wait 5 to 26 s) most of its time goes by with moving it. Shiraz 2.1 had the reads of a
//! queue start in the order they lie on the drive, unless the oldest had waited for 1.5 s: that one went first, so that none is forgotten. But in the
//! city all of them have waited for so long, so each start was "the oldest", the arm went to and fro again, and the wait grew longer: just when it
//! mattered most. Now one that is due goes first and then those that lie near it have their turn ([`Sweep`]). The Native renderer had no order at all.
//!
//! What a read is for, the road ahead or a house behind, is not to be told from it: the game itself asks for what lies ahead of the car first, and
//! says no more than how urgent something is. So all of them get through sooner; none is held back for another.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Where a read begins: its file (any number that is that file's alone), and the byte. None: it needs no drive.
pub type Place = Option<(usize, u64)>;

/// So many of those that wait are looked at for each start.
pub const WINDOW: usize = 64;
/// The oldest is due after so long.
pub const DUE: Duration = Duration::from_millis(1500);
/// So many that lie near go after one that was due, before the next that is.
const NEAR: u8 = 12;

/// The order in which the reads of a queue start: up the drive from where the last one was, then from its beginning again.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sweep {
    head: Place,
    /// So many more go before one that is due.
    near: u8,
}

impl Sweep {
    /// Which of the reads that wait is next, by its number in `places` (the oldest first). `waited`: how long the oldest has; `fits`: whether one of
    /// the others may start at all.
    pub fn next(&mut self, places: impl IntoIterator<Item = Place>, waited: Duration, fits: impl Fn(usize) -> bool) -> usize {
        let mut places = places.into_iter().take(WINDOW).enumerate().peekable();
        if waited >= DUE {
            if self.near == 0 {
                self.near = NEAR;
                self.head = places.next().and_then(|(_, first)| first).or(self.head);
                return 0;
            }
            self.near -= 1;
        }
        let mut best: Option<((u8, Place), usize)> = None;
        for (i, place) in places {
            let key = match place {
                None => (0, None),
                Some(_) => (if place >= self.head { 1 } else { 2 }, place),
            };
            if best.is_none_or(|(least, _)| key < least) && (i == 0 || fits(i)) {
                best = Some((key, i));
                if place.is_none() {
                    break;
                }
            }
        }
        let Some(((_, place), i)) = best else { return 0 };
        self.head = place.or(self.head);
        i
    }
}

/// The reads that wait now.
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// So many wait.
pub fn wait(reads: usize) {
    WAITING.store(reads, Relaxed);
}

pub fn waiting() -> usize {
    WAITING.load(Relaxed)
}

/// Faster than this, in metres a second, is driving (about 30 km/h).
const DRIVING: f32 = 8.0;
/// What a read may wait on the road before it counts as late.
const LATE: Duration = Duration::from_millis(500);
/// A line for so much driving.
const EVERY: Duration = Duration::from_secs(60);

/// Whether the player drives now, as bits: 0 or 1.
static ON_THE_ROAD: AtomicU32 = AtomicU32::new(0);
static READS: AtomicU64 = AtomicU64::new(0);
static LATER: AtomicU64 = AtomicU64::new(0);
static BEGUN: AtomicU64 = AtomicU64::new(0);
static WAITED: AtomicU64 = AtomicU64::new(0);
static LONGEST: AtomicU64 = AtomicU64::new(0);

/// When the last one started, in milliseconds from [`since`].
static LAST: AtomicU64 = AtomicU64::new(0);

fn since() -> Instant {
    static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *BEGAN.get_or_init(Instant::now)
}

/// For how long the game has wanted nothing of its files.
pub fn quiet() -> Duration {
    if waiting() > 0 { Duration::ZERO } else { since().elapsed().saturating_sub(Duration::from_millis(LAST.load(Relaxed))) }
}

/// For how long reads have waited while none began. None: none waits, or none ever began.
pub fn stands() -> Option<Duration> {
    let last = LAST.load(Relaxed);
    (waiting() > 0 && last > 0).then(|| since().elapsed().saturating_sub(Duration::from_millis(last)))
}

/// So many have begun since the start.
pub fn begun() -> u64 {
    BEGUN.load(Relaxed)
}

/// `reads` of them start now, the first of which was asked for `waited` ago.
pub fn started(reads: u64, waited: Duration) {
    BEGUN.fetch_add(reads, Relaxed);
    LAST.store(u64::try_from(since().elapsed().as_millis()).unwrap_or(0), Relaxed);
    if ON_THE_ROAD.load(Relaxed) == 0 {
        return;
    }
    let us = u64::try_from(waited.as_micros()).unwrap_or(u64::MAX);
    READS.fetch_add(reads, Relaxed);
    WAITED.fetch_add(us.saturating_mul(reads), Relaxed);
    LONGEST.fetch_max(us, Relaxed);
    LATER.fetch_add(if waited >= LATE { reads } else { 0 }, Relaxed);
}

#[derive(Default)]
struct Drive {
    at: Option<([f32; 3], Instant)>,
    speed: f32,
    metres: f32,
    time: Duration,
}

impl Drive {
    /// The player is there now: whether he drives (nobody runs that fast).
    fn look(&mut self, place: [f32; 3], now: Instant) -> bool {
        let Some((was, then)) = self.at.replace((place, now)) else { return false };
        let time = now.saturating_duration_since(then);
        let way = (0..3).map(|i| (place[i] - was[i]).powi(2)).sum::<f32>().sqrt();
        // (To be put somewhere else, or a pause, is no drive.)
        if time.is_zero() || time > Duration::from_secs(1) || way > 400.0 * time.as_secs_f32().max(0.05) {
            self.speed = 0.0;
            return false;
        }
        self.speed += (way / time.as_secs_f32() - self.speed) * (2.0 * time.as_secs_f32()).min(1.0);
        let drives = self.speed >= DRIVING;
        if drives {
            self.metres += way;
            self.time += time;
        }
        drives
    }
}

static DRIVE: Mutex<Drive> = Mutex::new(Drive { at: None, speed: 0.0, metres: 0.0, time: Duration::ZERO });

/// Some 20 times a second, with the player's place.
pub fn frame(place: [f32; 3], now: Instant) {
    let mut drive = DRIVE.lock().unwrap_or_else(PoisonError::into_inner);
    ON_THE_ROAD.store(drive.look(place, now).into(), Relaxed);
    if drive.time < EVERY {
        return;
    }
    let (metres, seconds) = (std::mem::take(&mut drive.metres), std::mem::take(&mut drive.time).as_secs());
    drop(drive);
    let [reads, waited, longest, late] = [&READS, &WAITED, &LONGEST, &LATER].map(|count| count.swap(0, Relaxed));
    tracing::info!(
        seconds,
        metres = metres.round(),
        reads,
        average_ms = waited / reads.max(1) / 1000,
        longest_ms = longest / 1000,
        late,
        waiting_now = waiting(),
        "road loading: how long the game's reads waited for the drive while the player drove (late: 0.5 s and more)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRESH: Duration = Duration::from_millis(10);

    fn sweep(head: Place) -> Sweep {
        Sweep { head, near: 0 }
    }

    #[test]
    fn reads_start_up_the_drive_from_the_last_one() {
        let places = [Some((1, 900)), Some((1, 100)), Some((1, 500)), Some((1, 300))];
        for (head, next) in [(Some((1, 200)), 3), (Some((1, 300)), 3), (Some((1, 301)), 2), (Some((1, 950)), 1), (None, 1)] {
            assert_eq!(sweep(head).next(places, FRESH, |_| true), next, "{head:?}");
        }
    }

    #[test]
    fn one_that_needs_no_drive_goes_first_and_one_that_does_not_fit_stays() {
        let mut from = sweep(Some((2, 55)));
        assert_eq!(from.next([Some((2, 50)), None, Some((2, 60))], FRESH, |_| true), 1);
        assert_eq!(from.next([Some((2, 50)), Some((2, 60))], FRESH, |_| true), 1, "the arm is where it was");
        let places = [Some((1, 900)), Some((1, 100)), Some((1, 500))];
        assert_eq!(sweep(Some((1, 0))).next(places, FRESH, |i| i != 1), 2);
        assert_eq!(sweep(Some((1, 0))).next(places, FRESH, |_| false), 0);
        let mut far = vec![Some((1, 1000)); WINDOW];
        far.push(Some((1, 1)));
        assert_eq!(sweep(None).next(far, FRESH, |_| true), 0, "only so many are looked at");
    }

    #[test]
    fn one_that_is_due_goes_first_and_takes_those_near_it_along() {
        let mut from = sweep(Some((1, 0)));
        let places = [Some((1, 5000)), Some((1, 10)), Some((1, 5010)), Some((1, 5005))];
        assert_eq!(from.next(places, DUE, |_| true), 0);
        assert_eq!(from.next(places[1..].iter().copied(), DUE, |_| true), 2, "what lies right behind it");
        for _ in 1..NEAR {
            assert_ne!(from.next([Some((1, 10)), Some((1, 6000))], DUE, |_| true), 0);
            from.head = Some((1, 5010));
        }
        assert_eq!(from.next([Some((1, 10)), Some((1, 6000))], DUE, |_| true), 0, "the next that is due");
    }

    /// Reads as the city's: thousands that wait, eight streams of the game's that each go through a part of the drive piece by piece, all due. By a
    /// plain model of a hard disk's arm (4 ms for half a turn, up to 12 more for the way): the time for all, and the longest wait.
    fn city(mut order: impl FnMut(&[(usize, u64)], Duration) -> usize) -> (f64, f64) {
        const DRIVE: f64 = 100e9;
        let mut seed = 12345u64;
        let mut random = |to: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % to
        };
        let mut streams: Vec<u64> = (0..8).map(|_| random(DRIVE as u64)).collect();
        // (Asked for within three seconds, as at a turn into another street: many times what the drive gives.)
        let asked: Vec<(f64, u64)> = (0..6000)
            .map(|n| {
                let stream = random(8) as usize;
                streams[stream] = if random(12) == 0 { random(DRIVE as u64) } else { streams[stream] + 40_000 + random(400_000) };
                (n as f64 * 0.5, streams[stream])
            })
            .collect();
        let (mut now, mut arm, mut worst, mut next) = (0.0f64, 0u64, 0.0f64, 0);
        let mut wait: Vec<(f64, u64)> = Vec::new();
        while next < asked.len() || !wait.is_empty() {
            while next < asked.len() && (asked[next].0 <= now || wait.is_empty()) {
                now = now.max(asked[next].0);
                wait.push(asked[next]);
                next += 1;
            }
            let places: Vec<_> = wait.iter().take(WINDOW).map(|w| (1, w.1)).collect();
            let (since, at) = wait.remove(order(&places, Duration::from_secs_f64((now - wait[0].0) / 1000.0)));
            worst = worst.max(now - since);
            let way = at.abs_diff(arm) as f64;
            now += 0.3 + if way < 2e6 { way / 2e5 } else { 4.0 + 12.0 * (way / DRIVE).sqrt() };
            arm = at;
        }
        (now, worst)
    }

    #[test]
    fn the_city_loads_sooner_and_the_longest_wait_is_shorter() {
        let mut new = Sweep::default();
        let new = city(|places, waited| new.next(places.iter().copied().map(Some), waited, |_| true));
        let mut arm = None;
        // As Shiraz 2.1 to 3.8 had it, and as the Native renderer did.
        let old = city(|places, waited| {
            let mut one = Sweep { head: arm, near: 1 };
            let i = if waited >= DUE { 0 } else { one.next(places.iter().copied().map(Some), waited, |_| true) };
            arm = Some(places[i]);
            i
        });
        let line = city(|_, _| 0);
        println!("the time for all and the longest wait, ms: in line {line:?}, as before {old:?}, now {new:?}");
        assert!(new.0 < 0.75 * old.0 && new.0 < 0.75 * line.0, "{new:?}, {old:?}, {line:?}");
        assert!(new.1 < 0.75 * old.1 && new.1 < 0.75 * line.1, "{new:?}, {old:?}, {line:?}");
    }

    #[test]
    fn driving_is_told_from_walking_waiting_and_cuts() {
        let (mut drive, start) = (Drive::default(), Instant::now());
        let go = |drive: &mut Drive, from: u64, frames: u64, speed: f32| {
            (0..frames).map(|n| drive.look([(from + n) as f32 * speed / 10.0, 0.0, 0.0], start + Duration::from_millis((from + n) * 100))).last().unwrap()
        };
        assert!(go(&mut drive, 0, 40, 20.0));
        let metres = drive.metres;
        assert!((20.0..80.0).contains(&metres), "{metres}");
        assert!(!go(&mut drive, 40, 40, 2.0), "in a queue of cars");
        assert!(!go(&mut drive, 80, 20, 6.0), "who runs does not drive");
        assert!(!drive.look([9000.0, 0.0, 0.0], start + Duration::from_millis(10_050)), "a cut");
    }
}
