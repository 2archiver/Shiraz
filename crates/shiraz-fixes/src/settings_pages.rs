//! The pause menu's own pages (settings, saves) without a city behind them, for both renderers (`SHIRAZ_SETTINGS_PAGES`).
//!
//! In the pause menu the game draws the menu and nothing else: some 100 draws a frame. In its settings, opened from there, it draws the whole city again
//! behind a page that covers it, the same one every frame, for the game stands still: 2,597 draws, 98 ms a frame, 10 frames a second for as long as the
//! page was up (12-30, a GTX 1650). The page where the player saves does the same, and so does the native renderer (13,000 draws and 6.7 frames a second,
//! 5,900 and 9.6).
//!
//! The engine makes a frame of numbered stretches (the shadows, the g-buffer, the lighting, the interface ...) and records each through one function,
//! and for a menu's frame it has far fewer of them. So this learns from the pause menu which stretches a menu's frame has ([`Watch::menus`]), and while the
//! game is paused and draws the world all the same, the others are not recorded: the frame is the menu's, by the game's own measure. The world's last effects
//! and the upscaler are left out with it, as in the pause menu: what they made of the last whole frame is still there for what comes after them.
//!
//! It is for a world that stands still. Should the camera be another one than at the first look (photo mode), the whole frame is drawn for as long as
//! that pause lasts, and outside a pause nothing is ever left out. A run that ended while something was left out makes the next one leave out nothing.
//!
//! The numbers' names are Darner's (GPL-3.0-or-later); the idea and the code are Shiraz's.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

/// The stretch a frame begins with.
const BEGIN: u32 = 62;
/// A frame with one of these has the world in it: the lighting, and the g-buffer's first ones.
const WORLD: [u32; 4] = [1, 35, 65, 66];
/// A menu's frame has one of these: the interface, the front end.
const MENU: [u32; 2] = [30, 31];
/// Never left out: the radar, films, what scripts draw, the phone, the interface, the front end, what goes before, the lens, and a frame's begin and end.
/// (Not the last effects over the world, 15: their own steps share the memory of the picture they begin with, so a second time they may find another's.)
const KEPT: [u32; 10] = [2, 6, 7, 29, 30, 31, 32, 59, BEGIN, 64];

/// So many frames of a menu in a row before what they have counts: the first ones may still have some of the world's.
const SURE: u32 = 5;
/// So many whole frames of a world that stands still come first: half a second.
const STANDS: u32 = 5;

/// The byte with the reasons for a pause; the first bit is the game's own (a menu).
const REASONS: usize = 0x744_6278;
/// The camera the frame is drawn with: right, ahead, up and where it is, four numbers each of which three are used, and its angle in degrees behind them.
const CAMERA: usize = 0xA02_CF40;
const CAMERA_BYTES: usize = 0x54;
const ANGLE: usize = 20;

/// Those numbers as they stood.
type Camera = [f32; CAMERA_BYTES / 4];

/// Whether both see the same: to a thousandth of a direction, a centimetre and a twentieth of a degree.
fn same(a: &Camera, b: &Camera) -> bool {
    let near = |i: usize, by: f32| (a[i] - b[i]).abs() <= by;
    (0..12).filter(|i| i % 4 != 3).all(|i| near(i, 1e-3)) && (12..15).all(|i| near(i, 0.01)) && near(ANGLE, 0.05)
}
/// The interface's parts: a pointer to their table's owner, and the function a part of the usual kind says its state with.
const PARTS: usize = 0x999_ABD8;
const PART_STATE: usize = 0x4DF_8430;

/// Numbers below 256.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Set([u64; 4]);

impl Set {
    const fn of(all: &[u32]) -> Set {
        let (mut set, mut i) = ([0; 4], 0);
        while i < all.len() {
            set[(all[i] / 64) as usize] |= 1 << (all[i] % 64);
            i += 1;
        }
        Set(set)
    }

    fn has(self, id: u32) -> bool {
        id < 256 && self.0[(id / 64) as usize] >> (id % 64) & 1 != 0
    }

    fn any(self, other: Set) -> bool {
        (0..4).any(|i| self.0[i] & other.0[i] != 0)
    }

    fn with(self, other: Set) -> Set {
        Set(std::array::from_fn(|i| self.0[i] | other.0[i]))
    }

    fn without(self, other: Set) -> Set {
        Set(std::array::from_fn(|i| self.0[i] & !other.0[i]))
    }

    fn list(self) -> Vec<u32> {
        (0..256).filter(|&id| self.has(id)).collect()
    }
}

/// What is seen as a frame begins.
struct Now {
    /// The stretches the game asked for in the frame before.
    before: Set,
    paused: bool,
    camera: Option<Camera>,
    at: Instant,
}

#[derive(Debug, PartialEq)]
enum Said {
    /// From this frame on the stretches are left out; a whole frame took so many milliseconds.
    Begins(Set, f32),
    /// It is over: so many frames, and the milliseconds each took.
    Ends(u32, f32),
}

#[derive(Default)]
struct Watch {
    /// The stretches a menu's frame has; what the last one had is added once another one follows.
    menus: Set,
    last: Option<Set>,
    /// Frames of a menu in a row, and of the world.
    menu: u32,
    world: u32,
    /// The world's first camera in this pause, and whether it was another one since.
    camera: Option<Camera>,
    moved: bool,
    /// Since when it is as it is: the world drawn in a pause, or left out.
    since: Option<Instant>,
    leaves: bool,
    frames: u32,
}

impl Watch {
    /// A frame begins. Whether something is left out of it is in `leaves` then.
    fn begins(&mut self, now: &Now) -> Option<Said> {
        let world = now.before.any(Set::of(&WORLD));
        if world {
            (self.menu, self.last) = (0, None);
        } else if !now.paused {
            self.menu = 0;
        } else if now.before.any(Set::of(&MENU)) {
            self.menu += 1;
            if self.menu >= SURE {
                if let Some(last) = self.last.replace(now.before) {
                    self.menus = self.menus.with(last);
                }
            }
        }
        if !now.paused {
            (self.world, self.camera, self.moved) = (0, None, false);
        } else if world && self.menus != Set::default() {
            if self.world == 0 {
                self.since = Some(now.at);
            }
            self.world += 1;
            self.moved |= now.camera.is_none_or(|camera| !same(self.camera.get_or_insert(camera), &camera));
        } else {
            self.world = 0;
        }
        let leaves = self.world > STANDS && !self.moved;
        self.frames += 1;
        if leaves == self.leaves {
            return None;
        }
        let ms = self.since.map_or(0.0, |since| now.at.saturating_duration_since(since).as_secs_f32() * 1000.0);
        let whole = self.world;
        self.leaves = leaves;
        self.since = Some(now.at);
        let frames = std::mem::take(&mut self.frames);
        Some(if leaves { Said::Begins(now.before.without(self.kept()), ms / (whole.max(2) - 1) as f32) } else { Said::Ends(frames, ms / frames.max(1) as f32) })
    }

    fn rests(&self) -> bool {
        self.menu >= RESTS || self.leaves && self.frames >= RESTS
    }

    fn kept(&self) -> Set {
        self.menus.with(Set::of(&KEPT))
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The stretches asked for since the frame began.
static ASKED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// Those that are recorded while something is left out, and whether that is so now.
static STAYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static LEAVES: AtomicBool = AtomicBool::new(false);
static RESTING: AtomicBool = AtomicBool::new(false);
static PAUSED: AtomicBool = AtomicBool::new(false);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
/// There while it isn't sure yet that a frame without its city works: a game that ends meanwhile draws it the next time.
static MARK: OnceLock<PathBuf> = OnceLock::new();

/// So many frames without the city, some five seconds: longer than Windows gives a card that hangs.
const WORKS: u32 = 300;

/// A game that ends from here on doesn't end because of what was left out: it has worked for a while, it is over, or somebody asked the game to close
/// (Stop in the launcher). In 4.0 a Stop on a settings page counted as a crash, and the next start drew the city behind those pages again.
pub fn all_is_well() {
    if let Some(mark) = MARK.get() {
        let _ = std::fs::remove_file(mark);
    }
}

/// Whether the engine is to record this stretch of the frame: each time it is about to.
pub fn records(id: u32) -> bool {
    let base = BASE.load(Relaxed);
    if base == 0 || id >= 256 {
        return true;
    }
    if id == BEGIN {
        begins(base);
    }
    let (word, bit) = ((id / 64) as usize, 1 << (id % 64));
    ASKED[word].fetch_or(bit, Relaxed);
    !LEAVES.load(Acquire) || STAYS[word].load(Relaxed) & bit != 0
}

/// For one line in the log, once the world is up: what is known so far.
pub(crate) fn told() -> String {
    if BASE.load(Relaxed) == 0 {
        return "settings pages: off".into();
    }
    let watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    format!("settings pages: {} frames seen to begin, a menu's frame has {:?}", FRAMES.load(Relaxed), watch.as_ref().map_or_else(Vec::new, |watch| watch.menus.list()))
}

/// So many frames of a menu and no world: about a second.
const RESTS: u32 = 40;

/// Whether a menu has stood before a world that isn't drawn for a while: nothing but the menu is on the card's mind then.
pub fn rests() -> bool {
    RESTING.load(Relaxed)
}

/// Whether something is left out of the frames now.
pub fn leaves() -> bool {
    LEAVES.load(Relaxed)
}

/// Whether the game said it is paused when its last frame began.
pub fn paused() -> bool {
    PAUSED.load(Relaxed)
}

fn begins(base: usize) {
    FRAMES.fetch_add(1, Relaxed);
    let before = Set(std::array::from_fn(|i| ASKED[i].swap(0, Relaxed)));
    let mut byte = [0];
    let paused = crate::mem::read(base + REASONS, &mut byte) && byte[0] & 1 != 0;
    PAUSED.store(paused, Relaxed);
    let mut camera = [0; CAMERA_BYTES];
    let camera = (paused && crate::mem::read(base + CAMERA, &mut camera))
        .then(|| std::array::from_fn(|i| f32::from_le_bytes([camera[4 * i], camera[4 * i + 1], camera[4 * i + 2], camera[4 * i + 3]])));
    // (Asked only while it matters: the table is read with Windows' help.)
    let world = paused && before.any(Set::of(&WORLD));
    let parts = if world && !LEAVES.load(Relaxed) && !RESTING.load(Relaxed) { parts(base) } else { Vec::new() };
    let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    let watch = watch.get_or_insert_default();
    let now = Now { before, paused, camera, at: Instant::now() };
    let said = watch.begins(&now);
    RESTING.store(watch.rests(), Relaxed);
    if watch.leaves && watch.frames == WORKS {
        all_is_well();
    }
    if said.is_none() {
        return;
    }
    let kept = watch.kept();
    (0..4).for_each(|i| STAYS[i].store(kept.0[i], Relaxed));
    LEAVES.store(watch.leaves, Release);
    match said {
        Some(Said::Begins(out, ms)) => {
            if let Some(mark) = MARK.get() {
                let _ = std::fs::write(mark, b"");
            }
            tracing::info!(
                left_out = ?out.list(),
                menus_have = ?watch.menus.list(),
                whole_frame_ms = ms,
                pause_bits = byte[0],
                parts = ?parts.iter().map(|part| format!("{part:08x}")).collect::<Vec<_>>(),
                "settings pages: the city behind them is not drawn anew from now on (SHIRAZ_SETTINGS_PAGES)"
            );
        }
        Some(Said::Ends(frames, ms)) => {
            all_is_well();
            tracing::info!(frames, frame_ms = ms, camera_moved = watch.moved, "settings pages: over; the whole frame is drawn again");
        }
        None => {}
    }
}

/// The interface's parts of the usual kind that show, by the numbers of their names (24 at the most).
fn parts(base: usize) -> Vec<u32> {
    use crate::cars_in_view::{pointer, value, words};
    let table = || {
        let owner = pointer(base + PARTS)?;
        let (entries, count) = (pointer(owner + 0x20)?, usize::from(u16::from_le_bytes(value(owner + 0x28)?)));
        let mut table = vec![0; 16 * count.min(4096)];
        crate::mem::read(entries, &mut table).then_some(table)
    };
    let shows = |entry: &[u8]| {
        let part = usize::from_le_bytes(entry[8..16].try_into().ok()?);
        let of: [u8; 0x3B] = if part > 0x1_0000 { value(part)? } else { return None };
        let class = usize::from_le_bytes(of[..8].try_into().ok()?);
        let [shown] = words(&of[0x34..]);
        let usual = of[0x3A] == 2 && of[0x38..0x3A] == [0; 2] && (shown & 2 != 0 || shown & 1 == 0);
        (usual && pointer(class + 0x28)? == base + PART_STATE).then(|| u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]))
    };
    table().map_or_else(Vec::new, |table| table.chunks_exact(16).filter_map(shows).take(24).collect())
}

/// Before the game runs. `folder`: where a file says that something is left out, until it is sure that this works.
pub fn install(blake3_hex: &str, base: usize, folder: Option<&Path>) {
    if blake3_hex != crate::BUILD {
        return;
    }
    if !crate::switch::on_by_default("SHIRAZ_SETTINGS_PAGES") {
        tracing::info!("settings pages: with the city behind them (SHIRAZ_SETTINGS_PAGES)");
        return;
    }
    if let Some(mark) = folder.map(|folder| folder.join("settings-pages.tried")) {
        if std::fs::remove_file(&mark).is_ok() {
            tracing::warn!("settings pages: the last run ended just after the city behind them was left out: in this one it is drawn");
            return;
        }
        let _ = MARK.set(mark);
    }
    BASE.store(base, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const MENUS: Set = Set::of(&[4, 8, 30, 31, 32, 58, BEGIN, 64]);
    const CITY: Set = Set::of(&[1, 4, 8, 10, 11, 13, 15, 22, 30, 31, 32, 58, BEGIN, 64, 65, 66, 200]);

    /// `n` frames; what was said on the way.
    struct Game {
        watch: Watch,
        at: Instant,
        ms: u64,
    }

    impl Game {
        fn new() -> Game {
            Game { watch: Watch::default(), at: Instant::now(), ms: 100 }
        }

        fn frames(&mut self, n: u32, before: Set, paused: bool, camera: f32) -> Vec<Said> {
            (0..n)
                .filter_map(|_| {
                    self.at += Duration::from_millis(self.ms);
                    self.watch.begins(&Now { before, paused, camera: Some([camera; CAMERA_BYTES / 4]), at: self.at })
                })
                .collect()
        }
    }

    #[test]
    fn the_city_goes_from_behind_the_settings_and_comes_back() {
        let mut game = Game::new();
        assert!(game.frames(50, CITY, false, 1.0).is_empty(), "play");
        assert!(game.frames(3, CITY, true, 1.0).is_empty(), "the first frames of a pause");
        assert!(game.frames(30, MENUS, true, 1.0).is_empty(), "the pause menu");
        assert_eq!(game.watch.menus, MENUS);
        assert!(!game.watch.rests(), "a menu that came just now");
        let said = game.frames(10, CITY, true, 1.0);
        let [Said::Begins(out, ms)] = said[..] else { panic!("{said:?}") };
        assert_eq!(out.list(), [1, 10, 11, 13, 15, 22, 65, 66, 200]);
        assert!((99.0..101.0).contains(&ms), "{ms}");
        assert!(game.watch.leaves);
        // Page up, page down: the game asks for the city all the while.
        game.ms = 17;
        assert!(game.frames(500, CITY, true, 1.0).is_empty() && game.watch.leaves && game.watch.rests());
        // Back to the pause menu, whose frames have all they had; and to the settings again.
        let said = game.frames(20, MENUS, true, 1.0);
        assert!(matches!(said[..], [Said::Ends(frames, ms)] if frames > 500 && (16.0..18.0).contains(&ms)), "{said:?}");
        assert!(matches!(game.frames(10, CITY, true, 1.0)[..], [Said::Begins(..)]));
        // Out into the world at once: the first frame without a pause is whole.
        assert!(matches!(game.frames(1, CITY, false, 1.0)[..], [Said::Ends(..)]));
        assert!(!game.watch.leaves && !game.watch.rests());
        assert!(game.frames(200, CITY, false, 1.0).is_empty(), "never in play, whatever shows");
    }

    #[test]
    fn a_camera_that_moves_has_the_whole_frame_for_that_pause() {
        let mut game = Game::new();
        game.frames(30, MENUS, true, 1.0);
        assert!(matches!(game.frames(15, CITY, true, 1.0)[..], [Said::Begins(..)]));
        assert!(matches!(game.frames(1, CITY, true, 2.0)[..], [Said::Ends(..)]), "at once");
        assert!(game.frames(500, CITY, true, 2.0).is_empty());
        // Another pause.
        game.frames(5, CITY, false, 2.0);
        game.frames(30, MENUS, true, 2.0);
        assert!(matches!(game.frames(30, CITY, true, 2.0)[..], [Said::Begins(..)]));
    }

    #[test]
    fn a_camera_that_only_trembles_stands_still() {
        let one = [1.0; CAMERA_BYTES / 4];
        let with = |i: usize, by: f32| std::array::from_fn(|n| if n == i { 1.0 + by } else { 1.0 });
        assert!(same(&one, &with(12, 0.005)) && same(&one, &with(3, 9.0)) && same(&one, &with(17, 9.0)));
        assert!(!same(&one, &with(13, 0.02)) && !same(&one, &with(4, 0.01)) && !same(&one, &with(ANGLE, 1.0)) && !same(&one, &with(0, f32::NAN)));
    }

    #[test]
    fn nothing_is_left_out_before_a_menu_was_seen() {
        let mut game = Game::new();
        assert!(game.frames(500, CITY, true, 1.0).is_empty());
        // Four frames are not enough to know one by, and the last before the city comes back does not count.
        game.frames(4, MENUS, true, 1.0);
        assert!(game.frames(500, CITY, true, 1.0).is_empty());
        game.frames(9, MENUS, true, 1.0);
        game.frames(1, MENUS.with(Set::of(&[13, 22])), true, 1.0);
        game.frames(10, CITY, true, 1.0);
        assert_eq!(game.watch.menus, MENUS);
        assert!(game.watch.leaves && !game.watch.kept().has(22) && game.watch.kept().has(29));
    }

    #[test]
    fn a_game_that_is_asked_to_close_leaves_no_mark() {
        let mark = std::env::temp_dir().join(format!("settings-pages-{}.tried", std::process::id()));
        std::fs::write(&mark, b"").unwrap();
        assert!(MARK.set(mark.clone()).is_ok(), "no other test has one");
        all_is_well();
        assert!(!mark.exists());
        all_is_well();
    }

    #[test]
    fn without_a_program_everything_is_recorded() {
        assert!((0..300).all(records) && !leaves());
    }
}
