//! Shiraz 3.7: the native renderer's start, `native\shiraz-native-start.exe` (native/apps/start/README.md), for Play and for Prepare Shaders
//! (`prepare`: the shader pack and the game's PC program, and no game). It runs only when Native (experimental) is the renderer picked in the launcher.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the start ends with where the native renderer cannot start (`native/apps/start/src/main.rs`).
const CANNOT: i32 = 75;
const START: &str = if cfg!(windows) { r"native\shiraz-native-start.exe" } else { "native/shiraz-native-start.exe" };
/// What the start's lines begin with.
const LINE: &str = "shiraz-native ";
/// The message while the shader pack is made.
pub const MAKING: &str = "Preparing Shiraz's shaders for this card (once)";

/// That message with how far it is: `done` of `total`.
pub fn making(done: u64, total: u64) -> String {
    let percent = if total == 0 { 0 } else { done * 100 / total };
    format!("{MAKING}: {done} of {total} ({percent}%). Stopping is safe: the next start goes on from here.")
}

/// The message while the pipelines are compiled: how far that is.
pub fn compiling(far: &Compiling) -> String {
    let Compiling { made, of, percent, left } = *far;
    let left = match left {
        _ if percent == 100 => String::new(),
        Some(s) if s < 90 => ", under 2 minutes left".to_owned(),
        Some(s) => format!(", about {} minutes left", (s + 59) / 60),
        None => String::new(),
    };
    let count = if of == 0 { String::new() } else { format!(": {made} of {of} ({percent}%){left}") };
    format!("Preparing the shaders play uses{count}. Stopping is safe: the next start goes on from here.")
}

/// The folder Shiraz is installed in, whose `native` folder holds the native renderer: the launcher's own (`launcher`), or, where the native
/// renderer is not beside the launcher, that of the chosen vodka.exe. Never the launcher's settings folder (`Launcher::base`): that is
/// `%APPDATA%\io.github.2archiver.shiraz` unless Shiraz is portable, and 3.7 looked there and found nothing. With the native renderer in
/// neither, the folder it belongs in, for the message.
pub fn install_folder(launcher: Option<&Path>, vodka_exe: &Path) -> PathBuf {
    let chosen = vodka_exe.parent().filter(|dir| dir.is_absolute());
    let folders = || launcher.into_iter().chain(chosen);
    folders()
        .find(|dir| dir.join(START).is_file())
        .or_else(|| folders().next())
        .map(Path::to_owned)
        .unwrap_or_default()
}

/// The start of the native renderer in Shiraz's folder `root` ([`install_folder`]), for the game of `config`; `prepare`: only its shader pack
/// and program.
pub fn command(root: &Path, config: &crate::config::Config, prepare: bool) -> anyhow::Result<Command> {
    let mut start = start_with(root, &config.paths.game_dir, prepare).ok_or_else(|| {
        anyhow::anyhow!(
            "The native renderer is missing from Shiraz's folder ({} is not there). Download Shiraz again and extract all of it into one folder.",
            root.join(START).display()
        )
    })?;
    let mut set = carried(config);
    if !config.launch.benchmark
        && !prepare
        && let Some(bindings) = super::compat::bindings_file(&config.paths, root)?
    {
        set.push(("DARNER_MNK_BINDINGS", bindings.to_string_lossy().into_owned()));
    }
    if config.launch.benchmark {
        // A switch left in the player's environment (`setx`, a batch file) could loosen a gate or change the picture: none goes along.
        for name in std::env::vars_os().filter_map(|(name, _)| name.into_string().ok()).filter(|name| is_switch(name)) {
            start.env_remove(name);
        }
    }
    start.envs(set);
    Ok(start)
}

/// Whether `name` is a variable the native renderer or its start could read as a switch, which Benchmark mode takes out before it sets its own:
/// all of them but where files are.
fn is_switch(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let ours = ["DARNER_", "SHIRAZ_", "LARP_", "VODKA_"].iter().any(|p| name.starts_with(p));
    ours && !["_DIR", "_PATH", "_FOLDER"].iter().any(|end| name.ends_with(end))
}

/// What the launcher's settings mean for the native renderer: the console it plays as, the cap on unpacked textures kept on the disk, the data
/// folder of the other renderer, whose saves and in-game settings the native start copies in once (native/apps/start/src/import.rs), Shiraz's
/// version for its log, and Benchmark mode with its preset ([`benchmark`]).
/// Accurate Xbox Vibration, as the launcher's Controls set it (`native/crates/darner-input/src/impulse`): always said, so that off is off.
fn impulse(launch: &crate::config::LaunchOptions) -> Vec<(&'static str, String)> {
    if !launch.xbox_accurate_vibration {
        return vec![("SHIRAZ_IMPULSE", "0".into())];
    }
    let mut env = vec![("SHIRAZ_IMPULSE", "1".to_owned())];
    let strength = match launch.xbox_trigger_strength.as_str() {
        "75" => "0.75",
        "50" => "0.5",
        "25" => "0.25",
        _ => "1",
    };
    env.push(("SHIRAZ_IMPULSE_STRENGTH", strength.into()));
    if !launch.xbox_car_feedback {
        env.push(("SHIRAZ_IMPULSE_CAR", "0".into()));
    }
    let off: Vec<&str> = [
        (launch.xbox_rumble_braking, "braking"),
        (launch.xbox_rumble_traction, "traction"),
        (launch.xbox_rumble_shifts, "shifts"),
        (launch.xbox_rumble_damage, "damage"),
        (launch.xbox_rumble_crashes, "crashes"),
        (launch.xbox_rumble_landings, "landings"),
    ]
    .into_iter()
    .filter(|(on, _)| !on)
    .map(|(_, name)| name)
    .collect();
    env.push(("SHIRAZ_IMPULSE_OFF", off.join(",")));
    env
}

fn carried(config: &crate::config::Config) -> Vec<(&'static str, String)> {
    let mut all = vec![
        (
            "SHIRAZ_NATIVE_IMPORT_FROM",
            config.paths.data_dir.to_string_lossy().into_owned(),
        ),
        // Where the other renderer's list of the engine's pipelines lies, which the first Prepare Shaders starts from
        // (native/apps/start/src/main.rs, `list_of_3_5`): only read, and the native renderer keeps its own cache where it was.
        (
            "SHIRAZ_CACHE_DIR",
            config.paths.cache_dir.to_string_lossy().into_owned(),
        ),
        ("DARNER_CONSOLE", config.launch.console.clone()),
        (
            "SHIRAZ_VERSION",
            crate::updater::shown_version(env!("CARGO_PKG_VERSION")),
        ),
        // The monitor the game opens on, as the other renderer gets it (`compat::command`; empty: the main one).
        ("SHIRAZ_MONITOR", config.launch.game_monitor.trim().to_owned()),
        // (Always set, so that one left in the environment does not turn it on.)
        (
            "SHIRAZ_BENCHMARK",
            if config.launch.benchmark { "1" } else { "0" }.to_owned(),
        ),
    ];
    // One set of saves for both renderers (`crate::shared_saves`; native/crates/darner-pc/src/start.rs).
    if let Some(saves) = &config.saves {
        all.push(("SHIRAZ_SAVES_DIR", saves.to_string_lossy().into_owned()));
    }
    // Shiraz's add-ons, as its other renderer has them: the store ids of the Ultimate Edition and Vice City Pack switches, none with them off
    // (always set, so that one left in the environment does not count).
    all.push((
        "SHIRAZ_OWNED",
        owned(config.launch.ultimate_edition, config.launch.vice_city_pack),
    ));
    all.extend(impulse(&config.launch));
    all.extend(options(config));
    if let Some(cap) = config.launch.dstorage_cache_gb {
        all.push(("DARNER_DSTORAGE_CACHE_GB", cap.to_string()));
    }
    if config.launch.benchmark {
        all.extend(benchmark(&config.launch.console));
    }
    if config.flow_picked && !config.launch.benchmark {
        all.push(("DARNER_FRAME_GENERATION", "off".to_owned()));
    }
    all
}

/// The launcher's other options that the native renderer has too, each by its variable. (Those in its settings file go there:
/// [`crate::shared_settings`].) Where one is as it is by itself, nothing is said.
fn options(config: &crate::config::Config) -> Vec<(&'static str, String)> {
    use crate::config::PlayStationInput;
    let launch = &config.launch;
    let mut all: Vec<(&'static str, String)> = vec![
        ("SHIRAZ_OVERLAY_THEME", super::compat::overlay_theme_env(&config.theme)),
        ("DARNER_PERF_OVERLAY", if launch.perf_overlay { "1" } else { "0" }.into()),
    ];
    let mut say = |when: bool, name: &'static str, value: &str| {
        if when {
            all.push((name, value.to_owned()));
        }
    };
    say(!launch.game_language.is_empty() && launch.game_language != "auto", "DARNER_GAME_LANGUAGE", &launch.game_language);
    say(launch.vsync, "DARNER_VSYNC", "1");
    say(!launch.allow_tearing, "DARNER_NO_TEARING", "1");
    say(launch.gpu_crash_diagnostics, "DARNER_D3D12_DRED", "1");
    match launch.ds_input {
        PlayStationInput::Auto => {}
        PlayStationInput::Native => say(true, "DARNER_DUALSENSE", "native"),
        PlayStationInput::Sdl => say(true, "DARNER_DUALSENSE", "auto"),
    }
    say(!launch.ds_triggers, "DARNER_DS_TRIGGERS", "0");
    say(!launch.ds_haptics, "DARNER_DS_HAPTICS", "0");
    let strength = launch.ds_trigger_strength.as_str();
    say(matches!(strength, "strong" | "medium" | "weak" | "off"), "DARNER_DS_TRIGGER_STRENGTH", strength);
    say(launch.ds_lightbar != "dynamic" && !launch.ds_lightbar.is_empty(), "DARNER_DS_LIGHTBAR", &launch.ds_lightbar);
    // (Benchmark mode: the game as it is.)
    say(launch.benchmark || launch.disable_native_mods, "DARNER_NO_MODS", "1");
    if !launch.benchmark {
        say(launch.weather_fix, "DARNER_WEATHER_FIX", "1");
        say(launch.rain_fix, "DARNER_RAIN_FIX", "1");
        say(launch.stream_budget.is_some(), "DARNER_STREAM_BUDGET_MB", &launch.stream_budget.unwrap_or(0).to_string());
    }
    all
}

/// The store ids of the add-ons the player says they own.
fn owned(ultimate_edition: bool, vice_city_pack: bool) -> String {
    [
        (ultimate_edition, "9PN4LLBR8RCH"),
        (vice_city_pack, "9PLVSSH8849X"),
    ]
    .into_iter()
    .filter_map(|(owned, id)| owned.then_some(id))
    .collect::<Vec<_>>()
    .join(",")
}

/// Benchmark mode's preset for the native renderer (docs/BENCHMARK.md): the console's picture size and upscaler, and the game's own for the rest
/// that a variable of the native renderer holds. A variable counts over the player's own settings, and the in-game menu shows its row as fixed.
fn benchmark(console: &str) -> Vec<(&'static str, String)> {
    let mut all = if console == "series-x" {
        // The game's own upscaler at 3840x2160.
        vec![
            ("DARNER_RESOLUTION", "3840x2160"),
            ("DARNER_UPSCALER", "off"),
        ]
    } else {
        // AMD's FSR from 1280x720 (two thirds) to 1920x1080, in the place of the console's own version of it.
        vec![
            ("DARNER_RESOLUTION", "1920x1080"),
            ("DARNER_UPSCALER", "fsr"),
            ("DARNER_UPSCALER_SCALE", "quality"),
        ]
    };
    all.extend([
        ("DARNER_FRAME_GENERATION", "off"),
        ("DARNER_SHARPENING", "off"),
        ("DARNER_HDR", "off"),
        ("DARNER_RR", "off"),
        ("DARNER_RAY_TRACING", "hardware"),
        ("DARNER_MENU_RT", "hardware"),
        // Light passes as the game has them: none left out.
        ("DARNER_DISTANT_RT_SHADOWS", "on"),
        ("DARNER_WATER_LIGHT", "on"),
        ("DARNER_LEAVE_OUT", "run"),
        // Textures as the game asks for them.
        ("DARNER_MIP_BIAS", "off"),
        ("DARNER_TEXTURE_DETAIL", "full"),
        ("DARNER_ANISO", "0"),
        // The finished picture as the game makes it.
        ("DARNER_SHADOW_LIFT", "off"),
        ("DARNER_EXPOSURE", "0.0"),
    ]);
    all.into_iter().map(|(k, v)| (k, v.to_owned())).collect()
}

fn start_with(root: &Path, game: &Path, prepare: bool) -> Option<Command> {
    let exe = root.join(START);
    if !exe.is_file() {
        return None;
    }
    let mut start = super::command(&exe);
    start
        .current_dir(exe.parent()?)
        .args(prepare.then_some("prepare"))
        .arg(game)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Some(start)
}

/// How far the pipelines are: so many made of so many; how much of the work that is, by what each costs the driver (one takes three thousandths of a
/// second, another ten seconds); and seconds left if known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Compiling {
    pub made: u64,
    pub of: u64,
    pub percent: u8,
    pub left: Option<u64>,
}

/// What a line of the start means for the launcher's status.
#[derive(Debug, PartialEq)]
pub enum News {
    /// The shader pack: so many of so many.
    Pack(u64, u64),
    /// The pipelines.
    Pipelines(Compiling),
    /// The game program runs.
    Started,
    /// Something to show as it is.
    Said(String),
}

/// What the start said, over its run.
#[derive(Debug, Default)]
pub struct Said {
    pub started: bool,
    /// Why it cannot start, as it said.
    pub cannot: Option<String>,
}

impl Said {
    pub fn observe(&mut self, line: &str) -> Option<News> {
        let rest = line.trim().strip_prefix(LINE)?;
        if let Some(why) = rest.strip_prefix("cannot start: ") {
            self.cannot = Some(why.trim().to_owned());
            return None;
        }
        if rest.starts_with("started ") {
            self.started = true;
            return Some(News::Started);
        }
        if let Some(far) = rest.strip_prefix("pack ") {
            let mut numbers = far.split_whitespace().map(str::parse::<u64>);
            if let (Some(Ok(done)), Some(Ok(total)), None) =
                (numbers.next(), numbers.next(), numbers.next())
            {
                return (total > 0).then_some(News::Pack(done.min(total), total));
            }
        }
        if rest.starts_with("pipelines: compiling") {
            return Some(News::Said(compiling(&Compiling::default())));
        }
        if let Some(far) = rest.strip_prefix("pipelines ") {
            let numbers: Vec<i64> = far.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if let [done, work, made, of, left] = numbers.iter().map(|n| u64::try_from(*n).ok()).collect::<Vec<_>>()[..] {
                let (done, work) = (done.unwrap_or(0), work.unwrap_or(0));
                let (made, of) = (made.unwrap_or(0), of.unwrap_or(0));
                let percent = (work > 0).then(|| (done.min(work) * 100 / work) as u8)?;
                return Some(News::Pipelines(Compiling { made: made.min(of), of, percent, left }));
            }
            return None;
        }
        if rest.starts_with("making the shader pack") {
            return Some(News::Said(MAKING.to_owned()));
        }
        None
    }

    /// Why the native renderer cannot start on this PC, after the start ended with `code`: only where the game program never began.
    pub fn cannot(&self, code: Option<i32>) -> Option<String> {
        (!self.started && code == Some(CANNOT)).then(|| {
            self.cannot
                .clone()
                .unwrap_or_else(|| "the native renderer said nothing".to_owned())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accurate_xbox_vibration_is_said_as_the_launcher_has_it() {
        let mut launch = crate::config::LaunchOptions::default();
        assert_eq!(impulse(&launch), vec![("SHIRAZ_IMPULSE", "0".to_owned())]);
        launch.xbox_accurate_vibration = true;
        launch.xbox_trigger_strength = "50".into();
        launch.xbox_rumble_shifts = false;
        let env = impulse(&launch);
        assert!(env.contains(&("SHIRAZ_IMPULSE", "1".to_owned())) && env.contains(&("SHIRAZ_IMPULSE_STRENGTH", "0.5".to_owned())));
        assert!(env.contains(&("SHIRAZ_IMPULSE_OFF", "shifts".to_owned())));
    }

    #[test]
    fn the_add_on_switches_name_their_ids_and_nothing_else() {
        assert_eq!(owned(true, true), "9PN4LLBR8RCH,9PLVSSH8849X");
        assert_eq!(owned(true, false), "9PN4LLBR8RCH");
        assert_eq!(owned(false, true), "9PLVSSH8849X");
        assert_eq!(owned(false, false), "");
    }

    #[test]
    fn the_start_is_read_line_by_line() {
        let mut said = Said::default();
        assert_eq!(said.observe("shiraz-native card NVIDIA GeForce GTX 1650, driver 32.0, programs for nvidia-32-without-rays"), None);
        assert_eq!(
            said.observe("shiraz-native making the shader pack for nvidia-32-without-rays ..."),
            Some(News::Said(MAKING.to_owned()))
        );
        assert_eq!(
            said.observe("shiraz-native pack 120 26422"),
            Some(News::Pack(120, 26422))
        );
        assert_eq!(said.observe("shiraz-native pack 0 0"), None);
        assert_eq!(said.observe("shiraz-native pipelines 300 1200 90 9000 600"), Some(News::Pipelines(Compiling { made: 90, of: 9000, percent: 25, left: Some(600) })));
        assert_eq!(said.observe("shiraz-native pipelines 300 1200 90 9000 -1"), Some(News::Pipelines(Compiling { made: 90, of: 9000, percent: 25, left: None })));
        assert_eq!(said.observe("shiraz-native pipelines 0 0 0 0 -1"), None);
        let far = |percent, left| compiling(&Compiling { made: 90, of: 9000, percent, left });
        assert_eq!(far(25, Some(600)), "Preparing the shaders play uses: 90 of 9000 (25%), about 10 minutes left. Stopping is safe: the next start goes on from here.");
        assert!(far(25, None).contains("(25%). ") && far(99, Some(5)).contains("under 2 minutes") && far(100, Some(0)).contains("(100%). "));
        assert!(matches!(said.observe("shiraz-native pipelines: compiling what play needs"), Some(News::Said(_))));
        assert_eq!(said.observe("shiraz-native pipelines: the step ended after 4 s (0)"), None);
        assert_eq!(said.observe("something else"), None);
        assert!(said.cannot(Some(CANNOT)).is_some());
        assert_eq!(
            said.observe("shiraz-native started C:\\x\\shiraz-game.exe"),
            Some(News::Started)
        );
        // The game program ran: what it ends with is the game's own.
        assert_eq!(said.cannot(Some(CANNOT)), None);
    }

    #[test]
    fn only_a_start_that_cannot_start_says_why() {
        let mut said = Said::default();
        said.observe("shiraz-native cannot start: GTX 1050 lacks mesh shaders");
        assert_eq!(
            said.cannot(Some(CANNOT)).as_deref(),
            Some("GTX 1050 lacks mesh shaders")
        );
        assert_eq!(said.cannot(Some(1)), None);
        assert_eq!(said.cannot(None), None);
    }

    #[test]
    fn the_console_and_the_saves_folder_are_carried_over() {
        let mut config = crate::config::Config::default();
        config.paths.data_dir = "D:\\data".into();
        let all = carried(&config);
        assert!(
            all.contains(&("DARNER_CONSOLE", "series-s".to_owned())),
            "{all:?}"
        );
        assert!(
            all.contains(&("SHIRAZ_NATIVE_IMPORT_FROM", "D:\\data".to_owned())),
            "{all:?}"
        );
        config.paths.cache_dir = "D:\\cache".into();
        assert!(carried(&config).contains(&("SHIRAZ_CACHE_DIR", "D:\\cache".to_owned())));
        config.launch.dstorage_cache_gb = Some(0);
        assert!(carried(&config).contains(&("DARNER_DSTORAGE_CACHE_GB", "0".to_owned())));
    }

    fn get(all: &[(&'static str, String)], key: &str) -> Option<String> {
        all.iter()
            .rev()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.clone())
    }

    #[test]
    fn the_version_is_carried_over_always_and_benchmark_mode_only_when_on() {
        let mut config = crate::config::Config::default();
        let all = carried(&config);
        let version = crate::updater::shown_version(env!("CARGO_PKG_VERSION"));
        assert_eq!(get(&all, "SHIRAZ_VERSION"), Some(version.clone()));
        assert_eq!(get(&all, "SHIRAZ_BENCHMARK").as_deref(), Some("0"));
        // Off, nothing of the preset is set: the player's own settings count.
        for key in [
            "DARNER_RESOLUTION",
            "DARNER_UPSCALER",
            "DARNER_FRAME_GENERATION",
            "DARNER_ANISO",
        ] {
            assert_eq!(get(&all, key), None, "{key}");
        }
        config.flow_picked = true;
        assert_eq!(get(&carried(&config), "DARNER_FRAME_GENERATION").as_deref(), Some("off"));
        config.launch.benchmark = true;
        let all = carried(&config);
        assert_eq!(get(&all, "SHIRAZ_BENCHMARK").as_deref(), Some("1"));
        assert_eq!(get(&all, "SHIRAZ_VERSION"), Some(version));
        assert_eq!(get(&all, "DARNER_CONSOLE").as_deref(), Some("series-s"));
        // Every key once: none says one thing and then another.
        let mut keys: Vec<_> = all.iter().map(|(k, _)| *k).collect();
        keys.sort_unstable();
        let len = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), len, "{all:?}");
    }

    /// Shiraz 3.7: Max FPS is gone; a launcher config of 3.5 with it on lowers nothing.
    #[test]
    fn a_saved_max_fps_lowers_nothing() {
        let config: crate::config::Config = serde_json::from_str(r#"{"launch": {"maxFps": true}}"#).unwrap();
        let all = carried(&config);
        for name in ["DARNER_CROWD_DENSITY", "DARNER_TRAFFIC_DENSITY", "DARNER_UPSCALER_SCALE", "DARNER_DRAW_DISTANCE", "SHIRAZ_MAX_FPS"] {
            assert_eq!(get(&all, name), None, "{name}");
        }
    }

    #[test]
    fn the_launchers_options_reach_the_native_renderer() {
        let mut config = crate::config::Config::initial(Path::new("."));
        let names = |config: &crate::config::Config| options(config).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        let usual = names(&config);
        for name in ["DARNER_VSYNC", "DARNER_NO_TEARING", "DARNER_GAME_LANGUAGE", "DARNER_DUALSENSE", "DARNER_NO_MODS", "DARNER_STREAM_BUDGET_MB"] {
            assert!(!usual.contains(&name), "{name}");
        }
        let launch = &mut config.launch;
        (launch.vsync, launch.allow_tearing, launch.weather_fix, launch.rain_fix) = (true, false, true, true);
        (launch.ds_triggers, launch.ds_haptics, launch.gpu_crash_diagnostics) = (false, false, true);
        (launch.disable_native_mods, launch.stream_budget, launch.perf_overlay) = (true, Some(2000), true);
        launch.ds_input = crate::config::PlayStationInput::Native;
        launch.game_language = "de".into();
        launch.ds_trigger_strength = "weak".into();
        launch.ds_lightbar = "#ff0000".into();
        let all = options(&config);
        for (name, value) in [
            ("DARNER_VSYNC", "1"),
            ("DARNER_NO_TEARING", "1"),
            ("DARNER_WEATHER_FIX", "1"),
            ("DARNER_RAIN_FIX", "1"),
            ("DARNER_DS_TRIGGERS", "0"),
            ("DARNER_DS_HAPTICS", "0"),
            ("DARNER_D3D12_DRED", "1"),
            ("DARNER_NO_MODS", "1"),
            ("DARNER_STREAM_BUDGET_MB", "2000"),
            ("DARNER_PERF_OVERLAY", "1"),
            ("DARNER_DUALSENSE", "native"),
            ("DARNER_GAME_LANGUAGE", "de"),
            ("DARNER_DS_TRIGGER_STRENGTH", "weak"),
            ("DARNER_DS_LIGHTBAR", "#ff0000"),
        ] {
            assert_eq!(get(&all, name).as_deref(), Some(value), "{name}");
        }
        config.launch.benchmark = true;
        let held = names(&config);
        assert!(!held.contains(&"DARNER_RAIN_FIX") && !held.contains(&"DARNER_STREAM_BUDGET_MB") && held.contains(&"DARNER_NO_MODS"));
    }

    #[test]
    fn benchmark_mode_takes_switches_out_of_the_environment_and_leaves_folders() {
        for switch in ["DARNER_PC_RENDER_WAIT", "darner_leave_out", "SHIRAZ_FRESH_AS_TITLE", "LARP_RT"] {
            assert!(is_switch(switch), "{switch}");
        }
        for other in ["PATH", "LOCALAPPDATA", "SHIRAZ_CACHE_DIR", "SHIRAZ_NATIVE_XESS_PATH", "MY_DARNER_NOTE"] {
            assert!(!is_switch(other), "{other}");
        }
    }

    #[test]
    fn benchmark_mode_holds_the_native_renderer_to_its_console_s_preset() {
        let s = benchmark("series-s");
        assert_eq!(get(&s, "DARNER_RESOLUTION").as_deref(), Some("1920x1080"));
        assert_eq!(get(&s, "DARNER_UPSCALER").as_deref(), Some("fsr"));
        assert_eq!(get(&s, "DARNER_UPSCALER_SCALE").as_deref(), Some("quality"));
        let x = benchmark("series-x");
        assert_eq!(get(&x, "DARNER_RESOLUTION").as_deref(), Some("3840x2160"));
        assert_eq!(get(&x, "DARNER_UPSCALER").as_deref(), Some("off"));
        assert_eq!(get(&x, "DARNER_UPSCALER_SCALE"), None);
        for all in [&s, &x] {
            for (key, value) in [
                ("DARNER_FRAME_GENERATION", "off"),
                ("DARNER_SHARPENING", "off"),
                ("DARNER_HDR", "off"),
                ("DARNER_RAY_TRACING", "hardware"),
                ("DARNER_MENU_RT", "hardware"),
                ("DARNER_MIP_BIAS", "off"),
                ("DARNER_TEXTURE_DETAIL", "full"),
                ("DARNER_ANISO", "0"),
            ] {
                assert_eq!(get(all, key).as_deref(), Some(value), "{key}");
            }
        }
    }

    /// 3.7's Native never started: it looked for its start in the launcher's settings folder. The two folders differ in every normal install, and
    /// an install folder may have a space in it.
    #[test]
    fn the_native_renderer_is_found_where_shiraz_is_installed_not_where_its_settings_are() {
        let pc = tempfile::tempdir().unwrap();
        let settings = pc.path().join("AppData").join("Roaming").join("io.github.2archiver.shiraz");
        let install = pc.path().join("my games 2.0").join("shiraz-win64");
        let game = pc.path().join("the game");
        std::fs::create_dir_all(&settings).unwrap();
        std::fs::create_dir_all(install.join("native")).unwrap();
        let start = install.join("native").join("shiraz-native-start.exe");
        std::fs::write(&start, b"").unwrap();
        let mut config = crate::config::Config::default();
        config.paths.game_dir = game.clone();
        config.paths.larp_exe = install.join("vodka.exe");

        // Beside the launcher, whatever vodka.exe is chosen (another one, or none yet).
        for chosen in [install.join("vodka.exe"), pc.path().join("other").join("vodka.exe"), PathBuf::new()] {
            assert_eq!(install_folder(Some(&install), &chosen), install, "{}", chosen.display());
        }
        // A launcher kept elsewhere than the rest of Shiraz: the chosen vodka.exe says where that is.
        assert_eq!(install_folder(Some(&settings), &config.paths.larp_exe), install);

        // Play and Prepare Shaders start it from there, each path whole.
        for prepare in [false, true] {
            let run = command(&install_folder(Some(&install), &config.paths.larp_exe), &config, prepare).unwrap();
            assert_eq!(run.get_program(), start.as_os_str());
            assert_eq!(run.get_current_dir(), start.parent());
            assert_eq!(run.get_args().last(), Some(game.as_os_str()));
        }

        // Where it really is missing, the message names Shiraz's folder.
        std::fs::remove_file(&start).unwrap();
        let root = install_folder(Some(&install), &config.paths.larp_exe);
        assert_eq!(root, install);
        let why = command(&root, &config, false).unwrap_err().to_string();
        assert!(why.contains(&start.display().to_string()) && !why.contains("io.github.2archiver.shiraz"), "{why}");
    }

    #[test]
    fn prepare_asks_for_the_pack_alone_and_a_missing_start_is_said() {
        let root = tempfile::tempdir().unwrap();
        let game = root.path().join("game");
        assert!(start_with(root.path(), &game, false).is_none());
        let config = crate::config::Config::default();
        let why = command(root.path(), &config, false).unwrap_err().to_string();
        assert!(why.contains("missing"), "{why}");
        std::fs::create_dir_all(root.path().join("native")).unwrap();
        std::fs::write(root.path().join(START), b"").unwrap();
        let play = start_with(root.path(), &game, false).unwrap();
        assert_eq!(play.get_args().collect::<Vec<_>>(), [game.as_os_str()]);
        let prepare = start_with(root.path(), &game, true).unwrap();
        assert_eq!(prepare.get_args().collect::<Vec<_>>(), [std::ffi::OsStr::new("prepare"), game.as_os_str()]);
        assert!(making(5894, 26422).contains("5894 of 26422 (22%)"));
    }
}
