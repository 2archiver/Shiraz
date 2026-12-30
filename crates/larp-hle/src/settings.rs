//! The layer's settings for the title (`larp_game::settings`): the
//! settings file beside the saves, the values it gives put into the
//! title's settings blocks at the title's own points, and the menu over
//! the game that changes them (F10, [`input`]).
//!
//! How a value reaches the title: at the entry of every
//! `frame_settings_mgr_apply` ([`applying`]), the block the title is about
//! to make current gets every value of ours, so the boot apply has them
//! before anything reads them. What this run puts in is fixed at the start
//! for an option that takes effect at the next start. An option that takes
//! effect while the title runs is changed the way the title's menu pages
//! change a setting: at the entry of the condition of the settings
//! manager's update ([`asking`]), which the title asks every frame, a copy
//! of the current block with the new value goes to the manager's set. The set keeps it as
//! pending, which the update then commits through the apply, or, for a
//! field of the title's restart list, as restart-pending with a frame
//! reset asked for, which the render thread commits at its next frame
//! boundary before it makes the renderer's resources again
//! (`larp_game::settings::When::Reset`).
//!
//! An option the title takes only at its start (the output size) is given
//! at the launch by its environment variable and is in neither the file nor
//! the menu (`larp_game::settings::Setting::at_launch`).

mod file;
mod menu;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use larp_game::hooks::SettingsManager;
use larp_game::settings::{BLOCK_SIZE, Kind, SETTINGS, ScreenEffect, Setting, Target, When, size, size_of};

pub(crate) use menu::{BACK_PADS, BackPads, PAD_BACK, SCRIPT_BACK, input_with_pad_ids};
pub use menu::{
    BACK, CONFIRM, DOWN, FIRST_PERSON, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, TOGGLE, UP, input,
    input_with_keys,
};

/// An option's value: one of its choices, or `None`, the title's own (the
/// layer's, for one of the layer's options).
type Pick = Option<usize>;

/// Why a frame generation change waits for the next start while XeSS is the
/// generator (Shiraz 2.9).
const XESS_FG_AT_START: &str = "XeSS frame generation is set up with the game's first swap chain, where XeSS is the generator at the start";

struct Opt {
    def: &'static Setting,
    /// The file's value.
    wanted: Pick,
    /// What this run puts into the title: the file's value at the start for
    /// an option that takes effect at the next start, the last one given to
    /// the title for one that takes effect at once.
    running: Pick,
    /// A change of an option that takes effect at once, waiting for the
    /// manager's next update.
    queued: Option<Pick>,
    /// The title's own value as its blocks carry it where ours is not in
    /// them (read at its first apply for every option).
    title: Option<f64>,
    /// The environment's value, when a variable fixes the option: its text
    /// and the number.
    env: Option<(String, f64)>,
    /// Benchmark mode keeps it at the run's declared preset ([`lock_for_benchmark`]).
    locked: bool,
}

impl Opt {
    /// The number this run writes, if any.
    fn written(&self) -> Option<f64> {
        self.env
            .as_ref()
            .map(|e| e.1)
            .or_else(|| self.running.map(|i| self.def.choices[i].value))
    }

    /// When a change takes effect in this run. One of the layer's own
    /// options does not go through the title's settings manager.
    #[allow(clippy::float_cmp)]
    fn when(&self, live: bool) -> When {
        match self.def.when {
            When::Now | When::Reset if !live && self.def.target.in_block() => {
                When::Start("no hook of the condition of the settings manager's update")
            }
            When::Reset if matches!(self.def.target, Target::Upscaler | Target::UpscalerScale) && !larp_gpu::dlss::live() => {
                When::Start("none of DLSS, FSR and XeSS is there, or no hook of the title's frame reset")
            }
            // Shiraz 2.9: XeSS frame generation is made with the title's
            // first swap chain; a 2.8 session turned it on in the menu during
            // play and nothing generated. Where Intel's swap chain presents
            // (XeSS the generator at the start), generation turns on and off
            // at once; the generator itself changes at the next start.
            When::Now
                if self.def.target == Target::FrameGeneration
                    && larp_gpu::dlssfg::xess_generator_asked()
                    && !larp_gpu::dlssfg::xess_frame_generation_live() =>
            {
                When::Start(XESS_FG_AT_START)
            }
            When::Now
                if self.def.target == Target::FrameGenerator
                    && (larp_gpu::dlssfg::xess_generator_asked()
                        || self.wanted.is_some_and(|i| self.def.choices[i].value == 3.0)) =>
            {
                When::Start(XESS_FG_AT_START)
            }
            w => w,
        }
    }

    fn text(&self, pick: Pick) -> String {
        match pick {
            None if self.def.target == Target::FirstPersonFov => "Game default".to_owned(),
            Some(i) if self.def.target == Target::FirstPersonFov => format!("{} deg", self.def.choices[i].text),
            Some(i) if matches!(self.def.target, Target::Upscaler) && self.def.choices[i].text == "off" => {
                "Game Default (TAAU)".to_owned()
            }
            Some(i) => self.def.choices[i].text.to_owned(),
            // HUD placement has no "default" of its own: nothing chosen yet
            // is its first-run choice, shown by that choice's name.
            None if self.def.target == Target::HudPlacement => larp_game::settings::PLACEMENT_DEFAULT_TEXT.to_owned(),
            None if let Some(ours) = self.def.target.layer_default() => format!("default ({ours})"),
            None => match self.title {
                Some(v) => format!("title ({})", self.number(v)),
                None => "title".to_owned(),
            },
        }
    }

    /// A number as its choice's text if one has it.
    fn number(&self, v: f64) -> String {
        if let Some(c) = self.def.choices.iter().find(|c| (c.value - v).abs() < 1e-4) {
            return c.text.to_owned();
        }
        if let Target::OutputSize { .. } = self.def.target {
            let (w, h) = size_of(v);
            return format!("{w}x{h}");
        }
        let t = format!("{v:.3}");
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

struct State {
    path: PathBuf,
    file: file::File,
    opts: Vec<Opt>,
    menu: menu::Menu,
    /// The title's settings manager as the hooks found it, and whether its
    /// update is hooked (changes at once).
    manager: Option<&'static SettingsManager>,
    live: bool,
    /// The last block seen by the apply hook, before any later F10 edits
    /// (VODKA 0.9.1 95f17e2f); `None` before the title's first apply.
    applied: Option<AppliedDraw>,
}

/// Shiraz: keys of the DLSS-only rows that `f70f4af` took out (the DLSS
/// sharpener, Ray Reconstruction, Reflex 2 Frame Warp); files written by
/// older builds still carry them.
/// Shiraz 2.7.1: also the F10 rain rows 2.6 took out (`rain_fix`,
/// `rain_strength`), which older settings files still hold.
const RETIRED: &[&str] = &["upscaler_sharpener", "ray_reconstruction", "frame_warp", "rain_fix", "rain_strength"];

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// A change waits for the manager's update: the one thing the update's
/// hook reads while none does.
static QUEUED: AtomicBool = AtomicBool::new(false);

// Whole degrees, with zero reserved for the game's own camera. The camera
// reads this on its hot path, including during an uncommitted F10 preview.
static FIRST_PERSON_FOV: AtomicU8 = AtomicU8::new(0);

/// Horizontal first-person FOV at 16:9, or None to leave the game in control.
pub fn first_person_fov() -> Option<f32> {
    let degrees = FIRST_PERSON_FOV.load(Ordering::Relaxed);
    (degrees != 0).then_some(f32::from(degrees))
}

// The menu writes only the choice. The weather thread owns all game memory changes.
static RAIN_FIX: AtomicU8 = AtomicU8::new(0);
static RAIN_HOOK: AtomicBool = AtomicBool::new(false);

/// None follows the launcher, so its environment value never locks F10.
pub fn rain_fix() -> Option<bool> {
    match RAIN_FIX.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

// Shiraz 2.5: the rain strength's f32 bits; 0 for default (100%, as 2.4).
static RAIN_STRENGTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// How many times the weather's own rain amount the rain fix sets falling rain to; None
/// for the default (as 2.4). Read on the weather thread at each update.
pub fn rain_strength() -> Option<f32> {
    let bits = RAIN_STRENGTH.load(Ordering::Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

/// Called once during startup, after the weather update hook is ready.
pub fn set_rain_hook_available() {
    RAIN_HOOK.store(true, Ordering::Relaxed);
}

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The choice of `s` whose text is `value` (any case) or whose number it
/// is; `Some(None)` for `default`, `None` if it is neither.
fn parse(s: &Setting, value: &str) -> Option<Pick> {
    if value.eq_ignore_ascii_case("default") {
        return Some(None);
    }
    // Shiraz 1.7.0 removed the neural frame generator: a saved `neural`
    // is read as optical flow.
    let value = if s.key == "frame_generator" && value.eq_ignore_ascii_case("neural") { "flow" } else { value };
    if let Some(i) = s
        .choices
        .iter()
        .position(|c| c.text.eq_ignore_ascii_case(value))
    {
        return Some(Some(i));
    }
    let n = value.parse::<f64>().ok()?;
    s.choices
        .iter()
        .position(|c| (c.value - n).abs() < 1e-4)
        .map(Some)
}

/// Shiraz 2.5: SHIRAZ_RAIN_STRENGTH takes a percentage (300 or 300%) or a factor (3), from
/// 100% to 500%; only one of the F10 row's own values is taken, as the row has no others.
fn parse_rain_strength_env(text: &str) -> Option<f64> {
    let t = text.trim();
    let (number, percent) = match t.strip_suffix('%') {
        Some(n) => (n.trim(), true),
        None => (t, false),
    };
    let n = number.parse::<f64>().ok()?;
    let v = if percent || n > 5.0 { n / 100.0 } else { n };
    [1.0, 1.5, 2.0, 3.0, 5.0].into_iter().find(|c| (c - v).abs() < 1e-6)
}

/// LARP_PANEL_SCALE accepts either a percentage (120 or 120%) or the
/// equivalent factor (1.2). A bare percentage is unique to this setting.
fn parse_panel_scale_env(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Ok(percent) = text.parse::<f64>()
        && (75.0..=200.0).contains(&percent)
    {
        return Some(percent / 100.0);
    }
    parse_scale_env(text, 0.75, 2.0)
}

fn parse_scale_env(text: &str, min: f64, max: f64) -> Option<f64> {
    let t = text.trim();
    let v = if let Some(pct) = t.strip_suffix('%') {
        pct.trim().parse::<f64>().ok()? / 100.0
    } else {
        t.parse::<f64>().ok()?
    };
    (v.is_finite() && (min..=max).contains(&v)).then_some(v)
}

/// The environment's value for `s`, if a variable fixes it.
fn env(s: &Setting) -> Option<(String, f64)> {
    let var = s.env?;
    let text = std::env::var(var).ok()?;
    let value = match s.target {
        Target::UpscalerScale => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| (0.33..=1.0).contains(v)),
        Target::Field { .. } => text
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|r| (1..=1000).contains(r))
            .map(f64::from),
        // One of the option's own values, by its text, or its number; off
        // also leaves the title's upscaler unhooked
        // (`larp_gpu::dlss::wanted`).
        Target::Upscaler | Target::FrameGenerator => match text.trim() {
            "0" if s.target == Target::Upscaler => Some(0.0),
            // 1 was DLSS, which Shiraz no longer has: the default.
            "2" => Some(2.0),
            "3" if s.target == Target::Upscaler => Some(3.0),
            "4" if s.target == Target::FrameGenerator => Some(4.0),
            "5" if s.target == Target::FrameGenerator => Some(5.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // A strength from 0 to 1, or off.
        Target::Sharpening => match text.trim() {
            t if t.eq_ignore_ascii_case("off") => Some(0.0),
            t => t.parse::<f64>().ok().filter(|v| (0.0..=1.0).contains(v)),
        },
        // A strength from 0 to 1.5 by its number or its name, or off.
        Target::BounceLight => match text.trim() {
            t if t.eq_ignore_ascii_case("off") => Some(0.0),
            t => t
                .parse::<f64>()
                .ok()
                .filter(|v| (0.0..=1.5).contains(v))
                .or_else(|| s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value)),
        },
        // An offset from -2 to 2 EV (a leading + taken), or off.
        Target::Exposure => match text.trim() {
            t if t.eq_ignore_ascii_case("off") => Some(0.0),
            t => t.trim_start_matches('+').parse::<f64>().ok().filter(|v| (-2.0..=2.0).contains(v)),
        },
        // DLSS sharpening filter: rcas (0) or cas (1).
        Target::Sharpener => match text.trim().to_ascii_lowercase().as_str() {
            "0" | "rcas" => Some(0.0),
            "1" | "cas" => Some(1.0),
            _ => None,
        },
        // One of the option's own values, by its text.
        Target::Reflex => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map(|c| c.value),
        // `frame_warp` is intentionally settings-only (`env: None`).
        Target::FrameWarp => None,
        // Degrees, using the exact same parse + clamp policy as `larp_gpu::framewarp`.
        Target::FrameWarpReach => larp_gpu::framewarp::parse_reach_env(&text).map(f64::from),
        // The same, or the variable's numbers: 0 none, 1 or 2 one picture
        // to each frame, 3 two, 4 three.
        Target::FrameGeneration => match text.trim() {
            "0" => Some(0.0),
            "1" | "2" => Some(1.0),
            "3" => Some(2.0),
            "4" => Some(3.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // One of the title's sizes, by its text (`2560x1440`).
        Target::OutputSize { .. } => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map(|c| c.value),
        // The levels down, 0 to 2 (0 or 1 for a switch), or one of the
        // option's own values.
        Target::TextureDetail | Target::FirstPerson => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            "2" if s.target == Target::TextureDetail => Some(2.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        Target::RayReconstruction | Target::ScreenEffect(_) | Target::Hdr => {
            match text.trim().to_ascii_lowercase().as_str() {
                "0" | "off" | "false" | "no" => Some(0.0),
                "1" | "on" | "true" | "yes" => Some(1.0),
                _ => None,
            }
        }
        Target::DisplayMode => match text.trim().to_ascii_lowercase().as_str() {
            "windowed" | "window" | "0" => Some(0.0),
            "borderless" | "borderless-fullscreen" | "borderless_fullscreen" | "fullscreen" | "exclusive" | "1" => {
                Some(1.0)
            }
            _ => None,
        },
        Target::FirstPersonFov | Target::RainFix | Target::HudPlacement => None,
        // `300`, `300%` or `3`, from 100% to 500%.
        Target::RainStrength => parse_rain_strength_env(&text),
        Target::DrawScale => parse_scale_env(&text, 0.20, 1.50),
        Target::CrowdDensity | Target::TrafficDensity => parse_scale_env(&text, 0.0, 1.50),
        Target::PanelScale => parse_panel_scale_env(&text),
    };
    match value {
        Some(v) => Some((text.trim().to_owned(), v)),
        None => {
            tracing::warn!("settings: {var}={text} is not a value this option takes, not used");
            None
        }
    }
}

/// Gives the layer the value of one of its own options that takes effect
/// while the title runs (`None`: its default); nothing for the others.
fn ours(target: Target, value: Option<f64>) {
    use larp_gpu::reflex::{self, Mode};
    match target {
        Target::Reflex => reflex::set(match value {
            Some(0.0) => Mode::Off,
            Some(2.0) => Mode::Boost,
            _ => Mode::On,
        }),
        Target::FrameWarp => larp_gpu::framewarp::set_mode(larp_gpu::framewarp::Mode::from_u8(
            value.unwrap_or(0.0) as u8,
        )),
        Target::FrameWarpReach => larp_gpu::framewarp::set_reach(value.map(|v| v as f32)),
        Target::FrameGeneration => {
            larp_gpu::dlssfg::ask(value.unwrap_or(0.0) as u32);
        }
        Target::Upscaler => larp_gpu::dlss::ask_upscaler(value.map(|v| v as u32)),
        Target::UpscalerScale => larp_gpu::dlss::ask_scale(value),
        Target::Sharpening => larp_gpu::sharpen::ask(value.unwrap_or(0.2)),
        Target::Exposure => larp_gpu::exposure::ask(value.unwrap_or(0.0)),
        Target::BounceLight => larp_gpu::ask_bounce(value.unwrap_or(0.0)),
        Target::Sharpener => larp_gpu::sharpen::ask_mode(value.unwrap_or(0.0) as u32),
        Target::RayReconstruction => larp_gpu::rr::ask(value.map(|v| v != 0.0)),
        Target::FrameGenerator => larp_gpu::dlssfg::ask_generator(value.map(|v| v as u32)),
        Target::TextureDetail => larp_gpu::cardmem::ask_texture_drop(value.unwrap_or(0.0) as u32),
        Target::FirstPerson => crate::firstperson::set(value == Some(1.0)),
        Target::FirstPersonFov => FIRST_PERSON_FOV.store(value.unwrap_or(0.0) as u8, Ordering::Relaxed),
        // Read once, at the first translation; the aim vignette by `apps/larp` through
        // [`screen_effect_kept`].
        Target::ScreenEffect(effect) => {
            let kept = value.is_none_or(|v| v >= 0.5);
            match effect {
                ScreenEffect::DepthOfField => larp_gpu::shader_cache::ask_depth_of_field(kept),
                ScreenEffect::Vignette => larp_gpu::shader_cache::ask_vignette(kept),
                ScreenEffect::DarkEdges => larp_gpu::shader_cache::ask_dark_edges(kept),
                ScreenEffect::HeatHaze => larp_gpu::shader_cache::ask_heat_haze(kept),
                ScreenEffect::AimVignette => {}
            }
        }
        // Borderless fullscreen by default unless windowed is chosen.
        Target::DisplayMode => larp_gpu::ask_display_mode(value.is_none_or(|v| v >= 0.5)),
        Target::Hdr => larp_gpu::hdr::ask_hdr(value.is_some_and(|v| v >= 0.5)),
        Target::CrowdDensity => crate::population::set_crowd(value.map(|v| v as f32)),
        Target::TrafficDensity => crate::population::set_traffic(value.map(|v| v as f32)),
        Target::RainFix => RAIN_FIX.store(value.map_or(0, |v| if v == 0.0 { 1 } else { 2 }), Ordering::Relaxed),
        Target::RainStrength => RAIN_STRENGTH.store(
            value.filter(|v| v.is_finite() && *v > 1.0).map_or(0, |v| (v as f32).to_bits()),
            Ordering::Relaxed,
        ),
        Target::PanelScale => larp_gpu::overlay::ask_panel_scale((value.unwrap_or(1.0) * 100.0).round() as u32),
        Target::HudPlacement => {
            larp_gpu::hud_layout::ask_placement(value.unwrap_or(larp_game::settings::PLACEMENT_DEFAULT))
        }
        Target::Field { .. } | Target::OutputSize { .. } | Target::DrawScale => {}
    }
}

/// How one of the layer's own options stands, where it can say: a line
/// for the menu, empty with nothing to say.
fn ours_status(target: Target) -> String {
    match target {
        Target::RainFix if !RAIN_HOOK.load(Ordering::Relaxed) => {
            "Rain Fix unavailable. Requires the weather hook for build 1.0.2.1.".into()
        }
        Target::RainFix | Target::RainStrength => String::new(),
        Target::Reflex => larp_gpu::reflex::status(),
        Target::FrameWarp | Target::FrameWarpReach => larp_gpu::framewarp::status(),
        Target::FrameGeneration => larp_gpu::dlssfg::status(),
        Target::Upscaler | Target::UpscalerScale => larp_gpu::dlss::status(),
        Target::Sharpening | Target::Sharpener => larp_gpu::sharpen::status(),
        Target::Exposure => larp_gpu::exposure::status(),
        Target::BounceLight => larp_gpu::bounce_status(),
        Target::RayReconstruction => larp_gpu::rr::status(),
        Target::FrameGenerator => larp_gpu::dlssfg::status(),
        Target::TextureDetail => larp_gpu::cardmem::texture_drop_status(),
        Target::DisplayMode => larp_gpu::display_mode_status(),
        Target::Hdr => larp_gpu::hdr::status(),
        Target::CrowdDensity => crate::population::crowd_status(),
        Target::TrafficDensity => crate::population::traffic_status(),
        Target::FirstPerson
        | Target::FirstPersonFov
        | Target::ScreenEffect(_)
        | Target::DrawScale
        | Target::PanelScale
        | Target::HudPlacement
        | Target::Field { .. }
        | Target::OutputSize { .. } => String::new(),
    }
}

fn read_settings(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.contains('\0') => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "settings.ini contains NUL bytes (expected UTF-8)",
        )),
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Flush a private sibling file, then check that the source has not changed
/// while writing. Never truncate a different writer's pending .ini.new file.
fn save(path: &Path, previous: Option<&str>, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let new = path.with_extension(format!("ini.{}.{id}.new", std::process::id()));
    let mut file = std::fs::File::create_new(&new)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if read_settings(path)?.as_deref() != previous {
            return Err(std::io::Error::other("settings.ini changed while saving"));
        }
        std::fs::rename(&new, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(new);
    }
    result
}

/// A launcher edit or a temporary sharing violation at startup can make the
/// in-memory file stale. Apply only the F10 choice to the latest readable text.
fn save_choice(
    path: &Path,
    file: &mut file::File,
    def: &Setting,
    value: &str,
) -> std::io::Result<()> {
    let previous = read_settings(path)?;
    let mut pending = match &previous {
        Some(text) => file::File::parse(text),
        None => file::File::parse(&file.text()),
    };
    pending.set(def.key, value, def.page);
    save(path, previous.as_deref(), &pending.text())?;
    *file = pending;
    Ok(())
}

/// Offline translation needs the same screen effects as gameplay before
/// the first cache lookup. Do not create settings, initialize the F10 menu,
/// or apply unrelated options when preparing shaders.
pub fn prepare_screen_effects(path: &Path) {
    let text = read_settings(path).unwrap_or_else(|e| {
        tracing::warn!(error = ?e.kind(), "settings: could not read the screen effects for shader preparation, using defaults");
        None
    });
    let file = file::File::parse(text.as_deref().unwrap_or_default());
    for o in options(path, &file) {
        if matches!(o.def.target, Target::ScreenEffect(_)) {
            ours(o.def.target, o.written());
        }
    }
}

/// Reads the settings file at `path`, writing it with its defaults first
/// if there is none, and says in the log what it changes. Call before the
/// title runs.
pub fn load(path: PathBuf) {
    let text = match read_settings(&path) {
        Ok(Some(text)) => text,
        Ok(None) => {
            let text = file::default_text();
            match save(&path, None, &text) {
                Ok(()) => println!(
                    "settings       {} written with its defaults",
                    path.display()
                ),
                Err(e) => tracing::warn!(
                    "settings: {} not written ({e}), the defaults are used",
                    path.display()
                ),
            }
            text
        }
        Err(e) => {
            tracing::warn!(
                "settings: {} not read ({e}), the defaults are used",
                path.display()
            );
            String::new()
        }
    };
    let file = file::File::parse(&text);
    let opts = options(&path, &file);
    for o in &opts {
        ours(o.def.target, o.written());
        if o.def.key == "frame_rate" {
            larp_gpu::frame::configure_fps(o.written().map(|v| v.round() as u32));
        }
    }
    install(path, file, opts);
}

/// The last valid file choice wins, with environment overrides taking
/// precedence through `Opt::written` on both startup paths.
fn options(path: &Path, file: &file::File) -> Vec<Opt> {
    let mut opts: Vec<Opt> = SETTINGS
        .iter()
        .map(|def| Opt {
            def,
            wanted: None,
            running: None,
            queued: None,
            title: None,
            env: env(def),
            locked: false,
        })
        .collect();
    for line in file.strays() {
        tracing::warn!(
            "settings: {} line {line}: not a `key = value` line, ignored",
            path.display()
        );
    }
    for e in file.entries() {
        let Some(o) = opts.iter_mut().find(|o| o.def.key == e.key) else {
            // Shiraz: rows older builds wrote (DLSS's, the F10 rain rows);
            // nothing reads them, so they are no reason for a warning.
            if RETIRED.contains(&e.key) {
                tracing::debug!(
                    "settings: {} line {}: `{}` is a row of an older build, ignored",
                    path.display(),
                    e.line,
                    e.key
                );
                continue;
            }
            tracing::warn!(
                "settings: {} line {}: unknown key `{}`, ignored",
                path.display(),
                e.line,
                e.key
            );
            continue;
        };
        if o.def.at_launch() {
            // Not read from the file; `default` there asks for nothing.
            if !e.value.eq_ignore_ascii_case("default") {
                tracing::warn!(
                    "settings: {} line {}: {} is given at the launch ({}), not in this file; ignored",
                    path.display(),
                    e.line,
                    e.key,
                    o.def.env.unwrap_or_default()
                );
            }
            continue;
        }
        match parse(o.def, e.value) {
            Some(pick) => o.wanted = pick,
            None => tracing::warn!(
                "settings: {} line {}: `{}` is not a value of {} ({}), ignored",
                path.display(),
                e.line,
                e.value,
                e.key,
                file::values(o.def)
            ),
        }
    }
    for o in &mut opts {
        o.running = o.wanted;
    }
    let benchmark = larp_gpu::bench::on();
    max_fps(&mut opts, max_fps_on() && !benchmark);
    lock_for_benchmark(&mut opts, benchmark);
    opts
}

/// The options Benchmark mode leaves to the player: where the window is and how large the
/// layer's own panel is. Nothing of the title's picture or work hangs on them.
const BENCHMARK_FREE: &[&str] = &["display_mode", "panel_scale"];

/// The text shown for an option Benchmark mode keeps at its preset.
pub(super) const BENCHMARK_TEXT: &str = "Benchmark mode";

/// Shiraz Benchmark mode (v3 gates, G6): the file's values are not used and the menu does not
/// change them, but for [`BENCHMARK_FREE`]: every other option is the run's declared preset's
/// (`larp_gpu::bench::lock` put those in the environment) or the title's own. The file itself
/// stays as it is, for the next run in normal play. Off, it changes nothing.
fn lock_for_benchmark(opts: &mut [Opt], on: bool) {
    if !on {
        return;
    }
    let mut left = Vec::new();
    for o in opts.iter_mut().filter(|o| !BENCHMARK_FREE.contains(&o.def.key)) {
        if o.wanted.is_some() {
            left.push(o.def.key);
        }
        (o.wanted, o.running, o.locked) = (None, None, true);
    }
    if !left.is_empty() {
        println!("settings       Benchmark mode: {} of the file not used: {}", left.len(), left.join(", "));
    }
}

/// Shiraz 3.0's Max FPS (`SHIRAZ_MAX_FPS=1`, the launcher's "Max FPS", off by default): the
/// game's own lower settings for what costs the most on a small card, in place of the file's
/// values while it is on, as a variable would fix them (a variable the player set still wins).
/// It changes the picture (shorter object and grass distance, fewer people and cars, a lower
/// render size, plainer shadows and fog), so it is the player's choice; nothing here touches the
/// lighting settings, the focus fix or the phone. Each value is one of the option's own.
const MAX_FPS: &[(&str, &str)] = &[
    ("draw_scale", "20%"),
    ("crowd_density", "10%"),
    ("traffic_density", "10%"),
    ("upscaler_mode", "ultra performance"),
    ("directional_shadow_quality", "low"),
    ("local_shadow_quality", "low"),
    ("shadow_soft_shadows", "low"),
    ("shadow_grass_shadows", "low"),
    ("shadow_long_shadows", "off"),
    ("shadow_particle_shadows", "off"),
    ("volumetrics_quality", "low"),
    ("volumetrics_lighting_quality", "low"),
    ("volumetrics_raymarch_resolution_unclamped", "off"),
    ("particle_quality", "low"),
    ("decal_quality", "low"),
    ("pom_quality", "low"),
    ("tree_quality", "low"),
    ("vehicle_hd_count", "1"),
];

/// The text shown where Max FPS fixes an option.
pub(super) const MAX_FPS_TEXT: &str = "Max FPS";

fn max_fps_on() -> bool {
    std::env::var("SHIRAZ_MAX_FPS").is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
}

fn max_fps(opts: &mut [Opt], on: bool) {
    if !on {
        return;
    }
    let mut put = Vec::new();
    for (key, text) in MAX_FPS {
        let Some(o) = opts.iter_mut().find(|o| o.def.key == *key) else { continue };
        if o.env.is_some() {
            continue;
        }
        let Some(choice) = o.def.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text)) else { continue };
        o.env = Some((MAX_FPS_TEXT.to_owned(), choice.value));
        put.push(format!("{key} {text}"));
    }
    println!(
        "settings       Max FPS (SHIRAZ_MAX_FPS, the launcher): the game's lower settings in place of the file's: {}",
        put.join(", ")
    );
}

fn install(path: PathBuf, file: file::File, opts: Vec<Opt>) {
    let set: Vec<String> = opts
        .iter()
        .filter(|o| o.wanted.is_some())
        .map(|o| format!("{}={}", o.def.key, o.text(o.wanted)))
        .collect();
    let fixed: Vec<String> = opts
        .iter()
        .filter_map(|o| {
            o.env
                .as_ref()
                .map(|(t, v)| {
                    if t == MAX_FPS_TEXT {
                        format!("{}={} (Max FPS)", o.def.key, o.number(*v))
                    } else {
                        format!("{}={t} ({})", o.def.key, o.def.env.unwrap_or_default())
                    }
                })
        })
        .collect();
    println!(
        "settings       {}: {}{}",
        path.display(),
        if set.is_empty() {
            "every option at default (the title's own values)".to_owned()
        } else {
            format!(
                "{} of {} options set: {}",
                set.len(),
                opts.iter().filter(|o| !o.def.at_launch()).count(),
                set.join(", ")
            )
        },
        if fixed.is_empty() {
            String::new()
        } else {
            format!("; fixed by the environment: {}", fixed.join(", "))
        }
    );
    for o in opts.iter().filter(|o| matches!(o.def.target, Target::OutputSize { .. })) {
        let given = match &o.env {
            Some((_, v)) => format!("{} from {}", o.number(*v), o.def.env.unwrap_or_default()),
            None => "the title's own, its saved setting".to_owned(),
        };
        println!("resolution     the title's output size this run: {given}");
    }
    *state() = Some(State {
        path,
        file,
        opts,
        menu: menu::Menu::default(),
        manager: None,
        live: false,
        applied: None,
    });
}

/// The output size this run asks for (the environment's); `None` where the
/// title keeps its own saved one. Known from [`load`] on.
pub fn output_size() -> Option<(u32, u32)> {
    let guard = state();
    let s = guard.as_ref()?;
    let o = s.opts.iter().find(|o| matches!(o.def.target, Target::OutputSize { .. }))?;
    o.env.as_ref().map(|(_, v)| size_of(*v))
}

/// Whether this run keeps one of the title's screen effects (the variable's value, else the
/// file's at the start; kept at default and before the settings are loaded): for
/// `apps/larp`'s patch before the title runs.
pub fn screen_effect_kept(effect: ScreenEffect) -> bool {
    let guard = state();
    let Some(s) = guard.as_ref() else { return true };
    s.opts
        .iter()
        .find(|o| o.def.target == Target::ScreenEffect(effect))
        .and_then(Opt::written)
        .is_none_or(|v| v >= 0.5)
}

/// The title's settings manager is hooked: its apply always, its update's
/// condition if `live` (else every change waits for the next start).
pub fn hooked(manager: &'static SettingsManager, live: bool) {
    if let Some(s) = state().as_mut() {
        s.manager = Some(manager);
        s.live = live;
    }
    #[cfg(feature = "diagnostics")]
    if live {
        let _ = count::TABLE.set(manager);
        larp_gpu::on_report(count::report);
    }
}

/// Diagnostics: what the hooks of the manager's update and of its condition
/// saw since the last report, so a run's log says whether a change made in
/// the menu was given, held by a flag of the manager ([`asking`] gives
/// nothing while either is set), and committed by an update.
#[cfg(feature = "diagnostics")]
mod count {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use larp_game::hooks::SettingsManager;

    /// The manager's offsets, read at every entry without the state's lock.
    pub(super) static TABLE: OnceLock<&'static SettingsManager> = OnceLock::new();
    /// Updates entered, and times the update's condition was asked.
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static ASKED: AtomicU64 = AtomicU64::new(0);
    /// Of them, with the pending flag set and with the restart flag set at
    /// entry, whether or not a change of ours waited.
    static PENDING: AtomicU64 = AtomicU64::new(0);
    static RESTART: AtomicU64 = AtomicU64::new(0);
    /// Of them, with a change of ours waiting, and of those held by a flag.
    static WAITING: AtomicU64 = AtomicU64::new(0);
    static HELD: AtomicU64 = AtomicU64::new(0);
    /// Sets of ours given, and of those the title took as no change.
    static GIVEN: AtomicU64 = AtomicU64::new(0);
    static UNCHANGED: AtomicU64 = AtomicU64::new(0);

    /// At the update's entry.
    ///
    /// # Safety
    /// As [`super::updating`].
    pub(super) unsafe fn entered(manager: usize) {
        CALLS.fetch_add(1, Relaxed);
        let Some(m) = TABLE.get() else { return };
        // SAFETY: the manager's flag bytes (the caller; offsets of the table).
        let (pending, restart) = unsafe {
            (
                ((manager + m.pending_flag_at) as *const u8).read() != 0,
                ((manager + m.restart_flag_at) as *const u8).read() != 0,
            )
        };
        PENDING.fetch_add(u64::from(pending), Relaxed);
        RESTART.fetch_add(u64::from(restart), Relaxed);
    }

    pub(super) fn asked() {
        ASKED.fetch_add(1, Relaxed);
    }

    pub(super) fn waiting() {
        WAITING.fetch_add(1, Relaxed);
    }

    pub(super) fn held() {
        HELD.fetch_add(1, Relaxed);
    }

    pub(super) fn given(changed: bool) {
        GIVEN.fetch_add(1, Relaxed);
        UNCHANGED.fetch_add(u64::from(!changed), Relaxed);
    }

    /// The report's line: when the update ran or a change of ours waits.
    pub(super) fn report() {
        let take = |c: &AtomicU64| c.swap(0, Relaxed);
        let (calls, asked) = (take(&CALLS), take(&ASKED));
        let (pending, restart) = (take(&PENDING), take(&RESTART));
        let (waiting, held) = (take(&WAITING), take(&HELD));
        let (given, unchanged) = (take(&GIVEN), take(&UNCHANGED));
        let queued = super::QUEUED.load(Relaxed);
        if calls == 0 && given == 0 && !queued {
            return;
        }
        tracing::debug!(
            "settings manager's update since the last report: {calls} calls, at entry the pending flag set in \
             {pending} and the restart flag in {restart}; its condition asked {asked} times, {waiting} with a \
             change of ours waiting, {held} of them held by a flag; {given} sets given ({unchanged} taken as no \
             change); a change of ours waiting now: {}",
            if queued { "yes" } else { "no" }
        );
    }
}

/// Reads a field of a settings block.
///
/// # Safety
/// `block` must be a settings block of [`BLOCK_SIZE`] bytes.
unsafe fn read(block: *const u8, at: usize, kind: Kind) -> f64 {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => f64::from(p.read()),
            Kind::U32 => f64::from(p.cast::<u32>().read_unaligned()),
            Kind::I32 => f64::from(p.cast::<i32>().read_unaligned()),
            Kind::F32 => f64::from(p.cast::<f32>().read_unaligned()),
        }
    }
}

/// Writes a field of a settings block.
///
/// # Safety
/// As [`read`], and the block writable.
unsafe fn write(block: *mut u8, at: usize, kind: Kind, v: f64) {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => p.write(u8::from(v != 0.0)),
            Kind::U32 => p.cast::<u32>().write_unaligned(v as u32),
            Kind::I32 => p.cast::<i32>().write_unaligned(v as i32),
            Kind::F32 => p.cast::<f32>().write_unaligned(v as f32),
        }
    }
}

/// The value an option has in a settings block; `None` for one of the
/// layer's own options.
///
/// # Safety
/// As [`read`].
unsafe fn get(block: *const u8, target: Target) -> Option<f64> {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => Some(read(block, at, kind)),
            Target::OutputSize { width_at, height_at } => Some(size(
                read(block, width_at, Kind::U32) as u32,
                read(block, height_at, Kind::U32) as u32,
            )),
            Target::UpscalerScale
            | Target::Reflex
            | Target::FrameWarp
            | Target::FrameWarpReach
            | Target::Upscaler
            | Target::Sharpening
            | Target::Exposure
            | Target::BounceLight
            | Target::Sharpener
            | Target::RayReconstruction
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::FirstPerson
            | Target::FirstPersonFov
            | Target::ScreenEffect(_)
            | Target::DisplayMode
            | Target::Hdr
            | Target::DrawScale
            | Target::CrowdDensity
            | Target::TrafficDensity
            | Target::PanelScale
            | Target::RainFix
            | Target::RainStrength
            | Target::HudPlacement => None,
        }
    }
}

/// Puts an option's value into a settings block; nothing for one of the
/// layer's own options.
///
/// # Safety
/// As [`write`].
unsafe fn put(block: *mut u8, target: Target, v: f64) {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => write(block, at, kind, v),
            Target::OutputSize { width_at, height_at } => {
                let (w, h) = size_of(v);
                write(block, width_at, Kind::U32, f64::from(w));
                write(block, height_at, Kind::U32, f64::from(h));
            }
            Target::UpscalerScale
            | Target::Reflex
            | Target::FrameWarp
            | Target::FrameWarpReach
            | Target::Upscaler
            | Target::Sharpening
            | Target::Exposure
            | Target::BounceLight
            | Target::Sharpener
            | Target::RayReconstruction
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::FirstPerson
            | Target::FirstPersonFov
            | Target::ScreenEffect(_)
            | Target::DisplayMode
            | Target::Hdr
            | Target::DrawScale
            | Target::CrowdDensity
            | Target::TrafficDensity
            | Target::PanelScale
            | Target::RainFix
            | Target::RainStrength
            | Target::HudPlacement => {}
        }
    }
}

// VODKA 0.9.1 95f17e2f (skuzadev, GPL-3.0; gtahub issue #26 by Lucaslenny22, world scale by
// ToLIManl/VIctory-Hydra, earlier diagnosis by Proudnoob4): the settings manager and the world
// have separate copies of object distance. Record the final f32s, including per-field overrides
// and floors.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AppliedDraw {
    lod_scale: f32,
    grass_lod: f32,
    small_cull_threshold: f32,
}

impl AppliedDraw {
    /// # Safety
    /// A readable settings block of BLOCK_SIZE bytes.
    unsafe fn read(block: *const u8) -> Self {
        let field = |key: &str| {
            let def = SETTINGS.iter().find(|s| s.key == key).expect("draw field");
            // SAFETY: the caller's block and a field from the settings table.
            unsafe { get(block, def.target).expect("draw field in block") as f32 }
        };
        Self {
            lod_scale: field("lod_scale"),
            grass_lod: field("grass_lod"),
            small_cull_threshold: field("small_cull_threshold"),
        }
    }

    #[allow(clippy::float_cmp)]
    fn restore(self, opts: &[Opt], world: &mut f32) {
        // Releasing an override can leave the block byte-identical. Check
        // ownership now, even when that edit never triggered another apply.
        let owned = opts.iter().any(|o| matches!(o.def.key, "draw_scale" | "lod_scale") && o.written().is_some());
        if owned && *world == 1.0 && self.lod_scale != *world && self.lod_scale > 0.0 && self.lod_scale <= 4.0 {
            *world = self.lod_scale;
        }
    }
}

static CHECK_DRAW: AtomicBool = AtomicBool::new(false);

/// The title just initialized its world LOD independently of the settings
/// manager. A second set of the same block would be discarded as unchanged.
///
/// # Safety
/// `world` is the first float owned exclusively by this initializer.
pub unsafe fn lod_initialized(world: *mut f32) {
    let guard = state();
    let Some(s) = guard.as_ref() else { return };
    // SAFETY: the caller owns this float until the initializer returns.
    let world = unsafe { &mut *world };
    let before = *world;
    if let Some(draw) = s.applied {
        draw.restore(&s.opts, world);
    }
    tracing::info!("settings: LOD init world_lod={before} -> {world}, last apply={:?}", s.applied);
    CHECK_DRAW.store(true, Ordering::Release);
}

fn is_draw_scale_controlled(key: &str) -> bool {
    matches!(key, "lod_scale" | "grass_lod" | "small_cull_threshold")
}

/// The draw scale chosen (the file, F10, a variable or Max FPS).
fn chosen_draw_scale(opts: &[Opt]) -> Option<f64> {
    opts.iter().find(|o| o.def.target == Target::DrawScale).and_then(Opt::written)
}

/// The draw scale to apply now: none in a cutscene ([`cutscene`]), else the chosen one.
fn draw_scale_value(opts: &[Opt]) -> Option<f64> {
    if cutscene_detail() {
        return None;
    }
    chosen_draw_scale(opts)
}

/// Shiraz 3.0: in a cutscene (the title's scripted camera, `crate::screentimes`) the draw
/// distance and the high-detail vehicle count are the title's own, whatever the player's draw
/// scale or Max FPS asks: at a 20% draw scale people and props a few metres from the camera took
/// their far, low-detail models in cutscenes. Back to the chosen values once the gameplay camera
/// has held for [`CUTSCENE_BACK_MS`] (a cutscene that cuts away for a moment keeps them).
/// `SHIRAZ_CUTSCENE_DETAIL=0` leaves the chosen values in cutscenes too. The car's cinematic
/// camera is a scripted camera as well, so it takes the title's distance too.
static CUTSCENE: AtomicBool = AtomicBool::new(false);
static CUTSCENE_CHANGED: AtomicBool = AtomicBool::new(false);

/// How long the gameplay camera holds before the chosen values come back.
pub const CUTSCENE_BACK_MS: u64 = 3_000;

/// Options a cutscene gives back to the title, besides the draw scale's fields.
const CUTSCENE_TITLE_OWN: &[&str] = &["vehicle_hd_count"];

fn cutscene_detail_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("SHIRAZ_CUTSCENE_DETAIL").is_ok_and(|v| v.trim() == "0"))
}

/// Whether cutscenes take the title's own detail this run (`SHIRAZ_CUTSCENE_DETAIL`), for the log.
pub fn cutscene_detail_on_for_log() -> bool {
    cutscene_detail_on()
}

/// Whether the title's own detail is up now (a cutscene, [`cutscene`]).
pub fn cutscene_detail() -> bool {
    CUTSCENE.load(Ordering::Acquire)
}

/// A cutscene began (`true`) or the gameplay camera held after one (`false`), from
/// `crate::screentimes`. The change is given at the settings manager's next update.
pub fn cutscene(on: bool) {
    if !cutscene_detail_on() || CUTSCENE.swap(on, Ordering::AcqRel) == on {
        return;
    }
    let guard = state();
    let lowered = guard.as_ref().is_some_and(|s| {
        chosen_draw_scale(&s.opts).is_some_and(|v| v < 1.0)
            || s.opts.iter().any(|o| CUTSCENE_TITLE_OWN.contains(&o.def.key) && o.written().is_some())
    });
    drop(guard);
    if !lowered {
        return;
    }
    CUTSCENE_CHANGED.store(true, Ordering::Release);
    QUEUED.store(true, Ordering::Release);
    tracing::info!(
        cutscene = on,
        "settings: {}",
        if on {
            "a cutscene: the title's own draw distance and vehicle detail while it lasts (SHIRAZ_CUTSCENE_DETAIL=0 keeps the chosen ones)"
        } else {
            "the cutscene is over: the chosen draw distance and vehicle detail again"
        }
    );
}

/// Shiraz 3.9: a menu of the title's is up (`shiraz_fixes::menus`), a change the title has not been given yet, and whether the block given last
/// carries the menus' frame limit: then it is not the title's own.
static MENU: AtomicBool = AtomicBool::new(false);
static MENU_CHANGED: AtomicBool = AtomicBool::new(false);
static MENU_RATE_IN: AtomicBool = AtomicBool::new(false);

/// The title has made its settings current once, so what it has by itself is known.
pub fn applied() -> bool {
    state().as_ref().is_some_and(|s| s.applied.is_some())
}

/// A menu came up (`true`) or went, from `crate::screentimes`. The frame limit follows at the settings manager's next update.
pub fn menu(on: bool) {
    if MENU.swap(on, Ordering::AcqRel) != on {
        MENU_CHANGED.store(true, Ordering::Release);
        QUEUED.store(true, Ordering::Release);
    }
}

/// The frame limit the title is to have now where the player chose none: the menus' while one is up, and otherwise its own.
fn title_rate(o: &Opt, menu: bool) -> Option<f64> {
    if o.locked || o.written().is_some() {
        return None;
    }
    let own = o.title?;
    Some(if menu { shiraz_fixes::menus::over(own).unwrap_or(own) } else { own })
}

/// Scales un-overridden draw-distance fields (`lod_scale`, `grass_lod`,
/// and inverse `small_cull_threshold` for `< 1.0`) from their captured base `o.title`,
/// or restores `o.title` when `scale` is `None`.
///
/// # Safety
/// `block` must be a writable settings block of [`BLOCK_SIZE`] bytes.
unsafe fn apply_draw_scale(block: *mut u8, opts: &[Opt], scale: Option<f64>) {
    for o in opts {
        if !is_draw_scale_controlled(o.def.key) || o.written().is_some() {
            continue;
        }
        let Some(base) = o.title else {
            continue;
        };
        let val = match scale {
            None => base,
            Some(s) => match o.def.key {
                "lod_scale" => {
                    if base > 0.0 {
                        (base * s).clamp(0.15, 4.0)
                    } else {
                        base
                    }
                }
                "grass_lod" => {
                    if base > 0.0 {
                        (base * s).clamp(0.10, 4.0)
                    } else {
                        base
                    }
                }
                "small_cull_threshold" => {
                    if s < 1.0 {
                        if base > 0.0 {
                            (base / s).min(4.0)
                        } else {
                            ((1.0 - s) * 2.5).clamp(0.0, 4.0)
                        }
                    } else {
                        base
                    }
                }
                _ => base,
            },
        };
        // SAFETY: `o.def.target` is a valid `Target::Field` within `BLOCK_SIZE` bytes of `block`.
        unsafe { put(block, o.def.target, val) };
    }
}

/// At the entry of `frame_settings_mgr_apply(manager, block, flag)`: our
/// values into `block`, which the title is about to make current; the
/// title's own values read from it first where ours are not in it.
///
/// # Safety
/// `block` must be the title's settings block, [`BLOCK_SIZE`] bytes,
/// writable, and not read by another thread meanwhile.
pub unsafe fn applying(block: *mut u8) {
    // Vibration & Haptics Strength, confirmed at all 11 positions in
    // 1.0.2.1. The title copies this u32 at +0x1d708fe. Observe it even
    // when no launcher settings override is active.
    // SAFETY: block is BLOCK_SIZE bytes and contains this field at +0x230.
    let strength = unsafe { block.add(0x230).cast::<u32>().read_unaligned() };
    crate::modules::gameinput::set_feedback_strength(strength);
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let first = s.applied.is_none();
    let draw_scale = draw_scale_value(&s.opts);
    // Shiraz 3.0: the chosen scale owns the distance fields even while a cutscene gives the
    // title's own back (the block then carries the title's values, which are not taken as new).
    let scale_chosen = chosen_draw_scale(&s.opts).is_some();
    let cutscene = cutscene_detail();
    let mut ours = Vec::new();
    for o in &mut s.opts {
        // SAFETY: the caller's block.
        let Some(was) = (unsafe { get(block, o.def.target) }) else {
            continue;
        };
        match o.written() {
            None => {
                if o.def.key == "frame_rate" && o.title.is_some() && MENU_RATE_IN.load(Ordering::Acquire) {
                    // The menus' limit, not the title's own.
                } else if first
                    || o.title.is_none()
                    || !(scale_chosen && is_draw_scale_controlled(o.def.key))
                {
                    o.title = Some(was);
                }
            }
            Some(v) => {
                if first {
                    o.title = Some(was);
                }
                // In a cutscene the title's own value for these (Shiraz 3.0, [`cutscene`]).
                let v = if cutscene && CUTSCENE_TITLE_OWN.contains(&o.def.key) { o.title.unwrap_or(v) } else { v };
                // SAFETY: as above, and writable (the caller).
                unsafe { put(block, o.def.target, v) };
                if first {
                    ours.push(format!(
                        "{} {} (the title's {})",
                        o.def.key,
                        o.number(v),
                        o.number(was)
                    ));
                }
                if o.def.env == Some("LARP_FRAME_RATE") && o.env.is_some() && was != v {
                    println!(
                        "frame rate     the title's settings held a cap of {was} frames a second: made {v} (LARP_FRAME_RATE)"
                    );
                }
            }
        }
    }
    if let Some(scale) = draw_scale {
        // SAFETY: `block` is writable (`BLOCK_SIZE` bytes) per caller contract.
        unsafe { apply_draw_scale(block, &s.opts, Some(scale)) };
        if first {
            ours.push(format!("draw_scale {}%", (scale * 100.0).round() as u32));
        }
    } else if scale_chosen {
        // A cutscene: the title's own distance fields.
        // SAFETY: as above.
        unsafe { apply_draw_scale(block, &s.opts, None) };
    }
    // SAFETY: all distance fields in the caller's block are final now.
    let draw = unsafe { AppliedDraw::read(block) };
    if s.applied.replace(draw) != Some(draw) {
        tracing::info!("settings: draw apply {draw:?}");
        CHECK_DRAW.store(true, Ordering::Release);
    }
    // Shiraz 4.1: the title computes beside its drawing where it has its own threads for that.
    let chose = s.opts.iter().find(|o| o.def.key == "async_compute_enabled").and_then(Opt::written).map(|v| v >= 0.5);
    // SAFETY: the caller's block, writable; the byte lies inside it.
    unsafe {
        if let Some(on) = shiraz_fixes::beside::setting(read(block, shiraz_fixes::beside::SETTING, Kind::Bool) >= 0.5, chose) {
            write(block, shiraz_fixes::beside::SETTING, Kind::Bool, f64::from(u8::from(on)));
        }
    }
    // SAFETY: the caller's block, writable.
    unsafe { ui_layout(block, first) };
    if first {
        println!(
            "settings       the title's first settings apply: {}",
            if ours.is_empty() {
                "nothing of ours in it".to_owned()
            } else {
                format!("ours put in: {}", ours.join(", "))
            }
        );
    }
}

/// The output this run's first settings apply made current.
struct RunOutput {
    /// The size the title makes its targets at, once (`(0, 0)` before it).
    size: (u32, u32),
    /// Whether that is the listed size put in place of one the title does
    /// not list ([`settle_output`]): kept so at every apply.
    fell_back: bool,
}

static RUN_OUTPUT: std::sync::Mutex<RunOutput> = std::sync::Mutex::new(RunOutput {
    size: (0, 0),
    fell_back: false,
});

/// The run's output size in `block` (its width and height at `at`): read at
/// the first apply into `run`. A size the title does not list (16:10: asked
/// for, or saved from a run that had `larp-ultrawide`'s any-resolution
/// patches) without such patches in (`patched`, asked then: none asked
/// for, or they declined) would leave the title on one of its own modes
/// while the budget was sized for this one, so the listed size inside it
/// takes its place; the budget follows (`ON_OUTPUT`). That stays so at every
/// later apply, which would otherwise put the environment's size back
/// (`applying`) for the next frame reset to build its targets at.
///
/// # Safety
/// `block` must be a writable settings block of [`BLOCK_SIZE`] bytes.
unsafe fn settle_output(
    block: *mut u8,
    (width_at, height_at): (usize, usize),
    first: bool,
    run: &mut RunOutput,
    patched: impl FnOnce() -> bool,
) {
    // SAFETY: inside the block (the table), by the caller.
    unsafe {
        if first {
            run.size = (
                read(block, width_at, Kind::U32) as u32,
                read(block, height_at, Kind::U32) as u32,
            );
            let (w, h) = run.size;
            if w != 0 && h != 0 && !larp_game::settings::title_lists(w, h) && !patched() {
                let (lw, lh) = listed_within(w, h);
                println!(
                    "ui layout      output {w}x{h} is not one of the title's sizes and no any-resolution patches are in (see the uw: lines): {lw}x{lh}"
                );
                run.size = (lw, lh);
                run.fell_back = true;
            }
        }
        if run.fell_back {
            write(block, width_at, Kind::U32, f64::from(run.size.0));
            write(block, height_at, Kind::U32, f64::from(run.size.1));
        }
    }
}

/// Called once with the run's output size at the first settings apply,
/// before the title makes its back buffers ([`on_output`]).
static ON_OUTPUT: std::sync::OnceLock<Box<dyn Fn(u32, u32) + Send + Sync>> = std::sync::OnceLock::new();

/// `f` is called once with the run's output size, at the title's first
/// settings apply: the size whichever way it was chosen (the environment,
/// or the title's own saved one), for what must be sized from it
/// before the title makes its back buffers (`apps/larp` hooks'
/// `backbuffer_budget`).
pub fn on_output(f: impl Fn(u32, u32) + Send + Sync + 'static) {
    let _ = ON_OUTPUT.set(Box::new(f));
}

/// Whether `larp-ultrawide`'s any-resolution patches are in the title this
/// run (`apps/larp` mods, before the title starts, give the question;
/// [`ui_layout`] asks it once, at the first settings apply): only then does
/// the title take an output size it does not list.
static ANY_SIZE: std::sync::OnceLock<Box<dyn Fn() -> bool + Send + Sync>> =
    std::sync::OnceLock::new();

/// Gives [`ANY_SIZE`]'s question: `patched` answers whether the
/// any-resolution patches are in, and from then on that they stay as they
/// are (`larp_ultrawide::settle`).
pub fn any_size_patches(patched: impl Fn() -> bool + Send + Sync + 'static) {
    let _ = ANY_SIZE.set(Box::new(patched));
}

fn any_size() -> bool {
    ANY_SIZE.get().is_some_and(|patched| patched())
}

/// The largest of the title's own sizes inside `w` x `h` (the smallest of
/// them when none fits).
fn listed_within(w: u32, h: u32) -> (u32, u32) {
    larp_game::settings::TITLE_SIZES
        .iter()
        .copied()
        .filter(|&(lw, lh)| lw <= w && lh <= h)
        .max_by_key(|&(lw, lh)| u64::from(lw) * u64::from(lh))
        .unwrap_or((1280, 720))
}

/// Retail b99f876b: the UI plane (the video settings' `uiOverlay` +0x638 and
/// `uiResolution` +0x63C, +0x640). With it on, the title makes a second set
/// of back buffers at that size, draws its interface into it and hands both
/// planes over (`larp_gpu` planes stretches each over the window). With an
/// output other than 4K it is on at 4K, as the back-buffer budget sized for
/// that output expects (`apps/larp` hooks' `backbuffer_budget`), also for a
/// size the title does not list (16:10): `larp-ultrawide` reads this layer's
/// detour of the settings apply as a fork that forces 3840x2160 here, and
/// maps its UI from that size; at 4K it is
/// off, as the stock budget expects (a flag the title saved from a run at
/// another size would otherwise stay on). The size is the run's, from its
/// first apply: the title makes its back buffers once.
///
/// # Safety
/// `block` must be the title's settings block, writable.
unsafe fn ui_layout(block: *mut u8, first: bool) {
    let Some((width_at, height_at)) = SETTINGS.iter().find_map(|d| match d.target {
        Target::OutputSize { width_at, height_at } => Some((width_at, height_at)),
        _ => None,
    }) else {
        return;
    };
    let mut guard = RUN_OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: inside the block (the table), by the caller.
    unsafe {
        settle_output(block, (width_at, height_at), first, &mut guard, any_size);
        let run = &guard.size;
        if first {
            println!(
                "ui layout      output {}x{}; the title's UI plane as it came: on {}, {}x{}",
                run.0,
                run.1,
                read(block, 0x638, Kind::Bool),
                read(block, 0x63C, Kind::U32),
                read(block, 0x640, Kind::U32)
            );
            if let Some(f) = ON_OUTPUT.get() {
                f(run.0, run.1);
            }
        }
        match *run {
            (0, _) | (_, 0) => {}
            (3840, 2160) => write(block, 0x638, Kind::Bool, 0.0),
            _ => {
                write(block, 0x638, Kind::Bool, 1.0);
                write(block, 0x63C, Kind::U32, 3840.0);
                write(block, 0x640, Kind::U32, 2160.0);
            }
        }
    }
}

/// At the entry of `frame_settings_mgr_update(manager)`, in a diagnostics
/// build: counted.
///
/// # Safety
/// `manager` must be the title's settings manager.
#[cfg(feature = "diagnostics")]
pub unsafe fn updating(manager: usize) {
    // SAFETY: the caller's.
    unsafe { count::entered(manager) };
}

/// At the entry of `frame_settings_mgr_needs_update(manager)`: a change
/// waiting to take effect in this run goes to the manager's set in a copy
/// of its current block, unless the manager holds a pending or a
/// restart-pending block of its own (then at a later frame).
///
/// The place is the title's: the manager's update is a node of a job
/// graph the title begins every frame, and this function is the node's
/// condition. With the settings file idle and nothing pending it answers
/// no and the update is not entered, which is every frame of the world;
/// the update itself is no place to hand a change over. The condition is
/// asked every frame, after the frame before's run of the graph was waited
/// for and before this one's update can be queued, so the set races with
/// no update, and its answer then has the pending flag the set raised:
/// the update commits the change in the same frame. A change of the
/// restart list needs no update (`larp_game::settings::When::Reset`).
///
/// # Safety
/// `manager` must be the title's settings manager, at the entry of its
/// update's condition. `world_lod` points to the title's readable world
/// scale at this frame boundary.
pub unsafe fn asking(manager: usize, world_lod: *const f32) {
    // VODKA 0.9.1 95f17e2f: one line of the object distance the world draws with after a load or
    // an apply (VODKA waits for 2 s of world frames; Shiraz for the player in play).
    if CHECK_DRAW.load(Ordering::Acquire) && crate::vehicle::in_world() {
        let guard = state();
        if let Some(s) = guard.as_ref()
            && let Some(m) = s.manager
            && s.applied.is_some()
        {
            CHECK_DRAW.store(false, Ordering::Release);
            // SAFETY: current is stable at the condition, as for the copy below.
            let current = unsafe { AppliedDraw::read((manager + m.current_at) as *const u8) };
            // SAFETY: the checked image's world scale at the same boundary.
            let live = unsafe { world_lod.read() };
            tracing::info!("settings: world draw current={current:?} world_lod={live}");
        }
    }
    #[cfg(feature = "diagnostics")]
    count::asked();
    if !QUEUED.load(Ordering::Acquire) {
        return;
    }
    #[cfg(feature = "diagnostics")]
    count::waiting();
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let Some(m) = s.manager else { return };
    // SAFETY: the manager's flag bytes (the caller; offsets of the table).
    let busy = unsafe {
        ((manager + m.pending_flag_at) as *const u8).read() != 0
            || ((manager + m.restart_flag_at) as *const u8).read() != 0
    };
    if busy {
        #[cfg(feature = "diagnostics")]
        count::held();
        return;
    }
    // Aligned as the title's own blocks; a copy the title only reads.
    let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
    let block = copy.as_mut_ptr().cast::<u8>();
    // SAFETY: the manager's current block, BLOCK_SIZE bytes; written only
    // on this thread (by the apply).
    unsafe {
        std::ptr::copy_nonoverlapping((manager + m.current_at) as *const u8, block, BLOCK_SIZE)
    };
    let mut given = Vec::new();
    let mut live_frame_rate = None;
    let mut recalc_draw_scale = false;
    for o in &mut s.opts {
        let Some(pick) = o.queued.take() else {
            continue;
        };
        o.running = pick;
        if o.def.key == "frame_rate" {
            live_frame_rate = Some((o.written(), o.title));
        }
        if o.def.target == Target::DrawScale {
            recalc_draw_scale = true;
            given.push(format!(
                "draw_scale={}",
                pick.map_or("default", |i| o.def.choices[i].text)
            ));
        } else if o.def.target.in_block()
            && let Some(v) = pick.map(|i| o.def.choices[i].value).or(o.title)
        {
            // SAFETY: our copy, BLOCK_SIZE bytes.
            unsafe { put(block, o.def.target, v) };
            given.push(format!("{}={}", o.def.key, o.number(v)));
            if is_draw_scale_controlled(o.def.key) && pick.is_none() {
                recalc_draw_scale = true;
            }
        }
    }
    if CUTSCENE_CHANGED.swap(false, Ordering::AcqRel) {
        let up = cutscene_detail();
        recalc_draw_scale = true;
        given.push(format!("cutscene detail {}", if up { "on" } else { "off" }));
        for o in s.opts.iter().filter(|o| CUTSCENE_TITLE_OWN.contains(&o.def.key) && o.def.target.in_block()) {
            let v = if up { o.title } else { o.written().or(o.title) };
            if let Some(v) = v {
                // SAFETY: our copy, BLOCK_SIZE bytes.
                unsafe { put(block, o.def.target, v) };
            }
        }
    }
    if MENU_CHANGED.swap(false, Ordering::AcqRel) || live_frame_rate.is_some() {
        let menu = MENU.load(Ordering::Acquire);
        let rate = s.opts.iter().find(|o| o.def.key == "frame_rate").and_then(|o| Some((o.def.target, o.title, title_rate(o, menu)?)));
        MENU_RATE_IN.store(rate.is_some_and(|(_, own, v)| own != Some(v)), Ordering::Release);
        if let Some((target, _, v)) = rate {
            // SAFETY: our copy, BLOCK_SIZE bytes.
            unsafe { put(block, target, v) };
            live_frame_rate = Some((None, Some(v)));
            given.push(format!("frame_rate {v} ({})", if menu { "a menu is up" } else { "no menu is up" }));
        }
    }
    if recalc_draw_scale {
        let scale = draw_scale_value(&s.opts);
        // SAFETY: our copy, BLOCK_SIZE bytes.
        unsafe { apply_draw_scale(block, &s.opts, scale) };
    }
    QUEUED.store(false, Ordering::Release);
    drop(guard);
    // Clearing the cap also clears the clock override when the title has
    // supplied no value to write back to its settings block.
    if let Some((configured, title)) = live_frame_rate {
        if let Some(fps) = configured {
            larp_gpu::frame::apply_live_fps(Some(fps.round() as u32));
        } else {
            larp_gpu::frame::restore_title_fps(title.map(|v| v.round() as u32));
        }
    }
    if given.is_empty() {
        return;
    }
    // SAFETY: the manager's vtable and its set slot (the table); the set
    // reads the copy (frame_settings_copy into its pending block) and does
    // not keep it.
    let changed = unsafe {
        let vtable = *(manager as *const usize);
        let set: extern "system" fn(usize, usize) -> u8 =
            std::mem::transmute(*((vtable + m.set_slot) as *const usize));
        set(manager, block as usize)
    };
    #[cfg(feature = "diagnostics")]
    count::given(changed & 1 != 0);
    println!(
        "settings       given at once to the title's settings manager ({}): {}{}",
        thread(),
        given.join(", "),
        if changed & 1 != 0 {
            ""
        } else {
            "; it took no change"
        }
    );
    drop(copy);
}

/// The calling thread, for the log.
fn thread() -> String {
    // SAFETY: a plain query.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    format!("thread {id}")
}
#[cfg(test)]
mod tests {
    use super::*;

    // VODKA 0.9.1 95f17e2f's tests, with Shiraz's draw scale (objects scale down to 0.15 with
    // it; VODKA floors them at 0.5) and Shiraz's way of picking a choice (`parse`).
    #[test]
    fn world_init_restores_only_the_applied_object_distance() {
        let mut opts = options(Path::new("settings.ini"), &file::File::parse("draw_scale = 50%\n"));
        let mut block = [0u8; BLOCK_SIZE];
        for o in &mut opts {
            o.env = None;
            if is_draw_scale_controlled(o.def.key) {
                o.title = Some(if o.def.key == "small_cull_threshold" { 0.0 } else { 1.0 });
            }
        }
        for (choice, objects, grass, cull) in [("50%", 0.5, 0.5, 1.25), ("20%", 0.2, 0.2, 2.0), ("50%", 0.5, 0.5, 1.25)] {
            let scale = opts.iter_mut().find(|o| o.def.key == "draw_scale").unwrap();
            scale.running = parse(scale.def, choice).unwrap();
            // SAFETY: a full block with the same fields as the title's.
            let draw = unsafe {
                apply_draw_scale(block.as_mut_ptr(), &opts, draw_scale_value(&opts));
                AppliedDraw::read(block.as_ptr())
            };
            assert_eq!((draw.lod_scale, draw.grass_lod, draw.small_cull_threshold), (objects, grass, cull));
            let mut lanes = [1.0; 4];
            draw.restore(&opts, &mut lanes[0]);
            assert_eq!(lanes, [objects, 1.0, 1.0, 1.0]);
        }

        let scale = opts.iter_mut().find(|o| o.def.key == "draw_scale").unwrap();
        scale.running = None;
        // SAFETY: the same block, initially carrying a previous override.
        let default = unsafe { AppliedDraw::read(block.as_ptr()) };
        let mut live = 1.0;
        default.restore(&opts, &mut live);
        assert_eq!(live, 1.0);
        let lod = opts.iter_mut().find(|o| o.def.key == "lod_scale").unwrap();
        lod.running = parse(lod.def, "4").unwrap();
        // SAFETY: the explicit field is in this block and wins over scaling.
        let explicit = unsafe {
            put(block.as_mut_ptr(), lod.def.target, lod.written().unwrap());
            apply_draw_scale(block.as_mut_ptr(), &opts, Some(0.5));
            AppliedDraw::read(block.as_ptr())
        };
        explicit.restore(&opts, &mut live);
        assert_eq!(live, 4.0);
        live = 0.75;
        explicit.restore(&opts, &mut live);
        assert_eq!(live, 0.75);
        opts.iter_mut().find(|o| o.def.key == "lod_scale").unwrap().running = None;
        live = 1.0;
        explicit.restore(&opts, &mut live);
        assert_eq!(live, 1.0);
    }

    #[test]
    fn max_fps_values_are_the_options_own_and_leave_lighting_alone() {
        let opts = options(Path::new("settings.ini"), &file::File::parse(""));
        for (key, text) in MAX_FPS {
            let o = opts.iter().find(|o| o.def.key == *key).unwrap_or_else(|| panic!("no option {key}"));
            assert!(o.def.choices.iter().any(|c| c.text.eq_ignore_ascii_case(text)), "{key} has no choice {text}");
            assert!(!key.contains("lighting_quality") || key.starts_with("volumetrics"), "{key} is lighting");
            assert!(!matches!(*key, "global_illumination_quality" | "subsurface_scatter_quality" | "reflection_quality"));
        }
        let mut opts = opts;
        for o in &mut opts {
            o.env = None;
        }
        let draw = opts.iter().position(|o| o.def.key == "draw_scale").unwrap();
        opts[draw].env = Some(("75%".into(), 0.75));
        max_fps(&mut opts, true);
        // A variable the player set stays; the rest take Max FPS's value.
        assert_eq!(opts[draw].written(), Some(0.75));
        let shadows = opts.iter().find(|o| o.def.key == "local_shadow_quality").unwrap();
        assert_eq!(shadows.env.as_ref().map(|(t, v)| (t.as_str(), *v)), Some((MAX_FPS_TEXT, 0.0)));
        let mode = opts.iter().find(|o| o.def.key == "upscaler_mode").unwrap();
        assert!(mode.written().is_some_and(|v| (v - 1.0 / 3.0).abs() < 1e-9));
        assert!(opts.iter().find(|o| o.def.key == "lighting_quality").unwrap().env.is_none());
    }

    #[test]
    fn benchmark_mode_locks_every_option_but_the_window_and_off_it_changes_nothing() {
        let text = "[picture]\ndraw_scale = 50%\ncrowd_density = 10%\ntexture_detail = 2 levels down\n\
                    local_shadow_quality = low\ndisplay_mode = windowed\npanel_scale = 125%\n";
        let make = || {
            let mut opts = options(Path::new("settings.ini"), &file::File::parse(text));
            opts.iter_mut().for_each(|o| o.env = None);
            opts
        };
        let values = |opts: &[Opt]| opts.iter().map(|o| (o.def.key, o.written(), o.locked)).collect::<Vec<_>>();
        let mut off = make();
        let before = values(&off);
        assert!(before.iter().any(|(k, v, _)| *k == "draw_scale" && *v == Some(0.5)));
        lock_for_benchmark(&mut off, false);
        assert_eq!(values(&off), before);

        let mut on = make();
        let upscaler = on.iter().position(|o| o.def.key == "upscaler").unwrap();
        on[upscaler].env = Some(("fsr".to_owned(), 2.0));
        lock_for_benchmark(&mut on, true);
        for o in &on {
            match o.def.key {
                "display_mode" | "panel_scale" => assert!(!o.locked && o.written().is_some(), "{}", o.def.key),
                // What the preset set in the environment holds.
                "upscaler" => assert!(o.locked && o.written() == Some(2.0)),
                key => assert!(o.locked && o.written().is_none(), "{key}"),
            }
        }
    }

    #[test]
    fn world_init_honors_an_environment_scale_and_rejects_invalid_lod() {
        let mut opts = options(Path::new("settings.ini"), &file::File::parse(""));
        for o in &mut opts {
            o.env = None;
        }
        let scale = opts.iter_mut().find(|o| o.def.key == "draw_scale").unwrap();
        scale.env = Some(("75%".into(), 0.75));
        for (lod_scale, expected) in [(0.75, 0.75), (0.0, 1.0), (f32::NAN, 1.0), (5.0, 1.0)] {
            let draw = AppliedDraw { lod_scale, grass_lod: 1.0, small_cull_threshold: 0.0 };
            let mut live = 1.0;
            draw.restore(&opts, &mut live);
            assert_eq!(live, expected);
        }
    }

    #[test]
    fn frame_rate_uses_the_effective_setting_and_keeps_the_title_default_separate() {
        let file = file::File::parse("[picture]\nframe_rate = 30\nframe_rate = 40\nframe_rate = 45\n");
        let mut opts = options(Path::new("settings.ini"), &file);
        let rate = opts.iter_mut().find(|o| o.def.key == "frame_rate").unwrap();
        rate.env = None;
        assert_eq!(rate.written(), Some(40.0));
        rate.env = Some(("60".to_owned(), 60.0));
        assert_eq!(rate.written(), Some(60.0));
        rate.env = Some(("40".to_owned(), 40.0));
        rate.running = parse(rate.def, "30").unwrap();
        assert_eq!(rate.written(), Some(40.0));
        rate.env = None;
        rate.title = Some(40.0);
        rate.running = parse(rate.def, "default").unwrap();
        assert_eq!(rate.written(), None);
        assert_eq!(rate.title, Some(40.0));
        // Shiraz 3.9: menus have their own limit where the player chose none, and Benchmark mode keeps the title's.
        assert_eq!([true, false].map(|menu| title_rate(rate, menu)), [Some(60.0), Some(40.0)]);
        rate.title = Some(60.0);
        assert_eq!(title_rate(rate, true), Some(60.0));
        rate.title = Some(30.0);
        rate.locked = true;
        assert_eq!(title_rate(rate, true), None);
        rate.locked = false;
        rate.running = parse(rate.def, "40").unwrap();
        assert_eq!(title_rate(rate, true), None);
    }

    #[test]
    fn offline_screen_effects_use_the_runtime_file_and_override_precedence() {
        let file = file::File::parse(
            "[picture]\nvignette = on\nvignette = OFF\nvignette = typo\nheat_haze = off\nheat_haze = default\n",
        );
        let mut opts = options(Path::new("settings.ini"), &file);
        let vignette = opts.iter_mut().find(|o| o.def.key == "vignette").unwrap();
        vignette.env = None;
        assert_eq!(vignette.written(), Some(0.0));
        vignette.env = Some(("on".to_owned(), 1.0));
        assert_eq!(vignette.written(), Some(1.0));
        let haze = opts.iter_mut().find(|o| o.def.key == "heat_haze").unwrap();
        haze.env = None;
        assert_eq!(haze.written(), None);
    }

    #[test]
    fn rain_strength_env_takes_a_row_value_as_percent_or_factor() {
        for (text, v) in [("300", 3.0), ("300%", 3.0), (" 150 % ", 1.5), ("3", 3.0), ("1", 1.0), ("500%", 5.0)] {
            assert_eq!(parse_rain_strength_env(text), Some(v), "{text}");
        }
        for text in ["", "0", "50%", "250", "600", "abc", "nan"] {
            assert_eq!(parse_rain_strength_env(text), None, "{text}");
        }
    }

    #[test]
    fn rain_strength_reads_none_at_its_default() {
        ours(Target::RainStrength, None);
        assert_eq!(rain_strength(), None);
        ours(Target::RainStrength, Some(3.0));
        assert_eq!(rain_strength(), Some(3.0));
        ours(Target::RainStrength, Some(1.0));
        assert_eq!(rain_strength(), None);
    }

    #[test]
    fn panel_scale_env_takes_a_percent_or_a_factor_within_bounds() {
        let def = SETTINGS.iter().find(|d| d.target == Target::PanelScale).unwrap();
        assert_eq!(parse(def, "50%"), None);
        assert_eq!(parse(def, "default"), Some(None));
        assert!(file::default_text().contains("panel_scale = default\n"));
        for (text, factor) in [
            ("120", 1.2), ("120%", 1.2), ("1.2", 1.2), (" 75 % ", 0.75),
            ("0.75", 0.75), ("200", 2.0), ("2", 2.0), ("200%", 2.0),
        ] {
            assert_eq!(parse_panel_scale_env(text), Some(factor), "{text}");
        }
        for text in ["50", "74.99%", "200.01", "0.5", "3", "1.2%", "big", "", "NaN", "inf"] {
            assert_eq!(parse_panel_scale_env(text), None, "{text}");
        }
    }

    #[test]
    fn panel_scale_menu_saves_resets_and_respects_the_environment() {
        use larp_gpu::overlay::panel_scale;
        use std::fs;

        // Isolate the menu state and environment from concurrent settings tests.
        const CHILD: &str = "LARP_TEST_PANEL_SCALE";
        let Ok(case) = std::env::var(CHILD) else {
            for value in ["50", "1.236"] {
                let output = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, value)
                    .env("LARP_PANEL_SCALE", value)
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(
                    output.status.success() && stdout.contains("1 passed;"),
                    "{stdout}{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            return;
        };

        let path = std::env::temp_dir().join(format!("larp-panel-{}.ini", std::process::id()));
        let text = "[picture]\nfirst_person_fov = 91\npanel_scale = 75%\n";
        fs::write(&path, text).unwrap();
        load(path.clone());
        let press = |action| {
            assert!(input(action, true));
            input(0, false);
        };
        let row = SETTINGS.iter()
            .filter(|s| s.page == larp_game::settings::Page::Picture && !s.at_launch() && !s.ini_only())
            .position(|s| s.target == Target::PanelScale)
            .unwrap();
        press(TOGGLE);
        for _ in 0..row {
            press(DOWN);
        }
        if case == "50" {
            // An invalid override leaves the saved choice editable.
            assert_eq!(panel_scale(), 75);
            for (label, percent) in [
                ("100%", 100), ("125%", 125), ("150%", 150), ("200%", 200), ("default", 100), ("75%", 75),
            ] {
                press(CONFIRM);
                press(RIGHT);
                press(CONFIRM);
                assert_eq!(panel_scale(), percent);
                assert_eq!(fs::read_to_string(&path).unwrap(), text.replace("75%", label));
                assert!(!QUEUED.load(Ordering::Acquire));
            }
        } else {
            assert_eq!(panel_scale(), 124);
            press(CONFIRM);
            press(RIGHT);
            press(CONFIRM);
            assert_eq!(panel_scale(), 124);
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        press(TOGGLE);
        assert_eq!(first_person_fov(), Some(91.0));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn first_person_fov_has_a_native_default_and_whole_degree_choices() {
        let def = SETTINGS.iter().find(|s| s.key == "first_person_fov").unwrap();
        assert_eq!(def.target, Target::FirstPersonFov);
        assert!(!def.target.in_block());
        assert_eq!(def.when, When::Now);
        assert_eq!(parse(def, "default"), Some(None));
        assert!(file::default_text().contains("first_person_fov = default\n"));
        assert_eq!(file::values(def), "default, 70 to 120");
        for (i, value) in (70..=120).enumerate() {
            assert_eq!(parse(def, &value.to_string()), Some(Some(i)));
            assert_eq!(def.choices[i].value, f64::from(value));
        }
        assert_eq!(parse(def, "90.0"), parse(def, "90"));
        for invalid in ["", "0", "69", "121", "90.5", "NaN", "inf"] {
            assert_eq!(parse(def, invalid), None);
        }
    }

    #[test]
    fn game_default_is_a_display_label_only_for_the_upscaler() {
        for (key, expected) in [("upscaler", "Game Default (TAAU)"), ("reflex", "off")] {
            let def = SETTINGS.iter().find(|d| d.key == key).unwrap();
            let i = def.choices.iter().position(|choice| choice.text == "off").unwrap();
            let opt = Opt { def, wanted: Some(i), running: Some(i), queued: None, title: None, env: None, locked: false };
            assert_eq!(opt.text(Some(i)), expected);
            assert_eq!(opt.def.choices[i].text, "off");
        }
    }

    #[test]
    fn the_output_settles_once_and_a_fallback_holds_at_later_applies() {
        let (width_at, height_at) = SETTINGS
            .iter()
            .find_map(|d| match d.target {
                Target::OutputSize {
                    width_at,
                    height_at,
                } => Some((width_at, height_at)),
                _ => None,
            })
            .unwrap();
        let mut block = vec![0u8; BLOCK_SIZE];
        let b = block.as_mut_ptr();
        let size = |b: *mut u8| unsafe {
            (
                read(b, width_at, Kind::U32) as u32,
                read(b, height_at, Kind::U32) as u32,
            )
        };
        let put = |b: *mut u8, (w, h): (u32, u32)| unsafe {
            write(b, width_at, Kind::U32, f64::from(w));
            write(b, height_at, Kind::U32, f64::from(h));
        };

        // 16:10 asked for, the patches declined: 2560x1440, and still at a
        // later apply that puts the environment's 2560x1600 back.
        let mut run = RunOutput {
            size: (0, 0),
            fell_back: false,
        };
        put(b, (2560, 1600));
        unsafe { settle_output(b, (width_at, height_at), true, &mut run, || false) };
        assert_eq!(
            (run.size, run.fell_back, size(b)),
            ((2560, 1440), true, (2560, 1440))
        );
        put(b, (2560, 1600));
        unsafe {
            settle_output(b, (width_at, height_at), false, &mut run, || {
                panic!("asked once")
            })
        };
        assert_eq!((run.size, size(b)), ((2560, 1440), (2560, 1440)));

        // The patches in: 16:10 stays.
        let mut run = RunOutput {
            size: (0, 0),
            fell_back: false,
        };
        put(b, (2560, 1600));
        unsafe { settle_output(b, (width_at, height_at), true, &mut run, || true) };
        assert_eq!(
            (run.size, run.fell_back, size(b)),
            ((2560, 1600), false, (2560, 1600))
        );

        // A listed size: the patches are not asked about.
        let mut run = RunOutput {
            size: (0, 0),
            fell_back: false,
        };
        put(b, (1920, 1080));
        unsafe {
            settle_output(b, (width_at, height_at), true, &mut run, || {
                panic!("not asked")
            })
        };
        assert_eq!(
            (run.size, run.fell_back, size(b)),
            ((1920, 1080), false, (1920, 1080))
        );
    }

    #[test]
    fn an_unlisted_size_without_the_patches_falls_back_to_the_listed_one_inside() {
        assert_eq!(listed_within(2560, 1600), (2560, 1440));
        assert_eq!(listed_within(3840, 2400), (3840, 2160));
        assert_eq!(listed_within(1920, 1200), (1920, 1080));
        assert_eq!(listed_within(1680, 1050), (1664, 936));
        assert_eq!(listed_within(1280, 800), (1280, 720));
        assert_eq!(listed_within(800, 600), (1280, 720));
    }

    #[test]
    fn bom_is_not_part_of_a_section_or_the_first_key() {
        use larp_game::settings::Page;
        let mut file = file::File::parse("\u{feff}hdr = on\n[picture]\nb = 1\n");
        let first = file.entries().next().unwrap();
        assert_eq!((first.line, first.key, first.value), (1, "hdr", "on"));
        file.set("hdr", "off", Page::Picture);
        assert_eq!(file.text(), "\u{feff}hdr = off\n[picture]\nb = 1\n");
        let mut file = file::File::parse("\u{feff}[picture]\r\na = 1\r\n");
        file.set("b", "2", Page::Picture);
        assert_eq!(file.text(), "\u{feff}[picture]\r\na = 1\r\nb = 2\r\n");
        assert_eq!(file::File::parse("\u{feff}; comment\n").strays().count(), 0);
        assert_eq!(file::File::parse("plain = text\n").text(), "plain = text\n");
    }

    #[test]
    fn menu_preserves_unreadable_settings_and_merges_after_recovery() {
        use std::fs;
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("larp-ini-{}-{unique}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("settings.ini");
        let def = SETTINGS.iter().find(|s| s.target == Target::FirstPersonFov).unwrap();
        let mut parsed = file::File::parse("");
        for bytes in [b"\xff\xfeh\0d\0r\0".as_slice(), b"h\0d\0r\0", b"; \xe9"] {
            fs::write(&path, bytes).unwrap();
            assert!(save_choice(&path, &mut parsed, def, "85").is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }

        let actual = "\u{feff}[picture]\r\n; keep this\r\nhdr = on\r\nfirst_person_fov = 80\r\n";
        fs::write(&path, actual).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
            assert!(save_choice(&path, &mut parsed, def, "85").is_err());
            drop(lock);
            assert_eq!(fs::read_to_string(&path).unwrap(), actual);
        }
        save_choice(&path, &mut parsed, def, "85").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), actual.replace("80", "85"));
        assert!(save(&path, Some(actual), "stale").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), actual.replace("80", "85"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_file(&path).unwrap();
        save(&path, None, actual).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), actual);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_saved_neural_frame_generator_is_read_as_optical_flow() {
        let def = SETTINGS.iter().find(|d| d.key == "frame_generator").unwrap();
        let flow = def.choices.iter().position(|c| c.text == "flow").unwrap();
        assert_eq!(parse(def, "neural"), Some(Some(flow)));
        assert_eq!(parse(def, "NEURAL"), Some(Some(flow)));
        assert!(def.choices.iter().all(|c| c.text != "neural" && c.value != 5.0));
    }

    /// Shiraz 2.9: while XeSS is the generator, frame generation and the
    /// generator change at the next start; otherwise at once, as before.
    #[test]
    fn xess_frame_generation_changes_at_the_next_start() {
        let opt = |key: &str, wanted: Option<&str>| {
            let def = SETTINGS.iter().find(|d| d.key == key).unwrap();
            let wanted = wanted.map(|w| def.choices.iter().position(|c| c.text == w).unwrap());
            Opt { def, wanted, running: wanted, queued: None, title: None, env: None, locked: false }
        };
        larp_gpu::dlssfg::ask_generator(Some(2));
        assert_eq!(opt("frame_generation", Some("2x")).when(true), When::Now);
        assert_eq!(opt("frame_generator", Some("fsr")).when(true), When::Now);
        assert_eq!(opt("frame_generator", Some("xess")).when(true), When::Start(XESS_FG_AT_START));
        larp_gpu::dlssfg::ask_generator(Some(3));
        assert_eq!(opt("frame_generation", Some("2x")).when(true), When::Start(XESS_FG_AT_START));
        assert_eq!(opt("frame_generator", Some("fsr")).when(true), When::Start(XESS_FG_AT_START));
        larp_gpu::dlssfg::ask_generator(None);
    }
}
