//! Shiraz 2.1: on a hard disk, a queue's waiting reads start in disk order.
//!
//! The scheduler starts a queue's reads in the order the title queued them.
//! On a hard disk every read that lands far from the last one costs a seek,
//! and the 2.0 log on a laptop hard disk had up to 1,188 reads waiting at
//! once and single reads waiting up to 33 s. With that many waiting, taking
//! them in queue order sends the disk head back and forth across the
//! archives.
//!
//! Here, among the first [`WINDOW`] waiting reads of the queue the scheduler
//! picked (its class and queue fairness are unchanged), the read that starts
//! next is the one closest ahead of where the last disk read started, one
//! sweep in rising file and offset order (the elevator's C-SCAN), going back
//! to the lowest place once nothing is ahead. A read that needs no disk
//! (a memory source) goes first. The queue's front read is never passed over
//! once it has waited [`AGE_CAP`], so no read waits much past where it would
//! have. Status entries are still written only once every read before them
//! has finished ([`super::Lane::flush`]), as when several workers run a
//! queue's reads at once.
//!
//! Only when the game's archives are on a hard disk ([`super::disk`]).
//! `SHIRAZ_DISK_ORDER=0` keeps queue order.

use std::sync::OnceLock;
use std::time::Duration;

/// How many of a queue's waiting reads are looked at per start, so the
/// scheduler lock is held briefly.
pub(super) const WINDOW: usize = 64;
/// The longest the queue's front read is passed over.
pub(super) const AGE_CAP: Duration = Duration::from_millis(1500);

/// Where a read starts on disk: its file object and offset; `None` for a
/// read that needs no disk.
pub(super) type Place = Option<(usize, u64)>;

/// Whether reads start in disk order (on unless `SHIRAZ_DISK_ORDER=0`).
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switched_on(std::env::var("SHIRAZ_DISK_ORDER").ok().as_deref());
        tracing::info!(on, "dstorage: a queue's waiting reads start in disk order on a hard disk (SHIRAZ_DISK_ORDER=0 keeps queue order)");
        on
    })
}

fn switched_on(asked: Option<&str>) -> bool {
    !asked.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

/// Which of the waiting reads (in queue order, at most [`WINDOW`] looked at)
/// starts next: its index. `front_age` is how long the first one has waited,
/// `head` where the last disk read started, and `fits` whether a read at an
/// index fits the staging space left (the front's was already checked).
pub(super) fn pick(
    places: impl IntoIterator<Item = Place>,
    front_age: Duration,
    head: Place,
    fits: impl Fn(usize) -> bool,
) -> usize {
    if front_age >= AGE_CAP {
        return 0;
    }
    let mut best: Option<((u8, usize, u64), usize)> = None;
    for (i, place) in places.into_iter().take(WINDOW).enumerate() {
        let key = match (place, head) {
            (None, _) => (0, 0, 0),
            (Some((file, offset)), Some(at)) if (file, offset) >= at => (1, file, offset),
            (Some((file, offset)), Some(_)) => (2, file, offset),
            (Some((file, offset)), None) => (1, file, offset),
        };
        if best.is_none_or(|(k, _)| key < k) && (i == 0 || fits(i)) {
            best = Some((key, i));
            if key.0 == 0 {
                break;
            }
        }
    }
    best.map_or(0, |(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRESH: Duration = Duration::from_millis(10);

    #[test]
    fn reads_start_in_rising_place_after_the_head() {
        let places = [Some((1, 900)), Some((1, 100)), Some((1, 500)), Some((1, 300))];
        assert_eq!(pick(places, FRESH, Some((1, 200)), |_| true), 3);
        assert_eq!(pick(places, FRESH, Some((1, 300)), |_| true), 3);
        assert_eq!(pick(places, FRESH, Some((1, 301)), |_| true), 2);
        // Nothing ahead of the head: back to the lowest place.
        assert_eq!(pick(places, FRESH, Some((1, 950)), |_| true), 1);
        assert_eq!(pick(places, FRESH, None, |_| true), 1);
    }

    #[test]
    fn a_read_that_needs_no_disk_goes_first_and_an_old_front_is_never_passed() {
        let places = [Some((2, 50)), None, Some((2, 60))];
        assert_eq!(pick(places, FRESH, Some((2, 55)), |_| true), 1);
        assert_eq!(pick(places, AGE_CAP, Some((2, 55)), |_| true), 0);
    }

    #[test]
    fn a_read_that_does_not_fit_is_left_and_only_the_window_is_looked_at() {
        let places = [Some((1, 900)), Some((1, 100)), Some((1, 500))];
        assert_eq!(pick(places, FRESH, Some((1, 0)), |i| i != 1), 2);
        assert_eq!(pick(places, FRESH, Some((1, 0)), |_| false), 0);
        let mut far = vec![Some((1, 1000)); WINDOW];
        far.push(Some((1, 1)));
        assert_eq!(pick(far, FRESH, Some((1, 0)), |_| true), 0);
    }

    #[test]
    fn the_switch_turns_disk_order_off() {
        assert!(switched_on(None));
        assert!(switched_on(Some("1")));
        assert!(!switched_on(Some("0")));
        assert!(!switched_on(Some(" off ")));
    }
}
