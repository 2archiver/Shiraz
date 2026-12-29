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
//!
//! Shiraz 2.7: bigger spans. In the 2.6 log of Drequan's club (01:30 to
//! 01:32 AEST, Dec 22) 3,600 reads waited at once, up to 23 s, while the disk
//! gave 11 MB/s in reads of 49 KiB on average: a laptop disk's seek and
//! turn (about 15 ms) costs as much as reading 1 MiB more, so 128 KiB of
//! gap left most neighbours as trips of their own. A span may now skip 512
//! KiB between reads, reach 4 MiB, and take its reads from the first 256
//! waiting instead of 64. `SHIRAZ_READ_MERGE=2.6` keeps the 2.6 sizes.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The most a span reaches past the start of the read it begins with.
pub(super) const MOST: u64 = 4 << 20;
/// The most bytes nobody asked for that a span reads between two reads.
pub(super) const GAP: u64 = 512 << 10;
/// How many of the queue's waiting reads a span may take its reads from.
pub(super) const LOOK: usize = 256;
/// The 2.6 sizes (`SHIRAZ_READ_MERGE=2.6`).
const MOST_26: u64 = 1 << 20;
const GAP_26: u64 = 128 << 10;
const LOOK_26: usize = 64;

/// The span sizes in force: (most, gap, look).
fn sizes() -> (u64, u64, usize) {
    static SIZES: OnceLock<(u64, u64, usize)> = OnceLock::new();
    *SIZES.get_or_init(|| sizes_for(std::env::var("SHIRAZ_READ_MERGE").ok().as_deref()))
}

fn sizes_for(asked: Option<&str>) -> (u64, u64, usize) {
    if asked.map(str::trim) == Some("2.6") { (MOST_26, GAP_26, LOOK_26) } else { (MOST, GAP, LOOK) }
}

/// How many of the queue's waiting reads a span may take its reads from.
pub(super) fn look() -> usize {
    sizes().2
}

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
        let (most, gap, look) = sizes();
        tracing::info!(
            on,
            most_kib = most >> 10,
            gap_kib = gap >> 10,
            look,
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
    let (most, gap, _) = sizes();
    span_with(first, others, most, gap)
}

fn span_with(first: Range, others: impl IntoIterator<Item = Option<Range>>, most: u64, gap: u64) -> Option<(u64, u32)> {
    let (file, start, end) = first;
    if end <= start || end - start >= most {
        return None;
    }
    let limit = start + most;
    let mut near: Vec<(u64, u64)> = others
        .into_iter()
        .flatten()
        .filter(|&(f, s, e)| f == file && s >= start && e > s && e <= limit)
        .map(|(_, s, e)| (s, e))
        .collect();
    near.sort_unstable();
    let (mut reach, mut held) = (end, 0u32);
    for (s, e) in near {
        if s > reach.saturating_add(gap) {
            break;
        }
        reach = reach.max(e);
        held += 1;
    }
    (reach > end && held > 0).then_some((reach, held))
}

/// Shiraz 2.7.1: how many spans read lately are remembered.
///
/// The first 2.7 log (03:17 to 03:18 AEST, Dec 22, at the menu) read 16,074
/// MB of spans in 30 s for 349 MB of reads: once a span was read, the next
/// read in disk order (inside it, its bytes already in the file cache)
/// started a span of its own over nearly the same bytes, and so on down the
/// run, each copying up to 4 MiB again and holding the rest back once more
/// (550,642 holds for 6,219 reads). 2.6 did the same at 1 MiB (4,907 MB for
/// 608 MB at the menu). A read that starts inside a span read lately now
/// just reads its own bytes; the first read past it starts the next span.
pub(super) const RECENT: usize = 64;

/// Reads that started no span because they lay in one read lately.
pub(super) static CACHED: AtomicU64 = AtomicU64::new(0);

/// Whether `first` starts inside one of the spans read lately (and so
/// starts no span of its own).
pub(super) fn read_lately(lately: &std::collections::VecDeque<Range>, first: Range) -> bool {
    let (file, start, _) = first;
    let hit = lately.iter().any(|&(f, s, e)| f == file && start >= s && start < e);
    if hit {
        CACHED.fetch_add(1, Relaxed);
    }
    hit
}

/// Notes a span as read, forgetting the oldest past [`RECENT`].
pub(super) fn remember(lately: &mut std::collections::VecDeque<Range>, span: Range) {
    if lately.len() >= RECENT {
        lately.pop_front();
    }
    lately.push_back(span);
}

/// Whether a read starting at `place` lies inside a span being read.
pub(super) fn inside(spans: &[Range], place: shiraz_fixes::reads::Place) -> bool {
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
    fn the_2_6_sizes_stay_on_asking() {
        assert_eq!(sizes_for(None), (MOST, GAP, LOOK));
        assert_eq!(sizes_for(Some("1")), (MOST, GAP, LOOK));
        assert_eq!(sizes_for(Some(" 2.6 ")), (MOST_26, GAP_26, LOOK_26));
        // A read 300 KiB past the last is in a 2.7 span, not a 2.6 one.
        let (first, far) = ((1, 0, 64 * K), Some((1, 364 * K, 400 * K)));
        assert_eq!(span_with(first, [far], MOST, GAP), Some((400 * K, 1)));
        assert_eq!(span_with(first, [far], MOST_26, GAP_26), None);
    }

    #[test]
    fn a_read_inside_a_span_read_lately_starts_none() {
        let mut lately = std::collections::VecDeque::new();
        remember(&mut lately, (1, 0, MOST));
        // Inside it: its bytes are cached, no span of its own.
        assert!(read_lately(&lately, (1, 64 * K, 128 * K)));
        // At its end, in another file, or past it: a span may start.
        assert!(!read_lately(&lately, (1, MOST, MOST + K)));
        assert!(!read_lately(&lately, (2, 64 * K, 128 * K)));
        // Only the last RECENT are kept.
        for i in 0..RECENT as u64 {
            remember(&mut lately, (3, i * MOST, i * MOST + K));
        }
        assert_eq!(lately.len(), RECENT);
        assert!(!read_lately(&lately, (1, 64 * K, 128 * K)));
    }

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
