use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, DEFAULT, SETTINGS};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const THEME_TOKENS: &[&str] = &[
    "bg",
    "bg-elevated",
    "surface",
    "surface-hover",
    "border",
    "border-strong",
    "fg",
    "fg-muted",
    "fg-subtle",
    "accent",
    "accent-fg",
    "ok",
    "warn",
    "danger",
];

/// Shiraz 3.7: the renderers ([`LaunchOptions::renderer`]).
pub const COMPATIBILITY: &str = "compatibility";
pub const NATIVE: &str = "native";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paths {
    pub game_dir: PathBuf,
    pub larp_exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub bindings: PathBuf,
    pub shader_replace: PathBuf,
    /// Extra mods folder (`LARP_MODS_DIR`), searched before `mods` beside vodka.exe.
    pub mods_dir: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayStationInput {
    #[default]
    Auto,
    Native,
    Sdl,
}

// Read the old checkbox only when the new selection is absent. A serde
// alias would reject configs containing both keys as a duplicate field.
mod ds_input {
    use super::PlayStationInput;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PlayStationInput, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SavedInput {
            ds_input: Option<PlayStationInput>,
            #[serde(default)]
            ds_prefer_native: bool,
        }
        let saved = SavedInput::deserialize(deserializer)?;
        Ok(saved.ds_input.unwrap_or(if saved.ds_prefer_native {
            PlayStationInput::Native
        } else {
            PlayStationInput::Auto
        }))
    }

    pub fn serialize<S: Serializer>(mode: &PlayStationInput, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map([("dsInput", mode)])
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub console: String,
    pub resolution: String,
    pub skip_intro: bool,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub kept_mips_mb: Option<u64>,
    pub ultimate_edition: bool,
    pub vice_city_pack: bool,
    pub dlss_preset: String,
    pub dlss_int8: String,
    pub rt: String,
    pub mip_bias: Option<f32>,
    pub subrender_workers: u8,
    pub lazy_pipelines: bool,
    /// Shiraz quick start: the loading screen waits 30 s at most, the rest
    /// of the shaders are made while playing (`SHIRAZ_QUICK_START`).
    pub quick_start: bool,
    /// Galaxy-eyes clamp (`LARP_CLAMP_HDR`). Shiraz 3.2: always on and no
    /// longer read; kept so configs saved before 3.2 still load.
    pub clamp_hdr: bool,
    /// More pipeline workers while the CPU has room (`SHIRAZ_ADAPTIVE_WORKERS`).
    pub adaptive_workers: bool,
    /// World draws wait for their shaders instead of being left out
    /// (`LARP_WAIT_PIPELINES`): no missing objects, more hitches.
    pub wait_world_shaders: bool,
    /// Shiraz 1.7.1: hardware ray tracing on a card with DXR 1.1 (off:
    /// `SHIRAZ_FORCE_NO_RT=1`, the no-RT path). Does nothing on a card
    /// without it, which always takes the no-RT path.
    pub hardware_rt: bool,
    /// Shiraz 1.7.1 Benchmark mode for testers (`SHIRAZ_BENCHMARK=1`):
    /// Activity.wtf's four gates kept, every counter logged as a receipt.
    pub benchmark: bool,
    /// Discarded render targets are zeroed (`SHIRAZ_ZERO_DISCARDED`).
    pub zero_discarded: bool,
    /// Shiraz 1.9: the 1.8.1 focus slow-motion fix (placed alias heaps).
    /// Shiraz 3.2: always on and no longer read; kept so configs saved
    /// before 3.2 still load.
    pub focus_fix: bool,
    /// Shiraz 2.9: Darner's Reverse ReBAR (`SHIRAZ_RRB=1`): past a line under
    /// the card's budget, streamed textures, texture objects that are no
    /// targets or depth, copies of title memory and then geometry are made in
    /// the PC's memory. Off by default. Runtime only, no rebuild.
    pub reverse_rebar: bool,
    /// The shaders the frame being drawn binds are built first, side by
    /// side, while the game waits for one (`SHIRAZ_ASK_EARLY`).
    pub ask_early: bool,
    /// No Windows "Not responding" window over the game while a draw waits
    /// for a shader (`SHIRAZ_GHOST_WINDOW=0`; off keeps Windows' default).
    pub hide_not_responding: bool,
    /// Fresh driver compiles at once by pipeline workers
    /// (`SHIRAZ_DRIVER_COMPILES`, "0" for no cap).
    pub driver_compiles: String,
    /// Keep more in RAM on a PC with plenty (driver cache, translated
    /// shaders, streamed memory, decoded data).
    pub use_spare_ram: bool,
    /// Title queue calls on their own thread (`LARP_SUBMIT_AHEAD`).
    pub submit_ahead: bool,
    /// 0.5 ms timer (`SHIRAZ_FINE_TIMER`, from mothercore).
    pub fine_timer: bool,
    /// On a CPU without `monitorx`/`mwaitx` (Intel), the title's wait loops
    /// are patched where they fault instead of caught at every turn
    /// (LarpCity's `LARP_PATCH_WAITS`; off sets it to 0). Runtime only.
    pub patch_waits: bool,
    /// Command translation threads (`LARP_THIN_THREADS`); "auto" leaves it
    /// to the runtime (half the logical CPUs, 2 to 8).
    pub thin_threads: String,
    pub prepare_mode: String,
    /// Shiraz 3.7: which renderer Play and Prepare Shaders run. "compatibility" (the default, 3.5's vodka.exe) or "native" (
    /// `native\shiraz-native-start.exe`). There is no fallback: the one chosen is the one that runs, each with its own shaders and data.
    pub renderer: String,
    pub perf_overlay: bool,
    pub hide_pipeline_banner: bool,
    /// Shiraz 1.9: the launcher minimizes while the game runs only when
    /// asked. A new key (`minimizeWhilePlaying`, off by default), so the old
    /// `autoMinimize` that was on by default is left behind.
    pub minimize_while_playing: bool,
    pub game_language: String,
    pub ultrawide: bool,
    pub disable_native_mods: bool,
    pub allow_tearing: bool,
    pub vsync: bool,
    pub async_compute: bool,
    pub weather_fix: bool,
    /// Restore missing rainfall during free roam (VODKA 0.7.4). On by
    /// default since Shiraz 2.0 ([`SHIRAZ_DEFAULTS`] 3).
    pub rain_fix: bool,
    pub gpu_crash_diagnostics: bool,
    #[serde(flatten, with = "ds_input")]
    pub ds_input: PlayStationInput,
    pub ds_triggers: bool,
    pub ds_trigger_strength: String,
    pub ds_lightbar: String,
    pub ds_haptics: bool,
    /// Accurate Xbox vibration (Darner's impulse triggers and car feedback).
    /// Off by default since 1.7.2: the pad gets the game's own two-motor rumble
    /// through XInput, as before 1.7.0 (`LARP_IMPULSE_TRIGGERS=0`). A new key,
    /// so 1.7.0's saved `xboxTriggers: true` does not carry over.
    pub xbox_accurate_vibration: bool,
    /// Shiraz 1.8.0: the monitor the game opens on, as a Windows display device
    /// (`\\.\DISPLAY2`), passed as `SHIRAZ_MONITOR`. Empty (the default) leaves
    /// the window where Windows puts it, as before.
    pub game_monitor: String,
    /// Their strength in percent: `100`, `75`, `50` or `25`.
    pub xbox_trigger_strength: String,
    /// The car feedback on the triggers, and each of its cases.
    pub xbox_car_feedback: bool,
    pub xbox_rumble_braking: bool,
    pub xbox_rumble_traction: bool,
    pub xbox_rumble_shifts: bool,
    pub xbox_rumble_damage: bool,
    pub xbox_rumble_crashes: bool,
    pub xbox_rumble_landings: bool,
    pub dstorage_cache_gb: Option<u64>,
    pub use_mfg_unlocker: bool,
    pub mfg_unlocker: PathBuf,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            console: "series-s".into(),
            resolution: DEFAULT.into(),
            skip_intro: true,
            stream_budget: None,
            card_budget: None,
            kept_mips_mb: None,
            ultimate_edition: false,
            vice_city_pack: false,
            dlss_preset: DEFAULT.into(),
            dlss_int8: "off".into(),
            rt: "hardware".into(),
            mip_bias: None,
            // Zero lets the game pick from the CPU's threads (VODKA 0.7.4:
            // 6 on a 6-core/12-thread CPU, 8 from 16 threads up).
            subrender_workers: 0,
            lazy_pipelines: false,
            quick_start: false,
            // Shiraz 1.6: the galaxy eyes fix is on by default (the user's
            // choice). 1.6's translator changed, so its first launch rebuilds
            // the shaders anyway and the fix adds no second rebuild.
            clamp_hdr: true,
            adaptive_workers: true,
            wait_world_shaders: false,
            hardware_rt: true,
            benchmark: false,
            zero_discarded: true,
            focus_fix: true,
            reverse_rebar: false,
            ask_early: true,
            hide_not_responding: true,
            driver_compiles: "4".into(),
            // Shiraz 1.5: on by default where the PC has the room for it.
            use_spare_ram: spare_ram_default(),
            submit_ahead: false,
            fine_timer: true,
            patch_waits: true,
            thin_threads: "auto".into(),
            prepare_mode: "full".into(),
            renderer: COMPATIBILITY.into(),
            perf_overlay: false,
            hide_pipeline_banner: false,
            minimize_while_playing: false,
            game_language: "auto".into(),
            ultrawide: false,
            disable_native_mods: false,
            allow_tearing: true,
            vsync: false,
            async_compute: true,
            weather_fix: false,
            rain_fix: true,
            gpu_crash_diagnostics: false,
            ds_input: PlayStationInput::Auto,
            ds_triggers: true,
            ds_trigger_strength: "strong".into(),
            ds_lightbar: "dynamic".into(),
            ds_haptics: true,
            xbox_accurate_vibration: false,
            game_monitor: String::new(),
            xbox_trigger_strength: "100".into(),
            xbox_car_feedback: true,
            xbox_rumble_braking: true,
            xbox_rumble_traction: true,
            xbox_rumble_shifts: true,
            xbox_rumble_damage: true,
            xbox_rumble_crashes: true,
            xbox_rumble_landings: true,
            dstorage_cache_gb: None,
            use_mfg_unlocker: true,
            mfg_unlocker: PathBuf::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Theme {
    pub preset: String,
    pub colors: settings::Values,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "shiraz".into(),
            colors: Default::default(),
        }
    }
}

/// Use the Windows display language, which may differ from the regional format.
pub fn system_language() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
        let mut name = [0u16; 85];
        // SAFETY: the default sort ID is zero. The binding supplies the buffer length.
        let n = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
        if n > 1 {
            return String::from_utf16(&name[..n as usize - 1]).ok();
        }
    }
    None
}

fn default_language() -> String {
    "auto".into()
}

pub const SUPPORTED_LANGUAGES: &[&str] = &[
    "auto", "ar", "en", "zh-CN", "zh-TW", "es", "pt-BR", "fr", "de", "ru", "it", "pl", "tr", "ko",
];

pub const SUPPORTED_GAME_LANGUAGES: &[&str] = &[
    "auto", "en-US", "fr-FR", "de-DE", "it-IT", "es-ES", "es-MX", "pt-BR", "pt-PT", "ru-RU",
    "pl-PL", "ko-KR", "zh-CN", "zh-TW",
];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    pub paths: Paths,
    pub launch: LaunchOptions,
    pub theme: Theme,
    #[serde(default = "default_language")]
    pub language: String,
    /// Shiraz: the last set of default changes this config has had
    /// ([`SHIRAZ_DEFAULTS`]); 0 in a config saved before 1.5.
    #[serde(default, rename = "shirazDefaults")]
    pub shiraz_defaults: u32,
    /// Shiraz 4.2: the version of Shiraz each renderer's shaders were last prepared for, by the renderer's name. The Play page says so where that
    /// isn't this one.
    #[serde(rename = "preparedFor")]
    pub prepared_for: std::collections::BTreeMap<String, String>,
    /// For one start only: the folder both renderers save in, and what the log says of it ([`crate::shared_saves`]).
    #[serde(skip)]
    pub saves: Option<PathBuf>,
    #[serde(skip)]
    pub saves_line: Option<String>,
    /// For one start only: the frame generator picked is Optical flow, which the native renderer has not ([`crate::shared_settings`]).
    #[serde(skip)]
    pub flow_picked: bool,
    /// What to tell the player of a newer `vodka.exe` that was taken when this was read ([`crate::engine::takes_its_own`]).
    #[serde(skip)]
    pub engine_taken: Option<String>,
}

/// Shiraz: bumped when an improvement is turned on by default, so a config
/// saved by an older Shiraz gets it once ([`Config::load`]); turned off
/// after that, it stays off.
/// 1 (1.5): 0.5 ms timer, and spare RAM on a PC with 24 GB or more.
/// 2 (1.6): the galaxy eyes fix (`clamp_hdr`).
/// 3 (2.0): the rain fix (`rain_fix`), so free roam rains as it should.
/// 4 (4.2): Quick Start off, as the Shiraz author asked. 1.5 had turned it on for everybody, and a saved config
/// doesn't tell who chose it, so it goes off once for all; turned on after that, it stays on.
pub const SHIRAZ_DEFAULTS: u32 = 4;

/// Spare RAM is on by default with 24 GB or more: it keeps about 2 GB more
/// in memory, which a 16 GB PC running the game cannot spare.
pub fn spare_ram_default() -> bool {
    spare_ram_fits(crate::pcsetup::total_ram_gb())
}

/// `ram_gb` 0 is unknown: no.
pub fn spare_ram_fits(ram_gb: f64) -> bool {
    ram_gb >= 23.5
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paths: Paths::default(),
            launch: LaunchOptions::default(),
            theme: Theme::default(),
            language: default_language(),
            shiraz_defaults: SHIRAZ_DEFAULTS,
            prepared_for: Default::default(),
            saves: None,
            saves_line: None,
            flow_picked: false,
            engine_taken: None,
        }
    }
}

impl Config {
    pub fn initial(base: &Path) -> Self {
        let from_env = |key| {
            env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let cwd = env::current_dir().ok();
        let launcher = env::current_exe().ok();
        let beside = launcher.as_deref().and_then(Path::parent);
        let game_dir = from_env("LARP_GAME_DIR")
            .or_else(|| {
                [cwd.as_deref(), beside, beside.and_then(Path::parent)]
                    .into_iter()
                    .flatten()
                    .find(|dir| dir.join(GAME_EXE).is_file())
                    .map(Path::to_owned)
            })
            .unwrap_or_default();
        let larp_exe = [beside, cwd.as_deref(), Some(game_dir.as_path())]
            .into_iter()
            .flatten()
            .filter(|dir| !dir.as_os_str().is_empty())
            .flat_map(|dir| {
                [
                    dir.join("vodka.exe"),
                    dir.join("bin").join("vodka.exe"),
                    dir.join("larp.exe"),
                    dir.join("bin").join("larp.exe"),
                ]
            })
            .find(|file| file.is_file())
            .unwrap_or_default();
        let bindings = from_env("LARP_MNK_BINDINGS").unwrap_or_else(|| {
            let file = game_dir.join("bindings.ini");
            if file.is_absolute() && file.is_file() {
                file
            } else {
                PathBuf::new()
            }
        });
        // An installed (not portable) Shiraz uses the game's own folder,
        // `%LOCALAPPDATA%\Shiraz`, for saves and the shader cache: the same one
        // vodka.exe uses when Americas Launcher starts it, so both share one
        // cache. A portable one keeps them beside the launcher.
        let portable = beside == Some(base);
        let data_dir = from_env("LARP_DATA_DIR")
            .or_else(|| existing_subdir(&game_dir, "data"))
            .or_else(|| beside.and_then(|dir| existing_subdir(dir, "data")))
            .or_else(|| (!portable).then(|| shiraz_dir("data")).flatten())
            .unwrap_or_else(|| base.join("data"));
        // A portable install keeps its cache beside the launcher (#709).
        let cache_dir = from_env("LARP_CACHE_DIR")
            .or_else(|| beside.and_then(|dir| existing_subdir(dir, "cache")))
            .or_else(|| (!portable).then(|| shiraz_dir("cache")).flatten())
            .unwrap_or_else(|| base.join("cache"));
        Self {
            paths: Paths {
                game_dir,
                larp_exe,
                data_dir,
                bindings,
                cache_dir,
                shader_replace: from_env("LARP_SHADER_REPLACE").unwrap_or_default(),
                mods_dir: PathBuf::new(),
            },
            ..Self::default()
        }
    }

    pub fn load(base: &Path) -> Result<Self> {
        let path = base.join("launcher-config.json");
        match fs::read(&path) {
            Ok(bytes) => {
                // serde_json rejects a UTF-8 byte order mark, which Windows editors add.
                let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                let mut config: Self = serde_json::from_slice(json)
                    .with_context(|| format!("Reading {}", path.display()))?;
                let beside = env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_owned));
                let mut dirty = migrate_core_exe(&mut config.paths, beside.as_deref());
                config.engine_taken = crate::engine::takes_its_own(&mut config.paths, beside.as_deref(), &crate::engine::version);
                dirty |= config.engine_taken.is_some();
                let workers = config.launch.subrender_workers;
                if workers != 0 && !(5..=8).contains(&workers) {
                    config.launch.subrender_workers = workers.clamp(5, 8);
                    dirty = true;
                }
                if config.launch.rt != "hardware" {
                    config.launch.rt = "hardware".into();
                    dirty = true;
                }
                if !SUPPORTED_LANGUAGES.contains(&config.language.as_str()) {
                    config.language = default_language();
                    dirty = true;
                }
                if !SUPPORTED_GAME_LANGUAGES.contains(&config.launch.game_language.as_str()) {
                    config.launch.game_language = "auto".into();
                    dirty = true;
                }
                if config.shiraz_defaults < 1 {
                    config.launch.fine_timer = true;
                    config.launch.use_spare_ram |= spare_ram_default();
                }
                if config.shiraz_defaults < 2 {
                    config.launch.clamp_hdr = true;
                }
                if config.shiraz_defaults < 3 {
                    config.launch.rain_fix = true;
                }
                if config.shiraz_defaults < 4 {
                    config.launch.quick_start = false;
                }
                if config.shiraz_defaults < SHIRAZ_DEFAULTS {
                    config.shiraz_defaults = SHIRAZ_DEFAULTS;
                    dirty = true;
                }
                if dirty {
                    let _ = config.save(base);
                }
                Ok(config)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self::initial(base))
            }
            Err(error) => Err(error).with_context(|| format!("Opening {}", path.display())),
        }
    }

    pub fn save(&self, base: &Path) -> Result<()> {
        self.validate()?;
        // The launcher's page sends back what it was given; a config it
        // saves has had this launcher's defaults ([`Config::load`]).
        let mut config = self.clone();
        config.shiraz_defaults = SHIRAZ_DEFAULTS;
        let mut bytes = serde_json::to_vec_pretty(&config)?;
        bytes.push(b'\n');
        settings::atomic_write(&base.join("launcher-config.json"), &bytes)
    }

    pub fn validate(&self) -> Result<()> {
        let options = &self.launch;
        ensure!(
            matches!(options.xbox_trigger_strength.as_str(), "100" | "75" | "50" | "25"),
            "Choose an Xbox trigger strength"
        );
        ensure!(
            matches!(options.console.as_str(), "series-x" | "series-s"),
            "Choose a console"
        );
        ensure!(
            options.resolution == DEFAULT
                || SETTINGS.iter().any(|def| {
                    def.key == "resolution"
                        && def
                            .choices
                            .iter()
                            .any(|choice| choice.text == options.resolution)
                }),
            "Choose a supported resolution"
        );
        ensure!(
            matches!(
                options.dlss_preset.as_str(),
                "default" | "M" | "L" | "K" | "J" | "E" | "D" | "C" | "B" | "A"
            ),
            "Choose a supported DLSS preset"
        );
        ensure!(
            matches!(
                options.dlss_int8.as_str(),
                "off"
                    | "auto-precision"
                    | "auto-performance"
                    | "m-int8"
                    | "m-perf"
                    | "l-int8"
                    | "l-perf"
            ),
            "Choose a supported DLSS INT8 mode"
        );
        ensure!(
            matches!(options.rt.as_str(), "hardware" | "off"),
            "Choose a ray tracing mode"
        );
        ensure!(
            SUPPORTED_LANGUAGES.contains(&self.language.as_str()),
            "Choose a supported launcher language"
        );
        ensure!(
            SUPPORTED_GAME_LANGUAGES.contains(&options.game_language.as_str()),
            "Choose a supported game language"
        );
        ensure!(
            options.mip_bias.is_none_or(f32::is_finite),
            "Mip bias must be a finite number"
        );
        ensure!(
            matches!(options.prepare_mode.as_str(), "full" | "balanced" | "fast"),
            "Choose a supported shader preparation mode"
        );
        ensure!(
            matches!(options.renderer.as_str(), COMPATIBILITY | NATIVE),
            "Choose the compatibility or the native renderer"
        );
        ensure!(
            matches!(options.subrender_workers, 0 | 5..=8),
            "Choose Auto to match your CPU or select 5 to 8 rendering threads."
        );
        for (label, value) in [
            ("Stream budget", options.stream_budget),
            ("Card budget", options.card_budget),
        ] {
            ensure!(
                value.is_none_or(|amount| (1..=(u64::MAX >> 20)).contains(&amount)),
                "{label} must be a positive number of MB"
            );
        }
        ensure!(
            options
                .dstorage_cache_gb
                .is_none_or(|amount| amount <= (u64::MAX >> 30)),
            "DirectStorage cache cap is too large"
        );
        ensure!(
            matches!(
                self.theme.preset.as_str(),
                "shiraz" | "ember" | "obsidian" | "paper" | "zinc" | "chalk"
            ),
            "Unknown theme"
        );
        for (key, value) in &self.theme.colors {
            let digits = value.strip_prefix('#').unwrap_or("");
            ensure!(
                THEME_TOKENS.contains(&key.as_str())
                    && digits.len() == 6
                    && digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
                "Invalid theme color {key}"
            );
        }
        Ok(())
    }
}

pub fn absolute(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "Choose an absolute path");
    // Keep the user-facing Windows path syntax for arguments and environment variables.
    Ok(path.to_owned())
}

fn is_in_source_tree(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.join(".larp-root").is_file())
}

pub fn writable_dir(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    let parent = path
        .ancestors()
        .find(|dir| dir.exists())
        .context("This drive does not exist")?;
    let resolved = parent.canonicalize()?;
    ensure!(resolved.is_dir(), "{} is a file", parent.display());
    ensure!(
        !is_in_source_tree(&resolved),
        "Choose a folder outside the LARP source tree"
    );
    Ok(path)
}

/// `%LOCALAPPDATA%\Shiraz\<name>`, the game's own folder (larp-core's
/// `ROOT`), if `LOCALAPPDATA` is set.
fn shiraz_dir(name: &str) -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(|local| PathBuf::from(local).join("Shiraz").join(name))
}

/// `<dir>/<name>` when `dir` is absolute and already holds that folder:
/// the `data` and `cache` folders of a packaged or portable install.
fn existing_subdir(dir: &Path, name: &str) -> Option<PathBuf> {
    let sub = dir.join(name);
    (sub.is_absolute() && sub.is_dir()).then_some(sub)
}

pub fn data_dir(path: &Path) -> Result<PathBuf> {
    let dir = writable_dir(path)?;
    writable_dir(&dir.join("7952987A"))?;
    Ok(dir)
}

/// A custom runner may have any name, including in the title directory.
/// Check both the saved name and the file it points at before launching (#1456).
pub fn validate_runner_target(path: &Path) -> Result<()> {
    let resolved = path.canonicalize().ok();
    check_runner_names(path, resolved.as_deref())
}

fn check_runner_names(path: &Path, resolved: Option<&Path>) -> Result<()> {
    const LAUNCHER: &str =
        "That is the launcher itself (vodka-launcher.exe). Select vodka.exe instead.";
    for candidate in std::iter::once(path).chain(resolved) {
        if let Some(name) = candidate.file_name() {
            ensure!(
                !name.eq_ignore_ascii_case(GAME_EXE),
                "Select the VODKA executable (vodka.exe)"
            );
            ensure!(
                !name.eq_ignore_ascii_case("vodka-launcher.exe")
                    && !name.eq_ignore_ascii_case("larp-launcher.exe"),
                LAUNCHER
            );
        }
    }
    if let Some(given) = resolved
        && let Ok(current) = env::current_exe().and_then(|p| p.canonicalize())
    {
        ensure!(given != current, LAUNCHER);
    }
    Ok(())
}

pub fn validate_path(key: &str, path: &Path) -> Result<()> {
    match key {
        "gameDir" => {
            ensure!(
                absolute(path)?.join(GAME_EXE).is_file(),
                "Select the folder containing {GAME_EXE}"
            );
        }
        "larpExe" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
                "Select the Shiraz executable (vodka.exe)"
            );
            validate_runner_target(path)?;
        }
        "dataDir" => {
            data_dir(path)?;
        }
        "cacheDir" => {
            writable_dir(path)?;
        }
        "modsDir" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a mods folder"
            );
        }
        "shaderReplace" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a shader replacement folder"
            );
        }
        "bindings" | "mfgUnlocker" => {
            let ext = if key == "bindings" { "ini" } else { "dll" };
            ensure!(
                path.as_os_str().is_empty()
                    || (absolute(path)?.is_file()
                        && path
                            .extension()
                            .is_some_and(|given| given.eq_ignore_ascii_case(ext))),
                "Select an existing .{ext} file"
            );
        }
        _ => anyhow::bail!("Unknown path field"),
    }
    Ok(())
}

pub fn migrate_core_exe(paths: &mut Paths, beside: Option<&Path>) -> bool {
    let is_legacy_name = paths
        .larp_exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("larp.exe"));
    if is_legacy_name
        && let Some(parent) = paths.larp_exe.parent()
    {
        let sibling = parent.join("vodka.exe");
        if sibling.is_file() {
            paths.larp_exe = sibling;
            return true;
        }
    }
    if (paths.larp_exe.as_os_str().is_empty() || !paths.larp_exe.is_file())
        && let Some(dir) = beside
    {
        let beside_vodka = dir.join("vodka.exe");
        if beside_vodka.is_file() {
            paths.larp_exe = beside_vodka;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runner_check_uses_both_selected_and_resolved_names() {
        let alias = Path::new("custom-runner.exe");
        let game = Path::new(GAME_EXE);
        let launcher = Path::new("VODKA-Launcher.exe");
        assert!(check_runner_names(alias, Some(game)).is_err());
        assert!(check_runner_names(game, Some(alias)).is_err());
        assert!(check_runner_names(alias, Some(launcher)).is_err());
        assert!(check_runner_names(launcher, None).is_err());
        assert!(check_runner_names(alias, Some(Path::new("vodka.exe"))).is_ok());
    }

    #[test]
    fn playstation_input_migrates_the_checkbox_and_round_trips_one_choice() {
        use PlayStationInput::{Auto, Native, Sdl};
        for (json, expected) in [
            (r#"{}"#, Auto),
            (r#"{"launch":{}}"#, Auto),
            (r#"{"launch":{"dsPreferNative":false}}"#, Auto),
            (r#"{"launch":{"dsPreferNative":true}}"#, Native),
            (r#"{"launch":{"dsPreferNative":true,"dsInput":"sdl"}}"#, Sdl),
            (r#"{"launch":{"dsInput":"auto","dsPreferNative":true}}"#, Auto),
        ] {
            let config: Config = serde_json::from_str(json).unwrap();
            assert_eq!(config.launch.ds_input, expected);
        }
        let mut config = Config::default();
        config.launch.ds_triggers = false;
        config.launch.ds_haptics = false;
        config.launch.ds_trigger_strength = "weak".into();
        config.launch.ds_lightbar = "amber".into();
        for (mode, value) in [(Native, "native"), (Sdl, "sdl"), (Auto, "auto")] {
            config.launch.ds_input = mode;
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            assert_eq!(saved["launch"]["dsInput"], value);
            assert!(saved["launch"].get("dsPreferNative").is_none());
            assert_eq!(serde_json::from_value::<Config>(saved).unwrap(), config);
        }
    }

    #[test]
    fn old_configs_keep_full_preparation_and_modes_round_trip() {
        let mut config: Config = serde_json::from_str(r#"{"launch": {"lazyPipelines": true}}"#).unwrap();
        assert_eq!(config.launch.prepare_mode, "full");
        for mode in ["fast", "balanced", "full"] {
            config.launch.prepare_mode = mode.into();
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            assert_eq!(saved["launch"]["prepareMode"], mode);
            let restored = serde_json::from_value::<Config>(saved).unwrap();
            assert_eq!(restored.launch.prepare_mode, mode);
            assert!(restored.launch.lazy_pipelines);
        }
        config.launch.prepare_mode = "unsupported".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn dlss_int8_defaults_to_off_and_validates_modes() {
        let mut config: Config =
            serde_json::from_str(r#"{"launch": {"dlssPreset": "K"}}"#).unwrap();
        assert_eq!(config.launch.dlss_int8, "off");
        for mode in [
            "off",
            "auto-precision",
            "auto-performance",
            "m-int8",
            "m-perf",
            "l-int8",
            "l-perf",
        ] {
            config.launch.dlss_int8 = mode.into();
            config.validate().unwrap();
        }
        config.launch.dlss_int8 = "unsupported".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose a supported DLSS INT8 mode"
        );
    }

    #[test]
    fn launcher_language_follows_windows_unless_explicitly_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher-config.json");
        for (json, expected) in [
            ("{}", "auto"),
            (r#"{"language":"en"}"#, "en"),
            (r#"{"language":"ar"}"#, "ar"),
            (r#"{"language":"unknown"}"#, "auto"),
        ] {
            fs::write(&path, json).unwrap();
            let config = Config::load(dir.path()).unwrap();
            assert_eq!(config.language, expected);
            assert_eq!(config.launch.game_language, "auto");
            config.validate().unwrap();
        }
    }

    #[test]
    fn loads_a_config_saved_with_a_utf8_bom() {
        // Windows PowerShell and older Notepad write UTF-8 with a byte order mark.
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            "\u{feff}{\"language\":\"de\",\"launch\":{\"console\":\"series-x\"}}",
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.launch.console, "series-x");
    }

    #[test]
    fn rain_fix_turns_on_once_for_older_configs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher-config.json");
        // A 1.9 config (defaults 2) with the rain fix off gets it on once.
        fs::write(&path, r#"{"shirazDefaults": 2, "launch": {"rainFix": false}}"#).unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert!(loaded.launch.rain_fix);
        assert_eq!(loaded.shiraz_defaults, SHIRAZ_DEFAULTS);
        // Turned off after that, it stays off.
        fs::write(&path, format!(r#"{{"shirazDefaults": {SHIRAZ_DEFAULTS}, "launch": {{"rainFix": false}}}}"#)).unwrap();
        assert!(!Config::load(dir.path()).unwrap().launch.rain_fix);
        assert!(LaunchOptions::default().rain_fix);
    }

    /// Shiraz 4.2: off for everybody once, the default that 1.5 to 4.1 gave included; on again is a player's own choice and stays.
    #[test]
    fn quick_start_goes_off_once_and_stays_where_it_is_put() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher-config.json");
        for defaults in 0..4 {
            fs::write(&path, format!(r#"{{"shirazDefaults": {defaults}, "launch": {{"quickStart": true}}}}"#)).unwrap();
            assert!(!Config::load(dir.path()).unwrap().launch.quick_start, "from {defaults}");
        }
        fs::write(&path, format!(r#"{{"shirazDefaults": {SHIRAZ_DEFAULTS}, "launch": {{"quickStart": true}}}}"#)).unwrap();
        assert!(Config::load(dir.path()).unwrap().launch.quick_start);
        assert!(!LaunchOptions::default().quick_start);
        fs::remove_file(&path).unwrap();
        assert!(!Config::load(dir.path()).unwrap().launch.quick_start, "a new install");
    }

    #[test]
    fn migrates_legacy_rt_off_to_hardware() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            r#"{"launch": {"rt": "off"}}"#,
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.launch.rt, "hardware");
    }

    #[test]
    fn migrates_legacy_larp_exe_to_vodka_exe() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("larp.exe");
        let vodka = dir.path().join("vodka.exe");
        fs::write(&legacy, b"old").unwrap();
        fs::write(&vodka, b"new").unwrap();
        let mut paths = Paths {
            larp_exe: legacy,
            ..Paths::default()
        };
        assert!(migrate_core_exe(&mut paths, None));
        assert_eq!(paths.larp_exe, vodka);
    }

    #[test]
    fn an_installed_launcher_shares_the_games_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Config::initial(dir.path()).paths;
        if std::env::var_os("LARP_CACHE_DIR").is_none() {
            if let Some(cache) = shiraz_dir("cache") {
                assert_eq!(paths.cache_dir, cache);
                assert!(cache.ends_with(Path::new("Shiraz").join("cache")));
            }
        }
    }

    #[test]
    fn config_round_trips_paths_launch_and_palette() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::initial(dir.path());
        config.launch.resolution = "2560x1440".into();
        config.launch.card_budget = Some(6144);
        config.theme.preset = "paper".into();
        config
            .theme
            .colors
            .insert("accent".into(), "#333333".into());
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        config
            .theme
            .colors
            .insert("accent".into(), "#xyzxyz".into());
        assert!(config.save(dir.path()).is_err());
        assert_eq!(
            Config::load(dir.path()).unwrap().theme.colors["accent"],
            "#333333"
        );
    }

    #[test]
    fn existing_subdir_finds_portable_folders_only_when_present() {
        let install = tempfile::tempdir().unwrap();
        fs::create_dir(install.path().join("cache")).unwrap();
        fs::write(install.path().join("data"), b"").unwrap();

        assert_eq!(
            existing_subdir(install.path(), "cache"),
            Some(install.path().join("cache"))
        );
        assert_eq!(
            existing_subdir(install.path(), "data"),
            None,
            "a file is not a folder"
        );
        assert_eq!(existing_subdir(install.path(), "missing"), None);
        assert_eq!(
            existing_subdir(Path::new(""), "src"),
            None,
            "an unset directory never resolves against the working directory"
        );
    }
}
