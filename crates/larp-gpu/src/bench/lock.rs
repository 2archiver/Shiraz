//! Shiraz Benchmark mode's lock (v3 gate rubric, "gate-relaxing toggles must be off in every
//! preset" and G6 "defaults match a declared preset").
//!
//! With Benchmark mode on, the game's environment is made one of two declared presets before
//! anything reads it ([`apply`], called first thing by `apps/larp`): every `LARP_`, `SHIRAZ_` and
//! `VODKA_` variable that is not on the list of harmless ones ([`KEPT`], [`KEPT_PREFIXES`]) is
//! taken out, whoever set it (the launcher, `setx`, a batch file), and the preset's own values
//! are put in. A list of what stays, not of what goes: a switch added later is taken out until
//! someone has looked at it. `settings.ini`, the F10 menu and the launch's memory budgets are
//! locked beside this (`larp_hle::settings`, `apps/larp` `run`).
//!
//! With Benchmark mode off nothing here does anything.

use std::sync::OnceLock;

/// Which console's preset the run is (`larp run --console`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    SeriesS,
    SeriesX,
}

/// A declared preset.
#[derive(Debug)]
pub struct Preset {
    /// As the receipt names it.
    pub name: &'static str,
    /// The output size, locked for the run.
    pub output: (u32, u32),
    /// The render size under the preset's upscaler; none where the title picks it by itself.
    pub render: Option<(u32, u32)>,
    /// The upscaler that must answer ([`crate::dlss::OWN`] or [`crate::dlss::FSR`]).
    pub upscaler: u32,
    /// For the receipt.
    pub about: &'static str,
    /// What the preset sets in the environment, beside [`COMMON`].
    env: &'static [(&'static str, &'static str)],
}

/// Series S: the title's 1920x1080 output, its FidelityFX path at two thirds (1280x720), as the
/// title picks on that console. The console's own FidelityFX program cannot run on a PC, so AMD's
/// FSR runtime answers that path at the same render size.
pub static SERIES_S: Preset = Preset {
    name: "Series S",
    output: (1920, 1080),
    render: Some((1280, 720)),
    upscaler: crate::dlss::FSR,
    about: "1920x1080 output, FSR from 1280x720 (AMD's PC runtime in place of the console's own FidelityFX program), \
            frame generation off",
    env: &[("LARP_RESOLUTION", "1920x1080"), ("LARP_UPSCALER", "fsr"), ("LARP_UPSCALER_SCALE", "0.6666667")],
};

/// Series X: the title's 3840x2160 output with its own temporal upscaler, as the title picks on
/// that console.
pub static SERIES_X: Preset = Preset {
    name: "Series X",
    output: (3840, 2160),
    render: None,
    upscaler: crate::dlss::OWN,
    about: "3840x2160 output, the game's own temporal upscaler and render size, frame generation off",
    env: &[("LARP_RESOLUTION", "3840x2160"), ("LARP_UPSCALER", "off")],
};

impl Profile {
    pub fn preset(self) -> &'static Preset {
        match self {
            Profile::SeriesS => &SERIES_S,
            Profile::SeriesX => &SERIES_X,
        }
    }
}

/// What both presets set: Shiraz's own changes to the picture and what else could move the
/// workload, at the title's own.
pub const COMMON: &[(&str, &str)] = &[
    ("LARP_RT", "hardware"),
    ("LARP_FRAME_GENERATION", "off"),
    ("LARP_SHARPENING", "off"),
    ("LARP_REFLEX", "off"),
    ("LARP_HDR", "off"),
    ("LARP_EXPOSURE", "off"),
    ("LARP_TEXTURE_DETAIL", "full"),
    ("SHIRAZ_BOUNCE_LIGHT", "off"),
    // The title's own sampler anisotropy, in place of Shiraz's floor of 16.
    ("LARP_ANISOTROPY", "title"),
    // No patch of the hair's tile shadows, no phone brightness, no rain changes.
    ("LARP_HAIR_TILE_SHADOWS", "off"),
    ("SHIRAZ_PHONE_SCREEN", "0"),
    ("SHIRAZ_RAIN_PAIR", "0"),
    ("LARP_NO_MODS", "1"),
    ("LARP_ULTRAWIDE", "0"),
    ("SHIRAZ_QUICK_START", "0"),
    ("SHIRAZ_WARM_FILES", "0"),
    ("SHIRAZ_SETTINGS_PAGES", "0"),
];

/// The variables that stay as they were set: where files are, what is logged, the pad, keyboard
/// and sound, the window's monitor and mode, which card, and how many of the PC's threads and how
/// much of its RAM the layer's own work takes. None changes what the card is asked to do or when
/// a present may go.
const KEPT: &[&str] = &[
    "SHIRAZ_BENCHMARK",
    "LARP_GAME_DIR",
    "LARP_CACHE_DIR",
    "LARP_DATA_DIR",
    "SHIRAZ_CACHE_DIR",
    "SHIRAZ_DATA_DIR",
    // Checked against the build's own set (`crate::shader_replace::digest`, G0).
    "LARP_SHADER_REPLACE",
    "LARP_FSR_PATH",
    "LARP_XESS_PATH",
    "LARP_DLSS_PATH",
    "LARP_SDL_PATH",
    "LARP_STREAMLINE_DIR",
    "LARP_CONTROLS",
    "LARP_PROMPTS",
    "LARP_MOUSE_RAW_THREAD",
    "LARP_HIDE_PAD_CURSOR",
    "LARP_OVERLAY_THEME",
    "LARP_PERF_OVERLAY",
    "LARP_PANEL_SCALE",
    "LARP_HIDE_PIPELINE_BANNER",
    "LARP_PIPELINE_BANNER",
    "LARP_OWNED",
    "LARP_GAME_LANGUAGE",
    "LARP_DISPLAY_MODE",
    "SHIRAZ_MONITOR",
    "LARP_ADAPTER",
    "SHIRAZ_DEFAULT_ADAPTER",
    // The clamp of values past what a half float target holds: it is in the shaders' cache key,
    // and the launcher always sets it.
    "LARP_CLAMP_HDR",
    "LARP_D3D12_DRED",
    "LARP_PIPELINE_WORKERS",
    "LARP_THIN_THREADS",
    "LARP_SUBRENDER_WORKERS",
    "SHIRAZ_CPU_THREADS",
    "SHIRAZ_DRIVER_COMPILES",
    "SHIRAZ_ADAPTIVE_WORKERS",
    "SHIRAZ_FINE_TIMER",
    "SHIRAZ_GHOST_WINDOW",
    "SHIRAZ_STOP_EVENT",
    "SHIRAZ_HEAT",
    "SHIRAZ_SAVE_LOG",
    "SHIRAZ_GPU_COUNTERS",
    "SHIRAZ_STORE_MIN_FREE_GB",
    "LARP_DSTORAGE_CACHE_GB",
    "LARP_ARENA_KEEP",
    "LARP_INFLATE_CACHE_MB",
    "LARP_DRIVER_CACHE_TRIM",
    "LARP_SHED_DXIL",
];

/// Families that stay: the log, pads and their vibration, keyboard and mouse, sound.
const KEPT_PREFIXES: &[&str] =
    &["LARP_LOG", "LARP_DS_", "LARP_DUALSENSE", "LARP_IMPULSE_", "LARP_HAPTICS_", "LARP_MNK", "LARP_AUDIO_", "LARP_XMA_"];

/// For preparing shaders without the game: which card the translator should take the PC to have.
/// They start nothing and draw nothing.
const KEPT_OFFLINE: &[&str] = &["LARP_WARP", "LARP_HOST_MAX_WAVE", "LARP_HOST_NVIDIA", "LARP_VIEW_LIMIT"];

/// Whether `name` is one of the layer's variables at all.
fn ours(name: &str) -> bool {
    ["LARP_", "SHIRAZ_", "VODKA_"].iter().any(|p| name.starts_with(p))
}

/// Whether the variable `name` (upper case) stays in Benchmark mode. `offline`: no game is run.
fn kept(name: &str, offline: bool) -> bool {
    !ours(name)
        || KEPT.contains(&name)
        || KEPT_PREFIXES.iter().any(|p| name.starts_with(p))
        || (offline && KEPT_OFFLINE.contains(&name))
}

/// What [`apply`] does to an environment.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The variables taken out, as they were spelt.
    pub(crate) remove: Vec<String>,
    pub(crate) set: Vec<(&'static str, &'static str)>,
}

/// The plan for an environment of the variables `names`. `profile`: the console of a run of the
/// title, none for work without one. Nothing at all with Benchmark mode off.
pub(crate) fn plan(benchmark: bool, names: impl IntoIterator<Item = String>, profile: Option<Profile>) -> Plan {
    if !benchmark {
        return Plan { remove: Vec::new(), set: Vec::new() };
    }
    let mut remove: Vec<String> =
        names.into_iter().filter(|n| !kept(&n.to_ascii_uppercase(), profile.is_none())).collect();
    remove.sort();
    let set = COMMON.iter().chain(profile.map_or(&[][..], |p| p.preset().env)).copied().collect();
    Plan { remove, set }
}

/// The preset of this run and how many variables it took out, once [`apply`] has run.
static LOCKED: OnceLock<(&'static Preset, usize)> = OnceLock::new();

/// The declared preset this run is locked to and the variables taken out for it; none with
/// Benchmark mode off, or where nothing locked it (the receipt then fails G6).
pub(crate) fn locked() -> Option<(&'static Preset, usize)> {
    LOCKED.get().copied()
}

/// Makes the environment the declared preset's. A line for the log, or none with Benchmark mode
/// off.
///
/// # Safety
/// Call before any other thread reads the environment (it sets variables).
pub unsafe fn apply(profile: Option<Profile>) -> Option<String> {
    if !super::on() {
        return None;
    }
    let names = std::env::vars_os().filter_map(|(k, _)| k.into_string().ok());
    let plan = plan(true, names, profile);
    // What differs from the preset: a variable the launcher set to the preset's own value is no
    // news, so only those with another value are named.
    let other: Vec<String> = plan
        .remove
        .iter()
        .filter_map(|n| {
            let was = std::env::var_os(n)?;
            let same = plan.set.iter().any(|(k, v)| k.eq_ignore_ascii_case(n) && was == *v);
            (!same).then(|| format!("{n}={}", was.to_string_lossy()))
        })
        .collect();
    // SAFETY: the caller's: nothing else reads the environment yet.
    unsafe {
        for name in &plan.remove {
            std::env::remove_var(name);
        }
        for (key, value) in &plan.set {
            std::env::set_var(key, value);
        }
    }
    if let Some(p) = profile {
        let _ = LOCKED.set((p.preset(), other.len()));
    }
    let what = profile.map_or("shader preparation, as a benchmark run will use it".to_owned(), |p| {
        let p = p.preset();
        format!("{} preset: {}", p.name, p.about)
    });
    Some(format!(
        "Shiraz benchmark: locked to the declared {what}. Settings.ini, F10, mods and memory budgets are not used; \
         taken out of the environment: {}",
        if other.is_empty() { "nothing".to_owned() } else { other.join(" ") }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    /// Benchmark mode off changes nothing, whatever is set.
    #[test]
    fn benchmark_lock_does_nothing_with_benchmark_mode_off() {
        for profile in [None, Some(Profile::SeriesS), Some(Profile::SeriesX)] {
            let p = plan(false, names(&["SHIRAZ_MAX_FPS", "LARP_SOFT_RT", "LARP_DRAW_SCALE", "PATH"]), profile);
            assert_eq!(p, Plan { remove: Vec::new(), set: Vec::new() });
        }
        assert!(locked().is_none());
    }

    /// Every switch known to loosen a gate goes, however it is spelt.
    #[test]
    fn benchmark_lock_takes_out_every_switch_that_loosens_a_gate() {
        let loosen = [
            // G1
            "LARP_SKIP_PIPELINES", "LARP_PIPELINE_WAIT_MS", "SHIRAZ_LATE_PIPELINE_WAIT_MS", "SHIRAZ_QUICK_START",
            "LARP_AMD_GLASS_PREPASS", "LARP_LAZY_PIPELINES", "LARP_PIPELINE_RECOVERY", "SHIRAZ_PHONE_SCREEN",
            // G2
            "LARP_SOFT_RT", "LARP_SOFT_RT_MISS", "SHIRAZ_FORCE_NO_RT", "SHIRAZ_NO_RT_DEFAULTS", "SHIRAZ_CONSOLE_BVH",
            "LARP_DROP_UNBUILT_RT", "LARP_RT", "LARP_RT_POSITIONS_MB", "LARP_RDNA1_AMBIENT", "LARP_GUARD_RT_DISPATCH",
            // G3
            "SHIRAZ_BENCH_SETTLE_MS", "LARP_ASYNC_COMPUTE", "LARP_ONE_QUEUE", "LARP_CARD_WAIT", "LARP_VSYNC",
            // G4
            "LARP_SHADER_LOOP_LIMIT",
            // G5
            "LARP_FRAME_GENERATION", "LARP_FRAME_GENERATOR", "LARP_XESS_FG", "LARP_MFG_UNLOCKER", "LARP_FG_MIN_FPS",
            // G6
            "SHIRAZ_MAX_FPS", "LARP_RESOLUTION", "LARP_UPSCALER", "LARP_UPSCALER_SCALE", "LARP_DRAW_SCALE",
            "LARP_CROWD_DENSITY", "LARP_TRAFFIC_DENSITY", "LARP_TEXTURE_DETAIL", "LARP_MIP_BIAS", "LARP_FRAME_RATE",
            "SHIRAZ_BOUNCE_LIGHT", "LARP_RAIN_FIX", "LARP_WEATHER_FIX", "LARP_MODS_DIR", "LARP_ULTRAWIDE",
            "SHIRAZ_RRB", "SHIRAZ_FAR_TEXTURES", "SHIRAZ_REFUSE_SMALL_TEXTURE_PAGES", "SHIRAZ_BUFFER_AHEAD",
            "SHIRAZ_LAZY_TWINS", "LARP_VIGNETTE", "LARP_DEPTH_OF_FIELD", "LARP_FIRST_PERSON",
        ];
        for name in loosen {
            for spelt in [name.to_owned(), name.to_ascii_lowercase()] {
                for profile in [None, Some(Profile::SeriesS), Some(Profile::SeriesX)] {
                    assert_eq!(plan(true, [spelt.clone()], profile).remove, [spelt.clone()], "{spelt} stays");
                }
            }
        }
        // One nobody has looked at goes too.
        assert_eq!(plan(true, names(&["SHIRAZ_ADDED_NEXT_YEAR"]), Some(Profile::SeriesS)).remove.len(), 1);
    }

    #[test]
    fn benchmark_lock_keeps_folders_pads_logs_and_other_programs_variables() {
        let stay = names(&[
            "PATH", "TEMP", "LARP_CACHE_DIR", "LARP_DATA_DIR", "LARP_LOG", "LARP_LOG_FILE", "LARP_MNK_BINDINGS",
            "LARP_DS_TRIGGERS", "LARP_IMPULSE_TRIGGERS", "LARP_FSR_PATH", "SHIRAZ_MONITOR", "SHIRAZ_BENCHMARK",
            "SHIRAZ_STOP_EVENT",
        ]);
        assert!(plan(true, stay, Some(Profile::SeriesX)).remove.is_empty());
        // Which card to take the PC to have only means something without the game.
        assert_eq!(plan(true, names(&["LARP_WARP"]), Some(Profile::SeriesS)).remove.len(), 1);
        assert!(plan(true, names(&["LARP_WARP"]), None).remove.is_empty());
    }

    /// Both presets declare an output, their upscaler and no generated frames, and set nothing
    /// twice.
    #[test]
    fn benchmark_presets_are_whole() {
        for profile in [Profile::SeriesS, Profile::SeriesX] {
            let set = plan(true, [], Some(profile)).set;
            let of = |key: &str| {
                let found: Vec<_> = set.iter().filter(|(k, _)| *k == key).map(|(_, v)| *v).collect();
                assert_eq!(found.len(), 1, "{key}");
                found[0]
            };
            let p = profile.preset();
            assert_eq!(of("LARP_RESOLUTION"), format!("{}x{}", p.output.0, p.output.1));
            assert_eq!(of("LARP_UPSCALER") == "off", p.upscaler == crate::dlss::OWN);
            assert_eq!(of("LARP_FRAME_GENERATION"), "off");
            assert_eq!(of("LARP_NO_MODS"), "1");
            assert!(set.iter().enumerate().all(|(i, (k, _))| set[i + 1..].iter().all(|(o, _)| o != k)));
        }
        // Shader preparation has no console, and no size either.
        assert_eq!(plan(true, [], None).set, COMMON);
    }
}
