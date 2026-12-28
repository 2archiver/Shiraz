//! Shiraz's performance panel (F9), laid out as Shiraz 3.5's was (`crates/larp-gpu/src/overlay/perf.rs` of 3.5, from VODKA, GPL-3.0): the real frame
//! rate large, with what frame generation shows in brackets after it, the frame time, the render size, a bar for each recent frame, the slowest
//! hundredth and thousandth of the last minute's frames and its longest, then (all of it) the card, the processors, memory and the pipelines being
//! made. Only what the native renderer knows has a line. It knows nothing of the game, so its pictures can be made anywhere.
use super::panel::{Band, Panel, Row, Span, Tone};

const COLUMNS: u16 = 30;
/// Bars of the graph: four to a column, as in 3.5.
const GRAPH: usize = COLUMNS as usize * 4;

/// What the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PerfView {
    /// All of it (F9's second press), or the short one.
    pub(crate) full: bool,
    /// The real frames' time over the last second, in milliseconds (no generated picture counts).
    pub(crate) frame_ms: Option<f32>,
    /// Pictures shown a second with the generated ones, while frame generation makes some.
    pub(crate) shown: Option<u32>,
    /// The game's render size and the output's.
    pub(crate) render: Option<[u32; 4]>,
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
    pub(crate) card_size: Option<u64>,
    /// Pipelines being made now.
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

/// A card's size as it is sold: 3.9 GiB is a 4 GB card.
fn card_size(bytes: u64) -> String {
    format!("{} GB", gb(bytes).round().max(1.0))
}

/// 3.5's green for the shown rate.
const SHOWN: [u8; 3] = [0x5b, 0xd0, 0x8a];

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
                head.push(span(after, shown, Tone::Rgb(SHOWN)));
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
        rows.push(line("GPU", format!("{busy:.0}%"), Tone::Value));
    }
    if let Some([own, pc]) = v.cpu {
        rows.push(line("CPU", format!("{own:.0}%  PC {pc:.0}%"), if pc >= 90.0 { Tone::Fixed } else { Tone::Value }));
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
    }
    if v.compiling > 0 {
        rows.push(line("compiling", format!("{} pipelines", v.compiling), Tone::Fixed));
    }
    Panel { columns: COLUMNS, rows }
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
        for row in &p.rows {
            let end = row.spans.iter().map(|s| s.column as usize + s.text.chars().count()).max().unwrap_or(0);
            assert!(end <= COLUMNS as usize * if matches!(row.band, Band::Head) { 2 } else { 1 });
        }
    }

    #[test]
    fn a_4_gb_card_reads_as_4_gb() {
        assert_eq!(card_size(3935 << 20), "4 GB");
    }
}
