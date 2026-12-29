//! F9's performance panel, the same in both renderers since 3.9: which presses show what, what each row says, and how large it is. Each renderer brings
//! its figures ([`PerfView`]) and draws the rows; only what a renderer uses the card's memory for has names of its own.
//!
//! Laid out as Shiraz 3.5's was (`crates/larp-gpu/src/overlay/perf.rs` of 3.5, from VODKA, GPL-3.0).
use super::panel::{Band, Panel, Row, Span, Tone, colours};

/// The panel's width in characters.
pub(crate) const COLUMNS: u16 = 30;
/// Bars of the graph: four to a column, as in 3.5.
pub(crate) const GRAPH: usize = COLUMNS as usize * 4;

/// What the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PerfView {
    /// All of it (F9's second press), or the short one.
    pub(crate) full: bool,
    /// The real frames' time over the last second, in milliseconds (no generated picture counts).
    pub(crate) frame_ms: Option<f32>,
    /// Pictures shown a second with the generated ones, while frame generation makes some.
    pub(crate) shown: Option<u32>,
    /// The game's render size and the output's, where an upscaler of ours is at work; and whether one is to be (without, the game's own does it).
    pub(crate) render: Option<[u32; 4]>,
    pub(crate) upscaled: bool,
    /// The last frames' times, the oldest first.
    pub(crate) last: Vec<f32>,
    /// The last minute: the slowest hundredth, thousandth (each their mean) and the longest frame.
    pub(crate) slow: Option<[f32; 3]>,
    /// How busy the card is, percent.
    pub(crate) card_busy: Option<f32>,
    /// The processors: this game's share of all of them, and the whole PC's, percent.
    pub(crate) cpu: Option<[f32; 2]>,
    /// The game's memory in the PC, bytes.
    pub(crate) ram: Option<u64>,
    /// The card's memory: what the game has of it, and Windows' budget; and the card's whole.
    pub(crate) vram: Option<[u64; 2]>,
    /// What Shiraz aims to stay under.
    pub(crate) target: Option<u64>,
    pub(crate) card_size: Option<u64>,
    /// The busiest thread of the game's, percent of one processor (near 100 it is what holds the frame rate back), and the draws of a frame.
    pub(crate) thread: Option<f32>,
    pub(crate) draws: Option<f32>,
    /// What the renderer's memory on the card is for, by name; and the PC's memory the card reads: what there is, and Windows' budget.
    pub(crate) pools: Vec<(&'static str, u64, [u8; 3])>,
    pub(crate) shared: Option<[u64; 2]>,
    /// Rows of something only one card has (Frame Warp).
    pub(crate) more: Vec<(&'static str, String, Tone)>,
    /// Pipelines there are, and those still to be made.
    pub(crate) pipelines: Option<u64>,
    pub(crate) compiling: u64,
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn right(text: impl Into<String>, tone: Tone) -> Span {
    let text = text.into();
    span(COLUMNS.saturating_sub(text.chars().count() as u16), text, tone)
}

fn line(label: &str, value: impl Into<String>, tone: Tone) -> Row {
    Row { band: Band::Plain, spans: vec![span(0, label, Tone::Dim), right(value, tone)] }
}

fn rate_and_time(ms: f32) -> String {
    let time = if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") };
    format!("{:>3.0} fps {time:>6} ms", 1000.0 / ms.max(0.001))
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / (1u64 << 30) as f64
}

/// A card's size as it is sold: a whole number of GB where what the driver says is within a quarter of one (a 4 GB GTX 1650 says a little under 4 GiB).
fn card_size(bytes: u64) -> String {
    let (size, whole) = (gb(bytes), gb(bytes).round());
    if (size - whole).abs() <= 0.25 { format!("{whole:.0} GB") } else { format!("{size:.1} GB") }
}

/// A size as the pools' rows give it.
fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
}

const UNNAMED: &str = "named by no pool";
const SMALLER: &str = "the smaller ones";

/// A pool with less than this has no row of its own.
const ROW_LEAST: u64 = 64 << 20;

/// The card's memory by what it is for, as the Default renderer's panel has it: a bar of all of it with a mark at Windows' budget, then a row and a bar for
/// each, the largest first.
fn memory(rows: &mut Vec<Row>, pools: &[(&'static str, u64, [u8; 3])], used: u64, budget: u64) {
    let [other, nobodys] = [colours().other, colours().unnamed];
    let mut parts: Vec<_> = pools.iter().copied().filter(|p| p.1 > 0).collect();
    let named: u64 = parts.iter().map(|p| p.1).sum();
    let unnamed = used.saturating_sub(named);
    let scale = budget.max(used).max(named).max(1);
    let share = |bytes: u64| (u128::from(bytes) * u128::from(u16::MAX) / u128::from(scale)) as u16;
    let meter = |parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8| Row { band: Band::Meter { parts, mark, thick }, spans: Vec::new() };
    parts.sort_by_key(|p| std::cmp::Reverse(p.1));
    let stacked = parts.iter().map(|&(_, bytes, colour)| (share(bytes), colour)).chain([(share(unnamed), nobodys)]).collect();
    rows.push(meter(stacked, Some(share(budget)), 4));
    parts.push((UNNAMED, unnamed, nobodys));
    parts.sort_by_key(|p| std::cmp::Reverse(p.1));
    let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
    parts.retain(|p| p.1 >= ROW_LEAST);
    if small > 0 {
        parts.push((SMALLER, small, other));
    }
    for (name, bytes, colour) in parts {
        // (The rest's name in the panel's dim tone: its own colour is dimmer, as its bar's place is.)
        let tone = if name == UNNAMED { Tone::Dim } else { Tone::Rgb(colour) };
        rows.push(Row { band: Band::Plain, spans: vec![span(0, name, tone), right(size(bytes), Tone::Text)] });
        rows.push(meter(vec![(share(bytes), colour)], None, 2));
    }
}

/// The panel.
pub(crate) fn panel(v: &PerfView) -> Panel {
    let mut head = Vec::new();
    match v.frame_ms {
        Some(ms) => {
            let rate = format!("{:.0}", 1000.0 / ms.max(0.001));
            let mut after = rate.chars().count() as u16 * 2 + 1;
            head.push(span(0, rate, Tone::Heading));
            if let Some(shown) = v.shown {
                let shown = format!("({shown})");
                let width = shown.chars().count() as u16;
                head.push(span(after, shown, Tone::Rgb(colours().shown)));
                after += width + 1;
            }
            head.push(span(after, "fps", Tone::Dim));
            head.push(right(format!("{ms:.1} ms"), Tone::Value));
        }
        None => {
            head.push(span(0, "-", Tone::Dim));
            head.push(span(3, "fps", Tone::Dim));
        }
    }
    let mut rows = vec![Row { band: Band::Head, spans: head }];
    if let Some([rw, rh, ow, oh]) = v.render {
        rows.push(line("Render", format!("{rw}x{rh} > {ow}x{oh}"), Tone::Value));
    } else if !v.upscaled {
        rows.push(line("Render", "game's own TAAU", Tone::Value));
    }
    if !v.full {
        match v.slow {
            Some([one, ..]) => rows.push(line("1% low", rate_and_time(one), Tone::Value)),
            None => rows.push(line("1% low", "-", Tone::Dim)),
        }
        return Panel { columns: COLUMNS, rows };
    }
    // The frames' times, a bar each, the top of the graph the longest (at least a frame at 30 fps); one more than half again as long as the median
    // is a hitch.
    let times: Vec<f32> = v.last.iter().rev().take(GRAPH).rev().copied().collect();
    let mut sorted = times.clone();
    sorted.sort_by(f32::total_cmp);
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let top = times.iter().copied().fold(1000.0 / 30.0, f32::max);
    let bars = times.iter().map(|&ms| ((ms / top * 255.0).clamp(0.0, 255.0) as u8, if ms > 1.5 * median { Tone::Fixed } else { Tone::Value })).collect();
    rows.push(Row { band: Band::Bars(bars), spans: Vec::new() });
    match v.slow {
        Some([one, tenth, longest]) => {
            rows.push(line("1% low", rate_and_time(one), Tone::Value));
            rows.push(line("0.1% low", rate_and_time(tenth), Tone::Value));
            rows.push(line("longest", rate_and_time(longest), Tone::Dim));
        }
        None => ["1% low", "0.1% low", "longest"].iter().for_each(|label| rows.push(line(label, "-", Tone::Dim))),
    }
    if let Some(busy) = v.card_busy {
        let draws = v.draws.map_or(String::new(), |n| format!("  {n:.0} draws"));
        rows.push(line("GPU", format!("{busy:.0}%{draws}"), Tone::Value));
    }
    if let Some([own, pc]) = v.cpu {
        rows.push(line("CPU", format!("{own:.0}%  PC {pc:.0}%"), if pc >= 90.0 { Tone::Fixed } else { Tone::Value }));
        match v.thread {
            Some(busy) => rows.push(line("busiest thread", format!("{busy:.0}%"), if busy >= 90.0 { Tone::Fixed } else { Tone::Value })),
            None => rows.push(line("busiest thread", "-", Tone::Dim)),
        }
    }
    if let Some(ram) = v.ram {
        rows.push(line("RAM", format!("{:.1} GB", gb(ram)), Tone::Value));
    }
    if let Some([used, budget]) = v.vram {
        let usage = match v.card_size {
            Some(card) => format!("used {:.1} of {}", gb(used), card_size(card)),
            None => format!("used {:.1} GB", gb(used)),
        };
        rows.push(line("VRAM", usage, if used > budget { Tone::Fixed } else { Tone::Value }));
        rows.push(line("Windows budget", format!("{:.1} GB", gb(budget)), Tone::Value));
        if let Some(target) = v.target {
            rows.push(line("Shiraz target", format!("{:.1} GB", gb(target)), Tone::Value));
        }
        memory(&mut rows, &v.pools, used, budget);
    }
    if let Some([used, budget]) = v.shared.filter(|s| s[0] >= 1 << 29) {
        rows.push(line("shared", format!("{:.1} / {:.1} GB", gb(used), gb(budget)), if used > budget { Tone::Fixed } else { Tone::Value }));
    }
    rows.extend(v.more.iter().map(|(label, value, tone)| line(label, value.as_str(), *tone)));
    if let Some(n) = v.pipelines {
        rows.push(line("pipelines", n.to_string(), Tone::Value));
    }
    if v.compiling > 0 {
        rows.push(line("compiling", format!("{} to go", v.compiling), Tone::Fixed));
    }
    Panel { columns: COLUMNS, rows }
}

/// F9's presses: nothing, the short panel, all of it, and nothing again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Size {
    Off = 0,
    Simple = 1,
    Full = 2,
}

impl Size {
    /// After so many presses.
    pub(crate) fn of(presses: u32) -> Size {
        match presses % 3 {
            1 => Size::Simple,
            2 => Size::Full,
            _ => Size::Off,
        }
    }

    /// What the game begins with, as the launcher's variable says it.
    pub(crate) fn first(said: &str) -> Size {
        match said.trim().to_ascii_lowercase().as_str() {
            "" | "0" | "off" => Size::Off,
            "mini" | "small" | "simple" => Size::Simple,
            _ => Size::Full,
        }
    }
}

/// Between the panel and the picture's edges, before scaling.
pub(crate) const INSET: u32 = 16;

/// How large the panel is drawn: at `percent` of its usual size on a screen of `dpi`, for a picture `height` high in a window `client` high (0: as high).
/// Eighths at 100%; sixteenths otherwise, which give 75% and 125% exactly at 96 DPI.
pub(crate) fn scale(dpi: u32, client: u32, height: u32, percent: u32) -> f32 {
    const AT_96_DPI: f32 = 0.75;
    let stretch = if client > 0 { height as f32 / client as f32 } else { 1.0 };
    let steps = if percent == 100 { 8.0 } else { 16.0 };
    ((dpi as f32 / 96.0 * AT_96_DPI * stretch * (percent as f32 / 100.0) * steps).round() / steps).clamp(0.5, 4.0)
}

/// [`scale`], or the next smaller size at which the panel is within the picture: the smaller sizes of the menu first, then smaller steps, for a tall
/// panel in a small picture at a high DPI. `size`: the panel's before scaling, by its scale. None: it does not fit at all.
pub(crate) fn fitted(size: impl Fn(f32) -> (u32, u32), dpi: u32, client: u32, picture: [u32; 2], percent: u32) -> Option<f32> {
    let fits = |scale: f32| {
        let ((w, h), px) = (size(scale), |v: u32| (v as f32 * scale).round() as u32);
        px(w + 2 * INSET) <= picture[0] && px(h + 2 * INSET) <= picture[1]
    };
    let at = |percent| scale(dpi, client, picture[1], percent);
    let smaller = [150, 125, 100, 75].into_iter().filter(|&p| p < percent).map(at);
    let first = std::iter::once(at(percent)).chain(smaller).find(|&s| fits(s));
    first.or_else(|| {
        let least = at(percent.min(75));
        (1..64).map(|n| least - n as f32 / 16.0).take_while(|&s| s >= 0.5).find(|&s| fits(s))
    })
}

/// All of it, with the figures of a GTX 1650 in the city.
#[cfg(test)]
pub(crate) fn city() -> PerfView {
    PerfView {
        full: true,
        frame_ms: Some(86.2),
        shown: Some(23),
        render: Some([960, 540, 1920, 1080]),
        upscaled: true,
        last: vec![80.0, 90.0, 240.0, 85.0],
        slow: Some([150.0, 250.0, 1249.8]),
        card_busy: Some(97.0),
        draws: Some(4211.0),
        cpu: Some([78.0, 98.0]),
        thread: Some(93.0),
        ram: Some(16 << 30),
        vram: Some([4820 << 20, 3344 << 20]),
        card_size: Some(3935 << 20),
        target: Some(2832 << 20),
        pools: vec![
            ("streamed textures", 1300 << 20, [0xf9, 0x73, 0x16]),
            ("kept for later", 0, [0x38, 0xbd, 0xf8]),
            ("render targets", 900 << 20, [0xfb, 0xbf, 0x24]),
            ("buffers, geometry", 1100 << 20, [0xc0, 0x84, 0xfc]),
            ("heaps' free space", 40 << 20, colours().free),
        ],
        more: Vec::new(),
        shared: Some([2918 << 20, 15 << 30]),
        pipelines: Some(7224),
        compiling: 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_panel_is_the_rate_the_render_size_and_the_low() {
        let v = PerfView { frame_ms: Some(100.0), shown: Some(20), render: Some([960, 540, 1920, 1080]), slow: Some([150.0, 200.0, 400.0]), ..PerfView::default() };
        let p = panel(&v);
        assert_eq!(p.rows.len(), 3);
        assert_eq!(p.rows[0].spans[0].text, "10");
        assert_eq!(p.rows[0].spans[1].text, "(20)");
        assert_eq!(p.rows[1].spans[1].text, "960x540 > 1920x1080");
        // With the game's own upscaler it says so; before one of ours has begun there is no row.
        assert_eq!(panel(&PerfView { render: None, ..v.clone() }).rows[1].spans[1].text, "game's own TAAU");
        assert_eq!(panel(&PerfView { render: None, upscaled: true, ..v.clone() }).rows.len(), 2);
        for row in &p.rows {
            let end = row.spans.iter().map(|s| s.column as usize + s.text.chars().count()).max().unwrap_or(0);
            assert!(end <= COLUMNS as usize * if matches!(row.band, Band::Head) { 2 } else { 1 });
        }
    }

    #[test]
    fn the_whole_panel_has_the_same_rows_in_both_renderers() {
        let p = panel(&city());
        let labels: Vec<&str> = p.rows.iter().skip(1).filter_map(|r| Some(r.spans.first()?.text.as_str())).collect();
        assert_eq!(
            labels,
            [
                "Render", "1% low", "0.1% low", "longest", "GPU", "CPU", "busiest thread", "RAM", "VRAM", "Windows budget", "Shiraz target", "named by no pool", "streamed textures",
                "buffers, geometry", "render targets", "the smaller ones", "shared", "pipelines", "compiling"
            ]
        );
        let meters: Vec<_> = p.rows.iter().filter_map(|r| if let Band::Meter { parts, mark, .. } = &r.band { Some((parts, mark)) } else { None }).collect();
        // One of all of it with the budget's mark, and one a row.
        assert_eq!(meters.len(), 6);
        let all: u32 = meters[0].0.iter().map(|p| u32::from(p.0)).sum();
        assert!((65_530..=65_535).contains(&all), "{all}: more is used than Windows gives, so it is the whole width");
        assert_eq!(*meters[0].1, Some((3344u64 * 65_535 / 4820) as u16));
        for row in &p.rows {
            let end = row.spans.iter().map(|s| s.column as usize + s.text.chars().count()).max().unwrap_or(0);
            assert!(end <= COLUMNS as usize * if matches!(row.band, Band::Head) { 2 } else { 1 }, "{row:?}");
            if let [label, value] = &row.spans[..] {
                assert!(label.text.chars().count() < value.column as usize, "{row:?}");
            }
        }
    }

    #[test]
    fn a_4_gb_card_reads_as_4_gb() {
        assert_eq!(card_size(3935 << 20), "4 GB");
        assert_eq!(card_size(4_155_965_440), "4 GB");
        assert_eq!([card_size(6 << 30), card_size((3 << 30) + (1 << 29))], ["6 GB", "3.5 GB"]);
    }

    #[test]
    fn f9_goes_from_nothing_to_short_to_full_to_nothing() {
        assert_eq!([0, 1, 2, 3, 4].map(Size::of), [Size::Off, Size::Simple, Size::Full, Size::Off, Size::Simple]);
        assert_eq!(["", "0", "mini", "1"].map(Size::first), [Size::Off, Size::Off, Size::Simple, Size::Full]);
    }

    #[test]
    fn the_panel_is_as_large_as_the_desktops_text() {
        assert_eq!(scale(96, 1080, 1080, 100), 0.75);
        assert_eq!(scale(120, 1080, 1080, 100), 1.0);
        assert_eq!(scale(96, 1080, 2160, 100), 1.5);
        assert_eq!([75, 125, 200].map(|p| scale(96, 1080, 1080, p)), [0.5625, 0.9375, 1.5]);
        // Too tall at 200%: the largest of the smaller sizes that fits.
        let tall = |_: f32| (384, 900);
        assert_eq!(fitted(tall, 96, 1080, [1920, 1080], 200), Some(1.125));
        assert_eq!(fitted(tall, 96, 1080, [1920, 1080], 100), Some(0.75));
        assert_eq!(fitted(|_| (4000, 400), 96, 1080, [1920, 1080], 100), None);
    }
}
