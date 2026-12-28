//! Where every thread is: `LARP_STACKS=<seconds>[,<seconds>...]` prints
//! each thread's unwound stack as `module+rva` that many seconds after
//! [`dump_stacks_on_schedule`], to find what a title waits on.

use std::ffi::c_void;
use std::io::Write;

use windows_sys::Wdk::System::Threading::{
    NtQueryInformationThread, ThreadBasicInformation, ThreadQuerySetWin32StartAddress,
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, GetThreadDescription, OpenThread, ResumeThread,
    SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::{MAX_FRAMES, locate, unwind_into};

/// Reads `LARP_STACKS` and, if set, starts a thread that prints every
/// thread's stack at each listed time (seconds from now).
pub fn dump_stacks_on_schedule() {
    let Ok(list) = std::env::var("LARP_STACKS") else {
        return;
    };
    let mut times: Vec<f64> = list
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    times.sort_by(f64::total_cmp);
    let start = std::time::Instant::now();
    std::thread::spawn(move || {
        for t in times {
            let at = std::time::Duration::from_secs_f64(t.max(0.0));
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            dump_stacks();
        }
    });
}

/// `THREAD_BASIC_INFORMATION` (ntddk).
#[repr(C)]
struct BasicInfo {
    exit_status: i32,
    teb: *const usize,
    client_id: [usize; 2],
    affinity: usize,
    priority: i32,
    base_priority: i32,
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// Prints every other thread's stack to stderr. Each thread is suspended
/// only while its context is read and unwound into a buffer allocated
/// beforehand (it may hold the heap lock).
pub fn dump_stacks() {
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) = unsafe {
        (
            GetCurrentThreadId(),
            GetCurrentProcessId(),
            CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0),
        )
    };
    if snapshot == INVALID_HANDLE_VALUE {
        return;
    }
    let mut ids = Vec::new();
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            ids.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    let mut stderr = std::io::stderr();
    let _ = writeln!(stderr, "larp: stacks of {} threads", ids.len());
    for id in ids {
        // SAFETY: opens a thread of our own process.
        let thread = unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                0,
                id,
            )
        };
        if thread.is_null() {
            continue;
        }
        let (frames, (priority, base)) = frames_of(thread);
        let _ = writeln!(
            stderr,
            "  thread {id} \"{}\" start {} priority {priority} (base {base})",
            name_of(thread),
            locate(start_of(thread))
        );
        for (i, pc) in frames.into_iter().enumerate() {
            let _ = writeln!(stderr, "    #{i:<2} {}", locate(pc as usize));
        }
        // SAFETY: we opened it.
        unsafe { CloseHandle(thread) };
    }
}

/// The thread's frames and its current and base scheduling priority (0-31).
fn frames_of(thread: HANDLE) -> (Vec<u64>, (i32, i32)) {
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    let mut info: BasicInfo = BasicInfo {
        exit_status: 0,
        teb: std::ptr::null(),
        client_id: [0; 2],
        affinity: 0,
        priority: 0,
        base_priority: 0,
    };
    // SAFETY: writes `info`, whose layout and size are the system's.
    let status = unsafe {
        NtQueryInformationThread(
            thread,
            ThreadBasicInformation,
            (&raw mut info).cast(),
            size_of::<BasicInfo>() as u32,
            std::ptr::null_mut(),
        )
    };
    if status != 0 || info.teb.is_null() {
        return (frames, (0, 0));
    }
    // SAFETY: the TEB of a live thread of this process: its NT_TIB holds
    // the stack base at +8 and the stack limit at +0x10.
    let (high, low) = unsafe { (info.teb.add(1).read(), info.teb.add(2).read()) };
    // SAFETY: zeroed is a valid CONTEXT.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    context.0.ContextFlags = CONTEXT_FULL_AMD64;
    // SAFETY: suspends, reads and resumes a thread that is not this one;
    // nothing between suspend and resume allocates or takes a lock the
    // thread could hold besides the unwinder's own.
    unsafe {
        if SuspendThread(thread) == u32::MAX {
            return (frames, (info.priority, info.base_priority));
        }
        if GetThreadContext(thread, &mut context.0) != 0 {
            unwind_into(context.0, low, high, &mut frames);
        }
        ResumeThread(thread);
    }
    (frames, (info.priority, info.base_priority))
}

fn start_of(thread: HANDLE) -> usize {
    let mut start = 0usize;
    // SAFETY: writes one pointer-sized start address.
    unsafe {
        NtQueryInformationThread(
            thread,
            ThreadQuerySetWin32StartAddress,
            (&raw mut start).cast(),
            size_of::<usize>() as u32,
            std::ptr::null_mut(),
        )
    };
    start
}

fn name_of(thread: HANDLE) -> String {
    let mut name = std::ptr::null_mut();
    // SAFETY: the system allocates the string; we free it with LocalFree.
    unsafe {
        if GetThreadDescription(thread, &mut name) < 0 || name.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *name.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        LocalFree(name.cast::<c_void>());
        text
    }
}

/// Shiraz 3.5: where the busiest thread runs. Every 30 s, when one thread of the process used
/// [`HOT_SHARE`] or more of a core over the last 30 s, its stack is read [`HOT_SAMPLES`] times
/// 10 ms apart (each read suspends it for the few microseconds the unwind takes, as
/// [`dump_stacks`] does) and one line gives which modules it was in and its commonest paths,
/// each as the first frame of each module from the top of the stack down (the driver, then
/// this layer, then the title, say). In the long 3.2 and 3.4 logs one of the title's unnamed
/// threads ran at 55 to 87% of a core in the slow stretches and at 22 to 28% early on and in a
/// pause: this says whether that time is the title's own, this layer's (and where the title
/// calls it), the driver's or the system's. `SHIRAZ_HOT_THREAD=0` turns it off.
pub fn start_hot_thread_profile() {
    if std::env::var("SHIRAZ_HOT_THREAD").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let _ = std::thread::Builder::new().name("shiraz-hot-thread".into()).spawn(|| {
        let mut before = thread_times();
        let mut at = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            let now = thread_times();
            let span = at.elapsed().as_micros().max(1) as u64;
            at = std::time::Instant::now();
            let hottest = now
                .iter()
                .map(|&(id, t)| (id, t.saturating_sub(before.iter().find(|b| b.0 == id).map_or(t, |b| b.1))))
                .max_by_key(|&(_, used)| used);
            before = now;
            let Some((id, used)) = hottest else { continue };
            let share = used * 100 / span;
            if share < HOT_SHARE {
                continue;
            }
            profile(id, share);
        }
    });
}

/// The share of a core from which the busiest thread is sampled.
const HOT_SHARE: u64 = 40;
/// Stack reads per profile.
const HOT_SAMPLES: usize = 50;

/// Every other thread of the process and its processor time so far (user and kernel, in
/// microseconds).
fn thread_times() -> Vec<(u32, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetThreadTimes, THREAD_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) =
        unsafe { (GetCurrentThreadId(), GetCurrentProcessId(), CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)) };
    let mut out = Vec::new();
    if snapshot == INVALID_HANDLE_VALUE {
        return out;
    }
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            // SAFETY: a thread of this process; closed below.
            let h = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, entry.th32ThreadID) };
            if !h.is_null() {
                let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                let (mut c, mut e, mut k, mut u) = (z, z, z, z);
                let us = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10;
                // SAFETY: an open handle with the query right and four valid out pointers.
                if unsafe { GetThreadTimes(h, &mut c, &mut e, &mut k, &mut u) } != 0 {
                    out.push((entry.th32ThreadID, us(k) + us(u)));
                }
                // SAFETY: opened above.
                unsafe { CloseHandle(h) };
            }
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    out
}

/// The module part of a [`locate`] text (`name+0x...` or a bare address).
fn module_name(at: &str) -> &str {
    at.split_once('+').map_or("?", |(m, _)| m)
}

/// Samples thread `id` (`share` of a core over the last 30 s) and logs where it ran.
fn profile(id: u32, share: u64) {
    // SAFETY: opens a thread of our own process.
    let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id) };
    if thread.is_null() {
        return;
    }
    let name = name_of(thread);
    let start = locate(start_of(thread));
    let mut stacks: Vec<Vec<u64>> = Vec::with_capacity(HOT_SAMPLES);
    for _ in 0..HOT_SAMPLES {
        let (frames, _) = frames_of(thread);
        if !frames.is_empty() {
            stacks.push(frames);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(thread) };
    if stacks.is_empty() {
        return;
    }
    let mut modules: Vec<(String, usize)> = Vec::new();
    let mut paths: Vec<(String, usize)> = Vec::new();
    let count = |list: &mut Vec<(String, usize)>, key: String| match list.iter_mut().find(|e| e.0 == key) {
        Some(e) => e.1 += 1,
        None => list.push((key, 1)),
    };
    for frames in &stacks {
        let located: Vec<String> = frames.iter().map(|&pc| locate(pc as usize)).collect();
        count(&mut modules, module_name(&located[0]).to_owned());
        // The first frame of each module from the top down, at most four.
        let mut path: Vec<&str> = Vec::new();
        let mut last = "";
        for at in &located {
            let m = module_name(at);
            if m != last {
                path.push(at);
                last = m;
            }
            if path.len() == 4 {
                break;
            }
        }
        count(&mut paths, path.join(" < "));
    }
    modules.sort_by_key(|e| std::cmp::Reverse(e.1));
    paths.sort_by_key(|e| std::cmp::Reverse(e.1));
    let n = stacks.len();
    let pct = |c: usize| c * 100 / n;
    let modules = modules.iter().map(|(m, c)| format!("{m} {}%", pct(*c))).collect::<Vec<_>>().join(", ");
    let paths = paths.iter().take(6).map(|(p, c)| format!("{}% {p}", pct(*c))).collect::<Vec<_>>().join("; ");
    tracing::info!(
        thread = format_args!("#{id} \"{name}\" started at {start}"),
        share_pct = share,
        samples = n,
        in_modules = %modules,
        paths = %paths,
        "cpu: where the busiest thread runs, when one used 40% of a core or more over 30 s (its stack read 50 times 10 ms \
         apart: the module of its top frame, and its commonest paths, each module's first frame from the top down; \
         SHIRAZ_HOT_THREAD=0 turns it off)"
    );
}
