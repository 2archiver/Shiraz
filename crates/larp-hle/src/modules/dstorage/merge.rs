//! Shiraz 2.2: on a hard disk, waiting reads that lie close together in one
//! file are read from the disk in one go.
//!
//! The 2.1 log on a laptop hard disk still had reads waiting 7 to 22 s for
//! about eight minutes after a save was loaded, with 1,000 to 4,000 reads
//! waiting at once. Disk order ([`super::order`]) already starts a queue's
//! reads in rising place, but each one is still its own trip to the disk: a
//! seek costs about 10 ms there, reading 128 KiB more about 1 ms.
//!
//! When a read starts and other reads of its queue (among the first
//! [`super::order::WINDOW`] waiting) begin in the same file at most [`GAP`]
//! past where the reads so far end, the worker first reads the whole span
//! (at most [`MOST`] from the read's start) with one read into a buffer it
//! then drops. The archives are opened through Windows' file cache, so the
//! span's bytes are then in memory, and the reads inside it, which start
//! once the span has been read (they are held back while it is in flight),
//! copy from there instead of going to the disk. Nothing about what any read
//! returns changes: each still reads its own bytes from its own file.
//!
//! Only when the game's archives are on a hard disk ([`super::disk`]) and
//! disk order is on. `SHIRAZ_READ_MERGE=0` reads each one alone.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The most a span reaches past the start of the read it begins with.
pub(super) const MOST: u64 = 1 << 20;
/// The most bytes nobody asked for that a span reads between two reads.
pub(super) const GAP: u64 = 128 << 10;

/// Where a read lies on disk: its file object, and its first and one-past-last bytes.
pub(super) type Range = (usize, u64, u64);

/// Spans read, the reads they held besides their first, and their bytes.
pub(super) static SPANS: AtomicU64 = AtomicU64::new(0);
pub(super) static HELD: AtomicU64 = AtomicU64::new(0);
pub(super) static BYTES: AtomicU64 = AtomicU64::new(0);

/// Whether close reads are read in one go (on unless `SHIRAZ_READ_MERGE=0`).
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switched_on(std::env::var("SHIRAZ_READ_MERGE").ok().as_deref());
        tracing::info!(
            on,
            most_kib = MOST >> 10,
            gap_kib = GAP >> 10,
            "dstorage: on a hard disk, waiting reads close together in one file are read from the disk in one go (SHIRAZ_READ_MERGE=0 reads each alone)"
        );
        on
    })
}

fn switched_on(asked: Option<&str>) -> bool {
    !asked.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

/// The span that starts with `first`: where it ends, and how many of
/// `others` lie wholly inside it, when it holds at least one of them.
/// `others` are the queue's other waiting reads (`None`: no disk read).
pub(super) fn span(first: Range, others: impl IntoIterator<Item = Option<Range>>) -> Option<(u64, u32)> {
    let (file, start, end) = first;
    if end <= start || end - start >= MOST {
        return None;
    }
    let limit = start + MOST;
    let mut near: Vec<(u64, u64)> = others
        .into_iter()
        .flatten()
        .filter(|&(f, s, e)| f == file && s >= start && e > s && e <= limit)
        .map(|(_, s, e)| (s, e))
        .collect();
    near.sort_unstable();
    let (mut reach, mut held) = (end, 0u32);
    for (s, e) in near {
        if s > reach.saturating_add(GAP) {
            break;
        }
        reach = reach.max(e);
        held += 1;
    }
    (reach > end && held > 0).then_some((reach, held))
}

/// Whether a read starting at `place` lies inside a span being read.
pub(super) fn inside(spans: &[Range], place: super::order::Place) -> bool {
    place.is_some_and(|(file, offset)| spans.iter().any(|&(f, s, e)| f == file && offset >= s && offset < e))
}

/// Reads `[start, end)` of `file` into a buffer and drops it, so the bytes
/// are in Windows' file cache. A failure only costs the reads their merge.
pub(super) fn read_ahead(file: &std::fs::File, start: u64, end: u64, held: u32) {
    let _zone = larp_tracy::zone!("dstorage: read a span");
    let Ok(len) = usize::try_from(end.saturating_sub(start)) else {
        return;
    };
    let Ok(mut buffer) = super::scratch::Scratch::read(len) else {
        return;
    };
    let mut done = 0;
    while done < len {
        match seek_read(file, &mut buffer[done..], start + done as u64) {
            Ok(0) | Err(_) => break,
            Ok(n) => done += n,
        }
    }
    SPANS.fetch_add(1, Relaxed);
    HELD.fetch_add(u64::from(held), Relaxed);
    BYTES.fetch_add(done as u64, Relaxed);
}

#[cfg(windows)]
fn seek_read(file: &std::fs::File, buffer: &mut [u8], at: u64) -> std::io::Result<usize> {
    use std::os::windows::fs::FileExt;
    file.seek_read(buffer, at)
}

#[cfg(not(windows))]
fn seek_read(file: &std::fs::File, buffer: &mut [u8], at: u64) -> std::io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.read_at(buffer, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: u64 = 1024;

    #[test]
    fn close_reads_of_the_same_file_join_the_span() {
        let first = (1, 0, 64 * K);
        let others = [Some((1, 100 * K, 164 * K)), Some((1, 64 * K, 80 * K)), Some((2, 80 * K, 90 * K)), None];
        assert_eq!(span(first, others), Some((164 * K, 2)));
    }

    #[test]
    fn a_read_too_far_or_behind_or_past_the_limit_is_left_out() {
        let first = (1, 1000 * K, 1064 * K);
        // Past the gap.
        assert_eq!(span(first, [Some((1, 1064 * K + GAP + 1, 1300 * K))]), None);
        // Before the read's start.
        assert_eq!(span(first, [Some((1, 900 * K, 1000 * K))]), None);
        // Ending past the span's limit.
        assert_eq!(span(first, [Some((1, 1100 * K, 1000 * K + MOST + 1))]), None);
        // A read wholly inside the first adds nothing.
        assert_eq!(span(first, [Some((1, 1010 * K, 1020 * K))]), None);
        // A first read as big as the limit is left alone.
        assert_eq!(span((1, 0, MOST), [Some((1, MOST, MOST + K))]), None);
    }

    #[test]
    fn a_chain_of_close_reads_stops_at_the_first_far_one() {
        let first = (3, 0, 10 * K);
        let others = [
            Some((3, 10 * K + GAP, 20 * K + GAP)),
            Some((3, 20 * K + 2 * GAP, 30 * K + 2 * GAP)),
            Some((3, 30 * K + 4 * GAP, 40 * K + 4 * GAP)),
        ];
        assert_eq!(span(first, others), Some((30 * K + 2 * GAP, 2)));
    }

    #[test]
    fn reads_inside_a_span_in_flight_are_held_back() {
        let spans = [(1, 100, 200)];
        assert!(inside(&spans, Some((1, 100))));
        assert!(inside(&spans, Some((1, 199))));
        assert!(!inside(&spans, Some((1, 200))));
        assert!(!inside(&spans, Some((2, 150))));
        assert!(!inside(&spans, None));
    }

    #[test]
    fn the_span_read_reads_the_whole_range() {
        let dir = std::env::temp_dir().join(format!("shiraz-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("archive.bin");
        std::fs::write(&path, vec![7u8; 300 * 1024]).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let before = BYTES.load(Relaxed);
        read_ahead(&file, 10 * K, 210 * K, 3);
        assert!(BYTES.load(Relaxed) - before >= 200 * K);
        drop(file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_switch_turns_merging_off() {
        assert!(switched_on(None));
        assert!(!switched_on(Some("0")));
        assert!(!switched_on(Some("off")));
        assert!(switched_on(Some("1")));
    }
}
