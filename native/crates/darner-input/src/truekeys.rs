//! TrueKeys (`native/truekeys`, by FiveNine): what the keyboard and the mouse do unless the player wants Darner's own controls ([`crate::mnk`]).
//! It gives the engine its own actions, by the player's state, and draws the keys in the prompts. Here is what it needs of this program: when it
//! plays, its file, and the pads, which it takes from [`crate::engine`] ([`Pad`]).
//!
//! Its keys are in `truekeys.ini` in Darner's folder, which it reads again within a second of a change. Darner's own controls are off meanwhile: both
//! would answer the same key, and hook the same places.

use std::collections::BTreeMap;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use darner_core::text::read as text_of;

const FILE: &str = "truekeys.ini";
/// The file as it is made for a player who has none.
const USUAL: &str = include_str!("../../../truekeys/config/truekeys.ini");
/// Radians the camera turns for a count of the mouse at its sensitivity 1.
pub const RADIANS: f32 = 0.0007;

/// Whether TrueKeys has the keyboard and the mouse in this run: only when the player picked it ([`plays`]); else Shiraz's own controls
/// (`DARNER_PC_CONTROLS`, the menu's row).
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let own = std::env::var("DARNER_PC_CONTROLS").ok();
        plays(own.as_deref(), crate::mnk::turned_off())
    })
}

/// Shiraz: only when the player picks it (`DARNER_PC_CONTROLS=truekeys`). Shiraz's own controls are the usual ones, as in 3.5, and with them
/// the prompts are 3.5's: the game's own buttons for a pad, Shiraz's key caps for the keys ([`crate::prompts`]).
fn plays(asked: Option<&str>, off: bool) -> bool {
    !off && asked.is_some_and(|asked| asked.trim().eq_ignore_ascii_case("truekeys"))
}

fn folder() -> Option<PathBuf> {
    let named = std::env::var_os("SHIRAZ_NATIVE_HOME").filter(|home| !home.is_empty()).map(PathBuf::from);
    named.or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Shiraz").join("native")))
}

/// The player's file.
pub fn file() -> Option<PathBuf> {
    folder().map(|folder| folder.join(FILE))
}

/// The first file: the one the player has beside the game from TrueKeys itself, or the usual one, in which the camera turns as it did with Darner's
/// controls where those were played with (`before`: radians for a count, up and down swapped).
fn first(beside: Option<String>, before: Option<(f32, bool)>) -> String {
    if let Some(theirs) = beside {
        return theirs;
    }
    let Some((radians, inverted)) = before else { return USUAL.to_owned() };
    let text = with(USUAL, "sensitivity", &format!("{:.2}", (radians / RADIANS).clamp(0.05, 20.0)));
    if inverted { with(&text, "invert_y", "true") } else { text }
}

fn begin(game: &Path) -> std::io::Result<()> {
    let Some(file) = file() else { return Ok(()) };
    if file.exists() {
        let theirs = text_of(&file)?;
        let boosts = boosting(&theirs);
        if boosts.is_some() {
            tracing::info!(file = %file.display(), "keyboard and mouse: the key for nitro has the horn's action with it now, without which it did nothing");
        }
        let turns = turning(boosts.as_ref().unwrap_or(&theirs));
        if let Some(how) = unlike(&theirs) {
            tracing::info!(file = %file.display(), "keyboard and mouse: truekeys.ini is not the usual one: {how}");
        }
        if turns.is_some() {
            tracing::info!(file = %file.display(), "keyboard and mouse: I J K L are the right stick in stores and on screens now");
        }
        let leans = leaning(turns.as_ref().or(boosts.as_ref()).unwrap_or(&theirs));
        if leans.is_some() {
            tracing::info!(file = %file.display(), "keyboard and mouse: Num8 and Num5 lean on motorbikes and bicycles now");
        }
        if let Some(text) = leans.or(turns).or(boosts) {
            crate::mnk::save_atomic(&file, &text)?;
        }
        return Ok(());
    }
    let beside = text_of(&game.join(FILE)).ok();
    tracing::info!(file = %file.display(), taken_over = beside.is_some(), "keyboard and mouse: truekeys.ini is made");
    crate::mnk::save_first(&file, &first(beside, crate::mnk::look_before()))
}

/// The lines of a file that set something, but for those about the mouse: section, name, and what it says.
fn lines_of(text: &str) -> BTreeMap<(String, String), String> {
    let mut section = String::new();
    let mut lines = BTreeMap::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[') {
            section = name.split(']').next().unwrap_or("").trim().to_ascii_lowercase();
        } else if let Some((name, what)) = line.split_once('=').filter(|_| section != "mouse") {
            let what = what.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
            // (A key may have several lines: on foot, in a car, in the menus.)
            let all: &mut String = lines.entry((section.clone(), name.trim().to_ascii_lowercase())).or_default();
            all.push_str(&what);
            all.push('\n');
        }
    }
    lines
}

/// What sets a player's file apart from the usual one, for the log: a file from an older version, or one that came from somewhere else, has keys that
/// do nothing, and nobody sees why. `None`: they say the same.
fn unlike(theirs: &str) -> Option<String> {
    let (usual, theirs) = (lines_of(USUAL), lines_of(theirs));
    let of = |(section, name): &(String, String)| format!("[{section}] {name}");
    let missing: Vec<_> = usual.keys().filter(|key| !theirs.contains_key(*key)).map(of).collect();
    let other: Vec<_> = usual.iter().filter(|(key, what)| theirs.get(*key).is_some_and(|its| its != *what)).map(|(key, _)| of(key)).collect();
    if missing.is_empty() && other.is_empty() {
        return None;
    }
    let some = |of: &[String]| match of {
        [] => String::new(),
        [some @ .., last] if some.len() < 8 => format!(" ({}{}{last})", some.join(", "), if some.is_empty() { "" } else { ", " }),
        _ => format!(" ({} …)", of[..8].join(", ")),
    };
    Some(format!("of its {} keys {} are missing{} and {} say something else{}", usual.len(), missing.len(), some(&missing), other.len(), some(&other)))
}

/// A file made before the usual one had it, with the horn's action beside the boost's: alone, as a key of the game's own, the boost does nothing.
/// `None`: it says something about that itself, or has no such key.
fn boosting(text: &str) -> Option<String> {
    const BOOST: &str = "VEH_CAR_BOOST";
    let mut section = "";
    let (mut key, mut vehicle) = (None, None);
    let mut in_vehicle = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[') {
            section = name.split([']', ':']).next().unwrap_or("").trim();
            if section.eq_ignore_ascii_case("vehicle") {
                vehicle = Some(n);
            }
            continue;
        }
        let Some((its, what)) = line.split_once('=') else { continue };
        let boosts = what.split_whitespace().any(|w| w.eq_ignore_ascii_case(BOOST));
        if section.eq_ignore_ascii_case("native") {
            if boosts {
                key = Some(its.trim());
            }
        } else if what.contains(BOOST) {
            return None;
        } else if section.eq_ignore_ascii_case("vehicle") {
            in_vehicle.push(its.trim());
        }
    }
    let (key, at) = (key?, vehicle?);
    if in_vehicle.iter().any(|k| k.eq_ignore_ascii_case(key)) {
        return None;
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut new = vec![format!("# Nitro, put in by Darner: the game wants the horn's action with the boost's own. (To have none: {key} = with nothing behind it.)")];
    new.push(format!("{key} = {BOOST} VEH_HORN"));
    // (Then prompts for the horn go on showing its own key.)
    if !in_vehicle.iter().any(|k| k.eq_ignore_ascii_case("G")) && !key.eq_ignore_ascii_case("G") && native_has(text, "G", "VEH_HORN") {
        new.push("G = VEH_HORN".into());
    }
    lines.splice(at + 1..at + 1, new);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    Some(lines.join(end) + end)
}

/// A file made before the usual one had them, with its keys for the right stick on foot. `None`: one of the four is the player's for something else, or
/// the file has a key for that stick already.
fn turning(text: &str) -> Option<String> {
    const STICK: [&str; 3] = ["SCRIPT_RIGHT_AXIS_", "FRONTEND_RIGHT_AXIS_", "GAME_MENU_RIGHT_AXIS_"];
    const KEYS: [&str; 4] = ["I", "J", "K", "L"];
    let mut foot = None;
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[') {
            if name.split([']', ':']).next().unwrap_or("").trim().eq_ignore_ascii_case("foot") {
                foot = Some(n);
            }
            continue;
        }
        let Some((its, what)) = line.split_once('=') else { continue };
        // (`key:J` as well, and a setting that is a key.)
        let named = its.split(|c: char| !c.is_ascii_alphanumeric()).chain(what.split_whitespace().map(|w| w.rsplit(':').next().unwrap_or(w)));
        if named.into_iter().any(|w| KEYS.iter().any(|k| w.eq_ignore_ascii_case(k))) || STICK.iter().any(|s| what.contains(s)) || what.contains("pad:RS_") {
            return None;
        }
    }
    let at = foot? + 1;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut new = vec!["# The right stick in stores and on screens, put in by Darner. (To have none: J = with nothing behind it.)".to_owned()];
    new.extend(USUAL.lines().filter(|line| line.contains(STICK[0])).map(str::to_owned));
    lines.splice(at..at, new);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    Some(lines.join(end) + end)
}

/// A file made before the usual one had it, with the lean's own actions on the keys that pressed the pad's stick for it, which does not lean.
/// `None`: those keys are the player's for something else, or the file has no such actions.
fn leaning(text: &str) -> Option<String> {
    const KEYS: [(&str, &str, &str); 2] = [("Num8", "pad:LS_UP", "@LEAN_FORWARD"), ("Num5", "pad:LS_DOWN", "@LEAN_BACK")];
    if !KEYS.iter().all(|(_, _, group)| text.lines().any(|line| named(line, group).is_some())) {
        return None;
    }
    let mut section = "";
    let mut changed = false;
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let bare = line.split('#').next().unwrap_or("").trim();
            if let Some(name) = bare.strip_prefix('[') {
                section = name.split([']', ':']).next().unwrap_or("").trim();
            }
            let vehicle = ["vehicle", "motorbike", "bicycle"].iter().any(|s| section.eq_ignore_ascii_case(s));
            let its = KEYS.iter().find(|(key, stick, _)| vehicle && bare.split_once('=').is_some_and(|(k, what)| k.trim().eq_ignore_ascii_case(key) && what.trim().eq_ignore_ascii_case(stick)));
            changed |= its.is_some();
            its.map_or_else(|| line.to_owned(), |(key, _, group)| format!("{key} = {group}"))
        })
        .collect();
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    changed.then(|| lines.join(end) + end)
}

/// Whether a key of the file's section `[native]` has an action.
fn native_has(text: &str, key: &str, action: &str) -> bool {
    let within = text.lines().skip_while(|line| !line.trim().eq_ignore_ascii_case("[native]")).skip(1);
    within.take_while(|line| !line.trim().starts_with('[')).filter_map(|line| named(line, key)).any(|what| what.split_whitespace().any(|w| w == action))
}

static BEGAN: AtomicBool = AtomicBool::new(false);

/// What turns the camera while TrueKeys plays, for [`crate::aim`].
static CAMERA: truekeys_controls::darner_camera::Camera = truekeys_controls::darner_camera::Camera {
    looked: |block, now_ms| {
        // SAFETY: TrueKeys gives the block the game's look just filled.
        unsafe { crate::mouselook::looked(block as u64, now_ms) };
    },
    counts: |right, down| {
        if let Some(told) = crate::aim::told() {
            (told.counts)(right, down);
        }
    },
    taken: |radians| {
        if let Some(told) = crate::aim::told() {
            (told.taken)(radians);
        }
    },
    dropped: || {
        if let Some(told) = crate::aim::told() {
            (told.dropped)();
        }
    },
};

/// Puts TrueKeys into the game, if it is to play. (Its controls begin with the game's first picture of the interface, on the game's thread.)
///
/// # Safety
/// `base` is where the program of this build is mapped, and nothing of it runs yet.
pub(crate) unsafe fn install(base: usize, game: &Path) {
    if !on() {
        return;
    }
    if let Err(e) = begin(game) {
        tracing::warn!("keyboard and mouse: truekeys.ini could not be made ({e}); TrueKeys plays with its usual keys");
    }
    let Some(folder) = folder() else { return };
    crate::mouselook::watched_elsewhere(base);
    truekeys_controls::darner_camera::tell_of_camera(&CAMERA);
    let folder = folder.as_os_str().encode_wide().chain([u16::from(b'\\')]).collect();
    // SAFETY: the caller's promise.
    let began = unsafe { truekeys_runtime::truekeys_start(base, folder, crate::held_out, |line| tracing::info!("TrueKeys: {}", line.trim_end())) };
    BEGAN.store(began, Relaxed);
    if !began {
        tracing::warn!("keyboard and mouse: TrueKeys could not begin; F1 has Darner's own controls instead");
    }
}

/// What the pads read goes through TrueKeys from now on: it adds the buttons its keys press, and leaves the pad out while the keys are in use.
pub(crate) fn takes_pads() -> bool {
    BEGAN.load(Relaxed) && truekeys_controls::darner_pad::takes()
}

pub(crate) use truekeys_controls::darner_pad as pad;

/// The map is open, as TrueKeys sees it: with TrueKeys on, its hook on the map is the one that is in.
pub(crate) fn map_open() -> bool {
    BEGAN.load(Relaxed) && pad::map_open()
}

/// `text` with `value` for a name of its section `[mouse]`.
fn with(text: &str, name: &str, value: &str) -> String {
    let head = |line: &str| line.trim().starts_with('[');
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = format!("{name} = {value}");
    let Some(begin) = lines.iter().position(|line| line.trim().eq_ignore_ascii_case("[mouse]")) else {
        lines.extend(["[mouse]".to_owned(), line]);
        return lines.join("\n") + "\n";
    };
    let end = lines[begin + 1..].iter().position(|line| head(line)).map_or(lines.len(), |n| begin + 1 + n);
    match lines[begin + 1..end].iter().position(|line| named(line, name).is_some()) {
        Some(n) => lines[begin + 1 + n] = line,
        None => lines.insert(begin + 1, line),
    }
    lines.join("\n") + "\n"
}

fn named<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (its, value) = line.split_once('=')?;
    its.trim().eq_ignore_ascii_case(name).then(|| value.split('#').next().unwrap_or("").trim())
}

fn value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let within = text.lines().skip_while(|line| !line.trim().eq_ignore_ascii_case("[mouse]")).skip(1);
    within.take_while(|line| !line.trim().starts_with('[')).find_map(|line| named(line, name))
}

static READ: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);

/// A line of the file's section about the mouse, as the menu shows it.
pub fn mouse(name: &str) -> Option<String> {
    // (The menu asks in every frame while it is open.)
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if read.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_millis(500)) {
        *read = Some((Instant::now(), file().and_then(|file| text_of(&file).ok())));
    }
    let text = read.as_ref().and_then(|(_, text)| text.as_deref());
    value(text.unwrap_or(USUAL), name).or_else(|| value(USUAL, name)).map(str::to_owned)
}

/// Changes such a line; the game has it within a second.
pub fn set_mouse(name: &str, value: &str) -> Result<PathBuf, String> {
    let file = file().ok_or("there is no folder for truekeys.ini")?;
    let text = match text_of(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => USUAL.to_owned(),
        // (It is not written over.)
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    *READ.lock().unwrap_or_else(PoisonError::into_inner) = None;
    crate::mnk::save_atomic(&file, &with(&text, name, value)).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// The usual keys and options again; what the player had is kept beside the file.
pub fn reset() -> Result<PathBuf, String> {
    let file = file().ok_or("there is no folder for truekeys.ini")?;
    crate::mnk::keep_old(&file, USUAL).map_err(|e| format!("what truekeys.ini says now cannot be kept: {e}"))?;
    *READ.lock().unwrap_or_else(PoisonError::into_inner) = None;
    crate::mnk::save_atomic(&file, USUAL).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_plays_unless_the_player_wants_something_else() {
        assert!(plays(Some("truekeys"), false) && plays(Some(" TrueKeys "), false));
        assert!(!plays(None, false) && !plays(Some(""), false) && !plays(Some(" Darner "), false) && !plays(Some("truekeys"), true));
    }

    #[test]
    fn the_menu_changes_a_line_of_the_mouses_and_nothing_else() {
        let new = with(USUAL, "sensitivity", "2.50");
        assert_eq!((value(USUAL, "sensitivity"), value(&new, "sensitivity")), (Some("1.0"), Some("2.50")));
        let differ: Vec<_> = USUAL.lines().zip(new.lines()).filter(|(a, b)| a != b).collect();
        assert_eq!(differ, [("sensitivity = 1.0", "sensitivity = 2.50")]);
        assert_eq!(USUAL.lines().count(), new.lines().count());
        // (A name that is also in another section, and one that is not there yet.)
        let text = "[options]\nx = 1\n[mouse]\n# x = 5\n[groups]\nx = 2\n";
        assert_eq!(value(text, "x"), None);
        assert_eq!(with(text, "x", "3"), "[options]\nx = 1\n[mouse]\nx = 3\n# x = 5\n[groups]\nx = 2\n");
        assert_eq!(value(&with("a = 1", "x", "3"), "x"), Some("3"));
    }

    #[test]
    fn the_log_says_how_a_file_differs_from_the_usual_one() {
        assert_eq!(unlike(USUAL), None);
        assert_eq!(unlike(&with(USUAL, "sensitivity", "2.50").replace('\n', "\r\n")), None, "the mouse is the player's");
        let map = USUAL.lines().find(|line| line.starts_with("M = MAP")).expect("the map's key");
        let total = lines_of(USUAL).len();
        assert!(total > 50, "{total}");
        // One of the key's lines, the others are there: it says something else.
        for other in ["", "M = SOMETHING"] {
            assert_eq!(unlike(&USUAL.replacen(map, other, 1)).as_deref(), Some(&*format!("of its {total} keys 0 are missing and 1 say something else ([native] m)")));
        }
        // Without any it is missing.
        let gone: String = USUAL.lines().filter(|line| !line.starts_with("M =")).map(|line| format!("{line}\n")).collect();
        assert!(unlike(&gone).is_some_and(|how| how.contains("[native] m") && how.ends_with(") and 0 say something else")), "{:?}", unlike(&gone));
        let empty = unlike("").expect("everything is missing");
        assert!(empty.contains(&format!("{total} are missing (")) && empty.contains(" …)") && empty.len() < 600, "{empty}");
    }

    #[test]
    fn a_file_from_before_gets_its_boost() {
        // The usual one as it was, with a player's own change in it.
        let before: String = with(USUAL, "sensitivity", "2.50")
            .lines()
            .filter(|l| *l != "B = VEH_CAR_BOOST VEH_HORN" && *l != "G = VEH_HORN")
            .map(|l| format!("{l}\r\n"))
            .collect::<String>()
            .replace("H = VEH_HEADLIGHT_NEXT", "G = VEH_HORN\r\nH = VEH_HEADLIGHT_NEXT");
        assert!(native_has(&before, "G", "VEH_HORN") && !before.contains("VEH_CAR_BOOST VEH_HORN"));
        let after = boosting(&before).expect("it is put in");
        let new: Vec<_> = after.lines().filter(|l| !before.lines().any(|b| b == *l)).collect();
        assert_eq!((new.len(), new[1]), (2, "B = VEH_CAR_BOOST VEH_HORN"), "{new:?}");
        assert_eq!(after.lines().count(), before.lines().count() + 3);
        assert_eq!(value(&after, "sensitivity"), Some("2.50"));
        assert!(after.lines().skip_while(|l| *l != "[vehicle]").nth(2) == Some("B = VEH_CAR_BOOST VEH_HORN") && !after.replace("\r\n", "").contains('\n'));
        // Once. And who says something about it is left alone, as is who has no such key.
        assert_eq!((boosting(&after), boosting(USUAL)), (None, None));
        assert_eq!(boosting("[native]\nN = VEH_CAR_BOOST # nitro\n[vehicle]\nLShift = VEH_CAR_BOOST VEH_HORN\n"), None);
        assert_eq!(boosting("[native]\nN = VEH_CAR_BOOST\n[vehicle]\nn =\n"), None);
        assert_eq!(boosting("[native]\nG = VEH_HORN\n[vehicle]\n"), None);
        assert_eq!(boosting("[native]\nN = VEH_CAR_BOOST\n[foot]\n"), None);
        // His own key for it.
        let own = boosting("[native]\nN = PHONE VEH_CAR_BOOST\n[vehicle]\nA = @STEER_LEFT\n").unwrap();
        assert!(own.starts_with("[native]\nN = PHONE VEH_CAR_BOOST\n[vehicle]\n# Nitro") && own.ends_with("\nN = VEH_CAR_BOOST VEH_HORN\nA = @STEER_LEFT\n"), "{own}");
    }

    #[test]
    fn a_file_from_before_gets_keys_for_the_right_stick() {
        let before: String = with(USUAL, "sensitivity", "2.50").lines().filter(|l| !l.contains("SCRIPT_RIGHT_AXIS_")).map(|l| format!("{l}\r\n")).collect();
        let after = turning(&before).expect("they are put in");
        let new: Vec<_> = after.lines().filter(|l| !before.lines().any(|b| b == *l)).collect();
        assert_eq!(new.iter().skip(1).map(|l| &l[..4]).collect::<Vec<_>>(), ["J = ", "L = ", "I = ", "K = "], "{new:?}");
        assert_eq!((after.lines().count(), value(&after, "sensitivity")), (before.lines().count() + 5, Some("2.50")));
        assert!(after.lines().skip_while(|l| *l != "[foot]").nth(2).unwrap().starts_with("J = SCRIPT_RIGHT_AXIS_X*-1 ") && !after.replace("\r\n", "").contains('\n'));
        // Once, and not in the usual one.
        assert_eq!((turning(&after), turning(USUAL)), (None, None));
        // Who has something on one of the keys, or a key for the stick, is left alone.
        for own in ["[common]\nj = PHONE\n", "[foot]\nJ =\n", "[options]\npressure_key = K\n", "[foot]\nX = tap:key:L\n", "[foot]\nLShift+I = PHONE\n", "[foot]\nN = SCRIPT_RIGHT_AXIS_X\n", "[foot]\nN = pad:RS_LEFT\n"] {
            assert_eq!(turning(&format!("[foot]\nW = MOVE_UP_ONLY\n{own}")), None, "{own}");
        }
        assert_eq!(turning("[vehicle]\nW = VEH_ACCELERATE\n"), None);
        // (Its other sections' names for the wheel's stick are none of this.)
        assert!(turning("[foot : common]\nW = tap:HUD_QUICK_SELECT_RIGHT_AXIS_Y # J\n").is_some());
    }

    #[test]
    fn a_file_from_before_leans_with_the_actions_for_it() {
        let own = with(USUAL, "sensitivity", "2.50").replace("\r\n", "\n");
        let before = own.replace("Num8 = @LEAN_FORWARD", "Num8 = pad:LS_UP").replace("Num5 = @LEAN_BACK", "Num5 = pad:LS_DOWN   # back");
        assert_ne!(before, own);
        assert_eq!(leaning(&before.replace('\n', "\r\n")), Some(own.replace('\n', "\r\n")));
        // Once, not in the usual one, and only what was the usual one's.
        assert_eq!((leaning(&own), leaning(USUAL)), (None, None));
        let groups = "[groups]\n@LEAN_FORWARD = A\n@LEAN_BACK = B\n";
        assert_eq!(leaning(&format!("{groups}[vehicle]\nNum8 = PHONE\nX = pad:LS_UP\n[foot]\nNum8 = pad:LS_UP\n")), None);
        assert_eq!(leaning("[vehicle]\nNum8 = pad:LS_UP\n"), None);
        let new = leaning(&format!("{groups}[motorbike : vehicle]\nnum8 = PAD:LS_UP\n")).unwrap();
        assert!(new.ends_with("[motorbike : vehicle]\nNum8 = @LEAN_FORWARD\n"), "{new}");
    }

    #[test]
    fn the_first_file_is_the_players_own_or_turns_as_before() {
        assert_eq!(first(None, None), USUAL);
        assert_eq!(first(Some("theirs".into()), Some((0.0015, true))), "theirs");
        let text = first(None, Some((0.0014, true)));
        assert_eq!((value(&text, "sensitivity"), value(&text, "invert_y")), (Some("2.00"), Some("true")));
    }
}
