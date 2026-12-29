//! Shiraz 3.9: more frames in the game's menus, for both renderers.
//!
//! The game makes 30 frames a second, the console's number, and its menus have the same limit: 30 with the card a quarter busy (12-29, a GTX 1650). So
//! while one of its menus is up, the start menu, the pause menu with its map, saves and settings, the limit in the game's own settings is [`RATE`], and
//! its own again as soon as the menu goes. It is the number the F10 menu's frame limit writes, by the game's own way of changing it: the length
//! of a frame and the least step of its clock both follow it, so nothing in a menu runs faster than it should. In play nothing changes.
//!
//! Not where the player chose a limit himself, and not while the game loads: then the drive and the processor are wanted elsewhere.
use std::time::{Duration, Instant};

/// Frames a second while a menu is up.
pub const RATE: u32 = 60;

/// That, or what `SHIRAZ_MENU_RATE` says instead; none: menus have the game's own limit (`SHIRAZ_MENU_RATE=0`).
pub fn rate() -> Option<u32> {
    static ASKED: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| asked(std::env::var("SHIRAZ_MENU_RATE").ok().as_deref()))
}

fn asked(text: Option<&str>) -> Option<u32> {
    match text.map(str::trim) {
        Some(off) if off == "0" || off.eq_ignore_ascii_case("off") => None,
        Some(n) => Some(n.parse().ok().filter(|n| (30..=120).contains(n)).unwrap_or(RATE)),
        None => Some(RATE),
    }
}

/// The limit while a menu is up, where the game's own is `own`; none: its own does.
pub fn over(own: f64) -> Option<f64> {
    rate().map(f64::from).filter(|&menus| own > 0.0 && own < menus)
}

/// How often a renderer looks which screen is up.
pub const LOOK: Duration = Duration::from_millis(50);
/// A menu is up for so long before the limit changes: the game pauses for a moment now and then.
const COMES: Duration = Duration::from_millis(200);
/// The start menu is told from loading by the reads that wait: hardly any for so long.
const QUIET: Duration = Duration::from_secs(1);
/// So many reads and more are loading.
pub const LOADS: usize = 32;

/// Follows which screen is up.
#[derive(Default)]
pub struct Watch {
    on: bool,
    /// Since when a menu is up, and since when next to nothing is read.
    up: Option<Instant>,
    quiet: Option<Instant>,
}

/// Whether this screen is a menu; none for the one there is while the game has no player: the start menu, or loading.
fn menu(screen: &str) -> Option<bool> {
    match screen {
        "frontend" | "user_pause" | "menu_pause" | "sys_pause" | "pause_menu" | "map" => Some(true),
        "no_local_player" => None,
        // (Behind a shop's menu or a question the world goes on.)
        _ => Some(false),
    }
}

impl Watch {
    /// A look: the name of the game's screen that stands in the world's place, if any ([`menu`] knows them), and how many reads of its files wait.
    /// `Some`: from now on the menus' limit counts, or the game's own again.
    pub fn look(&mut self, screen: Option<&str>, reads: usize, now: Instant) -> Option<bool> {
        self.quiet = if reads < LOADS { self.quiet.or(Some(now)) } else { None };
        let quiet = self.quiet.is_some_and(|since| now.saturating_duration_since(since) >= QUIET);
        let up = match screen.map(menu) {
            // (While the game loads a save it pauses too, and the reads pile up.)
            Some(Some(true)) => self.on || reads < LOADS,
            Some(None) => quiet,
            Some(Some(false)) | None => false,
        };
        self.up = if up { self.up.or(Some(now)) } else { None };
        let on = self.up.is_some_and(|since| now.saturating_duration_since(since) >= COMES);
        (std::mem::replace(&mut self.on, on) != on).then_some(on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes through screens, each up for so many milliseconds with so many reads waiting: when the limit changed, and to what.
    fn through(screens: &[(Option<&str>, u64, usize)]) -> Vec<(u64, bool)> {
        let (mut watch, began, mut at) = (Watch::default(), Instant::now(), 0);
        let mut changes = Vec::new();
        for &(screen, time, reads) in screens {
            for _ in 0..time / 50 {
                changes.extend(watch.look(screen, reads, began + Duration::from_millis(at)).map(|on| (at, on)));
                at += 50;
            }
        }
        changes
    }

    #[test]
    fn the_variable_says_another_rate_or_none() {
        assert_eq!([None, Some("0"), Some(" off "), Some("90"), Some("5000"), Some("x")].map(asked), [Some(60), None, None, Some(90), Some(60), Some(60)]);
    }

    #[test]
    fn a_menu_has_more_frames_and_play_has_the_games_own_at_once() {
        for menu in ["frontend", "user_pause", "menu_pause", "sys_pause", "pause_menu", "map"] {
            assert_eq!(through(&[(None, 1000, 5), (Some(menu), 3000, 0), (None, 1000, 0)]), [(1200, true), (4000, false)], "{menu}");
        }
        // From the pause menu to the map and back is one menu.
        assert_eq!(through(&[(Some("sys_pause"), 500, 0), (Some("map"), 5000, 0), (Some("pause_menu"), 500, 0), (None, 50, 0)]), [(200, true), (6000, false)]);
    }

    #[test]
    fn a_moment_s_pause_and_what_goes_on_in_the_world_change_nothing() {
        assert!(through(&[(None, 500, 0), (Some("sys_pause"), 150, 0), (None, 500, 0)]).is_empty());
        for screen in ["shop_menu", "extra_pause", "modal"] {
            assert!(through(&[(Some(screen), 5000, 0)]).is_empty(), "{screen}");
        }
    }

    #[test]
    fn the_start_menu_is_a_menu_and_loading_is_not() {
        // Loading, then the start menu, then a save that loads.
        let all = [(Some("no_local_player"), 10_000, 400), (Some("no_local_player"), 20_000, 3), (Some("no_local_player"), 60_000, 900), (None, 1000, 900)];
        assert_eq!(through(&all), [(11_200, true), (30_000, false)]);
        // A pause while a save loads is no menu; one the player makes while the world still loads is, and stays one.
        assert!(through(&[(None, 1000, 1500), (Some("sys_pause"), 30_000, 1400), (None, 1000, 100)]).is_empty());
        assert_eq!(through(&[(Some("sys_pause"), 1000, 0), (Some("sys_pause"), 5000, 700), (None, 50, 0)]), [(200, true), (6000, false)]);
    }
}
