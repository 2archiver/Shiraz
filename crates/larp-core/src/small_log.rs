//! Shiraz 3.9: a log file that stays small. No log may ever reach 30 MB; [`LIMIT`] is well under it, and it is looked at before every write.
//!
//! What is thrown away is what tells least: first the runs before this one, then the middle of this one. How a run began and what came last stay.
//!
//! No name goes into it ([`super::private`]), and the ones an older version left go when it is opened again.
//!
//! The launcher and the Native renderer have this file by its path; beside `private.rs` it needs nothing but the standard library.
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::private;

/// No log is larger.
pub const LIMIT: u64 = 24 << 20;
/// Of a run too long for that: what is kept of its beginning, and of its end. A file that is gone on with keeps as much of its end.
const FIRST: u64 = 4 << 20;
const LAST: u64 = 8 << 20;

const LEFT_OUT: &[u8] = b"[log] Lines were left out here to keep this file small.\n";

pub struct SmallLog {
    file: File,
    /// Where this run's lines begin.
    begins: AtomicU64,
    limit: u64,
    first: u64,
    last: u64,
}

/// `text` up to the end of its last whole line.
fn whole_first(text: &[u8]) -> &[u8] {
    &text[..text.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1)]
}

/// `text` from the beginning of its first whole line. (What it begins with may be the rest of one.)
fn whole_last(text: &[u8]) -> &[u8] {
    &text[text.iter().position(|&b| b == b'\n').map_or(text.len(), |at| at + 1)..]
}

impl SmallLog {
    /// A new file for this run; what was in it is gone.
    pub fn create(path: &Path) -> io::Result<SmallLog> {
        Self::of(OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?, LIMIT, FIRST, LAST)
    }

    /// Goes on behind what is in it; of an old one that is large already, only the end stays.
    pub fn open(path: &Path) -> io::Result<SmallLog> {
        let log = Self::of(OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?, LIMIT, FIRST, LAST)?;
        // (Not worth losing the log for.)
        let _ = log.without_names();
        Ok(log)
    }

    fn without_names(&self) -> io::Result<()> {
        let there = self.read(0, self.len()?)?;
        let clean = private::names().bytes(&there);
        if *clean != *there {
            self.instead(&[&clean])?;
            self.begins.store(self.len()?, Relaxed);
        }
        Ok(())
    }

    fn of(file: File, limit: u64, first: u64, last: u64) -> io::Result<SmallLog> {
        let log = SmallLog { file, begins: AtomicU64::new(0), limit, first, last };
        let len = log.len()?;
        if len > last {
            let end = log.read(len - last, last)?;
            log.instead(&[LEFT_OUT, whole_last(&end)])?;
        }
        log.begins.store(log.len()?, Relaxed);
        Ok(log)
    }

    fn len(&self) -> io::Result<u64> {
        (&self.file).seek(SeekFrom::End(0))
    }

    fn read(&self, at: u64, most: u64) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        (&self.file).seek(SeekFrom::Start(at))?;
        (&self.file).take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// The file is to have this in it, and nothing else.
    fn instead(&self, parts: &[&[u8]]) -> io::Result<()> {
        self.file.set_len(0)?;
        (&self.file).seek(SeekFrom::Start(0))?;
        parts.iter().try_for_each(|part| (&self.file).write_all(part))
    }

    /// It is full.
    fn cut(&self, len: u64) -> io::Result<()> {
        let begins = self.begins.swap(0, Relaxed).min(len);
        if len - begins <= self.limit / 4 * 3 {
            let run = self.read(begins, len - begins)?;
            return self.instead(&[&run]);
        }
        let (first, last) = (self.read(begins, self.first)?, self.read(len - self.last, self.last)?);
        self.instead(&[whole_first(&first), LEFT_OUT, whole_last(&last)])
    }
}

impl Write for &SmallLog {
    fn write(&mut self, given: &[u8]) -> io::Result<usize> {
        let bytes = &*private::names().bytes(given);
        let mut len = self.len()?;
        let more = bytes.len() as u64;
        if len + more > self.limit {
            // (Where it cannot be cut, because another program holds it open that way, nothing more goes in: the limit counts.)
            if self.cut(len).is_ok() {
                len = self.len()?;
            }
            if len + more > self.limit {
                return Ok(given.len());
            }
        }
        (&self.file).seek(SeekFrom::End(0))?;
        (&self.file).write_all(bytes)?;
        Ok(given.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.file).flush()
    }
}

impl Write for SmallLog {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self).flush()
    }
}

/// How many log lines tell the same, one number on: how far a long step is. Of those the first counts, one a minute, and the last.
#[derive(Default)]
pub struct Steps {
    said: Option<std::time::Instant>,
    held: Option<String>,
}

impl Steps {
    const EVERY: std::time::Duration = std::time::Duration::from_secs(60);

    /// What goes into the log for `line`; `step`: it is such a line.
    pub fn of(&mut self, line: &str, step: bool, now: std::time::Instant) -> [Option<String>; 2] {
        if !step {
            self.said = None;
            return [self.held.take(), Some(line.to_owned())];
        }
        if self.said.is_none_or(|said| now.saturating_duration_since(said) >= Self::EVERY) {
            self.said = Some(now);
            self.held = None;
            return [Some(line.to_owned()), None];
        }
        self.held = Some(line.to_owned());
        [None, None]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    struct Place(std::path::PathBuf);

    impl Place {
        fn new(name: &str) -> Place {
            let place = std::env::temp_dir().join(format!("shiraz-small-log-{name}-{}", std::process::id()));
            let _ = std::fs::remove_file(&place);
            Place(place)
        }

        fn log(&self) -> SmallLog {
            let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&self.0).unwrap();
            SmallLog::of(file, 1000, 200, 300).unwrap()
        }

        fn text(&self) -> String {
            std::fs::read_to_string(&self.0).unwrap()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn no_name_goes_in_and_an_old_one_goes() {
        let place = std::env::temp_dir().join(format!("larp-small-log-names-{}", std::process::id()));
        std::fs::write(&place, "old C:\\Users\\Bartholomew\\x\n").unwrap();
        let mut log = SmallLog::open(&place).unwrap();
        log.write_all(b"new c:/users/Bartholomew/y\n").unwrap();
        drop(log);
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "old C:\\Users\\<users>\\x\nnew c:/users/<users>/y\n");
        std::fs::remove_file(place).unwrap();
    }

    #[test]
    fn the_limit_is_well_under_30_mb() {
        const { assert!(LIMIT < 25_200_000 && FIRST + LAST < LIMIT / 2 + 1) };
    }

    #[test]
    fn a_long_run_keeps_its_beginning_and_its_end() {
        let place = Place::new("long");
        let log = place.log();
        for n in 0..5000 {
            writeln!(&log, "line {n}").unwrap();
            assert!(std::fs::metadata(&place.0).unwrap().len() <= 1000);
        }
        let text = place.text();
        assert!(text.starts_with("line 0\nline 1\n") && text.ends_with("line 4998\nline 4999\n"), "{text}");
        assert_eq!(text.matches("left out here").count(), 1);
        // Every line in it is whole.
        assert!(text.lines().all(|l| l.starts_with("line ") || l.starts_with("[log] ")), "{text}");
        // One larger than all there is room for is left out, and the log goes on.
        (&log).write_all(&[b'x'; 2000]).unwrap();
        writeln!(&log, "after it").unwrap();
        assert!(place.text().ends_with("after it\n") && !place.text().contains("xx"));
    }

    #[test]
    fn the_runs_before_go_first() {
        let place = Place::new("before");
        std::fs::write(&place.0, "old\n".repeat(74)).unwrap();
        let log = place.log();
        writeln!(&log, "the run begins").unwrap();
        assert!(place.text().starts_with("old\n"));
        for n in 0..50 {
            writeln!(&log, "line {n} of it").unwrap();
        }
        let text = place.text();
        assert!(text.starts_with("the run begins\nline 0 of it\n") && text.ends_with("line 49 of it\n") && !text.contains("left out"), "{text}");
    }

    #[test]
    fn an_old_file_that_is_large_keeps_its_end() {
        let place = Place::new("old");
        std::fs::write(&place.0, (0..3000).map(|n| format!("old {n}\n")).collect::<String>()).unwrap();
        let log = place.log();
        writeln!(&log, "new").unwrap();
        let text = place.text();
        assert!(text.len() < 400 && text.starts_with("[log] ") && text.ends_with("old 2998\nold 2999\nnew\n"), "{text}");
        // Somebody else's line in between is not written over.
        writeln!(OpenOptions::new().append(true).open(&place.0).unwrap(), "another's").unwrap();
        writeln!(&log, "newer").unwrap();
        assert!(place.text().ends_with("new\nanother's\nnewer\n"));
    }

    #[test]
    fn of_steps_the_first_one_a_minute_and_the_last_are_kept() {
        let (mut steps, began, mut kept) = (Steps::default(), Instant::now(), Vec::new());
        for n in 0..1000 {
            kept.extend(steps.of(&format!("pack {n} 1000"), true, began + Duration::from_millis(200 * n)).into_iter().flatten());
        }
        kept.extend(steps.of("done", false, began + Duration::from_secs(200)).into_iter().flatten());
        kept.extend(steps.of("pack 1 2", true, began + Duration::from_secs(201)).into_iter().flatten());
        assert_eq!(kept, ["pack 0 1000", "pack 300 1000", "pack 600 1000", "pack 900 1000", "pack 999 1000", "done", "pack 1 2"]);
    }
}
