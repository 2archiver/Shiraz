//! Shiraz 3.0: what the game draws only while it rains, so a log in rain shows whether the
//! falling drops are drawn at all.
//!
//! The falling rain is driven (`apps/larp` `rain.rs`), the roads get wet and splashes show,
//! but almost no drop falls. Which of the game's programs draw the drops is not known, and a
//! cheap draw falls below the card times log's heaviest entries. So every pipeline set,
//! draw and indirect execution is counted by pipeline in 30 s windows (a lookup in the list
//! thread's own table; nothing is read back from the card). The windows taken while it does
//! not rain are kept as the dry set; in each window taken wholly while the fix drives rain,
//! the pipelines that ran and were in neither of the last two dry windows are said, the
//! most drawn first, with their programs' hashes and draws, instances and indirect
//! executions a frame. Places change between windows, so a new pipeline may be the place's
//! and not the rain's: one that shows in every rain window and draws many instances is the
//! one to look at. At most [`MOST_LINES`] windows a rain. `SHIRAZ_RAIN_DRAWS=0` turns it off.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::object::This;

const WINDOW: Duration = Duration::from_secs(30);
/// Pipelines said a window.
const MOST_SAID: usize = 12;
/// Windows said a rain.
const MOST_LINES: u32 = 6;

/// Whether the fix drives falling rain now ([`raining`]).
static RAINING: AtomicBool = AtomicBool::new(false);
/// Whether the rain stopped or started since the window began.
static FLIPPED: AtomicBool = AtomicBool::new(false);
/// The window being counted.
static GEN: AtomicU32 = AtomicU32::new(1);

/// Counts of one pipeline in a window.
#[derive(Default, Clone)]
struct Entry {
    name: Box<str>,
    sets: u64,
    draws: u64,
    instances: u64,
    indirect: u64,
}

#[derive(Default)]
struct Shard {
    round: u32,
    map: HashMap<usize, Entry>,
}

static SHARDS: Mutex<Vec<Arc<Mutex<Shard>>>> = Mutex::new(Vec::new());

thread_local! {
    static MINE: Arc<Mutex<Shard>> = {
        let shard = Arc::new(Mutex::new(Shard::default()));
        SHARDS.lock().unwrap_or_else(|e| e.into_inner()).push(shard.clone());
        shard
    };
}

/// Whether it is on (read once).
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("SHIRAZ_RAIN_DRAWS").is_ok_and(|v| v.trim() == "0"))
}

/// The rain fix drives falling rain (`on`) or not, said at each change.
pub fn raining(on: bool) {
    if RAINING.swap(on, Relaxed) != on {
        FLIPPED.store(true, Relaxed);
    }
}

fn with_entry(pipeline: usize, name: impl FnOnce() -> Box<str>, add: impl FnOnce(&mut Entry)) {
    let round = GEN.load(Relaxed);
    let _ = MINE.try_with(|shard| {
        let mut s = shard.lock().unwrap_or_else(|e| e.into_inner());
        if s.round != round {
            s.map.clear();
            s.round = round;
        }
        let e = s.map.entry(pipeline).or_insert_with(|| Entry { name: name(), ..Entry::default() });
        add(e);
    });
}

/// A list set `pipeline`.
pub(crate) fn set(pipeline: This) {
    if pipeline.is_null() || !on() {
        return;
    }
    with_entry(pipeline as usize, || crate::pipeline::names(pipeline).into_boxed_str(), |e| e.sets += 1);
}

/// A draw of `instances` instances with the pipeline set last (its address, 0: none).
pub(crate) fn draw(pipeline: usize, instances: u32) {
    if pipeline == 0 || !on() {
        return;
    }
    with_entry(pipeline, || Box::from("?"), |e| {
        e.draws += 1;
        e.instances += u64::from(instances);
    });
}

/// An indirect execution with the pipeline set last.
pub(crate) fn indirect(pipeline: usize) {
    if pipeline == 0 || !on() {
        return;
    }
    with_entry(pipeline, || Box::from("?"), |e| e.indirect += 1);
}

struct Windows {
    began: Instant,
    frame: u64,
    /// The names of the last two dry windows.
    dry: [HashSet<Box<str>>; 2],
    said: u32,
}

static WINDOWS: Mutex<Option<Windows>> = Mutex::new(None);

/// At each frame line: ends the window once it is [`WINDOW`] long.
pub(crate) fn tick() {
    if !on() {
        return;
    }
    let mut w = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let frame = crate::frame::current();
    let Some(win) = w.as_mut() else {
        *w = Some(Windows { began: now, frame, dry: Default::default(), said: 0 });
        FLIPPED.store(false, Relaxed);
        return;
    };
    if now.duration_since(win.began) < WINDOW {
        return;
    }
    let round = GEN.fetch_add(1, Relaxed);
    let mut all: HashMap<Box<str>, Entry> = HashMap::new();
    let shards = SHARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for shard in shards {
        let taken = {
            let mut s = shard.lock().unwrap_or_else(|e| e.into_inner());
            if s.round != round {
                continue;
            }
            std::mem::take(&mut s.map)
        };
        for e in taken.into_values().filter(|e| &*e.name != "?") {
            let sum = all.entry(e.name.clone()).or_insert_with(|| Entry { name: e.name.clone(), ..Entry::default() });
            sum.sets += e.sets;
            sum.draws += e.draws;
            sum.instances += e.instances;
            sum.indirect += e.indirect;
        }
    }
    let frames = frame.saturating_sub(win.frame).max(1) as f64;
    let whole_rain = RAINING.load(Relaxed) && !FLIPPED.swap(false, Relaxed);
    let dry_now = !RAINING.load(Relaxed);
    if dry_now {
        win.said = 0;
        let names: HashSet<Box<str>> = all.keys().cloned().collect();
        win.dry.swap(0, 1);
        win.dry[1] = names;
    } else if whole_rain && win.said < MOST_LINES && !win.dry[1].is_empty() {
        win.said += 1;
        let mut new: Vec<&Entry> =
            all.values().filter(|e| !win.dry[0].contains(&e.name) && !win.dry[1].contains(&e.name)).collect();
        new.sort_by_key(|e| std::cmp::Reverse((e.draws + e.indirect, e.instances)));
        let total = new.len();
        let list: Vec<String> = new
            .iter()
            .take(MOST_SAID)
            .map(|e| {
                format!(
                    "{} sets {:.1} draws {:.1} instances {:.0} indirect {:.1}",
                    e.name,
                    e.sets as f64 / frames,
                    e.draws as f64 / frames,
                    e.instances as f64 / frames,
                    e.indirect as f64 / frames
                )
            })
            .collect();
        tracing::info!(
            window = win.said,
            frames = frames as u64,
            pipelines_now = all.len(),
            new_in_rain = total,
            "rain draws: pipelines run in this rain window and in neither of the last two dry windows, a frame (most drawn \
             first; a new place brings its own too; SHIRAZ_RAIN_DRAWS=0 turns it off): {}",
            list.join("; ")
        );
    }
    win.began = now;
    win.frame = frame;
}
