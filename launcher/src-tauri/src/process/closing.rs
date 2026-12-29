//! Shiraz 3.9: Stop, for both renderers. A press is heard at once whatever the game or the launcher's page is doing: the game's window goes, the game
//! gets a moment to finish what it saves, and then every process of the run is ended, again and again until Windows has none of them left. Only then
//! the launcher says that the game stopped. The log has the time of the press and of the end.
//!
//! What a run started is known in two ways: by a Windows job object, which has all that the first program starts and what those start; and by where
//! the game's own programs lie, in case Windows gave no job object or one of them is not in it.
use std::{
    path::PathBuf,
    process::Child,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How long a game that was asked to close gets for its saves. (A second press of Stop does not wait for that.)
pub const SAVES: Duration = Duration::from_secs(8);
/// How often what is left is ended again.
const AGAIN: Duration = Duration::from_secs(1);
/// After so long the log says what is left, and then every ten seconds.
const LONG: Duration = Duration::from_secs(4);
const STILL: Duration = Duration::from_secs(10);

/// A process that is left of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub id: u32,
    pub name: String,
}

/// What the launcher is to do about a run that is being stopped.
#[derive(Debug, PartialEq)]
pub enum Act {
    /// The game's windows go out of sight.
    Hide,
    /// Every process of it is ended.
    End,
    /// A line for the log.
    Note(String),
    /// For the page, in words it has in every language.
    Message(&'static str),
}

/// How far a Stop is.
#[derive(Default)]
pub struct Closing {
    /// Since when it is known here.
    pressed: Option<Instant>,
    /// When its processes were ended last, and first.
    ended: Option<Instant>,
    first: Option<Instant>,
    said: Option<Instant>,
}

impl Closing {
    /// `pressed`: when Stop was pressed. `now_or_never`: the game had its moment, or Stop was pressed again. `left`: what still runs.
    pub fn turn(&mut self, now: Instant, pressed: Instant, now_or_never: bool, left: &[Left]) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.pressed.is_none() {
            self.pressed = Some(pressed);
            let late = now.saturating_duration_since(pressed);
            acts.push(Act::Note(format!("Stop pressed at {}: closing the game ({})", clock(SystemTime::now() - late), named(left))));
            acts.push(Act::Message("Stopping…"));
            acts.push(Act::Hide);
        }
        if left.is_empty() || !now_or_never {
            return acts;
        }
        if self.ended.is_none_or(|last| now.saturating_duration_since(last) >= AGAIN) {
            if self.ended.is_none() {
                acts.push(Act::Note(format!("Stop: ending {}", named(left))));
                self.first = Some(now);
            }
            self.ended = Some(now);
            acts.push(Act::End);
        }
        let since = self.first.map_or(Duration::ZERO, |first| now.saturating_duration_since(first));
        if since >= LONG && self.said.is_none_or(|last| now.saturating_duration_since(last) >= STILL) {
            self.said = Some(now);
            acts.push(Act::Note(format!("Stop: Windows has been closing {} for {:.0} s; ending it again every second", named(left), since.as_secs_f64())));
        }
        acts
    }

    /// The line for a run of which nothing is left.
    pub fn over(&self, now: Instant) -> Option<String> {
        let took = now.saturating_duration_since(self.pressed?);
        let how = if self.ended.is_some() { "ended" } else { "closed by itself" };
        Some(format!("Stop: the game {how}; its last process was gone at {}, {:.1} s after the press", clock(SystemTime::now()), took.as_secs_f64()))
    }
}

fn named(left: &[Left]) -> String {
    if left.is_empty() {
        return "no process of it runs".into();
    }
    left.iter().map(|l| format!("{} {}", l.name, l.id)).collect::<Vec<_>>().join(", ")
}

/// A time as the game's own lines have it, in UTC.
pub fn clock(at: SystemTime) -> String {
    let ms = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let (days, of_day) = ((ms / 86_400_000) as i64, ms % 86_400_000);
    // (Days since 1970 as a date: Howard Hinnant's civil_from_days.)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (s, ms) = (of_day / 1000, of_day % 1000);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z", s / 3600, s / 60 % 60, s % 60)
}

/// The event on which the launcher asks the game to close.
pub const STOP_EVENT: &str = "SHIRAZ_STOP_EVENT";

/// `Local\ShirazStop-` and 16 hex digits, new for each run.
pub fn new_stop_event_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() ^ (d.as_secs() as u32));
    format!("Local\\ShirazStop-{:08x}{nanos:08x}", std::process::id())
}

/// Asks the game to close: sets the run's stop event and waits up to `limit` until it says that what it saves is on disk (`<name>-saved`). A game that is
/// not so far yet, or an older one, has no such event: then this returns at once.
#[cfg(windows)]
pub fn ask_to_close(name: &str, limit: Duration) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
        fn SetEvent(event: isize) -> i32;
        fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY: NUL-terminated names that live for each call; handles closed once.
    unsafe {
        let asked = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
        if asked == 0 {
            return;
        }
        let saved = OpenEventW(SYNCHRONIZE, 0, wide(&format!("{name}-saved")).as_ptr());
        SetEvent(asked);
        if saved != 0 {
            WaitForSingleObject(saved, limit.as_millis().min(u128::from(u32::MAX - 1)) as u32);
            CloseHandle(saved);
        }
        CloseHandle(asked);
    }
}

#[cfg(not(windows))]
pub fn ask_to_close(_name: &str, _limit: Duration) {}

/// The processes of a run.
pub struct Tree {
    job: Option<win::Job>,
    /// The game's own programs, by their whole path.
    programs: Vec<PathBuf>,
    /// None of the run's processes is older.
    since: SystemTime,
}

impl Tree {
    /// Those of `child`, and of the game's `programs` that begin from now on.
    pub fn of(child: &Child, programs: Vec<PathBuf>, since: SystemTime) -> Tree {
        Tree { job: win::Job::of(child), programs, since }
    }

    /// Whether Windows gave a job object.
    pub fn whole(&self) -> bool {
        self.job.is_some()
    }

    /// Whether a process of the job still runs. (Cheap.)
    pub fn running(&self) -> bool {
        self.job.as_ref().is_some_and(win::Job::running)
    }

    /// All that still runs. (It looks at every process of the PC.)
    pub fn left(&self) -> Vec<Left> {
        win::left(self)
    }

    pub fn end(&self) {
        if let Some(job) = &self.job {
            job.end();
        }
        self.left().iter().for_each(|one| win::end(one.id));
    }

    pub fn hide(&self) {
        win::hide(&self.left());
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use std::process::Child;
    use std::{ffi::OsString, path::PathBuf, time::Duration};

    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, WAIT_TIMEOUT};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, SW_HIDE, ShowWindowAsync};
    use windows::core::{BOOL, PCWSTR, PWSTR};

    use super::{Left, Tree};

    /// The game's process tree, as a Windows job object: what the first program starts is in it too.
    pub struct Job(HANDLE);
    // SAFETY: a job object's handle may be used from any thread.
    unsafe impl Send for Job {}
    // SAFETY: as above.
    unsafe impl Sync for Job {}

    impl Job {
        /// A new job holding `child` (`None` if Windows refuses, as it can for a process already in a job that allows no nesting).
        pub fn of(child: &Child) -> Option<Job> {
            // SAFETY: plain creation; the child's handle is live while it is borrowed.
            unsafe {
                let job = Job(CreateJobObjectW(None, PCWSTR::null()).ok()?);
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
                Some(job)
            }
        }

        pub fn end(&self) {
            // SAFETY: our live job handle.
            let _ = unsafe { TerminateJobObject(self.0, 1) };
        }

        pub fn running(&self) -> bool {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            // SAFETY: our live job handle and a buffer of the class's size.
            let asked = unsafe {
                QueryInformationJobObject(Some(self.0), JobObjectBasicAccountingInformation, (&raw mut info).cast(), size_of_val(&info) as u32, None)
            };
            asked.is_ok() && info.ActiveProcesses > 0
        }

        fn has(&self, process: HANDLE) -> bool {
            let mut has = BOOL(0);
            // SAFETY: live handles and room for the answer.
            unsafe { IsProcessInJob(process, Some(self.0), &mut has) }.is_ok() && has.as_bool()
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: our handle, closed once. The processes go on (no kill-on-close): only Stop ends them.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// A process, open for as long as this is.
    struct Open(HANDLE);

    impl Open {
        fn new(id: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Open> {
            // SAFETY: a plain request; the handle is closed with this.
            unsafe { OpenProcess(access, false, id) }.ok().map(Open)
        }

        fn path(&self) -> Option<PathBuf> {
            let mut name = [0u16; 1024];
            let mut len = name.len() as u32;
            // SAFETY: a live handle, and room of the length that is said.
            unsafe { QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len) }.ok()?;
            Some(OsString::from_wide(&name[..len as usize]).into())
        }

        /// When it began, since 1970.
        fn began(&self) -> Option<Duration> {
            const FROM_1601: u64 = 11_644_473_600;
            let [mut began, mut a, mut b, mut c] = [FILETIME::default(); 4];
            // SAFETY: a live handle, and room for the answers.
            unsafe { GetProcessTimes(self.0, &mut began, &mut a, &mut b, &mut c) }.ok()?;
            let hundreds = u64::from(began.dwHighDateTime) << 32 | u64::from(began.dwLowDateTime);
            Duration::from_nanos(hundreds * 100 % 1_000_000_000).checked_add(Duration::from_secs(hundreds / 10_000_000))?.checked_sub(Duration::from_secs(FROM_1601))
        }

        /// (One that has ended is still known as long as somebody has it open.)
        fn runs(&self) -> bool {
            // SAFETY: a live handle.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: our own handle.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    pub fn left(tree: &Tree) -> Vec<Left> {
        let mut found = Vec::new();
        let same = |path: &PathBuf| tree.programs.iter().any(|p| p.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy()));
        // (A clock that was set back by a moment is no reason to miss one.)
        let since = tree.since.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().saturating_sub(Duration::from_secs(2));
        // SAFETY: a list of our own, walked as Windows documents it, and closed.
        unsafe {
            let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(all, &mut entry).is_ok();
            while more {
                let id = entry.th32ProcessID;
                if id > 4
                    && id != std::process::id()
                    && let Some(one) = Open::new(id, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)
                    && one.runs()
                    && (tree.job.as_ref().is_some_and(|job| job.has(one.0)) || one.path().is_some_and(|p| same(&p)) && one.began().is_some_and(|at| at >= since))
                {
                    let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                    found.push(Left { id, name: String::from_utf16_lossy(&entry.szExeFile[..end]) });
                }
                more = Process32NextW(all, &mut entry).is_ok();
            }
            let _ = CloseHandle(all);
        }
        found
    }

    pub fn end(id: u32) {
        if let Some(one) = Open::new(id, PROCESS_TERMINATE) {
            // SAFETY: a live handle with that right.
            let _ = unsafe { TerminateProcess(one.0, 1) };
        }
    }

    /// Takes the windows of these from the screen. (Asked for, not waited for: a game that stands still does not answer.)
    pub fn hide(of: &[Left]) {
        extern "system" fn each(window: HWND, of: LPARAM) -> BOOL {
            // SAFETY: the list `hide` lent for the call; a plain question about a window, and a request to it.
            unsafe {
                let of = &*(of.0 as *const &[Left]);
                let mut id = 0;
                GetWindowThreadProcessId(window, Some(&mut id));
                if of.iter().any(|one| one.id == id) {
                    let _ = ShowWindowAsync(window, SW_HIDE);
                }
            }
            true.into()
        }
        if !of.is_empty() {
            // SAFETY: the list outlives the call.
            let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw const of as isize)) };
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::{Left, Tree};

    pub struct Job;
    impl Job {
        pub fn of(_: &std::process::Child) -> Option<Job> {
            None
        }
        pub fn end(&self) {}
        pub fn running(&self) -> bool {
            false
        }
    }
    pub fn left(tree: &Tree) -> Vec<Left> {
        let _ = (&tree.programs, tree.since);
        Vec::new()
    }
    pub fn end(_: u32) {}
    pub fn hide(_: &[Left]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Vec<Left> {
        vec![Left { id: 7, name: "shiraz-native-start.exe".into() }, Left { id: 8, name: "shiraz-game.exe".into() }]
    }

    #[test]
    fn a_press_is_answered_at_once_and_the_game_has_its_moment() {
        let (mut c, t0) = (Closing::default(), Instant::now());
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let acts = c.turn(at(40), t0, false, &game());
        assert!(matches!(&acts[..], [Act::Note(n), Act::Message("Stopping…"), Act::Hide] if n.starts_with("Stop pressed at 20") && n.contains("shiraz-game.exe 8")), "{acts:?}");
        // While it saves nothing is ended, and nothing said twice.
        assert_eq!(c.turn(at(2_000), t0, false, &game()), []);
        // It closed by itself.
        assert_eq!(c.turn(at(2_500), t0, false, &[]), []);
        let over = c.over(at(2_500)).unwrap();
        assert!(over.contains("closed by itself") && over.ends_with("2.5 s after the press"), "{over}");
    }

    #[test]
    fn what_does_not_go_is_ended_again_every_second_until_it_is_gone() {
        let (mut c, t0) = (Closing::default(), Instant::now());
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let ends = |acts: &[Act]| acts.contains(&Act::End);
        assert!(ends(&c.turn(at(0), t0, true, &game())), "a second press waits for nothing");
        assert_eq!(c.turn(at(500), t0, true, &game()), []);
        let mut said = 0;
        for s in 1..=25 {
            let acts = c.turn(at(s * 1000), t0, true, &game()[1..]);
            assert!(ends(&acts), "after {s} s");
            said += acts.iter().filter(|a| matches!(a, Act::Note(n) if n.contains("Windows has been closing shiraz-game.exe 8"))).count();
        }
        assert_eq!(said, 3, "after 4, 14 and 24 seconds");
        assert!(c.over(at(26_000)).unwrap().contains("the game ended"));
        assert_eq!(Closing::default().over(at(0)), None, "nobody pressed Stop");
    }

    #[test]
    fn times_are_written_as_the_game_writes_them() {
        let at = |s: u64, ms: u64| clock(UNIX_EPOCH + Duration::from_secs(s) + Duration::from_millis(ms));
        assert_eq!(at(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(at(951_782_400, 5), "2000-02-29T00:00:00.005Z");
        assert_eq!(at(1_798_509_619, 512), "2026-12-29T02:00:19.512Z");
        assert_eq!(at(1_798_761_599, 999), "2026-12-31T23:59:59.999Z");
    }

    /// For the test below: this program under the names of the game's, doing nothing until it is ended.
    #[test]
    fn stands_in_for_the_game() {
        let Ok(what) = std::env::var("SHIRAZ_TEST_STANDS_IN") else { return };
        if what == "start" {
            let game = std::env::current_exe().unwrap().with_file_name("shiraz-game.exe");
            stand_in(&game, "game").spawn().unwrap();
        }
        std::thread::sleep(Duration::from_secs(120));
    }

    fn stand_in(program: &std::path::Path, what: &str) -> std::process::Command {
        let mut c = crate::process::command(program);
        c.args(["--exact", "process::closing::tests::stands_in_for_the_game"]).env("SHIRAZ_TEST_STANDS_IN", what);
        c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        c
    }

    /// Starts programs as Play does (the start, and the game it starts), and one more that no job object has; presses Stop, and nothing is left.
    #[cfg(windows)]
    #[test]
    fn stop_ends_the_start_the_game_and_whatever_else_runs_of_it() {
        let folder = std::env::temp_dir().join(format!("shiraz-stop-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [start, game] = ["shiraz-native-start.exe", "shiraz-game.exe"].map(|n| folder.join(n));
        for to in [&start, &game] {
            std::fs::copy(std::env::current_exe().unwrap(), to).unwrap();
        }
        let since = SystemTime::now();
        let mut child = stand_in(&start, "start").spawn().unwrap();
        let tree = Tree::of(&child, vec![start.clone(), game.clone()], since);
        let mut stray = stand_in(&game, "game").spawn().unwrap();
        let began = Instant::now();
        // (Windows may give each a conhost.exe, which is one of the run's as well.)
        let ours = |name: &str| tree.left().iter().filter(|l| l.name == name).count();
        while ours("shiraz-native-start.exe") < 1 || ours("shiraz-game.exe") < 2 {
            assert!(began.elapsed() < Duration::from_secs(30), "they do not start: {:?}", tree.left());
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(tree.whole() && tree.running());
        let (mut closing, pressed) = (Closing::default(), Instant::now());
        loop {
            let left = tree.left();
            for act in closing.turn(Instant::now(), pressed, true, &left) {
                match act {
                    Act::End => tree.end(),
                    Act::Hide => tree.hide(),
                    Act::Note(line) => println!("{line}"),
                    Act::Message(_) => {}
                }
            }
            if left.is_empty() {
                break;
            }
            assert!(pressed.elapsed() < Duration::from_secs(20), "{left:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{}", closing.over(Instant::now()).unwrap());
        assert!(!tree.running() && child.try_wait().unwrap().is_some() && stray.try_wait().unwrap().is_some());
        // (This program itself, at another place, was none of them.)
        let _ = std::fs::remove_dir_all(&folder);
    }
}
