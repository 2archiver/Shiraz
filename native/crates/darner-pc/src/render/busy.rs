//! Shiraz: how much of the processor each of this process's threads takes, for the log. The processor and the card share a laptop's cooling, so
//! what the processor does for nothing costs the card its clock; this says where its time goes. Every half minute, in milliseconds of a thread's
//! work a second, threads of one name taken together (`pc-reads-3` and `pc-reads-4` are `pc-reads-#`). It asks Windows once for each thread: not
//! in a frame's way.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Threading::{GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};

/// How often it says so.
pub(super) const EVERY: Duration = Duration::from_secs(30);
/// How many names the line has at the most.
const NAMES: usize = 14;

/// What the last look saw: each thread's name and time so far, and when.
pub(super) struct Last {
    times: HashMap<u32, (String, Duration)>,
    when: Instant,
}

fn time_of(id: u32) -> Option<Duration> {
    // SAFETY: a handle for the one question, closed behind it.
    unsafe {
        let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let [mut made, mut gone, mut kernel, mut user] = [FILETIME::default(); 4];
        let asked = GetThreadTimes(thread, &mut made, &mut gone, &mut kernel, &mut user);
        let _ = CloseHandle(thread);
        asked.ok()?;
        let hundreds = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Some(Duration::from_nanos((hundreds(kernel) + hundreds(user)) * 100))
    }
}

/// What each thread of this process has worked so far. (For the panel of figures, once a second while it is open.)
pub(crate) fn times() -> HashMap<u32, Duration> {
    darner_loader::Thread::others().iter().filter_map(|t| Some((t.id(), time_of(t.id())?))).collect()
}

/// The name threads of a kind share: without the number at its end.
pub(super) fn kind(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return "(no name)".into();
    }
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if stem.len() == name.len() { name.to_owned() } else { format!("{}#", stem.trim_end_matches([' ', '_'])) }
}

/// Milliseconds of work a second for each kind, the most first, and all of them together: from two looks `dt` apart.
pub(super) fn shares(before: &HashMap<u32, (String, Duration)>, now: &HashMap<u32, (String, Duration)>, dt: Duration) -> (Vec<(String, f64, usize)>, f64) {
    let mut kinds: HashMap<String, (f64, usize)> = HashMap::new();
    for (id, (name, time)) in now {
        // (One that was not there before began meanwhile: all its time is since then.)
        let was = before.get(id).map_or(Duration::ZERO, |b| b.1);
        let ms = time.saturating_sub(was).as_secs_f64() * 1000.0 / dt.as_secs_f64().max(0.001);
        let k = kinds.entry(kind(name)).or_default();
        (k.0, k.1) = (k.0 + ms, k.1 + 1);
    }
    let all = kinds.values().map(|k| k.0).sum();
    let mut list: Vec<_> = kinds.into_iter().map(|(n, (ms, count))| (n, ms, count)).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    (list, all)
}

/// Looks, and says it in the log once [`EVERY`] has gone by since the last time.
pub(super) fn look(last: &mut Option<Last>) {
    if last.as_ref().is_some_and(|l| l.when.elapsed() < EVERY) {
        return;
    }
    let times: HashMap<u32, (String, Duration)> =
        darner_loader::Thread::others().iter().filter_map(|t| Some((t.id(), (t.name(), time_of(t.id())?)))).collect();
    let now = Last { times, when: Instant::now() };
    if let Some(before) = last.take() {
        let (list, all) = shares(&before.times, &now.times, now.when - before.when);
        let named: Vec<String> = list
            .iter()
            .take(NAMES)
            .filter(|k| k.1 >= 1.0)
            .map(|(name, ms, count)| if *count > 1 { format!("{name} x{count} {ms:.0}") } else { format!("{name} {ms:.0}") })
            .collect();
        tracing::info!("processor: the threads took {all:.0} ms a second ({:.1} threads' worth); by name, in ms a second: {}", all / 1000.0, named.join(", "));
    }
    *last = Some(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_of_a_kind_are_taken_together() {
        assert_eq!((kind("pc-reads-3"), kind("pc-reads"), kind(""), kind("Worker 12")), ("pc-reads-#".into(), "pc-reads".into(), "(no name)".into(), "Worker#".into()));
        let ms = |s: u64| Duration::from_millis(s);
        let before = HashMap::from([(1, ("pc-reads-1".to_owned(), ms(100))), (2, ("pc-reads-2".to_owned(), ms(0)))]);
        let now = HashMap::from([(1, ("pc-reads-1".to_owned(), ms(600))), (2, ("pc-reads-2".to_owned(), ms(500))), (3, ("new".to_owned(), ms(200)))]);
        let (list, all) = shares(&before, &now, Duration::from_secs(2));
        assert_eq!(list[0], ("pc-reads-#".to_owned(), 500.0, 2));
        assert_eq!(list[1], ("new".to_owned(), 100.0, 1));
        assert!((all - 600.0).abs() < 1e-9);
    }
}
