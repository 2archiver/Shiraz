//! Shiraz 2.1: on a hard disk, a queue's waiting reads start in disk order.
//!
//! The scheduler starts a queue's reads in the order the title queued them.
//! On a hard disk every read that lands far from the last one costs a seek,
//! and the 2.0 log on a laptop hard disk had up to 1,188 reads waiting at
//! once and single reads waiting up to 33 s. With that many waiting, taking
//! them in queue order sends the disk head back and forth across the
//! archives.
//!
//! Here the reads of the queue the scheduler picked (its class and queue
//! fairness are unchanged) start one sweep up the drive after the other:
//! `shiraz_fixes::reads::Sweep` (Shiraz 3.9), which both renderers use.
//! Status entries are still written only once every read before them has
//! finished ([`super::Lane::flush`]), as when several workers run a queue's
//! reads at once.
//!
//! Only when the game's archives are on a hard disk ([`super::disk`]).
//! `SHIRAZ_DISK_ORDER=0` keeps queue order.

use std::sync::OnceLock;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_turns_disk_order_off() {
        assert!(switched_on(None));
        assert!(switched_on(Some("1")));
        assert!(!switched_on(Some("0")));
        assert!(!switched_on(Some(" off ")));
    }
}
