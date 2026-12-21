//! Shiraz 2.6: what the screen times line (`larp_hle::screentimes`) needs
//! from the renderer: the title's presents since the last ask, the longest
//! time between two of them, and the game's streaming reads waiting now.
//! It only counts: nothing drawn changes.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static PRESENTS: AtomicU64 = AtomicU64::new(0);
/// When the last present returned (microseconds from the first one), and
/// the longest gap between two since the last [`take`].
static LAST_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);

fn now_us() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_micros()).unwrap_or(u64::MAX).max(1)
}

/// At each of the title's presents.
pub(crate) fn present() {
    let now = now_us();
    let last = LAST_US.swap(now, Relaxed);
    if last != 0 {
        LONGEST_US.fetch_max(now.saturating_sub(last), Relaxed);
    }
    PRESENTS.fetch_add(1, Relaxed);
}

/// The presents since the last call, and the longest time between two
/// presents in that stretch (in milliseconds), counting the time since the
/// last present when no present came at all.
pub fn take() -> (u64, u64) {
    let frames = PRESENTS.swap(0, Relaxed);
    let longest = LONGEST_US.swap(0, Relaxed);
    let last = LAST_US.load(Relaxed);
    let since_last = if last == 0 { 0 } else { now_us().saturating_sub(last) };
    (frames, longest.max(since_last) / 1000)
}

/// The game's streaming reads waiting now, and how long the oldest has
/// waited in milliseconds.
pub fn reads_waiting() -> (usize, u64) {
    crate::pipeline::phone::waiting_now()
}

/// Shiraz 2.6, for the low RAM guard: takes the NVIDIA driver's shader cache
/// out of the process's working set now, on an idle thread of its own.
pub fn trim_driver_cache_for_low_ram(free_mb: u64) {
    crate::drivercache::trim_now(free_mb);
}
