//! Shiraz 1.8.4: whether the game's archives are on a hard disk.
//!
//! The console streams from an SSD. On a hard disk every read the title
//! queues costs a seek, and with two workers (four when reads pile up) only
//! that many are in flight, so the disk's own queue (NCQ) has little to
//! reorder: a 1.8.3 session on a laptop hard disk had 1,300 to 4,000 reads
//! waiting at once and single reads waiting 4 to 24 s for a worker. When
//! Windows says the volume of the first archive the title opens incurs a
//! seek penalty, the extra helper workers ([`super::scheduler`]) may run too
//! while reads are waiting, so more reads are in flight at once. They run
//! below normal priority, as the other helpers do. `LARP_HARD_DISK_READS=0`
//! keeps them parked; `LARP_DSTORAGE_WORKERS` replaces all of this.

use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ON_HARD_DISK: AtomicBool = AtomicBool::new(false);

/// Whether the extra helper workers may take reads.
pub(super) fn on_hard_disk() -> bool {
    ON_HARD_DISK.load(Relaxed)
}

/// Looks once, at the first archive the title opens.
pub(super) fn note(file: &std::fs::File) {
    static LOOKED: Once = Once::new();
    LOOKED.call_once(|| {
        let asked_off = std::env::var("LARP_HARD_DISK_READS").is_ok_and(|v| v.trim() == "0");
        let seeks = shiraz_fixes::drive::seek_penalty(file);
        let on = seeks == Some(true) && !asked_off;
        ON_HARD_DISK.store(on, Relaxed);
        tracing::info!(
            seek_penalty = ?seeks,
            more_reads_at_once = on,
            "dstorage: the drive of the game's archives (a seek penalty means a hard disk; LARP_HARD_DISK_READS=0 turns the extra reads off)"
        );
    });
}
