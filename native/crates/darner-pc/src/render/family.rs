//! The pipelines of one effect: the same vertex program with many pixel programs, which the engine draws with in the same frame when it first wants the
//! effect (tables of its lighting, one picture's pixels after another).
//!
//! Each draw waits for its own, so the driver compiled them one after the other while most of the processor had nothing to do: a GTX 1660 Ti stood still for
//! 41 seconds of play behind the thirty pixel programs of vertex program 9975d5335335cc9c (Shiraz 4.2, 2027-01-01). Those thirty are all the lists know
//! with it. So when a second draw in a short time waits for the compiler with the same vertex program, the others are compiled beside it, on as many
//! threads as there are. One alone starts nothing: whoever has one to compile gets the processor for that.
//!
//! `SHIRAZ_NATIVE_FAMILIES=0`: as before.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::created;
use super::desc::Pipeline;

/// Two waits with one vertex program within this time are an effect's.
const TOGETHER: Duration = Duration::from_secs(10);
/// The largest in the lists has 68.
const MOST: usize = 80;

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| shiraz_fixes::careful::new("SHIRAZ_NATIVE_FAMILIES"))
}

#[derive(Default)]
pub(super) struct Families {
    /// What the lists have, by vertex program, as it stands there.
    known: OnceLock<HashMap<u64, Vec<Box<[u8]>>>>,
    waits: Mutex<Waits>,
}

#[derive(Default)]
struct Waits {
    last: HashMap<u64, Instant>,
    /// Whose others are asked for already.
    asked: HashSet<u64>,
}

impl Waits {
    /// A draw waits for the compiler with this vertex program. Whether the others are to be made now.
    fn again(&mut self, vertex: u64, now: Instant) -> bool {
        let before = self.last.insert(vertex, now);
        before.is_some_and(|t| now.saturating_duration_since(t) <= TOGETHER) && self.asked.insert(vertex)
    }
}

impl Families {
    /// Reads the lists, once, on the thread of a start.
    pub(super) fn read(&self, lists: &[PathBuf]) {
        if !on() {
            return;
        }
        let of = lists.iter().filter_map(|list| std::fs::read(list).ok()).fold(HashMap::new(), |mut all, data| {
            created::records(&data).filter_map(|r| Some((created::vertex_of(r)?, r))).for_each(|(vertex, record)| {
                all.entry(vertex).or_insert_with(Vec::new).push(Box::from(record));
            });
            all
        });
        let _ = self.known.set(several(of));
    }

    /// A draw with `of` waits for the compiler: the others of its effect that are to be made beside it, if it isn't the first.
    pub(super) fn waits(&self, of: &Pipeline) -> Vec<Pipeline> {
        let (Some(vertex), Some(known)) = (of.vertex.filter(|_| of.pixel.is_some()), self.known.get()) else { return Vec::new() };
        let Some(records) = known.get(&vertex) else { return Vec::new() };
        if !self.waits.lock().unwrap_or_else(PoisonError::into_inner).again(vertex, Instant::now()) {
            return Vec::new();
        }
        let mut have = HashSet::from([of.pixel]);
        let others = records.iter().filter_map(|r| created::pipeline(r).ok()).filter(|p| alike(p, of) && have.insert(p.pixel));
        others.take(MOST).collect()
    }
}

/// Only what more than one pixel program is drawn with.
fn several(mut all: HashMap<u64, Vec<Box<[u8]>>>) -> HashMap<u64, Vec<Box<[u8]>>> {
    all.retain(|_, records| records.len() > 1);
    all
}

/// Whether both draw into pictures of the same kinds.
fn alike(a: &Pipeline, b: &Pipeline) -> bool {
    let kinds = |p: &Pipeline| {
        p.graphics.as_ref().map(|g| {
            let n = (g.targets.NumRenderTargets as usize).min(g.targets.RTFormats.len());
            (g.targets.RTFormats[..n].iter().map(|f| f.0).collect::<Vec<_>>(), g.depth_format.0, g.samples.Count)
        })
    };
    kinds(a) == kinds(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_wait_in_a_short_time_asks_for_the_others_once() {
        let (mut w, t) = (Waits::default(), Instant::now());
        assert!(!w.again(1, t));
        assert!(!w.again(2, t), "another effect");
        assert!(!w.again(1, t + TOGETHER * 2), "long ago");
        assert!(w.again(1, t + TOGETHER * 2 + Duration::from_secs(1)));
        assert!(!w.again(1, t + TOGETHER * 2 + Duration::from_secs(2)), "they are asked for already");
    }

    /// A record as the lists have it: a vertex and a pixel program, and no state.
    fn record(vertex: u64, pixel: u64) -> Vec<u8> {
        let mut r = vec![2, 0];
        r.extend(vertex.to_le_bytes());
        r.push(1);
        r.extend(pixel.to_le_bytes());
        r.push(0);
        r
    }

    #[test]
    fn an_effect_is_all_pixel_programs_of_its_vertex_program() {
        let families = Families::default();
        let all = HashMap::from([(7, [1, 2, 2, 3].map(|p| record(7, p).into_boxed_slice()).into()), (8, vec![record(8, 1).into_boxed_slice()])]);
        assert!(families.known.set(several(all)).is_ok());
        let of = |v, p| created::pipeline(&record(v, p)).unwrap();
        assert!(families.waits(&of(7, 1)).is_empty(), "the first waits alone");
        let others: Vec<_> = families.waits(&of(7, 2)).iter().map(|p| p.pixel).collect();
        assert_eq!(others, [Some(1), Some(3)]);
        assert!(families.waits(&of(7, 3)).is_empty(), "once");
        assert!(families.waits(&of(8, 1)).is_empty() && families.waits(&of(8, 1)).is_empty(), "nobody else has that one");
    }

    #[test]
    fn the_vertex_program_is_read_without_the_rest() {
        assert_eq!(created::vertex_of(&record(5, 6)), Some(5));
        assert_eq!(created::vertex_of(&[1, 5, 1, 2, 3, 4, 5, 6, 7, 8, 0]), None, "a dispatch");
        assert_eq!(created::vertex_of(&[2, 0, 1]), None, "cut short");
    }
}
