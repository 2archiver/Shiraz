//! What the game costs the PC: how busy its processor and its graphics card are, and the memory of both.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};

use super::figures::Figures;
use crate::render;
use crate::render::figures::Counted;

/// Time on all processors together: with this program, with nothing, and all there was.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spent {
    game: u64,
    idle: u64,
    all: u64,
}

impl Spent {
    fn now() -> Option<Spent> {
        let time = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 7];
        let [born, gone, kernel, user, idle, all_kernel, all_user] = &mut t;
        // SAFETY: plain questions about this process and the system, with room for the answers.
        let known = unsafe { GetProcessTimes(GetCurrentProcess(), born, gone, kernel, user) != 0 && GetSystemTimes(idle, all_kernel, all_user) != 0 };
        // (The kernel's time has the idle time in it.)
        known.then(|| Spent { game: time(t[2]) + time(t[3]), idle: time(t[4]), all: time(t[5]) + time(t[6]) })
    }

    /// How busy the processor was since `before`, in percent: with the game, with everything.
    fn since(self, before: Spent) -> Option<[f32; 2]> {
        let all = self.all.checked_sub(before.all).filter(|&all| all > 0)? as f32;
        let part = |n: u64| (100.0 * n as f32 / all).clamp(0.0, 100.0);
        Some([part(self.game.saturating_sub(before.game)), 100.0 - part(self.idle.saturating_sub(before.idle))])
    }
}

/// What was last asked for, and what came of it.
#[derive(Default)]
pub(super) struct Load {
    spent: Option<(Instant, Spent)>,
    processor: Option<[f32; 2]>,
    threads: HashMap<u32, Duration>,
    thread: Option<f32>,
    counted: Option<Counted>,
    draws: Option<f32>,
}

/// How busy the one of these threads is that worked most in `over`, in percent of a processor. (One that is new began meanwhile, and is not known yet.)
fn busiest(before: &HashMap<u32, Duration>, now: &HashMap<u32, Duration>, over: Duration) -> Option<f32> {
    let most = now.iter().filter_map(|(id, time)| Some(time.saturating_sub(*before.get(id)?))).max()?;
    Some((100.0 * most.as_secs_f32() / over.as_secs_f32().max(0.001)).min(100.0))
}

impl Load {
    /// Shorter than this the counts of time say little.
    const OVER: Duration = Duration::from_millis(900);

    /// Puts it all into the figures.
    pub(super) fn fill(&mut self, figures: &mut Figures, now: Instant) {
        match self.spent {
            Some((since, before)) if now.saturating_duration_since(since) >= Self::OVER => {
                let threads = render::thread_times();
                self.thread = busiest(&self.threads, &threads, now.saturating_duration_since(since));
                self.threads = threads;
                let counted = render::figures::counted();
                let each = |before: &Counted| Some((counted.draws.saturating_sub(before.draws)) as f32 / counted.frames.checked_sub(before.frames).filter(|&n| n > 0)? as f32);
                self.draws = self.counted.as_ref().and_then(each);
                self.counted = Some(counted);
                if let Some(spent) = Spent::now() {
                    self.processor = spent.since(before);
                    self.spent = Some((now, spent));
                }
            }
            None => self.spent = Spent::now().map(|spent| (now, spent)),
            _ => {}
        }
        figures.processor = self.processor;
        figures.memory = memory();
        figures.card = render::card_busy();
        figures.card_memory = render::card_memory_used();
        figures.card_later = render::figures::kept().later;
        figures.waiting = render::pipelines_waiting();
        (figures.thread, figures.draws) = (self.thread, self.draws);
    }
}

/// The game's memory (what is its alone, in the PC's memory or put away), and what is free.
fn memory() -> Option<[u64; 2]> {
    let mut game = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    // SAFETY: questions about this process and the system; both structures say how large they are.
    unsafe {
        let own = windows::Win32::Foundation::HANDLE(GetCurrentProcess());
        if !K32GetProcessMemoryInfo(own, (&raw mut game).cast::<PROCESS_MEMORY_COUNTERS>(), game.cb).as_bool() {
            return None;
        }
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some([game.PrivateUsage as u64, all.ullAvailPhys])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_processor_is_busy_with_what_is_not_idle() {
        let before = Spent { game: 100, idle: 1000, all: 5000 };
        let now = Spent { game: 1100, idle: 3500, all: 10_000 };
        assert_eq!(now.since(before), Some([20.0, 50.0]));
        assert_eq!(before.since(before), None);
        // (Idle time is counted by itself, and may be a little more than all.)
        assert_eq!(Spent { game: 100, idle: 7000, all: 10_000 }.since(before), Some([0.0, 0.0]));
    }

    #[test]
    fn the_busiest_thread_is_the_one_that_worked_most() {
        let of = |all: &[(u32, u64)]| all.iter().map(|&(id, ms)| (id, Duration::from_millis(ms))).collect::<HashMap<_, _>>();
        let before = of(&[(1, 5_000), (2, 100), (3, 7_000)]);
        assert_eq!(busiest(&before, &of(&[(1, 5_250), (2, 900), (4, 9_999)]), Duration::from_secs(1)), Some(80.0));
        assert_eq!(busiest(&HashMap::new(), &before, Duration::from_secs(1)), None);
    }

    #[test]
    fn this_program_has_memory_and_takes_time() {
        let [game, free] = memory().unwrap();
        assert!(game > 1 << 20 && free > 1 << 20, "{game} {free}");
        let (mut load, mut figures, t) = (Load::default(), Figures::default(), Instant::now());
        load.fill(&mut figures, t);
        assert_eq!(figures.processor, None);
        let before = Spent::now().unwrap();
        while Spent::now().unwrap() == before {
            std::hint::spin_loop();
        }
        load.fill(&mut figures, t + Duration::from_secs(1));
        let [game, all] = figures.processor.unwrap();
        assert!((0.0..=100.0).contains(&game) && (0.0..=100.0).contains(&all), "{game} {all}");
    }
}
