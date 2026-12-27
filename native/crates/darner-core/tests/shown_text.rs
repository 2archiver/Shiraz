//! Shiraz 3.7: no text a player can see names Darner. The native renderer came from Darner (GPL-3.0-or-later, credited in Shiraz's credits and
//! licence files), and a later port could bring its name back: this looks through the messages of every language and the texts in the game's PC
//! program, outside comments and tests. Lowercase words that are keys or file names inside the code are not looked at there; in messages they are.

use std::path::{Path, PathBuf};

fn native() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The texts between quotes in Rust code, with the line each begins on, outside comments and character literals.
fn texts(code: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = code.chars().collect();
    let (mut out, mut i, mut line) = (Vec::new(), 0, 1);
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                line += usize::from(chars[i] == '\n');
                i += 1;
            }
            i += 2;
        } else if c == '\'' {
            // A character literal (`'"'`, `'\\''`) or a lifetime: neither holds a text.
            match (chars.get(i + 1), chars.get(i + 2), chars.get(i + 3)) {
                (Some('\\'), _, _) => i = (i + 2..chars.len().min(i + 12)).find(|&j| chars[j] == '\'').map_or(i + 1, |j| j + 1),
                (Some(_), Some('\''), _) => i += 3,
                _ => i += 1,
            }
        } else if c == '"' {
            let (begins, mut text) = (line, String::new());
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    text.push(chars[i]);
                    i += 1;
                }
                line += usize::from(chars[i] == '\n');
                text.push(chars[i]);
                i += 1;
            }
            i += 1;
            out.push((begins, text));
        } else {
            i += 1;
        }
    }
    out
}

/// A file or folder name with Darner's in it, in any case: what a player finds on the disk (`X:\\darner`, `darner-settings-export.ini`).
fn names_a_file(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.match_indices("darner").any(|(at, _)| {
        let before = &lower[..at];
        let rest = &lower[at + 6..];
        let name_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len());
        let extension = rest[name_end..].strip_prefix('.').is_some_and(|e| ["ini", "txt", "log", "zip", "png", "json", "csv"].iter().any(|x| e.starts_with(x)));
        let folder = before.ends_with('\\') || before.ends_with(':');
        (folder || extension) && !before.ends_with("../") && !before.ends_with('/')
    })
}

/// Darner's name in a text of the code: as a word in capitals or with one (an environment variable's name, `DARNER_...`, is not shown as a name).
fn names_darner(text: &str) -> bool {
    text.match_indices("Darner").next().is_some() || text.match_indices("DARNER").any(|(at, _)| !text[at + 6..].starts_with('_'))
}

fn rust_files(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "bench_remote") {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && !path.file_name().is_some_and(|n| n.to_string_lossy().contains("tests")) {
            out.push(path);
        }
    }
}

#[test]
fn no_shown_text_names_darner() {
    let mut found = Vec::new();
    let locales = native().join("darner/locales");
    for entry in std::fs::read_dir(&locales).expect("the messages").flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a message file");
        for (n, line) in text.lines().enumerate() {
            // `"key": "message"`: the message only.
            let Some((_, message)) = line.split_once("\": \"") else { continue };
            if message.to_lowercase().contains("darner") {
                found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    let mut files = Vec::new();
    rust_files(&native().join("crates/darner-pc/src"), &mut files);
    for path in files {
        let text = std::fs::read_to_string(&path).expect("a source file");
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
        for (line, t) in texts(code) {
            if names_darner(&t) || names_a_file(&t) {
                found.push(format!("{}:{line}: {}", path.display(), t.chars().take(100).collect::<String>()));
            }
        }
    }
    assert!(found.is_empty(), "texts a player can see name Darner:\n{}", found.join("\n"));
}

#[test]
fn the_look_finds_what_it_is_for() {
    assert!(names_darner("Darner (default)") && names_darner("DARNER TOOLS"));
    assert!(!names_darner("DARNER_PC_RENDER_KEEP") && !names_darner("darner-keybinds"));
    assert_eq!(texts("say(\"a \\\"b\\\" c\"); // \"Darner\"\nlet q = '\"';\n/* \"x\" */ f(\"y\")"), [(1, r#"a \"b\" c"#.to_owned()), (3, "y".to_owned())]);
    assert!(names_a_file("{letter}:\\\\darner-cache") && names_a_file("darner-settings-export.ini") && !names_a_file("../../darner/locales/en.json"));
}
