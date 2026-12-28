//! Validate the whole package before moving any installed files. Keep backups
//! until the new launcher starts successfully, including a separate running exe.
use super::*;

pub(super) struct Package {
    entries: Vec<(PathBuf, Vec<u8>)>,
    launcher: Option<Vec<u8>>,
    vodka: bool,
}

pub(super) fn unpack(archive_file: File, rollback: Option<&str>) -> Result<Package> {
    let mut archive = ZipArchive::new(archive_file).context("Opening downloaded ZIP archive")?;
    let mut entries: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut launcher_bytes: Option<Vec<u8>> = None;
    let mut installed_vodka_exe = false;

    let mut paths = std::collections::HashSet::new();
    let mut remaining = MAX_RELEASE_ZIP;
    for i in 0..archive.len() {
        let mut member = archive.by_index(i).context("Reading ZIP entry")?;
        if member.is_dir() {
            continue;
        }
        let Some(rel) = allowed_release_entry(member.name()) else {
            continue;
        };
        ensure!(
            paths.insert(rel.to_string_lossy().to_ascii_lowercase()),
            "Duplicate release entry {}",
            rel.display()
        );
        ensure!(
            member.size() <= MAX_RELEASE_MEMBER.min(remaining),
            "Archive member {} exceeds size limit",
            rel.display()
        );
        let mut bytes = Vec::with_capacity(member.size().min(MAX_RELEASE_MEMBER) as usize);
        member
            .by_ref()
            .take(MAX_RELEASE_MEMBER.min(remaining) + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("Extracting {}", rel.display()))?;
        ensure!(
            bytes.len() as u64 == member.size(),
            "Archive member {} exceeded size limit",
            rel.display()
        );
        remaining -= bytes.len() as u64;
        if rel == Path::new("vodka.exe")
            || rel == Path::new("larp.exe")
            || rel == Path::new("vodka-launcher.exe")
        {
            ensure!(
                !bytes.is_empty(),
                "Empty executable in update: {}",
                rel.display()
            );
        }
        if rel == Path::new("vodka-launcher.exe") {
            launcher_bytes = Some(bytes);
        } else {
            if rel == Path::new("vodka.exe") {
                installed_vodka_exe = true;
            }
            entries.push((rel, bytes));
        }
    }

    ensure!(
        installed_vodka_exe
            || entries
                .iter()
                .any(|(path, _)| path == Path::new("larp.exe")),
        "Downloaded release archive is missing the core executable"
    );
    ensure!(
        !installed_vodka_exe || launcher_bytes.is_some(),
        "Downloaded Shiraz release is missing vodka-launcher.exe"
    );

    // Replace vodka.exe first so if an external game process holds a lock we abort cleanly
    // before touching shader-replace/ or the launcher executable.
    let core = if installed_vodka_exe {
        "vodka.exe"
    } else {
        "larp.exe"
    };
    entries.sort_by_key(|(rel, _)| rel != Path::new(core));

    if let Some(tag) = rollback {
        ensure!(
            installed_vodka_exe && !paths.contains("larp.exe"),
            "This release predates paired Shiraz builds"
        );
        let launcher = launcher_bytes
            .as_deref()
            .context("Rollback requires a launcher")?;
        history::verify_pair(tag, &entries[0].1, launcher)?;
    }
    Ok(Package {
        entries,
        launcher: launcher_bytes,
        vodka: installed_vodka_exe,
    })
}

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/larp-gpu/src/retired_shaders.rs"
));

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(
                !linked(&m),
                "Refusing to replace a linked path: {}",
                path.display()
            );
            Ok(Some(m))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

struct Change<'a> {
    dest: PathBuf,
    original: Option<PathBuf>,
    // Borrow the already unpacked package. None until persist_noclobber succeeds.
    published: Option<&'a [u8]>,
}

impl Change<'_> {
    fn undo(&self) -> Result<()> {
        let restore = || -> Result<()> {
            if let Some(original) = &self.original {
                move_to_vacant(original, &self.dest)?;
            }
            Ok(())
        };
        let Some(expected) = self.published else {
            return restore();
        };
        let Some(meta) = metadata(&self.dest)? else {
            return restore();
        };
        ensure!(
            meta.is_file(),
            "Installed file was replaced with a directory"
        );

        // Move first so a replacement arriving after the comparison cannot be
        // overwritten or removed. Only discard bytes this update installed.
        let parent = self.dest.parent().context("Missing update directory")?;
        let holding = tempfile::Builder::new()
            .prefix(".shiraz-undo-")
            .tempdir_in(parent)?;
        let path = holding.path().join("installed");
        move_to_vacant(&self.dest, &path)?;
        let result = (|| -> Result<()> {
            ensure!(
                metadata(&path)?.is_some_and(|m| m.is_file() && m.len() == expected.len() as u64),
                "Installed file changed during update"
            );
            let mut file = File::open(&path)?;
            let mut buf = [0; 16384];
            for part in expected.chunks(buf.len()) {
                file.read_exact(&mut buf[..part.len()])?;
                ensure!(
                    &buf[..part.len()] == part,
                    "Installed file changed during update"
                );
            }
            ensure!(
                file.read(&mut buf)? == 0,
                "Installed file grew during update"
            );
            restore()
        })();
        if let Err(error) = result {
            if let Err(back) = move_to_vacant(&path, &self.dest) {
                mark_kept(holding.path());
                let _ = holding.keep();
                bail!(
                    "{error:#}. Could not put back {} ({back:#})",
                    path.display()
                );
            }
            return Err(error);
        }
        Ok(())
    }
}

// A failed install or retired shader leaves a vacant path. Never overwrite
// a file another process has put there in the meantime.
#[cfg(windows)]
fn move_to_vacant(from: &Path, to: &Path) -> Result<()> {
    use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};
    // SAFETY: both paths are owned, nul-terminated strings for the entire call.
    unsafe {
        MoveFileW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
        )
    }?;
    Ok(())
}

#[cfg(not(windows))]
fn move_to_vacant(from: &Path, to: &Path) -> Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)?;
    Ok(())
}

struct Journal<'a> {
    backups: tempfile::TempDir,
    changed: Vec<Change<'a>>,
    created: Vec<PathBuf>,
}

fn stage(dest: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(dest.parent().context("Missing update directory")?)
        .with_context(|| format!("Staging {}", dest.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.flush())
        .and_then(|()| file.as_file().sync_all())
        .with_context(|| format!("Writing {}", dest.display()))?;
    Ok(file)
}

// A failed self-restore must survive the next launcher's .old cleanup.
// Keep the image on its own volume, even for a separate portable launcher.
fn retain_launcher(original: &Path, backups: &Path) -> Result<PathBuf> {
    let parent = original.parent().context("Missing launcher directory")?;
    let separate = if Some(parent) == backups.parent() {
        None
    } else {
        Some(
            tempfile::Builder::new()
                .prefix(".shiraz-restore-")
                .tempdir_in(parent)?,
        )
    };
    let folder = separate.as_ref().map_or(backups, |dir| dir.path());
    let recovery = folder.join("launcher.old");
    if move_to_vacant(original, &recovery).is_err() {
        // A scanner can hold the .old image open without sharing deletes.
        // Keep a complete copy outside the launcher's normal cleanup path.
        let mut copy = NamedTempFile::new_in(folder)?;
        std::io::copy(&mut File::open(original)?, &mut copy)?;
        copy.as_file().sync_all()?;
        copy.persist_noclobber(&recovery)?;
    }
    mark_kept(folder);
    if let Some(dir) = separate {
        let _ = dir.keep();
    }
    Ok(recovery)
}

impl<'a> Journal<'a> {
    fn ensure_parent(&mut self, root: &Path, rel: &Path) -> Result<()> {
        let mut dir = root.to_owned();
        for part in rel.parent().context("Missing update path")?.components() {
            dir.push(part);
            if let Some(meta) = metadata(&dir)? {
                ensure!(meta.is_dir(), "Not a directory: {}", dir.display());
            } else {
                fs::create_dir(&dir)?;
                self.created.push(dir.clone());
            }
        }
        Ok(())
    }

    fn save(&mut self, dest: &Path, running: bool) -> Result<Option<PathBuf>> {
        let Some(meta) = metadata(dest)? else {
            ensure!(!running, "Running launcher has been moved");
            return Ok(None);
        };
        ensure!(meta.is_file(), "Not a regular file: {}", dest.display());
        // Windows can rename the running image on its own volume. The new
        // process cleans up this one backup after the old launcher exits.
        let backup = if running {
            let path = append_suffix(dest, ".old");
            if metadata(&path)?.is_some() {
                self.clear_stale_launcher(&path);
            }
            ensure!(
                metadata(&path)?.is_none(),
                "A launcher backup already exists at {}. Close all Shiraz windows, wait for the old launcher to exit, then reopen Shiraz and retry.",
                path.display()
            );
            path
        } else {
            self.backups.path().join(self.changed.len().to_string())
        };
        move_to_vacant(dest, &backup).with_context(|| format!("Backing up {}", dest.display()))?;
        Ok(Some(backup))
    }

    /// Shiraz: an earlier update's launcher backup (`.old`) that startup
    /// cleanup could not remove yet (the old launcher was still exiting)
    /// used to stop the next update. Remove it, or, while its image is
    /// still in use, move it in with this update's backups (deleted after
    /// the update, else at a later start). A file that is not a launcher
    /// backup is left for the error below.
    fn clear_stale_launcher(&self, path: &Path) {
        let ours = metadata(path).ok().flatten().is_some_and(|m| m.is_file() && m.len() <= MAX_RELEASE_MEMBER)
            && fs::read(path).is_ok_and(|bytes| super::history::launcher_backup(&bytes));
        if !ours {
            return;
        }
        for attempt in 0..10 {
            if fs::remove_file(path).is_ok() || !path.exists() {
                return;
            }
            if attempt < 9 {
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
        let _ = move_to_vacant(path, &self.backups.path().join("stale-launcher.old"));
    }

    fn replace(
        &mut self,
        dest: &Path,
        staging: NamedTempFile,
        bytes: &'a [u8],
        running: bool,
    ) -> Result<()> {
        let original = self.save(dest, running)?;
        let installed = staging.persist_noclobber(dest);
        self.changed.push(Change {
            dest: dest.to_owned(),
            original,
            published: installed.is_ok().then_some(bytes),
        });
        installed.map_err(|e| anyhow!("Installing {}: {}", dest.display(), e.error))?;
        Ok(())
    }

    fn retire(&mut self, dest: &Path) -> Result<()> {
        if let Some(original) = self.save(dest, false)? {
            self.changed.push(Change {
                dest: dest.to_owned(),
                original: Some(original),
                published: None,
            });
        }
        Ok(())
    }

    fn restore(self, cause: anyhow::Error) -> anyhow::Error {
        let mut failures = Vec::new();
        for change in self.changed.into_iter().rev() {
            if let Err(error) = change.undo() {
                let dest = &change.dest;
                let original = match &change.original {
                    Some(path) if *path == append_suffix(dest, ".old") => {
                        match retain_launcher(path, self.backups.path()) {
                            Ok(retained) => retained.display().to_string(),
                            Err(err) => format!(
                                "Could not protect {} from startup cleanup ({err:#}). Copy it before reopening {}",
                                path.display(),
                                dest.display()
                            ),
                        }
                    }
                    Some(path) => path.display().to_string(),
                    None => "new file".to_owned(),
                };
                failures.push(format!("{original} -> {}: {error:#}", dest.display()));
            }
        }
        for dir in self.created.into_iter().rev() {
            let _ = fs::remove_dir(dir); // never remove user content
        }
        if failures.is_empty() {
            return anyhow!(
                "{cause:#}. The update was not installed: every file was put back as it was, so the current Shiraz still works"
            );
        }
        mark_kept(self.backups.path());
        anyhow!(
            "{cause:#}. Could not restore all files: {}. Backups retained in {}",
            failures.join(", "),
            self.backups.keep().display()
        )
    }

    fn retire_shaders(&mut self, root: &Path, package: &Package) -> Result<()> {
        let existing = root.join("shader-replace");
        let incoming: std::collections::HashSet<_> = package
            .entries
            .iter()
            .filter(|(path, _)| path.parent() == Some(Path::new("shader-replace")))
            .filter_map(|(path, _)| path.file_name()?.to_str().map(str::to_ascii_lowercase))
            .collect();
        if incoming.is_empty() || metadata(&existing)?.is_none() {
            return Ok(());
        }
        let mut obsolete = Vec::new();
        for file in fs::read_dir(&existing)? {
            let file = file?;
            let name = file.file_name().to_string_lossy().to_ascii_lowercase();
            if !incoming.contains(&name)
                && crate::pcsetup::release_shader_name(&name)
                && (crate::pcsetup::SHIPPED_SHADERS
                    .binary_search(&name.as_str())
                    .is_ok()
                    || name
                        .rsplit_once('.')
                        .is_some_and(|(stem, _)| RETIRED.contains(&stem)))
            {
                obsolete.push(file.path());
            }
        }
        for path in obsolete {
            self.retire(&path)?;
        }
        Ok(())
    }
}

// Older packages always install vodka.exe. With a custom runner name they
// would leave the configured runtime unchanged and downgrade only the launcher.
// Read the saved path without Config::load, which may migrate and rewrite it.
/// The folder an update or rollback may write: the one this Shiraz launcher
/// runs from, and only where the game's `vodka.exe` is set to the one in
/// that folder (or not set). A `vodka.exe` elsewhere may be VODKA's own
/// install (Shiraz 1.1 shared VODKA's launcher settings), which Shiraz's
/// updater must never replace.
pub(super) fn own_folder(current: &Path, selected: &Path) -> Result<PathBuf> {
    let dir = current.parent().context("Could not determine Shiraz's folder")?;
    if !selected.as_os_str().is_empty() {
        let same = selected
            .parent()
            .and_then(|parent| parent.canonicalize().ok())
            .is_some_and(|parent| Some(parent) == dir.canonicalize().ok());
        ensure!(
            same,
            "Shiraz updates only its own folder ({}), but the game is set to run {}. Choose the vodka.exe in Shiraz's folder in Settings, then update again.",
            dir.display(),
            selected.display()
        );
    }
    Ok(dir.to_owned())
}

pub(super) fn rollback_root(base: &Path, current: &Path, selected: &Path) -> Result<PathBuf> {
    let core = if selected.as_os_str().is_empty() {
        current.with_file_name("vodka.exe")
    } else {
        selected.to_owned()
    };
    ensure!(
        core.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("vodka.exe")),
        "Select the Shiraz executable (vodka.exe)"
    );
    crate::config::validate_path("larpExe", &core)?;
    let file = base.join("launcher-config.json");
    let saved = if file.try_exists()? {
        let bytes = fs::read(&file)?;
        // Earlier launchers read the raw JSON. A BOM makes them fall back
        // to first-run paths, potentially selecting the wrong game saves.
        ensure!(
            !bytes.starts_with(b"\xef\xbb\xbf"),
            "Older launchers cannot read this configuration. Change and save a launcher setting, reopen Shiraz, then retry the rollback."
        );
        let cfg: Config = serde_json::from_slice(&bytes)
            .with_context(|| format!("Reading {}", file.display()))?;
        cfg.paths.larp_exe
    } else {
        PathBuf::new()
    };
    // With no saved path only the adjacent runner is implied. In particular,
    // losing a previously verified external selection must cancel the install.
    let expected = if saved.as_os_str().is_empty() {
        current.with_file_name("vodka.exe")
    } else {
        saved
    };
    ensure!(
        expected.is_absolute() && expected.canonicalize().ok() == Some(core.canonicalize()?),
        "The Shiraz path changed. Reopen the launcher before rolling back."
    );
    Ok(core.parent().context("Missing Shiraz directory")?.to_owned())
}

/// `path` holds exactly `bytes`.
fn installed_matches(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::open(path).with_context(|| format!("Checking {}", path.display()))?;
    let mut buf = [0; 65536];
    for part in bytes.chunks(buf.len()) {
        file.read_exact(&mut buf[..part.len()])
            .with_context(|| format!("Checking {}", path.display()))?;
        ensure!(&buf[..part.len()] == part, "{} did not install correctly", path.display());
    }
    ensure!(file.read(&mut buf)? == 0, "{} did not install correctly", path.display());
    Ok(())
}

pub(super) fn apply(
    package: Package,
    root: &Path,
    current: Option<&Path>,
    launch: impl FnOnce(&Path) -> Result<()>,
) -> Result<(Option<Vec<u8>>, bool)> {
    let mut journal = Journal {
        backups: tempfile::Builder::new()
            .prefix(".shiraz-restore-")
            .tempdir_in(root)?,
        changed: Vec::new(),
        created: Vec::new(),
    };
    let result = (|| -> Result<()> {
        // Finish every fallible write (including a separate launcher volume)
        // before moving any original. Only the renames need rolling back.
        let mut staged = Vec::with_capacity(package.entries.len());
        for (rel, bytes) in &package.entries {
            journal.ensure_parent(root, rel)?;
            let dest = root.join(rel);
            staged.push((stage(&dest, bytes)?, dest, bytes));
        }
        let canonical = root.join("vodka-launcher.exe");
        let mut launchers = Vec::new();
        let mut target = current;
        if let (Some(current), Some(bytes)) = (current, &package.launcher) {
            if canonical != current
                && fs::canonicalize(&canonical).ok() != Some(fs::canonicalize(current)?)
            {
                launchers.push((stage(&canonical, bytes)?, canonical.as_path(), bytes, false));
            }
            launchers.push((stage(current, bytes)?, current, bytes, true));
            target = Some(&canonical);
        }

        let mut written: Vec<(PathBuf, &[u8])> = Vec::new();
        for (file, dest, bytes) in staged {
            journal.replace(&dest, file, bytes, false)?;
            written.push((dest, &bytes[..]));
        }
        journal.retire_shaders(root, &package)?;
        for (file, dest, bytes, running) in launchers {
            journal.replace(dest, file, bytes, running)?;
            written.push((dest.to_owned(), &bytes[..]));
        }
        // Read every installed file back before the new launcher starts, so
        // an update that did not land whole is put back, never left half done.
        for (dest, bytes) in &written {
            installed_matches(dest, bytes)?;
        }
        if let Some(target) = target {
            launch(target)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        return Err(journal.restore(error));
    }
    // Shiraz: the old release's files are not kept once the update has
    // landed. A file still held open (a virus scanner, the old launcher
    // exiting) is removed at a later start ([`cleanup_leftovers`]).
    let backups = journal.backups.keep();
    for attempt in 0..5 {
        if fs::remove_dir_all(&backups).is_ok() || !backups.exists() {
            break;
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    Ok((package.launcher, package.vodka))
}

/// The name of the file that keeps a backup folder from [`cleanup_leftovers`]:
/// written where an update could not put every file back.
const KEEP_MARKER: &str = "KEEP-THIS-BACKUP.txt";

fn mark_kept(dir: &Path) {
    let _ = fs::write(
        dir.join(KEEP_MARKER),
        "Shiraz could not put every file back after a failed update. These are the originals; Shiraz leaves this folder alone.\r\n",
    );
}

/// Shiraz: remove what earlier updates left in Shiraz's folder: the old
/// release's backups and undo folders that could not be deleted at the time
/// (a file was still in use), once they are `min_age` old. A folder marked
/// with [`KEEP_MARKER`] (a failed update's only copy) is kept. Player files
/// are never under these names.
pub(super) fn cleanup_leftovers(root: &Path, min_age: std::time::Duration) -> usize {
    let mut removed = 0;
    for path in leftover_folders(root) {
        let old_enough = fs::symlink_metadata(&path)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age >= min_age);
        if old_enough && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Earlier updates' leftover backup folders in `root`, without those
/// marked with [`KEEP_MARKER`] (Shiraz 2.1: also listed on the storage page).
pub(crate) fn leftover_folders(root: &Path) -> Vec<std::path::PathBuf> {
    const PREFIXES: [&str; 4] = [".shiraz-restore-", ".shiraz-undo-", ".vodka-restore-", ".vodka-undo-"];
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let path = entry.path();
        if path.join(KEEP_MARKER).exists() {
            continue;
        }
        found.push(path);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The release check: install the last published release (unzipped into
    /// `SHIRAZ_UPDATE_FROM`), add a player's files, update it with the new
    /// `SHIRAZ_UPDATE_ZIP` through the updater's own code, and check that
    /// every file of the new release landed and nothing of the player's moved.
    /// Run by the Release workflow before it publishes.
    #[test]
    #[ignore = "needs a previous release and the new zip (Release workflow)"]
    fn update_from_the_last_release_lands_every_file() {
        let from = PathBuf::from(std::env::var_os("SHIRAZ_UPDATE_FROM").expect("SHIRAZ_UPDATE_FROM"));
        let zip_path = PathBuf::from(std::env::var_os("SHIRAZ_UPDATE_ZIP").expect("SHIRAZ_UPDATE_ZIP"));
        update_and_check(&from, &zip_path, &zip_path);
    }

    /// The same with the small update zip (`SHIRAZ_UPDATE_SMALL`), in a second
    /// copy of the last release (`SHIRAZ_UPDATE_FROM_SMALL`): where the updater
    /// would pick it (the runtime files listed in `SHIRAZ_UPDATE_SUMS` already
    /// match), the folder must end up with every file of the full zip.
    #[test]
    #[ignore = "needs a previous release and the new zips (Release workflow)"]
    fn small_update_from_the_last_release_lands_every_file() {
        let var = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name}")));
        let from = var("SHIRAZ_UPDATE_FROM_SMALL");
        let full = var("SHIRAZ_UPDATE_ZIP");
        let small = var("SHIRAZ_UPDATE_SMALL");
        let sums = fs::read_to_string(var("SHIRAZ_UPDATE_SUMS")).unwrap();
        let runtimes = runtime_checksums(&sums);
        assert!(runtimes.len() >= 10, "SHA256SUMS.txt lists only {} runtime files", runtimes.len());
        let mut archive = ZipArchive::new(File::open(&small).unwrap()).unwrap();
        for i in 0..archive.len() {
            let name = archive.by_index(i).unwrap().name().to_owned();
            assert!(
                !runtimes.iter().any(|(rel, _)| allowed_release_entry(&name).as_deref() == Some(rel.as_path())),
                "the small zip carries the runtime file {name}"
            );
        }
        if !runtimes_match(&from, &runtimes) {
            println!("The last release's runtime files differ from this one's, so its updater takes the full zip.");
            return;
        }
        update_and_check(&from, &small, &full);
    }

    /// Update `root` with `zip_path`, then check that it holds every file of
    /// `expected` (the full zip) and that the player's files did not move.
    fn update_and_check(root: &Path, zip_path: &Path, expected: &Path) {
        assert!(root.join("vodka.exe").is_file() && root.join("vodka-launcher.exe").is_file());
        let player = [
            ("data/7952987A/saves/SARC0000", b"a save".as_slice()),
            ("cache/shader-cache.bin", b"an hour of shaders".as_slice()),
            ("launcher-config.json", br#"{"paths":{}}"#.as_slice()),
            ("shiraz-portable.txt", b"".as_slice()),
        ];
        for (rel, bytes) in player {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
        }

        let package = unpack(File::open(zip_path).unwrap(), None).unwrap();
        let running = root.join("vodka-launcher.exe");
        let mut started = None;
        apply(package, root, Some(&running), |target| {
            started = Some(target.to_owned());
            Ok(())
        })
        .unwrap();
        assert_eq!(started.as_deref(), Some(running.as_path()));

        let mut archive = ZipArchive::new(File::open(expected).unwrap()).unwrap();
        let mut checked = 0;
        for i in 0..archive.len() {
            let mut member = archive.by_index(i).unwrap();
            if member.is_dir() {
                continue;
            }
            let rel = allowed_release_entry(member.name())
                .unwrap_or_else(|| panic!("the release ships a file the updater skips: {}", member.name()));
            let mut bytes = Vec::new();
            member.read_to_end(&mut bytes).unwrap();
            assert!(
                fs::read(root.join(&rel)).unwrap() == bytes,
                "{} was not updated",
                rel.display()
            );
            checked += 1;
        }
        assert!(checked > 10, "only {checked} files");
        for (rel, bytes) in player {
            assert_eq!(fs::read(root.join(rel)).unwrap(), bytes, "{rel} changed");
        }
        // Only the running launcher's backup is left, for the new launcher to
        // remove once it starts; no half-done staging files.
        assert!(root.join("vodka-launcher.exe.old").is_file());
        for entry in fs::read_dir(root).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(
                !name.starts_with(".vodka-") && !name.starts_with(".shiraz-") && !name.starts_with(".tmp"),
                "left behind: {name}"
            );
        }
        println!(
            "Updated {} with {}: all {checked} files of the release, the player's files untouched.",
            root.display(),
            zip_path.file_name().unwrap().to_string_lossy()
        );
    }

    #[test]
    fn updates_write_only_shirazs_own_folder() {
        let shiraz = tempfile::tempdir().unwrap();
        let vodka = tempfile::tempdir().unwrap();
        let launcher = shiraz.path().join("vodka-launcher.exe");
        let own_core = shiraz.path().join("vodka.exe");
        let other_core = vodka.path().join("vodka.exe");
        fs::write(&own_core, b"core").unwrap();
        fs::write(&other_core, b"core").unwrap();
        let own = own_folder(&launcher, Path::new("")).unwrap();
        assert_eq!(own, shiraz.path());
        assert_eq!(own_folder(&launcher, &own_core).unwrap(), shiraz.path());
        let refused = own_folder(&launcher, &other_core).unwrap_err().to_string();
        assert!(refused.contains("only its own folder"), "{refused}");
    }

    fn package() -> Package {
        Package {
            entries: vec![
                ("vodka.exe".into(), b"new core".to_vec()),
                ("scripts/get-runtimes.ps1".into(), b"new script".to_vec()),
                (
                    "shader-replace/0123456789abcdef.pixel.dxil".into(),
                    b"new shader".to_vec(),
                ),
            ],
            launcher: Some(b"new launcher".to_vec()),
            vodka: true,
        }
    }

    #[test]
    fn rollback_targets_the_configured_core_without_migrating_settings() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let current = base.join("vodka-launcher.exe");
        let sibling = base.join("vodka.exe");
        let chosen = base.join("separate/vodka.exe");
        let other = base.join("game.exe");
        fs::create_dir(base.join("separate")).unwrap();
        for path in [&sibling, &chosen, &other] {
            fs::write(path, b"fixture").unwrap();
        }
        assert_eq!(rollback_root(base, &current, Path::new("")).unwrap(), base);
        assert!(rollback_root(base, &current, &other).is_err());
        assert!(rollback_root(base, &current, Path::new("vodka.exe")).is_err());
        let file = base.join("launcher-config.json");
        let mut before = b"\xef\xbb\xbf".to_vec();
        serde_json::to_writer(
            &mut before,
            &serde_json::json!({
                "paths":{"larpExe": chosen}, "futureSetting": true
            }),
        )
        .unwrap();
        fs::write(&file, &before).unwrap();
        let err = rollback_root(base, &current, &chosen).unwrap_err();
        assert!(err.to_string().contains("reopen Shiraz"));
        assert_eq!(fs::read(&file).unwrap(), before);
        let before = &before[3..];
        fs::write(&file, before).unwrap();
        assert_eq!(
            rollback_root(base, &current, &chosen).unwrap(),
            base.join("separate")
        );
        assert!(rollback_root(base, &current, &sibling).is_err());
        assert!(rollback_root(base, &current, Path::new("")).is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
        // A second validation runs after download. A deleted config or an
        // empty selection cannot authorize writes beside the previous path.
        fs::remove_file(&file).unwrap();
        for blank in [None, Some(r#"{"paths":{"larpExe":""}}"#), Some("{}")] {
            if let Some(json) = blank {
                fs::write(&file, json).unwrap();
            }
            assert!(rollback_root(base, &current, &chosen).is_err());
            assert_eq!(rollback_root(base, &current, &sibling).unwrap(), base);
            assert_eq!(rollback_root(base, &current, Path::new("")).unwrap(), base);
        }
    }

    #[test]
    fn legacy_runner_cannot_be_a_rollback() {
        let mut writer = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        writer
            .start_file("larp.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"legacy").unwrap();
        assert!(unpack(writer.finish().unwrap(), Some("v0.5.0")).is_err());
    }

    #[cfg(windows)]
    fn deny_rename(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        File::options().read(true).share_mode(1).open(path).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn stage_before_replacing_and_retry_after_real_windows_sharing_violations() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("portable.exe");
        let canonical = root.join("vodka-launcher.exe");
        let core = root.join("vodka.exe");
        let shaders = root.join("shader-replace");
        fs::write(&current, b"portable").unwrap();
        fs::write(&canonical, b"installed").unwrap();
        fs::write(&core, b"original").unwrap();
        let locked = deny_rename(&core);
        let attempt = || apply(package(), root, Some(&current), |_| panic!("stale launch"));

        // A late staging error must be reported before even attempting to move the core.
        fs::write(&shaders, b"obstruction").unwrap();
        let error = attempt().unwrap_err();
        assert!(error.to_string().contains("Not a directory"));
        assert_eq!(fs::read(&shaders).unwrap(), b"obstruction");
        fs::remove_file(&shaders).unwrap();
        assert!(attempt().unwrap_err().to_string().contains("vodka.exe"));
        assert_eq!(fs::read(&core).unwrap(), b"original");
        drop(locked);

        let locked = deny_rename(&canonical);
        for _ in 0..2 {
            let err = attempt().unwrap_err();
            assert!(err.to_string().contains("vodka-launcher.exe"));
            assert_eq!(fs::read(&core).unwrap(), b"original");
            assert_eq!(fs::read(&canonical).unwrap(), b"installed");
            assert_eq!(fs::read(&current).unwrap(), b"portable");
            assert_eq!(fs::read_dir(root).unwrap().count(), 3);
        }
        drop(locked);
        apply(package(), root, Some(&current), |target| {
            assert_eq!(target, canonical);
            assert_eq!(fs::read(target)?, b"new launcher");
            assert_eq!(fs::read(&current)?, b"new launcher");
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(core).unwrap(), b"new core");
    }

    #[test]
    fn missing_staged_file_after_backup_restores_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("vodka.exe");
        fs::write(&dest, b"original").unwrap();
        let mut journal = Journal {
            backups: tempfile::tempdir_in(dir.path()).unwrap(),
            changed: Vec::new(),
            created: Vec::new(),
        };
        let staged = stage(&dest, b"new").unwrap();
        fs::rename(staged.path(), dir.path().join("moved")).unwrap();
        let err = journal.replace(&dest, staged, b"new", false).unwrap_err();
        assert!(!dest.exists());
        assert!(journal.restore(err).to_string().contains("Installing"));
        assert_eq!(fs::read(dest).unwrap(), b"original");
    }

    #[test]
    fn rollback_keeps_a_recreated_retired_file_and_the_original() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("shader.dxil");
        fs::write(&dest, b"original").unwrap();
        let mut journal = Journal {
            backups: tempfile::tempdir_in(root.path()).unwrap(),
            changed: Vec::new(),
            created: Vec::new(),
        };
        let backup = journal.backups.path().join("0");
        journal.retire(&dest).unwrap();
        fs::write(&dest, b"another process").unwrap();
        let error = journal.restore(anyhow!("failed update")).to_string();
        assert_eq!(fs::read(dest).unwrap(), b"another process");
        assert_eq!(fs::read(&backup).unwrap(), b"original");
        assert!(error.contains(&backup.display().to_string()));
    }

    #[test]
    fn failed_launch_preserves_files_replaced_by_another_process() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("vodka-launcher.exe");
        let script = root.join("scripts/get-runtimes.ps1");
        let shader = root.join("shader-replace/0123456789abcdef.pixel.dxil");
        fs::write(&current, b"original launcher").unwrap();
        fs::create_dir_all(script.parent().unwrap()).unwrap();
        fs::write(&script, b"original script").unwrap();
        let error = apply(package(), root, Some(&current), |_| {
            fs::remove_file(&script)?;
            fs::write(&script, b"another script")?;
            fs::write(&shader, b"another shader")?;
            bail!("launch failed")
        })
        .unwrap_err();
        assert_eq!(fs::read(&script).unwrap(), b"another script");
        assert_eq!(fs::read(&shader).unwrap(), b"another shader");
        assert_eq!(fs::read(&current).unwrap(), b"original launcher");
        let recovery = fs::read_dir(root)
            .unwrap()
            .flatten()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".shiraz-restore-")
            })
            .unwrap();
        assert!(
            error
                .to_string()
                .contains(&recovery.path().display().to_string())
        );
        assert!(
            fs::read_dir(recovery.path())
                .unwrap()
                .flatten()
                .any(|entry| fs::read(entry.path()).unwrap() == b"original script")
        );
    }

    #[test]
    fn a_successful_update_keeps_no_copy_of_the_old_release() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("vodka-launcher.exe");
        fs::write(&current, b"old launcher").unwrap();
        fs::write(root.join("vodka.exe"), b"old core").unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data/save.bin"), b"save").unwrap();
        fs::write(root.join("launcher-config.json"), b"{}").unwrap();
        apply(package(), root, Some(&current), |_| Ok(())).unwrap();
        assert_eq!(fs::read(root.join("vodka.exe")).unwrap(), b"new core");
        assert_eq!(fs::read(root.join("data/save.bin")).unwrap(), b"save");
        assert_eq!(fs::read(root.join("launcher-config.json")).unwrap(), b"{}");
        let mut names: Vec<String> = fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        // Only the running launcher's own image, which the new launcher removes.
        assert!(names.iter().all(|name| !name.starts_with(".shiraz-") && !name.starts_with(".vodka-")), "{names:?}");
        let old_core = names.iter().any(|name| {
            let path = root.join(name);
            path.is_file() && fs::read(&path).unwrap() == b"old core"
        });
        assert!(!old_core, "{names:?}");
    }

    #[test]
    fn a_stale_launcher_backup_no_longer_blocks_the_next_update() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("vodka-launcher.exe");
        fs::write(&current, b"old launcher").unwrap();
        let stale = root.join("vodka-launcher.exe.old");
        fs::write(&stale, b"MZ...VODKA-BUILD-ID:123456789abc-20261212000000;launcher-config.json").unwrap();
        apply(package(), root, Some(&current), |_| Ok(())).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"new launcher");
        assert_eq!(fs::read(&stale).unwrap(), b"old launcher");

        // A file Shiraz did not write under that name still stops the update.
        fs::write(&stale, b"someone else's file").unwrap();
        let error = apply(package(), root, Some(&current), |_| Ok(())).unwrap_err();
        assert!(format!("{error:#}").contains("A launcher backup already exists"), "{error:#}");
        assert_eq!(fs::read(&stale).unwrap(), b"someone else's file");
    }

    #[test]
    fn leftover_backup_folders_are_removed_unless_marked_to_keep() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in [".shiraz-restore-a", ".vodka-restore-b", ".shiraz-undo-c", ".vodka-undo-d", ".shiraz-restore-kept"] {
            fs::create_dir(root.join(name)).unwrap();
            fs::write(root.join(name).join("0"), b"old").unwrap();
        }
        mark_kept(&root.join(".shiraz-restore-kept"));
        fs::create_dir(root.join("data")).unwrap();
        fs::write(root.join(".shiraz-restore-file"), b"not a folder").unwrap();
        // Too new: an update may still be using them.
        assert_eq!(cleanup_leftovers(root, std::time::Duration::from_secs(3600)), 0);
        assert_eq!(cleanup_leftovers(root, std::time::Duration::ZERO), 4);
        let mut left: Vec<String> = fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, [".shiraz-restore-file", ".shiraz-restore-kept", "data"]);
    }

    #[test]
    fn rollback_accepts_an_already_removed_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("vodka-launcher.exe");
        fs::write(&current, b"old").unwrap();
        let err = apply(package(), root, Some(&current), |_| {
            fs::remove_file(root.join("vodka.exe"))?;
            bail!("launch failed")
        })
        .unwrap_err();
        let err = err.to_string();
        assert!(err.starts_with("launch failed") && err.contains("every file was put back"), "{err}");
        assert_eq!(fs::read(current).unwrap(), b"old");
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn blocked_restore_keeps_originals_even_after_launcher_cleanup() {
        for separate in [false, true] {
            check_blocked_restore(separate, false);
            check_blocked_restore(separate, true);
        }
    }

    #[cfg(windows)]
    fn check_blocked_restore(separate: bool, lock_original: bool) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let core = root.join("vodka.exe");
        let portable = tempfile::tempdir().unwrap();
        let launcher_dir = if separate { portable.path() } else { root };
        let current = launcher_dir.join("vodka-launcher.exe");
        let previous = b"MZ...VODKA-BUILD-ID:123456789abc-20261212000000;launcher-config.json";
        fs::write(&current, previous).unwrap();
        fs::write(&core, b"original").unwrap();
        let mut locks = None;
        let error = apply(package(), root, Some(&current), |_| {
            let locked = if lock_original {
                append_suffix(&current, ".old")
            } else {
                current.clone()
            };
            locks = Some((deny_rename(&core), deny_rename(&locked)));
            bail!("launch failed")
        })
        .unwrap_err()
        .to_string();
        drop(locks);
        cleanup_backup(&append_suffix(&current, ".old"));
        assert!(error.contains("launch failed") && error.contains("Could not restore"));
        assert!(!root.join("scripts").exists());
        assert!(!root.join("shader-replace").exists());
        let mut originals = Vec::new();
        for entry in fs::read_dir(root)
            .unwrap()
            .chain(fs::read_dir(portable.path()).unwrap())
            .flatten()
        {
            if entry.path().is_dir() {
                for backup in fs::read_dir(entry.path()).unwrap().flatten() {
                    if backup.file_name() == KEEP_MARKER {
                        continue;
                    }
                    assert!(error.contains(&backup.path().display().to_string()));
                    originals.push(fs::read(backup.path()).unwrap());
                }
            }
        }
        assert!(originals.contains(&b"original".to_vec()));
        assert!(originals.contains(&previous.to_vec()));
    }

    #[test]
    fn failed_self_replace_or_start_restores_files_and_pruned_shaders() {
        for blocked in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let current = root.join("renamed.exe");
            let old = append_suffix(&current, ".old");
            let original = [
                "vodka.exe",
                "renamed.exe",
                "vodka-launcher.exe",
                "shader-replace/adc5c689b0552cc2.mesh.dxil",
                "mods/sample.dll",
                "cache/file",
                "data/settings.ini",
            ];
            for name in original {
                let path = root.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, name).unwrap();
            }
            if blocked {
                fs::write(&old, b"previous").unwrap();
            }
            let mut called = false;
            let error = apply(package(), root, Some(&current), |target| {
                called = true;
                assert_eq!(fs::read(target).unwrap(), b"new launcher");
                assert_eq!(fs::read(&current).unwrap(), b"new launcher");
                bail!("synthetic launch failure")
            });
            assert!(error.is_err());
            assert_eq!(called, !blocked);
            assert_eq!(old.exists(), blocked);
            if blocked {
                assert_eq!(fs::read(&old).unwrap(), b"previous");
                assert!(error.unwrap_err().to_string().contains("reopen Shiraz"));
            }
            for name in original {
                assert_eq!(fs::read(root.join(name)).unwrap(), name.as_bytes());
            }
            assert!(!root.join("scripts").exists());
            assert!(
                !root
                    .join("shader-replace/0123456789abcdef.pixel.dxil")
                    .exists()
            );
        }
    }

    #[test]
    fn successful_install_preserves_unrelated_shader_and_user_state() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("vodka-launcher.exe");
        fs::write(&current, b"old launcher").unwrap();
        let custom = [
            "shader-replace/1111222233334444.pixel.dxil",
            "data/settings.ini",
            "larp.exe",
            "mods/vise.dll",
            "cache/test",
            "launcher-config.json",
            "saves/slot",
        ];
        for name in custom {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        apply(package(), root, Some(&current), |path| {
            assert_eq!(path, current);
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"new launcher");
        assert_eq!(
            fs::read(append_suffix(&current, ".old")).unwrap(),
            b"old launcher"
        );
        for name in custom {
            assert_eq!(fs::read(root.join(name)).unwrap(), name.as_bytes());
        }
    }

    #[test]
    #[ignore = "Pass an official release ZIP and its tag via VODKA_TEST_RELEASE_ZIP and VODKA_TEST_RELEASE_TAG"]
    fn verify_downloaded_history_fixture() {
        let file = File::open(std::env::var_os("VODKA_TEST_RELEASE_ZIP").unwrap()).unwrap();
        let tag = std::env::var("VODKA_TEST_RELEASE_TAG").unwrap();
        let package = unpack(file, Some(&tag)).unwrap();
        assert!(package.vodka && package.launcher.is_some());
        assert!(
            package
                .entries
                .iter()
                .any(|(rel, _)| rel.starts_with("shader-replace"))
        );

        // Exercise the actual replacement journal with release-sized files.
        // Keep the fixture hermetic: validate the launch target, never run it.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let current = root.join("vodka-launcher.exe");
        let core = root.join("vodka.exe");
        fs::write(&current, b"previous launcher").unwrap();
        fs::write(&core, b"previous runtime").unwrap();
        let config = root.join("launcher-config.json");
        fs::write(&config, b"preserve me").unwrap();
        apply(package, root, Some(&current), |target| {
            ensure!(target == current, "Wrong restart path");
            history::verify_pair(&tag, &fs::read(&core)?, &fs::read(target)?)
        })
        .unwrap();
        assert_eq!(fs::read(&config).unwrap(), b"preserve me");
        assert_eq!(
            fs::read(append_suffix(&current, ".old")).unwrap(),
            b"previous launcher"
        );
    }
}
