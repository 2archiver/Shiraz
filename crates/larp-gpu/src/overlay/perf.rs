//! The performance panel, in the output's top left corner
//! ([`super::show_in_corner`]): the title's frame rate and frame time over
//! the last second (with the rate frame generation presents at, while it
//! runs, in brackets after the title's) and a graph of the last frames'
//! times, the same pair
//! for the slowest hundredth and thousandth of the last minute's frames and
//! for its longest frame, how busy the card is and what a frame copies, how
//! busy the processors are (this process and the whole PC), the
//! process's and the card's memory (VRAM use, streaming target and DXGI
//! budget), what of the card's memory each of the layer's
//! pools holds (`crate::hostmem`), and the host pipelines made and being
//! made. Toggled with F9 (`larp_hle`'s
//! gameinput), shown from the start with `LARP_PERF_OVERLAY=1`. The
//! settings menu, in the middle, shows beside it.
//!
//! Hidden, a present reads one atomic here. Shown, each of the title's
//! frames at the host's present notes its time ([`frame`]), and four times a
//! second a worker makes and draws the panel from the recorded times, the
//! frame line's figures ([`second`]), and the system's memory queries.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// What the panel is made of, for the piece both renderers share.
mod panel {
    pub(crate) use super::super::{Band, Panel, Row, Span, Tone};

    /// The colours of the figures that have one of their own.
    pub(crate) struct Colours {
        pub(crate) shown: [u8; 3],
        pub(crate) free: [u8; 3],
        pub(crate) other: [u8; 3],
        pub(crate) unnamed: [u8; 3],
    }

    pub(crate) fn colours() -> Colours {
        let p = super::super::palette();
        Colours { shown: p.ok, free: p.border_strong, other: p.fg_subtle, unnamed: p.surface_hover }
    }
}
#[path = "../../../shiraz-fixes/src/f9.rs"]
pub(super) mod f9;
pub(crate) use f9::Size;

/// Presses of F9 so far (`Size::of(TOGGLES)` cycles Off -> Simple -> Full -> Off);
/// [`UNREAD`] until the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = Size::first(&std::env::var("LARP_PERF_OVERLAY").unwrap_or_default());
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// The panel's size now (for the HUD placement that depends on it).
pub(crate) fn size() -> Size {
    Size::of(toggles())
}

/// Cycles the performance overlay: Off -> Simple -> Full -> Off.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let mut held = sampler::lock();
    let next = TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    match Size::of(next) {
        Size::Off => {
            *held = None;
            sampler::clear();
            super::hide_corner();
        }
        Size::Simple | Size::Full => {
            // Preserve collected frame history when switching Simple -> Full
            // and force an immediate redraw on the next frame.
            if let Some(s) = held.as_mut() {
                s.switch_session(next);
            }
        }
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Frames shown by a present beyond the one it was given: those Streamline's
/// or XeSS's frame generation adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy share in percent, and a frame's draws.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static DRAWS: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: f64, frames: f64) {
    static BEFORE: AtomicU64 = AtomicU64::new(0);
    let drawn = crate::draw::drawn();
    let draws = drawn.saturating_sub(BEFORE.swap(drawn, Ordering::Relaxed)) as f64 / frames.max(1.0);
    BUSY.store((busy_percent as f32).to_bits(), Ordering::Relaxed);
    DRAWS.store((draws as f32).to_bits(), Ordering::Relaxed);
}

/// Thread IDs and kernel + user times from a Windows x64 SystemProcessInformation snapshot.
#[cfg(any(test, all(windows, target_arch = "x86_64")))]
fn process_threads(mut buf: &[u8], me: u32) -> Vec<(u32, u64)> {
    const HEADER: usize = 0x100;
    const THREAD: usize = 0x50;
    while buf.len() >= HEADER {
        let next = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        let end = if next == 0 { buf.len() } else { next };
        if !(HEADER..=buf.len()).contains(&end) {
            break;
        }
        // UniqueProcessId is at +0x50. +0x68 is the process key (#315).
        let pid = u64::from_le_bytes(buf[0x50..0x58].try_into().unwrap());
        if pid == u64::from(me) {
            let count = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
            let mut out = Vec::with_capacity(count.min((end - HEADER) / THREAD));
            for thread in buf[HEADER..end].chunks_exact(THREAD).take(count) {
                let tid = u64::from_le_bytes(thread[0x30..0x38].try_into().unwrap()) as u32;
                if tid != 0 {
                    let kernel = i64::from_le_bytes(thread[..8].try_into().unwrap()).max(0) as u64;
                    let user = i64::from_le_bytes(thread[8..16].try_into().unwrap()).max(0) as u64;
                    out.push((tid, kernel + user));
                }
            }
            return out;
        }
        buf = &buf[end..];
    }
    Vec::new()
}

#[cfg(test)]
#[test]
fn thread_sample_matches_the_process_id_and_stays_within_its_record() {
    let mut buf = [0u8; 0x350];
    buf[..4].copy_from_slice(&0x100u32.to_le_bytes());
    buf[0x68..0x70].copy_from_slice(&42u64.to_le_bytes()); // Decoy process key.
    let process = &mut buf[0x100..];
    process[..4].copy_from_slice(&0x150u32.to_le_bytes());
    process[4..8].copy_from_slice(&2u32.to_le_bytes()); // Only one complete thread fits.
    process[0x50..0x58].copy_from_slice(&42u64.to_le_bytes());
    process[0x100..0x108].copy_from_slice(&7i64.to_le_bytes());
    process[0x108..0x110].copy_from_slice(&11i64.to_le_bytes());
    process[0x130..0x138].copy_from_slice(&17u64.to_le_bytes());
    process[0x180..0x188].copy_from_slice(&99u64.to_le_bytes()); // In the next process.
    assert_eq!(process_threads(&buf, 42), [(17, 18)]);
    assert!(process_threads(&buf, 43).is_empty());
}

type CpuPercentages = (f32, f32, Option<f32>);

/// CPU use over the last second or more: this process's and the whole PC's,
/// in percent of all the PC's logical processors, and the busiest thread of
/// this process, in percent of one processor (near 100% that thread is what
/// holds the frame rate back). `None` until two readings a second apart.
/// The thread percentage needs at least one thread common to both readings.
fn cpu_percent() -> Option<CpuPercentages> {
    use std::sync::Mutex;
    use std::time::Instant;

    /// One reading: when, this process's kernel + user time, and the PC's
    /// idle and kernel + user time (all in 100 ns units).
    #[derive(Clone, Copy)]
    struct Reading {
        at: Instant,
        process: u64,
        idle: u64,
        total: u64,
    }
    /// The last reading, the figures of the last full second, and each
    /// thread's kernel + user time at the last reading.
    static LAST: Mutex<(Option<Reading>, Option<CpuPercentages>, Vec<(u32, u64)>)> = Mutex::new((None, None, Vec::new()));

    /// Each thread of this process: its id and kernel + user time (100 ns units).
    /// Uses `NtQuerySystemInformation(SystemProcessInformation)` directly instead
    /// of `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` so it avoids mapping and
    /// unmapping a kernel section (`ZwUnmapViewOfSection`) and ~100 OpenThread
    /// syscalls every second while the F9 overlay is open.
    #[cfg(all(windows, target_arch = "x86_64"))]
    fn threads() -> Vec<(u32, u64)> {
        use std::ffi::c_void;
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;

        #[link(name = "ntdll", kind = "raw-dylib")]
        unsafe extern "system" {
            fn NtQuerySystemInformation(
                class: u32,
                info: *mut c_void,
                len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }

        const SYSTEM_PROCESS_INFORMATION: u32 = 5;
        const STATUS_INFO_LENGTH_MISMATCH: i32 = -1073741820; // 0xC0000004
        static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        let mut buf = BUF.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if buf.len() < 256 * 1024 {
            buf.resize(256 * 1024, 0);
        }
        let mut ret_len = 0u32;
        for _ in 0..4 {
            // SAFETY: querying SystemProcessInformation into a reusable buffer.
            let st = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PROCESS_INFORMATION,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut ret_len,
                )
            };
            if st >= 0 {
                // SAFETY: plain process ID query.
                let me = unsafe { GetCurrentProcessId() };
                return process_threads(&buf[..ret_len as usize], me);
            }
            if st == STATUS_INFO_LENGTH_MISMATCH {
                let next_len = (ret_len as usize).max(buf.len() * 2).min(32 * 1024 * 1024);
                buf.resize(next_len, 0);
            } else {
                break;
            }
        }
        Vec::new()
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn threads() -> Vec<(u32, u64)> {
        Vec::new()
    }

    #[cfg(windows)]
    fn read() -> Option<Reading> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
        let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let (mut idle, mut sys_kernel, mut sys_user) = (zero, zero, zero);
        // SAFETY: plain queries filling the FILETIMEs given.
        let ok = unsafe {
            GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) != 0
                && GetSystemTimes(&mut idle, &mut sys_kernel, &mut sys_user) != 0
        };
        // The PC's kernel time includes its idle time.
        ok.then(|| Reading {
            at: Instant::now(),
            process: ticks(kernel) + ticks(user),
            idle: ticks(idle),
            total: ticks(sys_kernel) + ticks(sys_user),
        })
    }
    #[cfg(not(windows))]
    fn read() -> Option<Reading> {
        None
    }

    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = read()?;
    match last.0 {
        Some(before) if now.at.duration_since(before.at).as_secs_f32() >= 1.0 => {
            let total = now.total.saturating_sub(before.total);
            let wall = now.at.duration_since(before.at).as_secs_f64() * 1e7;
            let threads = threads();
            if total > 0 {
                let busy = total.saturating_sub(now.idle.saturating_sub(before.idle));
                let process = now.process.saturating_sub(before.process);
                let pct = |part: u64| (part as f64 * 100.0 / total as f64).clamp(0.0, 100.0) as f32;
                let busiest = threads
                    .iter()
                    .filter_map(|&(id, t)| last.2.iter().find(|p| p.0 == id).map(|p| t.saturating_sub(p.1)))
                    .max();
                let one_core = busiest.map(|t| (t as f64 * 100.0 / wall).clamp(0.0, 100.0) as f32);
                last.1 = Some((pct(process), pct(busy), one_core));
            }
            last.0 = Some(now);
            last.2 = threads;
        }
        Some(_) => {}
        None => {
            last.0 = Some(now);
            last.2 = threads();
        }
    }
    last.1
}

pub(crate) use sampler::frame;
pub(super) use sampler::{drawn, off_present};

/// Frame times (ms) for the 1% low, 0.1% low, and longest frame. Uses
/// `select_nth_unstable_by` for the mean duration of the slowest fraction.
pub(super) fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([
        tail.iter().sum::<f32>() / one as f32,
        tail[..tenth].iter().sum::<f32>() / tenth as f32,
        tail[0],
    ])
}

#[cfg(test)]
#[test]
fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
    for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
        let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
        let got = frame_lows(times.iter().copied());
        if n < 100 {
            assert_eq!(got, None);
            continue;
        }
        times.sort_by(|a, b| b.total_cmp(a));
        let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
        assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
    }
}

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    use super::super::{CornerOutput, Panel, Place as OverlayPlace, Prepared, Tone, mark_shown, prepare_corner};
    use crate::hostmem::{Place, Pool};
    use super::f9::{self, GRAPH, PerfView, Size};
    use super::{BUSY, DRAWS, Ordering, PRESENTS, TOGGLES, toggles};

    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(250);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The [`TOGGLES`] it was started at: shown again, it starts anew.
        toggles: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
    }

    impl Sampler {
        fn new(toggles: u32, now: Instant) -> Self {
            Self {
                toggles,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
            }
        }

        pub(super) fn switch_session(&mut self, toggles: u32) {
            self.toggles = toggles;
            // Force refresh on the very next present without discarding samples.
            self.refreshed = Some(self.last.checked_sub(REFRESH).unwrap_or(self.last));
        }

        /// Copies into previously used buffers when the worker has returned them.
        fn copy_from(&mut self, from: &Self) {
            self.toggles = from.toggles;
            self.last = from.last;
            self.minute_ms = from.minute_ms;
            self.refreshed = from.refreshed;
            self.times.clone_from(&from.times);
            self.minute.clone_from(&from.minute);
            self.presents.clone_from(&from.presents);
        }
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The latest work and last prepared upload for the current show of F9.
    /// Rasterization, memory queries, and D3D12 allocation all run outside
    /// this lock.
    #[derive(Default)]
    struct Work {
        session: u32,
        output: Option<CornerOutput>,
        pending: Option<Sampler>,
        spare: Option<Sampler>,
        drawn: Option<Prepared>,
        changed: bool,
    }

    static WORK: Mutex<Work> = Mutex::new(Work {
        session: 0,
        output: None,
        pending: None,
        spare: None,
        drawn: None,
        changed: false,
    });
    static WAKE: Condvar = Condvar::new();
    static WORKER: OnceLock<bool> = OnceLock::new();

    pub(in crate::overlay) fn off_present() -> bool {
        WORKER.get().copied().unwrap_or(false)
    }

    fn start_worker() -> bool {
        *WORKER.get_or_init(|| {
            match std::thread::Builder::new().name("larp-perf-overlay".into()).spawn(draw_panels) {
                Ok(_) => true,
                Err(error) => {
                    tracing::warn!(%error, "performance overlay: falling back to drawing on present");
                    false
                }
            }
        })
    }

    pub(in crate::overlay) fn drawn(output: CornerOutput) -> Option<Prepared> {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        if Size::of(work.session) == Size::Off {
            return None;
        }
        if work.output == Some(output) {
            return work.drawn.clone();
        }
        work.output = Some(output);
        let previous = work.drawn.take();
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        drop(previous);
        None
    }

    pub(super) fn clear() {
        let previous = {
            let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *work)
        };
        drop(previous);
    }

    fn stage(sampler: &Sampler) {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        let new_session = work.session != sampler.toggles;
        work.session = sampler.toggles;
        let mut figures = work.pending.take().or_else(|| work.spare.take())
            .unwrap_or_else(|| Sampler::new(sampler.toggles, sampler.last));
        figures.copy_from(sampler);
        work.pending = Some(figures);
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        if new_session {
            mark_shown(OverlayPlace::Corner);
        }
    }

    fn draw_panels() {
        let mut panel = None;
        loop {
            let (session, output, figures) = {
                let work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                let mut work = WAKE.wait_while(work, |work| !work.changed).unwrap_or_else(|e| e.into_inner());
                work.changed = false;
                (work.session, work.output, work.pending.take())
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(figures) = &figures {
                    panel = Some((session, figures.panel()));
                }
                let (made_for, panel) = panel.as_ref()?;
                if *made_for != session {
                    return None;
                }
                prepare_corner(panel, output?)
            }));
            let ready = result.unwrap_or_else(|_| {
                tracing::warn!("performance overlay: drawing panicked");
                None
            });
            let previous = {
                let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(figures) = figures
                    && work.spare.is_none()
                {
                    work.spare = Some(figures);
                }
                // A larger panel can fail to fit at the same output size.
                // Clear the previous upload even when preparation returns None.
                if work.session == session && work.output == output {
                    std::mem::replace(&mut work.drawn, ready)
                } else {
                    ready
                }
            };
            drop(previous);
        }
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        if Size::of(toggles()) == Size::Off {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if Size::of(t) == Size::Off {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler::new(t, now));
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > GRAPH {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        if start_worker() {
            stage(s);
        } else {
            super::super::show_in_corner(s.panel());
        }
    }

    /// The card's real size, asked once ([`crate::host::Host::adapter_memory`]).
    fn card_memory() -> u64 {
        static CARD: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        *CARD.get_or_init(|| crate::host::host().map_or(0, |h| h.adapter_memory()))
    }

    /// A pool's colour, harmonized with the VODKA launcher theme palette.
    fn colour(pool: Pool) -> [u8; 3] {
        match pool {
            Pool::Streamed => [0xf9, 0x73, 0x16],   // Ember orange
            Pool::Textures => [0xfb, 0xbf, 0x24],   // Warm amber
            Pool::Copies => [0x4a, 0xde, 0x80],     // Ready green
            Pool::FedHeap => [0x38, 0xbd, 0xf8],    // Crisp sky
            Pool::Geometry => [0xc0, 0x84, 0xfc],   // Soft violet
            Pool::RayTracing => [0xf8, 0x71, 0x71], // Coral red
            Pool::Bind => [0x2d, 0xd4, 0xbf],       // Teal
            Pool::FrameGen => [0xf4, 0x72, 0xb6],   // Rose
            Pool::Sharpen => [0x86, 0xef, 0xac],    // Mint
            Pool::RayReconstruction => [0x81, 0x8c, 0xf8], // Periwinkle
            Pool::Upload => [0xa3, 0xe6, 0x35],     // Lime
            Pool::ReadBack => [0xd6, 0xb2, 0x8a],   // Sand
            Pool::Diagnostics => [0xa8, 0x9f, 0x96],// Warm stone
            Pool::AliasPool => [0xfd, 0xe0, 0x47],  // Bright gold
        }
    }

    /// The card's memory by the layer's pools, and the free space of the layer's heaps.
    fn pools() -> Vec<(&'static str, u64, [u8; 3])> {
        let a = crate::hostmem::now();
        let free = a.free[Place::Card as usize];
        let pools = a.largest(Place::Card).into_iter().map(|(p, bytes)| (p.name(), bytes, colour(p)));
        pools.chain([("heaps' free space", free, super::panel::colours().free)]).collect()
    }

    impl Sampler {
        fn panel(&self) -> Panel {
            // The title's frames: the last second's rate, large, and its
            // frame time; after the rate, in brackets, what the swap chain
            // was given while frame generation runs.
            let each = crate::dlssfg::generated_each();
            // (Shiraz 3.8: XeSS's own are counted as its library says them too, `dlssfg::xess_showed`, and no
            // longer worked out as the rate times the multiplier.)
            let xess = crate::xefg::status().is_some();
            let shown = match (self.presents.front(), self.presents.back()) {
                (Some(&(t0, c0)), Some(&(t1, c1))) if (each > 0 || xess) && t1 > t0 => {
                    Some((c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64())
                }
                _ => None,
            };
            let (mut n, mut sum) = (0u32, 0.0f32);
            // At high frame rates the graph covers less than one second.
            for &ms in self.minute.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let full = Size::of(self.toggles) == Size::Full;
            let mut view = PerfView {
                full,
                frame_ms: (n > 0).then(|| sum / n as f32),
                shown: shown.map(|rate| rate.round() as u32),
                render: crate::dlss::dispatch_sizes(),
                upscaled: crate::dlss::on(),
                slow: super::frame_lows(self.minute.iter().copied()),
                ..PerfView::default()
            };
            if !full {
                return f9::panel(&view);
            }
            view.last = self.times.iter().copied().collect();
            // The card's last second, from the frame line.
            let known = |v: &std::sync::atomic::AtomicU32| Some(f32::from_bits(v.load(Ordering::Relaxed))).filter(|v| !v.is_nan());
            (view.card_busy, view.draws) = (known(&BUSY), known(&DRAWS));
            // The processors: this process's share of all of them, and the
            // whole PC's (near 100% the PC is the limit, not the card).
            if let Some((own, pc, busiest)) = super::cpu_percent() {
                (view.cpu, view.thread) = (Some([own, pc]), busiest);
            }
            view.ram = Some(crate::host::private_resident());
            // The card's own memory in use against the budget, the target the
            // layer aims to stay under (`crate::cardmem`), then that memory by
            // the layer's pools, and the PC's memory shared with the card.
            if let Some(g) = crate::host::host().and_then(|h| h.video_memory_groups()) {
                view.vram = Some([g[0][1], g[0][0]]);
                view.card_size = Some(card_memory()).filter(|&bytes| bytes > 0);
                view.target = crate::cardmem::figures().map(|f| f.target());
                view.pools = pools();
                view.shared = Some([g[1][1], g[1][0]]);
            }
            // Reflex 2 Frame Warp metrics (only shown in the expanded panel when enabled).
            view.more = crate::framewarp::overlay_stats().map(framewarp_rows).unwrap_or_default();
            // Host pipelines made and loaded so far, and those still to be made.
            let [made, loaded, _, waiting] = crate::pipeline::host_counts();
            (view.pipelines, view.compiling) = (Some((made + loaded) as u64), waiting as u64);
            f9::panel(&view)
        }
    }

    /// Formats 1–3 compact Reflex 2 Frame Warp rows guaranteed to fit in [`COLUMNS`] (30).
    /// A blocked or failed warp says why; only a mouse being learned says calibrating.
    fn framewarp_rows(fw: crate::framewarp::OverlayStats) -> Vec<(&'static str, String, Tone)> {
        use crate::framewarp::WarpState;
        let mut out = Vec::with_capacity(3);
        let blocked = match fw.state {
            WarpState::MissingDll => Some(("no latewarp DLL", Tone::Fixed)),
            WarpState::NgxFailed => Some(("NGX failed", Tone::Fixed)),
            WarpState::BlockedByFg if !fw.with_fg => Some(("off with FG (env)", Tone::Dim)),
            WarpState::BlockedByFg => Some(("FG unsupported", Tone::Fixed)),
            WarpState::FieldRefused => Some(("field refused", Tone::Fixed)),
            WarpState::Stretched => Some(("off: stretched", Tone::Dim)),
            WarpState::CalibratingMouse => Some(("calibrating mouse", Tone::Dim)),
            WarpState::Ready | WarpState::Active => None,
        };
        if let Some((text, tone)) = blocked {
            out.push(("frame warp", text.into(), tone));
            return out;
        }
        if fw.state == WarpState::Ready {
            out.push(("frame warp", "Reflex 2 ready".into(), Tone::Dim));
            return out;
        }
        out.push(("frame warp", "Reflex 2".into(), Tone::Rgb(super::panel::colours().shown)));
        out.push(("input age", format!("{:.1} ms", fw.age_ms), Tone::Value));
        let gpu_ms = fw.gpu_us as f64 / 1000.0;
        out.push(("warp gpu", format!("{gpu_ms:.2} ms  {:.1} deg", fw.warp_deg), Tone::Value));
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::framewarp::{OverlayStats, WarpState};

        /// F9's two sizes with the figures of a GTX 1650 in the city, as files in the folder `SHIRAZ_PICTURES`. (The runner has no such card.)
        #[test]
        #[ignore = "makes pictures to look at"]
        fn pictures_of_f9() {
            let folder = std::path::PathBuf::from(std::env::var_os("SHIRAZ_PICTURES").expect("SHIRAZ_PICTURES"));
            std::fs::create_dir_all(&folder).unwrap();
            for (full, name) in [(false, "f9-short"), (true, "f9-full")] {
                let mut view = PerfView { full, ..f9::city() };
                view.pools = [(Pool::Textures, 1500u64), (Pool::Geometry, 940), (Pool::AliasPool, 789), (Pool::FedHeap, 210), (Pool::FrameGen, 40)]
                    .map(|(pool, mb)| (pool.name(), mb << 20, colour(pool)))
                    .into();
                let picture = super::super::super::raster(&f9::panel(&view), super::super::super::Look::corner(1.0));
                std::fs::write(folder.join(format!("{name}.ppm")), super::super::super::ppm(&picture)).unwrap();
            }
        }

        #[test]
        fn headline_uses_a_second_even_when_the_graph_holds_less() {
            let mut s = Sampler::new(Size::Simple as u32, Instant::now());
            // A 100 ms outlier immediately before the window must stay out.
            s.minute.push_back(100.0);
            s.minute.extend([10.0; 40]);
            s.minute.extend([5.0; 120]);
            s.times.extend([5.0; GRAPH]);
            let panel = s.panel();
            let head = &panel.rows[0].spans;
            assert_eq!(head[0].text, "160");
            assert_eq!(head.last().unwrap().text, "6.2 ms");

            // At startup only the available intervals contribute.
            s.minute = VecDeque::from([20.0, 30.0]);
            s.times.clone_from(&s.minute);
            let panel = s.panel();
            assert_eq!(panel.rows[0].spans[0].text, "40");
        }

        #[test]
        fn framewarp_overlay_rows_fit_columns() {
            let base = OverlayStats {
                state: WarpState::Ready,
                with_fg: true,
                gpu_us: 0,
                age_ms: 0.0,
                warp_deg: 0.0,
            };
            let mut cases = vec![
                OverlayStats { state: WarpState::Active, gpu_us: 120, age_ms: 21.6, warp_deg: 1.4, ..base },
                OverlayStats { state: WarpState::Active, gpu_us: 99_999, age_ms: 100.0, warp_deg: 15.0, ..base },
                OverlayStats { state: WarpState::Ready, gpu_us: 120, age_ms: 21.6, warp_deg: 1.4, ..base },
                OverlayStats { with_fg: false, state: WarpState::BlockedByFg, ..base },
            ];
            cases.extend((0..8).map(|v| OverlayStats { state: WarpState::from_u8(v), ..base }));
            for stats in cases {
                let rows = framewarp_rows(stats);
                assert!(!rows.is_empty());
                for (label, value, _) in &rows {
                    assert!(
                        label.len() + 1 + value.len() <= f9::COLUMNS as usize,
                        "row too wide: '{label}' + '{value}'"
                    );
                }
                // Only an uncalibrated mouse may claim calibration.
                let calibrating = rows.iter().any(|(_, value, _)| value.contains("calibrating"));
                assert_eq!(calibrating, stats.state == WarpState::CalibratingMouse, "{:?}", stats.state);
                // Warp metrics only while actively warping; Ready always shows Ready.
                assert_eq!(rows.len() > 1, stats.state == WarpState::Active, "{:?}", stats.state);
                if stats.state == WarpState::Ready {
                    assert_eq!(rows[0].1, "Reflex 2 ready");
                }
            }
        }
    }
}
