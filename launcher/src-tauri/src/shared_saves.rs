//! One set of saves for both renderers: the Default renderer's folder, `<data>\7952987A\saves`, where the native one saves too from Shiraz 3.9 on.
//!
//! Up to 3.8 the native renderer copied them once and then kept its own (`native/apps/start/src/import.rs`), so the two have gone separate ways. Before
//! each start what the native folder has that was not looked at yet is looked at, slot by slot: the save written last wins. Its files go into the shared
//! slot as one more version of it, put there whole or not at all, so the one it takes the place of is still the version before it. Before anything is
//! touched both folders are copied whole into `saves-kept\<when>`, which Shiraz never removes; the native folder itself is only ever read. A launcher of
//! 3.8 finds both folders where it knows them, and what is played with it is looked at in the same way afterwards.
//!
//! "Last" goes by when the slot's parts were written (a copy keeps that). Two different saves within a few seconds of each other, or one from the
//! future, leave it open: then the shared one stays, the other one is in `saves-kept`, and the log says so.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, ensure};

use crate::save_import::{TITLE, current_version, plain_dir, save_layout, versioned_name};

/// Whether they were one set before: then the native renderer's own folder is the older one, whatever stands in the way now.
pub fn were_one(data: &Path) -> bool {
    data.join(TITLE).join(NOTES).is_file()
}

/// What was looked at of the native folder: of each slot the version, and when it was written.
const NOTES: &str = "saves-together.json";
const KEPT: &str = "saves-kept";
const CLOSE: Duration = Duration::from_secs(5);

/// What became of the slots, for the log.
#[derive(Debug, Default, PartialEq)]
pub struct Brought {
    /// The native renderer's is the newer one: it is the one from now on.
    pub taken: Vec<String>,
    /// The Default renderer's is.
    pub stayed: Vec<String>,
    /// Nobody can say.
    pub open: Vec<String>,
    /// Where both folders were copied to.
    pub kept: Option<PathBuf>,
}

impl Brought {
    pub fn line(&self) -> Option<String> {
        let kept = self.kept.as_ref()?;
        let list = |slots: &[String]| if slots.is_empty() { "none".to_owned() } else { slots.join(", ") };
        Some(format!(
            "saves: one set for both renderers. From Native, as it was saved last: {}. Default's stayed: {}. Too close to tell, Default's stayed: {}. Both sets as they were: {}",
            list(&self.taken),
            list(&self.stayed),
            list(&self.open),
            kept.file_name().map_or_else(String::new, |name| format!("{KEPT}\\{}", name.to_string_lossy()))
        ))
    }
}

/// The folder both save in; `data`: the Default renderer's.
pub fn folder(data: &Path) -> PathBuf {
    data.join(TITLE).join("saves")
}

struct Slot {
    /// Its folder in either: `<player>\<configuration>\<slot>~<hash>`.
    at: PathBuf,
    name: String,
    version: PathBuf,
    parts: usize,
    written: SystemTime,
}

impl Slot {
    fn find(saves: &Path, at: PathBuf) -> io::Result<Option<Slot>> {
        let found = match current_version(&saves.join(&at)) {
            Ok(found) => found,
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let Some((version, manifest)) = found else { return Ok(None) };
        let parts = manifest.blobs.len();
        // (Of no parts at all: its names say when.)
        let mut written = if parts == 0 { fs::metadata(version.join(save_layout::MANIFEST))?.modified()? } else { SystemTime::UNIX_EPOCH };
        for n in 0..parts {
            written = written.max(fs::metadata(version.join(n.to_string()))?.modified()?);
        }
        Ok(Some(Slot { at, name: manifest.name, version, parts, written }))
    }

    fn note(&self) -> String {
        let since = self.written.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        format!("{} {since}", self.version.file_name().map_or_else(String::new, |v| v.to_string_lossy().into_owned()))
    }

    fn files(&self) -> impl Iterator<Item = String> {
        // The names go last: without them a version is none.
        (0..self.parts).map(|n| n.to_string()).chain([save_layout::BLOB_COUNT.to_owned(), save_layout::MANIFEST.to_owned()])
    }

    fn same(&self, other: &Slot) -> io::Result<bool> {
        if self.parts != other.parts {
            return Ok(false);
        }
        for file in (0..self.parts).map(|n| n.to_string()).chain([save_layout::MANIFEST.to_owned()]) {
            if fs::read(self.version.join(&file))? != fs::read(other.version.join(&file))? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn folders(of: &Path) -> io::Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    for entry in fs::read_dir(of)? {
        let path = entry?.path();
        if plain_dir(&path) {
            all.push(path);
        }
    }
    all.sort();
    Ok(all)
}

/// Every slot of a folder of saves. One that cannot be read is left out, and named.
fn slots(saves: &Path) -> Result<(Vec<Slot>, Vec<String>)> {
    let (mut found, mut unread) = (Vec::new(), Vec::new());
    for player in folders(saves)? {
        for configuration in folders(&player)? {
            for slot in folders(&configuration)?.into_iter().filter(|slot| versioned_name(slot).is_some()) {
                let at = slot.strip_prefix(saves)?.to_owned();
                match Slot::find(saves, at) {
                    Ok(slot) => found.extend(slot),
                    Err(_) => unread.extend(versioned_name(&slot).map(str::to_owned)),
                }
            }
        }
    }
    Ok((found, unread))
}

/// A file as it is, on the disk, and as old as it is.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let mut source = fs::File::open(from).with_context(|| format!("opening {}", from.display()))?;
    let mut target = fs::File::create_new(to).with_context(|| format!("making {}", to.display()))?;
    let bytes = io::copy(&mut source, &mut target)?;
    let about = source.metadata()?;
    ensure!(bytes == about.len(), "{} changed while it was copied", from.display());
    target.set_modified(about.modified()?)?;
    target.sync_all()?;
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (path, name) = (entry.path(), entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() && plain_dir(&path) {
            // (Half written ones are no saves.)
            if !name.to_string_lossy().ends_with(".new") {
                copy_all(&path, &to.join(name))?;
            }
        } else if kind.is_file() {
            copy(&path, &to.join(name))?;
        }
    }
    Ok(())
}

/// Both folders whole, under a name of their own. There, or not there.
fn keep(title: &Path, saves: &Path, theirs: &Path) -> Result<PathBuf> {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_secs();
    let all = title.join(KEPT);
    let to = (0..).map(|n| all.join(format!("{}{}", day(since), if n == 0 { String::new() } else { format!("-{n}") }))).find(|to| !to.exists()).context("no name")?;
    fs::create_dir_all(&all)?;
    let part = tempfile::Builder::new().prefix("part-").tempdir_in(&all)?;
    let made = part.path().join("both");
    for (from, name) in [(saves, "default"), (theirs, "native")] {
        fs::create_dir_all(made.join(name))?;
        if from.is_dir() {
            copy_all(from, &made.join(name)).with_context(|| format!("copying {}", from.display()))?;
        }
    }
    fs::rename(&made, &to).with_context(|| format!("putting {} in place", to.display()))?;
    Ok(to)
}

/// `2026-12-29 07-55-04`, in the world's time.
fn day(seconds: u64) -> String {
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    // (Howard Hinnant's civil_from_days.)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}-{:02}-{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

/// One more version of the slot in `saves`, whole or not at all.
fn take(saves: &Path, slot: &Slot) -> Result<()> {
    let to = saves.join(&slot.at);
    fs::create_dir_all(&to)?;
    let mut highest = 0;
    for entry in fs::read_dir(&to)? {
        highest = highest.max(save_layout::version_number(&entry?.file_name().to_string_lossy()).unwrap_or(0));
    }
    let number = highest.checked_add(1).context("no number left")?;
    let (made, there) = (to.join(format!("v{number}.new")), to.join(format!("v{number}")));
    if made.exists() {
        fs::remove_dir_all(&made)?;
    }
    fs::create_dir(&made)?;
    for file in slot.files() {
        let from = slot.version.join(&file);
        // (The oldest saves have no count.)
        if file != save_layout::BLOB_COUNT || from.exists() {
            copy(&from, &made.join(&file))?;
        }
    }
    fs::rename(&made, &there)?;
    let now = Slot::find(saves, slot.at.clone())?;
    ensure!(now.is_some_and(|now| now.version == there && now.parts == slot.parts), "{} is not there as a whole", slot.name);
    Ok(())
}

/// Brings into the shared folder what the native renderer saved in its own ([`folder`]). `data` and `native`: the data folder of each. After an error
/// both are as usable as before, and the next start goes on where this one stopped.
pub fn together(data: &Path, native: &Path) -> Result<Brought> {
    let (title, saves, theirs) = (data.join(TITLE), folder(data), folder(native));
    let mut brought = Brought::default();
    if !plain_dir(&theirs) || saves.is_dir() && fs::canonicalize(&saves)? == fs::canonicalize(&theirs)? {
        return Ok(brought);
    }
    let notes_at = title.join(NOTES);
    let mut notes: BTreeMap<String, String> = match fs::read(&notes_at) {
        Ok(text) => serde_json::from_slice(&text).unwrap_or_default(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e).context("reading what was looked at"),
    };
    let (all, unread) = slots(&theirs)?;
    let key = |slot: &Slot| slot.at.to_string_lossy().replace('\\', "/");
    let new: Vec<Slot> = all.into_iter().filter(|slot| notes.get(&key(slot)) != Some(&slot.note())).collect();
    if new.is_empty() {
        return Ok(brought);
    }
    let mut takes = Vec::new();
    let now = SystemTime::now() + Duration::from_secs(3600);
    for slot in &new {
        // (One that cannot be read now is not taken for one that is not there.)
        let ours = Slot::find(&saves, slot.at.clone()).with_context(|| format!("reading {}", slot.name))?;
        let later = |a: &Slot, b: &Slot| a.written <= now && a.written.duration_since(b.written).is_ok_and(|by| by > CLOSE);
        match ours {
            None => takes.push(slot),
            Some(ours) if ours.same(slot)? => {}
            Some(ours) if later(slot, &ours) => takes.push(slot),
            Some(ours) if later(&ours, slot) => brought.stayed.push(slot.name.clone()),
            Some(_) => brought.open.push(slot.name.clone()),
        }
    }
    brought.open.extend(unread);
    if notes.is_empty() || !takes.is_empty() || !brought.stayed.is_empty() || !brought.open.is_empty() {
        brought.kept = Some(keep(&title, &saves, &theirs).context("copying both sets of saves first")?);
    }
    for slot in takes {
        take(&saves, slot).with_context(|| format!("taking over {}", slot.name))?;
        brought.taken.push(slot.name.clone());
    }
    notes.extend(new.iter().map(|slot| (key(slot), slot.note())));
    fs::create_dir_all(&title)?;
    let mut file = tempfile::NamedTempFile::new_in(&title)?;
    serde_json::to_writer_pretty(&mut file, &notes)?;
    file.as_file().sync_all()?;
    file.persist(&notes_at)?;
    Ok(brought)
}

/// Whether a game that plays with these saves runs, whoever started it: both renderers have a file open there that nobody else can open meanwhile
/// (`native/crates/darner-pc/src/system/alone.rs`, `crates/shiraz-fixes/src/playing.rs`).
pub fn in_use(data: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const SHARING_VIOLATION: i32 = 32;
        fs::OpenOptions::new().write(true).share_mode(0).open(data.join(TITLE).join("playing")).is_err_and(|e| e.raw_os_error() == Some(SHARING_VIOLATION))
    }
    #[cfg(not(windows))]
    {
        let _ = data;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "0009000000000001/00000000-0000-0000-0000-00007952987a";

    struct Two {
        _all: tempfile::TempDir,
        default: PathBuf,
        native: PathBuf,
    }

    impl Two {
        fn new() -> Two {
            let all = tempfile::tempdir().unwrap();
            let (default, native) = (all.path().join("default"), all.path().join("native"));
            fs::create_dir_all(folder(&default)).unwrap();
            fs::create_dir_all(folder(&native)).unwrap();
            Two { _all: all, default, native }
        }

        fn together(&self) -> Brought {
            together(&self.default, &self.native).unwrap()
        }
    }

    /// A save as either renderer writes it, `minutes` after some moment of the past.
    fn save(data: &Path, name: &str, version: u64, text: &str, minutes: u64) -> PathBuf {
        let slot = save_layout::container_dir(&folder(data).join(AT), name);
        let dir = slot.join(format!("v{version}"));
        fs::create_dir_all(&dir).unwrap();
        for (file, bytes) in [("0", b"header".to_vec()), ("1", text.as_bytes().to_vec()), ("blobs", 2_u32.to_le_bytes().to_vec()), ("manifest", save_layout::manifest(name, "", &["header", "save"]))] {
            fs::write(dir.join(file), bytes).unwrap();
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_000_000 + minutes * 60);
            fs::File::options().write(true).open(dir.join(file)).unwrap().set_modified(at).unwrap();
        }
        slot
    }

    fn text(data: &Path, name: &str) -> String {
        let slot = save_layout::container_dir(&folder(data).join(AT), name);
        fs::read_to_string(current_version(&slot).unwrap().unwrap().0.join("1")).unwrap()
    }

    fn tree(of: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut all = Vec::new();
        let mut left = vec![of.to_owned()];
        while let Some(dir) = left.pop() {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                if entry.path().is_dir() { left.push(entry.path()) } else { all.push((entry.path().strip_prefix(of).unwrap().to_owned(), fs::read(entry.path()).unwrap())) }
            }
        }
        all.sort();
        all
    }

    #[test]
    fn the_newest_of_each_slot_wins_and_both_sets_are_kept() {
        let two = Two::new();
        // The morning on Native, the afternoon on Default.
        save(&two.default, "SARC0015", 40, "afternoon", 300);
        save(&two.native, "SARC0015", 47, "morning", 100);
        save(&two.default, "SARC0000", 7, "last week", 1);
        save(&two.native, "SARC0000", 9, "this morning", 120);
        save(&two.native, "SARC0003", 2, "only here", 90);
        save(&two.default, "Player", 3, "same", 5);
        save(&two.native, "Player", 3, "same", 5);
        let before = [tree(&folder(&two.default)), tree(&folder(&two.native))];
        let brought = two.together();
        assert_eq!((&brought.taken[..], &brought.stayed[..], brought.open.len()), (&["SARC0000".to_owned(), "SARC0003".into()][..], &["SARC0015".to_owned()][..], 0));
        assert_eq!(["SARC0015", "SARC0000", "SARC0003", "Player"].map(|name| text(&two.default, name)), ["afternoon", "this morning", "only here", "same"]);
        // What it took the place of is the version before it.
        let slot = save_layout::container_dir(&folder(&two.default).join(AT), "SARC0000");
        assert_eq!(fs::read_to_string(slot.join("v7/1")).unwrap(), "last week");
        let written = fs::metadata(slot.join("v8/1")).unwrap().modified().unwrap();
        assert_eq!(written, SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_000_000 + 120 * 60), "it is as old as it was");
        // Both as they were, and the native one is as it was.
        let kept = brought.kept.as_ref().unwrap();
        assert_eq!([tree(&kept.join("default")), tree(&kept.join("native"))], before);
        assert_eq!(tree(&folder(&two.native)), before[1]);
        assert!(brought.line().unwrap().contains("SARC0003"));
        // Once: the next start finds nothing new, whatever is played or removed meanwhile.
        fs::remove_dir_all(save_layout::container_dir(&folder(&two.default).join(AT), "SARC0003")).unwrap();
        assert_eq!(two.together(), Brought::default());
        assert!(!save_layout::container_dir(&folder(&two.default).join(AT), "SARC0003").exists(), "a save the player deleted does not come back");
        assert_eq!(fs::read_dir(two.default.join(TITLE).join(KEPT)).unwrap().count(), 1);
    }

    #[test]
    fn what_an_older_shiraz_saved_later_is_not_lost() {
        let two = Two::new();
        save(&two.default, "SARC0015", 40, "one set", 300);
        save(&two.native, "SARC0015", 47, "morning", 100);
        two.together();
        // 3.8's native renderer again, with its own folder.
        save(&two.native, "SARC0015", 48, "3.8", 400);
        let brought = two.together();
        assert_eq!(brought.taken, ["SARC0015"]);
        assert_eq!(text(&two.default, "SARC0015"), "3.8");
        assert_eq!(fs::read_dir(two.default.join(TITLE).join(KEPT)).unwrap().count(), 2, "and what stood there is kept once more");
    }

    #[test]
    fn nothing_is_guessed() {
        let two = Two::new();
        save(&two.default, "SARC0001", 2, "default's", 100);
        save(&two.native, "SARC0001", 2, "native's", 100);
        // From a clock that was wrong.
        save(&two.default, "SARC0002", 2, "default's", 100);
        save(&two.native, "SARC0002", 5, "native's", 60 * 24 * 365 * 20);
        // Broken in the native folder.
        let broken = save(&two.native, "SARC0004", 1, "x", 100);
        fs::write(broken.join("v1/manifest"), b"torn").unwrap();
        let brought = two.together();
        assert_eq!((brought.taken.len(), brought.stayed.len()), (0, 0));
        assert_eq!(brought.open, ["SARC0001", "SARC0002", "SARC0004"]);
        assert_eq!(text(&two.default, "SARC0001"), "default's");
        assert!(brought.kept.is_some());
    }

    #[test]
    fn a_start_that_is_cut_off_is_gone_on_with() {
        let two = Two::new();
        save(&two.default, "SARC0000", 7, "old", 1);
        save(&two.native, "SARC0000", 9, "new", 120);
        // Cut off while it copied into the slot, and while it copied both folders.
        let slot = save_layout::container_dir(&folder(&two.default).join(AT), "SARC0000");
        fs::create_dir_all(slot.join("v8.new")).unwrap();
        fs::write(slot.join("v8.new/0"), b"hea").unwrap();
        fs::create_dir_all(two.default.join(TITLE).join(KEPT).join("part-abc/both/default")).unwrap();
        assert_eq!(text(&two.default, "SARC0000"), "old", "what there was is there");
        assert_eq!(two.together().taken, ["SARC0000"]);
        assert_eq!(text(&two.default, "SARC0000"), "new");
        assert!(!slot.join("v8.new").exists());
        // Cut off before it noted what it did: it finds them alike.
        fs::remove_file(two.default.join(TITLE).join(NOTES)).unwrap();
        assert_eq!((two.together().taken.len(), text(&two.default, "SARC0000")), (0, "new".into()));
    }

    #[test]
    fn no_native_saves_need_nothing() {
        let two = Two::new();
        save(&two.default, "SARC0000", 7, "old", 1);
        assert_eq!(two.together(), Brought::default());
        fs::remove_dir_all(&two.native).unwrap();
        assert_eq!(two.together(), Brought::default());
        assert!(!two.default.join(TITLE).join(KEPT).exists());
        assert!(!in_use(&two.default));
    }

    #[test]
    fn the_day_is_named() {
        assert_eq!(day(1_798_530_904), "2026-12-29 07-55-04");
        assert_eq!(day(951_782_400), "2000-02-29 00-00-00");
    }
}
