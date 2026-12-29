//! F10's "HUD placement", in both renderers: while the F9 panel shows in the top left corner, the health bar's rows are drawn below it or beside it, and
//! nothing else on the screen moves (`health_bar.hlsl`, which each renderer lays the game's interface over the frame with).
//!
//! The choices are those of VODKA pull request #3337 by QuickWick1 (GPL-3.0), "Wicked-DynamicHUD". The way the bar is found and moved is Shiraz's own
//! since 3.9: the pull request moved the game's draws one by one, by where it had last seen the bar's, so radar signs, texts and menu titles that were
//! drawn in the same places went along.

/// What a renderer's interface shader needs in front of it.
pub const HLSL: &str = include_str!("health_bar.hlsl");

/// How far the rows move, in shares of the picture's height to the right and down: for the setting's value `mode` (2 down, 3 right, 4 down with the
/// short panel and right with the full one, 5 the other way round; anything else: not at all), with the full panel or the short one, whose place
/// (left, top, width, height) on an output of the size `output` is `panel`. The rows' own distance from the screen's edge is the gap to the panel then.
/// Only a panel in the top left quarter can cover them.
pub fn moved(mode: f64, full: bool, panel: [u32; 4], output: [u32; 2]) -> Option<[f32; 2]> {
    let [x, y, w, h] = panel;
    let [width, height] = output;
    if w == 0 || h == 0 || x >= width / 2 || y >= height / 2 {
        return None;
    }
    let down = match mode as u8 {
        2 => true,
        3 => false,
        4 => !full,
        5 => full,
        _ => return None,
    };
    let share = |edge: u32| edge as f32 / height as f32;
    Some(if down { [0.0, share((y + h).min(height))] } else { [share((x + w).min(width)), 0.0] })
}

/// An interface like the game's at 3840x2160, drawn from places and colours measured on pictures of play, for the renderers' tests and pictures.
#[cfg(test)]
pub(crate) mod scene {
    pub(crate) const PLANE: [u32; 2] = [3840, 2160];
    pub(crate) const OUTPUT: [u32; 2] = [1920, 1080];
    /// F9's short panel in it, and how far the rows go below that: 160 pixels.
    pub(crate) const PANEL: [u32; 4] = [12, 12, 273, 148];

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(crate) enum Shows {
        /// Health and armour, a text right beside the bar and one close under it, the radar, a subtitle, money, prompts.
        Play,
        /// The page of weapons: its title and first lines stand where the bar is in play.
        Weapons,
        /// The map, with a clock in two colours in the bar's place.
        Map,
    }
    pub(crate) const ALL: [Shows; 3] = [Shows::Play, Shows::Weapons, Shows::Map];

    /// Its texel, red in the lowest byte, multiplied by what it covers.
    pub(crate) fn texel(shows: Shows, x: u32, y: u32) -> u32 {
        const PINK: u32 = 0xffc0_a7ee;
        const PALE: u32 = 0xff75_6c85;
        const WHITE: u32 = 0xffe6_e6e6;
        let inside = |[l, t, r, b]: [u32; 4]| (l..r).contains(&x) && (t..b).contains(&y);
        // Letters: strokes with gaps.
        let words = |at: [u32; 4]| inside(at) && (x - at[0]) % 28 < 18 && ((y - at[1]) % 34 < 26);
        let row = |middle: u32, full: u32| {
            let (dx, dy) = (x as f32 + 0.5 - 90.0, y as f32 + 0.5 - middle as f32);
            match dx.hypot(dy) {
                ..=11.0 => Some(PINK),
                ..=22.0 => Some(0xff3a_3a3a),
                ..=25.0 => Some(0xff2c_2020),
                _ if inside([124, middle - 12, 124 + full, middle + 12]) => Some(PINK),
                _ if inside([124, middle - 12, 404, middle + 12]) => Some(PALE),
                _ => None,
            }
        };
        // The digits of a clock, "00:00", each a ring of strokes; the minutes in another colour.
        let clock = |[left, top]: [u32; 2]| {
            let (x, y) = (x.checked_sub(left)?, y.checked_sub(top)?);
            let (digit, x) = (x / 44, x % 44);
            let stroke = if digit == 2 { x < 8 && (y / 8 == 2 || y / 8 == 5) } else { x < 34 && y < 60 && (x < 8 || x >= 26 || y < 8 || y >= 52) };
            (digit < 5 && stroke).then_some(if digit < 2 { WHITE } else { PINK })
        };
        match shows {
            Shows::Weapons => {
                let title = words([60, 48, 480, 108]) || words([60, 130, 380, 164]) || words([60, 190, 420, 224]);
                let list = (0..6).any(|n| inside([70, 420 + 200 * n, 900, 580 + 200 * n]));
                return if title || words([3400, 60, 3760, 100]) { WHITE } else if list { 0xc028_2830 } else { 0 };
            }
            Shows::Map => {
                let land = inside([1100, 300, 3000, 1900]);
                return clock([68, 44]).unwrap_or(if words([68, 130, 460, 164]) || words([3300, 1980, 3760, 2020]) { WHITE } else if land { 0xff60_7040 } else { 0 });
            }
            Shows::Play => {}
        }
        if let Some(c) = row(72, 56).or_else(|| row(132, 200)).or_else(|| clock([440, 42])) {
            return c;
        }
        if inside([70, 1720, 670, 2060]) {
            // (The radar, and a sign on it.)
            return if inside([90, 1740, 130, 1780]) { PINK } else { 0xff60_7040 };
        }
        if words([64, 172, 420, 206]) || words([1300, 1950, 2540, 1990]) || words([3440, 60, 3760, 100]) || words([3300, 1900, 3760, 1940]) {
            return WHITE;
        }
        // (A help text, on a dark ground.)
        if inside([60, 560, 720, 660]) {
            return if words([80, 580, 700, 640]) { WHITE } else { 0x8010_1010 };
        }
        0
    }

    /// A picture to look at, `hud-<renderer>-<scene>-<name>.ppm`, where `SHIRAZ_PICTURES` names a folder.
    pub(crate) fn picture(renderer: &str, shows: Shows, name: &str, pixel: impl Fn(u32, u32) -> u32) {
        let Some(folder) = std::env::var_os("SHIRAZ_PICTURES").map(std::path::PathBuf::from) else { return };
        let mut file = format!("P6 {} {} 255\n", OUTPUT[0], OUTPUT[1]).into_bytes();
        for y in 0..OUTPUT[1] {
            file.extend((0..OUTPUT[0]).flat_map(|x| pixel(x, y).to_le_bytes().into_iter().take(3)));
        }
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("hud-{renderer}-{shows:?}-{name}.ppm").to_lowercase()), file).unwrap();
    }

    /// `after` is `before` with the bar's rows 160 pixels further down, and nothing else is another; `before` where there is no bar. Each a picture of
    /// [`OUTPUT`].
    pub(crate) fn check(shows: Shows, before: impl Fn(u32, u32) -> u32, after: impl Fn(u32, u32) -> u32) {
        let near = |a: u32, b: u32| (0..3).all(|i| (a >> (8 * i) & 255).abs_diff(b >> (8 * i) & 255) <= 1);
        let rows = |x: u32, y: u32| shows == Shows::Play && (28..208).contains(&x) && ((22..50).contains(&y) || (52..80).contains(&y));
        let mut moved = 0;
        for y in 0..OUTPUT[1] {
            for x in 0..OUTPUT[0] {
                let is = after(x, y);
                let from = y.checked_sub(160).filter(|&from| rows(x, from)).map(|from| before(x, from)).filter(|c| c & 0xff_ffff != 0);
                moved += u32::from(from.is_some());
                let should = from.unwrap_or(if rows(x, y) { 0 } else { before(x, y) });
                assert!(near(is, should), "{shows:?}: {is:#x} at {x}, {y}, and not {should:#x}");
            }
        }
        assert_eq!(moved > 4000, shows == Shows::Play, "{shows:?}: {moved} pixels of the bar");
    }
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn the_rows_start_where_the_panel_ends() {
        let (panel, output) = ([20, 20, 600, 300], [1920, 1080]);
        let (down, right) = (Some([0.0, 320.0 / 1080.0]), Some([620.0 / 1080.0, 0.0]));
        for full in [false, true] {
            assert_eq!(moved(2.0, full, panel, output), down);
            assert_eq!(moved(3.0, full, panel, output), right);
            assert_eq!(moved(4.0, full, panel, output), if full { right } else { down });
            assert_eq!(moved(5.0, full, panel, output), if full { down } else { right });
            for off in [0.0, 1.0, f64::NAN] {
                assert_eq!(moved(off, full, panel, output), None);
            }
        }
    }

    #[test]
    fn only_a_panel_in_the_top_left_quarter_moves_them() {
        assert!(moved(2.0, true, [1300, 20, 600, 300], [1920, 1080]).is_none());
        assert!(moved(2.0, true, [20, 700, 600, 300], [1920, 1080]).is_none());
        assert!(moved(2.0, true, [0; 4], [1920, 1080]).is_none());
        assert!(moved(2.0, true, [20, 20, 600, 300], [0, 0]).is_none());
    }
}
