//! How Shiraz's menu (F10) is laid out, as Shiraz 3.5 laid it out: from what it shows to a panel. It knows nothing of the game, so its pictures can be
//! made anywhere (`tools/shiraz-pictures`).
use super::panel::{Band, Panel, Row, Span, Tone};

pub(crate) const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
pub(crate) const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description, and of when its change takes effect.
const ABOUT_ROWS: usize = 4;
const EFFECT_ROWS: usize = 2;
/// The pages, as 3.5's title bar names them.
pub(crate) const PAGES: [&str; 3] = ["Picture", "Untested", "Controls"];

/// One option's row.
pub(crate) struct Item {
    pub(crate) label: String,
    pub(crate) value: String,
    pub(crate) when: String,
    pub(crate) when_tone: Tone,
    /// Fixed by the environment: not changed in the menu.
    pub(crate) fixed: bool,
}

/// What the menu shows.
pub(crate) struct View {
    /// The page, by its index in [`PAGES`], and the pages with rows.
    pub(crate) page: usize,
    pub(crate) pages: Vec<&'static str>,
    /// The selected option, and the first one shown.
    pub(crate) at: usize,
    pub(crate) top: usize,
    pub(crate) items: Vec<Item>,
    /// A value is being chosen.
    pub(crate) editing: bool,
    pub(crate) about: String,
    pub(crate) effect: String,
    pub(crate) effect_tone: Tone,
    pub(crate) note: String,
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

fn title_bar(page: &str, pages: &[&str]) -> Row {
    let mut title = vec![span(1, "Settings", Tone::Heading)];
    let mut column = 42;
    for name in pages {
        let (tone, text) = if *name == page { (Tone::Value, format!("[{name}]")) } else { (Tone::Dim, format!(" {name} ")) };
        let width = text.len() as u16 + 1;
        title.push(span(column, text, tone));
        column += width;
    }
    row(Band::Title, title)
}

/// Lines of `text` in `rows` rows, the rest left empty.
fn lines(text: &str, rows: usize) -> Vec<String> {
    let mut lines = wrap(text, (COLUMNS - 2) as usize);
    lines.resize(rows, String::new());
    lines.truncate(rows);
    lines
}

/// The menu's panel.
pub(crate) fn panel(v: &View) -> Panel {
    let count = v.items.len();
    let at = v.at.min(count.saturating_sub(1));
    let mut rows = vec![title_bar(PAGES[v.page], &v.pages)];
    let about_page = match v.page {
        0 => "Read in the title's code.",
        1 => "Read by the title; their effect on this host is not known.",
        _ => "Mouse, keyboard and pad.",
    };
    let place = format!("{}/{}", (at + 1).min(count), count);
    rows.push(row(Band::Plain, vec![span(1, about_page, Tone::Dim), span(WHEN_AT + 6, place, Tone::Dim)]));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(item) = v.items.get(v.top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = v.top + slot == at;
        let value_tone = if item.fixed { Tone::Fixed } else { Tone::Value };
        let spans = vec![
            span(LABEL_AT, item.label.clone(), if selected { Tone::Heading } else { Tone::Text }),
            span(VALUE_AT, item.value.clone(), value_tone),
            span(WHEN_AT, item.when.clone(), item.when_tone),
        ];
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }
    rows.push(rule());
    for line in lines(&v.about, ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    for line in lines(&v.effect, EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, v.effect_tone)]));
    }
    rows.push(row(Band::Plain, vec![span(1, v.note.clone(), Tone::Later)]));
    rows.push(rule());
    let hints = if v.editing {
        "Left/Right choose   A/Enter set   B/Esc cancel"
    } else {
        "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    Panel { columns: COLUMNS, rows }
}
