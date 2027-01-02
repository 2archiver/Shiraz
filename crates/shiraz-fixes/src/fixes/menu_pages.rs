//! A page of the menus that is on another screen by now forgets the animation it had on the last one (`SHIRAZ_MENU_PAGES`).
//!
//! What shows a page (+0x2a2ecf0, for one that comes in and one that goes out) asks first whether its last animation still plays. It keeps that as a
//! number and the address of its screen's animations. With the page on another screen the old one may be gone, and the question reads its memory: the
//! game ended there when one went through the menus fast. Where the address kept is not that of the screen the page is on, both are set to what the title
//! has for no animation, and its function runs as it is.
//!
//! The find and the places are PengVIn's (`page_transitions.rs`), by way of Suspect and Tequila; GPL-3.0-or-later.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use super::code::Code;
use super::guard::worth_a_line;
use super::place::{self, DetourError};
use super::tables::CallSite;

const SWITCH: &str = "SHIRAZ_MENU_PAGES";

const PLAY: usize = 0x2A2_ECF0;
const ENTERS: CallSite = CallSite { rva: 0x2A2_E99A, target: PLAY };
const LEAVES: CallSite = CallSite { rva: 0x2A2_EBEE, target: PLAY };
/// The widget a reference names, or 0.
const WIDGET_OF: usize = 0x2A2_C040;
/// The address of the animations of a widget's screen.
const ANIMATIONS_OF: usize = 0x1A3_47F0;
/// All three functions, as far as is relied on.
const KNOWN: [(usize, Code); 3] = [
    (
        PLAY,
        Code::of(&[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xCB, 0x48, 0x89, 0xD1, 0x44, 0x89, 0xC7, 0x48, 0x89, 0xD6,
            0xE8, 0x42, 0x3F, 0xAD, 0xFE, 0x48, 0x8B, 0x8B, 0x08, 0x03, 0x00, 0x00, 0xE8, 0x26, 0xD3, 0xFF, 0xFF, 0x48, 0x85, 0xC0, 0x0F, 0x84, 0x94, 0x00, 0x00,
            0x00, 0x8B, 0x8B, 0xD8, 0x02, 0x00, 0x00, 0x48, 0x8B, 0x93, 0xE0, 0x02, 0x00, 0x00,
        ]),
    ),
    (WIDGET_OF, Code::of(&[0x48, 0x85, 0xC9, 0x74, 0x09, 0x48, 0x8B, 0x49, 0x08, 0xE9, 0x12, 0x53, 0xB6, 0xFD, 0x31, 0xC0, 0xC3])),
    (
        ANIMATIONS_OF,
        Code::of(&[0x48, 0x83, 0xEC, 0x28, 0xE8, 0x77, 0x77, 0xD3, 0xFE, 0x48, 0x89, 0xC1, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0x6B, 0x8C, 0x8D, 0x03]),
    ),
];

/// In what shows pages: the last animation's number, the address of its screen's animations, and the reference to the widget that is animated.
const NUMBER: usize = 0x2D8;
const ANIMATIONS: usize = 0x2E0;
const ANIMATED: usize = 0x308;

type Lookup = unsafe extern "system" fn(usize) -> usize;
type Play = unsafe extern "system" fn(usize, usize, u32) -> usize;

static BASE: AtomicUsize = AtomicUsize::new(0);
static FORGOTTEN: AtomicU64 = AtomicU64::new(0);

/// Forgets the last animation of `shows` if it is of another screen than the one `now` says its widget is on (none: it has no widget).
///
/// # Safety
/// `shows` is what shows the title's pages, on the thread that has it.
unsafe fn forget(shows: usize, now: impl Fn(usize) -> Option<usize>) -> bool {
    // SAFETY: by contract; the fields are those the title's function reads next.
    unsafe {
        let last = (shows + ANIMATIONS) as *mut usize;
        if last.read() == 0 || now(((shows + ANIMATED) as *const usize).read()).is_none_or(|now| now == last.read()) {
            return false;
        }
        ((shows + NUMBER) as *mut u32).write(u32::MAX);
        last.write(0);
    }
    true
}

/// In place of the title's function at its two calls.
///
/// # Safety
/// The arguments are the title's.
unsafe extern "system" fn play(shows: usize, started: usize, name: u32) -> usize {
    let base = BASE.load(Relaxed);
    // SAFETY: functions of the title's with their signatures, compared before the calls were changed.
    unsafe {
        let (widget_of, animations_of) = (std::mem::transmute::<usize, Lookup>(base + WIDGET_OF), std::mem::transmute::<usize, Lookup>(base + ANIMATIONS_OF));
        let screen = |reference| match widget_of(reference) {
            0 => None,
            widget => Some(animations_of(widget)),
        };
        if forget(shows, screen)
            && let Some(n) = worth_a_line(&FORGOTTEN)
        {
            tracing::info!("menu pages: a page moved to another screen, and its last animation is forgotten ({n} so far; {SWITCH})");
        }
        std::mem::transmute::<usize, Play>(base + PLAY)(shows, started, name)
    }
}

/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    // SAFETY: by contract; ours takes and gives what the function does that the two calls are of.
    unsafe {
        for (at, code) in &KNOWN {
            code.read(base + at).ok_or(DetourError::OtherCode(base + at))?;
        }
        BASE.store(base, Relaxed);
        for site in [ENTERS, LEAVES] {
            place::call_site(base + site.rva, &site.bytes(), play as *const () as usize)?;
        }
    }
    Ok(())
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, SWITCH, "a menu page on another screen asks nothing of the last one", put);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calls_are_the_title_s() {
        assert_eq!((ENTERS.bytes(), LEAVES.bytes()), ([0xE8, 0x51, 0x03, 0, 0], [0xE8, 0xFD, 0, 0, 0]));
    }

    #[test]
    fn only_the_animation_of_another_screen_is_forgotten() {
        for (last, now, is) in [(0x100, Some(0x200), true), (0x100, Some(0x100), false), (0x100, None, false), (0, Some(0x200), false)] {
            let mut shows = [0usize; ANIMATED / 8 + 1];
            (shows[NUMBER / 8], shows[ANIMATIONS / 8], shows[ANIMATED / 8]) = (5, last, 0x55);
            // SAFETY: laid out as the title's.
            let forgot = unsafe {
                forget(shows.as_mut_ptr() as usize, |reference| {
                    assert_eq!(reference, 0x55);
                    now
                })
            };
            let shows = std::hint::black_box(shows);
            assert_eq!(forgot, is);
            assert_eq!((shows[NUMBER / 8] as u32, shows[ANIMATIONS / 8]), if is { (u32::MAX, 0) } else { (5, last) });
        }
    }
}
