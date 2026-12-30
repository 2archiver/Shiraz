//! Shiraz 3.9: the pause menu opens with the first press, for both renderers (`SHIRAZ_MENU_BUTTON`).
//!
//! Seen on every program that plays this build, on a hard disk: Menu is pressed, the game pauses and blurs its picture, and after some five seconds it
//! goes on as if nothing had been. So:
//!
//! - From the press on until the menu is up, what the game asks its files for goes before what it had asked for already ([`opening`]): at that
//!   moment there can be 2,000 reads of the city's in line.
//! - A second press on that way sends the game back to the world, and whoever sees nothing happen presses again. So Menu does nothing for three
//!   seconds then; B goes back as ever.
//! - If the game goes on by itself, without the player having pressed anything more, the button is pressed for him once more.
//! - The log has a line for each press: when the game paused, when the menu was up, and what ended it.
//!
//! The game also stops the world by itself, for its files alone ([`crate::menus::waits_for_drive`]), and a first look at the logs took those stops for
//! menus that never came. They are none, and nothing is pressed because of one.
//!
//! The menu is up once the game draws far less than it did in the world. (3.9 asked the menu's page, and it never said a word: every menu counted as on
//! its way for ten seconds, and Menu did not close it for eight.)
//!
//! What 3.9 made of it on a full street (12-30, a GTX 1650 laptop, 1,400 reads waiting): the game gives a menu ten seconds to come, and after those it
//! was pressed for the player twice more, with his own presses kept from the game. One press cost him half a minute of blur. So now it is once, and
//! three seconds. While the picture is only blurred, with nothing of a menu on it, the game draws some 50 things, which counts as no menu yet
//! ([`BLURRED`]).

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Bytes that are not 0 while the game is paused, one with the reasons for it as bits, one that is not 0 while the start menu is up, and the pointer to
/// the player.
const PAUSES: [usize; 2] = [0xABB_E2E0, 0xABB_E2E1];
const REASONS: usize = 0x744_6278;
const START_MENU: usize = 0x984_8C01;
const PLAYER: usize = 0xAB5_6E38;

/// A press more counts for nothing within this, or until the menu is up; before the game has paused, within the second.
const DEAF: Duration = Duration::from_secs(3);
const TWICE: Duration = Duration::from_millis(700);
/// The menu has less than this share of the world's draws, where the world has so many (in the logs 1,500 to 6,000, and the menu about 95). Where it has
/// hardly any, the menu is up when the game has been paused for so long.
const SHARE: f32 = 0.5;
/// The draws of the blurred picture alone (49 to 52 in Native; a menu has 90 to 130 in both renderers).
const BLURRED: std::ops::RangeInclusive<u32> = 30..=75;
const WORLD: u32 = 250;
const SOON: Duration = Duration::from_millis(800);
/// The game takes the button within this, or does not (on the phone, in some scenes).
const TAKES: Duration = Duration::from_secs(3);
/// It is given up on after so long: whatever ends it then is not what this is about.
const LONG: Duration = Duration::from_secs(20);
/// The world is back for so long before the button is pressed again, which is held for so long.
const BACK: Duration = Duration::from_millis(200);
const HOLD: Duration = Duration::from_millis(120);
const AGAIN: u32 = 1;

/// What a frame has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// Whether the Menu button (or its key) is held, on a pad or a keyboard, and whether it is on a pad.
    pub menu: bool,
    pub on_a_pad: bool,
    /// Every other button and key that is held, as bits; which is which does not matter.
    pub others: u64,
}

/// [`Frame::others`]: a pad's buttons and keys.
pub fn others(buttons: u32, keys: impl Iterator<Item = u8>) -> u64 {
    keys.fold(u64::from(buttons), |all, key| all | 1 << (32 + key % 32))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    /// He pressed something, or the page was there for long.
    Player,
    /// The menu never came, or went by itself.
    Itself,
    /// The game never paused.
    NotTaken,
}

/// A press and what came of it, in milliseconds from it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Told {
    paused: Option<u64>,
    page: Option<u64>,
    ended: u64,
    end: End,
    /// The button is pressed again for him.
    again: bool,
    /// What was read for it, and the draws of its last frame.
    reads: u64,
    draws: u32,
}

/// What [`frame`] says of the Menu button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Does {
    /// It is held for the player.
    pub press: bool,
    /// The player's own press is kept from the game.
    pub keep: bool,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    at: Instant,
    /// The world's draws a frame at the press.
    draws: u32,
    on_a_pad: bool,
    paused: Option<Instant>,
    page: Option<Instant>,
    /// The player pressed something since.
    more: bool,
    /// So many times it was pressed for him before.
    times: u32,
    /// The reads that had begun at the press.
    reads: u64,
}

#[derive(Debug, Default)]
struct Button {
    was: Frame,
    press: Option<Press>,
    /// To press again, from when on; so many times with it.
    again: Option<(Instant, u32)>,
    /// A press that the game does not hear of is still held.
    kept: bool,
}

/// What the game does.
#[derive(Clone, Copy, Debug, Default)]
struct Game {
    paused: bool,
    /// There is a player, and no start menu.
    plays: bool,
    /// The draws of the last frame.
    draws: u32,
    /// The reads that have begun since the start.
    reads: u64,
}

impl Button {
    /// What becomes of the button, and a press that is over.
    fn look(&mut self, frame: Frame, game: Game, now: Instant) -> (Does, Option<Told>) {
        let up = |press: &Press| match press.paused {
            _ if !game.paused => false,
            None => false,
            Some(since) if press.draws < WORLD => now.saturating_duration_since(since) >= SOON,
            Some(_) => (game.draws as f32) < press.draws as f32 * SHARE && !BLURRED.contains(&game.draws),
        };
        let mut pressed = frame.menu && !self.was.menu;
        self.kept &= frame.menu;
        if pressed && let Some(press) = &self.press {
            let since = now.saturating_duration_since(press.at);
            if since < if game.paused { DEAF } else { TWICE } && !up(press) && press.page.is_none() {
                (self.kept, pressed) = (true, false);
            }
        }
        let page = self.press.as_ref().is_some_and(up);
        let (press, told) = self.follow(frame, pressed, game, page, now);
        (Does { press, keep: self.kept }, told)
    }

    fn follow(&mut self, frame: Frame, pressed: bool, game: Game, page: bool, now: Instant) -> (bool, Option<Told>) {
        let Game { paused, plays, draws, reads } = game;
        let other = frame.others & !self.was.others != 0;
        self.was = frame;
        let mut hold = false;
        if let Some((from, times)) = self.again {
            if pressed || other || paused || !plays {
                // (He does it himself, or something else came.)
                self.again = None;
            } else if now >= from {
                self.again = None;
                self.press = Some(Press { at: now, draws, on_a_pad: true, paused: None, page: None, more: false, times, reads });
                return (true, None);
            }
        }
        if let Some(press) = &mut self.press {
            hold = press.times > 0 && press.paused.is_none() && now.saturating_duration_since(press.at) < HOLD;
            press.more |= pressed || other;
            if paused {
                press.paused.get_or_insert(now);
            }
            if page && press.paused.is_some() {
                press.page.get_or_insert(now);
            }
            let press = *press;
            let ms = |at: Instant| u64::try_from(at.saturating_duration_since(press.at).as_millis()).unwrap_or(u64::MAX);
            let over = match press.paused {
                None => (now.saturating_duration_since(press.at) >= TAKES).then_some(End::NotTaken),
                Some(_) if paused => None,
                Some(_) => {
                    // (With a mouse "resume" can be pressed, which is not to be seen here: so once the page was there, only a pad's press counts.)
                    let long = now.saturating_duration_since(press.at) >= LONG;
                    let his = press.more || long || (press.page.is_some() && !press.on_a_pad);
                    Some(if his { End::Player } else { End::Itself })
                }
            };
            let Some(end) = over else { return (hold, None) };
            self.press = None;
            let again = end == End::Itself && press.times < AGAIN && plays;
            if again {
                self.again = Some((now + BACK, press.times + 1));
            }
            return (false, Some(Told { paused: press.paused.map(ms), page: press.page.map(ms), ended: ms(now), end, again, reads: reads.saturating_sub(press.reads), draws }));
        }
        if pressed && !paused && plays {
            self.press = Some(Press { at: now, draws, on_a_pad: frame.on_a_pad, paused: None, page: None, more: false, times: 0, reads });
        }
        (hold, None)
    }

    /// The menu is on its way since then.
    fn opening(&self) -> Option<Instant> {
        self.press.filter(|press| press.page.is_none()).map(|press| press.at)
    }
}

/// How many things were drawn on the way to the menu, so that the log can tell a menu with few of them from the blurred picture alone: 4.0's lines had it
/// open after 3.6 seconds twice, where a page of some 60 things may have been up long before.
#[derive(Debug, Default)]
struct Way {
    of: Option<Instant>,
    /// Milliseconds from the press, and the draws from then on.
    steps: Vec<(u64, u32)>,
}

impl Way {
    const MOST: usize = 14;

    /// `at`: the press that goes on.
    fn look(&mut self, at: Option<Instant>, draws: u32, now: Instant) {
        let Some(at) = at else { return };
        if self.of != Some(at) {
            *self = Way { of: Some(at), steps: Vec::new() };
        }
        let other = self.steps.last().is_none_or(|&(_, was)| was.abs_diff(draws) > (was / 10).max(5));
        if other && self.steps.len() < Self::MOST {
            self.steps.push((u64::try_from(now.saturating_duration_since(at).as_millis()).unwrap_or(u64::MAX), draws));
        }
    }

    fn told(&self) -> String {
        self.steps.iter().map(|(ms, draws)| format!("{ms}:{draws}")).collect::<Vec<_>>().join(" ")
    }
}

static WAY: Mutex<Way> = Mutex::new(Way { of: None, steps: Vec::new() });
static BASE: AtomicUsize = AtomicUsize::new(0);
static BUTTON: Mutex<Button> = Mutex::new(Button { was: Frame { menu: false, on_a_pad: false, others: 0 }, press: None, again: None, kept: false });
/// The draws of the last frame.
static DRAWS: AtomicU32 = AtomicU32::new(0);
/// The frames there were.
static FRAMES: AtomicU32 = AtomicU32::new(0);
/// Since when the menu is on its way, in milliseconds from [`since`] and one more; 0: it is not.
static OPENING: AtomicU64 = AtomicU64::new(0);

fn since() -> Instant {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    *BEGAN.get_or_init(Instant::now)
}

/// When Menu was pressed, while its page is not there yet: what the game asks for since then goes first. (For ten seconds at the most.)
pub fn opening() -> Option<Instant> {
    let ms = OPENING.load(Relaxed).checked_sub(1)?;
    let at = since() + Duration::from_millis(ms);
    (at.elapsed() < Duration::from_secs(10)).then_some(at)
}

/// A frame of so many draws is over.
pub fn drawn(draws: u32) {
    DRAWS.store(draws, Relaxed);
    FRAMES.fetch_add(1, Relaxed);
}

pub(crate) fn frames() -> u32 {
    FRAMES.load(Relaxed)
}

/// Once for each time the game reads the pads, on the thread it does.
pub fn frame(frame: Frame) -> Does {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return Does::default();
    }
    // SAFETY: bytes of the game's image, of the build they are known in (`install`).
    let (paused, plays) = unsafe {
        let byte = |at: usize| ((base + at) as *const u8).read_volatile();
        let player = ((base + PLAYER) as *const u64).read_volatile();
        let reasons = byte(REASONS);
        let paused = PAUSES.into_iter().any(|at| byte(at) != 0) || (reasons != 0 && !super::menus::waits_for_drive(reasons));
        // (In the settings the game is not paused, and Menu opens none.)
        (paused, byte(START_MENU) == 0 && player != 0 && !super::look::a_page_is_up())
    };
    let reads = super::reads::waiting();
    let game = Game { paused, plays, draws: DRAWS.load(Relaxed), reads: super::reads::begun() };
    let (does, told, opening, press) = {
        let mut button = BUTTON.lock().unwrap_or_else(PoisonError::into_inner);
        let (does, told) = button.look(frame, game, Instant::now());
        (does, told, button.opening(), button.press.map(|press| press.at))
    };
    let mut way = WAY.lock().unwrap_or_else(PoisonError::into_inner);
    way.look(press, game.draws, Instant::now());
    OPENING.store(opening.map_or(0, |at| u64::try_from(at.saturating_duration_since(since()).as_millis()).unwrap_or(0) + 1), Relaxed);
    if let Some(Told { paused, page, ended, end, again, reads: read, draws }) = told {
        let end = match end {
            End::Player => "the player went back, or it was open for long",
            End::Itself if page.is_some() => "the game went on by itself with the menu up",
            End::Itself => "the game went on by itself: the menu never came",
            End::NotTaken => "the game did not pause",
        };
        tracing::info!(paused_ms = paused, menu_ms = page, ended_ms = ended, end, pressed_again = again, reads = read, reads_waiting = reads, draws, drawn_on_the_way = way.told(), "menu button: pressed");
    }
    does
}

/// Before the game runs.
pub fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != super::BUILD || !super::switch::on_by_default("SHIRAZ_MENU_BUTTON") {
        tracing::info!("menu button: as the game has it (SHIRAZ_MENU_BUTTON)");
        return;
    }
    let _ = since();
    BASE.store(base, Relaxed);
    tracing::info!("menu button: each press is followed until the menu is up, and pressed again where it does not come (SHIRAZ_MENU_BUTTON)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_to_the_menu_is_written_down_in_steps() {
        let at = Instant::now();
        let mut way = Way::default();
        for (ms, draws) in [(0, 4000), (16, 4010), (200, 52), (216, 50), (3400, 63), (3416, 64), (3500, 95)] {
            way.look(Some(at), draws, at + Duration::from_millis(ms));
        }
        way.look(None, 5000, at + Duration::from_secs(9));
        assert_eq!(way.told(), "0:4000 200:52 3400:63 3500:95");
        // Another press has a way of its own, and none is endless.
        let next = at + Duration::from_secs(20);
        (0..100).for_each(|n| way.look(Some(next), n * 100, next + Duration::from_millis(n.into())));
        assert_eq!(way.steps.len(), Way::MOST);
        assert!(way.told().starts_with("0:0 1:100"));
    }

    const NONE: Frame = Frame { menu: false, on_a_pad: false, others: 0 };
    const MENU: Frame = Frame { menu: true, on_a_pad: true, others: 0 };

    /// The world's.
    const DRAWN: u32 = 3000;

    /// Frames of 50 ms: what is held, whether the game is paused and whether the menu is drawn. When the button was pressed for the player (its
    /// first frame), and what was told.
    fn through(parts: &[(Frame, bool, bool, u64)]) -> (Vec<u64>, Vec<Told>) {
        let (mut button, began, mut at) = (Button::default(), Instant::now(), 0);
        let (mut held, mut presses, mut told) = (false, Vec::new(), Vec::new());
        for &(frame, paused, page, ms) in parts {
            for _ in 0..ms / 50 {
                let game = Game { paused, plays: true, draws: if page { 95 } else if paused { 51 } else { 3000 }, reads: 0 };
                let (does, said) = button.look(frame, game, began + Duration::from_millis(at));
                if does.press && !held {
                    presses.push(at);
                }
                held = does.press;
                told.extend(said);
                at += 50;
            }
        }
        (presses, told)
    }

    #[test]
    fn a_menu_that_comes_is_left_alone() {
        let back = Frame { others: 2, ..NONE };
        let (presses, told) =
            through(&[(NONE, false, false, 500), (MENU, false, false, 100), (NONE, true, false, 400), (NONE, true, true, 9000), (back, true, true, 100), (NONE, false, false, 5000)]);
        assert!(presses.is_empty());
        assert_eq!(told, [Told { paused: Some(100), page: Some(500), ended: 9600, end: End::Player, again: false, reads: 0, draws: DRAWN }]);
    }

    #[test]
    fn one_that_never_comes_is_asked_for_again() {
        // As it was seen: a press, five seconds of blur, and the game goes on. The second time it comes.
        let (presses, told) = through(&[(MENU, false, false, 100), (NONE, true, false, 5000), (NONE, false, false, 300), (NONE, true, false, 300), (NONE, true, true, 30_000), (NONE, false, false, 1000)]);
        assert_eq!(presses, [5300]);
        assert_eq!(told[0], Told { paused: Some(100), page: None, ended: 5100, end: End::Itself, again: true, reads: 0, draws: DRAWN });
        assert_eq!((told.len(), told[1].page, told[1].end), (2, Some(400), End::Player));
    }

    #[test]
    fn it_is_not_asked_for_for_ever() {
        let once = [(NONE, true, false, 3000), (NONE, false, false, 400)];
        let parts: Vec<_> = [(MENU, false, false, 100)].into_iter().chain(once).chain(once).chain(once).chain([(NONE, false, false, 5000)]).collect();
        let (presses, told) = through(&parts);
        assert_eq!((presses.len(), told.len()), (AGAIN as usize, 1 + AGAIN as usize));
        assert!(!told[1].again);
    }

    #[test]
    fn who_goes_back_himself_is_not_sent_into_the_menu() {
        // He presses B while it is on its way.
        let back = Frame { others: 2, ..NONE };
        let (presses, told) = through(&[(MENU, false, false, 100), (NONE, true, false, 2000), (back, true, false, 100), (NONE, false, false, 5000)]);
        assert!(presses.is_empty() && told[0].end == End::Player);
        // A key's press, and "resume" with the mouse.
        let key = Frame { on_a_pad: false, ..MENU };
        let (presses, told) = through(&[(key, false, false, 100), (NONE, true, true, 3000), (NONE, false, false, 5000)]);
        assert!(presses.is_empty() && told[0].end == End::Player);
        // And whoever does something as soon as the world is back has gone on.
        let (presses, _) = through(&[(MENU, false, false, 100), (NONE, true, false, 5000), (NONE, false, false, 100), (Frame { others: 1, ..NONE }, false, false, 3000)]);
        assert!(presses.is_empty());
    }

    #[test]
    fn a_press_the_game_does_not_take_is_told_and_no_more() {
        let (presses, told) = through(&[(MENU, false, false, 100), (NONE, false, false, 6000)]);
        assert!(presses.is_empty());
        assert_eq!(told, [Told { paused: None, page: None, ended: 3000, end: End::NotTaken, again: false, reads: 0, draws: DRAWN }]);
        assert!(through(&[(NONE, true, false, 500), (MENU, true, true, 100), (NONE, false, false, 5000)]).1.is_empty(), "that closes one");
    }

    const WORLDS: Game = Game { paused: false, plays: true, draws: 3000, reads: 0 };

    #[test]
    fn it_is_on_its_way_until_the_world_is_no_longer_drawn() {
        let (mut button, now) = (Button::default(), Instant::now());
        assert_eq!(button.opening(), None);
        button.look(MENU, WORLDS, now);
        assert_eq!(button.opening(), Some(now));
        button.look(NONE, Game { paused: true, ..WORLDS }, now + BACK);
        button.look(NONE, Game { paused: true, draws: 2900, ..WORLDS }, now + BACK * 2);
        assert_eq!(button.opening(), Some(now), "it is paused, and the world is still drawn");
        button.look(NONE, Game { paused: true, draws: 51, ..WORLDS }, now + BACK * 3);
        assert_eq!(button.opening(), Some(now), "the picture is blurred, and nothing is on it");
        button.look(NONE, Game { paused: true, draws: 95, ..WORLDS }, now + BACK * 4);
        assert_eq!(button.opening(), None);
        // In a room with next to nothing in it time says it.
        let (mut button, room) = (Button::default(), Game { draws: 120, ..WORLDS });
        button.look(MENU, room, now);
        button.look(NONE, Game { paused: true, ..room }, now + BACK);
        button.look(NONE, Game { paused: true, ..room }, now + BACK * 2);
        assert_eq!(button.opening(), Some(now));
        button.look(NONE, Game { paused: true, ..room }, now + BACK + SOON);
        assert_eq!(button.opening(), None);
    }

    #[test]
    fn a_second_press_does_not_send_him_back() {
        let (mut button, now) = (Button::default(), Instant::now());
        let mut at = |ms: u64, frame: Frame, game: Game| button.look(frame, game, now + Duration::from_millis(ms)).0.keep;
        let (paused, up) = (Game { paused: true, ..WORLDS }, Game { paused: true, draws: 95, ..WORLDS });
        assert!(!at(0, MENU, WORLDS) && !at(100, MENU, WORLDS), "the first is the game's for as long as it is held");
        assert!(!at(200, NONE, WORLDS) && at(300, MENU, WORLDS) && !at(400, NONE, paused));
        assert!(at(500, MENU, paused) && at(600, MENU, up), "until he lets go of it");
        assert!(!at(700, NONE, up) && !at(800, MENU, up), "that closes the menu, however soon it is");
        // A menu that never comes does not keep the button for ever; nor does a game that does not pause.
        let mut button = Button::default();
        let mut at = |ms: u64, frame: Frame, game: Game| button.look(frame, game, now + Duration::from_millis(ms)).0.keep;
        assert!(!at(0, MENU, WORLDS) && !at(100, NONE, paused) && at(2900, MENU, paused) && !at(3000, NONE, paused) && !at(3100, MENU, paused));
        let mut button = Button::default();
        let mut at = |ms: u64, frame: Frame, game: Game| button.look(frame, game, now + Duration::from_millis(ms)).0.keep;
        assert!(!at(0, MENU, WORLDS) && !at(100, NONE, WORLDS) && !at(900, MENU, WORLDS));
    }
}
