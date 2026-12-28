//! How fast the game's own clock runs against real time, for the log
//! (Shiraz's own; `SHIRAZ_GAME_SPEED_LOG=0` leaves it out). The game steps
//! its world by a frame step it keeps in a global (the one the weather fix
//! already reads for this build); when a frame takes longer than the most the
//! game lets one step be, the world falls behind real time. At each of the
//! game's presents the step is read once and added up, and every 30 seconds
//! the log says how many seconds of game time passed in how many real ones.
//! It only reads: nothing in the game changes.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Where the game's frame step lives (0: not known for this build, or off).
static STEP_AT: AtomicUsize = AtomicUsize::new(0);

/// How often a line is written.
const EVERY: Duration = Duration::from_secs(30);

/// Watches the game's frame step at `address` (a 4-byte aligned `f32` in the
/// title's image, in seconds). Called once, before the title runs.
pub fn watch(address: usize) {
    if address == 0 || address % 4 != 0 || !switch_on(std::env::var("SHIRAZ_GAME_SPEED_LOG").ok().as_deref()) {
        return;
    }
    STEP_AT.store(address, Relaxed);
    tracing::info!("game speed: the game's frame step is read at each present for the log (SHIRAZ_GAME_SPEED_LOG=0 off)");
}

fn switch_on(value: Option<&str>) -> bool {
    !value.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

#[derive(Default)]
struct Window {
    since: Option<Instant>,
    frames: u32,
    game: f64,
    largest: f32,
    at_largest: u32,
}

impl Window {
    /// One present's step, in seconds; steps that are not a plausible
    /// frame's (not finite, below 0, a second or more) are counted as 0.
    fn add(&mut self, step: f32) {
        let step = if step.is_finite() && (0.0..1.0).contains(&step) { step } else { 0.0 };
        self.frames += 1;
        self.game += f64::from(step);
        if step > self.largest {
            self.largest = step;
            self.at_largest = 1;
        } else if step == self.largest && step > 0.0 {
            self.at_largest += 1;
        }
    }

    /// The share of real time the game's clock ran over `real` seconds.
    fn speed(&self, real: f64) -> f64 {
        if real > 0.0 { self.game / real } else { 0.0 }
    }
}

static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

/// Shiraz 3.0: the game's clock since the start, added up from its steps, in microseconds.
static GAME_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The game's clock since the start, in microseconds; `None` where the step is not read (another
/// build, or `SHIRAZ_GAME_SPEED_LOG=0`). For the cutscene line (`larp_hle::screentimes`).
pub fn game_time_us() -> Option<u64> {
    (STEP_AT.load(Relaxed) != 0).then(|| GAME_US.load(Relaxed))
}

/// At each of the game's presents.
pub(crate) fn frame() {
    let at = STEP_AT.load(Relaxed);
    if at == 0 {
        return;
    }
    // SAFETY: an aligned f32 global in the title's mapped image, at the offset
    // this build's hook table names; read only.
    let step = unsafe { (at as *const f32).read_volatile() };
    if step.is_finite() && (0.0..1.0).contains(&step) {
        GAME_US.fetch_add((f64::from(step) * 1e6) as u64, Relaxed);
    }
    let now = Instant::now();
    let mut slot = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let window = slot.get_or_insert_with(Window::default);
    let since = *window.since.get_or_insert(now);
    window.add(step);
    let real = now.duration_since(since);
    if real < EVERY {
        return;
    }
    let real = real.as_secs_f64();
    tracing::info!(
        "game speed: {:.1} s of game time in {real:.1} s ({:.0}% of real time) over {} frames; largest step {:.3} s, \
         {} frames at it (menus, pauses and loading count as slow)",
        window.game,
        window.speed(real) * 100.0,
        window.frames,
        window.largest,
        window.at_largest,
    );
    *window = Window { since: Some(now), ..Window::default() };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_speed_adds_the_steps_against_real_time() {
        let mut w = Window::default();
        // Ten frames of 0.1 s each in one real second: full speed.
        for _ in 0..10 {
            w.add(0.1);
        }
        assert!((w.speed(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(w.largest, 0.1);
        assert_eq!(w.at_largest, 10);
        // The same ten frames over 1.06 s: the game fell behind.
        assert!((w.speed(1.06) - 0.943).abs() < 1e-3);
        // Nonsense steps count as no game time but still as frames.
        w.add(f32::NAN);
        w.add(-1.0);
        w.add(5.0);
        assert_eq!(w.frames, 13);
        assert!((w.speed(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(w.speed(0.0), 0.0);
        assert!(switch_on(None));
        assert!(!switch_on(Some("0")));
        assert!(!switch_on(Some(" OFF ")));
    }
}
