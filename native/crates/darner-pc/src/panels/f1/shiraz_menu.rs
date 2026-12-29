//! Shiraz's settings menu (F10) on the native renderer: the pages, rows, wording and look of Shiraz 3.5's menu (`crates/larp-hle/src/settings/menu.rs`
//! of Shiraz 3.5, from VODKA, GPL-3.0), over the native renderer's own settings. A row whose option the native renderer does nothing with is left out
//! until it does. Drawn as 3.5 drew it ([`crate::panels::shiraz::panel`]), on the processor, and laid over the picture by the native renderer.
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::base::game::settings::{Page, Target, When};
use super::menu::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, UP};
use super::{Opt, Pick, State};
use crate::panels::shiraz::menu_look::{self, Item, View, PAGES, VISIBLE};
use crate::panels::shiraz::panel::{self, Tone};

/// 3.5's Picture page in its order, by the native renderer's keys: `draw_distance` stands where 3.5 had its draw distance scale. 3.5's bounce light
/// has no option in the native renderer yet.
const PICTURE: &[&str] = &[
    "resolution",
    "display_mode",
    "hdr",
    "frame_rate",
    "upscaler",
    "upscaler_mode",
    "upscaler_sharpening",
    "exposure",
    "frame_generation",
    "frame_generator",
    "reflex",
    "texture_detail",
    "depth_of_field",
    "first_person",
    "first_person_fov",
    "vignette",
    "aim_vignette",
    "dark_edges",
    "heat_haze",
    "draw_distance",
    "crowd_density",
    "traffic_density",
    "scaling_mode",
    "taa",
    "motion_blur",
    "motion_blur_limit",
    "motion_blur_scale",
    "gamma",
    "sync_interval",
    "panel_scale",
    "hud_placement",
];

/// Where the menu stands: the page, each page's cursor and first row shown, and the choice being picked.
#[derive(Default)]
struct Nav {
    page: usize,
    cursor: [usize; PAGES.len()],
    top: [usize; PAGES.len()],
    edit: Option<usize>,
    note: Option<String>,
}

static NAV: Mutex<Nav> = Mutex::new(Nav { page: 0, cursor: [0; PAGES.len()], top: [0; PAGES.len()], edit: None, note: None });

fn nav() -> MutexGuard<'static, Nav> {
    NAV.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a row has a place in Shiraz's menu: the native renderer does something with its option, it isn't given at the launch alone, and it isn't
/// for a ray tracing card or DLSS 5 alone. Memory of the card is Shiraz's own business and has no row either.
fn shown(opt: &Opt) -> bool {
    let rtx = ["frame_warp", "neural_rendering"].iter().any(|k| opt.def.key.starts_with(k));
    opt.ready && opt.def.key != "nvapi_cvv" && !(rtx && !crate::render::dlss::offered())
}

/// 3.5's Controls page, by the native controls' keys (`super::extra::STARTS`), each with 3.5's name where it means what 3.5's row did. Not here,
/// for the native input has nothing for them yet: 3.5's stick sensitivity (mouse to stick), sprint mode, native PC actions and the weapon wheel
/// switch; key bindings are in Shiraz's launcher. The last row puts every control here back to its default ([`RESET`]).
const CONTROLS: &[(&str, Option<&str>)] = &[
    ("sensitivity", Some("Aim sensitivity")),
    ("lt_sensitivity", Some("LT sensitivity")),
    ("rt_sensitivity", Some("RT sensitivity")),
    ("trigger_deadzone", Some("Trigger deadzone")),
    ("invert_y", Some("Invert Y")),
    ("vehicle_auto_center", Some("Vehicle auto-center")),
    ("controls", None),
    ("prompts", Some("Prompt style")),
    ("lt_strength", Some("LT key strength")),
    ("rt_strength", Some("RT key strength")),
    ("vibration_strength", None),
    ("trigger_vibration_strength", None),
    ("vibration_game", None),
    ("wheel_invert", None),
    ("mouse_linear_look", None),
    ("lmb_melee", None),
];
/// The page of the controls, and the number a control's row has in a page's list (above every option's).
const CONTROLS_PAGE: usize = 2;
const CONTROL: usize = 1 << 20;

/// The Controls page's last row: every control there back to its default (3.5's "Reset to defaults").
const RESET: usize = usize::MAX;

/// A control's row: its place among the native controls, if it is one.
fn control(o: usize) -> Option<usize> {
    o.checked_sub(CONTROL).filter(|_| o != RESET)
}

/// Every control of the page that the environment doesn't fix, back to its default.
fn reset_controls(s: &mut State) {
    for c in CONTROLS.iter().filter_map(|(key, _)| super::extra::start(key)) {
        if !super::extra::fixed(c) {
            super::extra::set(s, c, super::extra::default_index(c));
        }
    }
}

/// The options of page `page`, by index into the state's (a control's: [`CONTROL`] and its place).
fn on_page(s: &State, page: usize) -> Vec<usize> {
    if page == CONTROLS_PAGE {
        let mut list: Vec<usize> = CONTROLS.iter().filter_map(|(key, _)| super::extra::start(key)).map(|i| CONTROL + i).collect();
        list.push(RESET);
        return list;
    }
    if page == 0 {
        // 3.5's rows in 3.5's order, then the native renderer's others.
        let mut list: Vec<usize> = PICTURE.iter().filter_map(|key| s.opts.iter().position(|o| o.def.key == *key && shown(o))).collect();
        list.extend((0..s.opts.len()).filter(|&i| s.opts[i].def.page == Page::Picture && !PICTURE.contains(&s.opts[i].def.key) && shown(&s.opts[i])));
        return list;
    }
    (0..s.opts.len()).filter(|&i| s.opts[i].def.page == Page::Untested && shown(&s.opts[i])).collect()
}

/// The pages that have rows (the first always).
fn pages(s: &State) -> Vec<usize> {
    (0..PAGES.len()).filter(|&p| p == 0 || !on_page(s, p).is_empty()).collect()
}

/// The next page with rows after `page`, or before it.
fn turn(s: &State, page: usize, forward: bool) -> usize {
    let have = pages(s);
    let at = have.iter().position(|&p| p == page).unwrap_or(0);
    let next = if forward { at + 1 } else { at + have.len() - 1 };
    have[next % have.len()]
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// A choice the menu doesn't offer: DLSS on a card without it (Shiraz shows DLSS to no other card), and 3.5's HUD placement without its "default"
/// (its default is one of its choices, listed by name).
fn hidden(opt: &Opt, index: usize) -> bool {
    if opt.def.target == Target::HudPlacement {
        // (The radar has an edge to go to only on a picture wider than 16:9.)
        return index == 0 || (pick(index).is_some_and(|i| opt.def.choices[i].value == 1.0) && !crate::engine::budget::wide());
    }
    let rtx_only = |text: &str| text == "dlss" || (opt.def.key == "frame_generator" && text == "mvfg");
    matches!(opt.def.key, "upscaler" | "frame_generator") && pick(index).is_some_and(|i| rtx_only(opt.def.choices[i].text)) && !crate::render::dlss::offered()
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those the menu leaves out.
fn step_choice(opt: &Opt, from: usize, step: usize, n: usize) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(opt, at) {
            break;
        }
    }
    at
}

/// The menu opens on the page it was left at.
pub(super) fn opened(s: &State) {
    let mut n = nav();
    n.edit = None;
    n.note = None;
    let page = n.page;
    let len = on_page(s, page).len();
    n.cursor[page] = n.cursor[page].min(len.saturating_sub(1));
}

/// A press in the open menu. `false`: it closes the menu (Back with nothing being picked).
pub(super) fn act_on(s: &mut State, act: u32) -> bool {
    let mut n = nav();
    let page = n.page;
    let list = on_page(s, page);
    let at = n.cursor[page].min(list.len().saturating_sub(1));
    n.note = None;
    if let Some(e) = n.edit {
        let Some(&o) = list.get(at) else {
            n.edit = None;
            return true;
        };
        if let Some(c) = control(o) {
            let count = super::extra::STARTS[c].values.len();
            if act & (UP | LEFT) != 0 {
                n.edit = Some((e + count - 1) % count);
            } else if act & (DOWN | RIGHT) != 0 {
                n.edit = Some((e + 1) % count);
            } else if act & CONFIRM != 0 {
                n.edit = None;
                drop(n);
                super::extra::pick(s, c, e);
                if let Some(why) = s.menu.note.take() {
                    nav().note = Some(why);
                }
            } else if act & BACK != 0 {
                n.edit = None;
            }
            return true;
        }
        let count = s.opts[o].def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            n.edit = Some(step_choice(&s.opts[o], e, count - 1, count));
        } else if act & (DOWN | RIGHT) != 0 {
            n.edit = Some(step_choice(&s.opts[o], e, 1, count));
        } else if act & CONFIRM != 0 {
            n.edit = None;
            if !hidden(&s.opts[o], e) {
                drop(n);
                super::menu::change(s, o, pick(e));
                if let Some(why) = s.menu.note.take() {
                    nav().note = Some(why);
                }
                return true;
            }
        } else if act & BACK != 0 {
            n.edit = None;
        }
        return true;
    }
    if act & (LEFT | PREV_PAGE) != 0 {
        n.page = turn(s, page, false);
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        n.page = turn(s, page, true);
    } else if act & BACK != 0 {
        return false;
    } else if !list.is_empty() {
        if act & UP != 0 {
            n.cursor[page] = (at + list.len() - 1) % list.len();
        } else if act & DOWN != 0 {
            n.cursor[page] = (at + 1) % list.len();
        } else if act & CONFIRM != 0 && list[at] == RESET {
            drop(n);
            reset_controls(s);
            nav().note = Some("Every control here is back to its default.".to_owned());
            return true;
        } else if act & CONFIRM != 0
            && let Some(c) = control(list[at])
        {
            if super::extra::fixed(c) {
                n.note = Some("Fixed for this run: not changed here.".to_owned());
            } else {
                n.edit = Some(super::extra::current(s, c));
            }
        } else if act & CONFIRM != 0 {
            let opt = &s.opts[list[at]];
            match (&opt.env, opt.def.env) {
                (Some(_), Some(var)) => n.note = Some(format!("Fixed by {var} in the environment: not changed here.")),
                (Some(_), None) => n.note = Some("Fixed for this run: not changed here.".to_owned()),
                _ => {
                    let current = index(opt.wanted);
                    n.edit = Some(if hidden(opt, current) { step_choice(opt, current, 1, opt.def.choices.len() + 1) } else { current });
                }
            }
        }
    }
    let page = n.page;
    let at = n.cursor[page];
    let top = &mut n.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
    true
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

/// When a change of an option counts, as a sentence.
fn when_sentence(when: When) -> String {
    match when {
        When::Now => "Takes effect at once.".to_owned(),
        When::Reset => "Takes effect at once: the title makes its renderer's resources again.".to_owned(),
        When::Start(why) => format!("Takes effect at the next start ({why})."),
    }
}

/// An option's value as the menu shows it. The generator's default names what it picks on this card, and DLSS only on a card that has it.
fn value_text(opt: &Opt, pick: Pick) -> String {
    if pick.is_none() && opt.def.target == Target::Upscaler {
        return "default (the game's own)".to_owned();
    }
    if pick.is_none() && opt.def.target == Target::FrameGenerator {
        return if crate::render::dlss::offered() { "default (DLSS)".to_owned() } else { "default (FSR)".to_owned() };
    }
    opt.text(pick)
}

/// 3.5's names for the options it had, by the native renderer's keys.
const NAMES_35: &[(&str, &str)] = &[
    ("resolution", "Resolution"),
    ("display_mode", "Window mode"),
    ("hdr", "HDR10"),
    ("frame_rate", "Frame-rate cap"),
    ("upscaler", "Upscaler"),
    ("upscaler_mode", "Upscaler mode"),
    ("upscaler_sharpening", "Upscaler sharpening"),
    ("exposure", "Brightness (EV)"),
    ("frame_generation", "Frame generation"),
    ("frame_generator", "Frame generator"),
    ("reflex", "NVIDIA Reflex"),
    ("texture_detail", "Texture detail"),
    ("depth_of_field", "Depth of field"),
    ("first_person", "First-person view"),
    ("first_person_fov", "First-person FOV"),
    ("vignette", "Vignette"),
    ("aim_vignette", "Aim and speed vignette"),
    ("dark_edges", "Dark screen edges"),
    ("heat_haze", "Heat haze"),
    ("draw_distance", "Draw distance"),
    ("crowd_density", "Crowd density"),
    ("traffic_density", "Traffic density"),
    ("scaling_mode", "Render scale (title's)"),
    ("taa", "Temporal anti-aliasing"),
    ("motion_blur", "Motion blur"),
    ("motion_blur_limit", "Motion blur limit"),
    ("motion_blur_scale", "Motion blur scale"),
    ("gamma", "Gamma"),
    ("sync_interval", "Sync interval"),
    ("panel_scale", "Performance overlay size"),
    ("hud_placement", "HUD placement"),
];

/// An option's name: 3.5's where 3.5 had it.
fn label(opt: &Opt) -> String {
    NAMES_35.iter().find(|(key, _)| *key == opt.def.key).map_or_else(|| super::menu::setting_label(opt.def).to_owned(), |(_, name)| (*name).to_owned())
}

/// Shiraz's own words for the options whose texts name DLSS: on a card without DLSS they leave it out, as Shiraz shows DLSS to no other card.
fn about(opt: &Opt) -> String {
    let dlss = crate::render::dlss::offered();
    let text = match opt.def.key {
        "upscaler" if dlss => "What upscales the picture: AMD FSR (FSR 4 where the card has it, else FSR 3.1), Intel XeSS (its xess folder beside shiraz-game.exe) or NVIDIA DLSS. Off: the game's own upscaler, by the render scale.",
        "upscaler" => "What upscales the picture: AMD FSR (FSR 4 where the card has it, else FSR 3.1) or Intel XeSS (its xess folder beside shiraz-game.exe). Off: the game's own upscaler, by the render scale.",
        "upscaler_mode" => "Render size while the upscaler works, each side as a part of the output's: native 1 (anti-aliasing alone), ultra quality 0.77, quality 0.667, balanced 0.58, performance 0.5, ultra performance 0.333.",
        "upscaler_sharpening" => "Sharpening of the upscaled picture, FSR's own under FSR. The game's own sharpening never runs with an upscaler.",
        "frame_generation" if dlss => "Pictures made between the game's frames: FSR, XeSS and DittoSR make one to each (2x); DLSS up to five (6x) on the cards that have it. Needs an upscaler (not Off).",
        "frame_generation" => "Pictures made between the game's frames: FSR, XeSS and DittoSR make one to each (2x). Needs FSR or XeSS as the upscaler: with the game's own there are none.",
        "frame_generator" if dlss => "What makes the pictures between the game's frames: AMD's FSR, Intel's XeSS, DittoSR (from Shiraz's dittosr folder) or NVIDIA's DLSS (RTX 40 and 50).",
        "frame_generator" => "What makes the pictures between the game's frames: AMD's FSR, Intel's XeSS or DittoSR (from Shiraz's dittosr folder), each 2x on any card. Needs FSR or XeSS as the upscaler.",
        "scaling_mode" => "The game's own render size as a part of the output size; while an upscaler works, the upscaler mode sets the size instead.",
        "taa" => "The game's temporal anti-aliasing: 0 turns it off, but only while the upscaler is Off; with an upscaler the game's own value stays, because leaves would flicker without it.",
        "stay_under_screen" => "Holds the game back so the finished frames, generated ones included, stay just under your screen's rate a second: for a picture that tears with frame generation on. Never below 30 real frames.",
        "sharper_textures" => "Loads textures for your screen's size instead of the smaller picture the upscaler starts from, and stops holding them back above about 100 km/h. Takes more card memory: leave it off if yours is nearly full.",
        "texture_detail" => "Streamed textures one or two levels coarser than the game asks for, at every distance; each level down takes about three quarters off the nearest textures' card memory. For a card whose memory fills (VRAM in F9).",
        "car_detail_distance" => "How far cars keep their full detail, as a share of the game's own (10% to 150%): Draw distance does not change it. Lower helps most with many cars or wrecks around. At 25% and lower, cars close by look blocky.",
        "draw_distance" => "How far objects and grass keep their detail, as a share of the game's own (20% to 150%); below 100% small objects also stop being drawn sooner, which takes load off the processor.",
        "frame_warp" => "Just before each frame is shown, it is turned a little to where the mouse or stick will aim, so a turn shows sooner. Needs an RTX card, DLSS and NVIDIA's nvngx_latewarp.dll; with DLSS frame generation only.",
        _ => return super::menu::setting_about(opt.def).to_owned(),
    };
    text.to_owned()
}

/// When a control's change counts: those of `controls.ini` at once, the menu's own at the next start.
fn control_effect(c: usize) -> (&'static str, Tone) {
    match super::extra::STARTS[c].store {
        super::extra::Store::Controls => ("Takes effect at once.", Tone::Now),
        super::extra::Store::Menu => ("Takes effect at the next start.", Tone::Later),
    }
}

/// A control's row; `edit`: the value being chosen.
fn control_item(s: &State, c: usize, edit: Option<usize>) -> Item {
    let start = &super::extra::STARTS[c];
    let label = CONTROLS.iter().find(|(key, _)| *key == start.key).and_then(|(_, name)| *name).map_or_else(|| super::extra::words(start.key, "label").to_owned(), str::to_owned);
    let fixed = super::extra::fixed(c);
    let text = |k: usize| super::extra::name(start.values[k].1).to_owned();
    let value = match edit {
        Some(e) => format!("< {} >", text(e)),
        None => text(super::extra::current(s, c)),
    };
    let (when, when_tone) = match (fixed, start.store) {
        (true, _) => ("environment", Tone::Fixed),
        (false, super::extra::Store::Controls) => ("now", Tone::Now),
        (false, super::extra::Store::Menu) => ("next start", Tone::Later),
    };
    Item { label, value, when: when.to_owned(), when_tone, fixed }
}

/// What the menu shows, as it stands.
fn view(s: &State) -> View {
    let n = nav();
    let page = n.page;
    let list = on_page(s, page);
    let at = n.cursor[page].min(list.len().saturating_sub(1));
    let items = list
        .iter()
        .enumerate()
        .map(|(i, &o)| {
            if o == RESET {
                return Item { label: "Reset to defaults".to_owned(), value: String::new(), when: "now".to_owned(), when_tone: Tone::Now, fixed: false };
            }
            if let Some(c) = control(o) {
                return control_item(s, c, n.edit.filter(|_| i == at));
            }
            let opt = &s.opts[o];
            let label = label(opt);
            if let Some((text, _)) = &opt.env {
                return Item { label, value: text.clone(), when: "environment".to_owned(), when_tone: Tone::Fixed, fixed: true };
            }
            let value = match n.edit.filter(|_| i == at) {
                Some(e) => format!("< {} >", value_text(opt, pick(e))),
                None => value_text(opt, opt.wanted),
            };
            let (when, when_tone) = when_text(opt.when(s.live));
            Item { label, value, when: when.to_owned(), when_tone, fixed: false }
        })
        .collect();
    if list.get(at) == Some(&RESET) {
        let about = "Puts every control on this page back to its default (the ones the environment fixes stay).".to_owned();
        return View { page, pages: pages(s).into_iter().map(|p| PAGES[p]).collect(), at, top: n.top[page], items, editing: false, about, effect: "Takes effect at once.".to_owned(), effect_tone: Tone::Now, note: n.note.clone().unwrap_or_default() };
    }
    if let Some(c) = list.get(at).and_then(|&o| control(o)) {
        let (effect, tone) = control_effect(c);
        let view = View { page, pages: pages(s).into_iter().map(|p| PAGES[p]).collect(), at, top: n.top[page], items, editing: n.edit.is_some(), about: super::extra::words(super::extra::STARTS[c].key, "about").to_owned(), effect: effect.to_owned(), effect_tone: tone, note: n.note.clone().unwrap_or_default() };
        return view;
    }
    let selected = list.get(at).map(|&o| &s.opts[o]);
    let about = selected.map_or_else(String::new, about);
    let (effect, effect_tone, running) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (format!("Fixed by {var}={text} in the environment; the file's value is not used."), Tone::Fixed, String::new()),
            (Some(_), None) => ("Fixed for this run.".to_owned(), Tone::Fixed, String::new()),
            _ => {
                let when = o.when(s.live);
                let later = matches!(when, When::Start(_));
                let running = if later && o.wanted != o.running { format!("This run: {}.", value_text(o, o.running)) } else { String::new() };
                (when_sentence(when), if later { Tone::Later } else { Tone::Now }, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    View { page, pages: pages(s).into_iter().map(|p| PAGES[p]).collect(), at, top: n.top[page], items, editing: n.edit.is_some(), about, effect, effect_tone, note: n.note.clone().unwrap_or(running) }
}

/// The menu's panel as it stands.
pub(super) fn panel(s: &State) -> crate::panels::shiraz::panel::Panel {
    menu_look::panel(&view(s))
}

/// Shows the menu as it stands, from the next picture on.
pub(super) fn show(s: &State) {
    let panel = panel(s);
    super::overlay::show_painted(std::sync::Arc::new(move |width, height| panel::menu_pixels(&panel, width, height)));
}

#[cfg(test)]
mod tests {
    /// The menu passes a choice by its place in its own list to the settings, which read it in theirs: each option they share has the same choices
    /// in the same order. (In 3.6 a different order made the menu's 30 fps cap a 20 fps one, and its DittoSR the XeSS upscaler.)
    #[test]
    fn the_menu_and_the_settings_offer_the_same_choices() {
        use super::super::base::game::settings::SETTINGS as MENU;
        use darner_game::settings::SETTINGS as GAME;
        for m in MENU.iter() {
            let Some(g) = GAME.iter().find(|g| g.key == m.key) else { continue };
            let mine: Vec<(&str, f64)> = m.choices.iter().map(|c| (c.text, c.value)).collect();
            let theirs: Vec<(&str, f64)> = g.choices.iter().map(|c| (c.text, c.value)).collect();
            assert_eq!(mine, theirs, "{}", m.key);
        }
    }

    /// Every page of F10 as it opens with nothing chosen, from its first row to its last, one with a value being chosen, and F9's two sizes with a
    /// GTX 1650's figures: as files in the folder `SHIRAZ_PICTURES`. (It sets up the settings of the whole program, so it runs alone.)
    #[test]
    #[ignore = "makes pictures to look at"]
    fn pictures_of_f9_and_f10() {
        use super::*;
        let folder = std::path::PathBuf::from(std::env::var_os("SHIRAZ_PICTURES").expect("SHIRAZ_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        let ppm = |name: String, (w, h, pixels): (u32, u32, Vec<[u8; 4]>)| {
            let mut file = format!("P6 {w} {h} 255\n").into_bytes();
            file.extend(pixels.iter().flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(folder.join(name), file).unwrap();
        };
        let files = std::env::temp_dir().join(format!("shiraz-f10-{}", std::process::id()));
        std::fs::create_dir_all(&files).unwrap();
        crate::settings::load(files.join("settings.ini"));
        super::super::load(files.join("settings.ini"));
        let guard = super::super::state();
        let s = guard.as_ref().unwrap();
        for page in pages(s) {
            let rows = on_page(s, page).len();
            for (i, first) in (0..rows).step_by(VISIBLE).enumerate() {
                let mut n = nav();
                (n.page, n.cursor[page], n.top[page]) = (page, first, first.min(rows.saturating_sub(VISIBLE)));
                drop(n);
                ppm(format!("f10-{}-{}.ppm", PAGES[page].to_lowercase(), i + 1), panel::menu_pixels(&super::panel(s), 1920, 1080).unwrap());
            }
        }
        let mut n = nav();
        (n.page, n.top[0], n.edit) = (0, 0, Some(1));
        n.cursor[0] = on_page(s, 0).iter().position(|&o| s.opts[o].def.key == "upscaler").unwrap();
        drop(n);
        ppm("f10-choosing.ppm".to_owned(), panel::menu_pixels(&super::panel(s), 1920, 1080).unwrap());
        for (full, name) in [(false, "f9-short"), (true, "f9-full")] {
            let view = crate::panels::shiraz::perf_look::PerfView { full, ..crate::panels::shiraz::perf_look::city() };
            ppm(format!("{name}.ppm"), panel::corner_pixels(&crate::panels::shiraz::perf_look::panel(&view), 1.0));
        }
        let _ = std::fs::remove_dir_all(&files);
    }
}
