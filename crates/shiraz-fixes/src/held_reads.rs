//! Reads of the game's files that Windows does not answer (`SHIRAZ_HELD_READS`), for both renderers: they are named in the log, asked for once more,
//! and the player is told what the game waits for.
//!
//! A start of the Native renderer stood at the first black picture for a minute (12-30, a GTX 1650 laptop, the game on a hard disk): 28 reads waited, no
//! reading thread took one, and the game's own threads waited with them. Then all of it went on at once, a moment before the player gave up and pressed
//! Stop. A minute is what Windows gives a drive before it is reset. So most likely the drive did not answer; but the log had no word of it, and said
//! only that reads wait. It could as well have been a lock of ours.
//!
//! So each thread that reads says what it does and since when ([`reading`], [`step`]). One thread looks at them every second. A read that has been with
//! Windows for [`TOLD`] is named, with its file and place, and Windows is asked to give it up ([`AGAIN`]): the thread then asks for it anew. If the
//! drive is what stands still that changes nothing, as nothing can but the drive. If reads wait and none of them is with Windows, it is our own doing:
//! the log then says at what each thread stands, and all of them are woken.

use std::cell::OnceCell;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// So long without an answer is told.
const TOLD: Duration = Duration::from_secs(5);
/// So long, and the player is told. (A hard disk that slept needs up to ten seconds to turn again.)
const SHOWN: Duration = Duration::from_secs(10);
/// When Windows is asked to give a read up, that it is asked for anew. A drive that only begins to turn is through before that.
const AGAIN: [Duration; 2] = [Duration::from_secs(12), Duration::from_secs(30)];
const EVERY: Duration = Duration::from_secs(1);
/// So many are named in a line.
const NAMED: usize = 6;

/// What a thread does now.
#[derive(Clone, Copy)]
enum What {
    /// It waits for Windows: the file's name (alive for as long as this stands in the slot), the byte, how many.
    Read(*const str, u64, usize),
    Step(&'static str),
}

#[derive(Clone, Copy)]
struct Now {
    what: What,
    since: Instant,
    /// How often it was asked for anew.
    again: usize,
}

/// A thread that reads.
struct Slot {
    thread: u32,
    now: Mutex<Option<Now>>,
}

// SAFETY: the pointer in it is only looked at while the slot is locked, and what it points to outlives its stay there ([`Held`]).
unsafe impl Send for Slot {}
// SAFETY: as above.
unsafe impl Sync for Slot {}

static SLOTS: Mutex<Vec<&'static Slot>> = Mutex::new(Vec::new());
static ON: AtomicBool = AtomicBool::new(false);

thread_local! {
    static MINE: OnceCell<&'static Slot> = const { OnceCell::new() };
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn OpenThread(access: u32, inherit: i32, id: u32) -> *mut std::ffi::c_void;
    fn CancelSynchronousIo(thread: *mut std::ffi::c_void) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

/// Windows' error for a read that was given up ([`AGAIN`]): it is to be asked for once more.
pub const GIVEN_UP: i32 = 995;

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn mine() -> &'static Slot {
    MINE.with(|mine| {
        *mine.get_or_init(|| {
            // SAFETY: no conditions.
            let slot: &'static Slot = Box::leak(Box::new(Slot { thread: unsafe { GetCurrentThreadId() }, now: Mutex::new(None) }));
            // (A few dozen threads read, and they stay.)
            lock(&SLOTS).push(slot);
            slot
        })
    })
}

/// While it lives, this thread is known to do what it was made for.
#[must_use]
pub struct Held<'a> {
    slot: Option<&'static Slot>,
    before: Option<Now>,
    name: std::marker::PhantomData<&'a str>,
}

fn held<'a>(what: What) -> Held<'a> {
    if !ON.load(Relaxed) {
        return Held { slot: None, before: None, name: std::marker::PhantomData };
    }
    let slot = mine();
    let before = lock(&slot.now).replace(Now { what, since: Instant::now(), again: 0 });
    Held { slot: Some(slot), before, name: std::marker::PhantomData }
}

/// This thread asks Windows for `bytes` of the file `name` from `at` on now.
pub fn reading(name: &str, at: u64, bytes: usize) -> Held<'_> {
    held(What::Read(std::ptr::from_ref(name), at, bytes))
}

/// This thread does something else for a read, which may wait for others.
pub fn step(what: &'static str) -> Held<'static> {
    held(What::Step(what))
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let Some(slot) = self.slot else { return };
        *lock(&slot.now) = self.before.take();
    }
}

/// What is to be done, once a second.
#[derive(Debug, Default, PartialEq, Eq)]
struct Todo {
    /// Reads that Windows has are told of.
    told: bool,
    shown: bool,
    /// Reads wait, and Windows has none of them.
    ours: bool,
    /// It goes on: so long it stood.
    over: Option<Duration>,
}

#[derive(Default)]
struct Watch {
    /// The next line comes when the oldest is as old.
    next: Option<Duration>,
    shown: bool,
    longest: Duration,
}

impl Watch {
    /// `oldest`: for how long Windows has had the oldest read (none: it has none, or only just). `stands`: for how long reads have waited while none began.
    fn look(&mut self, oldest: Option<Duration>, stands: Option<Duration>) -> Todo {
        let with_windows = oldest.filter(|&age| age >= TOLD);
        let Some(age) = with_windows.or(stands.filter(|&age| age >= TOLD && oldest.is_none())) else {
            let over = (self.next.is_some()).then_some(self.longest);
            *self = Watch::default();
            return Todo { over, ..Todo::default() };
        };
        self.longest = self.longest.max(age);
        let line = self.next.is_none_or(|next| age >= next);
        if line {
            self.next = Some(age.max(TOLD) * 2);
        }
        let shown = age >= SHOWN && !self.shown;
        self.shown |= shown;
        Todo { told: line && with_windows.is_some(), ours: line && with_windows.is_none(), shown, over: None }
    }
}

/// Whether a read of this age, asked for anew so often, is now asked for once more.
fn is_asked_again(age: Duration, again: usize) -> bool {
    AGAIN.get(again).is_some_and(|&at| age >= at)
}

/// What the renderer has for it: words over the picture (a head and a text), and to wake all threads that read.
#[derive(Clone, Copy, Default)]
pub struct With {
    pub show: Option<fn(&str, &str)>,
    pub wake: Option<fn()>,
}

/// Before the game begins.
pub fn install(with: With) {
    static ONCE: OnceLock<()> = OnceLock::new();
    if ONCE.set(()).is_err() {
        return;
    }
    if !crate::switch::on_by_default("SHIRAZ_HELD_READS") {
        tracing::info!("files: reads that get no answer are not looked for (SHIRAZ_HELD_READS)");
        return;
    }
    ON.store(true, Relaxed);
    if let Err(e) = std::thread::Builder::new().name("shiraz held reads".into()).spawn(move || watch(with)) {
        ON.store(false, Relaxed);
        tracing::warn!("files: reads that get no answer are not looked for: {e}");
    }
}

fn watch(with: With) {
    let mut watch = Watch::default();
    loop {
        std::thread::sleep(EVERY);
        let slots = lock(&SLOTS).clone();
        let (mut reads, mut steps, mut again) = (Vec::new(), Vec::new(), 0);
        for slot in slots {
            let mut now = lock(&slot.now);
            let Some(now) = now.as_mut() else { continue };
            let age = now.since.elapsed();
            match now.what {
                What::Read(name, at, bytes) => {
                    if is_asked_again(age, now.again) {
                        now.again += 1;
                        again += usize::from(give_up(slot.thread));
                    }
                    if age >= EVERY {
                        // SAFETY: the name is alive while this is in the slot, which is locked.
                        reads.push((age, unsafe { &*name }.to_owned(), at, bytes));
                    }
                }
                What::Step(what) if age >= EVERY => steps.push((age, what)),
                What::Step(_) => {}
            }
        }
        reads.sort_by_key(|read| std::cmp::Reverse(read.0));
        let todo = watch.look(reads.first().map(|read| read.0), crate::reads::stands());
        if again > 0 {
            tracing::warn!("files: {again} reads that got no answer are given up and asked for once more");
        }
        if todo.told {
            tracing::warn!(
                "files: Windows has not answered {} of the game's reads for up to {} s, and {} more wait behind them: {}. If this goes on, look for the drive in Windows' own log (Event Viewer, System: disk, storahci, stornvme)",
                reads.len(),
                reads.first().map_or(0, |read| read.0.as_secs()),
                crate::reads::waiting(),
                named(&reads)
            );
        }
        if todo.ours {
            let mut at = String::new();
            for (age, what) in &steps {
                let _ = write!(at, "{}{what} for {} s", if at.is_empty() { "" } else { ", " }, age.as_secs());
            }
            tracing::warn!(
                "files: {} reads wait and none has begun for {} s, though Windows has none of them; the threads that read: {}. All of them are woken",
                crate::reads::waiting(),
                watch.longest.as_secs(),
                if at.is_empty() { "asleep" } else { &at }
            );
            if let Some(wake) = with.wake {
                wake();
            }
        }
        if let Some(show) = with.show.filter(|_| todo.shown && !reads.is_empty()) {
            show("Waiting for your drive", "The drive with the game on it has stopped answering. The game goes on when it does.");
        }
        if let Some(stood) = todo.over {
            tracing::info!("files: the game's reads go on; the longest of them stood for {} s", stood.as_secs());
        }
    }
}

fn named(reads: &[(Duration, String, u64, usize)]) -> String {
    let mut all = String::new();
    for (age, name, at, bytes) in reads.iter().take(NAMED) {
        // (Its folders may hold the player's name.)
        let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
        let _ = write!(all, "{}{bytes} bytes of {name} at {at:#x} for {} s", if all.is_empty() { "" } else { ", " }, age.as_secs());
    }
    if reads.len() > NAMED {
        let _ = write!(all, " and {} more", reads.len() - NAMED);
    }
    all
}

/// Asks Windows to give up what the thread waits for. Whether there was something. (The caller has the thread's slot locked, so the thread is not past
/// its read: nothing else of it is given up.)
fn give_up(thread: u32) -> bool {
    const THREAD_TERMINATE: u32 = 1;
    // SAFETY: a thread of this process, by its number, for no more than the right this call asks for; the handle is closed again.
    unsafe {
        let handle = OpenThread(THREAD_TERMINATE, 0, thread);
        if handle.is_null() {
            return false;
        }
        let was = CancelSynchronousIo(handle) != 0;
        CloseHandle(handle);
        was
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn a_read_without_an_answer_is_told_less_and_less_often_and_shown_once() {
        let mut watch = Watch::default();
        assert_eq!(watch.look(Some(s(4)), Some(s(4))), Todo::default(), "a slow drive is no news");
        let (mut told, mut shown) = (Vec::new(), Vec::new());
        for age in 5..=60 {
            let todo = watch.look(Some(s(age)), Some(s(age)));
            assert!(!todo.ours && todo.over.is_none());
            told.extend(todo.told.then_some(age));
            shown.extend(todo.shown.then_some(age));
        }
        assert_eq!((told, shown), (vec![5, 10, 20, 40], vec![10]));
        assert_eq!(watch.look(None, None).over, Some(s(60)));
        assert_eq!(watch.look(None, None), Todo::default());
        assert!(watch.look(Some(s(5)), None).told, "the next time is told again");
    }

    #[test]
    fn reads_that_wait_while_windows_has_none_are_ours() {
        let mut watch = Watch::default();
        assert_eq!(watch.look(None, Some(s(5))), Todo { ours: true, ..Todo::default() });
        assert_eq!(watch.look(None, Some(s(6))), Todo::default(), "not each second");
        assert!(watch.look(None, Some(s(10))).ours);
        assert_eq!(watch.look(Some(s(1)), Some(s(11))).over, Some(s(10)), "it goes on, if slowly");
    }

    #[test]
    fn it_is_asked_for_anew_twice() {
        let mut again = 0;
        let mut at = Vec::new();
        for age in 0..200 {
            if is_asked_again(s(age), again) {
                again += 1;
                at.push(age);
            }
        }
        assert_eq!(at, [12, 30]);
    }

    #[test]
    fn a_name_has_no_folders() {
        let reads = vec![(s(7), r"C:\Users\someone\game\update.rpf".to_owned(), 0x40, 9); 8];
        let all = named(&reads);
        assert!(all.starts_with("9 bytes of update.rpf at 0x40 for 7 s, 9 bytes") && all.ends_with(" and 2 more") && !all.contains("someone"), "{all}");
    }

    #[test]
    fn a_thread_that_waits_for_windows_is_released() {
        use std::io::Read as _;
        // (A pipe nobody writes to: a read that does not come back.)
        let (mut from, to) = std::io::pipe().unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            // SAFETY: no conditions.
            tell.send(unsafe { GetCurrentThreadId() }).unwrap();
            from.read(&mut [0; 4]).map_err(|e| e.raw_os_error())
        });
        let thread = told.recv().unwrap();
        for _ in 0..500 {
            if give_up(thread) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(reader.join().unwrap(), Err(Some(GIVEN_UP)));
        drop(to);
    }
}
