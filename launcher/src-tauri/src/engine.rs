//! Shiraz: which Shiraz the `vodka.exe` is that the launcher starts.
//!
//! An installed launcher keeps its settings in `%APPDATA%`, the path of its `vodka.exe` among them. Whoever unzipped a new Shiraz into another folder and
//! kept the old one had the new launcher start the old game program from then on, and the updater refused, for that is not its own folder: a tester's log
//! had the launchers of 3.8, 3.9 and 4.0 start 3.5's program 34 times (12-30). So a launcher with a newer one beside it takes that one, and says so.
use std::path::{Path, PathBuf};

use crate::config::Paths;
use crate::updater::{is_newer, shown_version};

/// The version a Shiraz program says it is (`apps/larp/build.rs` writes it into the file, since 3.2). None: it is no Shiraz, as VODKA's own `vodka.exe`,
/// or an older one, or cannot be read.
pub fn version(exe: &Path) -> Option<String> {
    let [name, version] = said(exe)?;
    (name == "Shiraz" && version.starts_with(|c: char| c.is_ascii_digit())).then_some(version)
}

/// The product's name and version in the program's own words.
#[cfg(windows)]
fn said(exe: &Path) -> Option<[String; 2]> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows::core::HSTRING;
    let exe = HSTRING::from(exe.as_os_str());
    // SAFETY: the block is as long as Windows said, and what is found in it is copied while it is there.
    unsafe {
        let mut block = vec![0u8; GetFileVersionInfoSizeW(&exe, None) as usize];
        if block.is_empty() {
            return None;
        }
        GetFileVersionInfoW(&exe, None, block.len() as u32, block.as_mut_ptr().cast()).ok()?;
        let word = |key: &str| {
            let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
            let key = HSTRING::from(format!(r"\StringFileInfo\040904b0\{key}"));
            if !VerQueryValueW(block.as_ptr().cast(), &key, &mut at, &mut len).as_bool() || at.is_null() {
                return None;
            }
            let words = std::slice::from_raw_parts(at.cast::<u16>(), len as usize);
            Some(String::from_utf16_lossy(words).trim_end_matches('\0').to_owned())
        };
        Some([word("ProductName")?, word("ProductVersion")?])
    }
}

#[cfg(not(windows))]
fn said(_exe: &Path) -> Option<[String; 2]> {
    None
}

/// Has the launcher in the folder `beside` start the `vodka.exe` there where the chosen one is an older Shiraz. What to tell the player then. One that is
/// as new or newer stays, and so does everything that does not say it is Shiraz.
pub fn takes_its_own(paths: &mut Paths, beside: Option<&Path>, version: &dyn Fn(&Path) -> Option<String>) -> Option<String> {
    let own = beside?.join("vodka.exe");
    let same = |a: &Path, b: &Path| a == b || a.canonicalize().ok().is_some_and(|a| b.canonicalize().is_ok_and(|b| a == b));
    if !own.is_file() || same(&own, &paths.larp_exe) {
        return None;
    }
    let (old, new) = (version(&paths.larp_exe)?, version(&own)?);
    if !is_newer(&old, &new) {
        return None;
    }
    let before: PathBuf = std::mem::replace(&mut paths.larp_exe, own);
    let folder = before.parent().unwrap_or(&before);
    // (Mods beside a program are that program's. Nobody moves a player's files unasked.)
    let mods = folder.join("mods");
    let has_mods = std::fs::read_dir(&mods).is_ok_and(|mut some| some.next().is_some());
    let mods = if has_mods { format!(" Your mods are still in {}: move them to the new folder to keep using them.", mods.display()) } else { String::new() };
    Some(format!(
        "Shiraz was still starting version {} from {}. It now starts version {}, the one in this launcher's own folder. Your saves and settings stay the same.{mods}",
        shown_version(&old),
        folder.display(),
        shown_version(&new)
    ))
}

/// What is wrong where the launcher of version `launcher` starts a Shiraz of another version.
pub fn other_version(launcher: &str, exe: &Path, version: &dyn Fn(&Path) -> Option<String>) -> Option<String> {
    let engine = shown_version(&version(exe)?);
    let launcher = shown_version(launcher);
    (engine != launcher).then(|| {
        format!(
            "This launcher is Shiraz {launcher}, but the game program it starts is Shiraz {engine} ({}). Extract the whole shiraz-win64.zip into one folder, open the launcher there, and choose the vodka.exe beside it in Settings.",
            exe.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Two folders with a program each, which says what is written in it.
    fn folders(old: &str, new: &str) -> (tempfile::TempDir, Paths, PathBuf) {
        let all = tempfile::tempdir().unwrap();
        let [before, now] = ["New folder (3)", "shiraz 4"].map(|name| all.path().join(name));
        for (folder, says) in [(&before, old), (&now, new)] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("vodka.exe"), says).unwrap();
        }
        let paths = Paths { larp_exe: before.join("vodka.exe"), ..Paths::default() };
        (all, paths, now)
    }

    fn says(exe: &Path) -> Option<String> {
        fs::read_to_string(exe).ok().filter(|version| version != "VODKA")
    }

    #[test]
    fn a_launcher_takes_the_newer_program_beside_it_and_says_so_once() {
        let (_all, mut paths, now) = folders("3.5", "4.0");
        let told = takes_its_own(&mut paths, Some(&now), &says).unwrap();
        assert_eq!(paths.larp_exe, now.join("vodka.exe"));
        assert!(told.contains("version 3.5 from") && told.contains("New folder (3)") && told.contains("version 4.0") && !told.contains("mods"), "{told}");
        assert_eq!(takes_its_own(&mut paths, Some(&now), &says), None);
    }

    #[test]
    fn mods_in_the_old_folder_are_named_and_left_there() {
        let (_all, mut paths, now) = folders("3.9", "4.0");
        let mods = paths.larp_exe.with_file_name("mods");
        fs::create_dir(&mods).unwrap();
        fs::write(mods.join("one.dll"), []).unwrap();
        assert!(takes_its_own(&mut paths, Some(&now), &says).unwrap().contains("Your mods are still in"));
        assert!(mods.join("one.dll").is_file());
    }

    #[test]
    fn what_the_player_chose_stays_unless_it_is_an_older_shiraz() {
        // As new, newer, somebody else's, and a program beside the launcher that does not say what it is.
        for (chosen, own) in [("4.0", "4.0"), ("4.1", "4.0"), ("4.0", "4.0.0"), ("VODKA", "4.0"), ("3.5", "VODKA")] {
            let (_all, mut paths, now) = folders(chosen, own);
            let before = paths.larp_exe.clone();
            assert_eq!(takes_its_own(&mut paths, Some(&now), &says), None, "{chosen} and {own}");
            assert_eq!(paths.larp_exe, before);
        }
        // None beside the launcher.
        let (all, mut paths, _) = folders("3.5", "4.0");
        assert_eq!(takes_its_own(&mut paths, Some(all.path()), &says), None);
        assert_eq!(takes_its_own(&mut paths, None, &says), None);
    }

    #[test]
    fn a_program_of_another_version_is_named() {
        let (_all, paths, _) = folders("3.5", "4.0");
        let told = other_version("4.0.0", &paths.larp_exe, &says).unwrap();
        assert!(told.starts_with("This launcher is Shiraz 4.0, but the game program it starts is Shiraz 3.5 ("), "{told}");
        assert_eq!(other_version("3.5.0", &paths.larp_exe, &says), None);
        fs::write(&paths.larp_exe, "VODKA").unwrap();
        assert_eq!(other_version("4.0.0", &paths.larp_exe, &says), None);
    }

    /// Windows' own programs say who they are, in other words than Shiraz; a file that is no program says nothing.
    #[cfg(windows)]
    #[test]
    fn only_shiraz_says_that_it_is_shiraz() {
        let notepad = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("cmd.exe");
        assert!(said(&notepad).is_some_and(|[name, version]| name.contains("Microsoft") && !version.is_empty()));
        assert_eq!(version(&notepad), None);
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("vodka.exe"), b"core").unwrap();
        assert_eq!(version(&dir.path().join("vodka.exe")), None);
    }
}
