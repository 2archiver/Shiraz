//! Shiraz 3.7: what the launcher runs. There are two renderers and the launcher's Renderer choice says which ([`Config`]'s
//! `launch.renderer`): the compatibility renderer, 3.5's vodka.exe and the default ([`compat`]), or the native renderer, experimental
//! ([`native_run`]). Play and Prepare Shaders run the chosen one and nothing else: there is no fallback from one to the other.
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::Receiver,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

mod closing;
mod compat;
mod native;
mod native_run;

/// A line of a run's output as the launcher's page gets it: with when it came, for the page may show it later.
#[derive(Clone, Serialize)]
struct Stamped<'a, L> {
    #[serde(flatten)]
    line: &'a L,
    /// Milliseconds since 1970.
    at: u64,
}

fn stamped<L>(lines: &[L]) -> Vec<Stamped<'_, L>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    lines.iter().map(|line| Stamped { line, at: now }).collect()
}

use crate::private;

#[path = "../../../crates/larp-core/src/small_log.rs"]
mod small_log;

/// logs\launcher.log, where the output of every run goes. It stays under its limit, also the large one that versions before 3.9 left, and says once a
/// minute how far a long step is, not for every bit of it.
struct RunLog {
    file: small_log::SmallLog,
    steps: small_log::Steps,
}

impl RunLog {
    /// `logs`: the folder.
    fn open(logs: &Path) -> std::io::Result<RunLog> {
        // (Versions from 2.8 to 3.8 put a launcher.log past 64 MB aside under this name.)
        let old = logs.join("launcher.old.log");
        if std::fs::metadata(&old).is_ok_and(|m| m.len() > small_log::LIMIT) {
            let _ = small_log::SmallLog::open(&old);
        }
        Ok(RunLog { file: small_log::SmallLog::open(&logs.join("launcher.log"))?, steps: small_log::Steps::default() })
    }

    fn line(&mut self, source: &str, text: &str) {
        let line = format!("[{source}] {text}\n");
        for line in self.steps.of(&line, is_step(text), Instant::now()).into_iter().flatten() {
            let _ = std::io::Write::write_all(&mut self.file, line.as_bytes());
        }
    }
}

/// Whether this line only says how far a long step is: `PROGRESS 5/20` and `programs 5 translated of 20` (Default), `pack 5 20` and
/// `pipelines 5 20 …` (Native).
fn is_step(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let number = |w: &str| w.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'/' | b'.' | b'-'));
    match words.next() {
        Some("PROGRESS" | "pack" | "pipelines") => words.next().is_some_and(number) && words.all(number),
        Some("programs") => words.next().is_some_and(number) && words.next() == Some("translated"),
        _ => false,
    }
}

/// The ways to Shiraz's folder and to the game's stay out of the logs, wherever the launcher itself lies.
pub fn keep_private(config: &Config) {
    private::also(&config.paths.game_dir, private::GAME);
    if let Some(folder) = config.paths.larp_exe.parent() {
        private::also(folder, private::SHIRAZ);
    }
    private::also(&native_root(config), private::SHIRAZ);
}

/// Takes the names out of the logs and crash reports versions before 4.1 left, once at a start of the launcher and beside it. How many had some.
pub fn clean_old_logs(config: &Config, base: &Path) -> usize {
    let (root, data) = (native_root(config), &config.paths.data_dir);
    let mut folders = vec![base.join("logs"), root.join("logs"), root.join("native").join("logs"), data.clone(), data.join("7952987A")];
    if let Some(home) = std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Shiraz").join("native")) {
        folders.extend([home.join("logs"), home.join("data"), home.join("data").join("7952987A")]);
    }
    private::clean_folders(&folders.iter().map(PathBuf::as_path).collect::<Vec<_>>())
}

/// What a run that was stopped had still said: all that is on its way when its processes have ended, for `patience` at the most (a program that is
/// not the run's may hold its output open).
fn last_lines<L>(from: &Receiver<L>, patience: Duration) -> Vec<L> {
    let until = Instant::now() + patience;
    std::iter::from_fn(|| from.recv_timeout(until.saturating_duration_since(Instant::now())).ok()).collect()
}

pub(crate) use compat::run_nvprofile_elevated;

use crate::config::{self, Config};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Play,
    Shaders,
    Profile,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Shaders => "Prepare Shaders",
            Self::Profile => "NVIDIA Shader Profile",
        }
    }
}

/// The two renderers' runners; at most one of them runs at a time.
#[derive(Clone, Default)]
pub struct Runner {
    compat: compat::Runner,
    native: native_run::Runner,
}

pub fn command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// The folder an executable of Shiraz's is in.
pub fn runtime_dir(exe: &Path) -> Result<PathBuf> {
    config::validate_path("larpExe", exe)?;
    Ok(exe
        .parent()
        .context("The executable needs a parent directory")?
        .to_owned())
}

/// The folder the native renderer's `native` folder is in: Shiraz's install folder ([`native::install_folder`]).
pub fn native_root(config: &Config) -> PathBuf {
    let launcher = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
    native::install_folder(launcher.as_deref(), &config.paths.larp_exe)
}

/// Whether the launcher finds and starts both renderers from where it lies, with its settings in `base`, another folder, as in every normal
/// install (scripts/tests/start-from-zip.ps1 asks it of the zip itself). The native start is really run, on `base`, a folder with no game in it:
/// it must answer that it can't read the game there.
pub fn check_install(base: &Path) -> Result<String> {
    let mut config = Config::initial(base);
    config.paths.game_dir = base.to_owned();
    let vodka = config.paths.larp_exe.clone();
    ensure!(vodka.is_file(), "no vodka.exe found from the launcher's folder");
    let root = native_root(&config);
    ensure!(vodka.parent() == Some(root.as_path()), "vodka.exe is {}, but the native renderer is looked for in {}", vodka.display(), root.display());
    let mut start = native::command(&root, &config, true)?;
    let program = start.get_program().to_string_lossy().into_owned();
    let out = start.output().with_context(|| format!("starting {program}"))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut said = native::Said::default();
    for line in text.lines() {
        said.observe(line);
    }
    let why = said.cannot(out.status.code()).with_context(|| format!("{program} ended with {} and said: {text}", out.status))?;
    ensure!(why.contains("game_scarlett_master.exe"), "{program} said: {why}");
    Ok(format!("vodka.exe: {}\nnative renderer: {program}\nit said: {why}\n", vodka.display()))
}

/// Whether the chosen renderer is the native one.
fn native_chosen(config: &Config) -> bool {
    config.launch.renderer == config::NATIVE
}

impl Runner {
    pub fn busy(&self) -> bool {
        self.compat.busy() || self.native.busy()
    }

    pub fn stop(&self) -> Result<()> {
        if self.native.busy() { self.native.stop() } else { self.compat.stop() }
    }

    /// Ends the run at once (also when the launcher's window closes).
    pub fn end_now(&self) -> Result<()> {
        let first = self.compat.end_now();
        let second = self.native.end_now();
        first.and(second)
    }

    pub fn start(&self, app: AppHandle, base: &Path, config: Config, kind: Kind) -> Result<()> {
        ensure!(!self.busy(), "An operation is already running");
        if native_chosen(&config) {
            self.native.start(app, base, config, kind)
        } else {
            self.compat.start(app, base, config, kind)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn the_log_says_how_far_a_long_step_is_once_a_minute_and_stays_small() {
        for step in ["PROGRESS 5/20", "PROGRESS 5/20 12.5", "programs 5 translated of 20 left", "pack 5 20", "pipelines 5 20 1200 44 9"] {
            assert!(is_step(step), "{step}");
        }
        for other in ["", "pack", "pack made", "programs", "pipelines: 5 made", "shiraz-native ready", "programs 5 left out"] {
            assert!(!is_step(other), "{other}");
        }
        let logs = std::env::temp_dir().join(format!("shiraz-run-log-{}", std::process::id()));
        std::fs::create_dir_all(&logs).unwrap();
        // As 3.8 left it: 31 MB, and an old one beside it.
        let old = "[stderr] a line of a run long ago, as long as they are\n".repeat(600_000);
        std::fs::write(logs.join("launcher.log"), &old).unwrap();
        std::fs::write(logs.join("launcher.old.log"), &old).unwrap();
        assert!(old.len() > 30 << 20);
        let mut log = RunLog::open(&logs).unwrap();
        (1..=5000).for_each(|n| log.line("stdout", &format!("pack {n} 5000")));
        log.line("launcher", "over");
        let text = std::fs::read_to_string(logs.join("launcher.log")).unwrap();
        assert!(text.ends_with("long as they are\n[stdout] pack 1 5000\n[stdout] pack 5000 5000\n[launcher] over\n"), "{}", &text[text.len() - 300..]);
        for name in ["launcher.log", "launcher.old.log"] {
            assert!(std::fs::metadata(logs.join(name)).unwrap().len() < 10 << 20, "{name}");
        }
        drop(log);
        std::fs::remove_dir_all(&logs).unwrap();
    }

    #[test]
    fn a_stopped_run_keeps_what_it_had_still_said() {
        let (send, receive) = mpsc::channel();
        let hand = std::thread::spawn(move || {
            for n in 0..300 {
                send.send(n).unwrap();
            }
            std::thread::sleep(Duration::from_millis(40));
            send.send(300).unwrap();
        });
        assert_eq!(last_lines(&receive, Duration::from_secs(20)), (0..=300).collect::<Vec<_>>());
        hand.join().unwrap();
        // Somebody holds the other end open: not for long.
        let (_held, receive) = mpsc::channel::<u8>();
        let began = Instant::now();
        assert!(last_lines(&receive, Duration::from_millis(50)).is_empty());
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_line_goes_to_the_page_with_its_time() {
        #[derive(Serialize)]
        struct Line {
            source: &'static str,
            text: String,
        }
        let lines = [Line { source: "stdout", text: "shiraz-native ready".into() }];
        let said = serde_json::to_value(stamped(&lines)).unwrap();
        assert_eq!(said[0]["source"], "stdout");
        assert_eq!(said[0]["text"], "shiraz-native ready");
        assert!(said[0]["at"].as_u64().unwrap() > 1_700_000_000_000);
    }

    #[test]
    fn no_name_goes_into_the_log_or_stays_in_an_old_one() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("Ottoline");
        let logs = base.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("launcher.log"), "[stderr] data=C:\\Users\\Bartholomew\\x\n").unwrap();
        let mut config = Config::initial(&base);
        config.paths.game_dir = PathBuf::from(r"D:\Ottoline\games\game");
        config.paths.larp_exe = PathBuf::from(r"E:\Ottoline 9.9\shiraz-win64\vodka.exe");
        keep_private(&config);
        let mut log = RunLog::open(&logs).unwrap();
        log.line("stderr", r"file=E:\Ottoline 9.9\shiraz-win64\D3D12\a.dll game=D:\Ottoline\games\game\b.rpf at C:\Users\BARTHO~1\c");
        drop(log);
        crate::pcsetup::note_in_log(&base, r"C:\Users\Bartholomew\d");
        assert_eq!(
            std::fs::read_to_string(logs.join("launcher.log")).unwrap(),
            "[stderr] data=C:\\Users\\<users>\\x\n[stderr] file=E:\\<shiraz>\\D3D12\\a.dll game=D:\\<game>\\b.rpf at C:\\Users\\<users>\\c\n[launcher] C:\\Users\\<users>\\d\n"
        );
        let old = logs.join("launcher.old.log");
        std::fs::write(&old, "C:\\Users\\Bartholomew\\x\n").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(9000);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(long_ago).unwrap();
        assert!(clean_old_logs(&config, &base) >= 1);
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "C:\\Users\\<users>\\x\n");
    }
}
