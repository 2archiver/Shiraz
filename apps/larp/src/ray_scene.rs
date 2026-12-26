// Shiraz 3.6: ported from Coroq 1.5.1 (f0fef15, https://oak.radicle.garden/z4UZCHMaBaq3yLXwHoG1q5DXVQL5U.git,
// by the Coroq contributors, GPL-3.0-or-later), engine/apps/coroq-engine/src/hooks/ray_scene.rs. Changed
// for Shiraz: the loader's crate, the switch (`SHIRAZ_RAY_SCENE_REST`, no comparison turns), Shiraz's
// own test of when nothing reads the scene (`larp_gpu::nort::title_structures_unused`), and the log
// line, which also gives how long the title's call took.

//! While nothing reads the title's ray-tracing scene (no inline ray queries on the card, every ray
//! of a translated walk a miss), the title's task that prepares that scene each picture rests, in
//! the form the title itself has for its menus (build 1.0.2.1 only).
//!
//! The title asks one function whether the task has its own queue (title+0x1F91A00, called at
//! title+0x325EDD8), and then prepares the scene (title+0x16EF290, called at title+0x93CD9C) in
//! full or at rest by its argument. Both calls are ours: the first answers 0 while the scene is
//! unused, the second then passes 0 (at rest). Every other picture is the title's as it was. Coroq
//! measured 6 to 7 ms less CPU work a picture on 6 cores with an RTX 5080 and the same picture.
//! `SHIRAZ_RAY_SCENE_REST=0` leaves it as it was. Nothing is placed unless every byte read matches.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::{Acquire, Relaxed, Release}};
use std::time::Instant;

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "SHIRAZ_RAY_SCENE_REST";

const PREPARES: usize = 0x16E_F290;
const PREPARED: (usize, [u8; 5]) = (0x93_CD9C, [0xE8, 0xEF, 0x24, 0xDB, 0x00]);
const IN_FULL_OR_AT_REST: (usize, [u8; 8]) = (0x16E_F2FD, [0x84, 0xC9, 0x0F, 0x84, 0xCF, 0x28, 0x00, 0x00]);
const HAS_ITS_OWN_QUEUE: usize = 0x1F9_1A00;
const ASKED: (usize, [u8; 5]) = (0x325_EDD8, [0xE8, 0x23, 0x2C, 0xD3, 0xFE]);

static PREPARES_AT: AtomicUsize = AtomicUsize::new(0);
static HAS_ITS_OWN_QUEUE_AT: AtomicUsize = AtomicUsize::new(0);
static AT_REST: AtomicBool = AtomicBool::new(false);

/// Pictures asked in full, those of them rested, and the time (ns) of the title's call in each case.
static PICTURES: AtomicU64 = AtomicU64::new(0);
static RESTED: AtomicU64 = AtomicU64::new(0);
static RESTED_NS: AtomicU64 = AtomicU64::new(0);
static FULL_NS: AtomicU64 = AtomicU64::new(0);

extern "system" fn has_its_own_queue() -> u8 {
    let rests = larp_gpu::nort::title_structures_unused();
    AT_REST.store(rests, Relaxed);
    if rests {
        return 0;
    }
    // SAFETY: the title's own function at this build's address, with its own signature.
    let title: extern "system" fn() -> u8 = unsafe { std::mem::transmute(HAS_ITS_OWN_QUEUE_AT.load(Acquire)) };
    title()
}

extern "system" fn prepare(in_full: u8) {
    let rests = AT_REST.load(Relaxed);
    // SAFETY: as above.
    let title: extern "system" fn(u8) = unsafe { std::mem::transmute(PREPARES_AT.load(Acquire)) };
    let began = Instant::now();
    title(if rests { 0 } else { in_full });
    if in_full != 0 {
        count(rests, began.elapsed().as_nanos() as u64);
    }
}

fn count(rests: bool, ns: u64) {
    let pictures = PICTURES.fetch_add(1, Relaxed) + 1;
    if rests {
        RESTED.fetch_add(1, Relaxed);
        RESTED_NS.fetch_add(ns, Relaxed);
    } else {
        FULL_NS.fetch_add(ns, Relaxed);
    }
    if said_at(pictures) {
        let rested = RESTED.load(Relaxed);
        let full = pictures - rested;
        let ms = |ns: u64, n: u64| if n == 0 { 0.0 } else { ns as f64 / n as f64 / 1e6 };
        tracing::info!(
            rested,
            pictures,
            rest_ms = format_args!("{:.2}", ms(RESTED_NS.load(Relaxed), rested)),
            full_ms = format_args!("{:.2}", ms(FULL_NS.load(Relaxed), full)),
            "ray scene: the title's scene for the rays rested in {rested} of the {pictures} pictures that asked for it, as \
             nothing reads it (no ray queries on the card, every ray a miss); its call took {:.2} ms a picture at rest and \
             {:.2} ms in the {full} it ran in full ({SWITCH}=0: in full in every picture)",
            ms(RESTED_NS.load(Relaxed), rested),
            ms(FULL_NS.load(Relaxed), full)
        );
    }
}

/// At 64, 128, 256 ... pictures, then every 8192.
fn said_at(pictures: u64) -> bool {
    pictures >= 64 && ((pictures.is_power_of_two() && pictures <= 8192) || pictures % 8192 == 0)
}

fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| ["0", "off", "false", "no"].iter().any(|off| v.trim().eq_ignore_ascii_case(off)))
}

/// # Safety
/// `base` is the title image of build 1.0.2.1, mapped, before any title code runs.
unsafe fn place(base: usize) -> Result<(), String> {
    let known: [(usize, &[u8]); 3] =
        [(PREPARED.0, &PREPARED.1), (ASKED.0, &ASKED.1), (IN_FULL_OR_AT_REST.0, &IN_FULL_OR_AT_REST.1)];
    for (rva, bytes) in known {
        // SAFETY: code of the mapped image; read only.
        let found = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) };
        if found != bytes {
            return Err(format!("other code at title+{rva:#x}"));
        }
    }
    PREPARES_AT.store(base + PREPARES, Release);
    HAS_ITS_OWN_QUEUE_AT.store(base + HAS_ITS_OWN_QUEUE, Release);
    let to = |(at, call): (usize, [u8; 5]), hook: usize| {
        // SAFETY: a direct call of this image whose five bytes were compared; no title code runs yet.
        unsafe { larp_loader::call_site(base + at, &call, hook) }.map_err(|e| format!("title+{at:#x}: {e}"))
    };
    to(PREPARED, prepare as *const () as usize)?;
    to(ASKED, has_its_own_queue as *const () as usize)
}

pub fn install(blake3_hex: &str, base: usize) {
    const AS_BEFORE: &str = "the title prepares its scene for the rays in every picture, read or not";
    if !wanted(std::env::var(SWITCH).ok().as_deref()) {
        tracing::info!("ray scene: {AS_BEFORE} ({SWITCH}=0)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(BUILD) {
        tracing::info!("ray scene: not known for this build: {AS_BEFORE}");
        return;
    }
    // SAFETY: this build's image, before the title runs.
    match unsafe { place(base) } {
        Ok(()) => tracing::info!(
            "ray scene: while nothing reads it (no ray queries on the card, every ray a miss), the title's task that \
             prepares its scene for the rays rests, in the form the title has for its menus ({SWITCH}=0: it works in \
             every picture; after Coroq 1.5.1)"
        ),
        Err(why) => tracing::warn!("ray scene: {why}: {AS_BEFORE}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_turns_it_off_only_when_asked() {
        assert!(wanted(None));
        assert!(wanted(Some("1")));
        assert!(!wanted(Some("0")));
        assert!(!wanted(Some(" OFF ")));
    }

    #[test]
    fn the_line_comes_early_then_now_and_then() {
        assert!(!said_at(32));
        assert!(said_at(64));
        assert!(said_at(4096));
        assert!(!said_at(12288));
        assert!(said_at(16384));
        assert!(said_at(24576));
        assert!(!said_at(24577));
    }

    #[test]
    fn the_calls_named_are_the_ones_they_call() {
        let target = |(at, call): (usize, [u8; 5])| (at + 5).wrapping_add(i32::from_le_bytes([call[1], call[2], call[3], call[4]]) as isize as usize);
        assert_eq!(target(PREPARED), PREPARES);
        assert_eq!(target(ASKED), HAS_ITS_OWN_QUEUE);
    }
}
