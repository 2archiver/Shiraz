//! Shiraz's brightness slider (F10, `LARP_EXPOSURE`): an exposure offset in
//! EV laid on the finished picture at present, before the interface planes
//! and the layer's panel go over it, so menus and the HUD keep their own
//! brightness. Off (0 EV) by default: the present then copies the picture
//! exactly as before and none of this runs.
//!
//! The offset multiplies the picture's linear light by 2^EV (SDR: gamma
//! 2.2 out and back; HDR10: through PQ), so +1 EV doubles it. It is drawn
//! by `planes`' own small shader, compiled at runtime: the title's
//! translated shaders and their cache are untouched.

use std::sync::atomic::{AtomicU32, Ordering};

/// The offset in EV as f32 bits (0.0, off, at start).
static EV: AtomicU32 = AtomicU32::new(0);

/// The furthest the slider goes either way, in EV.
pub const LIMIT: f32 = 2.0;

/// Sets the offset in EV, clamped to `-LIMIT..=LIMIT` (not finite: off).
pub fn ask(ev: f64) {
    let ev = clamp(ev);
    let was = f32::from_bits(EV.swap(ev.to_bits(), Ordering::Relaxed));
    if was != ev {
        tracing::info!(ev, "brightness: exposure offset set (0 is off)");
    }
}

fn clamp(ev: f64) -> f32 {
    if ev.is_finite() {
        (ev as f32).clamp(-LIMIT, LIMIT)
    } else {
        0.0
    }
}

/// The offset in EV.
pub fn ev() -> f32 {
    f32::from_bits(EV.load(Ordering::Relaxed))
}

/// Whether an offset other than 0 is set.
pub fn active() -> bool {
    ev().abs() > 1e-4
}

/// The multiplier on linear light, 1.0 when off.
pub(crate) fn multiplier() -> f32 {
    if active() { ev().exp2() } else { 1.0 }
}

/// For the settings menu: the offset and what it does to the light.
pub fn status() -> String {
    let ev = ev();
    if ev.abs() <= 1e-4 {
        "Off: the picture is shown as the game draws it.".to_owned()
    } else {
        format!(
            "{ev:+.2} EV: the scene's light x{:.2}; menus and HUD unchanged.",
            ev.exp2()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_is_clamped_and_off_by_default() {
        assert_eq!(clamp(0.0), 0.0);
        assert_eq!(clamp(5.0), LIMIT);
        assert_eq!(clamp(-5.0), -LIMIT);
        assert_eq!(clamp(f64::NAN), 0.0);
        assert_eq!(clamp(0.75), 0.75);
    }
}
