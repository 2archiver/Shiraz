//! A line in the log when slow motion begins and when it ends (focus, the weapon wheel), with what makes the picture then: the upscaler, the frame
//! generator and how the renderer lays out the textures that share memory (Shiraz 3.9). Blocks over focus came with one of those and not another more
//! than once, and nothing in a log said when focus was on. It only reads the game's own rate of time.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The rate the game's clock runs at, 1 as a rule (an f32; build 1.0.2.1; darner-coop's table of addresses, joeplenty, MIT).
pub(crate) const RATE: usize = 0x6df_5b80;

/// The rate as it was last read, a float's bits.
static NOW: AtomicU32 = AtomicU32::new(1f32.to_bits());

/// The rate of time in percent, a moment ago.
pub fn percent() -> u32 {
    (f32::from_bits(NOW.load(Relaxed)) * 100.0) as u32
}

/// What makes the picture, as the renderer says it.
static PICTURE: OnceLock<fn() -> String> = OnceLock::new();

pub fn told_by(picture: fn() -> String) {
    let _ = PICTURE.set(picture);
}

#[derive(Debug, PartialEq)]
enum Told {
    Began(f32),
    Ended { lasted: Duration, slowest: f32 },
}

#[derive(Default)]
struct Watch {
    /// Since when, for how many looks, and the lowest rate.
    slow: Option<(Instant, u32, f32)>,
}

impl Watch {
    fn look(&mut self, rate: f32, now: Instant) -> Option<Told> {
        // (0 is a pause.)
        let slow = (0.01..0.9).contains(&rate);
        match &mut self.slow {
            None if slow => self.slow = Some((now, 1, rate)),
            Some((_, looks, slowest)) if slow => {
                (*looks, *slowest) = (*looks + 1, slowest.min(rate));
                // (One such look is none yet.)
                return (*looks == 2).then_some(Told::Began(rate));
            }
            Some((since, looks, slowest)) if rate > 0.95 => {
                let told = Told::Ended { lasted: now.saturating_duration_since(*since), slowest: *slowest };
                let long = *looks > 1;
                self.slow = None;
                return long.then_some(told);
            }
            _ => {}
        }
        None
    }
}

/// Some 20 times a second ([`crate::look`]). The rate, if it can be read.
pub(crate) fn look(base: usize, now: Instant) -> Option<f32> {
    static WATCH: Mutex<Watch> = Mutex::new(Watch { slow: None });
    let mut bytes = [0; 4];
    let rate = crate::fixes::mem::read(base + RATE, &mut bytes).then(|| f32::from_le_bytes(bytes))?;
    NOW.store(rate.to_bits(), Relaxed);
    let picture = || PICTURE.get().map_or_else(String::new, |says| says());
    match WATCH.lock().unwrap_or_else(|e| e.into_inner()).look(rate, now) {
        Some(Told::Began(rate)) => tracing::info!("slow motion (focus or a wheel) begins, time at {:.0} %: {}", rate * 100.0, picture()),
        Some(Told::Ended { lasted, slowest }) => {
            tracing::info!("slow motion ends after {:.1} s, time at {:.0} % at the slowest: {}", lasted.as_secs_f32(), slowest * 100.0, picture());
        }
        None => {}
    }
    Some(rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_once_and_ends_once() {
        let (mut watch, now) = (Watch::default(), Instant::now());
        let mut told = Vec::new();
        // The world, a pause, focus that comes and goes in steps, one odd frame, and what makes no sense.
        for (n, rate) in [1.0, 0.0, 0.0, 1.0, 0.92, 0.6, 0.3, 0.3, 0.93, 1.0, 1.0, 0.5, 1.0, f32::NAN, 7.0].into_iter().enumerate() {
            told.extend(watch.look(rate, now + Duration::from_millis(100 * n as u64)));
        }
        assert_eq!(told, [Told::Began(0.3), Told::Ended { lasted: Duration::from_millis(400), slowest: 0.3 }]);
    }
}
