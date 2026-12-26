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
//!
//! Shiraz 3.1: the card's own counts for them ([`stats`]). Those counts say only that a
//! pipeline ran an indirect execution, not what the card did with it: the title's mesh
//! programs read their group counts from buffers its compute programs write, and a drop can
//! die anywhere on the way (no groups, groups that emit no triangle, triangles clipped or
//! culled, pixels that are drawn but hidden). So once a rain window has named the pipelines
//! new in rain, one indirect execution of one of them at a time (at most one a second) is
//! wrapped in a pipeline statistics query on the host's list, and the next rain window's line
//! says, for each, the mesh program's threads and triangles, those that reached the
//! rasterizer, those left after clipping and the pixels shaded. The title's own lists are not
//! changed otherwise; the query's answer goes to a read-back buffer of ours.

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
    /// The pipeline objects counted under this name (the shard's key).
    addrs: Vec<usize>,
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
        let e = s.map.entry(pipeline).or_insert_with(|| Entry { name: name(), addrs: vec![pipeline], ..Entry::default() });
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
            for a in e.addrs {
                if !sum.addrs.contains(&a) {
                    sum.addrs.push(a);
                }
            }
        }
    }
    let frames = frame.saturating_sub(win.frame).max(1) as f64;
    let whole_rain = RAINING.load(Relaxed) && !FLIPPED.swap(false, Relaxed);
    let dry_now = !RAINING.load(Relaxed);
    if dry_now {
        stats::candidates(HashSet::new());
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
        // Shiraz 3.1: what the card did with the ones measured in this window, then the
        // ones to measure in the next.
        stats::say(&all);
        stats::candidates(new.iter().take(MOST_SAID).flat_map(|e| e.addrs.iter().copied()).collect());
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

/// Shiraz 3.1: the card's pipeline statistics for the pipelines new in rain (module docs).
pub(crate) mod stats {
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::Ordering::Relaxed;
    use std::sync::{Mutex, RwLock};
    use std::time::{Duration, Instant};

    use windows::Win32::Graphics::Direct3D12::*;

    use super::{Entry, RAINING};

    /// One query at a time, the next at least this long after the last: its answer has
    /// landed by then (several frames later at the GTX 1650's rates), and is read then.
    const GAP: Duration = Duration::from_secs(1);
    /// Written over the answer before each query: still there, the list never ran.
    const NOT_LANDED: u64 = u64::MAX;

    /// The pipeline objects to measure (the last rain window's new ones).
    static CANDIDATES: RwLock<Option<HashSet<usize>>> = RwLock::new(None);

    /// Sums of the samples of one pipeline: count, mesh threads, mesh triangles,
    /// to the rasterizer, after clipping, pixels shaded; samples that never landed.
    #[derive(Default, Clone, Copy)]
    struct Sums {
        n: u64,
        ms_threads: u64,
        ms_triangles: u64,
        raster_in: u64,
        raster_out: u64,
        pixels: u64,
        lost: u64,
    }

    struct Query {
        heap: ID3D12QueryHeap,
        back: ID3D12Resource,
        ptr: *mut u64,
        /// Whether the query is `PIPELINE_STATISTICS1` (mesh counts; D3D12 options 9).
        mesh: bool,
    }

    // SAFETY: the heap and the mapped read-back buffer are only used under `STATE`'s lock.
    unsafe impl Send for Query {}

    struct State {
        query: Option<Query>,
        /// The query out: the pipeline and when it began.
        pending: Option<(usize, Instant)>,
        sums: Option<HashMap<usize, Sums>>,
        tried: bool,
        /// Shiraz 3.6: when each pipeline last asked for a query, so the one query goes to the
        /// least measured of those drawing now (`fair`).
        asked: Option<HashMap<usize, Instant>>,
    }

    static STATE: Mutex<State> =
        Mutex::new(State { query: None, pending: None, sums: None, tried: false, asked: None });

    /// Shiraz 3.6: how long a pipeline's last ask counts as drawing now.
    const DRAWING: Duration = Duration::from_secs(2);

    /// Shiraz 3.6: whether the free query goes to `pipeline`: none of the pipelines that asked in
    /// the last [`DRAWING`] has fewer samples. In the long 3.5 log the instanced draw new in rain
    /// (vertex ae6c164eea5aa84b, pixel 2d0cace65bc05bb2, 13 draws a frame, up to 25,000
    /// instances) was never measured, as the first to draw after each gap took the query.
    fn fair(asked: &HashMap<usize, Instant>, sums: Option<&HashMap<usize, Sums>>, pipeline: usize, now: Instant) -> bool {
        let count = |p: &usize| sums.and_then(|s| s.get(p)).map_or(0, |s| s.n + s.lost);
        let mine = count(&pipeline);
        !asked.iter().any(|(p, at)| *p != pipeline && now.duration_since(*at) < DRAWING && count(p) < mine)
    }

    pub(super) fn candidates(set: HashSet<usize>) {
        *CANDIDATES.write().unwrap_or_else(|e| e.into_inner()) = (!set.is_empty()).then_some(set);
    }

    fn make() -> Option<Query> {
        let h = crate::host::host()?;
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS9::default();
        // SAFETY: a valid device and the struct of its size.
        let mesh = unsafe {
            h.device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS9,
                (&mut options as *mut D3D12_FEATURE_DATA_D3D12_OPTIONS9).cast(),
                std::mem::size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS9>() as u32,
            )
        }
        .is_ok()
            && options.MeshShaderPipelineStatsSupported.as_bool();
        let desc = D3D12_QUERY_HEAP_DESC {
            Type: if mesh { D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS1 } else { D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS },
            Count: 1,
            NodeMask: 0,
        };
        let mut heap: Option<ID3D12QueryHeap> = None;
        // SAFETY: a valid device and query heap description.
        unsafe { h.device.CreateQueryHeap(&desc, &mut heap) }.ok()?;
        let back = h.read_back_buffer(crate::hostmem::Pool::Diagnostics, 256)?;
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: a read-back buffer, mapped for its life.
        unsafe { back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 256 }), Some(&mut ptr)) }.ok()?;
        tracing::info!(mesh_counts = mesh, "rain draws: the card's counts for the pipelines new in rain are taken from here on");
        Some(Query { heap: heap?, back, ptr: ptr.cast(), mesh })
    }

    /// The answer's words: `PIPELINE_STATISTICS` is 11 counters, `_1` adds three
    /// (amplification threads, mesh threads, mesh triangles).
    fn words(mesh: bool) -> usize {
        if mesh { 14 } else { 11 }
    }

    fn take(q: &Query, pipeline: usize, sums: &mut HashMap<usize, Sums>) {
        // SAFETY: the mapped buffer holds 32 words; the answer landed a second or more ago.
        let a: Vec<u64> = (0..words(q.mesh)).map(|i| unsafe { q.ptr.add(i).read_volatile() }).collect();
        let s = sums.entry(pipeline).or_default();
        if a[0] == NOT_LANDED {
            s.lost += 1;
            return;
        }
        // D3D12_QUERY_DATA_PIPELINE_STATISTICS(1): ..., CInvocations 5, CPrimitives 6,
        // PSInvocations 7, ...; then (1 only) ASInvocations 11, MSInvocations 12, MSPrimitives 13.
        s.n += 1;
        s.raster_in += a[5];
        s.raster_out += a[6];
        s.pixels += a[7];
        if q.mesh {
            s.ms_threads += a[12];
            s.ms_triangles += a[13];
        }
    }

    /// Shiraz 3.5: whether `pipeline` is one new in this rain while it rains (the draws to count).
    pub(crate) fn wanted(pipeline: usize) -> bool {
        super::on()
            && RAINING.load(Relaxed)
            && CANDIDATES.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|c| c.contains(&pipeline))
    }

    /// Shiraz 3.5: once a run for each pipeline new in rain that has a pixel stage, at a draw of
    /// it: its depth, stencil, cull and blend state and its targets (`what`), so that one shower
    /// says why drops it draws would not show (a depth test they fail, a blend that adds nothing,
    /// a target that is never shown). In the long 3.4 log the instanced pipeline new in rain
    /// (vertex ea1100d0f8564245, pixel fef8be53b868d7db, 3,000 to 9,900 instances a frame) had
    /// never been measured: only indirect executions were.
    pub(crate) fn describe_once(pipeline: usize, what: impl FnOnce() -> String) {
        static SAID: Mutex<Option<HashSet<usize>>> = Mutex::new(None);
        if !wanted(pipeline) {
            return;
        }
        let Ok(mut said) = SAID.try_lock() else { return };
        let said = said.get_or_insert_with(HashSet::new);
        if said.len() >= 64 || !said.insert(pipeline) {
            return;
        }
        tracing::info!("rain draws: a pipeline new in rain, as it draws (once each; SHIRAZ_RAIN_DRAWS=0 turns it off): {}", what());
    }

    /// Before a mesh indirect execution, or a direct draw (Shiraz 3.5), of `pipeline` on `list`:
    /// whether a query began.
    pub(crate) fn begin(list: &ID3D12GraphicsCommandList, pipeline: usize) -> bool {
        if !wanted(pipeline) {
            return false;
        }
        let Ok(mut st) = STATE.try_lock() else { return false };
        let st = &mut *st;
        let now = Instant::now();
        let asked = st.asked.get_or_insert_with(HashMap::new);
        asked.insert(pipeline, now);
        if asked.len() > 256 {
            asked.retain(|_, at| now.duration_since(*at) < DRAWING);
        }
        if let Some((was, at)) = st.pending {
            if at.elapsed() < GAP {
                return false;
            }
            if let Some(q) = st.query.as_ref() {
                take(q, was, st.sums.get_or_insert_with(HashMap::new));
            }
            st.pending = None;
        }
        if !fair(st.asked.as_ref().expect("noted above"), st.sums.as_ref(), pipeline, now) {
            return false;
        }
        if st.query.is_none() && !st.tried {
            st.tried = true;
            st.query = make();
        }
        let Some(q) = st.query.as_ref() else { return false };
        // SAFETY: the mapped read-back buffer; the last answer was read above.
        unsafe { q.ptr.write_volatile(NOT_LANDED) };
        let kind = if q.mesh { D3D12_QUERY_TYPE_PIPELINE_STATISTICS1 } else { D3D12_QUERY_TYPE_PIPELINE_STATISTICS };
        // SAFETY: an open list and a live query heap of that type.
        unsafe { list.BeginQuery(&q.heap, kind, 0) };
        st.pending = Some((pipeline, Instant::now()));
        true
    }

    /// After that execution: ends the query and resolves it into the read-back buffer.
    pub(crate) fn end(list: &ID3D12GraphicsCommandList) {
        let st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(q) = st.query.as_ref() else { return };
        let kind = if q.mesh { D3D12_QUERY_TYPE_PIPELINE_STATISTICS1 } else { D3D12_QUERY_TYPE_PIPELINE_STATISTICS };
        // SAFETY: an open list, the query begun on it in `begin`, a live read-back buffer.
        unsafe {
            list.EndQuery(&q.heap, kind, 0);
            list.ResolveQueryData(&q.heap, kind, 0, 1, &q.back, 0);
        }
    }

    /// At a rain window's end: says what the card did with the pipelines measured in it.
    pub(super) fn say(all: &HashMap<Box<str>, Entry>) {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let mesh = st.query.as_ref().is_some_and(|q| q.mesh);
        let Some(sums) = st.sums.take().filter(|s| !s.is_empty()) else { return };
        drop(st);
        let mut lines: Vec<(u64, String)> = Vec::new();
        for e in all.values() {
            let mut t = Sums::default();
            for a in &e.addrs {
                if let Some(s) = sums.get(a) {
                    t.n += s.n;
                    t.ms_threads += s.ms_threads;
                    t.ms_triangles += s.ms_triangles;
                    t.raster_in += s.raster_in;
                    t.raster_out += s.raster_out;
                    t.pixels += s.pixels;
                    t.lost += s.lost;
                }
            }
            if t.n == 0 && t.lost == 0 {
                continue;
            }
            let n = t.n.max(1) as f64;
            let mesh_part = if mesh {
                format!("mesh threads {:.0}, mesh triangles {:.0}, ", t.ms_threads as f64 / n, t.ms_triangles as f64 / n)
            } else {
                String::new()
            };
            lines.push((
                t.pixels,
                format!(
                    "{} samples {} (not landed {}): {}to the rasterizer {:.0}, after clipping {:.0}, pixels shaded {:.0}",
                    e.name,
                    t.n,
                    t.lost,
                    mesh_part,
                    t.raster_in as f64 / n,
                    t.raster_out as f64 / n,
                    t.pixels as f64 / n
                ),
            ));
        }
        if lines.is_empty() {
            return;
        }
        lines.sort_by_key(|(p, _)| std::cmp::Reverse(*p));
        tracing::info!(
            mesh_counts = mesh,
            "rain draws: what the card did with one indirect execution or direct draw of each pipeline new in rain, on \
             average (pipeline statistics, one at a time, at most one a second; mesh counts where the card has them; \
             SHIRAZ_RAIN_DRAWS=0 turns it off): {}",
            lines.into_iter().map(|(_, l)| l).collect::<Vec<_>>().join("; ")
        );
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_query_goes_to_the_least_measured_pipeline_drawing_now() {
            let now = Instant::now();
            let (mesh, instanced, gone) = (1usize, 2usize, 3usize);
            let mut sums = HashMap::new();
            sums.insert(mesh, Sums { n: 5, ..Default::default() });
            sums.insert(gone, Sums { n: 0, ..Default::default() });
            let mut asked = HashMap::new();
            asked.insert(mesh, now);
            asked.insert(instanced, now);
            // The draw measured five times waits while the one never measured draws too.
            assert!(!fair(&asked, Some(&sums), mesh, now));
            assert!(fair(&asked, Some(&sums), instanced, now));
            // A pipeline that last drew long ago doesn't hold the others back.
            asked.insert(gone, now.checked_sub(DRAWING * 2).expect("a clock past four seconds"));
            asked.remove(&instanced);
            assert!(fair(&asked, Some(&sums), mesh, now));
            // Nothing measured yet: the first to ask takes it.
            assert!(fair(&asked, None, mesh, now));
        }
    }
}

/// Shiraz 3.6: what fills the depth texture the rain's own draws test against.
///
/// In the second long 3.5 log every draw of the pipelines new in rain that blend into the
/// 960x544 float target (vertex 6e3497eb with pixel eb015646 or bd350228, 0260409b with
/// d2ea1a5e) reached the rasterizer with triangles left after clipping and ran no pixel at all,
/// in 39 measured draws. They test depth with GREATER_EQUAL and write none, against a 960x544
/// depth texture with no unordered access (the title's flags 0x1800002), not the scene's main
/// one. Every fragment failing that test would give exactly this; so would a depth texture that
/// holds something other than the scene's depth. What fills it is not in any log. This says,
/// once each and at most [`MOST`] lines: a clear of it (with its value), a copy into it (with the
/// source), a draw that writes depth into it (with the pipeline), and a discard that takes it
/// into use from the alias pool's shared memory, which Shiraz leaves holding the other members'
/// bytes for a depth texture where the console's discard reads as cleared. Logging only: it
/// changes nothing that is drawn. Off with `SHIRAZ_RAIN_DRAWS=0`, as the other rain lines.
pub(crate) mod depth {
    use std::collections::HashSet;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

    /// Lines at most, for the run.
    const MOST: u32 = 16;
    /// The title's handle of the depth texture the last measured rain draw tested against.
    static TEXTURE: AtomicUsize = AtomicUsize::new(0);
    static SAID: AtomicU32 = AtomicU32::new(0);

    /// A rain draw is measured with `texture` (a title handle) as its depth: from here on what
    /// writes it is said.
    pub(crate) fn tested_against(texture: usize) {
        if texture != 0 && SAID.load(Relaxed) < MOST && TEXTURE.swap(texture, Relaxed) != texture {
            say("tested against by the rain's own draws", texture, String::new);
        }
    }

    /// Whether `texture` (a title handle) is that depth texture, while lines are left to say:
    /// one load for every other texture.
    pub(crate) fn is(texture: usize) -> bool {
        texture != 0 && TEXTURE.load(Relaxed) == texture && SAID.load(Relaxed) < MOST
    }

    /// Says `what` once (with `detail`) for that depth texture.
    pub(crate) fn say(what: &str, texture: usize, detail: impl FnOnce() -> String) {
        static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
        if !super::on() || SAID.load(Relaxed) >= MOST {
            return;
        }
        let Ok(mut seen) = SEEN.try_lock() else { return };
        let detail = detail();
        let key = format!("{what} {detail}");
        if !seen.get_or_insert_with(HashSet::new).insert(key) {
            return;
        }
        SAID.fetch_add(1, Relaxed);
        tracing::info!(
            "rain draws: the depth texture the rain tests against, {}: {what}{}{detail} (once each; \
             SHIRAZ_RAIN_DRAWS=0 turns it off)",
            crate::resource::shape(texture as crate::object::This),
            if detail.is_empty() { "" } else { ": " },
        );
    }

    /// Whether a pipeline's state in short (`crate::pipeline::host::HostPipeline::state`) writes
    /// depth: "depth true write 1".
    pub(crate) fn state_writes_depth(state: &str) -> bool {
        state.starts_with("depth true write 1")
    }

    #[test]
    fn a_pipeline_that_writes_depth_is_told_by_its_state() {
        assert!(state_writes_depth("depth true write 1 func 7; stencil false"));
        assert!(!state_writes_depth("depth true write 0 func 7; stencil false"));
        assert!(!state_writes_depth("depth false write 1 func 7"));
    }
}
