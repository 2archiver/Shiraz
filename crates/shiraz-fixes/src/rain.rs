//! Falling rain that can be seen: how large the picture is that a drop is drawn in, for the two vertex programs that keep a drop from being thinner
//! than a pixel (`emit/lower/rain.rs` in both converters).
//!
//! `SHIRAZ_RAIN=0`: the drops stay as thin as the game draws them.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SHIRAZ_RAIN").ok().is_none_or(|v| v.trim() != "0"))
}

/// Half the width (`side` 0) or the height (1) of what a drop is drawn in, as the bits of an `f32`. Nought without a size that is one, which leaves the
/// drops as they are.
pub fn half(width: f32, height: f32, side: u32) -> u32 {
    if !on() {
        return 0;
    }
    let half = of(width, height, side);
    static SAID: AtomicBool = AtomicBool::new(false);
    if half != 0 && !SAID.load(Relaxed) && !SAID.swap(true, Relaxed) {
        tracing::info!("rain: the game draws falling drops, in a picture of {width}x{height}: none is thinner than a pixel (SHIRAZ_RAIN=0 leaves them as they are)");
    }
    half
}

fn of(width: f32, height: f32, side: u32) -> u32 {
    let is = |v: f32| v.is_finite() && v > 0.0;
    match side {
        0 | 1 if is(width) && is(height) => ([width, height][side as usize] * 0.5).to_bits(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_each_side_or_nought() {
        assert_eq!([0, 1, 2].map(|side| f32::from_bits(of(960.0, 544.0, side))), [480.0, 272.0, 0.0]);
        for broken in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!([of(broken, 544.0, 1), of(960.0, broken, 0)], [0, 0], "{broken}");
        }
    }
}
