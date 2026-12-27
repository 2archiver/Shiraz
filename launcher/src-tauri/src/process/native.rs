//! Shiraz 3.7: the native renderer's start, `native\shiraz-native-start.exe` (native/apps/start/README.md), for Play and for Prepare Shaders
//! (`prepare`: the shader pack and the game's PC program, and no game). Shiraz has no other renderer.

use std::path::Path;
use std::process::{Command, Stdio};

/// What the start ends with where the native renderer cannot start (`native/apps/start/src/main.rs`).
const CANNOT: i32 = 75;
const START: &str = "native/shiraz-native-start.exe";
/// What the start's lines begin with.
const LINE: &str = "shiraz-native ";
/// The message while the shader pack is made.
pub const MAKING: &str = "Preparing Shiraz's shaders for this card (once)";

/// That message with how far it is: `done` of `total`.
pub fn making(done: u64, total: u64) -> String {
    let percent = if total == 0 { 0 } else { done * 100 / total };
    format!("{MAKING}: {done} of {total} ({percent}%). Stopping is safe: the next start goes on from here.")
}

/// The message while the pipelines are compiled: `done` of `work` (by what they cost the driver), `left` seconds to go if known.
pub fn compiling(done: u64, work: u64, left: Option<u64>) -> String {
    let percent = if work == 0 { 0 } else { done * 100 / work };
    let left = match left {
        Some(0) => String::new(),
        Some(s) if s < 90 => ", under 2 minutes left".to_owned(),
        Some(s) => format!(", about {} minutes left", (s + 59) / 60),
        None => String::new(),
    };
    format!("Preparing Shiraz's pipelines for this card (once): {percent}%{left}. Stopping is safe: Prepare Shaders goes on from here next time.")
}

/// The start of the native renderer in Shiraz's folder `root`, for the game of `config`; `prepare`: only its shader pack and program.
pub fn command(root: &Path, config: &crate::config::Config, prepare: bool) -> anyhow::Result<Command> {
    let mut start = start_with(root, &config.paths.game_dir, prepare).ok_or_else(|| {
        anyhow::anyhow!(
            "The native renderer is missing from Shiraz's folder ({} is not there). Download Shiraz again and extract all of it into one folder.",
            root.join(START).display()
        )
    })?;
    start.envs(carried(config));
    Ok(start)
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
        ("DARNER_CONSOLE", config.launch.console.clone()),
        (
            "SHIRAZ_VERSION",
            crate::updater::shown_version(env!("CARGO_PKG_VERSION")),
        ),
        // (Always set, so that one left in the environment does not turn it on.)
        (
            "SHIRAZ_BENCHMARK",
            if config.launch.benchmark { "1" } else { "0" }.to_owned(),
        ),
    ];
    // Shiraz's add-ons, as its other renderer has them: the store ids of the Ultimate Edition and Vice City Pack switches, none with them off
    // (always set, so that one left in the environment does not count).
    all.push((
        "SHIRAZ_OWNED",
        owned(config.launch.ultimate_edition, config.launch.vice_city_pack),
    ));
    all.extend(impulse(&config.launch));
    if let Some(cap) = config.launch.dstorage_cache_gb {
        all.push(("DARNER_DSTORAGE_CACHE_GB", cap.to_string()));
    }
    if config.launch.benchmark {
        all.extend(benchmark(&config.launch.console));
    } else if config.launch.max_fps {
        all.extend(max_fps(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty())));
    }
    all
}

/// Shiraz 3.7: Max FPS on the native renderer, the launcher's switch (off by default). The game's own lower values for what costs the most and
/// that native lets a variable set: fewer people and cars, and the upscaler's smallest render size (which only counts with FSR or XeSS on).
/// Draw distance is left as the player has it: 3.5 kept the game's own in cutscenes, and native can't tell them apart yet, so a lower one
/// would make people in cutscenes coarser. A variable the player set wins (`set`), as in 3.5. F10 shows these rows as fixed.
fn max_fps(set: impl Fn(&str) -> bool) -> Vec<(&'static str, String)> {
    [
        ("DARNER_CROWD_DENSITY", "10%"),
        ("DARNER_TRAFFIC_DENSITY", "10%"),
        ("DARNER_UPSCALER_SCALE", "ultra performance"),
    ]
    .into_iter()
    .filter(|(name, _)| !set(name))
    .map(|(name, value)| (name, value.to_owned()))
    .collect()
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

/// What a line of the start means for the launcher's status.
#[derive(Debug, PartialEq)]
pub enum News {
    /// The shader pack: so many of so many.
    Pack(u64, u64),
    /// The pipelines: so much of so much work done, and seconds left if known.
    Pipelines(u64, u64, Option<u64>),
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
            return Some(News::Said(compiling(0, 1, None)));
        }
        if let Some(far) = rest.strip_prefix("pipelines ") {
            let numbers: Vec<i64> = far.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if let [done, work, _made, _missing, left] = numbers[..] {
                let work = work.max(0) as u64;
                return (work > 0).then(|| News::Pipelines((done.max(0) as u64).min(work), work, u64::try_from(left).ok()));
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
        assert_eq!(said.observe("shiraz-native pipelines 300 1200 90 9000 600"), Some(News::Pipelines(300, 1200, Some(600))));
        assert_eq!(said.observe("shiraz-native pipelines 300 1200 90 9000 -1"), Some(News::Pipelines(300, 1200, None)));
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

    #[test]
    fn max_fps_uses_the_game_s_lower_values_and_leaves_the_player_s_own() {
        let all = max_fps(|_| false);
        assert_eq!(get(&all, "DARNER_CROWD_DENSITY").as_deref(), Some("10%"));
        assert_eq!(get(&all, "DARNER_TRAFFIC_DENSITY").as_deref(), Some("10%"));
        assert_eq!(get(&all, "DARNER_UPSCALER_SCALE").as_deref(), Some("ultra performance"));
        assert_eq!(get(&all, "DARNER_DRAW_DISTANCE"), None, "cutscenes keep their detail");
        let mine = max_fps(|name| name == "DARNER_CROWD_DENSITY");
        assert_eq!(get(&mine, "DARNER_CROWD_DENSITY"), None);
        assert_eq!(mine.len(), 2);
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
