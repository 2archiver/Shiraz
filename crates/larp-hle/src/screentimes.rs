//! Shiraz 2.6: screen times, for the log. Which of the title's screens is up
//! (the world, a scripted or cutscene camera, the pause menu, the map, a
//! loading stretch), read 20 times a second from the title's own globals,
//! and a line each time it changes: what came before and how long it lasted,
//! how many frames the title showed in it and the longest time between two,
//! and the game's streaming reads waiting at the change. A pause menu or map
//! that is slow to show reads as few frames and a long frame there, and the
//! reads waiting say whether it waited on the disk.
//!
//! A cutscene that cuts to the gameplay camera for a moment and back gets a
//! line of its own: the gameplay camera's time between the two scripted
//! stretches, when it is under [`CUT_AWAY_MS`].
//!
//! The scripted camera is the title's camera director in charge not being
//! its gameplay director (the same two globals the vehicle controls read):
//! cutscenes, scripted shots and the car's cinematic view all count. The map
//! is told apart from the pause menu only when the map hooks are in (mouse
//! and keyboard with native aim); otherwise the map reads as the pause menu.
//!
//! Only for build 1.0.2.1. It only reads: nothing in the game changes.
//! `SHIRAZ_SCREEN_TIMES=0` turns it off.

use std::time::{Duration, Instant};

use crate::vehicle::{
    CAM_DOMINANT_DIRECTOR, CAM_GAMEPLAY_DIRECTOR, LOCAL_PLAYER, MENU_PAUSE, SYS_PAUSE, UI_FRONTEND_ACTIVE, USER_PAUSE,
    ptr_ok,
};

/// How often the screen is read.
const EVERY: Duration = Duration::from_millis(50);
/// A gameplay camera stretch between two scripted ones shorter than this is
/// a cut-away.
const CUT_AWAY_MS: u64 = 3_000;
/// Most lines in a minute; past it one note, then quiet to the minute's end.
const MOST_PER_MINUTE: u32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    World,
    ScriptedCamera,
    PauseMenu,
    Map,
    SystemPause,
    Frontend,
    Loading,
}

impl Screen {
    fn name(self) -> &'static str {
        match self {
            Screen::World => "world",
            Screen::ScriptedCamera => "scripted_camera",
            Screen::PauseMenu => "pause_menu",
            Screen::Map => "map",
            Screen::SystemPause => "system_pause",
            Screen::Frontend => "frontend",
            Screen::Loading => "loading",
        }
    }
}

/// What the title's globals say, as read.
#[derive(Clone, Copy, Default)]
struct Globals {
    frontend: bool,
    player: bool,
    map: bool,
    sys_pause: bool,
    pause: bool,
    dominant: u64,
    gameplay: u64,
}

fn screen_of(g: Globals) -> Screen {
    if g.frontend {
        Screen::Frontend
    } else if !g.player {
        Screen::Loading
    } else if g.map {
        Screen::Map
    } else if g.pause {
        // Shiraz 2.7: before the system pause, which the game also sets with its pause menu
        // (the 2.6 log had 46 system pauses and no pause menu).
        Screen::PauseMenu
    } else if g.sys_pause {
        Screen::SystemPause
    } else if ptr_ok(g.dominant) && ptr_ok(g.gameplay) && g.dominant != g.gameplay {
        Screen::ScriptedCamera
    } else {
        Screen::World
    }
}

/// # Safety
/// `base` is the mapped title image of build 1.0.2.1.
unsafe fn read(base: usize) -> Globals {
    // SAFETY: `.data` globals of the image (the caller); read only.
    unsafe {
        let byte = |rva: usize| ((base + rva) as *const u8).read_volatile();
        let qword = |rva: usize| ((base + rva) as *const u64).read_unaligned();
        Globals {
            frontend: byte(UI_FRONTEND_ACTIVE) != 0,
            player: qword(LOCAL_PLAYER) != 0,
            map: crate::mouselook::map_active(),
            sys_pause: byte(SYS_PAUSE) != 0,
            pause: byte(USER_PAUSE) != 0 || byte(MENU_PAUSE) != 0,
            dominant: qword(CAM_DOMINANT_DIRECTOR),
            gameplay: qword(CAM_GAMEPLAY_DIRECTOR),
        }
    }
}

fn switched_on(asked: Option<&str>) -> bool {
    !asked.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

/// Starts the screen times for the image `blake3_hex` at `base`, if it is
/// build 1.0.2.1 and the switch is on. Call before the title runs.
pub fn install_for(blake3_hex: &str, base: usize) {
    if !switched_on(std::env::var("SHIRAZ_SCREEN_TIMES").ok().as_deref()) {
        tracing::info!("screen times: off (SHIRAZ_SCREEN_TIMES=0)");
        return;
    }
    if blake3_hex != crate::mouselook::BUILD || base == 0 {
        tracing::info!("screen times: not for this build");
        return;
    }
    let started = std::thread::Builder::new().name("shiraz-screen-times".into()).spawn(move || watch(base));
    match started {
        Ok(_) => tracing::info!(
            "screen times: a line each time the screen changes (world, scripted camera, pause menu, map, loading), \
             with its frames and the streaming reads waiting (SHIRAZ_SCREEN_TIMES=0 turns it off)"
        ),
        Err(e) => tracing::warn!("screen times: not started: {e}"),
    }
}

/// What the watch keeps between reads.
struct Watch {
    screen: Screen,
    since: Instant,
    /// When a scripted camera stretch last ended (to the gameplay camera).
    scripted_ended: Option<Instant>,
    minute: Instant,
    lines: u32,
}

/// The line for a change from `was` (up `for_ms`) to `now`.
enum Said {
    Change,
    /// The scripted camera came back after `world_ms` of the gameplay one.
    CutAway(u64),
}

impl Watch {
    fn new(at: Instant) -> Self {
        Watch { screen: Screen::Loading, since: at, scripted_ended: None, minute: at, lines: 0 }
    }

    /// The screen read at `at`: what to say, if it changed.
    fn step(&mut self, screen: Screen, at: Instant) -> Option<(Screen, u64, Vec<Said>)> {
        if screen == self.screen {
            return None;
        }
        let was = self.screen;
        let for_ms = u64::try_from(at.duration_since(self.since).as_millis()).unwrap_or(u64::MAX);
        let mut said = vec![Said::Change];
        if was == Screen::ScriptedCamera && screen == Screen::World {
            self.scripted_ended = Some(at);
        } else if was == Screen::World && screen == Screen::ScriptedCamera {
            if self.scripted_ended.is_some() && for_ms < CUT_AWAY_MS {
                said.push(Said::CutAway(for_ms));
            }
            self.scripted_ended = None;
        } else {
            self.scripted_ended = None;
        }
        self.screen = screen;
        self.since = at;
        Some((was, for_ms, said))
    }

    /// Whether a line may be said at `at`; `Some(true)` for the one note
    /// that the minute's lines ran out.
    fn may_say(&mut self, at: Instant) -> Option<bool> {
        if at.duration_since(self.minute) >= Duration::from_secs(60) {
            self.minute = at;
            self.lines = 0;
        }
        self.lines += 1;
        match self.lines {
            n if n <= MOST_PER_MINUTE => Some(false),
            n if n == MOST_PER_MINUTE + 1 => Some(true),
            _ => None,
        }
    }
}

fn watch(base: usize) {
    let mut w = Watch::new(Instant::now());
    loop {
        std::thread::sleep(EVERY);
        // SAFETY: `base` is the mapped image of build 1.0.2.1 (`install_for`).
        let screen = screen_of(unsafe { read(base) });
        let at = Instant::now();
        let Some((was, for_ms, said)) = w.step(screen, at) else { continue };
        let (frames, longest_frame_ms) = larp_gpu::screentimes::take();
        let (reads_waiting, oldest_read_ms) = larp_gpu::screentimes::reads_waiting();
        for line in said {
            match w.may_say(at) {
                None => {}
                Some(true) => tracing::info!("screen times: many changes this minute, quiet until it ends"),
                Some(false) => match line {
                    Said::Change => tracing::info!(
                        now = screen.name(),
                        was = was.name(),
                        was_ms = for_ms,
                        frames,
                        longest_frame_ms,
                        reads_waiting,
                        oldest_read_ms,
                        "screen times: changed"
                    ),
                    Said::CutAway(world_ms) => tracing::info!(
                        world_ms,
                        reads_waiting,
                        oldest_read_ms,
                        "screen times: a scripted camera went to the gameplay camera and back (a cutscene cutting away?)"
                    ),
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u64 = 0x1_0000_0000;
    const B: u64 = 0x2_0000_0000;

    fn world() -> Globals {
        Globals { player: true, dominant: A, gameplay: A, ..Globals::default() }
    }

    #[test]
    fn screen_times_tell_the_screens_apart() {
        assert_eq!(screen_of(world()), Screen::World);
        assert_eq!(screen_of(Globals { dominant: B, ..world() }), Screen::ScriptedCamera);
        assert_eq!(screen_of(Globals { pause: true, dominant: B, ..world() }), Screen::PauseMenu);
        assert_eq!(screen_of(Globals { map: true, pause: true, ..world() }), Screen::Map);
        assert_eq!(screen_of(Globals { sys_pause: true, ..world() }), Screen::SystemPause);
        // The game's pause menu sets its system pause too (the 2.6 log).
        assert_eq!(screen_of(Globals { pause: true, sys_pause: true, ..world() }), Screen::PauseMenu);
        assert_eq!(screen_of(Globals { player: false, ..world() }), Screen::Loading);
        assert_eq!(screen_of(Globals { frontend: true, ..world() }), Screen::Frontend);
        // No director yet: the world, not a scripted camera.
        assert_eq!(screen_of(Globals { dominant: 0, ..world() }), Screen::World);
        assert!(switched_on(None));
        assert!(!switched_on(Some("0")));
    }

    #[test]
    fn screen_times_catch_a_cutscene_cutting_away() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut w = Watch::new(t0);
        assert!(w.step(Screen::World, at(100)).is_some());
        assert!(w.step(Screen::World, at(150)).is_none());
        let (was, _, said) = w.step(Screen::ScriptedCamera, at(1000)).unwrap();
        assert_eq!(was, Screen::World);
        assert_eq!(said.len(), 1);
        // The cutscene cuts to the gameplay camera for 0.8 s and back.
        w.step(Screen::World, at(5000)).unwrap();
        let (_, world_ms, said) = w.step(Screen::ScriptedCamera, at(5800)).unwrap();
        assert_eq!(world_ms, 800);
        assert!(matches!(said[..], [Said::Change, Said::CutAway(800)]));
        // A long stretch of gameplay before the next one is not a cut-away.
        w.step(Screen::World, at(9000)).unwrap();
        let (_, _, said) = w.step(Screen::ScriptedCamera, at(20_000)).unwrap();
        assert_eq!(said.len(), 1);
        // A pause between ends it too.
        w.step(Screen::World, at(21_000)).unwrap();
        w.step(Screen::PauseMenu, at(21_200)).unwrap();
        w.step(Screen::World, at(21_400)).unwrap();
        let (_, _, said) = w.step(Screen::ScriptedCamera, at(21_600)).unwrap();
        assert_eq!(said.len(), 1);
    }

    #[test]
    fn screen_times_keep_quiet_past_the_minutes_lines() {
        let t0 = Instant::now();
        let mut w = Watch::new(t0);
        for _ in 0..MOST_PER_MINUTE {
            assert_eq!(w.may_say(t0), Some(false));
        }
        assert_eq!(w.may_say(t0), Some(true));
        assert_eq!(w.may_say(t0), None);
        assert_eq!(w.may_say(t0 + Duration::from_secs(61)), Some(false));
    }
}
