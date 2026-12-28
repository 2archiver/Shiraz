//! The saves, the game's kept storage and the in-game settings of Shiraz's other renderer, copied once into the native renderer's folder before its
//! first start. The originals are only read: Shiraz 3.5 and the other renderer keep playing from them as before.
//!
//! Both keep a save the same way (`crates/larp-hle/src/modules/xgamesave.rs`, `native/crates/darner-pc/src/system/saves.rs`):
//! `<data>\7952987A\saves\<user>\<config>\<name>~<hash>\v<N>\{manifest, blobs}`, with `storage\` and `settings.ini` beside `saves\`. Of each save only
//! the newest `v<N>` is copied, without what was half written (`*.new`) or given up (`*.gone`), and as files of their own (the other renderer links
//! unchanged blobs of one version to the one before).
//!
//! Where the native folder has saves or storage of its own already, nothing is copied over them. Everything is copied into `import.part` first and
//! put in place only when whole, and a note says that it was done, so it is done once.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The title's folder in both.
pub const TITLE: &str = "7952987A";
/// Says that the copy was made, and from where.
const DONE: &str = "imported.txt";
const PART: &str = "import.part";

/// What was copied, for the start's line.
#[derive(Debug, Default, PartialEq)]
pub struct Copied {
    pub saves: usize,
    pub storage: bool,
    pub settings: bool,
}

/// Copies from `from` (the other renderer's data folder) into `to` (the native renderer's), each the folder that holds [`TITLE`]. `None`: done before,
/// or nothing there to copy.
pub fn once(from: &Path, to: &Path) -> Result<Option<Copied>> {
    let (from, to) = (from.join(TITLE), to.join(TITLE));
    if to.join(DONE).is_file() || !from.is_dir() || same(&from, &to) {
        return Ok(None);
    }
    std::fs::create_dir_all(&to).with_context(|| format!("making {}", to.display()))?;
    let part = to.join(PART);
    // (What a start that was stopped left there is made again.)
    let _ = std::fs::remove_dir_all(&part);
    let mut copied = Copied::default();
    for (name, newest) in [("saves", true), ("storage", false)] {
        let (source, there) = (from.join(name), to.join(name));
        if !source.is_dir() || has_any(&there) {
            continue;
        }
        let count = copy_tree(&source, &part.join(name), newest)
            .with_context(|| format!("copying {}", source.display()))?;
        if count == 0 {
            continue;
        }
        // (An empty one the program made stands in the way.)
        if there.is_dir() {
            std::fs::remove_dir(&there)
                .with_context(|| format!("{} is not empty", there.display()))?;
        }
        std::fs::rename(part.join(name), &there)
            .with_context(|| format!("putting {} in place", there.display()))?;
        match name {
            "saves" => copied.saves = saves_in(&there),
            _ => copied.storage = true,
        }
    }
    let settings = to.join("settings.ini");
    if !settings.exists() && from.join("settings.ini").is_file() {
        std::fs::copy(from.join("settings.ini"), &settings).context("copying settings.ini")?;
        copied.settings = true;
    }
    let _ = std::fs::remove_dir_all(&part);
    std::fs::write(
        to.join(DONE),
        format!("copied once from {}\n{copied:?}\n", from.display()),
    )
    .context("writing the note of the copy")?;
    Ok(Some(copied))
}

fn same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn has_any(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// `v<N>`: its number.
fn version(name: &str) -> Option<u64> {
    name.strip_prefix('v')?.parse().ok()
}

fn left_out(name: &str) -> bool {
    name.ends_with(".new") || name.ends_with(".gone") || name.ends_with(".part")
}

/// Copies `from` into `to`, as real files, leaving out links. `newest`: of folders named `v<N>` side by side only the highest. The files copied.
fn copy_tree(from: &Path, to: &Path, newest: bool) -> Result<usize> {
    let mut entries: Vec<(String, PathBuf, std::fs::FileType)> = Vec::new();
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if left_out(&name) {
            continue;
        }
        entries.push((name, entry.path(), entry.file_type()?));
    }
    let highest = newest
        .then(|| {
            entries
                .iter()
                .filter(|e| e.2.is_dir())
                .filter_map(|e| version(&e.0))
                .max()
        })
        .flatten();
    let mut count = 0;
    for (name, path, kind) in entries {
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if highest.is_some() && version(&name).is_some_and(|n| Some(n) != highest) {
                continue;
            }
            count += copy_tree(&path, &to.join(&name), newest)?;
        } else if kind.is_file() {
            std::fs::create_dir_all(to)?;
            std::fs::copy(&path, to.join(&name))
                .with_context(|| format!("copying {}", path.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

/// How many saves (folders with a `manifest`) are in `folder`.
fn saves_in(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|k| k.is_dir()))
        .map(|e| {
            if e.path().join("manifest").is_file() {
                1
            } else {
                saves_in(&e.path())
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("shiraz-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        at
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_newest_version_of_each_save_is_copied_once_and_the_originals_stay() {
        let at = scratch("once");
        let (old, new) = (at.join("old"), at.join("new"));
        let slot = old
            .join(TITLE)
            .join("saves/0009000000000001/cfg/Story~00ff");
        write(slot.join("v1/manifest"), "one");
        write(slot.join("v2/manifest"), "two");
        write(slot.join("v2/0"), "blob");
        write(slot.join("v3.new/manifest"), "half");
        write(old.join(TITLE).join("storage/profile"), "kept");
        write(old.join(TITLE).join("settings.ini"), "upscaler = fsr\n");
        let copied = once(&old, &new).unwrap().unwrap();
        assert_eq!(
            copied,
            Copied {
                saves: 1,
                storage: true,
                settings: true
            }
        );
        let there = new
            .join(TITLE)
            .join("saves/0009000000000001/cfg/Story~00ff");
        assert_eq!(
            std::fs::read_to_string(there.join("v2/manifest")).unwrap(),
            "two"
        );
        assert!(
            there.join("v2/0").is_file()
                && !there.join("v1").exists()
                && !there.join("v3.new").exists()
        );
        assert_eq!(
            std::fs::read_to_string(new.join(TITLE).join("storage/profile")).unwrap(),
            "kept"
        );
        assert!(!new.join(TITLE).join(PART).exists());
        // The originals are as they were.
        assert!(slot.join("v1/manifest").is_file() && slot.join("v3.new/manifest").is_file());
        // Once only.
        write(slot.join("v4/manifest"), "four");
        assert_eq!(once(&old, &new).unwrap(), None);
        assert!(!there.join("v4").exists());
        let _ = std::fs::remove_dir_all(&at);
    }

    #[test]
    fn saves_of_the_native_renderer_are_never_written_over() {
        let at = scratch("never");
        let (old, new) = (at.join("old"), at.join("new"));
        write(old.join(TITLE).join("saves/u/c/A~1/v1/manifest"), "old");
        write(new.join(TITLE).join("saves/u/c/A~1/v1/manifest"), "native");
        write(new.join(TITLE).join("settings.ini"), "native");
        write(old.join(TITLE).join("settings.ini"), "old");
        let copied = once(&old, &new).unwrap().unwrap();
        assert_eq!(copied, Copied::default());
        assert_eq!(
            std::fs::read_to_string(new.join(TITLE).join("saves/u/c/A~1/v1/manifest")).unwrap(),
            "native"
        );
        assert_eq!(
            std::fs::read_to_string(new.join(TITLE).join("settings.ini")).unwrap(),
            "native"
        );
        let _ = std::fs::remove_dir_all(&at);
    }

    #[test]
    fn nothing_to_copy_writes_nothing() {
        let at = scratch("nothing");
        assert_eq!(once(&at.join("old"), &at.join("new")).unwrap(), None);
        assert!(!at.join("new").exists());
        // An empty folder the program made is taken for none.
        write(
            at.join("old").join(TITLE).join("saves/u/c/A~1/v7/manifest"),
            "x",
        );
        std::fs::create_dir_all(at.join("new").join(TITLE).join("saves")).unwrap();
        assert_eq!(
            once(&at.join("old"), &at.join("new"))
                .unwrap()
                .unwrap()
                .saves,
            1
        );
        let _ = std::fs::remove_dir_all(&at);
    }
}
