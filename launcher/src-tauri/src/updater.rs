use std::{
    cmp::Ordering,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tempfile::NamedTempFile;
use zip::ZipArchive;

use crate::{config::Config, process};

mod history;
mod install;
pub use history::previous_releases;
pub(crate) use install::leftover_folders;

pub const REPO: &str = "2archiver/Shiraz";

/// Where releases are published. Shiraz: GitHub only. Shiraz 3.3: VODKA's
/// mirror on git.gtahub.st, never asked (it would install VODKA over Shiraz)
/// and kept only for a network test, is gone with VODKA itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    GitHub,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::GitHub => "GitHub",
        }
    }

    fn api(self) -> String {
        match self {
            Source::GitHub => format!("https://api.github.com/repos/{REPO}/releases"),
        }
    }

    fn page(self) -> String {
        match self {
            Source::GitHub => format!("https://github.com/{REPO}/releases"),
        }
    }
}
pub const ASSET_NAME: &str = "shiraz-win64.zip";
pub const CHECKSUMS_NAME: &str = "SHA256SUMS.txt";
/// The small update zip: the full zip without the FSR, XeSS and DittoSR
/// runtimes (about 130 MB of it), which an update leaves in place.
pub const UPDATE_ASSET_NAME: &str = "shiraz-update-win64.zip";
/// SHA256SUMS.txt lists each runtime file of the full zip as
/// `<sha256>  runtime/<folder>/<file>`; older updaters look only for their zip.
const RUNTIME_PREFIX: &str = "runtime/";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Shiraz 3.1: a version as people see it. From 3.1 on Shiraz numbers its
/// releases in two parts ("Shiraz 3.1"; tags too from 3.5 on, `v3.5`); Cargo and Tauri still
/// need three (`3.1.0`), so a `.0` patch is left off where it is shown.
/// `3.1.0` and `v3.1` read `3.1`, `3.1.2` stays `3.1.2`, and anything else
/// (a pre-release, build metadata, `dev`) is shown as it is.
pub fn shown_version(raw: &str) -> String {
    let v = raw.trim();
    let v = v.strip_prefix('v').or_else(|| v.strip_prefix('V')).unwrap_or(v);
    let parts: Vec<&str> = v.split('.').collect();
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if parts.len() == 3 && parts.iter().all(|p| numeric(p)) && parts[2] == "0" {
        format!("{}.{}", parts[0], parts[1])
    } else {
        v.to_owned()
    }
}

const MAX_RELEASE_ZIP: u64 = 256 * 1024 * 1024;
const MAX_RELEASE_MEMBER: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_url: String,
    pub notes: String,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    /// The small update zip, when the release has one.
    pub update_url: Option<String>,
    pub update_size: Option<u64>,
    pub checksums_url: Option<String>,
    /// Which release host this came from ("GitHub").
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub stage: String,
    pub message: String,
    pub bytes: u64,
    pub total: Option<u64>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    name: Option<String>,
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: String,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => compare_prerelease(&self.pre, &other.pre),
            })
    }
}

/// Orders two non-empty pre-release strings by SemVer 2.0.0 rule 11.4:
/// dot-separated identifiers are compared left to right, numeric identifiers
/// compare by value (so `beta.2 < beta.10`), numeric identifiers sort below
/// alphanumeric ones, alphanumeric identifiers compare in ASCII order, and
/// when one list is a prefix of the other the shorter list sorts first
/// (`alpha < alpha.1`).
fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = compare_identifier(x, y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn compare_identifier(a: &str, b: &str) -> Ordering {
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    match (numeric(a), numeric(b)) {
        (true, true) => {
            // Compare by value without parsing, so arbitrarily long numbers
            // cannot overflow. Leading zeros are not valid SemVer, but if a
            // tag has them they are ignored for the value and only break ties,
            // which keeps `Ord` consistent with the derived `Eq`.
            let x = a.trim_start_matches('0');
            let y = b.trim_start_matches('0');
            x.len()
                .cmp(&y.len())
                .then_with(|| x.cmp(y))
                .then_with(|| a.cmp(b))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    // Build metadata (`+...`) carries no precedence in SemVer, so drop it.
    let stripped = stripped.split_once('+').map_or(stripped, |(v, _)| v);
    let (core, pre) = match stripped.split_once('-') {
        Some((c, p)) => (c, p.to_owned()),
        None => (stripped, String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn parse_checksum(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && (name.eq_ignore_ascii_case(filename)
                || Path::new(name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(filename)))
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// The runtime files a release's full zip carries, from its SHA256SUMS.txt.
fn runtime_checksums(contents: &str) -> Vec<(PathBuf, String)> {
    contents
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let rel = parts.next()?.trim_start_matches('*').strip_prefix(RUNTIME_PREFIX)?;
            if parts.next().is_some() || hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            Some((allowed_release_entry(rel)?, hash.to_ascii_lowercase()))
        })
        .collect()
}

fn file_sha256(path: &Path) -> Option<String> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

/// Whether Shiraz's folder already holds every runtime file the release
/// lists, byte for byte: then the small zip leaves the folder exactly as the
/// full zip would. A missing, changed or replaced file means the full zip.
fn runtimes_match(dir: &Path, runtimes: &[(PathBuf, String)]) -> bool {
    !runtimes.is_empty()
        && runtimes
            .iter()
            .all(|(rel, expected)| file_sha256(&dir.join(rel)).is_some_and(|actual| actual == *expected))
}

/// Which archive to download: the small one when the release has it and the
/// installed runtimes already match, else the full zip.
fn choose_archive<'a>(info: &'a UpdateInfo, sums_text: &str, dir: &Path) -> Result<(&'static str, &'a str, String, Option<u64>)> {
    if let (Some(url), Some(hash)) = (info.update_url.as_deref(), parse_checksum(sums_text, UPDATE_ASSET_NAME))
        && allowed_update_url(url)
        && runtimes_match(dir, &runtime_checksums(sums_text))
    {
        return Ok((UPDATE_ASSET_NAME, url, hash, info.update_size));
    }
    let url = info.asset_url.as_deref().context("Release is missing shiraz-win64.zip")?;
    let hash = parse_checksum(sums_text, ASSET_NAME)
        .with_context(|| format!("SHA256SUMS.txt did not contain a SHA-256 entry for {ASSET_NAME}"))?;
    Ok((ASSET_NAME, url, hash, info.asset_size))
}

fn allowed_update_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    matches!(
        host,
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "uploads.github.com"
    )
}

fn http_client(timeout: Duration) -> Result<Client> {
    Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(timeout)
        .user_agent(format!("Shiraz-Launcher/{CURRENT_VERSION}"))
        .build()
        .context("Creating HTTP client for updater")
}

/// The old launcher can still be running when the new one starts. Retry
/// cleanup on the next launch, without treating arbitrary .old files as ours.
/// Shiraz: keep trying for about 15 s in the background (the old launcher
/// is usually still exiting), then remove earlier updates' leftover backup
/// folders, so no previous version stays in Shiraz's folder.
pub fn cleanup_old_launcher() {
    let Ok(exe) = std::env::current_exe() else { return };
    let old = append_suffix(&exe, ".old");
    let folder = exe.parent().map(Path::to_owned);
    let _ = std::thread::Builder::new().name("shiraz-update-cleanup".into()).spawn(move || {
        for _ in 0..30 {
            cleanup_backup(&old);
            if fs::symlink_metadata(&old).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if let Some(folder) = folder {
            install::cleanup_leftovers(&folder, Duration::from_secs(600));
        }
    });
}

fn cleanup_backup(path: &Path) {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.is_file()
        && meta.len() <= MAX_RELEASE_MEMBER
        && let Ok(bytes) = fs::read(path)
        && history::launcher_backup(&bytes)
    {
        let _ = fs::remove_file(path);
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// The latest Shiraz release, from GitHub.
pub fn check() -> Result<UpdateInfo> {
    check_source(Source::GitHub).map_err(|github| anyhow!("Could not check for updates. GitHub: {github:#}"))
}

fn check_source(source: Source) -> Result<UpdateInfo> {
    history::release(source, None)
}

fn emit_progress(app: &AppHandle, stage: &str, message: impl Into<String>, bytes: u64, total: Option<u64>) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: stage.to_owned(),
            message: message.into(),
            bytes,
            total,
        },
    );
}

fn download_verified_zip(
    app: &AppHandle,
    client: &Client,
    info: &UpdateInfo,
    dir: &Path,
) -> Result<NamedTempFile> {
    let asset_url = info
        .asset_url
        .as_deref()
        .context("Release is missing shiraz-win64.zip")?;
    ensure!(
        allowed_update_url(asset_url),
        "Refusing download from an unknown host"
    );

    let checksums_url = info
        .checksums_url
        .as_deref()
        .context("Release is missing SHA256SUMS.txt — cannot verify update integrity")?;
    ensure!(
        allowed_update_url(checksums_url),
        "Refusing checksums from an unknown host"
    );

    emit_progress(
        app,
        "checking",
        format!("Fetching checksums for v{}…", info.latest_version),
        0,
        info.asset_size,
    );
    let sums_resp = client
        .get(checksums_url)
        .send()
        .context("Downloading SHA256SUMS.txt")?;
    ensure!(
        sums_resp.status().is_success(),
        "SHA256SUMS.txt download returned HTTP {}",
        sums_resp.status()
    );
    let sums_text = history::response_text(sums_resp, 64 * 1024).context("Reading SHA256SUMS.txt")?;
    let (asset_name, asset_url, expected_hash, asset_size) = choose_archive(info, &sums_text, dir)?;
    ensure!(
        allowed_update_url(asset_url),
        "Refusing download from an unknown host"
    );

    emit_progress(
        app,
        "downloading",
        format!("Downloading Shiraz v{}…", info.latest_version),
        0,
        asset_size,
    );
    // Literal contexts: the launcher matches "Downloading <file>" to show the error.
    let sent = client.get(asset_url).send();
    let mut response = if asset_name == UPDATE_ASSET_NAME {
        sent.context("Downloading shiraz-update-win64.zip")?
    } else {
        sent.context("Downloading shiraz-win64.zip")?
    };
    ensure!(
        response.status().is_success(),
        "Update download returned HTTP {}",
        response.status()
    );
    ensure!(allowed_update_url(response.url().as_str()), "Unexpected download host");
    let total = response.content_length().or(asset_size);
    if let Some(len) = total {
        ensure!(len <= MAX_RELEASE_ZIP, "Update archive exceeds size limit");
    }

    let mut temp = NamedTempFile::new_in(dir)
        .or_else(|_| NamedTempFile::new())
        .context("Creating temporary download file")?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    loop {
        let n = response
            .read(&mut buffer)
            .context("Reading update archive")?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        ensure!(
            downloaded <= MAX_RELEASE_ZIP,
            "Update archive exceeded size limit"
        );
        hasher.update(&buffer[..n]);
        temp.write_all(&buffer[..n])
            .context("Writing update archive")?;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            emit_progress(
                app,
                "downloading",
                format!("Downloading Shiraz v{}…", info.latest_version),
                downloaded,
                total,
            );
            last_emit = Instant::now();
        }
    }
    if let Some(expected) = asset_size {
        ensure!(downloaded == expected, "Release size differs from the published metadata");
    }
    temp.flush().context("Flushing update archive")?;
    temp.as_file_mut().seek(SeekFrom::Start(0))?;

    emit_progress(
        app,
        "verifying",
        "Verifying SHA-256 checksum…",
        downloaded,
        total,
    );
    let actual_hash = format!("{:x}", hasher.finalize());
    ensure!(
        actual_hash.eq_ignore_ascii_case(&expected_hash),
        "SHA-256 mismatch for {asset_name}: expected {expected_hash}, got {actual_hash}"
    );

    Ok(temp)
}

/// Where a file of a Shiraz release archive goes, relative to Shiraz's folder.
///
/// Every file in the release is installed, so a new runtime, licence or
/// shader in a later release always arrives with the update (an allowlist
/// here silently left new files behind). The archive itself is checked
/// against the release's SHA-256 before this runs. Skipped: unsafe paths
/// (absolute, `..`, Windows device names and aliases such as a trailing dot,
/// a trailing space or `:stream`), and the folders and files that belong to
/// the player: `data` (saves), `cache` (shaders), the launcher's settings,
/// the portable markers, logs, mods and the browser data.
fn allowed_release_entry(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./");
    if trimmed.is_empty() || trimmed.ends_with('/') || trimmed.starts_with('/') {
        return None;
    }
    let mut clean = PathBuf::new();
    for part in trimmed.split('/') {
        if !safe_component(part) {
            return None;
        }
        clean.push(part);
    }
    let first = clean.components().next()?.as_os_str().to_str()?.to_ascii_lowercase();
    let protected = matches!(
        first.as_str(),
        "data" | "cache" | "webview" | "logs" | "mods" | "saves" | "backups"
            | "launcher-config.json" | "shiraz-portable.txt" | "vodka-portable.txt"
            | "bindings.ini" | "launcher.log"
    ) || first.starts_with(".vodka-")
        || first.starts_with(".shiraz-")
        || first.ends_with(".old");
    (!protected).then_some(clean)
}

/// One plain file or folder name that Windows reads as itself.
fn safe_component(part: &str) -> bool {
    if part.is_empty() || part == "." || part == ".." || part.ends_with('.') || part.ends_with(' ') {
        return false;
    }
    if part
        .chars()
        .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let chars: Vec<char> = stem.chars().collect();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && chars.len() == 4
            && (chars[3].is_ascii_digit() || matches!(chars[3], '¹' | '²' | '³')));
    !device
}

#[cfg(test)]
fn apply_archive(archive_file: File, install_dir: &Path) -> Result<(Option<Vec<u8>>, bool)> {
    let package = install::unpack(archive_file, None)?;
    install::apply(package, install_dir, None, |_| Ok(()))
}

// Claim either shutdown or the file transaction under one lock. A separate
// "busy" flag checked only by CloseRequested would race a finishing download.
// The UI thread never waits while the installer is modifying/restoring files.
#[derive(Default)]
struct CloseGate(std::sync::Mutex<bool>);

impl CloseGate {
    fn begin_close(&self) -> bool {
        match self.0.try_lock() {
            Ok(mut closing) => {
                *closing = true;
                true
            }
            Err(std::sync::TryLockError::WouldBlock) => false,
            Err(std::sync::TryLockError::Poisoned(_)) => true,
        }
    }

    fn begin_install(&self) -> Result<std::sync::MutexGuard<'_, bool>> {
        let closing = self.0.try_lock().map_err(|_| anyhow!("Another update is in progress"))?;
        ensure!(!*closing, "Shiraz is closing");
        Ok(closing)
    }
}

static CLOSE_GATE: CloseGate = CloseGate(std::sync::Mutex::new(false));

pub fn begin_close() -> bool {
    CLOSE_GATE.begin_close()
}

// Forward validation and portable relaunch adapted from pLexiiCoGrapher's #1394.
struct UpdateTarget<'a> {
    base: &'a Path,
    current: &'a Path,
    selected: &'a Path,
    rollback: bool,
}

impl UpdateTarget<'_> {
    fn root(&self) -> Result<PathBuf> {
        let dir = if self.rollback {
            install::rollback_root(self.base, self.current, self.selected)?
        } else {
            let exe = if self.selected.as_os_str().is_empty() {
                self.current
            } else {
                ensure!(
                    self.selected.file_name().is_some_and(|name| {
                        name.eq_ignore_ascii_case("vodka.exe") || name.eq_ignore_ascii_case("larp.exe")
                    }),
                    "Select the VODKA executable (vodka.exe)"
                );
                crate::config::validate_path("larpExe", self.selected)?;
                self.selected
            };
            exe.parent()
                .filter(|dir| dir.is_absolute() && dir.is_dir())
                .context("Could not determine Shiraz's folder")?
                .to_owned()
        };
        // Shiraz writes only the folder it runs from, never a vodka.exe
        // elsewhere (that may be VODKA's own install).
        let own = install::own_folder(self.current, Path::new(""))?.canonicalize()?;
        let dir = dir.canonicalize()?;
        ensure!(
            dir == own,
            "Shiraz updates only its own folder ({}), but the game is set to run from {}. Choose the vodka.exe in Shiraz's folder in Settings, then update again.",
            own.display(),
            dir.display()
        );
        Ok(dir)
    }

    fn apply(
        &self,
        original_root: &Path,
        package: install::Package,
        launch: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        // Recheck the runner and any saved rollback selection after download.
        // A junction may now resolve to a different, equally valid install.
        ensure!(
            self.root()? == original_root,
            "Could not determine Shiraz's folder"
        );
        install::apply(package, original_root, Some(self.current), |_| {
            // The journal replaces this exact executable too. Relaunch it so
            // portable paths and renamed launchers retain their .old cleanup.
            // Only its bootstrap may migrate legacy settings.
            launch(self.current)
        })?;
        Ok(())
    }
}

/// Whether a failed download is worth a second try: not when the release
/// itself is refused (an unknown host, a missing file or size limit).
fn retry_download(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}");
    !["Refusing", "Unexpected download host", "is missing", "size limit"]
        .iter()
        .any(|word| text.contains(word))
}

/// Resolve the selected tag again. Only the official release hosts determine what to install.
pub fn install_and_restart(app: &AppHandle, base: &Path, core_exe: &Path, version: Option<&str>) -> Result<UpdateInfo> {
    let mut info = match version {
        Some(tag) => history::rollback(tag)?,
        None => check()?,
    };
    if version.is_none() && !info.update_available {
        bail!("Shiraz v{} is already up to date", info.current_version);
    }

    let current_exe = std::env::current_exe().context("Locating current launcher executable")?;
    let target = UpdateTarget {
        base,
        current: &current_exe,
        selected: core_exe,
        rollback: version.is_some(),
    };
    let install_dir = target.root()?;

    let client = http_client(Duration::from_secs(300))?;
    // Shiraz: GitHub only (VODKA's mirror would install VODKA).
    // Shiraz: a dropped or stalled download is tried again (3 tries in all)
    // instead of failing the update; the checksum is checked on every try.
    let mut tries = 0;
    let temp = loop {
        tries += 1;
        match download_verified_zip(app, &client, &info, &install_dir) {
            Ok(temp) => break temp,
            Err(error) if tries < 3 && retry_download(&error) => {
                emit_progress(
                    app,
                    "downloading",
                    format!("Download interrupted, trying again ({} of 3)…", tries + 1),
                    0,
                    None,
                );
                std::thread::sleep(Duration::from_secs(2));
            }
            Err(error) => return Err(error),
        }
    };
    let archive = temp.reopen().context("Reopening downloaded update archive")?;
    let package = install::unpack(archive, version)?;

    let transaction = CLOSE_GATE.begin_install()?;
    emit_progress(
        app,
        "installing",
        format!("Installing Shiraz v{}…", info.latest_version),
        0,
        None,
    );
    target.apply(&install_dir, package, |exe| {
        emit_progress(
            app,
            "restarting",
            format!("Installed v{} - restarting Shiraz...", info.latest_version),
            0,
            None,
        );
        process::command(exe)
            .spawn()
            .with_context(|| format!("Relaunching {}", exe.display()))?;
        Ok(())
    })?;
    drop(transaction);
    app.exit(0);
    Ok(info)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_dropped_downloads_are_tried_again() {
        assert!(retry_download(&anyhow!("error sending request").context("Downloading shiraz-update-win64.zip")));
        assert!(retry_download(&anyhow!("Release size differs from the published metadata")));
        assert!(!retry_download(&anyhow!("Refusing download from an unknown host")));
        assert!(!retry_download(&anyhow!("Unexpected download host")));
        assert!(!retry_download(&anyhow!("Release is missing shiraz-win64.zip")));
        assert!(!retry_download(&anyhow!("Update archive exceeded size limit")));
    }

    #[test]
    fn cleanup_leaves_unrelated_backups_and_runners_untouched() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("vodka-launcher.exe.old");
        let runner = b"MZ...VODKA-BUILD-ID:123456789abc-20261212000000;";
        for data in [b"manual backup".as_slice(), runner.as_slice()] {
            fs::write(&old, data).unwrap();
            cleanup_backup(&old);
            assert_eq!(fs::read(&old).unwrap(), data);
        }
        fs::write(&old, [runner.as_slice(), b"launcher-config.json"].concat()).unwrap();
        cleanup_backup(&old);
        assert!(!old.exists());
    }

    #[test]
    fn closing_during_a_download_prevents_late_installation() {
        let gate = CloseGate::default();
        assert!(gate.begin_close());
        assert!(gate.begin_install().is_err());
    }

    #[test]
    fn close_is_blocked_through_install_and_restore_but_released_on_error() {
        let gate = CloseGate::default();
        let failed = (|| -> Result<()> {
            let _guard = gate.begin_install()?;
            assert!(!gate.begin_close());
            assert!(gate.begin_install().is_err());
            assert!(!gate.begin_close());
            bail!("install failure")
        })();
        assert!(failed.is_err());
        assert!(gate.begin_close());
    }

    #[test]
    fn every_release_file_is_installed_but_the_players_files_never_are() {
        for path in [
            "vodka.exe",
            "vodka-launcher.exe",
            "linux/run.sh",
            "linux/build.sh",
            "licenses/Open-Frame-gen-LICENSE.txt",
            "fsr/amd_fidelityfx_loader_dx12.dll",
            "d3d12/D3D12Core.dll",
            "shader-replace/nvidia-od/191ecaed66eea3b1.compute.dxil",
            "shader-replace/0123456789abcdef.pixel.views",
            "SDL3.dll",
            "native/shiraz-native-start.exe",
            "native/shiraz_native.dll",
        ] {
            assert!(super::allowed_release_entry(path).is_some(), "{path:?}");
        }
        for path in [
            "data/7952987A/saves/SARC0000",
            "Data/settings.ini",
            "cache/shaders.bin",
            "launcher-config.json",
            "LAUNCHER-CONFIG.JSON",
            "shiraz-portable.txt",
            "vodka-portable.txt",
            "webview/Local State",
            "logs/launcher.log",
            "mods/a.txt",
            "vodka-launcher.exe.old",
            ".vodka-restore-1/0",
            ".shiraz-restore-1/0",
            "linux/../run.sh",
            "../escape.txt",
            "/etc/passwd",
            "C:/Windows/x.dll",
        ] {
            assert!(super::allowed_release_entry(path).is_none(), "{path:?}");
        }
    }

    #[test]
    fn release_allowlist_excludes_win32_aliases() {
        for path in [
            "vodka.exe.",
            "vodka-launcher.exe ",
            "scripts/get-runtimes.ps1:stream",
            "scripts./get-runtimes.ps1",
            "scripts/get-runtimes.ps1.",
            "scripts/NUL",
            "licenses/CONOUT$",
            "scripts/COM1.txt",
            "scripts/.. /vodka.exe",
            "shader-replace/0123456789abcdef.pixel.dxil ",
            "shader-replace/LPT9.dxil",
            "shader-replace/0123456789abcdef.pixel.dxil::$DATA",
            "shader-replace/nvidia-od./191ecaed66eea3b1.compute.dxil",
        ] {
            assert!(allowed_release_entry(path).is_none(), "{path:?}");
        }
        assert!(allowed_release_entry(r".\scripts\get-runtimes.ps1").is_some());
    }

    use super::*;
    use zip::write::SimpleFileOptions;

    fn update_package() -> install::Package {
        let mut zip = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        for name in ["vodka.exe", "vodka-launcher.exe"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"replacement").unwrap();
        }
        install::unpack(zip.finish().unwrap(), None).unwrap()
    }

    #[test]
    fn update_target_rejects_invalid_or_changed_runners_before_writes() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let current = base.join("launcher.exe");
        let runner = base.join("vodka.exe");
        let other = base.join("other");
        fs::create_dir(&other).unwrap();
        fs::write(&current, b"launcher").unwrap();
        fs::write(&runner, b"original").unwrap();
        fs::write(other.join("game.exe"), b"unrelated").unwrap();
        let target = UpdateTarget { base, current: &current, selected: &runner, rollback: false };
        for path in [
            other.clone(),
            other.join("game.exe"),
            other.join("larp.exe"),
            "vodka.exe".into(),
        ] {
            assert!(UpdateTarget { selected: &path, ..target }.root().is_err());
        }
        let root = target.root().unwrap();
        assert_eq!(root, base.canonicalize().unwrap());
        // A valid runner in a different directory cannot authorize the original destination.
        let changed = other.join("vodka.exe");
        fs::write(&changed, b"other").unwrap();
        let redirected = UpdateTarget { selected: &changed, ..target };
        assert!(redirected.apply(&root, update_package(), |_| panic!()).is_err());
        // Even an unchanged directory loses rollback authorization if the
        // saved external selection disappears while downloading.
        let config = base.join("launcher-config.json");
        let saved = serde_json::json!({"paths": {"larpExe": changed}});
        fs::write(&config, saved.to_string()).unwrap();
        let rollback = UpdateTarget { rollback: true, ..redirected };
        // Shiraz never rolls back a folder other than its own.
        assert!(rollback.root().is_err());
        fs::remove_file(&config).unwrap();
        assert_eq!(fs::read(&changed).unwrap(), b"other");
        assert_eq!(fs::read(&runner).unwrap(), b"original");
        fs::remove_file(&runner).unwrap();
        assert!(target.apply(&root, update_package(), |_| panic!()).is_err());
        assert!(!runner.exists());
        fs::create_dir(&runner).unwrap();
        assert!(target.root().is_err());
        assert_eq!(fs::read(&current).unwrap(), b"launcher");
        assert!(!base.join("vodka-launcher.exe").exists());
    }

    #[test]
    fn update_target_empty_selection_keeps_renamed_launcher_on_update_and_rollback() {
        for rollback in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path();
            let current = base.join("renamed.exe");
            fs::write(&current, b"launcher").unwrap();
            if rollback {
                fs::write(base.join("vodka.exe"), b"original").unwrap();
            }
            let target = UpdateTarget { base, current: &current, selected: Path::new(""), rollback };
            let root = target.root().unwrap();
            target.apply(&root, update_package(), |exe| {
                assert_eq!(exe, current);
                assert_eq!(fs::read(append_suffix(exe, ".old")).unwrap(), b"launcher");
                assert_eq!(fs::read(exe).unwrap(), b"replacement");
                Ok(())
            }).unwrap();
            assert_eq!(fs::read(base.join("vodka.exe")).unwrap(), b"replacement");
            assert_eq!(fs::read(base.join("vodka-launcher.exe")).unwrap(), b"replacement");
            assert!(!base.join("launcher-config.json").exists());
        }
    }

    #[test]
    fn update_target_refuses_a_runner_outside_shiraz_folder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let current = base.join("portable.exe");
        let runner = base.join("separate/vodka.exe");
        fs::create_dir(base.join("separate")).unwrap();
        fs::write(&runner, b"vodka").unwrap();
        fs::write(&current, b"portable").unwrap();
        let target = UpdateTarget { base, current: &current, selected: &runner, rollback: false };
        assert!(target.root().is_err());
        assert_eq!(fs::read(&runner).unwrap(), b"vodka");
        assert_eq!(fs::read(&current).unwrap(), b"portable");
    }

    #[test]
    fn semver_ordering_handles_v_prefix_and_prereleases() {
        assert!(is_newer("0.1.1", "0.2.0"));
        assert!(is_newer("0.1.1", "v0.2.0"));
        assert!(is_newer("0.2.9", "0.2.10"));
        assert!(is_newer("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("0.2.0", "0.2.0-rc.1"));
        assert!(!is_newer("0.2.0", "not-a-version"));
        // Shiraz 3.1: two-part tags from 3.1 on, three-part crate versions.
        assert!(is_newer("3.0.0", "v3.1"));
        assert!(is_newer("3.0.0", "3.1"));
        assert!(!is_newer("3.1.0", "v3.1"));
        assert!(!is_newer("3.1.0", "3.1"));
        assert!(is_newer("3.1.0", "v3.2"));
        assert!(is_newer("3.1.0", "v3.1.1"));
        assert_eq!(shown_version("3.1.0"), "3.1");
        assert_eq!(shown_version("v3.1"), "3.1");
        assert_eq!(shown_version("3.1.2"), "3.1.2");
        assert_eq!(shown_version("3.0.0"), "3.0");
        assert_eq!(shown_version("0.2.0-beta.1"), "0.2.0-beta.1");
        assert_eq!(shown_version("dev"), "dev");
    }

    #[test]
    fn prerelease_numbers_compare_by_value() {
        assert!(is_newer("0.6.0-beta.2", "0.6.0-beta.10"));
        assert!(!is_newer("0.6.0-beta.10", "0.6.0-beta.2"));
        assert!(is_newer("0.6.0-rc.9", "0.6.0-rc.11"));
        assert!(is_newer("1.0.0-1", "1.0.0-2"));
        assert!(is_newer("1.0.0-9", "1.0.0-10"));
        assert!(!is_newer("0.6.0-beta.10", "0.6.0-beta.10"));
        // Longer than u64 can hold: still compared by value, no overflow.
        assert!(is_newer(
            "1.0.0-alpha.99999999999999999999998",
            "1.0.0-alpha.99999999999999999999999"
        ));
    }

    #[test]
    fn prerelease_ordering_follows_semver_spec_example() {
        // The precedence chain from SemVer 2.0.0, section 11.4.
        let chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for (i, older) in chain.iter().enumerate() {
            for newer in &chain[i + 1..] {
                assert!(
                    is_newer(older, newer),
                    "{newer} should be newer than {older}"
                );
                assert!(
                    !is_newer(newer, older),
                    "{older} should not be newer than {newer}"
                );
            }
        }
    }

    #[test]
    fn build_metadata_is_ignored_for_ordering() {
        assert!(!is_newer("0.6.0", "0.6.0+build.5"));
        assert!(!is_newer("0.6.0+build.5", "0.6.0"));
        assert!(is_newer("0.6.0-beta.2+abc", "0.6.0-beta.10+abc"));
        assert!(is_newer("0.5.5+win64", "v0.6.0"));
    }

    #[test]
    fn parses_sha256sums_lines() {
        let hash = "6d8e088e9e26c112fccf49f4655b974637f537947412da59fe8942ec71a720ae";
        let text = format!("# release sums\n{hash}  shiraz-win64.zip\n");
        assert_eq!(parse_checksum(&text, ASSET_NAME).as_deref(), Some(hash));
        let star = format!("{} *dist/shiraz-win64.zip\n", hash.to_uppercase());
        assert_eq!(parse_checksum(&star, ASSET_NAME).as_deref(), Some(hash));
        assert_eq!(parse_checksum("badhash  shiraz-win64.zip", ASSET_NAME), None);
    }

    #[test]
    fn the_small_zip_is_chosen_only_when_every_runtime_file_matches() {
        let dir = tempfile::tempdir().unwrap();
        let sha = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
        fs::create_dir_all(dir.path().join("fsr")).unwrap();
        fs::write(dir.path().join("fsr/a.dll"), b"fsr").unwrap();
        let (full, small) = (sha(b"full"), sha(b"small"));
        let sums = format!("{full}  shiraz-win64.zip\n{small}  shiraz-update-win64.zip\n{}  runtime/fsr/a.dll\n", sha(b"fsr"));
        // Older updaters still find the full zip in the same file.
        assert_eq!(parse_checksum(&sums, ASSET_NAME).as_deref(), Some(full.as_str()));
        let info = UpdateInfo {
            current_version: "1.6.1".into(),
            latest_version: "1.6.2".into(),
            update_available: true,
            release_name: String::new(),
            release_url: String::new(),
            notes: String::new(),
            asset_url: Some("https://github.com/2archiver/Shiraz/releases/download/v1.6.2/shiraz-win64.zip".into()),
            asset_size: Some(150),
            update_url: Some("https://github.com/2archiver/Shiraz/releases/download/v1.6.2/shiraz-update-win64.zip".into()),
            update_size: Some(19),
            checksums_url: None,
            source: "GitHub".into(),
        };
        let pick = |sums: &str| choose_archive(&info, sums, dir.path()).unwrap();
        let (name, url, hash, size) = pick(&sums);
        assert_eq!((name, hash, size), (UPDATE_ASSET_NAME, small.clone(), Some(19)));
        assert!(url.ends_with(UPDATE_ASSET_NAME));
        // A replaced runtime file (the player's own, or an older version) means the full zip.
        fs::write(dir.path().join("fsr/a.dll"), b"the player's own").unwrap();
        assert_eq!(pick(&sums).0, ASSET_NAME);
        fs::write(dir.path().join("fsr/a.dll"), b"fsr").unwrap();
        // So does a runtime file the folder lacks.
        let more = format!("{sums}{}  runtime/xess/libxess.dll\n", sha(b"xess"));
        assert_eq!(pick(&more).0, ASSET_NAME);
        // And sums that list no runtime files at all.
        let bare = format!("{full}  shiraz-win64.zip\n{small}  shiraz-update-win64.zip\n");
        assert_eq!(pick(&bare), (ASSET_NAME, info.asset_url.as_deref().unwrap(), full.clone(), Some(150)));
        // A release without the small zip.
        let old = UpdateInfo { update_url: None, update_size: None, ..info.clone() };
        assert_eq!(choose_archive(&old, &sums, dir.path()).unwrap().0, ASSET_NAME);
        // Runtime lines never point outside Shiraz's folder or at the player's files.
        for bad in ["runtime/../a.dll", "runtime/data/a.dll", "runtime//a.dll"] {
            assert!(runtime_checksums(&format!("{}  {bad}\n", sha(b"x"))).is_empty(), "{bad}");
        }
    }

    #[test]
    fn incomplete_release_does_not_touch_installed_files() {
        for (core, launcher) in [
            (None, Some("launcher")),
            (Some(""), Some("launcher")),
            (Some("new"), Some("")),
            (Some("new"), None),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let exe = dir.path().join("vodka.exe");
            let readme = dir.path().join("README.md");
            fs::write(&exe, b"installed").unwrap();
            fs::write(&readme, b"original").unwrap();
            let zip = tempfile::tempfile().unwrap();
            let mut writer = zip::ZipWriter::new(zip);
            let options = SimpleFileOptions::default();
            writer.start_file("README.md", options).unwrap();
            writer.write_all(b"update").unwrap();
            if let Some(bytes) = launcher {
                writer.start_file("vodka-launcher.exe", options).unwrap();
                writer.write_all(bytes.as_bytes()).unwrap();
            }
            if let Some(bytes) = core {
                writer.start_file("vodka.exe", options).unwrap();
                writer.write_all(bytes.as_bytes()).unwrap();
            }
            assert!(apply_archive(writer.finish().unwrap(), dir.path()).is_err());
            assert_eq!(fs::read(&exe).unwrap(), b"installed");
            assert_eq!(fs::read(&readme).unwrap(), b"original");
        }
    }

    #[test]
    fn corrupt_late_zip_member_leaves_the_installed_release_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let core = dir.path().join("vodka.exe");
        fs::write(&core, b"installed").unwrap();
        let mut writer = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for name in [
            "vodka.exe",
            "vodka-launcher.exe",
            "scripts/get-runtimes.ps1",
        ] {
            writer.start_file(name, options).unwrap();
            writer.write_all(b"complete").unwrap();
        }
        let mut zip = ZipArchive::new(writer.finish().unwrap()).unwrap();
        let offset = zip.by_index(2).unwrap().data_start();
        let mut file = zip.into_inner();
        file.seek(SeekFrom::Start(offset)).unwrap();
        file.write_all(b"partial").unwrap();
        let err = apply_archive(file, dir.path()).unwrap_err();
        assert!(err.to_string().contains("get-runtimes.ps1"));
        assert_eq!(fs::read(core).unwrap(), b"installed");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn legacy_core_archive_still_installs() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        writer.start_file("larp.exe", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"legacy").unwrap();
        let (launcher, migrated) = apply_archive(writer.finish().unwrap(), dir.path()).unwrap();
        assert!(launcher.is_none() && !migrated);
        assert_eq!(fs::read(dir.path().join("larp.exe")).unwrap(), b"legacy");
    }

    #[test]
    fn archive_extraction_updates_release_files_and_preserves_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let shaders = dir.path().join("shader-replace");
        fs::create_dir(&shaders).unwrap();
        let retired = ["adc5c689b0552cc2.mesh.dxil", "adc5c689b0552cc2.mesh.views", "adc5c689b0552cc2.mesh.interface"];
        let custom = ["notes.txt", "custom.dxil", "0123456789abcdef.pixel.dxil.bak", "not-a-valid-hash.pixel.dxil"];
        for name in retired.into_iter().chain(custom) {
            fs::write(shaders.join(name), b"old").unwrap();
        }
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let save_file = data_dir.join("settings.ini");
        fs::write(&save_file, b"heat_haze=off\n").unwrap();

        let zip_path = dir.path().join("release.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("vodka.exe", opts).unwrap();
            zw.write_all(b"NEW-VODKA-CORE").unwrap();
            zw.start_file("vodka-launcher.exe", opts).unwrap();
            zw.write_all(b"NEW-LAUNCHER").unwrap();
            zw.start_file("shader-replace/0123456789abcdef.pixel.dxil", opts)
                .unwrap();
            zw.write_all(b"SHADER").unwrap();
            // Disallowed entries (traversal and user data) must be ignored.
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"NOPE").unwrap();
            zw.start_file("data/settings.ini", opts).unwrap();
            zw.write_all(b"OVERWRITE").unwrap();
            zw.finish().unwrap();
        }

        let (launcher, installed_vodka) =
            apply_archive(File::open(&zip_path).unwrap(), dir.path()).unwrap();
        assert!(installed_vodka);
        assert_eq!(launcher.as_deref(), Some(b"NEW-LAUNCHER".as_slice()));
        assert_eq!(fs::read(dir.path().join("vodka.exe")).unwrap(), b"NEW-VODKA-CORE");
        assert_eq!(
            fs::read(dir.path().join("shader-replace/0123456789abcdef.pixel.dxil")).unwrap(),
            b"SHADER"
        );
        // User data untouched!
        for name in custom {
            assert_eq!(fs::read(shaders.join(name)).unwrap(), b"old", "{name}");
        }
        for name in retired {
            assert!(!shaders.join(name).exists(), "{name}");
        }
        assert_eq!(fs::read(&save_file).unwrap(), b"heat_haze=off\n");
        assert!(!dir.path().parent().unwrap().join("escape.txt").exists());
    }

    /// Shiraz 3.6: an update from 3.5 makes the native renderer's new `native` folder, and a
    /// later one leaves what the native start made there itself as it is.
    #[test]
    fn a_new_native_folder_is_created_and_its_made_files_kept() {
        let dir = tempfile::tempdir().unwrap();
        let native = [
            "native/shiraz-native-start.exe",
            "native/shiraz-native.exe",
            "native/shiraz_native.dll",
        ];
        let release = |bytes: &[u8]| {
            let mut zw = zip::ZipWriter::new(tempfile::tempfile().unwrap());
            for name in ["vodka.exe", "vodka-launcher.exe"].into_iter().chain(native) {
                zw.start_file(name, SimpleFileOptions::default()).unwrap();
                zw.write_all(bytes).unwrap();
            }
            zw.finish().unwrap()
        };
        fs::write(dir.path().join("vodka.exe"), b"3.5").unwrap();
        apply_archive(release(b"3.6"), dir.path()).unwrap();
        for name in native {
            assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"3.6", "{name}");
        }

        let made = [
            "native/render.pack",
            "native/shiraz-game.exe",
            "native/D3D12/D3D12Core.dll",
            "native/logs/native.log",
        ];
        for name in made {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"made").unwrap();
        }
        apply_archive(release(b"3.7"), dir.path()).unwrap();
        for name in native {
            assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"3.7", "{name}");
        }
        for name in made {
            assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"made", "{name}");
        }
    }

    #[test]
    fn allowed_github_hosts_rejects_untrusted_urls() {
        assert!(allowed_update_url(
            "https://github.com/2archiver/Shiraz/releases/download/v3.2.0/shiraz-win64.zip"
        ));
        assert!(allowed_update_url(
            "https://objects.githubusercontent.com/abc/vodka-win64.zip"
        ));
        assert!(!allowed_update_url("http://github.com/2archiver/Shiraz"));
        assert!(!allowed_update_url(
            "https://git.gtahub.st/attachments/0b5a598c-ceb8-453a-b96b-795148bcf850"
        ));
        assert!(!allowed_update_url("https://git.gtahub.st.evil.example/x.zip"));
        assert!(!allowed_update_url("https://evil.example.com/vodka-win64.zip"));
    }
}
