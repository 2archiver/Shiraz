//! The title's streaming thread gets a processor when a pass of it is late (`super::tables::StreamPass`, `SHIRAZ_LATE_PASS`).
//!
//! One thread of the title takes in everything that was read from the disk: it places it, makes its textures and frees what is no longer wanted. Once in
//! each pass over that work it also looks at which textures should be sharper, and asks the disk for their levels. So a road that should be sharp waits
//! for the end of the pass before anything at all is read for it. The title runs that thread below normal, under a dozen threads that go first. A console
//! has a free core for it all the same. A PC with six cores has none during a drive, and the pass takes a second or more: the road stays blurry with
//! nothing on its way from the disk.
//!
//! A thread of ours looks at a pass that has taken [`LATE`]. If the streaming thread ran for less than [`STARVED`] percent of the time, it goes on at
//! the level of those threads for [`BURST`], then at its own for [`REST`], and so on until the pass ends; a pass that is long because there is much to
//! do is left alone. Where the card holds the frames back, as a small one does, the processors have the time for it. The log has a line each minute with
//! how long the passes took.
//!
//! On by default; `SHIRAZ_LATE_PASS=0` (or `off`) leaves the title's levels. The find, the place, and that short bursts for a starved thread do it better
//! than the whole pass (there 2.9 fps more and roads that stay sharp, on six cores and a much faster card) are from qfv (`title_hooks/stream_late.rs`,
//! 0.4.0 to e27bf155, GPL-3.0-or-later; docs/CREDITS.md). The code here is Shiraz's own.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::time::Duration;

/// How long a pass may take before it is late, in microseconds, and how long the thread goes on raised, and then not.
const LATE: u64 = 80_000;
const BURST: u64 = 12_000;
const REST: u64 = 24_000;
/// A thread that ran for this many percent of the time has its processor.
const STARVED: u64 = 30;
/// Between two looks at the pass under way, and while the thread is raised.
const LOOK: u64 = 8_000;
const STEP: u64 = 2_000;
/// `THREAD_PRIORITY_HIGHEST`, the level of the title's own job threads.
const RAISED: i32 = 2;

static PASS: AtomicUsize = AtomicUsize::new(0);
/// When the pass under way began (0: none yet).
static BEGAN: AtomicU64 = AtomicU64::new(0);

/// A thread, as Windows has it.
trait Level {
    fn get(&self) -> Option<i32>;
    fn set(&self, level: i32) -> bool;
    /// How long it has run, and a clock of the same unit.
    fn ran(&self) -> [u64; 2];
}

/// The watching side, the only one that sets the thread's level: at the end of a pass the title's thread makes no call for it.
struct Watch<T: Level> {
    thread: T,
    /// The pass it knows, by its beginning.
    seen: u64,
    /// Since when it is raised, and the title's own level for it.
    up: Option<(u64, i32)>,
    /// What it had run when the stretch at its own level began.
    from: [u64; 2],
    /// No burst before this.
    rested: u64,
    bursts: u32,
}

impl<T: Level> Watch<T> {
    fn new(thread: T) -> Self {
        let from = thread.ran();
        Self { thread, seen: 0, up: None, from, rested: 0, bursts: 0 }
    }

    /// Whether it had less of a processor since the last look back than it needs.
    fn starved(&self) -> bool {
        let is = self.thread.ran();
        let [ran, gone] = [0, 1].map(|n| is[n].saturating_sub(self.from[n]));
        ran.saturating_mul(100) < gone.saturating_mul(STARVED)
    }

    /// Looks at the pass that `began`, raises the thread or puts it back if it is time, and says how long until the next look.
    fn look(&mut self, began: u64, now: u64) -> u64 {
        let ended = began != self.seen;
        self.seen = began;
        if let Some((since, own)) = self.up {
            let left = BURST.saturating_sub(now.saturating_sub(since));
            if !ended && left > 0 {
                return left.min(STEP);
            }
            // (The title may have set another meanwhile: that stays.)
            if self.thread.get() == Some(RAISED) {
                self.thread.set(own);
            }
            (self.up, self.rested, self.from) = (None, now + REST, self.thread.ran());
            return LOOK;
        }
        if ended {
            self.from = self.thread.ran();
        }
        if began == 0 || now < (began + LATE).max(self.rested) {
            return LOOK;
        }
        if !self.starved() {
            (self.rested, self.from) = (now + REST, self.thread.ran());
            return LOOK;
        }
        match self.thread.get() {
            Some(own) if own < RAISED && self.thread.set(RAISED) => {
                self.up = Some((now, own));
                self.bursts += 1;
                STEP
            }
            _ => LOOK,
        }
    }
}

/// The passes since the last line.
struct Passes {
    count: AtomicU32,
    late: AtomicU32,
    sum: AtomicU64,
    /// The sum of the squares (ms²): what is wanted at any moment waits half of this over the time for the end of a pass.
    square: AtomicU64,
    most: AtomicU64,
}

static PASSES: Passes = Passes::new();

impl Passes {
    const fn new() -> Self {
        Self { count: AtomicU32::new(0), late: AtomicU32::new(0), sum: AtomicU64::new(0), square: AtomicU64::new(0), most: AtomicU64::new(0) }
    }

    fn add(&self, took: u64) {
        self.count.fetch_add(1, Relaxed);
        self.late.fetch_add(u32::from(took >= LATE), Relaxed);
        self.sum.fetch_add(took, Relaxed);
        self.square.fetch_add((took / 100) * (took / 100) / 100, Relaxed);
        self.most.fetch_max(took, Relaxed);
    }

    /// The figures, which then start again.
    fn take(&self, bursts: u32) -> Option<String> {
        let [count, late] = [&self.count, &self.late].map(|n| n.swap(0, Relaxed));
        let [sum, square, most] = [&self.sum, &self.square, &self.most].map(|n| n.swap(0, Relaxed) as f64);
        (count > 0 && sum > 0.0).then(|| {
            format!(
                "streaming passes: {count}, {:.1} ms each, the longest {:.0} ms; {late} late, helped {bursts} times; a texture waited {:.0} ms on average to be asked for",
                sum / 1e3 / f64::from(count),
                most / 1e3,
                square / (sum / 1e3) / 2.0
            )
        })
    }
}

/// Never 0, which is "no pass".
fn now() -> u64 {
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64 + 1
}

/// In place of the streaming thread's call: the title's function, and the end of the pass.
extern "system" fn pass() {
    // SAFETY: the title's own function, called as it was called here.
    unsafe { std::mem::transmute::<usize, extern "system" fn()>(PASS.load(Relaxed))() };
    let is = now();
    let began = BEGAN.swap(is, SeqCst);
    if began != 0 {
        PASSES.add(is.saturating_sub(began));
    }
    static WATCHED: std::sync::Once = std::sync::Once::new();
    WATCHED.call_once(|| {
        let Some(thread) = os::Thread::this() else { return };
        if let Err(e) = std::thread::Builder::new().name("shiraz late pass".into()).spawn(move || watch(thread)) {
            tracing::warn!("late pass: nobody looks at the streaming thread: {e}");
        }
    });
}

fn watch(thread: os::Thread) {
    os::goes_first();
    let (mut watch, mut said) = (Watch::new(thread), now());
    loop {
        let is = now();
        let rest = watch.look(BEGAN.load(SeqCst), is);
        if is.saturating_sub(said) >= 60_000_000 {
            said = is;
            if let Some(line) = PASSES.take(std::mem::take(&mut watch.bursts)) {
                tracing::info!("{line}");
            }
        }
        std::thread::sleep(Duration::from_micros(rest));
    }
}

/// Hooks the call in the image at `base` if there is a table for its build and the switch has not turned it off. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_LATE_PASS") {
        tracing::info!("late pass: the streaming thread keeps the title's level (SHIRAZ_LATE_PASS=0)");
        return;
    }
    let Some(table) = super::tables::hooks(blake3_hex).and_then(|h| h.stream_pass) else {
        return;
    };
    PASS.store(base + table.target, Relaxed);
    // SAFETY: the table is for this exact image (its hash), mapped at `base`, whose code is not running yet; a direct call, compared first, of a function that
    // takes and gives nothing, which the hook calls.
    match unsafe { super::place::call_site(base + table.rva, &table.bytes(), pass as *const () as usize) } {
        Ok(()) => tracing::info!("hook: a late pass of the streaming thread gets a processor (SHIRAZ_LATE_PASS)"),
        Err(e) => tracing::warn!("late pass: {e}"),
    }
}

mod os {
    use std::ffi::c_void;

    // (winnt.h, processthreadsapi.h)
    const THREAD_QUERY_INFORMATION: u32 = 0x40;
    const THREAD_SET_INFORMATION: u32 = 0x20;
    const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
        fn GetThreadPriority(thread: *mut c_void) -> i32;
        fn OpenThread(access: u32, inherit: i32, id: u32) -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, level: i32) -> i32;
        fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
    }

    /// A handle of a thread that lives as long as the title; never closed.
    pub struct Thread(usize);

    impl Thread {
        /// The calling thread.
        pub fn this() -> Option<Self> {
            // SAFETY: opens the calling thread by its number.
            let thread = unsafe { OpenThread(THREAD_QUERY_INFORMATION | THREAD_SET_INFORMATION, 0, GetCurrentThreadId()) };
            (!thread.is_null()).then_some(Self(thread as usize))
        }
    }

    impl super::Level for Thread {
        fn get(&self) -> Option<i32> {
            // SAFETY: an open handle of a thread.
            let level = unsafe { GetThreadPriority(self.0 as _) };
            // (`THREAD_PRIORITY_ERROR_RETURN`.)
            (level != i32::MAX).then_some(level)
        }

        fn set(&self, level: i32) -> bool {
            // SAFETY: as above.
            unsafe { SetThreadPriority(self.0 as _, level) != 0 }
        }

        fn ran(&self) -> [u64; 2] {
            let mut cycles = 0;
            // SAFETY: as above, with room for the answer. (Without one it counts as starved: the title's threads go first then as well.)
            unsafe {
                QueryThreadCycleTime(self.0 as _, &mut cycles);
                [cycles, core::arch::x86_64::_rdtsc()]
            }
        }
    }

    /// The watching thread sleeps nearly always, and has to run when no processor is free.
    pub fn goes_first() {
        // SAFETY: the pseudo handle of the calling thread.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A level that is only a number, and a thread that runs `share` percent of the time.
    struct Fake {
        level: Cell<i32>,
        ran: Cell<[u64; 2]>,
    }

    impl Fake {
        fn runs(&self, share: u64, time: u64) {
            let [ran, clock] = self.ran.get();
            self.ran.set([ran + time * share / 100, clock + time]);
        }
    }

    impl Level for Fake {
        fn get(&self) -> Option<i32> {
            Some(self.level.get())
        }
        fn set(&self, level: i32) -> bool {
            self.level.set(level);
            true
        }
        fn ran(&self) -> [u64; 2] {
            self.ran.get()
        }
    }

    fn watch_at(level: i32) -> Watch<Fake> {
        Watch::new(Fake { level: Cell::new(level), ran: Cell::new([0, 0]) })
    }

    /// Goes on for `until`, a millisecond at a time, with a thread that runs `share` percent at its own level; the milliseconds it was raised.
    fn goes_on(w: &mut Watch<Fake>, began: u64, from: u64, until: u64, share: u64) -> u64 {
        let mut raised = 0;
        for now in (from..until).step_by(1_000) {
            let up = w.thread.level.get() == RAISED;
            w.thread.runs(if up { 95 } else { share }, 1_000);
            w.look(began, now);
            raised += u64::from(up);
        }
        raised
    }

    #[test]
    fn a_late_and_starved_pass_gets_short_bursts_until_it_ends() {
        let mut w = watch_at(-1);
        assert_eq!(goes_on(&mut w, 0, 0, 500_000, 5), 0, "no pass yet");
        assert_eq!(goes_on(&mut w, 500_000, 500_000, 579_000, 5), 0, "not late yet");
        let raised = goes_on(&mut w, 500_000, 579_000, 900_000, 5);
        assert!((90..=120).contains(&raised), "a third of the time: {raised} of 321 ms");
        // The pass ends in the middle of a burst: the title's level is back at the next look.
        let mut now = 900_000;
        while w.thread.level.get() != RAISED {
            goes_on(&mut w, 500_000, now, now + 1_000, 5);
            now += 1_000;
        }
        w.look(2_000_000, 2_000_000);
        assert_eq!(w.thread.level.get(), -1);
    }

    #[test]
    fn a_pass_that_is_long_because_there_is_much_to_do_is_left_alone() {
        let mut w = watch_at(-1);
        assert_eq!(goes_on(&mut w, 1, 0, 2_000_000, 60), 0);
        let mut w = watch_at(RAISED);
        goes_on(&mut w, 1, 0, 2_000_000, 5);
        assert_eq!((w.bursts, w.thread.level.get()), (0, RAISED), "a thread that goes first already");
    }

    #[test]
    fn a_level_the_title_sets_meanwhile_stays() {
        let mut w = watch_at(-1);
        goes_on(&mut w, 1, 0, 82_000, 5);
        assert_eq!(w.thread.level.get(), RAISED);
        w.thread.level.set(1);
        w.look(100_000, 100_000);
        assert_eq!(w.thread.level.get(), 1);
    }

    #[test]
    fn the_line_is_of_the_passes_since_the_last_one() {
        let p = Passes::new();
        assert_eq!(p.take(0), None);
        (0..9).for_each(|_| p.add(10_000));
        p.add(910_000);
        let line = p.take(7).expect("a line");
        assert!(line.contains(": 10, 100.0 ms each, the longest 910 ms; 1 late, helped 7 times") && line.contains("waited 41"), "{line}");
        assert_eq!(p.take(0), None);
    }

    #[test]
    fn the_call_is_the_one_the_find_names() {
        let t = super::super::tables::hooks(super::super::BUILD).and_then(|h| h.stream_pass).expect("the build's entry");
        assert_eq!(t.bytes(), [0xE8, 0xAC, 0xF8, 0xC1, 0xFD]);
    }
}
