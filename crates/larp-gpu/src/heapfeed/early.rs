//! Shiraz 4.2: large announcements go to the card ahead of the submission that reads them, on a copy queue of their own (`SHIRAZ_EARLY_COPIES`,
//! `shiraz_fixes::early`, which also says why and measures it in play).
//!
//! The title announces most of what it writes for a frame while the card is still at the one before: pages its contexts are through with, and the frame
//! heaps. A thread of ours takes those from the shards once there is a megabyte of them, and sends them. Submissions wait for them on the card, where they
//! are not there yet. What came too late for that, and every small write, goes with the submission as before.
//!
//! The order of two writes of the same bytes has to stay. Our queue runs beside the one that draws, so a range is left to the submission where an older
//! write of it is
//! - still in a shard, as a small one or as one that is itself left there, or
//! - in a submission that has not finished ([`Marks`]: the last submission that carried each [`STRIPE`] bytes of the heap).
//!
//! The other way round nothing is needed: a submission goes behind everything that was sent early before it (`Host::behind_copies`), and the lock
//! ([`behind_it`]) keeps it from overtaking ranges that are taken but not yet on the queue.
//!
//! That a copy may run while the card draws an earlier frame is no more than what the title expects of a console, where the card sees a write at once: it
//! writes only what no list in flight reads. The layer's own copy queue has always relied on that.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Fence;

use super::{CopyClass, CopyUp, Event, Queued, shards, take_queued_pieces, writers_done};
use crate::host::EarlyQueue;

/// So much has to have come together for a send.
const ENOUGH: u64 = 1 << 20;
/// More copies than this in one send are left to the submission: looking through them would take longer than it gives.
const MOST: usize = 4096;
/// How finely it is kept which submission carried what.
const STRIPE: u64 = 256;

/// The last submission that carried each stripe of the heap.
#[derive(Default)]
struct Marks(Vec<u64>);

impl Marks {
    fn stripes(at: u64, len: u64) -> std::ops::Range<usize> {
        (at / STRIPE) as usize..(at + len).div_ceil(STRIPE) as usize
    }

    fn carried(&mut self, at: u64, len: u64, number: u64) {
        let stripes = Self::stripes(at, len);
        if self.0.len() < stripes.end {
            self.0.resize(stripes.end, 0);
        }
        self.0[stripes].fill(number);
    }

    fn free(&self, at: u64, len: u64, finished: u64) -> bool {
        let stripes = Self::stripes(at, len);
        let end = stripes.end.min(self.0.len());
        self.0.get(stripes.start..end).is_none_or(|marks| marks.iter().all(|&number| number <= finished))
    }
}

/// A range in the heap, and its place among all writes.
#[derive(Clone, Copy, Debug)]
struct Write {
    seq: u64,
    at: u64,
    len: u64,
    early: bool,
}

/// Which of `large`, sorted by their place, can go now. `small`: writes that stay, sorted by where they begin, none longer than [`super::SMALL_MAX`].
fn can_go(large: &[Write], small: &[(u64, u64, u64)], marks: &Marks, finished: u64) -> Vec<bool> {
    let mut stays: Vec<(u64, u64)> = Vec::new();
    large
        .iter()
        .map(|w| {
            let end = w.at + w.len;
            let behind_small = || {
                let first = small.partition_point(|s| s.0 + super::SMALL_MAX as u64 <= w.at);
                small[first..].iter().take_while(|s| s.0 < end).any(|s| s.0 + s.1 > w.at && s.2 < w.seq)
            };
            let goes = w.early
                && marks.free(w.at, w.len, finished)
                && !stays.iter().any(|&(a, b)| a < end && w.at < b)
                && !behind_small();
            if !goes {
                stays.push((w.at, end));
            }
            goes
        })
        .collect()
}

#[derive(Default)]
pub(super) struct State {
    marks: Marks,
}

impl State {
    /// These ranges go with submission `number`.
    pub(super) fn goes(&mut self, number: u64, ranges: impl Iterator<Item = (u64, u64)>) {
        WAITING.store(0, Release);
        let mut bytes = 0;
        for (at, len) in ranges {
            self.marks.carried(at, len, number);
            bytes += len;
        }
        COUNTS[3].fetch_add(bytes, Relaxed);
    }
}

static STATE: Mutex<State> = Mutex::new(State { marks: Marks(Vec::new()) });
/// The queue is there, and the thread.
static READY: AtomicBool = AtomicBool::new(false);
static QUEUE: OnceLock<Option<EarlyQueue>> = OnceLock::new();
/// Bytes that came since the last send.
static WAITING: AtomicU64 = AtomicU64::new(0);
static WAKE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());
/// Sends, their copies and bytes; bytes that went with submissions; ranges left to them, and bytes; milliseconds from a send to its end, in millionths;
/// submissions behind a send, and those it was not through for.
static COUNTS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether such an announcement may go ahead of its submission: what the title writes anew for each frame, in memory no list in flight reads. What it
/// writes over in place (the materials' constants, records) and what is ours goes with the submission.
pub(super) fn may(event: Event) -> bool {
    on()
        && matches!(
            event,
            Event::WriteBack | Event::Flip | Event::TransientRelease | Event::TransientKick | Event::TransientRetired | Event::InstanceLists
        )
}

/// Whether anything goes early now.
pub(crate) fn on() -> bool {
    READY.load(Relaxed) && shiraz_fixes::early::now()
}

/// So many bytes more wait in a shard.
pub(super) fn queued(bytes: u64) {
    let before = WAITING.fetch_add(bytes, AcqRel);
    if before < ENOUGH && before + bytes >= ENOUGH {
        // (Under the lock: the thread has looked and waits, or looks after this.)
        drop(WAKE.0.lock().unwrap_or_else(PoisonError::into_inner));
        WAKE.1.notify_one();
    }
}

/// For a submission that takes what is queued: everything taken to go early before this is on its queue, and nothing more is taken until this is let go.
pub(super) fn behind_it() -> Option<MutexGuard<'static, State>> {
    READY.load(Acquire).then(state)
}

/// The queue's fence and the last value it was told to reach (none: nothing ever went early).
pub(crate) fn sent() -> Option<(&'static ID3D12Fence, u64)> {
    let queue = QUEUE.get()?.as_ref()?;
    let value = queue.sent();
    (value != 0).then_some((queue.fence(), value))
}

/// A submission went behind [`sent`]; `waits`: it was not there yet.
pub(crate) fn went_behind(waits: bool) {
    COUNTS[7].fetch_add(1, Relaxed);
    COUNTS[8].fetch_add(u64::from(waits), Relaxed);
}

/// With the first frame: the queue and the thread, if this is a PC for it.
fn begins(host: &'static crate::host::Host) {
    QUEUE.get_or_init(|| {
        let nvidia = larp_shader::emit::host_nvidia();
        // (In the feed's other forms every announcement goes through its one lock.)
        let can = nvidia && super::outside_lock() && !super::direct_wanted();
        let folder = crate::pipeline::folder();
        if !shiraz_fixes::early::begins(folder, can, crate::bench::on()) || !super::outside_lock() || super::direct_wanted() {
            return None;
        }
        let queue = match host.early_queue() {
            Ok(queue) => queue,
            Err(e) => {
                tracing::warn!(error = %e, "early copies: no queue for them; they go with the lists");
                return None;
            }
        };
        let thread = std::thread::Builder::new().name("larp-early".into()).spawn(works);
        READY.store(thread.is_ok(), Release);
        Some(queue)
    });
}

/// A frame was handed over.
pub(crate) fn frame(draws: u64) {
    if let Some(host) = crate::host::made_host() {
        begins(host);
    }
    if !READY.load(Relaxed) {
        return;
    }
    shiraz_fixes::early::frame(Instant::now(), !crate::corners::plays(draws));
    static SINCE: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let Ok(mut since) = SINCE.try_lock() else { return };
    let (began, frames) = since.get_or_insert_with(|| (Instant::now(), 0));
    *frames += 1;
    if began.elapsed() < Duration::from_secs(30) {
        return;
    }
    let n = *frames as f64;
    *since = None;
    let c = COUNTS.each_ref().map(|c| c.swap(0, Relaxed) as f64);
    tracing::info!(
        "early copies per frame over {n} frames: {:.2} MB in {:.1} copies went ahead in {:.1} sends, each through after {:.2} ms; {:.2} MB went with the \
         submissions, {:.2} MB of it in {:.1} ranges that could not go earlier; {:.1} submissions behind a send, {:.1} of them before it was through \
         (SHIRAZ_EARLY_COPIES=0 sends all with the submissions)",
        c[2] / 1e6 / n,
        c[1] / n,
        c[0] / n,
        c[6] / 1e6 / c[0].max(1.0),
        c[3] / 1e6 / n,
        c[5] / 1e6 / n,
        c[4] / n,
        c[7] / n,
        c[8] / n,
    );
}

/// Takes what can go from the shards, under all of their locks, as a submission does: with the shard each came from, and the generation of its writers.
fn takes(marks: &Marks, finished: u64) -> Option<(Vec<(usize, Queued)>, usize)> {
    let mut held: Vec<_> = shards().iter().map(|shard| shard.lock().unwrap_or_else(PoisonError::into_inner)).collect();
    let n: usize = held.iter().map(|s| s.queued.len()).sum();
    if n == 0 || n > MOST {
        return None;
    }
    let mut order: Vec<(Write, usize, usize)> = Vec::with_capacity(n);
    let mut small = Vec::new();
    for (i, shard) in held.iter().enumerate() {
        order.extend(shard.queued.iter().enumerate().map(|(k, q)| (Write { seq: q.seq, at: q.at, len: q.len, early: q.early }, i, k)));
        small.extend(shard.pending_small.iter().map(|s| (s.at, u64::from(s.len), s.seq)));
    }
    order.sort_unstable_by_key(|o| o.0.seq);
    small.sort_unstable();
    let writes: Vec<Write> = order.iter().map(|o| o.0).collect();
    let goes = can_go(&writes, &small, marks, finished);
    let mut picked: Vec<Vec<bool>> = held.iter().map(|s| vec![false; s.queued.len()]).collect();
    let (mut left, mut any) = ((0, 0), false);
    for (&(w, i, k), &goes) in order.iter().zip(&goes) {
        picked[i][k] = goes;
        any |= goes;
        if w.early && !goes {
            left = (left.0 + 1, left.1 + w.len);
        }
    }
    COUNTS[4].fetch_add(left.0, Relaxed);
    COUNTS[5].fetch_add(left.1, Relaxed);
    if !any {
        return None;
    }
    let mut taken = Vec::with_capacity(n);
    for (i, shard) in held.iter_mut().enumerate() {
        let picked = &picked[i];
        let mut k = 0;
        taken.extend(shard.queued.extract_if(.., |_| (picked[k], k += 1).0).map(|q| (i, q)));
    }
    let generation = super::next_generation();
    drop(held);
    taken.sort_unstable_by_key(|t| t.1.seq);
    Some((taken, generation))
}

fn works() {
    let Some(heap) = wait_for_heap() else { return };
    let Some(queue) = QUEUE.get().and_then(Option::as_ref) else { return };
    loop {
        {
            let guard = WAKE.0.lock().unwrap_or_else(PoisonError::into_inner);
            if WAITING.load(Acquire) < ENOUGH {
                drop(WAKE.1.wait_timeout(guard, Duration::from_millis(200)).unwrap_or_else(PoisonError::into_inner));
            }
        }
        if WAITING.load(Acquire) < ENOUGH {
            continue;
        }
        WAITING.store(0, Release);
        let (taken, began, value) = {
            let state = state();
            let Some((taken, generation)) = takes(&state.marks, crate::host::finished()) else { continue };
            writers_done(generation);
            let copies: Vec<CopyUp<&_>> = taken
                .iter()
                .map(|(_, q)| CopyUp { class: CopyClass::Heap, to: &heap.buffer, from: q.source.buffer(&[]), offset: q.offset, at: q.at, len: q.len })
                .collect();
            let (value, copies, bytes) = queue.send(&copies);
            COUNTS[0].fetch_add(1, Relaxed);
            COUNTS[1].fetch_add(copies, Relaxed);
            COUNTS[2].fetch_add(bytes, Relaxed);
            (taken, Instant::now(), value)
        };
        if !queue.waits(value) {
            // (The card is gone; what was taken stays as it is, and the run ends elsewhere.)
            READY.store(false, Release);
            std::mem::forget(taken);
            return;
        }
        COUNTS[6].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        // The copies have run: their upload memory is free at once, whatever submission comes next.
        for (i, shard) in shards().iter().enumerate() {
            let mine: Vec<&Queued> = taken.iter().filter(|t| t.0 == i).map(|t| &t.1).collect();
            if !mine.is_empty() {
                let mut shard = shard.lock().unwrap_or_else(PoisonError::into_inner);
                take_queued_pieces(&mine, |q| (q.arena, q.pieces), |arena| shard.staging.taken(arena, 0));
            }
        }
    }
}

/// The heap's buffer on the card, once it is made.
fn wait_for_heap() -> Option<std::sync::Arc<crate::shadow::Shadow>> {
    loop {
        if super::NOT_FED.load(Relaxed) {
            return None;
        }
        if let Some(heap) = super::FED.get() {
            return Some(heap.clone());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(seq: u64, at: u64, len: u64) -> Write {
        Write { seq, at, len, early: true }
    }

    #[test]
    fn a_range_waits_for_the_submission_that_carried_it_before() {
        let mut marks = Marks::default();
        marks.carried(1000, 3000, 7);
        assert!(!marks.free(3900, 200, 6));
        assert!(marks.free(3900, 200, 7));
        // (The stripe of its last bytes is the whole stripe.)
        assert!(!marks.free(4090, 6, 6));
        assert!(marks.free(4096, 1 << 20, 6));
        assert!(marks.free(0, 768, 0));
    }

    #[test]
    fn nothing_goes_ahead_of_an_older_write_of_the_same_bytes() {
        let marks = Marks::default();
        // The second covers a part of the first, which stays: so does it, and the third behind it.
        let mut large = [write(1, 0, 8192), write(2, 4096, 8192), write(3, 12000, 5000), write(4, 20000, 5000)];
        large[0].early = false;
        assert_eq!(can_go(&large, &[], &marks, 0), [false, false, false, true]);
        // A small write that is older, and one that is newer.
        let large = [write(5, 0, 8192), write(9, 8192, 8192)];
        assert_eq!(can_go(&large, &[(8000, 64, 7), (8190, 64, 8)], &marks, 0), [true, false]);
    }

    /// Whatever goes early, and with whichever submission the rest does: each byte ends as the last write left it, in every submission that reads it.
    #[test]
    fn the_last_write_of_every_byte_is_what_the_card_reads() {
        const LEN: usize = 32 << 10;
        let mut dice = 0x2545_f491_4f6c_dd1d_u64;
        let mut roll = |n: u64| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            dice % n
        };
        for _ in 0..60 {
            let (mut title, mut marks) = (vec![0u64; LEN], Marks::default());
            let (mut waits, mut small): (Vec<Write>, Vec<Write>) = Default::default();
            // What each queue still has to do, in its order; a submission goes behind so many early sends.
            let (mut early, mut drawn): (Vec<Vec<Write>>, std::collections::VecDeque<(u64, usize, Vec<Write>, Vec<u64>)>) = Default::default();
            let (mut card, mut early_done) = (vec![0u64; LEN], 0);
            let (mut number, mut finished) = (0, 0);
            let puts = |card: &mut Vec<u64>, writes: &[Write]| writes.iter().for_each(|w| card[w.at as usize..(w.at + w.len) as usize].fill(w.seq));
            for seq in 1..400 {
                match roll(10) {
                    0..=5 => {
                        let is_small = roll(3) == 0;
                        let len = if is_small { 1 + roll(4096) } else { 4097 + roll(12000) };
                        let at = roll(LEN as u64 - len);
                        // (The title writes nothing that a list in flight reads; here every list reads everything, so what was written is compared below
                        // as it was at the submission, but for bytes written since.)
                        title[at as usize..(at + len) as usize].fill(seq);
                        (if is_small { &mut small } else { &mut waits }).push(Write { seq, at, len, early: roll(5) != 0 });
                    }
                    6 => {
                        let mut s: Vec<_> = small.iter().map(|s| (s.at, s.len, s.seq)).collect();
                        s.sort_unstable();
                        let goes = can_go(&waits, &s, &marks, finished);
                        let mut goes = goes.iter();
                        let (go, stay) = waits.iter().partition(|_| *goes.next().unwrap());
                        waits = stay;
                        early.push(go);
                    }
                    7 => {
                        number += 1;
                        let mut with: Vec<Write> = waits.drain(..).chain(small.drain(..)).collect();
                        with.sort_unstable_by_key(|w| w.seq);
                        with.iter().for_each(|w| marks.carried(w.at, w.len, number));
                        drawn.push_back((number, early.len(), with, title.clone()));
                    }
                    8 if early_done < early.len() => {
                        puts(&mut card, &early[early_done]);
                        early_done += 1;
                    }
                    _ => {
                        if let Some((n, behind, with, was)) = drawn.pop_front() {
                            while early_done < behind {
                                puts(&mut card, &early[early_done]);
                                early_done += 1;
                            }
                            puts(&mut card, &with);
                            // As it was then, or newer: never older.
                            assert!(card.iter().zip(&was).all(|(c, w)| c >= w));
                            finished = n;
                        }
                    }
                }
            }
        }
    }
}
