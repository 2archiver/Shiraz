//! Shiraz 1.8.3: what the title's streaming reads did, said every 30
//! seconds in every build (the `stats` module's report is for diagnostics
//! builds only). A place that loads slowly, such as an interior, shows here
//! as reads waiting long behind others; a quiet line while it loads points
//! elsewhere (the card, the pipelines).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// How often the line is said.
const EVERY_MS: u64 = 30_000;

static READS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static MOST_WAITING: AtomicU64 = AtomicU64::new(0);
static LONGEST_WAIT_MS: AtomicU64 = AtomicU64::new(0);
static SAID_AT_MS: AtomicU64 = AtomicU64::new(0);

fn since_start_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The reads waiting for a worker now, and when the oldest of them was
/// submitted. Scalars only: called with the scheduler's lock held.
pub(super) fn waiting(count: usize, oldest: Option<Instant>) {
    MOST_WAITING.fetch_max(count as u64, Relaxed);
    if let Some(at) = oldest {
        let waited = u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX);
        LONGEST_WAIT_MS.fetch_max(waited, Relaxed);
    }
}

/// A read of `bytes` finished; says the line when it is due. Called
/// without the scheduler's lock.
pub(super) fn read(bytes: u64) {
    READS.fetch_add(1, Relaxed);
    BYTES.fetch_add(bytes, Relaxed);
    let now = since_start_ms();
    let said = SAID_AT_MS.load(Relaxed);
    if now.saturating_sub(said) < EVERY_MS || SAID_AT_MS.compare_exchange(said, now, Relaxed, Relaxed).is_err() {
        return;
    }
    let reads = READS.swap(0, Relaxed);
    let mb = BYTES.swap(0, Relaxed) as f64 / 1_048_576.0;
    let most_waiting = MOST_WAITING.swap(0, Relaxed);
    let longest_wait_ms = LONGEST_WAIT_MS.swap(0, Relaxed);
    // Shiraz 1.9.9: of those, the reads the quick worker took ahead of the
    // disk (memory sources and results already held).
    let quick = super::QUICK_STARTS.swap(0, Relaxed);
    // Shiraz 2.1: of those, the reads started ahead of their queue's front
    // in disk order on a hard disk.
    let disk_ordered = super::DISK_ORDERED.swap(0, Relaxed);
    // Shiraz 2.2: spans read in one go on a hard disk, the waiting reads
    // they held besides their first, and their megabytes.
    let merged_spans = super::merge::SPANS.swap(0, Relaxed);
    let merged_reads = super::merge::HELD.swap(0, Relaxed);
    let merged_mb = super::merge::BYTES.swap(0, Relaxed) as f64 / 1_048_576.0;
    // Shiraz 2.7.1: reads that started no span, being inside one read lately.
    let merged_cached = super::merge::CACHED.swap(0, Relaxed);
    // Shiraz 2.7: what the decoded-result store on C: served of the BCPack
    // requests, did not hold (read from the game's disk) and took to keep.
    let (store_served, store_missing, store_kept) = super::store::brief();
    // Shiraz 3.0 (VODKA 0.9.1 barrier priority): synchronous realtime reads
    // started ahead of the streaming ring's oldest slot.
    let sync_first = super::BARRIER_OVERRIDES.swap(0, Relaxed);
    tracing::info!(
        seconds = now.saturating_sub(said) / 1000,
        reads,
        mb = format!("{mb:.0}"),
        most_waiting,
        longest_wait_ms,
        quick,
        disk_ordered,
        merged_spans,
        merged_reads,
        merged_mb = format!("{merged_mb:.0}"),
        merged_cached,
        store_served,
        store_missing,
        store_kept,
        sync_first,
        "streaming reads: the title's reads in the last stretch, the most waiting at once and the longest a read waited for a worker"
    );
}
