//! Shiraz 2.6: the low RAM guard. When the PC's free RAM runs low, Shiraz
//! gives back its own decoded zlib working set ([`super::inflate_cache`]).
//!
//! In the 2.5 log on a 32 GB laptop, free RAM fell to 262 MB at one point
//! (the process's resident memory went from about 15 GB to 21 GB in under
//! a minute, with its committed memory flat), and for the next two minutes
//! frames waited about 0.35 s on the GPU every few seconds. The card's
//! memory was over its budget then, as it is all session, so part of it
//! lives in the PC's RAM. The decoded working set (up to 1 GB with "use
//! spare RAM") is Shiraz's own and can be decoded again from the disk, so
//! when free RAM is below [`LOW_MB`] it is let go. That is a small part of
//! a jump like the one in the log; the rest is the game's own memory.
//!
//! Checked after a streaming read finishes, at most once per [`EVERY_MS`];
//! once given back, not again for [`AGAIN_MS`]. `SHIRAZ_LOW_RAM_GUARD=0`
//! turns it off.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// Free RAM under this gives the cache back.
const LOW_MB: u64 = 1536;
/// How often free RAM is looked at.
const EVERY_MS: u64 = 2_000;
/// The least time between two give-backs.
const AGAIN_MS: u64 = 30_000;

static LOOKED_AT_MS: AtomicU64 = AtomicU64::new(0);
static GAVE_AT_MS: AtomicU64 = AtomicU64::new(0);

fn since_start_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX).max(1)
}

fn switched_on(asked: Option<&str>) -> bool {
    !asked.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switched_on(std::env::var("SHIRAZ_LOW_RAM_GUARD").ok().as_deref());
        tracing::info!(
            on,
            low_mb = LOW_MB,
            "dstorage: low RAM guard: when the PC's free RAM is low, Shiraz gives back its decoded data cache \
             (SHIRAZ_LOW_RAM_GUARD=0 turns it off)"
        );
        on
    })
}

/// Whether to give the cache back: free RAM (`free_mb`) is low, the cache
/// holds something, and the last give-back was long enough ago.
fn due(free_mb: u64, held: usize, now_ms: u64, gave_at_ms: u64) -> bool {
    free_mb < LOW_MB && held > 0 && (gave_at_ms == 0 || now_ms.saturating_sub(gave_at_ms) >= AGAIN_MS)
}

/// After a streaming read finishes.
pub(super) fn check() {
    let now = since_start_ms();
    let looked = LOOKED_AT_MS.load(Relaxed);
    if now.saturating_sub(looked) < EVERY_MS || LOOKED_AT_MS.compare_exchange(looked, now, Relaxed, Relaxed).is_err() {
        return;
    }
    if !on() {
        return;
    }
    let Some(free_mb) = free_ram_mb() else { return };
    let held = super::inflate_cache::held();
    if !due(free_mb, held, now, GAVE_AT_MS.load(Relaxed)) {
        return;
    }
    GAVE_AT_MS.store(now, Relaxed);
    let freed = super::inflate_cache::release_decoded();
    tracing::info!(
        pc_ram_free_mb = free_mb,
        freed_mb = freed >> 20,
        "dstorage: low RAM guard: the PC's free RAM is low, Shiraz gave back its decoded data cache"
    );
}

#[cfg(windows)]
fn free_ram_mb() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `dwLength` is initialized to the struct size and Windows fills the buffer.
    (unsafe { GlobalMemoryStatusEx(&mut mem) } != 0).then_some(mem.ullAvailPhys >> 20)
}

#[cfg(not(windows))]
fn free_ram_mb() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_ram_guard_gives_back_only_when_ram_is_low_and_not_too_often() {
        // Plenty of free RAM: nothing.
        assert!(!due(8_000, 1 << 20, 10_000, 0));
        // Low free RAM and a cache: give it back.
        assert!(due(262, 1 << 20, 10_000, 0));
        // Nothing held: nothing to give.
        assert!(!due(262, 0, 10_000, 0));
        // Given back 10 s ago: wait.
        assert!(!due(262, 1 << 20, 20_000, 10_000));
        // 30 s on: again.
        assert!(due(262, 1 << 20, 40_000, 10_000));
        assert!(switched_on(None));
        assert!(!switched_on(Some(" off ")));
        assert!(!switched_on(Some("0")));
        assert!(switched_on(Some("1")));
    }
}
