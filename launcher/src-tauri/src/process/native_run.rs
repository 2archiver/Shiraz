//! Shiraz 3.7: the native renderer, the experimental one, and how the launcher runs it. Play starts `native\shiraz-native-start.exe`
//! (native/apps/start/README.md); Prepare Shaders has it make its shader pack and the game's PC program and play nothing. Where it cannot start
//! on a PC the launcher says why and starts nothing else: the compatibility renderer ([`super::compat`]) runs only when it is the one chosen.
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, ExitStatus},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::{Kind, native};
use crate::config::Config;


#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    kind: Kind,
    active: bool,
    message: String,
    done: Option<u64>,
    total: Option<u64>,
    /// How far it is where the count alone does not say: one pipeline takes ten seconds, another none.
    percent: Option<u8>,
    failed: bool,
    cancelled: bool,
}

#[derive(Serialize, Clone)]
pub struct Line {
    pub source: &'static str,
    pub text: String,
}

#[derive(Default)]
struct Active {
    kind: Option<Kind>,
    child: Option<Child>,
    /// Every process of the run: the native start and the game program it starts.
    job: Option<tree::Job>,
    cancelled: bool,
}

#[derive(Clone, Default)]
pub struct Runner {
    active: Arc<Mutex<Active>>,
}



fn read_lines(stream: impl Read, source: &'static str, output: mpsc::Sender<Line>) {
    let mut reader = BufReader::new(stream);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&bytes)
                    .trim_end_matches(['\n', '\r'])
                    .to_owned();
                if output.send(Line { source, text }).is_err() {
                    break;
                }
            }
            Err(error) => {
                let _ = output.send(Line {
                    source,
                    text: format!("Reading process output: {error}"),
                });
                break;
            }
        }
    }
}

struct RunReport {
    exit: ExitStatus,
    /// What the native start said ([`native`]).
    native: native::Said,
}

struct Output {
    app: AppHandle,
    log: File,
    status: Status,
}

impl Output {
    fn message(&mut self, message: impl Into<String>) {
        self.status.message = message.into();
        let _ = self.app.emit("process-status", &self.status);
    }

    fn lines(&mut self, lines: &[Line]) {
        for line in lines {
            let _ = writeln!(self.log, "[{}] {}", line.source, line.text);
        }
        let _ = self.app.emit("process-log", super::stamped(lines));
    }

    fn note(&mut self, text: impl Into<String>) {
        self.lines(&[Line {
            source: "launcher",
            text: text.into(),
        }]);
    }
}

/// What the launcher says once a run is over, `None` where it finished as it should.
fn ended(kind: Kind, report: &RunReport) -> Option<String> {
    if report.exit.success() {
        return None;
    }
    if !report.native.started
        && let Some(why) = report.native.cannot(report.exit.code())
    {
        if kind == Kind::Shaders {
            return Some(format!("Prepare Shaders could not finish: {why}. What it made so far is kept."));
        }
        return Some(format!(
            "Shiraz can't start on this PC: {why}. The native renderer is experimental: pick Default under Settings → Game & Paths → Renderer to play on this PC."
        ));
    }
    let code = report
        .exit
        .code()
        .map_or_else(|| "unknown".to_owned(), |code| format!("{code:#x}"));
    Some(match kind {
        Kind::Shaders if report.exit.code() == Some(3) => {
            "Prepare Shaders stopped before it was through. Press it again to go on from there.".to_owned()
        }
        Kind::Play if report.native.started => format!(
            "The game ended with code {code}. Its log is native\\logs\\native.log in Shiraz's folder."
        ),
        _ => format!(
            "{} ended with code {code}. launcher.log in Shiraz's logs folder says why.",
            kind.label()
        ),
    })
}

impl Runner {
    pub fn busy(&self) -> bool {
        self.active.lock().unwrap().kind.is_some()
    }

    pub fn stop(&self) -> Result<()> {
        self.end_now()
    }

    /// Ends the run at once (also when the launcher's window closes).
    pub fn end_now(&self) -> Result<()> {
        let mut active = self.active.lock().unwrap();
        if active.kind.is_some() {
            active.cancelled = true;
            // The whole tree first, so the game program goes too; then the start.
            if let Some(job) = active.job.as_ref() {
                job.end();
            }
            if let Some(child) = active.child.as_mut()
                && child.try_wait()?.is_none()
            {
                child.kill().context("Stopping the game")?;
            }
        }
        Ok(())
    }

    /// `base`: the launcher's own folder for its settings and logs, which is not where Shiraz is installed (`native::install_folder`).
    pub fn start(&self, app: AppHandle, base: &Path, config: Config, kind: Kind) -> Result<()> {
        ensure!(kind != Kind::Profile, "The NVIDIA shader profile is the compatibility renderer's; the native renderer needs none.");
        let mut active = self.active.lock().unwrap();
        ensure!(active.kind.is_none(), "An operation is already running");
        config.validate()?;
        let command = native::command(&super::native_root(&config), &config, kind == Kind::Shaders)?;
        let logs = base.join("logs");
        fs::create_dir_all(&logs)?;
        // Shiraz 2.8: past 64 MB at a start launcher.log becomes launcher.old.log (the one before that goes) and a new one starts, so a run's log
        // is never cut short.
        let path = logs.join("launcher.log");
        if fs::metadata(&path).is_ok_and(|m| m.len() > 64 << 20) {
            let _ = fs::rename(&path, logs.join("launcher.old.log"));
        }
        let log = OpenOptions::new().create(true).append(true).open(&path)?;
        let mut output = Output {
            app,
            log,
            status: Status {
                kind,
                active: true,
                message: String::new(),
                done: None,
                total: None,
                percent: None,
                failed: false,
                cancelled: false,
            },
        };
        *active = Active {
            kind: Some(kind),
            child: None,
            job: None,
            cancelled: false,
        };
        drop(active);
        let runner = self.clone();
        output.message(format!("Starting {}", kind.label()));
        let minimize = kind == Kind::Play && config.launch.minimize_while_playing;
        thread::spawn(move || {
            output.note(format!(
                "{} • Shiraz {} • {}",
                kind.label(),
                crate::updater::shown_version(env!("CARGO_PKG_VERSION")),
                base_shown(&command)
            ));
            let result = runner.execute(command, &mut output, minimize);
            if minimize && let Some(window) = output.app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            let mut active = runner.active.lock().unwrap();
            output.status.active = false;
            output.status.cancelled = active.cancelled;
            let message = if active.cancelled {
                if kind == Kind::Play { "Game stopped".into() } else { "Operation canceled".into() }
            } else {
                match result {
                    Ok(report) => match ended(kind, &report) {
                        None if kind == Kind::Shaders => "Prepare Shaders finished".into(),
                        None => format!("{} finished", kind.label()),
                        Some(why) => {
                            output.status.failed = true;
                            why
                        }
                    },
                    Err(error) => {
                        output.status.failed = true;
                        format!("{error:#}")
                    }
                }
            };
            output.note(&message);
            output.message(message);
            *active = Active::default();
        });
        Ok(())
    }

    fn execute(&self, mut command: Command, output: &mut Output, minimize_window: bool) -> Result<RunReport> {
        let mut active = self.active.lock().unwrap();
        ensure!(!active.cancelled, "Operation canceled");
        let mut child = command.spawn().context("Starting the native renderer")?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let job = tree::Job::of(&child);
        if job.is_none() {
            output.note("Stop game ends the start only: Windows did not give the launcher a job object for the game's processes.");
        }
        active.job = job;
        active.child = Some(child);
        drop(active);
        output.message(if output.status.kind == Kind::Play { "Starting Shiraz" } else { "Preparing shaders" });
        let (send, receive) = mpsc::channel();
        let error_send = send.clone();
        thread::spawn(move || read_lines(stdout, "stdout", send));
        thread::spawn(move || read_lines(stderr, "stderr", error_send));
        let mut said = native::Said::default();
        let mut exit = None;
        let mut disconnected = false;
        let mut stop_seen: Option<Instant> = None;
        let mut stop_retried = false;
        while exit.is_none() || !disconnected {
            let mut lines = Vec::new();
            match receive.recv_timeout(Duration::from_millis(60)) {
                Ok(line) => lines.push(line),
                Err(mpsc::RecvTimeoutError::Disconnected) => disconnected = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            for _ in 0..255 {
                match receive.try_recv() {
                    Ok(line) => lines.push(line),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            let mut update = None;
            for line in &lines {
                match said.observe(&line.text) {
                    Some(native::News::Pack(done, total)) => {
                        output.status.percent = None;
                        output.status.done = Some(done);
                        output.status.total = Some(total);
                        update = Some(native::making(done, total));
                    }
                    Some(native::News::Pipelines(far)) => {
                        output.status.done = Some(far.made);
                        output.status.total = Some(far.of);
                        output.status.percent = Some(far.percent);
                        update = Some(native::compiling(&far));
                    }
                    Some(native::News::Started) => {
                        output.status.done = None;
                        output.status.total = None;
                        output.status.percent = None;
                        update = Some("Game running".to_owned());
                        if minimize_window && let Some(window) = output.app.get_webview_window("main") {
                            let _ = window.minimize();
                        }
                    }
                    Some(native::News::Said(text)) => update = Some(text),
                    None => {}
                }
            }
            if !lines.is_empty() {
                output.lines(&lines);
            }
            if let Some(message) = update {
                output.message(message);
            }
            if exit.is_none() {
                exit = self.active.lock().unwrap().child.as_mut().unwrap().try_wait()?;
            }
            let (cancelled, others) = {
                let active = self.active.lock().unwrap();
                (active.cancelled, active.job.as_ref().is_some_and(tree::Job::running))
            };
            // Stop must end the game: if a process of it still runs a few seconds after Stop, the whole tree is ended again.
            if cancelled {
                let since = *stop_seen.get_or_insert_with(|| {
                    output.note("Stop game: ending the game's processes");
                    Instant::now()
                });
                if (exit.is_none() || others) && !stop_retried && since.elapsed() > Duration::from_secs(4) {
                    stop_retried = true;
                    output.note("Stop game: the game was still running 4 seconds after Stop; ending it again");
                    let mut active = self.active.lock().unwrap();
                    if let Some(job) = active.job.as_ref() {
                        job.end();
                    }
                    if let Some(child) = active.child.as_mut() {
                        let _ = child.kill();
                    }
                }
                if exit.is_some() && !others {
                    let last = super::last_lines(&receive, Duration::from_millis(500));
                    if !last.is_empty() {
                        output.lines(&last);
                    }
                    break;
                }
            }
            if disconnected && exit.is_none() {
                thread::sleep(Duration::from_millis(60));
            }
        }
        {
            let mut active = self.active.lock().unwrap();
            active.child = None;
            active.job = None;
        }
        Ok(RunReport { exit: exit.unwrap(), native: said })
    }
}

/// The program a run starts, for the log.
fn base_shown(command: &Command) -> String {
    command.get_program().to_string_lossy().into_owned()
}

/// The game's process tree, as a Windows job object: what the native start starts
/// is in the job too, so Stop game can end all of it.
mod tree {
    use std::process::Child;

    #[cfg(windows)]
    pub struct Job(windows::Win32::Foundation::HANDLE);

    // SAFETY: a job object's handle may be used from any thread.
    #[cfg(windows)]
    unsafe impl Send for Job {}
    // SAFETY: as above.
    #[cfg(windows)]
    unsafe impl Sync for Job {}

    #[cfg(windows)]
    impl Job {
        /// A new job holding `child` (`None` if Windows refuses, as it can
        /// for a process already in a job that allows no nesting).
        pub fn of(child: &Child) -> Option<Job> {
            use std::os::windows::io::AsRawHandle;
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
            // SAFETY: plain creation; the child's handle is live while it is borrowed.
            unsafe {
                let job = Job(CreateJobObjectW(None, windows::core::PCWSTR::null()).ok()?);
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
                Some(job)
            }
        }

        /// Ends every process in the job.
        pub fn end(&self) {
            // SAFETY: our live job handle.
            let _ = unsafe { windows::Win32::System::JobObjects::TerminateJobObject(self.0, 1) };
        }

        /// Whether a process of the job still runs.
        pub fn running(&self) -> bool {
            use windows::Win32::System::JobObjects::{
                JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
                QueryInformationJobObject,
            };
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            // SAFETY: our live job handle and a buffer of the class's size.
            let asked = unsafe {
                QueryInformationJobObject(
                    Some(self.0),
                    JobObjectBasicAccountingInformation,
                    (&raw mut info).cast(),
                    std::mem::size_of_val(&info) as u32,
                    None,
                )
            };
            asked.is_ok() && info.ActiveProcesses > 0
        }
    }

    #[cfg(windows)]
    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: our handle, closed once. Closing it leaves the
            // processes running (no kill-on-close): only Stop ends them.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
        }
    }

    #[cfg(not(windows))]
    pub struct Job;

    #[cfg(not(windows))]
    impl Job {
        pub fn of(_: &Child) -> Option<Job> {
            None
        }
        pub fn end(&self) {}
        pub fn running(&self) -> bool {
            false
        }
    }
}

