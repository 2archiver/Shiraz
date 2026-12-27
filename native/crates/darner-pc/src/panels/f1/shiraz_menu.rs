//! Shiraz's settings menu (F10) on the native renderer: the pages, rows, wording and look of Shiraz 3.5's menu (`crates/larp-hle/src/settings/menu.rs`
//! of Shiraz 3.5, from VODKA, GPL-3.0), over the native renderer's own settings. A row whose option the native renderer does nothing with is left out
//! until it does. Drawn as 3.5 drew it ([`crate::panels::shiraz::panel`]), on the processor, and laid over the picture by the native renderer.
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::base::game::settings::{Page, Target, When};
use super::menu::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, UP};
use super::{Opt, Pick, State};
use crate::panels::shiraz::panel::{self, Band, Panel, Row, Span, Tone};

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description, and of when its change takes effect.
const ABOUT_ROWS: usize = 2;
const EFFECT_ROWS: usize = 2;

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

/// The pages, as 3.5's title bar names them.
const PAGES: [&str; 2] = ["Picture", "Untested"];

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
/// for a ray tracing card or DLSS 5 alone.
fn shown(opt: &Opt) -> bool {
    opt.ready
}

/// The options of page `page`, by index into the state's.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    if page == 0 {
        return PICTURE.iter().filter_map(|key| s.opts.iter().position(|o| o.def.key == *key && shown(o))).collect();
    }
    (0..s.opts.len()).filter(|&i| s.opts[i].def.page == Page::Untested && shown(&s.opts[i])).collect()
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
        return index == 0;
    }
    opt.def.key == "upscaler" && pick(index).is_some_and(|i| opt.def.choices[i].text == "dlss") && !crate::render::dlss::offered()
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
        n.page = (page + PAGES.len() - 1) % PAGES.len();
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        n.page = (page + 1) % PAGES.len();
    } else if act & BACK != 0 {
        return false;
    } else if !list.is_empty() {
        if act & UP != 0 {
            n.cursor[page] = (at + list.len() - 1) % list.len();
        } else if act & DOWN != 0 {
            n.cursor[page] = (at + 1) % list.len();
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

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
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
        When::Reset => "Takes effect at once: the game makes its frame again.".to_owned(),
        When::Start(why) => format!("Takes effect at the next start ({why})."),
    }
}

fn title_bar(page: usize) -> Row {
    let mut title = vec![span(1, "Shiraz settings", Tone::Heading)];
    let mut column = 42;
    for (i, name) in PAGES.iter().enumerate() {
        let tone = if i == page { Tone::Value } else { Tone::Dim };
        let text = if i == page { format!("[{name}]") } else { format!(" {name} ") };
        let width = text.len() as u16 + 1;
        title.push(span(column, text, tone));
        column += width;
    }
    row(Band::Title, title)
}

/// The menu's panel as it stands.
pub(super) fn panel(s: &State) -> Panel {
    let n = nav();
    let page = n.page;
    let list = on_page(s, page);
    let at = n.cursor[page].min(list.len().saturating_sub(1));
    let top = n.top[page];
    let mut rows = vec![title_bar(page)];
    let about_page = if page == 0 { "Read in the title's code." } else { "Read by the title; their effect on this PC is not known." };
    rows.push(row(Band::Plain, vec![span(1, about_page, Tone::Dim), span(WHEN_AT + 6, format!("{}/{}", (at + 1).min(list.len()), list.len()), Tone::Dim)]));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = top + slot == at;
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, super::menu::setting_label(opt.def), label_tone)];
        match (&opt.env, n.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            (None, Some(e)) => {
                spans.push(span(VALUE_AT, format!("< {} >", opt.text(pick(e))), Tone::Value));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
            (None, None) => {
                spans.push(span(VALUE_AT, opt.text(opt.wanted), Tone::Value));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }
    rows.push(rule());
    let selected = list.get(at).map(|&o| &s.opts[o]);
    let mut about = selected.map_or_else(Vec::new, |o| wrap(super::menu::setting_about(o.def), (COLUMNS - 2) as usize));
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (format!("Fixed by {var}={text} in the environment; the file's value is not used."), Tone::Fixed, String::new()),
            (Some(_), None) => ("Fixed for this run.".to_owned(), Tone::Fixed, String::new()),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) { Tone::Now } else { Tone::Later };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    String::new()
                };
                (when_sentence(when), tone, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    rows.push(row(Band::Plain, vec![span(1, n.note.clone().unwrap_or(state_line), Tone::Later)]));
    rows.push(rule());
    let hints = if n.edit.is_some() {
        "Left/Right choose   A/Enter set   B/Esc cancel"
    } else {
        "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    Panel { columns: COLUMNS, rows }
}

/// Shows the menu as it stands, from the next picture on.
pub(super) fn show(s: &State) {
    let panel = panel(s);
    super::overlay::show_painted(std::sync::Arc::new(move |width, height| panel::menu_pixels(&panel, width, height)));
}
