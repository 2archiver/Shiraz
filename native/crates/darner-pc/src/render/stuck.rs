//! Shiraz: a start that gets nowhere says so, and where it stands (docs/PC_RENDER.md, "A start without a picture").
//!
//! On a tester's PC seven starts in a row showed no picture at all, where the ones before and after did. The engine's frames went on, thirty a second
//! with nineteen draws each, and nothing was drawn into the picture: the game waited for something before its first film. It asked for no more files, no
//! pipeline was being made, and the log could say no more than that. The player saw a white window, or none, and had to guess.
//!
//! So once nothing has moved for a while, the log hears twice where every thread of the game stands, some seconds apart, and the player is asked
//! whether to start again. Time alone is no sign: a start with many pipelines to make or a slow disk takes minutes, and gets there.
//!
//! `SHIRAZ_STUCK_START=0`: the log and the player hear nothing of it.
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::frames;
use super::recorder::Renderer;

/// How often it is looked.
const LOOK: Duration = Duration::from_secs(1);

/// What a start is at.
#[derive(Clone, Copy, Debug)]
struct Now {
    age: Duration,
    /// Pipelines draws wait for.
    making: u64,
    /// For how long the game has asked for nothing of its files, if none waits.
    quiet: Duration,
    /// For how long reads have waited while none began.
    stands: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The log hears where the threads stand.
    Log,
    /// The player is asked.
    Ask,
}

#[derive(Default)]
struct Start {
    /// For how long nothing was being made.
    idle_since: Option<Duration>,
    logged: u32,
    asked: bool,
}

impl Start {
    /// The steps in the order they are taken: from which age on, and after how long with nothing moving.
    const STEPS: [(Duration, Duration); 3] =
        [(Duration::from_secs(60), Duration::from_secs(25)), (Duration::from_secs(75), Duration::from_secs(40)), (Duration::from_secs(90), Duration::from_secs(50))];
    /// A disk that answers nothing for so long is no slow one.
    const DISK: Duration = Duration::from_secs(50);

    fn look(&mut self, now: Now) -> Option<Step> {
        if now.making > 0 {
            self.idle_since = None;
            return None;
        }
        let idle = now.age.saturating_sub(*self.idle_since.get_or_insert(now.age));
        let still = idle.min(match now.stands {
            Some(stands) => stands.saturating_sub(Self::DISK.saturating_sub(Self::STEPS[0].1)),
            None => now.quiet,
        });
        let due = |n: usize| now.age >= Self::STEPS[n].0 && still >= Self::STEPS[n].1;
        if self.logged < 2 && due(self.logged as usize) {
            self.logged += 1;
            return Some(Step::Log);
        }
        if self.logged == 2 && !self.asked && due(2) {
            self.asked = true;
            return Some(Step::Ask);
        }
        None
    }
}

/// Looks on until the first picture.
pub(super) fn looks_on(r: &Arc<Renderer>) {
    let began = Instant::now();
    let mut warned = [15, 30, 60].into_iter().peekable();
    let asks = super::stays_on("SHIRAZ_STUCK_START") && super::only_compiles().is_none();
    let mut start = Start::default();
    while frames::next(0, LOOK).is_none() {
        let (age, making) = (began.elapsed(), r.programs.waiting());
        if let Some(after) = warned.next_if(|&after| age >= Duration::from_secs(after)) {
            tracing::warn!("PC renderer: no picture yet, {after} s after the start; draws wait for {making} pipelines");
        }
        if !asks {
            continue;
        }
        let now = Now { age, making, quiet: shiraz_fixes::reads::quiet(), stands: shiraz_fixes::reads::stands() };
        match start.look(now) {
            Some(Step::Log) => {
                let files = match now.stands {
                    Some(stands) => format!("{} reads have waited for the disk for {:.0} s", shiraz_fixes::reads::waiting(), stands.as_secs_f64()),
                    None => format!("it has asked for none of its files for {:.0} s ({} reads before that)", now.quiet.as_secs_f64(), shiraz_fixes::reads::begun()),
                };
                tracing::warn!(
                    "PC renderer: the start stands still: {:.0} s old and no picture; the engine is at frame {} with {} draws since the start; {files}. Where its \
                     threads stand:",
                    age.as_secs_f64(),
                    frames::now(),
                    frames::drawn(),
                );
                darner_loader::dump_stacks();
            }
            Some(Step::Ask) => {
                tracing::warn!("PC renderer: the start stands still: the player is asked whether to start again");
                _ = std::thread::Builder::new().name("pc-stuck".into()).spawn(ask);
            }
            None => {}
        }
    }
    if start.logged > 0 {
        tracing::warn!("PC renderer: the start that stood still got on: the first picture came {:.0} s after it", began.elapsed().as_secs_f64());
    }
    if start.asked {
        close();
    }
}

const TITLE: &str = "Shiraz: the game's start is stuck";
const TEXT: &str = "The game has shown nothing for a minute and a half, and it has stopped loading.\n\n\
    Retry starts it again. Cancel leaves it as it is, in case it still gets there.\n\n\
    If this comes again, choose Default as the renderer in Shiraz's launcher (Settings, Game & Paths). Your saves are safe either way.";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// (The window goes with the thread, or when a picture comes: [`close`].)
fn ask() {
    let (text, title) = (wide(TEXT), wide(TITLE));
    // SAFETY: a plain call, with texts that have an end.
    let says = unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_RETRYCANCEL | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST) };
    if says == IDRETRY {
        tracing::info!("PC renderer: the player starts the game again, for its start was stuck");
        crate::system::again(Vec::new(), Vec::new());
    }
}

/// A picture came after all: the question is over.
fn close() {
    let (kind, title) = (wide("#32770"), wide(TITLE));
    // SAFETY: plain calls, with texts that have an end; the window is this process's own, and closing it is as pressing Cancel.
    unsafe {
        let window = FindWindowW(kind.as_ptr(), title.as_ptr());
        if !window.is_null() {
            PostMessageW(window, WM_CLOSE, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    /// What is done at which second of a start, of which `at` says what it is at.
    fn steps(at: impl Fn(u64) -> (u64, u64, Option<u64>)) -> Vec<(u64, Step)> {
        let mut start = Start::default();
        (0..400)
            .filter_map(|second| {
                let (making, quiet, stands) = at(second);
                start.look(Now { age: S(second), making, quiet: S(quiet), stands: stands.map(S) }).map(|step| (second, step))
            })
            .collect()
    }

    #[test]
    fn a_start_in_which_nothing_moves_is_told_of_twice_and_the_player_asked_once() {
        // As on the tester's PC: its last read was in the seventh second.
        let said = steps(|second| (0, second.saturating_sub(7), None));
        assert_eq!(said, [(60, Step::Log), (75, Step::Log), (90, Step::Ask)]);
        // Nothing was ever read, for nothing was ever asked for.
        assert_eq!(steps(|second| (0, second, None)).len(), 3);
    }

    #[test]
    fn a_slow_start_is_not_a_stuck_one() {
        // It reads now and then all the while.
        assert_eq!(steps(|second| (0, second % 20, None)), []);
        // Pipelines are made for five minutes.
        assert_eq!(steps(|second| (u64::from(second < 380), second, None)), []);
        // The tester's slowest good start: nothing was read from the sixth second to the 58th, and then it went on.
        assert_eq!(steps(|second| (0, if second < 58 { second.saturating_sub(6) } else { (second - 58) % 9 }, None)), []);
        // A disk that takes forty seconds for a read and then answers.
        assert_eq!(steps(|second| (0, 0, Some(second % 40))), []);
    }

    #[test]
    fn a_disk_that_never_answers_is_a_stuck_start() {
        let said = steps(|second| (0, 0, (second >= 10).then(|| second - 10)));
        assert_eq!(said.iter().map(|s| s.1).collect::<Vec<_>>(), [Step::Log, Step::Log, Step::Ask]);
        assert_eq!(said[0].0, 60);
    }
}
