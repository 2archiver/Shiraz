//! Shiraz 3.7: no text a player can see names Darner. The native renderer came from Darner (GPL-3.0-or-later, credited in Shiraz's credits and
//! licence files), and a later port could bring its name back: this looks through the messages of every language and the texts in the game's PC
//! program, outside comments and tests. Lowercase words that are keys or file names inside the code are not looked at there; in messages they are.

use std::path::{Path, PathBuf};

fn native() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The texts between quotes on a line of Rust, outside a comment at its end.
fn texts(line: &str) -> Vec<String> {
    let (mut out, mut now, mut inside, mut escaped) = (Vec::new(), String::new(), false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if inside {
            if escaped {
                escaped = false;
                now.push(c);
            } else if c == '\\' {
                escaped = true;
                now.push(c);
            } else if c == '"' {
                inside = false;
                out.push(std::mem::take(&mut now));
            } else {
                now.push(c);
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            break;
        } else if c == '"' {
            inside = true;
        }
    }
    out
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
        for (n, line) in code.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if texts(line).iter().any(|t| names_darner(t)) {
                found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "texts a player can see name Darner:\n{}", found.join("\n"));
}

#[test]
fn the_look_finds_what_it_is_for() {
    assert!(names_darner("Darner (default)") && names_darner("DARNER TOOLS"));
    assert!(!names_darner("DARNER_PC_RENDER_KEEP") && !names_darner("darner-keybinds"));
    assert_eq!(texts(r#"say("a \"b\" c"); // "Darner""#), [r#"a \"b\" c"#]);
}
