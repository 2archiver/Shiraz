//! Where the user's files live: each from its environment variable, else
//! the default.
//!
//! Shiraz keeps its own folder, `%LOCALAPPDATA%\Shiraz` ([`ROOT`]), apart from
//! upstream larp's and vodka's `%LOCALAPPDATA%\larp`: their settings, saves and
//! caches are not read or touched. `SHIRAZ_DATA_DIR` and `SHIRAZ_CACHE_DIR`
//! move them, and `LARP_DATA_DIR` and `LARP_CACHE_DIR` still do where the
//! Shiraz ones are not set.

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
/// the XDG or home cache).
pub fn user_base() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
}

/// `%LOCALAPPDATA%/Shiraz/<name>`.
fn default_dir(name: &str) -> Result<PathBuf> {
    let base = user_base().context("cannot determine a user directory; set SHIRAZ_CACHE_DIR and SHIRAZ_DATA_DIR")?;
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
    #[test]
    fn shiraz_has_its_own_folder() {
        let base = std::path::Path::new("C:/Users/u/AppData/Local");
        assert_eq!(super::in_base(base, "data"), base.join("Shiraz").join("data"));
        assert_eq!(super::in_base(base, "cache"), base.join("Shiraz").join("cache"));
    }
}
