//! Shiraz 2.0: where the processor time goes, in the log. Every 30 s while
//! the game runs, one line names the busiest threads of the process over
//! those 30 s (each as a share of one processor core, so 100% is a thread
//! that never rested) and the same summed by thread name.
//!
//! Why: the 1.9.7 and 1.9.8 logs show about 105 ms a frame in the world, of
//! which about 13 ms is this layer preparing the frame and 30 to 40 ms the
//! card; the other 50 to 60 ms is processor work the frame line does not
//! name. This line says whether one thread (the game's own main or render
//! thread) holds every frame up, or whether the processor's 12 threads are
//! all busy (then fewer of the layer's own workers would help). Nothing is
//! changed: it only reads the threads' times (`GetThreadTimes`) and their
//! descriptions (as `crate::bgidle` does).
//!
//! `SHIRAZ_CPU_THREADS=0` (or off) turns the line off. Its own cost is one
//! pass over the process's threads every 30 s, on a thread of its own.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
use windows_sys::Win32::System::Threading::{GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};

/// How often the line is written.
const EVERY: Duration = Duration::from_secs(30);
/// How many single threads the line names.
const TOP: usize = 10;
/// How many thread names (summed) the line names.
const TOP_NAMES: usize = 8;

fn wanted() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::perf_flags::env_bool(&ON, "SHIRAZ_CPU_THREADS", "the busiest threads in the log every 30 s")
}

/// Starts the line's thread, once, if [`wanted`]; called once the gameplay
/// device is made.
pub(crate) fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if !wanted() {
            return;
        }
        if let Err(e) = std::thread::Builder::new().name("shiraz-cpu-threads".into()).spawn(run) {
            tracing::warn!("SHIRAZ_CPU_THREADS: the thread could not start: {e}");
        }
    });
}

fn micros(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10
}

/// Every thread of the process now: id, description and processor time
/// (user and kernel) so far, in microseconds.
fn sample() -> Vec<(u32, String, u64)> {
    let mut out = Vec::new();
    for id in crate::bgidle::thread_ids() {
        // SAFETY: a thread of this process; closed below.
        let handle = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id) };
        if handle.is_null() {
            continue;
        }
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: an open handle with the query right and four valid out pointers.
        let ok = unsafe { GetThreadTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) } != 0;
        if ok {
            out.push((id, crate::bgidle::name(handle).trim().to_owned(), micros(user) + micros(kernel)));
        }
        // SAFETY: opened above.
        unsafe { CloseHandle(handle) };
    }
    out
}

fn run() {
    let mut before: HashMap<u32, u64> = HashMap::new();
    let mut at = Instant::now();
    for (id, _, t) in sample() {
        before.insert(id, t);
    }
    loop {
        std::thread::sleep(EVERY);
        let now = sample();
        let span = at.elapsed().as_micros().max(1) as u64;
        at = Instant::now();
        let used: Vec<(u32, String, u64)> = now
            .iter()
            .map(|(id, name, t)| (*id, name.clone(), t.saturating_sub(before.get(id).copied().unwrap_or(0))))
            .collect();
        before = now.into_iter().map(|(id, _, t)| (id, t)).collect();
        let (busiest, names, total) = summary(&used, span);
        tracing::info!(
            threads = used.len(),
            process_cores = %format!("{:.1}", total as f64 / span as f64),
            busiest = %busiest,
            by_name = %names,
            "cpu: the busiest threads over the last 30 s, each as a share of one processor core (process_cores: the whole process, in cores)"
        );
    }
}

/// The line's two lists for threads that used `used` microseconds over
/// `span` microseconds, and the process's total.
fn summary(used: &[(u32, String, u64)], span: u64) -> (String, String, u64) {
    let pct = |t: u64| (t as f64 * 100.0 / span as f64).round() as u64;
    let label = |name: &str| if name.is_empty() { "unnamed".to_owned() } else { name.to_owned() };
    let mut threads: Vec<&(u32, String, u64)> = used.iter().filter(|t| t.2 > 0).collect();
    threads.sort_by_key(|t| std::cmp::Reverse(t.2));
    let busiest = threads
        .iter()
        .take(TOP)
        .map(|(id, name, t)| format!("{}#{id} {}%", label(name), pct(*t)))
        .collect::<Vec<_>>()
        .join(", ");
    let mut groups: Vec<(String, usize, u64)> = Vec::new();
    for (_, name, t) in used {
        let name = label(name);
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(g) => {
                g.1 += 1;
                g.2 += t;
            }
            None => groups.push((name, 1, *t)),
        }
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.2));
    let names = groups
        .iter()
        .filter(|g| g.2 > 0)
        .take(TOP_NAMES)
        .map(|(name, n, t)| format!("{name} x{n} {}%", pct(*t)))
        .collect::<Vec<_>>()
        .join(", ");
    let total = used.iter().map(|t| t.2).sum();
    let or_none = |s: String| if s.is_empty() { "none".to_owned() } else { s };
    (or_none(busiest), or_none(names), total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_the_busiest_threads_and_sums_them_by_name() {
        let used = vec![
            (1, "main".to_owned(), 30_000_000),
            (2, "worker".to_owned(), 6_000_000),
            (3, "worker".to_owned(), 3_000_000),
            (4, String::new(), 0),
        ];
        let (busiest, names, total) = summary(&used, 30_000_000);
        assert_eq!(busiest, "main#1 100%, worker#2 20%, worker#3 10%");
        assert_eq!(names, "main x1 100%, worker x2 30%");
        assert_eq!(total, 39_000_000);
        assert_eq!(summary(&[], 1).0, "none");
    }
}
