//! Shiraz: how a pad's own triggers feel to the game, in percent, as Shiraz 2.3 to 3.5 had it (`larp-hle` `gameinput/mnk.rs`, `shape_trigger`).
//! Sensitivity 100 and dead zone 0 pass a trigger on exactly as the pad reports it. Under the dead zone it reads as released; the rest of the travel
//! is stretched back over 0 to 1 and bent by the sensitivity: under 100 a half press gives less than half (50 gives a quarter), so a trigger that
//! jumps to full with a light touch takes more travel; over 100 the reverse. A full press stays full either way. Read from `controls.ini` at the
//! start (`lt_sensitivity`, `rt_sensitivity`, `trigger_deadzone`); who changes one writes it down.

use std::sync::atomic::{AtomicU32, Ordering};

pub const LT_KEY: &str = "lt_sensitivity";
pub const RT_KEY: &str = "rt_sensitivity";
pub const DEADZONE_KEY: &str = "trigger_deadzone";

pub const SENSITIVITY_LEAST: f32 = 25.0;
pub const SENSITIVITY_MOST: f32 = 150.0;
pub const DEADZONE_MOST: f32 = 40.0;
const AS_IT_IS: f32 = 100.0;

static LT: AtomicU32 = AtomicU32::new(0x42C8_0000); // 100.0
static RT: AtomicU32 = AtomicU32::new(0x42C8_0000);
static DEADZONE: AtomicU32 = AtomicU32::new(0);

fn load(at: &AtomicU32) -> f32 {
    f32::from_bits(at.load(Ordering::Relaxed))
}

/// A value as written (`60`, `60%`), within its limits; none when it is not a number.
pub fn parse(key: &str, text: &str) -> Option<f32> {
    let n = text.trim().trim_end_matches('%').trim().parse::<f32>().ok().filter(|n| n.is_finite())?;
    Some(if key == DEADZONE_KEY { n.clamp(0.0, DEADZONE_MOST) } else { n.clamp(SENSITIVITY_LEAST, SENSITIVITY_MOST) }.round())
}

/// As written in the file.
pub fn text(n: f32) -> String {
    format!("{n:.0}")
}

/// What the file says, or the defaults.
pub(crate) fn sync(get: impl Fn(&str) -> Option<String>) {
    for (key, at, default) in [(LT_KEY, &LT, AS_IT_IS), (RT_KEY, &RT, AS_IT_IS), (DEADZONE_KEY, &DEADZONE, 0.0)] {
        let n = get(key).as_deref().and_then(|t| parse(key, t)).unwrap_or(default);
        at.store(n.to_bits(), Ordering::Relaxed);
    }
}

/// One of them now.
pub fn get(key: &str) -> f32 {
    match key {
        LT_KEY => load(&LT),
        RT_KEY => load(&RT),
        _ => load(&DEADZONE),
    }
}

/// One of them, from now on (the caller writes it down).
pub fn set(key: &str, n: f32) {
    let n = parse(key, &n.to_string()).unwrap_or(if key == DEADZONE_KEY { 0.0 } else { AS_IT_IS });
    match key {
        LT_KEY => LT.store(n.to_bits(), Ordering::Relaxed),
        RT_KEY => RT.store(n.to_bits(), Ordering::Relaxed),
        DEADZONE_KEY => DEADZONE.store(n.to_bits(), Ordering::Relaxed),
        _ => {}
    }
}

/// One trigger reading (0 to 1) as the game gets it.
pub fn shape(value: f32, sensitivity: f32, deadzone: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    let value = value.clamp(0.0, 1.0);
    let sensitivity = sensitivity.clamp(SENSITIVITY_LEAST, SENSITIVITY_MOST);
    let deadzone = deadzone.clamp(0.0, DEADZONE_MOST) / 100.0;
    if sensitivity == AS_IT_IS && deadzone == 0.0 {
        return value;
    }
    if value <= deadzone {
        return 0.0;
    }
    ((value - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0).powf(AS_IT_IS / sensitivity)
}

/// The pad's two triggers as the game gets them.
pub(crate) fn triggers(left: f32, right: f32) -> (f32, f32) {
    let deadzone = load(&DEADZONE);
    (shape(left, load(&LT), deadzone), shape(right, load(&RT), deadzone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_3_5_shaped_them() {
        assert_eq!(shape(0.5, 100.0, 0.0), 0.5);
        assert!((shape(0.5, 50.0, 0.0) - 0.25).abs() < 1e-6);
        assert_eq!(shape(1.0, 50.0, 20.0), 1.0);
        assert_eq!(shape(0.1, 100.0, 20.0), 0.0);
        assert!((shape(0.6, 100.0, 20.0) - 0.5).abs() < 1e-6);
        assert_eq!(parse(LT_KEY, "10%"), Some(25.0));
        assert_eq!(parse(DEADZONE_KEY, "55"), Some(40.0));
    }
}
