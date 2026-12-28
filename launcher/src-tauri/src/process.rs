//! Shiraz 3.7: what the launcher runs. There are two renderers and the launcher's Renderer choice says which ([`Config`]'s
//! `launch.renderer`): the compatibility renderer, 3.5's vodka.exe and the default ([`compat`]), or the native renderer, experimental
//! ([`native_run`]). Play and Prepare Shaders run the chosen one and nothing else: there is no fallback from one to the other.
use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

mod compat;
mod native;
mod native_run;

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
