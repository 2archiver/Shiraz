//! Shiraz 3.4: buffers' host copies made ahead of the draw (`SHIRAZ_BUFFER_AHEAD=1`, off by
//! default).
//!
//! The idea is Vertex's (`engine/crates/larp-gpu/src/bufahead.rs` on its `source` branch,
//! 60c712e, proneon, from cnf-extras, GPL-3.0-or-later); this is Shiraz's own, smaller version of
//! it, on Shiraz's copy table. A title buffer's host copy (`crate::shadow`) is made at its first
//! fetch, and a buffer view's making waits for the draw that reads it (`crate::descriptor::host`:
//! a buffer view written is made later). Vertex measured such first fetches at up to 199 ms on a
//! recording thread. The title writes the view's record before it draws with it, so here the
//! buffer range of each such write is handed to one worker thread (below normal priority) that
//! asks the copy table for it, as the draw would: the copy is made there and the draw finds it.
//!
//! Only ranges inside a buffer the title registered are asked for (`crate::shadow::extent`), so a
//! guess never starts a copy of loose title memory. Bounds, per frame: at most [`FRAME_MB`] and
//! [`FRAME_N`] copies asked for; a range is handed again only after [`REHAND_MS`]. Where the copies
//! lie (the PC's memory or the card's) is the copy table's own rule, as for a draw's fetch.
//!
//! Counted whether on or off ([`line`], in the card memory summary): the draw-time fetches of a
//! constant view that took 1 ms or more (a copy made then), their time, and of them those whose
//! range was handed ahead; and with it on, the ranges handed, dropped and asked for.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Most MB of copies asked for in one frame.
const FRAME_MB: u64 = 32;
/// Most copies asked for in one frame.
const FRAME_N: u64 = 32;
/// A range seen again is handed again only after this long.
const REHAND_MS: u64 = 2_000;
/// Ranges waiting for the worker; past this a range is dropped (counted).
const QUEUE: usize = 4096;
/// Ranges remembered for [`REHAND_MS`] and for the draws' lookups; the oldest go past it.
const SEEN: usize = 65_536;

/// `SHIRAZ_BUFFER_AHEAD`: on for 1, on, true or yes; read once.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("SHIRAZ_BUFFER_AHEAD")
            .ok()
            .is_some_and(|v| ["1", "on", "true", "yes"].iter().any(|w| v.trim().eq_ignore_ascii_case(w)))
            // Never with Benchmark mode.
            && !crate::bench::on();
        tracing::info!(on, "buffers: host copies made ahead of the draw by a worker (SHIRAZ_BUFFER_AHEAD, off by default)");
        on
    })
}

#[derive(Clone, Copy)]
#[repr(usize)]
enum C {
    Handed,
    Dropped,
    Asked,
    AskedMb,
    NotRegistered,
    Capped,
    SlowFetches,
    SlowUs,
    SlowHanded,
    SlowMostUs,
}
const COUNTS: usize = 10;
static COUNTERS: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

fn add(c: C, n: u64) {
    COUNTERS[c as usize].fetch_add(n, Relaxed);
}

struct Queue {
    waiting: VecDeque<(u64, u64)>,
    /// When each range (by address) was last handed.
    seen: HashMap<u64, Instant>,
}

static QUEUED: Mutex<Option<Queue>> = Mutex::new(None);
static WAKE: Condvar = Condvar::new();

/// The title wrote a buffer view's record over `[address, address + len)`, and its making waits
/// for a draw (`crate::descriptor::host`). Only with [`on`].
pub(crate) fn written(address: u64, len: u64) {
    if len == 0 {
        return;
    }
    static WORKER: std::sync::Once = std::sync::Once::new();
    WORKER.call_once(|| {
        let _ = std::thread::Builder::new().name("shiraz-bufahead".into()).spawn(worker);
    });
    let now = Instant::now();
    let mut g = QUEUED.lock().unwrap_or_else(|e| e.into_inner());
    let q = g.get_or_insert_with(|| Queue { waiting: VecDeque::new(), seen: HashMap::new() });
    if q.seen.get(&address).is_some_and(|&at| now.duration_since(at) < Duration::from_millis(REHAND_MS)) {
        return;
    }
    if q.seen.len() >= SEEN {
        let old = Duration::from_millis(REHAND_MS);
        q.seen.retain(|_, at| now.duration_since(*at) < old);
        if q.seen.len() >= SEEN {
            q.seen.clear();
        }
    }
    q.seen.insert(address, now);
    if q.waiting.len() >= QUEUE {
        add(C::Dropped, 1);
        return;
    }
    q.waiting.push_back((address, len));
    add(C::Handed, 1);
    drop(g);
    WAKE.notify_one();
}

fn worker() {
    // SAFETY: sets the priority of this worker only.
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let (mut frame, mut bytes, mut count) = (u64::MAX, 0u64, 0u64);
    loop {
        let next = {
            let mut g = QUEUED.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(r) = g.as_mut().and_then(|q| q.waiting.pop_front()) {
                    break r;
                }
                g = WAKE.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        };
        let (address, len) = next;
        let now = crate::frame::current();
        if now != frame {
            (frame, bytes, count) = (now, 0, 0);
        }
        if bytes >= FRAME_MB << 20 || count >= FRAME_N {
            add(C::Capped, 1);
            continue;
        }
        // Only a range inside a buffer the title registered: never a loose window.
        let registered = crate::shadow::extent(address)
            .is_some_and(|(start, size)| address >= start && address.saturating_add(len) <= start.saturating_add(size));
        if !registered {
            add(C::NotRegistered, 1);
            continue;
        }
        count += 1;
        bytes += len;
        add(C::Asked, 1);
        add(C::AskedMb, len);
        let _ = crate::shadow::try_find(address, len);
    }
}

/// Whether `address` was handed ahead in the last [`REHAND_MS`].
fn handed(address: u64) -> bool {
    let g = QUEUED.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref()
        .and_then(|q| q.seen.get(&address))
        .is_some_and(|at| at.elapsed() < Duration::from_millis(REHAND_MS))
}

/// A draw-time fetch of a constant view's copy at `address` took `took` (`crate::descriptor::host`):
/// counted from 1 ms.
pub(crate) fn fetched(address: u64, took: Duration) {
    if took < Duration::from_millis(1) {
        return;
    }
    let us = took.as_micros() as u64;
    add(C::SlowFetches, 1);
    add(C::SlowUs, us);
    COUNTERS[C::SlowMostUs as usize].fetch_max(us, Relaxed);
    if on() && handed(address) {
        add(C::SlowHanded, 1);
    }
}

/// For the card memory summary (`crate::cardmem`): the counts since the start.
pub(crate) fn line() -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNTERS[i].load(Relaxed));
    let mut s = format!(
        "constant views' fetches at the draw of 1 ms or more {} ({} ms in all, longest {} ms)",
        c[C::SlowFetches as usize],
        c[C::SlowUs as usize] / 1000,
        c[C::SlowMostUs as usize] / 1000
    );
    if on() {
        s += &format!(
            ", of them handed ahead {}; ahead: handed {}, dropped {}, asked for {} ({} MB), not in a registered buffer {}, over the frame's bound {}",
            c[C::SlowHanded as usize],
            c[C::Handed as usize],
            c[C::Dropped as usize],
            c[C::Asked as usize],
            c[C::AskedMb as usize] >> 20,
            c[C::NotRegistered as usize],
            c[C::Capped as usize]
        );
    }
    s
}
