//! A stutter with a beat: one long frame after every so many, over and over. For both renderers.
//!
//! A tester's graph showed a frame of 160 ms after every ten of 45 ms, and nothing in the log said so: a line for each long frame names what held that
//! one up, and only for the first of some seconds, so the beat itself cannot be read from them. What comes back after the same time each time has one
//! cause, and its time and what is longer in those frames than in the others are what tells it. So this looks at the last half minute of frames and
//! says both, in one line.
//!
//! It changes nothing but the log. `SHIRAZ_BEAT=0`: not looked for. (Shiraz's own.)

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::time::Duration;

/// The frames looked at together.
const OVER: Duration = Duration::from_secs(30);
/// Fewer say nothing.
const FRAMES: usize = 120;
/// Fewer long ones are no beat.
const LONG: usize = 12;
/// So many of the times between two long ones have to be as the one in the middle, give or take a fifth.
const ALIKE: f64 = 0.7;
/// A session hears of it so often, and of the same beat again only after so many looks.
const SAID: u32 = 8;
const AGAIN: u32 = 10;

struct Frame<const N: usize> {
    took: f64,
    /// How long each kind held it up, all threads together (milliseconds).
    held: [f64; N],
}

/// The frames of one renderer.
pub struct Beat<const N: usize> {
    names: [&'static str; N],
    /// What the sums stood at when the last frame ended (nanoseconds).
    before: Option<[u64; N]>,
    frames: VecDeque<Frame<N>>,
    gone: f64,
    said: u32,
    /// The time between the long ones when it was last said (milliseconds), and how many looks there were since.
    last: Option<(f64, u32)>,
}

impl<const N: usize> Beat<N> {
    /// `names`: what each of the sums given to [`Beat::frame`] is.
    pub const fn new(names: [&'static str; N]) -> Beat<N> {
        Beat { names, before: None, frames: VecDeque::new(), gone: 0.0, said: 0, last: None }
    }

    /// Another frame of the world is over (`play`), and what held frames up since the start (nanoseconds). A line for the log if there was a beat.
    pub fn frame(&mut self, play: bool, took: Duration, sums: [u64; N]) -> Option<String> {
        let before = self.before.replace(sums);
        if !play || self.said >= SAID || !on() {
            // (A menu between two frames of the world is no frame, and half of each is no half minute.)
            self.clear();
            return None;
        }
        let mut held = [0.0; N];
        for ((to, now), was) in held.iter_mut().zip(sums).zip(before.unwrap_or(sums)) {
            *to = now.saturating_sub(was) as f64 / 1e6;
        }
        let took = took.as_secs_f64() * 1e3;
        self.gone += took;
        self.frames.push_back(Frame { took, held });
        if self.gone < OVER.as_secs_f64() * 1e3 {
            return None;
        }
        let found = self.look();
        self.clear();
        let (apart, line) = found?;
        if let Some((then, looks)) = &mut self.last {
            *looks += 1;
            if (apart / *then - 1.0).abs() < 0.25 && *looks < AGAIN {
                return None;
            }
        }
        self.last = Some((apart, 0));
        self.said += 1;
        Some(line)
    }

    fn clear(&mut self) {
        self.frames.clear();
        self.gone = 0.0;
    }

    /// The time between the long ones (milliseconds), and what to say, if they come with a beat.
    fn look(&self) -> Option<(f64, String)> {
        if self.frames.len() < FRAMES {
            return None;
        }
        let usual = middle(self.frames.iter().map(|f| f.took))?;
        let long = |f: &Frame<N>| f.took > 1.6 * usual && f.took > usual + 25.0;
        // The time and the frames from the end of each long one to the end of the next.
        let (mut apart, mut between, mut since) = (Vec::new(), Vec::new(), None);
        let mut count = 0;
        for f in &self.frames {
            since = since.map(|(ms, n)| (ms + f.took, n + 1));
            if long(f) {
                count += 1;
                if let Some((ms, n)) = since.replace((0.0, 0)) {
                    apart.push(ms);
                    between.push(f64::from(n));
                }
            }
        }
        if count < LONG {
            return None;
        }
        let share = |of: &[f64]| {
            let middle = middle(of.iter().copied())?;
            Some((middle, of.iter().filter(|&&ms| (ms / middle - 1.0).abs() <= 0.2).count() as f64 / of.len() as f64))
        };
        let ((every, by_time), (frames, by_frames)) = (share(&apart)?, share(&between)?);
        // One after another is no beat: then it is the usual frames that are short.
        if by_time.max(by_frames) < ALIKE || frames < 3.0 {
            return None;
        }
        let of = |is_long: bool, what: &dyn Fn(&Frame<N>) -> f64| {
            let (sum, n) = self.frames.iter().filter(|f| long(f) == is_long).fold((0.0, 0), |(sum, n), f| (sum + what(f), n + 1));
            sum / f64::from(n.max(1))
        };
        let (took, others) = (of(true, &|f| f.took), of(false, &|f| f.took));
        let mut line = format!(
            "a stutter with a beat: every {:.2} s one frame takes {took:.0} ms and the {:.0} between take {others:.0}, {count} times in {:.0} s \
             ({:.0} % as regular by the clock, {:.0} % by frames)",
            every / 1e3,
            frames - 1.0,
            self.gone / 1e3,
            by_time * 100.0,
            by_frames * 100.0,
        );
        let mut more: Vec<_> = (0..N).map(|k| (of(true, &|f| f.held[k]) - of(false, &|f| f.held[k]), self.names[k])).filter(|m| m.0 >= 5.0).collect();
        more.sort_by(|a, b| b.0.total_cmp(&a.0));
        if more.is_empty() {
            line.push_str("; nothing of ours takes longer in them: the game itself, the driver, Windows or another program");
        } else {
            line.push_str("; longer in them, all threads together:");
            for (i, (ms, name)) in more.iter().take(4).enumerate() {
                let _ = write!(line, "{} {name} {ms:.0} ms", if i > 0 { "," } else { "" });
            }
        }
        Some((every, line))
    }
}

fn middle(of: impl Iterator<Item = f64>) -> Option<f64> {
    let mut all: Vec<_> = of.collect();
    if all.is_empty() {
        return None;
    }
    let n = all.len() / 2;
    Some(*all.select_nth_unstable_by(n, f64::total_cmp).1)
}

fn on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| crate::fixes::switch::on_by_default("SHIRAZ_BEAT"));
    *ON
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said of frames that take so long each, with so much spent on each of two kinds in them.
    fn said(beat: &mut Beat<2>, frames: impl Iterator<Item = (f64, [f64; 2])>) -> Vec<String> {
        let mut sums = beat.before.unwrap_or_default();
        frames
            .filter_map(|(ms, held)| {
                sums.iter_mut().zip(held).for_each(|(sum, ms)| *sum += (ms * 1e6) as u64);
                beat.frame(true, Duration::from_secs_f64(ms / 1e3), sums)
            })
            .collect()
    }

    fn new() -> Beat<2> {
        Beat::new(["asleep until the card was so far", "handing lists over"])
    }

    #[test]
    fn a_long_frame_after_every_ten_is_said_with_what_it_waited_for() {
        let tenth = |n: usize| (0..n).map(|i| if i % 11 == 10 { (160.0, [110.0, 2.0]) } else { (45.0, [3.0, 1.5]) });
        let mut beat = new();
        let lines = said(&mut beat, tenth(600));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("a stutter with a beat: every 0.61 s one frame takes 160 ms and the 10 between take 45, "), "{}", lines[0]);
        assert!(lines[0].ends_with("; longer in them, all threads together: asleep until the card was so far 107 ms"), "{}", lines[0]);
        // The same one is not said again at once, and only so often in all.
        assert!(said(&mut beat, tenth(600)).is_empty());
        assert!(said(&mut beat, tenth(60_000)).len() < SAID as usize);
        // Nothing of ours in it.
        let lines = said(&mut new(), (0..600).map(|i| (if i % 11 == 10 { 160.0 } else { 45.0 }, [3.0, 1.0])));
        assert!(lines[0].ends_with("the game itself, the driver, Windows or another program"), "{}", lines[0]);
    }

    #[test]
    fn a_beat_of_the_clock_is_one_also_where_the_frames_are_uneven() {
        // Whatever frame is at work each half second takes 90 ms more.
        let (mut at, mut next, mut i) = (0.0, 500.0, 0u32);
        let frames = std::iter::from_fn(|| {
            i += 1;
            let usual = [30.0, 42.0, 36.0, 51.0, 33.0][i as usize % 5];
            let ms = if at + usual > next { usual + 90.0 } else { usual };
            at += ms;
            while next <= at {
                next += 500.0;
            }
            (at < 31_000.0).then_some((ms, [0.0, 0.0]))
        });
        let lines = said(&mut new(), frames);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("a stutter with a beat: every 0.5"), "{}", lines[0]);
    }

    #[test]
    fn long_frames_without_a_beat_even_ones_and_menus_say_nothing() {
        // Now and then, as new places bring them.
        let gaps = [3, 40, 7, 19, 2, 61, 11, 28, 5, 90, 14, 33, 4, 50, 9, 24];
        let now_and_then = gaps.iter().cycle().flat_map(|&n| (0..n).map(move |i| (if i == 0 { 200.0 } else { 33.0 }, [0.0, 0.0])));
        assert!(said(&mut new(), now_and_then.take(3000)).is_empty());
        assert!(said(&mut new(), (0..3000).map(|i| (33.0 + f64::from(i % 7), [1.0, 1.0]))).is_empty());
        // Every other one long is how this game is shown at 20 a second on a 60 Hz screen.
        assert!(said(&mut new(), (0..3000).map(|i| (if i % 2 == 0 { 33.0 } else { 66.0 }, [1.0, 1.0]))).is_empty());
        let mut beat = new();
        for i in 0..3000 {
            let ms = if i % 11 == 10 { 160 } else { 45 };
            assert_eq!(beat.frame(false, Duration::from_millis(ms), [0; 2]), None);
        }
    }
}
