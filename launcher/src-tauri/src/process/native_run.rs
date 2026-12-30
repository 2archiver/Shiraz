//! Shiraz 3.7: the native renderer, the experimental one, and how the launcher runs it. Play starts `native\shiraz-native-start.exe`
//! (native/apps/start/README.md); Prepare Shaders has it make its shader pack and the game's PC program and play nothing. Where it cannot start
//! on a PC the launcher says why and starts nothing else: the compatibility renderer ([`super::compat`]) runs only when it is the one chosen.
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Child, Command, ExitStatus},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::closing::{self, Act, Closing, Tree};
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
    tree: Option<Arc<Tree>>,
    cancelled: bool,
    /// When Stop was pressed, and whether its time for saves is over (or it was pressed again).
    pressed: Option<Instant>,
    now_or_never: bool,
    /// The event on which the game is asked to close (`SHIRAZ_STOP_EVENT`); taken by the first Stop.
    stop_event: Option<String>,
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
    log: super::RunLog,
    status: Status,
}

impl Output {
    fn message(&mut self, message: impl Into<String>) {
        self.status.message = message.into();
        let _ = self.app.emit("process-status", &self.status);
    }

    fn lines(&mut self, lines: &[Line]) {
        // (The page's Copy button gives them on as well.)
        let lines: Vec<Line> = lines.iter().map(|l| Line { source: l.source, text: crate::private::text(&l.text).into_owned() }).collect();
        for line in &lines {
            self.log.line(line.source, &line.text);
        }
        let _ = self.app.emit("process-log", super::stamped(&lines));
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

    /// Stop: the run counts as stopped from here on, and the thread that follows it does the rest ([`super::closing`]). The game is asked to close and
    /// gets a moment for its saves; a second press does not wait for that. Returns at once.
    pub fn stop(&self) -> Result<()> {
        let event = {
            let mut active = self.active.lock().unwrap();
            if active.kind.is_none() {
                return Ok(());
            }
            active.cancelled = true;
            let first = active.pressed.is_none();
            active.pressed.get_or_insert_with(Instant::now);
            let event = active.stop_event.take().filter(|_| first && active.child.is_some());
            active.now_or_never |= event.is_none();
            event.zip(active.pressed)
        };
        if let Some((name, pressed)) = event {
            let runner = self.clone();
            thread::spawn(move || {
                closing::ask_to_close(&name, closing::SAVES);
                let mut active = runner.active.lock().unwrap();
                // (It may be over, and the next run have begun.)
                if active.pressed == Some(pressed) {
                    active.now_or_never = true;
                }
            });
        }
        Ok(())
    }

    /// Ends the run at once (also when the launcher's window closes).
    pub fn end_now(&self) -> Result<()> {
        let tree = {
            let mut active = self.active.lock().unwrap();
            if active.kind.is_none() {
                return Ok(());
            }
            active.cancelled = true;
            active.now_or_never = true;
            active.pressed.get_or_insert_with(Instant::now);
            if let Some(child) = active.child.as_mut() {
                let _ = child.kill();
            }
            active.tree.clone()
        };
        if let Some(tree) = tree {
            tree.end();
        }
        Ok(())
    }

    /// `base`: the launcher's own folder for its settings and logs, which is not where Shiraz is installed (`native::install_folder`).
    pub fn start(&self, app: AppHandle, base: &Path, config: Config, kind: Kind) -> Result<()> {
        ensure!(kind != Kind::Profile, "The NVIDIA shader profile is the compatibility renderer's; the native renderer needs none.");
        let mut active = self.active.lock().unwrap();
        ensure!(active.kind.is_none(), "An operation is already running");
        config.validate()?;
        super::keep_private(&config);
        let mut command = native::command(&super::native_root(&config), &config, kind == Kind::Shaders)?;
        let stop_event = (kind == Kind::Play).then(closing::new_stop_event_name);
        if let Some(name) = &stop_event {
            command.env(closing::STOP_EVENT, name);
        }
        let logs = base.join("logs");
        fs::create_dir_all(&logs)?;
        let log = super::RunLog::open(&logs)?;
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
            tree: None,
            cancelled: false,
            pressed: None,
            now_or_never: false,
            stop_event,
        };
        drop(active);
        let saves_line = config.saves_line.clone();
        let flow_picked = config.flow_picked && kind == Kind::Play && !config.launch.benchmark;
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
            if let Some(line) = saves_line {
                output.note(line);
            }
            if flow_picked {
                output.note("frame generation: none in this run. Optical flow is picked, which only the Default renderer has.".to_owned());
            }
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
        // (The start, and what it starts from its own folder.)
        let start = Path::new(command.get_program());
        let programs = ["shiraz-game.exe", "shiraz-native.exe"].map(|name| start.with_file_name(name)).into_iter().chain([start.to_owned()]).collect();
        let since = SystemTime::now();
        let mut child = command.spawn().context("Starting the native renderer")?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let tree = Tree::of(&child, programs, since);
        if !tree.whole() {
            output.note("Windows did not give the launcher a job object for the game's processes: Stop finds them by where they lie.");
        }
        active.tree = Some(Arc::new(tree));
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
        let mut closing = Closing::default();
        // (Stopped: until no process is left, also when nobody holds the output open any more. A game that is being closed is no longer heard of long
        // before Windows is through with it.)
        let mut left_of_it = false;
        while exit.is_none() || !disconnected || left_of_it {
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
            if let Some(message) = update.filter(|_| self.active.lock().unwrap().pressed.is_none()) {
                output.message(message);
            }
            if exit.is_none() {
                exit = self.active.lock().unwrap().child.as_mut().unwrap().try_wait()?;
            }
            let (tree, stopped) = {
                let active = self.active.lock().unwrap();
                (active.tree.clone(), active.cancelled.then(|| (active.pressed.unwrap_or_else(Instant::now), active.now_or_never)))
            };
            let mut others = tree.as_ref().is_some_and(|tree| tree.running());
            // Stop is over when no process of the game is left, and not before.
            if let Some(((pressed, now_or_never), tree)) = stopped.zip(tree.as_ref()) {
                let left = tree.left();
                others |= !left.is_empty();
                for act in closing.turn(Instant::now(), pressed, now_or_never, &left) {
                    match act {
                        Act::Hide => tree.hide(),
                        Act::End => tree.end(),
                        Act::Note(text) => output.note(text),
                        Act::Message(text) => output.message(text),
                    }
                }
            }
            let cancelled = stopped.is_some();
            left_of_it = cancelled && others;
            if cancelled {
                if exit.is_some() && !others {
                    let last = super::last_lines(&receive, Duration::from_millis(500));
                    if !last.is_empty() {
                        output.lines(&last);
                    }
                    if let Some(line) = closing.over(Instant::now()) {
                        output.note(line);
                    }
                    break;
                }
            }
            if disconnected && (exit.is_none() || left_of_it) {
                thread::sleep(Duration::from_millis(60));
            }
        }
        {
            let mut active = self.active.lock().unwrap();
            active.child = None;
            active.tree = None;
        }
        Ok(RunReport { exit: exit.unwrap(), native: said })
    }
}

/// The program a run starts, for the log.
fn base_shown(command: &Command) -> String {
    command.get_program().to_string_lossy().into_owned()
}


