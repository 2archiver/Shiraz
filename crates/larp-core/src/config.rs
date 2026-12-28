//! Where the user's files live: each from its environment variable, else
//! the default.
//!
//! Shiraz keeps its own folder, `%LOCALAPPDATA%\Shiraz` ([`ROOT`]), apart from
//! upstream larp's and vodka's `%LOCALAPPDATA%\larp`: their settings, saves and
//! caches are not read or touched. `SHIRAZ_DATA_DIR` and `SHIRAZ_CACHE_DIR`
//! move them, and `LARP_DATA_DIR` and `LARP_CACHE_DIR` still do where the
//! Shiraz ones are not set.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::policy::ensure_outside_repo;

#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's dump of the title (`LARP_GAME_DIR`).
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data (`LARP_CACHE_DIR`). Always outside the
    /// repository.
    pub cache_dir: PathBuf,
    /// What titles write and must keep, persistent local storage
    /// (`LARP_DATA_DIR`). Never inside the cache, which may be deleted at
    /// any time.
    pub data_dir: PathBuf,
}

impl Config {
    /// Loads configuration from the environment.
    pub fn load() -> Result<Self> {
        let env_path = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let cache_dir = env_path("SHIRAZ_CACHE_DIR")
            .or_else(|| env_path("LARP_CACHE_DIR"))
            .map_or_else(|| default_dir("cache"), Ok)?;
        let data_dir = env_path("SHIRAZ_DATA_DIR")
            .or_else(|| env_path("LARP_DATA_DIR"))
            .map_or_else(|| default_dir("data"), Ok)?;
        Ok(Config { game_dir: env_path("LARP_GAME_DIR"), cache_dir, data_dir })
    }

    /// Sets `LARP_DATA_DIR` and `LARP_CACHE_DIR` to the folders chosen, so the
    /// parts that read those variables directly (stall and pass records,
    /// mouse and keyboard bindings) use Shiraz's folder too.
    ///
    /// # Safety
    /// Call before any other thread exists (it sets environment variables).
    pub unsafe fn publish(&self) {
        // SAFETY: the caller's.
        unsafe {
            std::env::set_var("LARP_DATA_DIR", &self.data_dir);
            std::env::set_var("LARP_CACHE_DIR", &self.cache_dir);
        }
    }

    /// Returns `<cache>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub)
    }

    /// Returns `<data>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub)
    }
}

fn subdir(root: &Path, sub: &str) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// The name of Shiraz's own folder under `%LOCALAPPDATA%`.
pub const ROOT: &str = "Shiraz";

/// The user folder Shiraz's own folder goes in: `%LOCALAPPDATA%` (elsewhere
/// the XDG or home cache). An empty variable counts as unset, since an empty
/// base would put user data in the current working directory (VODKA 0.7.0).
pub fn user_base() -> Option<PathBuf> {
    user_base_from(|key| std::env::var_os(key))
}

fn user_base_from(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |key| var(key).filter(|value: &OsString| !value.is_empty());
    var("LOCALAPPDATA")
        .or_else(|| var("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".cache")))
}

/// `%LOCALAPPDATA%/Shiraz/<name>`. Shiraz leaves out VODKA 0.7.0's portable
/// folders beside the executable: the shader cache stays in one place, the
/// one earlier Shiraz builds filled.
fn default_dir(name: &str) -> Result<PathBuf> {
    default_dir_from(name, |key| std::env::var_os(key))
}

fn default_dir_from(name: &str, var: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let base = user_base_from(var)
        .context("cannot determine a user directory; set SHIRAZ_CACHE_DIR and SHIRAZ_DATA_DIR")?;
    Ok(in_base(&base, name))
}

fn in_base(base: &Path, name: &str) -> PathBuf {
    base.join(ROOT).join(name)
}

/// Upstream larp's and vodka's data folder for a title, `%LOCALAPPDATA%/larp/data/<id>`, for an
/// import the user asks for (it is only read).
pub fn larp_title_data(title: u32) -> Option<PathBuf> {
    user_base().map(|b| b.join("larp").join("data").join(format!("{title:08X}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(vars: &[(&str, &str)]) -> Option<PathBuf> {
        let var = |k: &str| {
            vars.iter()
                .find(|(name, _)| *name == k)
                .map(|(_, v)| OsString::from(v))
        };
        default_dir_from("cache", var).ok()
    }

    #[test]
    fn the_default_directory_is_the_first_base_that_is_set() {
        let all = [
            ("HOME", "/home/u"),
            ("XDG_CACHE_HOME", "/xdg"),
            ("LOCALAPPDATA", "/local"),
        ];
        assert_eq!(
            dir(&all).unwrap(),
            Path::new("/local").join("Shiraz").join("cache")
        );
        assert_eq!(
            dir(&all[..2]).unwrap(),
            Path::new("/xdg").join("Shiraz").join("cache")
        );
        assert_eq!(
            dir(&all[..1]).unwrap(),
            Path::new("/home/u")
                .join(".cache")
                .join("Shiraz")
                .join("cache")
        );
        assert_eq!(dir(&[]), None);
    }

    #[test]
    fn an_empty_base_is_read_as_unset() {
        // An empty value would otherwise make the directory relative to
        // wherever the program was started.
        assert_eq!(
            dir(&[
                ("LOCALAPPDATA", ""),
                ("XDG_CACHE_HOME", ""),
                ("HOME", "/home/u")
            ])
            .unwrap(),
            Path::new("/home/u")
                .join(".cache")
                .join("Shiraz")
                .join("cache")
        );
        assert_eq!(dir(&[("XDG_CACHE_HOME", "")]), None);
        assert_eq!(dir(&[("HOME", "")]), None);
    }

    #[test]
    fn shiraz_has_its_own_folder() {
        let base = std::path::Path::new("C:/Users/u/AppData/Local");
        assert_eq!(super::in_base(base, "data"), base.join("Shiraz").join("data"));
        assert_eq!(super::in_base(base, "cache"), base.join("Shiraz").join("cache"));
    }
}
