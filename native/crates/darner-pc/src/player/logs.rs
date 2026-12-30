//! ZIP LOGS: the logs and settings in one zip, for a report. Names are left out of them (`darner_core::private`, Shiraz's own). From Darner's `ziplogs.rs`
//! (GPL-3.0-or-later).
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::zip;

/// The text of a log or settings file whatever its encoding: UTF-16 by its
/// byte order mark (LE or BE), UTF-8 without its mark, and anything else as
/// UTF-8 with the bytes that are not UTF-8 replaced, so no file is left out of
/// the zip for its encoding. A UTF-16 file cut off after an odd byte ends
/// in U+FFFD for it.
fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], word: fn([u8; 2]) -> u16| {
        let words = rest.chunks_exact(2).map(|c| word([c[0], c[1]]));
        let mut text: String = char::decode_utf16(words)
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect();
        if !rest.len().is_multiple_of(2) {
            text.push('\u{FFFD}');
        }
        text
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Adds the file at `path`, decoded ([`decode_text`]) and without names
/// ([`darner_core::private`]), to `entries` as `zip_name`; a file that cannot be
/// read is left out.
fn add_text_file(entries: &mut Vec<zip::Entry>, zip_name: String, path: &Path) {
    if let Ok(bytes) = fs::read(path) {
        let clean = darner_core::private::text(&decode_text(&bytes)).into_owned();
        entries.push((zip_name, clean.into_bytes()));
    }
}

/// Whether a file in a folder of logs goes into the zip.
fn is_log_text(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("log") || e.eq_ignore_ascii_case("txt"))
}

/// Writes them into a new file `<name>.zip` in `folder`, or one with a number behind the name: none that is there is written over.
fn write_new(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    for n in 1u32.. {
        let to = folder.join(if n == 1 { format!("{name}.zip") } else { format!("{name}-{n}.zip") });
        match OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(mut file) => return file.write_all(bytes).map(|()| to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Zips what is in the folders of logs (`logs`: each with its name in the zip) and `files` (the same). Where the zip is.
pub fn collect(logs: &[(&str, PathBuf)], files: &[(&str, PathBuf)], to: &Path, stamp: &str, when: (u16, u16)) -> io::Result<PathBuf> {
    let (mut entries, mut seen) = (Vec::new(), Vec::new());
    for (name, folder) in logs {
        let is = fs::canonicalize(folder).unwrap_or_else(|_| folder.clone());
        if seen.contains(&is) {
            continue;
        }
        seen.push(is);
        let mut there: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && is_log_text(p)).collect();
        there.sort();
        for path in there {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            add_text_file(&mut entries, format!("{name}/{file}"), &path);
        }
    }
    for (name, path) in files {
        add_text_file(&mut entries, (*name).to_owned(), path);
    }
    if entries.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "there are no logs yet"));
    }
    write_new(to, &format!("shiraz-logs-{stamp}"), &zip::write_packed(&entries, when, 9)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_and_settings_go_into_a_new_zip_without_the_name() {
        let at = std::env::temp_dir().join(format!("larp-logs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(at.join("logs")).unwrap();
        fs::write(at.join("logs/play.log"), r"in C:\Users\Alice\x").unwrap();
        fs::write(at.join("logs/picture.png"), "no").unwrap();
        fs::write(at.join("settings.ini"), "hdr = on").unwrap();
        let go = || {
            let logs = [("logs", at.join("logs")), ("again", at.join("logs"))];
            let files = [("settings.ini", at.join("settings.ini")), ("crashes.log", at.join("none"))];
            collect(&logs, &files, &at, "t", (0, 0)).unwrap()
        };
        let (first, second) = (go(), go());
        assert_eq!([&first, &second].map(|p| p.file_name().unwrap().to_str().unwrap()), ["shiraz-logs-t.zip", "shiraz-logs-t-2.zip"]);
        let read = zip::read(&fs::read(first).unwrap()).unwrap();
        assert_eq!(read, [("logs/play.log".to_owned(), br"in C:\Users\<users>\x".to_vec()), ("settings.ini".to_owned(), b"hdr = on".to_vec())]);
        fs::remove_dir_all(&at).unwrap();
    }
}
