//! How fine a texture is asked for with fewer levels than the game's own choice, for both renderers.
//!
//! The game asks for one of four bands, 3 the finest, by a texture's distance (squared) against thresholds; one band is one level. Every band less one
//! took the finest level of all of them, the road under the player's feet and the car he sits in too. With `levels` fewer a texture is now asked for as
//! the game asks for one 2^`levels` times as far away: what is right before the camera stays whole, and nothing is coarser than it was.
//!
//! The rule is Mandy's (`6a884d4ff`, GPL-3.0-or-later).

/// The game's own band. (What cannot be compared counts as past every threshold, as in the game's.)
pub fn own(distance: f32, thresholds: &[f32]) -> u32 {
    3u32.saturating_sub(thresholds.iter().position(|&t| t > distance).unwrap_or(thresholds.len()) as u32)
}

/// The band with `levels` fewer.
pub fn fewer(distance: f32, thresholds: &[f32], levels: u32) -> u32 {
    let band = own(distance, thresholds);
    match levels.min(3) {
        0 => band,
        levels => own(distance * (1u32 << (2 * levels)) as f32, thresholds).max(band.saturating_sub(levels)).min(band),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_right_before_the_camera_stays_whole() {
        // (Four times apart, as the game has them.)
        let at = |distance, levels| fewer(distance, &[100.0, 400.0, 1600.0], levels);
        assert_eq!([10.0, 99.0, 300.0, 1500.0, 9000.0].map(|d| at(d, 0)), [3, 3, 2, 1, 0]);
        assert_eq!([10.0, 24.0, 26.0, 99.0, 300.0, 1500.0, 9000.0].map(|d| at(d, 1)), [3, 3, 2, 2, 1, 0, 0]);
        assert_eq!([6.0, 7.0, 99.0, 300.0].map(|d| at(d, 2)), [3, 2, 1, 0]);
        assert_eq!((fewer(5.0, &[], 1), at(f32::NAN, 1)), (3, 0));
    }
}
