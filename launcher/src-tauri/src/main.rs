#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod config;
mod cpu;
#[cfg(windows)]
mod dll_search;
mod engine;
mod hardware;
mod mods;
mod pcsetup;
/// Shiraz 4.1: names stay out of the logs.
#[allow(dead_code)]
#[path = "../../../crates/larp-core/src/private.rs"]
mod private;
mod process;
mod runtimes;
mod save_import;
mod settings;
mod shared_saves;
mod shared_settings;
mod storage;
mod updater;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use anyhow::{Context, Result, ensure};
use config::{Config, LaunchOptions, validate_path};
use serde::Serialize;
use settings::Values;
use tauri::{AppHandle, Manager, State, WindowEvent, async_runtime};

#[derive(Clone)]
struct Launcher {
    base: PathBuf,
    operations: Arc<Mutex<()>>,
    pc_checks: Arc<Mutex<()>>,
    /// Shiraz 3.6: lets an update stop the running PC checks.
    checks_stop: Arc<pcsetup::Stop>,
    settings_io: Arc<Mutex<bool>>,
    runner: process::Runner,
}

impl Launcher {
    fn new(base: PathBuf) -> Self {
        Self {
            base,
            operations: Arc::default(),
            pc_checks: Arc::default(),
            checks_stop: Arc::default(),
            settings_io: Arc::default(),
            runner: process::Runner::default(),
        }
    }
}

type Reply<T> = std::result::Result<T, String>;

fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| format!("{error:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    app_version: String,
    system_language: Option<String>,
    config: Config,
    config_path: PathBuf,
    default_launch: LaunchOptions,
    single_key_actions: &'static [&'static str],
    definitions: Vec<settings::Definition>,
    notice: Option<String>,
}

#[tauri::command]
async fn bootstrap(state: State<'_, Launcher>) -> Reply<Bootstrap> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || load_bootstrap(&state))
        .await
        .map_err(|error| error.to_string())?
}

fn load_bootstrap(state: &Launcher) -> Reply<Bootstrap> {
    load_when_available(state, || {})
}

fn load_when_available(state: &Launcher, waiting: impl FnOnce()) -> Reply<Bootstrap> {
    // A reload during an update must not persist migrations. If the update
    // fails, resume bootstrap after rollback instead of leaving an unwired UI.
    let _settings = match settings_write(&state.settings_io) {
        Ok(guard) => guard,
        Err(_) => {
            waiting();
            let _operation = state.operations.lock().unwrap();
            settings_write(&state.settings_io)?
        }
    };
    let (config, notice) = match Config::load(&state.base) {
        Ok(config) => {
            process::keep_private(&config);
            let taken = config.engine_taken.clone();
            if let Some(line) = &taken {
                pcsetup::note_in_log(&state.base, line);
            }
            (config, taken)
        }
        Err(error) => (Config::initial(&state.base), Some(format!("{error:#}"))),
    };
    static CLEANED: std::sync::Once = std::sync::Once::new();
    CLEANED.call_once(|| {
        let (config, base) = (config.clone(), state.base.clone());
        std::thread::spawn(move || process::clean_old_logs(&config, &base));
    });
    Ok(Bootstrap {
        app_version: updater::shown_version(updater::CURRENT_VERSION),
        system_language: config::system_language(),
        config,
        config_path: state.base.join("launcher-config.json"),
        default_launch: LaunchOptions::default(),
        single_key_actions: bindings::SINGLE_KEY_ACTIONS,
        definitions: settings::definitions(),
        notice,
    })
}

#[tauri::command]
fn hardware_info() -> hardware::Hardware {
    hardware::detect()
}

#[tauri::command]
fn check_path(key: String, path: PathBuf) -> Reply<()> {
    reply(validate_path(&key, &path))
}

// The mutex serializes saves. A transition to frozen waits for the last
// writer, then releases the mutex so a late IPC cannot block the UI thread
// (including CloseRequested) during a download.
fn settings_write(io: &Mutex<bool>) -> Reply<MutexGuard<'_, bool>> {
    let frozen = io.lock().unwrap();
    if *frozen {
        return Err("An update is in progress".into());
    }
    Ok(frozen)
}

// Adapted from pLexiiCoGrapher's skuza-oss/vodka#1394. Always take operations
// first. While it is held, no update can freeze the launcher, so operations
// that don't touch settings can release the second guard immediately.
fn begin_operation<'a>(
    state: &'a Launcher,
    busy: &str,
) -> Reply<(MutexGuard<'a, ()>, MutexGuard<'a, bool>)> {
    let operation = state.operations.try_lock().map_err(|_| busy.to_owned())?;
    let settings = settings_write(&state.settings_io)?;
    Ok((operation, settings))
}

/// Shiraz 3.6: how long an update waits for a running PC check to let go once it has been asked to
/// stop, before it goes on when no program of the check is left running.
const CHECKS_LET_GO: std::time::Duration = std::time::Duration::from_secs(10);
/// How long it waits at most for a program of a check to end after being ended.
const CHECK_PROGRAMS_END: std::time::Duration = std::time::Duration::from_secs(30);

fn freeze_for_update<T>(state: &Launcher, update: impl FnOnce() -> Result<T>) -> Result<T> {
    freeze_for_update_within(state, CHECKS_LET_GO, CHECK_PROGRAMS_END, update)
}

/// Shiraz 3.6: a click on Update is never thrown away because the PC checks are running (3.5
/// answered "Checking your PC…" and dropped it, so it took many clicks). The checks are asked to
/// stop: the program a check waits on (`vodka.exe nvprofile`, reg, tasklist, PowerShell) is ended
/// by its own handle and no new step runs ([`pcsetup::Stop`]). The update then waits for
/// the checks' lock, which keeps an update from replacing vodka.exe while a check runs it; if a
/// step without a program of its own still holds it after `let_go`, and no program of a check is
/// left running, the update goes on. Editing stays open while it waits.
fn freeze_for_update_within<T>(
    state: &Launcher,
    let_go: std::time::Duration,
    programs_end: std::time::Duration,
    update: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let (_operation, settings) =
        begin_operation(state, "Another installation or update is already in progress")
            .map_err(anyhow::Error::msg)?;
    drop(settings);
    ensure!(!state.runner.busy(), "Stop Shiraz before installing an update");
    state.checks_stop.stop();
    let began = std::time::Instant::now();
    let checks = loop {
        if let Ok(checks) = state.pc_checks.try_lock() {
            break Some(checks);
        }
        let waited = began.elapsed();
        let programs = state.checks_stop.programs_running();
        if !programs && waited >= let_go {
            break None;
        }
        if programs && waited >= let_go + programs_end {
            state.checks_stop.allow();
            anyhow::bail!("A PC check program did not end. Close it in Task Manager and try again.");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    // New probes must pass the settings gate after taking the checks' lock, so none starts now.
    let mut frozen = match settings_write(&state.settings_io) {
        Ok(frozen) => frozen,
        Err(error) => {
            state.checks_stop.allow();
            return Err(anyhow::Error::msg(error));
        }
    };
    *frozen = true;
    drop(checks);
    drop(frozen);
    let result = update();
    // On success the replacement process owns settings from now on.
    if result.is_err() {
        *state.settings_io.lock().unwrap() = false;
        state.checks_stop.allow();
    }
    result
}

#[test]
fn updater_stops_a_pc_check_that_never_ends_and_installs_on_one_click() {
    let state = Launcher::new(PathBuf::new());
    let (started, running) = std::sync::mpsc::channel();
    let check = {
        let state = state.clone();
        std::thread::spawn(move || {
            guarded_pc_checks(&state, || {
                started.send(()).unwrap();
                // A check that only ends when the update asks it to.
                while !state.checks_stop.stopped() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            })
        })
    };
    running.recv().unwrap();
    // Editing stays open while the check runs.
    assert!(settings_write(&state.settings_io).is_ok());
    let installed = freeze_for_update(&state, || Ok("installed"));
    assert_eq!(installed.unwrap(), "installed");
    check.join().unwrap().unwrap();
    // The launcher is frozen for the replacement, and no new check starts.
    assert!(settings_write(&state.settings_io).is_err());
    assert!(guarded_pc_checks(&state, || ()).is_err());
}

#[test]
fn updater_goes_on_when_a_check_step_without_a_program_holds_on() {
    let state = Launcher::new(PathBuf::new());
    let (started, running) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let check = {
        let state = state.clone();
        std::thread::spawn(move || {
            guarded_pc_checks(&state, || {
                started.send(()).unwrap();
                // A step (no program of its own) that does not look at the stop.
                let _ = released.recv_timeout(std::time::Duration::from_secs(20));
            })
        })
    };
    running.recv().unwrap();
    let began = std::time::Instant::now();
    let result = freeze_for_update_within(
        &state,
        std::time::Duration::from_millis(200),
        std::time::Duration::from_secs(1),
        || -> Result<()> { anyhow::bail!("simulated install failure") },
    );
    assert!(began.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(result.unwrap_err().to_string(), "simulated install failure");
    // A failed install unlocks the launcher and lets checks run again.
    assert!(settings_write(&state.settings_io).is_ok());
    assert!(!state.checks_stop.stopped());
    release.send(()).unwrap();
    check.join().unwrap().unwrap();
    assert!(change_mod(&state, || Ok(())).is_ok());
}

#[test]
fn updater_webview_reload_can_bootstrap_after_a_failed_install() {
    let temp = tempfile::tempdir().unwrap();
    let state = Launcher::new(temp.path().to_owned());
    let replacement = state.clone();
    let mut reloaded = None;
    let failure = freeze_for_update(&state, || -> Result<()> {
        let (notify, pending) = std::sync::mpsc::channel();
        reloaded = Some(std::thread::spawn(move || {
            load_when_available(&replacement, || notify.send(()).unwrap())
        }));
        pending.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        anyhow::bail!("failed to restart")
    });
    assert_eq!(failure.unwrap_err().to_string(), "failed to restart");
    let boot = reloaded.unwrap().join().unwrap().unwrap();
    assert_eq!(boot.config_path, state.base.join("launcher-config.json"));
}

#[test]
fn updater_drains_saves_rejects_late_writes_and_reopens_only_on_failure() {
    let state = Launcher::new(PathBuf::new());
    let writer = settings_write(&state.settings_io).unwrap();
    std::thread::scope(|scope| {
        let child = scope.spawn(|| {
            freeze_for_update(&state, || -> Result<()> {
                assert!(state.operations.try_lock().is_err());
                assert!(*state.settings_io.try_lock().unwrap());
                assert!(settings_write(&state.settings_io).is_err());
                anyhow::bail!("simulated update failure")
            })
        });
        assert!(!child.is_finished());
        drop(writer);
        assert_eq!(
            child.join().unwrap().unwrap_err().to_string(),
            "simulated update failure"
        );
    });
    assert!(settings_write(&state.settings_io).is_ok());
    assert!(change_mod(&state, || Ok(())).is_ok());
    guarded_pc_checks(&state, || {
        assert!(state.operations.try_lock().is_ok());
        assert!(state.settings_io.try_lock().is_ok());
    })
    .unwrap();
    freeze_for_update(&state, || Ok(())).unwrap();
    assert!(settings_write(&state.settings_io).is_err());
}

#[test]
fn updater_success_rejects_late_operations_and_cannot_be_thawed_by_a_retry() {
    let temp = tempfile::tempdir().unwrap();
    let state = Launcher::new(temp.path().to_owned());
    let path = state.base.join("launcher-config.json");
    let original = br#"{"language":"obsolete"}"#;
    fs::write(&path, original).unwrap();

    freeze_for_update(&state, || Ok(())).unwrap();
    let frozen = "An update is in progress";
    let retry = freeze_for_update(&state, || -> Result<()> { panic!("ran a second update") });
    assert_eq!(retry.unwrap_err().to_string(), frozen);
    assert_eq!(load_bootstrap(&state).err().as_deref(), Some(frozen));
    assert_eq!(fs::read(path).unwrap().as_slice(), original);
    let change = change_mod(&state, || -> Result<()> { panic!("changed mods") });
    assert_eq!(change.unwrap_err(), frozen);
    assert_eq!(guarded_pc_checks(&state, || ()).unwrap_err(), frozen);
    let install = runtime_operation(&state, &state.base.join("vodka.exe"), |_| panic!("installed"));
    assert_eq!(install.err().unwrap().to_string(), frozen);
    assert!(*state.settings_io.try_lock().unwrap());
    assert!(state.operations.try_lock().is_ok());
}

#[test]
fn updater_runtime_install_keeps_operations_exclusive_and_settings_available() {
    let temp = tempfile::tempdir().unwrap();
    let state = Launcher::new(temp.path().to_owned());
    let exe = state.base.join("vodka.exe");
    fs::write(&exe, b"fixture").unwrap();
    runtime_operation(&state, &exe, |_| {
        assert!(!*state.settings_io.try_lock().unwrap());
        assert!(state.operations.try_lock().is_err());
        let update = freeze_for_update(&state, || -> Result<()> { panic!("overlapped install") });
        assert_eq!(
            update.unwrap_err().to_string(),
            "Another installation or update is already in progress"
        );
        Ok(())
    })
    .unwrap();
    freeze_for_update(&state, || Ok(())).unwrap();
}

#[tauri::command]
fn save_config(state: State<'_, Launcher>, mut config: Config) -> Reply<()> {
    let _lock = settings_write(&state.settings_io)?;
    reply(config.save(&state.base))?;
    let data_dir = config.paths.data_dir.clone();
    bring_together(&mut config, &state.base, &data_dir, false);
    Ok(())
}

/// Both renderers' settings alike ([`shared_settings`]). What stands in the way of that (a file somebody else has open) stands in the way of nothing
/// else: the next time brings them together.
fn bring_together(config: &mut Config, base: &Path, data_dir: &Path, create: bool) {
    let Ok(data) = config::data_dir(data_dir) else { return };
    let native = process::native_root(config).join("native");
    let Some(theirs) = shared_settings::native_data(&native) else { return };
    if let Err(error) = shared_settings::bring_together(config, base, &data, &theirs, create) {
        eprintln!("the settings of both renderers were not brought together: {error:#}");
    }
}

/// Both renderers' saves as one set ([`shared_saves`]). Where that fails each plays with its own, as before, and the next start tries again.
fn share_saves(config: &mut Config, data_dir: &Path) -> Reply<()> {
    let Ok(data) = config::data_dir(data_dir) else { return Ok(()) };
    if shared_saves::in_use(&data) {
        return Err("An operation is already running".into());
    }
    let native = process::native_root(config).join("native");
    let Some(theirs) = shared_settings::native_data(&native) else { return Ok(()) };
    match shared_saves::together(&data, &theirs) {
        Ok(brought) => {
            config.saves = Some(shared_saves::folder(&data));
            config.saves_line = brought.line();
        }
        Err(error) => {
            config.saves = shared_saves::were_one(&data).then(|| shared_saves::folder(&data));
            let what = if config.saves.is_some() { "something of Native's own folder could not be looked at" } else { "each renderer plays with its own this time" };
            config.saves_line = Some(format!("saves: {what}: {error:#}"));
        }
    }
    Ok(())
}

/// The settings as the launcher shows them, and those of its own options that the native renderer's F10 can change.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Loaded {
    values: Values,
    resolution: String,
    skip_intro: bool,
    mip_bias: Option<f32>,
}

#[tauri::command]
fn load_settings(state: State<'_, Launcher>, data_dir: PathBuf) -> Reply<Loaded> {
    let updating = state.settings_io.lock().unwrap();
    let mut config = Config::load(&state.base).unwrap_or_else(|_| Config::initial(&state.base));
    if !*updating {
        bring_together(&mut config, &state.base, &data_dir, false);
    }
    let values = reply(config::data_dir(&data_dir).and_then(|dir| settings::load(&dir)))?;
    let launch = config.launch;
    Ok(Loaded { values, resolution: launch.resolution, skip_intro: launch.skip_intro, mip_bias: launch.mip_bias })
}

#[tauri::command]
fn save_settings(state: State<'_, Launcher>, data_dir: PathBuf, changes: Values) -> Reply<Values> {
    let _lock = settings_write(&state.settings_io)?;
    let saved = reply(config::data_dir(&data_dir).and_then(|dir| settings::save(&dir, &changes)))?;
    if let Ok(mut config) = Config::load(&state.base) {
        bring_together(&mut config, &state.base, &data_dir, false);
    }
    Ok(saved)
}

#[tauri::command]
fn load_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &data_dir, &state.base);
    reply(bindings::load(&target))
}

#[tauri::command]
fn save_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
    expected: bindings::Source,
    bindings: bindings::Bindings,
) -> Reply<bindings::BindingsPayload> {
    let _lock = settings_write(&state.settings_io)?;
    reply(bindings::write_resolved(
        &bindings_path, &game_dir, &data_dir, &state.base, Some(&expected),
        |path| bindings::edit(path, &expected, Some(bindings.clone())),
    ))
}

#[tauri::command]
fn reset_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
    expected: bindings::Source,
) -> Reply<bindings::BindingsPayload> {
    let _lock = settings_write(&state.settings_io)?;
    reply(bindings::write_resolved(
        &bindings_path, &game_dir, &data_dir, &state.base, Some(&expected),
        |path| bindings::edit(path, &expected, None),
    ))
}

#[tauri::command]
fn start_process(
    app: AppHandle,
    state: State<'_, Launcher>,
    mut config: Config,
    kind: process::Kind,
) -> Reply<()> {
    let (_operation, _settings) = begin_operation(&state, "Runtime installation is in progress")?;
    if !state.runner.busy() {
        let data_dir = config.paths.data_dir.clone();
        let native = config.launch.renderer == config::NATIVE;
        bring_together(&mut config, &state.base, &data_dir, native);
        if kind == process::Kind::Play {
            share_saves(&mut config, &data_dir)?;
        }
    }
    reply(state.runner.start(app, &state.base, config, kind))
}

/// Shiraz 3.9: beside the window's own thread and behind no lock, so that a press counts whatever else the launcher is at. (An update begins only
/// where nothing runs, and Stop writes no settings.)
#[tauri::command]
async fn stop_process(state: State<'_, Launcher>) -> Reply<()> {
    reply(state.runner.stop())
}

#[tauri::command]
async fn runtime_status(larp_exe: PathBuf) -> Reply<Vec<runtimes::Status>> {
    async_runtime::spawn_blocking(move || {
        let root = process::runtime_dir(&larp_exe).ok();
        runtimes::list(root.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
}

fn runtime_operation(
    state: &Launcher,
    exe: &Path,
    action: impl FnOnce(&Path) -> Result<()>,
) -> Result<Vec<runtimes::Status>> {
    let (_operation, settings) = begin_operation(state, "An installation is already in progress")
        .map_err(anyhow::Error::msg)?;
    drop(settings);
    ensure!(
        !state.runner.busy(),
        "Stop the current LARP operation before installing runtimes"
    );
    let root = process::runtime_dir(exe)?;
    action(&root)?;
    Ok(runtimes::list(Some(&root)))
}

#[tauri::command]
async fn install_runtimes(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: Option<String>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::install(&app, root, id.as_deref())
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_runtime(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: String,
    files: Vec<PathBuf>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::import(&app, root, &id, &files)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn check_update() -> Reply<updater::UpdateInfo> {
    async_runtime::spawn_blocking(|| reply(updater::check()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn previous_releases() -> Reply<Vec<updater::UpdateInfo>> {
    async_runtime::spawn_blocking(|| reply(updater::previous_releases()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    version: Option<String>,
) -> Reply<updater::UpdateInfo> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(freeze_for_update(&state, || {
            updater::install_and_restart(&app, &state.base, &larp_exe, version.as_deref())
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Community links the launcher may open. Only these fixed URLs are accepted.
const COMMUNITY_LINKS: &[(&str, &str)] = &[
    ("discord", "https://discord.gg/NAdKw7r7Dm"),
    ("kofi", "https://ko-fi.com/2archiver"),
    ("larpcity-releases", "https://github.com/larpcity/larp/releases"),
    ("nvidia-driver", "https://www.nvidia.com/en-us/geforce/drivers/"),
];

/// The folder `vodka.exe` runs from (its runtimes, the MFG ini), or the
/// launcher's own folder when vodka.exe is not chosen yet.
fn runtime_root(config: &Config) -> PathBuf {
    process::runtime_dir(&config.paths.larp_exe).unwrap_or_else(|_| process::native_root(config))
}

// The NVIDIA check runs the nvprofile command, which can save driver settings.
// This automatic startup task must not reserve Play's operation lock.
fn guarded_pc_checks<T>(state: &Launcher, check: impl FnOnce() -> T) -> Reply<T> {
    let _checks = state.pc_checks.lock().unwrap();
    drop(settings_write(&state.settings_io)?);
    Ok(check())
}

#[tauri::command]
async fn pc_checks(state: State<'_, Launcher>, config: Config) -> Reply<Vec<pcsetup::Check>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        guarded_pc_checks(&state, || {
            let root = runtime_root(&config);
            pcsetup::run_checks(&config, &root, &state.base, &state.checks_stop)
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn pc_fix(state: State<'_, Launcher>, config: Config, id: String) -> Reply<String> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let (_operation, settings) =
            begin_operation(&state, "Another launcher operation is in progress")?;
        drop(settings);
        let root = runtime_root(&config);
        reply(pcsetup::apply(&id, &config, &root))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn find_saves(data_dir: PathBuf, extra: Option<PathBuf>) -> Vec<pcsetup::SaveSource> {
    pcsetup::find_saves(&data_dir, extra.as_deref())
}

#[tauri::command]
fn import_saves(state: State<'_, Launcher>, source: PathBuf, data_dir: PathBuf) -> Reply<String> {
    let (_operation, _settings) =
        begin_operation(&state, "Another launcher operation is in progress")?;
    if state.runner.busy() {
        return Err("Stop the current operation before importing saves.".into());
    }
    reply(save_import::import_saves(&source, &data_dir))
}

#[tauri::command]
fn open_link(name: String) -> Reply<()> {
    reply((|| {
        let url = COMMUNITY_LINKS
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, url)| *url)
            .context("Unknown link")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(url)
            .spawn()
            .context("Opening the link in your browser")?;
        Ok(())
    })())
}

#[tauri::command]
fn list_mods(config: Config) -> mods::ModList {
    mods::list(&config)
}

// Serialize changes with Play, shader preparation, save imports and updates.
fn change_mod<T>(state: &Launcher, change: impl FnOnce() -> Result<T>) -> Reply<T> {
    let (_operation, _settings) =
        begin_operation(state, "Another launcher operation is in progress")?;
    if state.runner.busy() {
        return Err("Stop the current operation before changing mods.".into());
    }
    reply(change())
}

#[tauri::command]
fn check_mods_dir(config: Config, path: PathBuf) -> Reply<PathBuf> {
    reply(mods::validate_extra_dir(&config, &path))
}

#[tauri::command]
fn toggle_mod(state: State<'_, Launcher>, config: Config, path: PathBuf, enabled: bool) -> Reply<PathBuf> {
    change_mod(&state, || mods::set_enabled(&config, &path, enabled))
}

#[tauri::command]
fn toggle_vise(state: State<'_, Launcher>, config: Config, enabled: bool) -> Reply<()> {
    change_mod(&state, || mods::set_vise_enabled(&config, enabled))
}

#[tauri::command]
fn toggle_vise_item(state: State<'_, Launcher>, config: Config, kind: String, name: String, enabled: bool) -> Reply<()> {
    change_mod(&state, || mods::set_vise_item_enabled(&config, &kind, &name, enabled))
}

#[tauri::command]
fn open_mods_folder(state: State<'_, Launcher>, config: Config, kind: String) -> Reply<()> {
    let dir = {
        let _settings = settings_write(&state.settings_io)?;
        reply(mods::open_target(&config, &kind))? // May create the folder.
    };
    reply(open_directory(&dir))
}

fn open_directory(path: &Path) -> Result<()> {
    let explorer = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .context("The Windows folder could not be located")?
        .join("explorer.exe");
    process::command(explorer)
        .arg(path)
        .spawn()
        .with_context(|| format!("Opening {}", path.display()))?;
    Ok(())
}

#[tauri::command]
fn open_logs(state: State<'_, Launcher>) -> Reply<()> {
    let logs = state.base.join("logs");
    if !logs.is_dir() {
        let _settings = settings_write(&state.settings_io)?;
        reply(fs::create_dir_all(&logs).context("Creating the logs folder"))?;
    }
    reply(open_directory(&logs))
}

#[tauri::command]
fn open_cache(path: PathBuf) -> Reply<()> {
    reply((|| {
        validate_path("cacheDir", &path)?;
        ensure!(path.is_dir(), "The cache folder does not exist yet. Prepare shaders first.");
        open_directory(&path)
    })())
}

#[test]
fn open_cache_rejects_missing_or_relative_paths_without_creating_them() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("missing");
    assert!(open_cache(missing.clone()).is_err());
    assert!(!missing.exists());
    assert!(open_cache(PathBuf::from(".")).is_err());
}

/// Shiraz 2.1: the storage page's folders and how much each uses.
#[tauri::command]
async fn storage_usage(state: State<'_, Launcher>, config: Config) -> Reply<Vec<storage::Usage>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        let launcher_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
        let roots = storage::Roots { cache_dir: &config.paths.cache_dir, base: &base, launcher_dir: launcher_dir.as_deref() };
        storage::usage(&roots)
    })
    .await
    .map_err(|error| error.to_string())
}

/// Shiraz 2.1: clears one of the storage page's folders, after the player
/// confirmed it in the launcher. Never while Shiraz is running or another
/// operation (an update, a runtime install) is under way.
#[tauri::command]
fn storage_clear(state: State<'_, Launcher>, config: Config, id: String) -> Reply<storage::Usage> {
    let (_operation, _settings) = begin_operation(&state, "Another launcher operation is in progress")?;
    if state.runner.busy() {
        return Err("Stop Shiraz before clearing files.".into());
    }
    let launcher_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
    let roots = storage::Roots { cache_dir: &config.paths.cache_dir, base: &state.base, launcher_dir: launcher_dir.as_deref() };
    if id != "logs" && id != "leftovers" {
        reply(validate_path("cacheDir", &config.paths.cache_dir))?;
    }
    reply(storage::clear(&id, &roots))
}

/// Shiraz: opens an existing folder in File Explorer, as it is, with no
/// folder picker (the runtime folders, the data folder with the saves).
#[tauri::command]
fn open_folder(path: PathBuf) -> Reply<()> {
    reply((|| {
        anyhow::ensure!(path.is_dir(), "The folder {} does not exist", path.display());
        open_directory(&path)
    })())
}

/// The build's identity (`build.rs`), kept in the executable as
/// `VODKA-BUILD-ID:<id>;` for scripts/build-release.ps1 to check.
#[used]
static BUILD_ID: &str = concat!("VODKA-BUILD-ID:", env!("VODKA_BUILD_ID"), ";");

#[cfg(windows)]
fn window_error_message(error: &str, runtime_available: bool) -> String {
    let mut message = format!("Shiraz could not open the launcher window.\n\n{error}");
    if !runtime_available {
        message.push_str(
            "\n\nThe launcher uses Microsoft Edge WebView2 to display its interface. \
             Windows could not detect the runtime. Install or repair the Evergreen WebView2 Runtime, \
             then reopen the launcher.\n\nhttps://developer.microsoft.com/en-us/microsoft-edge/webview2/",
        );
    }
    message
}

#[cfg(windows)]
fn show_window_error(error: &tauri::Error) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};

    let message = window_error_message(&error.to_string(), tauri::webview_version().is_ok());
    // The webview failed to open, so there is no parent window or web UI to show this error.
    unsafe {
        let _ = MessageBoxW(None, &HSTRING::from(message), w!("Shiraz Launcher"), MB_OK | MB_ICONERROR);
    }
}

#[cfg(all(test, windows))]
#[test]
fn webview_guidance_only_appears_when_runtime_detection_fails() {
    let missing = window_error_message("window creation failed", false);
    assert!(missing.contains("window creation failed"));
    assert!(missing.contains("Evergreen WebView2 Runtime"));
    let other = window_error_message("access denied", true);
    assert!(other.contains("access denied"));
    assert!(!other.contains("WebView2"));
}

fn main() {
    // Before any DLL load: never pick up game mod proxies beside the launcher.
    #[cfg(windows)]
    dll_search::restrict();
    std::hint::black_box(BUILD_ID);
    // `vodka-launcher.exe --check-install <empty folder>`: opens no window, says in `check-install.txt` there whether both renderers start from
    // this launcher, and ends (scripts/tests/start-from-zip.ps1).
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--check-install") {
        let folder = PathBuf::from(args.next().unwrap_or_default());
        let (code, text) = match process::check_install(&folder) {
            Ok(text) => (0, text),
            Err(error) => (1, format!("{error:#}\n")),
        };
        let _ = fs::write(folder.join("check-install.txt"), text);
        std::process::exit(code);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            updater::cleanup_old_launcher();
            let portable = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_owned))
                .filter(|dir| portable_directory(dir));
            let base = if let Some(dir) = portable {
                dir
            } else {
                app.path().app_config_dir()?
            };
            let webview_data = base.join("webview");
            fs::create_dir_all(&webview_data)?;
            app.manage(Launcher::new(base));
            let window = &app.config().app.windows[0];
            let result = tauri::WebviewWindowBuilder::from_config(app, window)?
                .data_directory(webview_data)
                .build();
            #[cfg(windows)]
            if let Err(error) = &result {
                show_window_error(error);
            }
            result?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if !updater::begin_close() {
                    api.prevent_close();
                    return;
                }
                let _ = window.state::<Launcher>().runner.end_now();
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            hardware_info,
            check_path,
            save_config,
            load_settings,
            save_settings,
            load_bindings,
            save_bindings,
            reset_bindings,
            start_process,
            stop_process,
            runtime_status,
            install_runtimes,
            import_runtime,
            check_update,
            previous_releases,
            install_update,
            open_logs,
            open_cache,
            storage_usage,
            storage_clear,
            list_mods,
            check_mods_dir,
            toggle_mod,
            open_mods_folder,
            toggle_vise,
            toggle_vise_item,
            open_link,
            pc_checks,
            pc_fix,
            find_saves,
            open_folder,
            import_saves,
        ])
        .run(tauri::generate_context!())
        .expect("LARP Launcher failed to start");
}

// Shiraz keeps its settings only in its own places: beside the launcher
// when portable, otherwise in its own app folder. It never reads another
// launcher's folder.
fn portable_directory(dir: &Path) -> bool {
    dir.join("launcher-config.json").is_file()
        || dir.join("shiraz-portable.txt").is_file()
        || dir.join("vodka-portable.txt").is_file()
}

#[test]
fn portable_mode_accepts_a_marker_or_an_existing_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    assert!(!portable_directory(dir));
    let marker = dir.join("vodka-portable.txt");
    fs::write(&marker, b"").unwrap();
    assert!(portable_directory(dir));
    assert!(!dir.join("launcher-config.json").exists());
    fs::remove_file(&marker).unwrap();
    fs::create_dir(&marker).unwrap();
    assert!(!portable_directory(dir));
    fs::write(dir.join("launcher-config.json"), b"{}").unwrap();
    assert!(portable_directory(dir));
    let other = tempfile::tempdir().unwrap();
    fs::write(other.path().join("shiraz-portable.txt"), b"").unwrap();
    assert!(portable_directory(other.path()));
}
