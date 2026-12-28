//! Shiraz 2.9: a buffer object's close sends only the parts of it that
//! changed since its last close.
//!
//! A buffer object (`crate::bufobj`) is a buffer the CPU writes and the GPU
//! only reads; at each close of a write lock on it its whole bytes went up
//! from title memory to its copy on the card (`super::owned_upload_held`).
//! The 2.8 logs had about 25 MB a frame on the copy queue even with almost
//! nothing drawn (log3 03:00 to 03:03, 97 draws) and about 50 MB in the city,
//! the bytes of whole buffers.
//!
//! The copy holds what the uploads put there and nothing else while the
//! object is in its class: no shader writes it (a declared write takes it
//! out, [`forget`]), no copy of the title's goes into it, and the layer's own
//! writes go to title memory (each of those leaves the class,
//! `crate::bufobj::has_left`, after which a close sends it whole again). So
//! a page of title memory whose bytes are those of the last close's upload
//! is in the copy already, once the uploads queued before run, in order, on
//! the same queue (a destination is plain or not for good, `Host::small_send`).
//! What changed goes up as copies of its own into the same upload piece.
//!
//! Kept for objects of [`MIN_BYTES`] at least, up to [`MOST_BYTES`] of kept
//! bytes in all; an object whose closes change most of it ([`GIVE_UP`]
//! times in a row) goes back to whole sends and its kept bytes are let go.
//! Never with `LARP_OBJECT_DIRECT` (the copy is written in place) and never
//! in diagnostics builds (their check hashes what goes up, whole).
//! `SHIRAZ_UPLOAD_CHANGED=0` turns it off.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use super::Shadow;

/// The compared unit.
const PAGE: usize = 4096;
/// Title memory is read in pieces of this into a scratch buffer and compared there.
const READ: usize = 64 * 1024;
/// Objects smaller than this go whole (their copy commands cost more than the bytes).
const MIN_BYTES: u64 = 256 * 1024;
/// Kept bytes of all objects at most.
const MOST_BYTES: u64 = 512 << 20;
/// Changed runs closer than this many pages are sent as one.
const JOIN_PAGES: usize = 4;
/// More runs than this: the close goes as one copy of the span they cover.
const MOST_RUNS: usize = 256;
/// Closes in a row that changed more than three quarters of the object.
const GIVE_UP: u8 = 4;

/// Kept bytes of all objects now.
static KEPT: AtomicU64 = AtomicU64::new(0);

/// Since the last line: bytes of closes sent this way, of them sent, closes
/// sent this way, objects that went back to whole sends.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Whether it is on (read once).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if cfg!(feature = "diagnostics") {
            return false;
        }
        let off = std::env::var("SHIRAZ_UPLOAD_CHANGED").is_ok_and(|v| {
            let v = v.trim();
            v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false")
        });
        if off {
            tracing::info!("buffer objects: closes send the whole object (SHIRAZ_UPLOAD_CHANGED=0)");
        }
        !off
    })
}

/// What a copy keeps of its last close.
#[derive(Default)]
pub(crate) struct Mirror {
    /// The bytes the last close sent, whole; none before a whole send.
    bytes: Option<Vec<u8>>,
    /// Closes in a row that changed more than three quarters of it.
    busy: u8,
    /// Gone back to whole sends for good.
    off: bool,
}

impl Mirror {
    fn let_go(&mut self) {
        if let Some(bytes) = self.bytes.take() {
            KEPT.fetch_sub(bytes.len() as u64, Ordering::Relaxed);
        }
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// A declared shader write of the object's copy: its kept bytes no longer
/// say what the copy holds.
pub(crate) fn forget(shadow: &Shadow) {
    let mut m = shadow.changed.lock().unwrap_or_else(|e| e.into_inner());
    m.let_go();
    m.off = true;
}

/// After a whole send of a close: nothing more is kept unless [`send`] took it.
pub(crate) fn sent_whole(shadow: &Shadow) {
    if !on() {
        return;
    }
    let mut m = shadow.changed.lock().unwrap_or_else(|e| e.into_inner());
    m.let_go();
}

/// A close of `object`, whose copy is `shadow`: where this way applies,
/// writes into `into` (the upload piece, the object's length, write-combined)
/// the pages that changed since the last close, at their offsets, and gives
/// the runs to copy as (offset, length); `None` to send it whole as before
/// (nothing written into `into`). The first close this way sends it whole
/// as one run and keeps its bytes.
pub(crate) fn send(shadow: &Shadow, object: &Arc<crate::bufobj::Object>, into: &mut [u8]) -> Option<Vec<(u64, u64)>> {
    let len = into.len();
    if !on() || (len as u64) < MIN_BYTES || crate::bufobj::has_left(object) {
        return None;
    }
    let mut m = shadow.changed.lock().unwrap_or_else(|e| e.into_inner());
    if m.off {
        return None;
    }
    let start = shadow.start as usize;
    let Some(mut kept) = m.bytes.take() else {
        // First close this way: whole, and its bytes kept.
        if KEPT.fetch_add(len as u64, Ordering::Relaxed) + len as u64 > MOST_BYTES {
            KEPT.fetch_sub(len as u64, Ordering::Relaxed);
            return None;
        }
        let mut bytes = vec![0u8; len];
        if !crate::host::read_title(start as *const u8, &mut bytes) {
            KEPT.fetch_sub(len as u64, Ordering::Relaxed);
            return None;
        }
        into.copy_from_slice(&bytes);
        m.bytes = Some(bytes);
        count(len as u64, len as u64);
        return Some(vec![(0, len as u64)]);
    };
    // (Taken out while compared; `KEPT` still counts it.)
    if kept.len() != len {
        KEPT.fetch_sub(kept.len() as u64, Ordering::Relaxed);
        return None;
    }
    let read = |at: usize, piece: &mut [u8]| crate::host::read_title((start + at) as *const u8, piece);
    let Some((runs, changed)) = compare(&mut kept, read, into) else {
        // A page not readable: whole as before (it reads as zeros there),
        // and nothing kept. What was written into `into` is written over.
        KEPT.fetch_sub(kept.len() as u64, Ordering::Relaxed);
        return None;
    };
    m.bytes = Some(kept);
    if changed * 4 > len * 3 {
        m.busy += 1;
        if m.busy >= GIVE_UP {
            // Mostly new at every close: whole sends from the next on.
            m.let_go();
            m.off = true;
            COUNTS[3].fetch_add(1, Ordering::Relaxed);
        }
    } else {
        m.busy = 0;
    }
    let sent: usize = runs.iter().map(|r| r.1 - r.0).sum();
    count(len as u64, sent as u64);
    // Nothing changed: no copy at all (the caller gives the piece back).
    Some(runs.into_iter().map(|(a, b)| (a as u64, (b - a) as u64)).collect())
}

/// Holds the bytes `read` gives (title memory, by offset and piece) against
/// `kept`, page by page: each changed page goes into `kept` and into `into`
/// at its offset, with the unchanged gaps of up to [`JOIN_PAGES`] between
/// changed pages, and the runs to copy come back with the changed bytes
/// (`None`: a piece could not be read). `kept` and `into` are as long.
fn compare(
    kept: &mut [u8],
    mut read: impl FnMut(usize, &mut [u8]) -> bool,
    into: &mut [u8],
) -> Option<(Vec<(usize, usize)>, usize)> {
    let len = kept.len();
    debug_assert_eq!(len, into.len());
    let mut scratch = vec![0u8; READ.min(len)];
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut changed = 0usize;
    let mut at = 0;
    while at < len {
        let n = READ.min(len - at);
        let piece = &mut scratch[..n];
        if !read(at, piece) {
            return None;
        }
        let mut page = 0;
        while page < n {
            let end = (page + PAGE).min(n);
            let (from, to) = (at + page, at + end);
            if piece[page..end] != kept[from..to] {
                kept[from..to].copy_from_slice(&piece[page..end]);
                into[from..to].copy_from_slice(&piece[page..end]);
                changed += to - from;
                match runs.last_mut() {
                    Some(last) if from - last.1 <= JOIN_PAGES * PAGE => {
                        // The gap goes too: unchanged, so `kept` holds it.
                        into[last.1..from].copy_from_slice(&kept[last.1..from]);
                        last.1 = to;
                    }
                    _ => runs.push((from, to)),
                }
            }
            page = end;
        }
        at += n;
    }
    if runs.len() > MOST_RUNS {
        let (from, to) = (runs[0].0, runs[runs.len() - 1].1);
        into[from..to].copy_from_slice(&kept[from..to]);
        runs = vec![(from, to)];
    }
    Some((runs, changed))
}

fn count(bytes: u64, sent: u64) {
    COUNTS[0].fetch_add(bytes, Ordering::Relaxed);
    COUNTS[1].fetch_add(sent, Ordering::Relaxed);
    COUNTS[2].fetch_add(1, Ordering::Relaxed);
}

/// For the uploads line: since the last call, MB a frame of closes sent
/// this way, MB of them that went up, objects gone back to whole sends, and
/// MB kept now.
pub(crate) fn take_counts() -> [u64; 4] {
    [
        COUNTS[0].swap(0, Ordering::Relaxed),
        COUNTS[1].swap(0, Ordering::Relaxed),
        COUNTS[3].swap(0, Ordering::Relaxed),
        KEPT.load(Ordering::Relaxed),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Applies `runs` from `into` to `card` (what the copies do).
    fn apply(card: &mut [u8], into: &[u8], runs: &[(usize, usize)]) {
        for &(a, b) in runs {
            card[a..b].copy_from_slice(&into[a..b]);
        }
    }

    fn check(len: usize, writes: &[(usize, usize, u8)]) -> Vec<(usize, usize)> {
        let old: Vec<u8> = (0..len).map(|i| (i * 7) as u8).collect();
        let mut title = old.clone();
        for &(a, b, v) in writes {
            title[a..b].fill(v);
        }
        let mut kept = old.clone();
        let mut card = old.clone();
        let mut into = vec![0xEEu8; len];
        let read = |at: usize, piece: &mut [u8]| {
            piece.copy_from_slice(&title[at..at + piece.len()]);
            true
        };
        let (runs, _) = compare(&mut kept, read, &mut into).unwrap();
        apply(&mut card, &into, &runs);
        assert_eq!(card, title, "the card copy holds title memory");
        assert_eq!(kept, title, "kept holds what was sent");
        runs
    }

    #[test]
    fn nothing_changed_sends_nothing() {
        assert!(check(300 * 1024, &[]).is_empty());
    }

    #[test]
    fn one_byte_sends_its_page() {
        assert_eq!(check(300 * 1024, &[(70_000, 70_001, 1)]), vec![(69_632, 73_728)]);
    }

    #[test]
    fn near_pages_join_and_far_ones_do_not() {
        let runs = check(1 << 20, &[(0, 1, 9), (3 * PAGE, 3 * PAGE + 1, 9), (100 * PAGE, 100 * PAGE + 1, 9)]);
        assert_eq!(runs, vec![(0, 4 * PAGE), (100 * PAGE, 101 * PAGE)]);
    }

    #[test]
    fn runs_cross_read_pieces_and_odd_ends() {
        let len = 3 * READ + 1234;
        let runs = check(len, &[(READ - 10, READ + 10, 3), (len - 5, len, 4)]);
        assert_eq!(runs, vec![(READ - PAGE, READ + PAGE), (3 * READ, len)]);
    }

    #[test]
    fn too_many_runs_become_one_span() {
        let len = 16 << 20;
        let writes: Vec<_> = (0..300).map(|i| (i * 10 * PAGE, i * 10 * PAGE + 1, 5u8)).collect();
        let runs = check(len, &writes);
        assert_eq!(runs, vec![(0, 299 * 10 * PAGE + PAGE)]);
    }

    #[test]
    fn unreadable_piece_gives_none() {
        let mut kept = vec![0u8; 300 * 1024];
        let mut into = vec![0u8; 300 * 1024];
        assert!(compare(&mut kept, |at, _| at == 0, &mut into).is_none());
    }
}
