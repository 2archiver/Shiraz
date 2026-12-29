//! The loading screen does not hold up what it is there for (`SHIRAZ_LOADING`).
//!
//! While the game loads, one thread draws the loading screen and goes on with the load in between. Before each picture it asks whether it is time for
//! one, and the game's answer waits until it is: most of a frame's time at every picture, asleep and then awake, in which the load stands. The answer
//! is given at once now ("not yet"), so the load goes on, and the screen has its 60 pictures a second.
//!
//! Only the one call of the loading screen's own update is changed. How much sooner a load ends goes by how much of it is that thread's work; what
//! waits for the drive waits as before.
//!
//! From Mandy (`leonida-sooner/src/loads.rs`), after PengVIn's `loading.rs` by way of KittenSX (all GPL-3.0-or-later).

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The call, and the function it calls.
const ASKS: usize = 0x4FD_1B5F;
const WAITS: usize = 0x12_0530;

/// From one picture of the loading screen to the next.
const PICTURE: Duration = Duration::from_micros(16_600);
/// Asleep before it is asked again: the threads that read and unpack want the processor.
const PAUSE: Duration = Duration::from_micros(100);

/// Whether it is too early for a picture that comes `now`, after the one at `last`.
fn early(last: &mut Option<Instant>, now: Instant) -> bool {
    let early = last.is_some_and(|last| now.saturating_duration_since(last) < PICTURE);
    if !early {
        *last = Some(now);
    }
    early
}

/// In place of the call: 1, there is no picture yet.
extern "system" fn too_early() -> u8 {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let early = early(&mut LAST.lock().unwrap_or_else(PoisonError::into_inner), Instant::now());
    if early {
        std::thread::sleep(PAUSE);
    }
    u8::from(early)
}

/// `call WAITS`, as it stands at [`ASKS`].
fn call() -> [u8; 5] {
    let [a, b, c, d] = (WAITS as i32 - (ASKS as i32 + 5)).to_le_bytes();
    [0xE8, a, b, c, d]
}

/// Before the game runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_LOADING") {
        tracing::info!("loading screen: the load waits for its pictures as the game has it (SHIRAZ_LOADING)");
        return;
    }
    if blake3_hex != super::BUILD {
        return;
    }
    // SAFETY: a direct call of this exact image, compared by the call, of a function without arguments that answers with a byte; no code of the game's
    // runs yet.
    match unsafe { super::place::call_site(base + ASKS, &call(), too_early as *const () as usize) } {
        Ok(()) => tracing::debug!("loading screen: the load does not wait for its pictures"),
        Err(e) => tracing::warn!("loading screen: left as the game has it: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_sixty_times_a_second_and_nothing_waits_for_it() {
        let begin = Instant::now();
        let mut last = None;
        let pictures = (0..10_000).filter(|&n| !early(&mut last, begin + Duration::from_micros(100 * n))).count();
        assert!((59..=61).contains(&pictures), "{pictures} in a second");
    }

    #[test]
    fn the_call_is_the_one_to_the_games_limiter() {
        let call = call();
        let far = i32::from_le_bytes(call[1..].try_into().unwrap());
        assert_eq!((call[0], (ASKS as i32 + 5 + far) as usize), (0xE8, WAITS));
    }
}
