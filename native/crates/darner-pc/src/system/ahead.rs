//! Shiraz: what a read-ahead of the game's files would have had, counted and nothing more ("Reads" in docs/PC_SYSTEM.md).
//!
//! When a read of a file begins where the one before it of the same file ended, or a little after, a read-ahead would have read on behind that one.
//! Here nothing is read ahead: each read that a read-ahead of [`WINDOW`] bytes behind the last one would have had is counted, with how long it waited
//! in all, and so is what such a read-ahead would have read for nothing. That says from a player's log whether one is worth having, before there is
//! one: it would cost the drive time and memory, and on a hard disk a read the game waits for would come behind it. Nothing is copied anywhere.
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// How far a read-ahead would have read behind a read.
pub(super) const WINDOW: u64 = 1 << 20;
/// A read that begins no further than this behind the last one's end still follows it.
const GAP: u64 = 64 << 10;
/// What came longer ago than this would not have been kept.
const KEPT: Duration = Duration::from_secs(2);
/// Files looked at, at the most: then the ones least recently read are forgotten.
const FILES: usize = 4096;
/// Pieces of files remembered as read, at the most: then the ones read longest ago are forgotten. (Some 10 MiB.)
const PIECES: usize = 256 << 10;

/// What a read-ahead would have read behind the last read of a file: from where to where, and when.
#[derive(Clone, Copy)]
struct Behind {
    from: u64,
    to: u64,
    /// Bytes of it that a read has had since.
    used: u64,
    when: Instant,
}

#[derive(Default)]
pub(super) struct Ahead {
    files: HashMap<usize, Behind>,
    /// Since the last line: reads of files, those a read-ahead would have had, their bytes, and the bytes it would have read for nothing.
    pub(super) reads: u64,
    pub(super) had: u64,
    pub(super) had_bytes: u64,
    pub(super) for_nothing: u64,
    /// Pieces read before (the file, where, how many bytes), oldest first; and of the reads since the last line those of such a piece, with their bytes.
    seen: HashSet<(usize, u64, u64)>,
    order: VecDeque<(usize, u64, u64)>,
    pub(super) again: u64,
    pub(super) again_bytes: u64,
}

impl Ahead {
    /// A read of `file` from byte `at` to `end` begins now: whether a read-ahead would have had all of it.
    pub(super) fn arrives(&mut self, file: usize, at: u64, end: u64, now: Instant) -> bool {
        self.reads += 1;
        let piece = (file, at, end - at);
        if self.seen.contains(&piece) {
            self.again += 1;
            self.again_bytes += end - at;
        } else {
            if self.order.len() >= PIECES {
                self.order.pop_front().map(|old| self.seen.remove(&old));
            }
            self.seen.insert(piece);
            self.order.push_back(piece);
        }
        let had = match self.files.get_mut(&file) {
            Some(b) if now.duration_since(b.when) <= KEPT && at >= b.from && end <= b.to => {
                b.used += end - at;
                true
            }
            _ => false,
        };
        if had {
            self.had += 1;
            self.had_bytes += end - at;
        }
        // What it would read next: behind this read, unless that is what it has already.
        let next = Behind { from: end, to: end + WINDOW, used: 0, when: now };
        match self.files.get(&file).copied() {
            Some(b) if had && end <= b.to && b.to - end >= WINDOW / 2 => {
                self.files.insert(file, Behind { when: now, ..b });
            }
            Some(b) => {
                // (A read-ahead that is followed is read on behind its end: only what is left over of the one before is for nothing.)
                let follows = at <= b.to + GAP && end > b.from;
                if !follows || now.duration_since(b.when) > KEPT {
                    self.for_nothing += (b.to - b.from).saturating_sub(b.used);
                }
                self.files.insert(file, next);
            }
            None => {
                if self.files.len() >= FILES {
                    let oldest = self.files.iter().min_by_key(|(_, b)| b.when).map(|(&f, _)| f);
                    oldest.map(|f| self.files.remove(&f));
                }
                self.files.insert(file, next);
            }
        }
        had
    }

    /// The counts for the log, and from nought again.
    pub(super) fn taken(&mut self) -> [u64; 6] {
        let all = [self.reads, self.had, self.had_bytes, self.for_nothing, self.again, self.again_bytes];
        (self.reads, self.had, self.had_bytes, self.for_nothing, self.again, self.again_bytes) = (0, 0, 0, 0, 0, 0);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_read_from_end_to_end_would_have_been_ahead() {
        let (mut a, now) = (Ahead::default(), Instant::now());
        assert!(!a.arrives(1, 0, 4096, now), "the first read has nothing before it");
        assert!(a.arrives(1, 4096, 65536, now));
        assert!(a.arrives(1, 65536, 200_000, now));
        assert_eq!(a.taken(), [3, 2, 200_000 - 4096, 0, 0, 0]);
    }

    #[test]
    fn a_read_somewhere_else_finds_nothing_and_the_rest_was_for_nothing() {
        let (mut a, now) = (Ahead::default(), Instant::now());
        a.arrives(1, 0, 4096, now);
        assert!(!a.arrives(1, 50 << 20, (50 << 20) + 4096, now));
        assert_eq!(a.taken(), [2, 0, 0, WINDOW, 0, 0]);
    }

    #[test]
    fn a_piece_read_again_is_counted() {
        let (mut a, now) = (Ahead::default(), Instant::now());
        a.arrives(1, 0, 4096, now);
        a.arrives(1, 1 << 30, (1 << 30) + 100, now);
        a.arrives(1, 0, 4096, now);
        a.arrives(2, 0, 4096, now);
        let [.., again, bytes] = a.taken();
        assert_eq!((again, bytes), (1, 4096));
    }

    #[test]
    fn another_file_and_too_late_are_not_ahead() {
        let now = Instant::now();
        let mut a = Ahead::default();
        a.arrives(1, 0, 4096, now);
        assert!(!a.arrives(2, 4096, 8192, now));
        assert!(!a.arrives(1, 4096, 8192, now + KEPT + Duration::from_millis(1)));
    }

    #[test]
    fn a_read_longer_than_the_window_is_not_ahead() {
        let (mut a, now) = (Ahead::default(), Instant::now());
        a.arrives(1, 0, 4096, now);
        assert!(!a.arrives(1, 4096, 4096 + WINDOW + 1, now));
    }

    #[test]
    fn files_are_forgotten_past_the_most() {
        let (mut a, now) = (Ahead::default(), Instant::now());
        for f in 0..FILES + 10 {
            a.arrives(f, 0, 10, now + Duration::from_micros(f as u64));
        }
        assert!(a.files.len() <= FILES);
    }
}
