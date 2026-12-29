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
}
