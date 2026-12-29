//! HUD placement (F10, Picture), off by default in Shiraz: while the F9 panel shows in the top left corner, the health bar's rows are drawn below it or
//! beside it. How far, and how they are found, is the same in both renderers (`crates/shiraz-fixes/src/health_bar.rs`); the interface is laid over the
//! frame by [`crate::planes`].
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[path = "../../shiraz-fixes/src/health_bar.rs"]
pub(crate) mod health_bar;
pub(crate) use health_bar::HLSL;

/// The setting's value, the bits of it.
static MODE: AtomicU64 = AtomicU64::new(0);
/// How far the rows move (two `f32`s, [`health_bar::moved`]); 0: they do not.
static MOVED: AtomicU64 = AtomicU64::new(0);

/// The HUD placement setting's value (the settings give the default, off, when none is chosen).
pub fn ask_placement(value: f64) {
    MODE.store(value.to_bits(), Relaxed);
}

/// The F9 panel was drawn at `panel` (left, top, width, height) on an output of the size `output`.
pub(crate) fn note_fps_panel(panel: [u32; 4], output: [u32; 2]) {
    let full = crate::overlay::perf::size() == crate::overlay::perf::Size::Full;
    let [x, y] = health_bar::moved(f64::from_bits(MODE.load(Relaxed)), full, panel, output).unwrap_or([0.0; 2]);
    MOVED.store(u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32, Relaxed);
}

/// The F9 panel is hidden.
pub(crate) fn clear_fps_panel() {
    MOVED.store(0, Relaxed);
}

/// How far the health bar's rows move to the right and down, in shares of the interface's height; 0: they stay.
pub(crate) fn moved() -> [f32; 2] {
    let packed = MOVED.load(Relaxed);
    [packed as u32, (packed >> 32) as u32].map(f32::from_bits)
}
