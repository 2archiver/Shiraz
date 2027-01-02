//! Fewer of the game's workers awake at once, on a processor with few threads, where that makes frames shorter (`SHIRAZ_WORKERS`).
//!
//! The game cuts a frame's work into thousands of small jobs for two groups of workers, eight and five, made for the console's processor. On a PC with
//! twelve threads or fewer they share it with the threads that record the picture and with the card's driver, and take turns with them. With a few less
//! awake those keep a processor to themselves. The jobs stay the same.
//!
//! The game wakes workers in one function, which is told how many of a group it wants awake. Ours stands before it and lowers that number.
//!
//! **No job may wait for good.** A job can wait for another one, and the worker that has it counts as awake meanwhile. With as many such workers as are
//! allowed, nobody is left for the job they wait for. Nothing tells such a worker from a busy one. So as soon as jobs are there, a thread of ours looks
//! every millisecond how far the queues are, and wakes all workers of both groups if none was taken for [`STILL`], or if one queue stands for [`LONGEST`]
//! while others go on. A woken worker sleeps only after it found every queue empty, so then it is as the game has it.
//!
//! What it is worth depends on the PC, and where the card is what a frame waits for it may be worth nothing. So it is measured while the game is played
//! ([`super::trial`]), once, and stays only if frames got shorter by it. `SHIRAZ_WORKERS=0`: never; `7+2`: always, and so many.
//!
//! That fewer are better, and the numbers, are from the Snap contributors; that the limit has to give way, and when, from LarpCity (`job_cap.rs`, both
//! GPL-3.0-or-later). The one place for both groups, the measuring and the code are Shiraz's.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*, fence};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::Thread;
use std::time::{Duration, Instant};

use crate::fixes::place;
use crate::trial::{LOOKS, Trial, Verdict};

const SWITCH: &str = "SHIRAZ_WORKERS";
/// Which attempt this is: another number once something changed that makes the last measurement worth nothing.
const TAKE: &str = "1";
/// The other way, for [`Trial`]: as the game has it is nought.
const FEWER: u32 = 1;
const CHOICES: &[u32] = &[FEWER];

/// `wake(group, awake)`: push r14; push rsi; push rdi; push rbp; push rbx; sub rsp, 20h.
const WAKE: usize = 0x04DA_4240;
const WAKE_ENTRY: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20];
/// The two groups, one behind the other. Each takes jobs from the other when it has none itself.
const GROUPS: usize = 0x071B_FD00;
const APART: usize = 0x40;
/// In one: its first queue, how many workers it has, the number of its last queue, and nought once the game ends.
const QUEUES: usize = 0x08;
const COUNT: usize = 0x14;
const LAST: usize = 0x18;
const RUNS: usize = 0x20;
/// A queue begins with how many jobs were ever put in and how many were taken. Both start over at 2^32.
const QUEUE: usize = 0x6008;
/// More than a group has of either: what says more is something else.
const MOST: u32 = 64;
const QUEUES_MOST: usize = 8;

const LOOK: Duration = Duration::from_millis(1);
const STILL: Duration = Duration::from_millis(3);
const LONGEST: Duration = Duration::from_millis(40);

type Wake = unsafe extern "system" fn(usize, i32);
static WAKES: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);

/// The limits; not there: nothing of this.
static LIMITS: OnceLock<[u32; 2]> = OnceLock::new();
static WATCHER: OnceLock<Thread> = OnceLock::new();
/// The limits hold in this frame.
static NOW: AtomicBool = AtomicBool::new(false);
/// Jobs came since the watcher looked last.
static CAME: AtomicBool = AtomicBool::new(false);
/// How often all were woken.
static GAVE_WAY: AtomicU64 = AtomicU64::new(0);

static MARK: OnceLock<PathBuf> = OnceLock::new();
static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);
static MEASURES: AtomicBool = AtomicBool::new(false);

/// For a processor with so many threads; none where there is room for all.
fn few(threads: usize) -> Option<[u32; 2]> {
    match threads {
        1..=8 => Some([4, 2]),
        9..=12 => Some([7, 2]),
        _ => None,
    }
}

/// As written in the switch.
fn numbers(text: &str) -> Option<[u32; 2]> {
    let (first, second) = text.trim().split_once('+')?;
    let one = |n: &str| n.trim().parse().ok().filter(|n| (1..=MOST).contains(n));
    Some([one(first)?, one(second)?])
}

/// What an earlier run found out: whether fewer were the faster way.
fn found(mark: &str) -> Option<bool> {
    let mut words = mark.split_whitespace();
    match (words.next(), words.next()) {
        (Some("fewer"), Some(TAKE)) => Some(true),
        (Some("all"), Some(TAKE)) => Some(false),
        _ => None,
    }
}

/// Before [`install`]. `folder`: where a file of ours can be, one for each `renderer`.
pub(crate) fn begins(folder: Option<&Path>, renderer: &str) {
    let told = std::env::var(SWITCH).ok().as_deref().and_then(numbers);
    if !crate::careful::new(SWITCH) {
        return;
    }
    if let Some(folder) = folder {
        let _ = MARK.set(folder.join(format!("workers-{renderer}.txt")));
    }
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let said = MARK.get().and_then(|mark| std::fs::read_to_string(mark).ok()).unwrap_or_default();
    let (limits, before) = (told.or_else(|| few(threads)), found(&said));
    let Some(limits) = limits else { return };
    let why = match before {
        _ if told.is_some() => format!("{SWITCH} says so"),
        // (A run in Benchmark mode is to be like the next one.)
        None if crate::careful::benchmark() => return,
        None => "to be measured in play, and kept only if frames get shorter".to_owned(),
        Some(true) => format!("measured on this PC before: {}", said.trim()),
        Some(false) => return tracing::info!("the game's workers: as many as it likes; measured on this PC before: {}", said.trim()),
    };
    tracing::info!("the game's workers: at most {} of 8 and {} of 5 awake on a processor with {threads} threads ({why})", limits[0], limits[1]);
    let _ = LIMITS.set(limits);
    if told.is_some() || before == Some(true) {
        NOW.store(true, Relaxed);
    } else {
        *TRIAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(Trial::new(CHOICES, 0, true));
    }
}

/// A frame ended.
pub fn frame(at: Instant, paused: bool) {
    let mut all = TRIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(trial) = all.as_mut() else { return };
    // (Two things measured at a time say nothing of either.)
    let other = (crate::beside::measures() || crate::shapes::is_measured() || crate::early::is_measured()) && !trial.going;
    let verdict = trial.frame(at, paused || other);
    NOW.store(trial.may(paused) == FEWER, Relaxed);
    MEASURES.store(trial.going, Relaxed);
    if let Some(verdict) = verdict {
        tells(&verdict);
        *all = None;
    }
}

fn tells(v: &Verdict) {
    let fewer = v.kept == FEWER;
    let said = format!("fewer awake took {} of a frame's time against all, a frame {:.1} ms", v.worth[0].per_cent(), v.frame);
    if let Some(mark) = MARK.get() {
        let _ = std::fs::write(mark, format!("{} {TAKE} {said}", if fewer { "fewer" } else { "all" }));
    }
    tracing::info!(
        "the game's workers: measured in play, {LOOKS} times each: {said}; kept: {} (jobs waited too long {} times, and all were woken)",
        if fewer { "fewer" } else { "as many as it likes" },
        GAVE_WAY.load(Relaxed)
    );
}

/// Whether it is being measured now.
pub(crate) fn is_measured() -> bool {
    MEASURES.load(Relaxed)
}

/// How many jobs were put into a queue, and how many were taken.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Queue {
    put: u32,
    taken: u32,
}

type Queues = [Queue; 2 * QUEUES_MOST];

/// The queues of both groups at `groups`; those that are not there are empty. None where it is not as it should be.
///
/// # Safety
/// The game's two groups are there (all noughts until it makes them).
unsafe fn queues(groups: usize) -> Option<Queues> {
    // SAFETY: by contract; other threads change some of it, so each is read as it is.
    let number = |at: usize| unsafe { (at as *const u32).read_volatile() };
    let mut all = Queues::default();
    for (group, its) in all.chunks_exact_mut(QUEUES_MOST).enumerate() {
        let at = groups + group * APART;
        // SAFETY: as above.
        let (first, last) = unsafe { (((at + QUEUES) as *const usize).read_volatile(), number(at + LAST) as i32) };
        if first == 0 || last < 0 {
            continue;
        }
        if first & 3 != 0 {
            return None;
        }
        for (i, queue) in its.get_mut(..=last as usize)?.iter_mut().enumerate() {
            let at = first + i * QUEUE;
            // (Taken first: one taken in between seems to wait, and none that waits is overlooked.)
            let taken = number(at + 4);
            *queue = Queue { taken, put: number(at) };
        }
    }
    Some(all)
}

/// What the watcher knows of jobs that wait.
struct Held {
    /// What was taken, and since when that is so.
    taken: [u32; 2 * QUEUES_MOST],
    moved: Instant,
    /// For each queue a job that waited, by its number, and since when it is known to.
    waits: [(u32, Instant); 2 * QUEUES_MOST],
}

impl Held {
    fn new(queues: &Queues, now: Instant) -> Held {
        Held { taken: queues.map(|q| q.taken), moved: now, waits: queues.map(|q| (q.put, now)) }
    }

    fn too_long(&mut self, queues: &Queues, now: Instant) -> bool {
        let taken = queues.map(|q| q.taken);
        if taken != self.taken {
            (self.taken, self.moved) = (taken, now);
        }
        let mut long = now.duration_since(self.moved) >= STILL;
        for (queue, waits) in queues.iter().zip(&mut self.waits) {
            // (By their difference, for the numbers start over.)
            if queue.taken.wrapping_sub(waits.0) as i32 >= 0 {
                *waits = (queue.put, now);
            }
            long |= now.duration_since(waits.1) >= LONGEST;
        }
        long
    }
}

/// A look at the queues. Whether all workers have to be woken; nothing is held once no job waits.
fn looks(held: &mut Option<Held>, queues: &Queues, now: Instant) -> bool {
    if queues.iter().all(|q| q.put == q.taken) {
        *held = None;
        return false;
    }
    let long = held.get_or_insert_with(|| Held::new(queues, now)).too_long(queues, now);
    if long {
        *held = Some(Held::new(queues, now));
    }
    long
}

/// The number for the group at `group` in place of `asked`, if the two are at `groups` and may have `limits`.
fn given(groups: usize, limits: &[u32; 2], group: usize, count: u32, asked: i32) -> Option<i32> {
    let which = match group.wrapping_sub(groups) {
        0 => 0,
        APART => 1,
        _ => return None,
    };
    (asked > 0 && count <= MOST && count > limits[which]).then(|| asked.min(limits[which] as i32))
}

fn the_games() -> Wake {
    // SAFETY: the function as it was, kept before ours was called.
    unsafe { std::mem::transmute::<usize, Wake>(WAKES.load(Acquire)) }
}

/// In place of the game's function.
unsafe extern "system" fn wake(group: usize, asked: i32) {
    let mut awake = asked;
    if NOW.load(Relaxed)
        && let (Some(limits), Some(watcher)) = (LIMITS.get(), WATCHER.get())
        // SAFETY: the game hands over a group of its own.
        && let Some(less) = given(BASE.load(Relaxed) + GROUPS, limits, group, unsafe { ((group + COUNT) as *const u32).read_volatile() }, asked)
    {
        awake = less;
        // (This thread put a job in and then asks; the watcher takes the word away and then looks at the queues. So one of them sees the other.)
        fence(SeqCst);
        if !CAME.load(Relaxed) && !CAME.swap(true, SeqCst) {
            watcher.unpark();
        }
    }
    // SAFETY: as the game called it, with no larger number.
    unsafe { the_games()(group, awake) }
}

/// Looks after the jobs; asleep while none waits.
fn watches() {
    // (Workers that wait in a loop can have every processor. A look is a few reads.)
    first();
    let groups = BASE.load(Acquire) + GROUPS;
    let mut held = None;
    loop {
        if !CAME.swap(false, SeqCst) && held.is_none() {
            std::thread::park();
            continue;
        }
        // SAFETY: the game's own two groups, which it has made: it asked for one of them.
        let all = unsafe { queues(groups) };
        // (Queues that are not as they were: no limit then.)
        let unknown = all.is_none();
        if unknown {
            NOW.store(false, Relaxed);
            *TRIAL.lock().unwrap_or_else(PoisonError::into_inner) = None;
            held = None;
        }
        if unknown || all.is_some_and(|all| looks(&mut held, &all, Instant::now())) {
            GAVE_WAY.fetch_add(1, Relaxed);
            for group in [groups, groups + APART] {
                // SAFETY: as above; a group that ends, or was never made, is left alone.
                let [runs, count] = [RUNS, COUNT].map(|at| unsafe { ((group + at) as *const u32).read_volatile() });
                if runs != 0 && count <= MOST {
                    // SAFETY: any thread may call it, and so many workers there are.
                    unsafe { the_games()(group, count as i32) };
                }
            }
        }
        std::thread::sleep(LOOK);
    }
}

fn first() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, level: i32) -> i32;
    }
    const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
    // SAFETY: the calling thread's own.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
}

/// Where the program of [`crate::BUILD`] is mapped at `base` and nothing of it runs yet.
pub(crate) fn install(blake3_hex: &str, base: usize) {
    if LIMITS.get().is_none() || blake3_hex != crate::BUILD {
        return;
    }
    BASE.store(base, Release);
    // SAFETY: by contract; the bytes are compared, and ours goes on to the function with what it was given.
    let placed = unsafe { place::detour(base + WAKE, &WAKE_ENTRY, &[], wake as *const () as usize, &WAKES) }.map_err(|e| e.to_string());
    let watched = placed.and_then(|()| std::thread::Builder::new().name("shiraz workers".into()).spawn(watches).map_err(|e| e.to_string()));
    match watched {
        // (Until this is there ours hands on every number as it is.)
        Ok(watcher) => drop(WATCHER.set(watcher.thread().clone())),
        Err(e) => {
            *TRIAL.lock().unwrap_or_else(PoisonError::into_inner) = None;
            tracing::warn!("the game's workers: as many awake as it likes: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn waiting(jobs: &[(usize, u32, u32)]) -> Queues {
        let mut all = Queues::default();
        jobs.iter().for_each(|&(at, put, taken)| all[at] = Queue { put, taken });
        all
    }

    #[test]
    fn what_is_asked_for() {
        assert_eq!([few(8), few(12), few(16), few(0)], [Some([4, 2]), Some([7, 2]), None, None]);
        assert_eq!([numbers("7+2"), numbers(" 6 + 3 "), numbers("1"), numbers("0+2"), numbers("99+2")], [Some([7, 2]), Some([6, 3]), None, None, None]);
        assert_eq!([found("fewer 1 took"), found("all 1"), found("fewer 0"), found("")], [Some(true), Some(false), None, None]);
    }

    #[test]
    fn a_group_gets_no_more_than_its_limit_and_others_what_they_ask_for() {
        let asks = |group, count, asked| given(0x1000, &[7, 2], group, count, asked);
        assert_eq!([asks(0x1000, 8, 8), asks(0x1000, 8, 3), asks(0x1040, 5, 5)], [Some(7), Some(3), Some(2)]);
        // Nobody wanted, as few as the limit anyway, no count of workers, another group.
        assert_eq!([asks(0x1000, 8, 0), asks(0x1000, 7, 8), asks(0x1000, 5000, 8), asks(0x1080, 8, 8), asks(0xFC0, 8, 8)], [None; 5]);
    }

    #[test]
    fn jobs_that_nobody_takes_wake_all() {
        let (mut held, start) = (None, Instant::now());
        let stuck = waiting(&[(2, 5, 4)]);
        let woken: Vec<_> = (0..8u32).filter(|&ms| looks(&mut held, &stuck, start + ms * MS)).collect();
        assert_eq!(woken, [3, 6]);
        assert!(!looks(&mut held, &waiting(&[(2, 5, 5)]), start + 9 * MS) && held.is_none());
    }

    #[test]
    fn a_queue_passed_over_for_too_long_wakes_all_and_a_busy_one_does_not() {
        let start = Instant::now();
        let woken = |queues: &dyn Fn(u32) -> Queues| -> Vec<u32> {
            let mut held = None;
            (0..100u32).filter(|&ms| looks(&mut held, &queues(ms), start + ms * MS)).collect()
        };
        // Ten always wait, but they are taken in their turn (the numbers start over on the way).
        let from = u32::MAX - 20;
        assert!(woken(&|ms| waiting(&[(6, from.wrapping_add(ms + 10), from.wrapping_add(ms))])).is_empty());
        // The same, with one in another queue that nobody comes to.
        assert_eq!(woken(&|ms| waiting(&[(6, ms + 10, ms), (9, 1, 0)])), [40, 80]);
    }

    #[test]
    fn the_queues_are_read_where_the_game_has_them() {
        let mut rings = vec![0u32; 3 * QUEUE / 4];
        for (i, (put, taken)) in [(7, 7), (9, 4), (1, 1)].into_iter().enumerate() {
            rings[i * QUEUE / 4] = put;
            rings[i * QUEUE / 4 + 1] = taken;
        }
        let mut groups = [0usize; 2 * APART / 8];
        groups[QUEUES / 8] = rings.as_ptr() as usize;
        groups[LAST / 8] = 2;
        // (The second group was not made yet.)
        // SAFETY: what is read is all in the two above.
        let read = |groups: &[usize; 16]| unsafe { queues(groups.as_ptr() as usize) };
        assert_eq!(read(&groups), Some(waiting(&[(0, 7, 7), (1, 9, 4), (2, 1, 1)])));
        groups[LAST / 8] = QUEUES_MOST;
        assert_eq!(read(&groups), None, "more than there can be");
    }
}
