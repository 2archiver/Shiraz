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
//! Only for build 1.0.2.1. `SHIRAZ_SCREEN_TIMES=0` turns the lines off.
//!
//! Shiraz 3.0: the same watch tells the settings when a cutscene starts and when the gameplay
//! camera has held for `crate::settings::CUTSCENE_BACK_MS` after one, so that cutscenes take the
//! title's own draw distance (`crate::settings::cutscene`, `SHIRAZ_CUTSCENE_DETAIL=0` off), and it
//! says one line at each cutscene's end: how long it was, the game's own clock over it (behind
//! real time where the game's step was capped), its frames, and how long its oldest streaming
//! read waited, with the stretches where that was over [`STALLED_MS`]: a shot that waits for its
//! models and textures, the camera standing still meanwhile.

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
/// A cutscene's oldest read past this is a stretch where it waited on the disk.
const STALLED_MS: u64 = 1_000;

/// What one cutscene (one scripted camera stretch, cut-aways included) came to.
#[derive(Default)]
struct Cutscene {
    started: Option<Instant>,
    game_us_at_start: Option<u64>,
    most_waiting: usize,
    oldest_ms: u64,
    /// Stretches with the oldest read over [`STALLED_MS`]: their count, the longest and all of
    /// them, in milliseconds, and when the current one began.
    stalls: u32,
    longest_stall_ms: u64,
    stalled_ms: u64,
    stall_since: Option<Instant>,
    frames: u64,
    longest_frame_ms: u64,
}

impl Cutscene {
    /// One read of the reads waiting at `at`.
    fn sample(&mut self, waiting: usize, oldest_ms: u64, at: Instant) {
        self.most_waiting = self.most_waiting.max(waiting);
        self.oldest_ms = self.oldest_ms.max(oldest_ms);
        match (oldest_ms > STALLED_MS, self.stall_since) {
            (true, None) => {
                self.stall_since = Some(at);
                self.stalls += 1;
            }
            (false, Some(since)) => self.end_stall(since, at),
            _ => {}
        }
    }

    fn end_stall(&mut self, since: Instant, at: Instant) {
        let ms = u64::try_from(at.duration_since(since).as_millis()).unwrap_or(u64::MAX);
        self.longest_stall_ms = self.longest_stall_ms.max(ms);
        self.stalled_ms = self.stalled_ms.saturating_add(ms);
        self.stall_since = None;
    }
}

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
    let lines = switched_on(std::env::var("SHIRAZ_SCREEN_TIMES").ok().as_deref());
    if !lines {
        tracing::info!("screen times: off (SHIRAZ_SCREEN_TIMES=0); cutscenes still take the title's own draw distance");
    }
    if blake3_hex != crate::mouselook::BUILD || base == 0 {
        tracing::info!("screen times: not for this build");
        return;
    }
    let started = std::thread::Builder::new().name("shiraz-screen-times".into()).spawn(move || watch(base, lines));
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

/// Shiraz 3.4: how long after the start an entry into the world can still be the first load's.
const FIRST_LOAD_WITHIN: Duration = Duration::from_secs(20 * 60);

/// Shiraz 3.5: once the world has been up this long without a break, the first load is over
/// ([`larp_gpu::firstworld::first_load_over`]). In the 3.4 logs the first load's holds came within
/// the first world stretches of 2 to 28 s; the stretch after the last of them was 13 and 47 s.
const FIRST_LOAD_OVER_AFTER: Duration = Duration::from_secs(30);

/// Shiraz 3.6: a scripted camera that starts this soon after the world first came up is the first
/// load's own (the game's camera before it hands the player control): in the second long 3.5 log
/// it came 74 s after the first world frame (00:25:22 to 00:26:36), after two system pauses.
const FIRST_CUT_WITHIN: Duration = Duration::from_secs(3 * 60);

/// Whether the first load is over from the world alone: up [`FIRST_LOAD_OVER_AFTER`] without a
/// break, once the first load's scripted camera can no longer come (`since_world`: since the world
/// first came up). In the 3.3, 3.4 and first 3.5 logs the world was up 47 to 86 s before that
/// camera, which 3.5's rule would have left unheld.
fn first_load_over(world_up_for: Option<Duration>, since_world: Option<Duration>) -> bool {
    world_up_for.is_some_and(|d| d >= FIRST_LOAD_OVER_AFTER) && since_world.is_some_and(|d| d >= FIRST_CUT_WITHIN)
}

#[test]
fn the_first_load_is_over_once_the_world_has_been_up_past_the_first_camera() {
    let s = Duration::from_secs;
    assert!(!first_load_over(Some(s(13)), Some(s(200))));
    assert!(first_load_over(Some(s(31)), Some(s(200))));
    assert!(!first_load_over(Some(s(47)), Some(s(78))), "the 3.4 log's first camera came 78 s in");
    assert!(!first_load_over(None, Some(s(200))));
}

/// Shiraz 3.6: holds at entries into the world on the first load, as many as 3.5 had: the rest
/// of [`larp_gpu::firstworld::MOST`] is kept for the first load's scripted camera.
const ENTRY_HOLDS: u32 = 2;

/// Shiraz 3.6: what a change of screen means for the first load, while it lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstLoad {
    /// Nothing.
    Nothing,
    /// The next present holds for the reads ([`larp_gpu::firstworld::ask`]): an entry into the
    /// world, or the start of the first load's scripted camera.
    Hold,
    /// The first load's scripted camera hands the player control: one more hold, and the first
    /// load is over.
    HoldThenOver,
    /// A scripted camera that is not the first load's own: the first load is over (3.5's rule,
    /// against the hold 13 minutes into play in the long 3.4 log).
    Over,
}

/// `since_world`: how long since the world first came up, if it has. `in_first_cut`: the first
/// load's scripted camera is up.
fn first_load_step(
    was: Screen,
    now: Screen,
    since_start: Duration,
    since_world: Option<Duration>,
    in_first_cut: bool,
) -> FirstLoad {
    if in_first_cut && was == Screen::ScriptedCamera && now == Screen::World {
        FirstLoad::HoldThenOver
    } else if first_world_entry(was, now, since_start) {
        FirstLoad::Hold
    } else if now == Screen::ScriptedCamera && !in_first_cut {
        match since_world {
            Some(d) if d < FIRST_CUT_WITHIN && since_start < FIRST_LOAD_WITHIN => FirstLoad::Hold,
            Some(_) => FirstLoad::Over,
            None => FirstLoad::Nothing,
        }
    } else {
        FirstLoad::Nothing
    }
}

#[test]
fn the_first_loads_scripted_camera_is_held_where_it_starts_and_ends() {
    let s = Duration::from_secs;
    let (w, c, p) = (Screen::World, Screen::ScriptedCamera, Screen::SystemPause);
    // The second long 3.5 log: world at 00:25:22, the camera at 00:26:36, control at 00:27:00.
    assert_eq!(first_load_step(p, w, s(120), Some(s(36)), false), FirstLoad::Hold);
    assert_eq!(first_load_step(w, c, s(157), Some(s(74)), false), FirstLoad::Hold);
    assert_eq!(first_load_step(c, w, s(181), Some(s(98)), true), FirstLoad::HoldThenOver);
    // The intro before any world, and a mission's cutscene later in play.
    assert_eq!(first_load_step(Screen::Loading, c, s(30), None, false), FirstLoad::Nothing);
    assert_eq!(first_load_step(w, c, s(900), Some(s(13 * 60)), false), FirstLoad::Over);
    // A pause inside the first load's camera changes nothing.
    assert_eq!(first_load_step(c, Screen::PauseMenu, s(170), Some(s(80)), true), FirstLoad::Nothing);
}

/// Whether a change from `was` to `now`, `since_start` into the run, is an entry into the world
/// on the first load: from loading or the system pause (the game's own loading of a save).
fn first_world_entry(was: Screen, now: Screen, since_start: Duration) -> bool {
    now == Screen::World && matches!(was, Screen::Loading | Screen::SystemPause) && since_start < FIRST_LOAD_WITHIN
}

#[test]
fn only_entries_into_the_world_early_in_the_run_are_held() {
    let m = |n: u64| Duration::from_secs(n * 60);
    assert!(first_world_entry(Screen::Loading, Screen::World, m(4)));
    assert!(first_world_entry(Screen::SystemPause, Screen::World, m(6)));
    assert!(!first_world_entry(Screen::ScriptedCamera, Screen::World, m(6)), "a cutscene's end");
    assert!(!first_world_entry(Screen::PauseMenu, Screen::World, m(6)), "the player's own pause");
    assert!(!first_world_entry(Screen::World, Screen::SystemPause, m(6)));
    assert!(!first_world_entry(Screen::SystemPause, Screen::World, m(25)), "later loads");
}

fn watch(base: usize, lines: bool) {
    let started = Instant::now();
    let mut w = Watch::new(started);
    let mut cut: Option<Cutscene> = None;
    let mut world_since: Option<Instant> = None;
    // Shiraz 3.5: the world's present stretch, whether it has been up, and whether the first
    // load is over.
    let mut world_run: Option<Instant> = None;
    let mut world_first: Option<Instant> = None;
    let mut in_first_cut = false;
    let mut entry_holds = 0u32;
    let mut first_load_done = false;
    loop {
        std::thread::sleep(EVERY);
        // SAFETY: `base` is the mapped image of build 1.0.2.1 (`install_for`).
        let screen = screen_of(unsafe { read(base) });
        let at = Instant::now();
        if screen == Screen::World {
            world_first.get_or_insert(at);
            world_run.get_or_insert(at);
        } else {
            world_run = None;
        }
        if !first_load_done
            && !in_first_cut
            && first_load_over(world_run.map(|t| at.duration_since(t)), world_first.map(|t| at.duration_since(t)))
        {
            first_load_done = true;
            larp_gpu::firstworld::first_load_over();
        }
        // Shiraz 3.0: the title's own detail in cutscenes, back once the gameplay camera holds.
        match screen {
            Screen::ScriptedCamera => {
                world_since = None;
                let c = cut.get_or_insert_with(|| {
                    crate::settings::cutscene(true);
                    Cutscene { started: Some(at), game_us_at_start: larp_gpu::gamespeed::game_time_us(), ..Cutscene::default() }
                });
                let (waiting, oldest) = larp_gpu::screentimes::reads_waiting();
                c.sample(waiting, oldest, at);
            }
            Screen::World | Screen::Loading | Screen::Frontend => {
                let since = *world_since.get_or_insert(at);
                let held = u64::try_from(at.duration_since(since).as_millis()).unwrap_or(u64::MAX);
                if screen != Screen::World || held >= crate::settings::CUTSCENE_BACK_MS {
                    if let Some(c) = cut.take() {
                        crate::settings::cutscene(false);
                        if lines {
                            say_cutscene(c, since);
                        }
                    }
                }
            }
            // Pauses and the map keep whatever was up.
            _ => {}
        }
        let Some((was, for_ms, said)) = w.step(screen, at) else { continue };
        // Shiraz 3.4 (SHIRAZ_FIRST_WORLD_WAIT=0 turns it off): the first entries into the world,
        // with the disk still behind, hold at the next present until the reads are done.
        // Shiraz 3.6: and where the first load's scripted camera starts and hands back control.
        if !first_load_done {
            let step = first_load_step(
                was,
                screen,
                at.duration_since(started),
                world_first.map(|t| at.duration_since(t)),
                in_first_cut,
            );
            let entry = step == FirstLoad::Hold && screen == Screen::World;
            if matches!(step, FirstLoad::Hold | FirstLoad::HoldThenOver) && (!entry || entry_holds < ENTRY_HOLDS) {
                let (waiting, _) = larp_gpu::screentimes::reads_waiting();
                if waiting > larp_gpu::firstworld::LEFT {
                    entry_holds += u32::from(entry);
                    larp_gpu::firstworld::ask();
                }
            }
            if step == FirstLoad::Hold && screen == Screen::ScriptedCamera {
                in_first_cut = true;
            }
            if matches!(step, FirstLoad::HoldThenOver | FirstLoad::Over) {
                in_first_cut = false;
                first_load_done = true;
                larp_gpu::firstworld::first_load_over_after_hold();
            }
        }
        let (frames, longest_frame_ms) = larp_gpu::screentimes::take();
        if was == Screen::ScriptedCamera
            && let Some(c) = cut.as_mut()
        {
            c.frames += frames;
            c.longest_frame_ms = c.longest_frame_ms.max(longest_frame_ms);
        }
        if !lines {
            continue;
        }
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

/// The line at a cutscene's end (`ended`: when the scripted camera last gave way).
fn say_cutscene(mut c: Cutscene, ended: Instant) {
    if let Some(since) = c.stall_since {
        c.end_stall(since, ended);
    }
    let Some(started) = c.started else { return };
    let ms = u64::try_from(ended.saturating_duration_since(started).as_millis()).unwrap_or(u64::MAX);
    let game_ms = c
        .game_us_at_start
        .zip(larp_gpu::gamespeed::game_time_us())
        .map(|(a, b)| b.saturating_sub(a) / 1000);
    tracing::info!(
        ms,
        game_clock_ms = game_ms,
        frames = c.frames,
        longest_frame_ms = c.longest_frame_ms,
        most_reads_waiting = c.most_waiting,
        oldest_read_ms = c.oldest_ms,
        read_waits_over_1s = c.stalls,
        longest_read_wait_stretch_ms = c.longest_stall_ms,
        read_wait_stretches_ms = c.stalled_ms,
        title_detail = crate::settings::cutscene_detail_on_for_log(),
        "screen times: a cutscene ended (game_clock_ms under ms: the game's step was capped and its clock, \
         and any sound tied to it, fell behind; read wait stretches: shots waiting on the disk)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cutscene_counts_its_waits_on_the_disk() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut c = Cutscene { started: Some(t), ..Cutscene::default() };
        c.sample(10, 200, ms(0));
        c.sample(40, 1_500, ms(100));
        c.sample(30, 2_400, ms(1_000));
        c.sample(5, 100, ms(1_600));
        c.sample(80, 1_200, ms(3_000));
        assert_eq!((c.most_waiting, c.oldest_ms, c.stalls), (80, 2_400, 2));
        assert_eq!(c.longest_stall_ms, 1_500);
        let since = c.stall_since.unwrap();
        c.end_stall(since, ms(3_200));
        assert_eq!((c.stalled_ms, c.longest_stall_ms), (1_700, 1_500));
    }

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
