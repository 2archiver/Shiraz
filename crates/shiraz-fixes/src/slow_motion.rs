//! A line in the log when slow motion begins and when it ends (focus, the weapon wheel), with what makes the picture then: the upscaler, the frame
//! generator and how the renderer lays out the textures that share memory (Shiraz 3.9). Blocks over focus came with one of those and not another more
//! than once, and nothing in a log said when focus was on. It only reads the game's own rate of time.
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The rate the game's clock runs at, 1 as a rule (an f32; build 1.0.2.1; darner-coop's table of addresses, joeplenty, MIT).
pub(crate) const RATE: usize = 0x6df_5b80;

/// What makes the picture, as the renderer says it.
static PICTURE: OnceLock<fn() -> String> = OnceLock::new();

pub fn told_by(picture: fn() -> String) {
    let _ = PICTURE.set(picture);
}

#[derive(Debug, PartialEq)]
enum Told {
    Began(f32),
    Ended { lasted: Duration, frames: u32, slowest: f32 },
}

#[derive(Default)]
struct Watch {
    /// Since when, for how many frames, and the lowest rate.
    slow: Option<(Instant, u32, f32)>,
}

impl Watch {
    fn look(&mut self, rate: f32, now: Instant) -> Option<Told> {
        // (0 is a pause.)
        let slow = (0.01..0.9).contains(&rate);
        match &mut self.slow {
            None if slow => self.slow = Some((now, 1, rate)),
            Some((_, frames, slowest)) if slow => {
                (*frames, *slowest) = (*frames + 1, slowest.min(rate));
                // (One such frame is none yet.)
                return (*frames == 2).then_some(Told::Began(rate));
            }
            Some((since, frames, slowest)) if rate > 0.95 => {
                let told = Told::Ended { lasted: now.saturating_duration_since(*since), frames: *frames, slowest: *slowest };
                let long = *frames > 1;
                self.slow = None;
                return long.then_some(told);
            }
            _ => {}
        }
        None
    }
}

/// Once a frame of the world, on the thread that asks for it.
pub(crate) fn frame(base: usize, now: Instant) {
    static WATCH: Mutex<Watch> = Mutex::new(Watch { slow: None });
    let mut bytes = [0; 4];
    if !crate::fixes::mem::read(base + RATE, &mut bytes) {
        return;
    }
    let picture = || PICTURE.get().map_or_else(String::new, |says| says());
    match WATCH.lock().unwrap_or_else(|e| e.into_inner()).look(f32::from_le_bytes(bytes), now) {
        Some(Told::Began(rate)) => tracing::info!("slow motion (focus or a wheel) begins, time at {:.0} %: {}", rate * 100.0, picture()),
        Some(Told::Ended { lasted, frames, slowest }) => {
            tracing::info!("slow motion ends after {:.1} s and {frames} frames, time at {:.0} % at the slowest: {}", lasted.as_secs_f32(), slowest * 100.0, picture());
        }
        None => {}
    }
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
        assert_eq!(told, [Told::Began(0.3), Told::Ended { lasted: Duration::from_millis(400), frames: 3, slowest: 0.3 }]);
    }
}
