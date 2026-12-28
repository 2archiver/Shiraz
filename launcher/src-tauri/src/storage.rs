//! Shiraz 2.1: the storage page. How much disk space Shiraz's own folders
//! use, and clearing one of them when the player asks (the launcher asks
//! them to confirm first). Only Shiraz's own places: the shader cache and
//! streaming cache under the cache folder, the launcher's logs, and what an
//! update left behind beside the launcher. Saves, settings, mods and the
//! game itself are never listed or touched, and a folder that is VODKA's
//! (any part of its path named `vodka`) is refused.

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// What the storage page lists, in its order.
pub const PLACES: [&str; 4] = ["shaders", "dstorage", "logs", "leftovers"];

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub id: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub files: u64,
}

/// Where Shiraz keeps each place.
pub struct Roots<'a> {
    pub cache_dir: &'a Path,
    pub base: &'a Path,
    pub launcher_dir: Option<&'a Path>,
}

/// The folders a place covers.
fn folders(id: &str, roots: &Roots) -> Result<Vec<PathBuf>> {
    Ok(match id {
        "shaders" => vec![roots.cache_dir.join("shaders")],
        "dstorage" => vec![roots.cache_dir.join("dstorage")],
        // The launcher's, and the native renderer's beside its program in Shiraz's install folder.
        "logs" => std::iter::once(roots.base.join("logs"))
            .chain(roots.launcher_dir.map(|dir| dir.join("native").join("logs")).filter(|dir| dir.is_dir() && !is_vodkas(dir)))
            .collect(),
        "leftovers" => roots
            .launcher_dir
            .map(crate::updater::leftover_folders)
            .unwrap_or_default(),
        _ => bail!("Unknown storage folder"),
    })
}

fn is_vodkas(path: &Path) -> bool {
    path.components().any(|part| match part {
        Component::Normal(name) => name.to_string_lossy().eq_ignore_ascii_case("vodka"),
        _ => false,
    })
}

/// Size and file count under `path`, never following links.
fn measure(path: &Path) -> (u64, u64) {
    let Ok(meta) = fs::symlink_metadata(path) else { return (0, 0) };
    if meta.is_file() {
        return (meta.len(), 1);
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let Ok(entries) = fs::read_dir(path) else { return (0, 0) };
    entries.flatten().fold((0, 0), |(bytes, files), entry| {
        let (b, f) = measure(&entry.path());
        (bytes + b, files + f)
    })
}

/// How much each place uses now.
pub fn usage(roots: &Roots) -> Vec<Usage> {
    PLACES
        .iter()
        .map(|&id| {
            let folders = folders(id, roots).unwrap_or_default();
            let (bytes, files) = folders.iter().filter(|f| !is_vodkas(f)).map(|f| measure(f)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            let path = match id {
                "leftovers" => roots.launcher_dir.map(Path::to_owned).unwrap_or_default(),
                _ => folders.into_iter().next().unwrap_or_default(),
            };
            Usage { id: id.to_owned(), path, bytes, files }
        })
        .collect()
}

/// Deletes what is in a place (the folder itself stays, so the game and
/// launcher can write there again). Files another program holds open are
/// left. Returns the place's usage afterwards.
pub fn clear(id: &str, roots: &Roots) -> Result<Usage> {
    let folders = folders(id, roots)?;
    for folder in &folders {
        ensure!(!is_vodkas(folder), "{} belongs to VODKA, not Shiraz", folder.display());
    }
    for folder in &folders {
        let Ok(meta) = fs::symlink_metadata(folder) else { continue };
        if id == "leftovers" {
            // The whole leftover folder goes.
            if meta.is_dir() {
                fs::remove_dir_all(folder).with_context(|| format!("Removing {}", folder.display()))?;
            }
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        for entry in fs::read_dir(folder).with_context(|| format!("Reading {}", folder.display()))?.flatten() {
            let path = entry.path();
            let _ = match entry.file_type() {
                Ok(kind) if kind.is_dir() => fs::remove_dir_all(&path),
                _ => fs::remove_file(&path),
            };
        }
    }
    Ok(usage(roots).into_iter().find(|u| u.id == id).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn the_page_measures_and_clears_only_shirazs_own_places() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("Shiraz").join("cache");
        let base = temp.path().join("Shiraz");
        write(&cache.join("shaders").join("a.bin"), 100);
        write(&cache.join("shaders").join("sub").join("b.bin"), 50);
        write(&cache.join("dstorage").join("c.bin"), 10);
        write(&base.join("logs").join("launcher.log"), 7);
        write(&base.join("saves").join("save.dat"), 9);
        let roots = Roots { cache_dir: &cache, base: &base, launcher_dir: None };
        let used = usage(&roots);
        assert_eq!(used.iter().map(|u| (u.id.as_str(), u.bytes, u.files)).collect::<Vec<_>>(), [
            ("shaders", 150, 2),
            ("dstorage", 10, 1),
            ("logs", 7, 1),
            ("leftovers", 0, 0),
        ]);
        let after = clear("shaders", &roots).unwrap();
        assert_eq!((after.bytes, after.files), (0, 0));
        assert!(cache.join("shaders").is_dir());
        assert!(cache.join("dstorage").join("c.bin").is_file());
        assert!(base.join("saves").join("save.dat").is_file());
        assert!(clear("saves", &roots).is_err());

        // The native renderer's logs lie where Shiraz is installed, which is not where the launcher keeps its own; what else is there stays.
        let install = temp.path().join("games 2.0").join("shiraz-win64");
        write(&install.join("native").join("logs").join("native.log"), 20);
        write(&install.join("native").join("render.pack"), 30);
        let roots = Roots { cache_dir: &cache, base: &base, launcher_dir: Some(&install) };
        let logs = usage(&roots).into_iter().find(|u| u.id == "logs").unwrap();
        assert_eq!((logs.path, logs.bytes, logs.files), (base.join("logs"), 27, 2));
        assert_eq!(clear("logs", &roots).unwrap().bytes, 0);
        assert!(install.join("native").join("render.pack").is_file());
    }

    #[test]
    fn a_vodka_folder_is_never_cleared() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("VODKA").join("cache");
        write(&cache.join("shaders").join("a.bin"), 5);
        let roots = Roots { cache_dir: &cache, base: temp.path(), launcher_dir: None };
        assert!(clear("shaders", &roots).is_err());
        assert!(cache.join("shaders").join("a.bin").is_file());
        assert_eq!(usage(&roots)[0].bytes, 0);
    }
}
