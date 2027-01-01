//! Shiraz Benchmark mode (`SHIRAZ_BENCHMARK=1` in the game's environment, which a build from
//! source and any launcher can set; Shiraz's launcher has it under Advanced → Benchmark mode).
//!
//! Made for testers who submit runs to Activity.wtf, whose rubric (v4 since December 31, 2026) has
//! five checks over the gates G0 to G6, and two tracks with the same checks: strict parity, and
//! native-enhanced for a build that runs rewritten shaders or a renderer of its own. Shiraz runs in
//! the second ([`TRACK`]). The rule of both: the console's logical GPU workload, waits and frame
//! accounting stay as they are; a counted drop is still a failure. Normal play keeps its fast
//! defaults (quick start, capped waits, loop caps) and is non-parity; Benchmark mode trades them for
//! waits and stalls:
//!
//! - G0, the build: the receipt names the version, the commit and the SHA-256 of the running
//!   program, and checks the replacement shaders against the ones the build made
//!   ([`note_build`]). A log cannot vouch for its own program, so the line stays HOLD until
//!   someone compares the hash with the release's.
//! - G1, the whole world: every draw and dispatch waits for its pipeline, however long it takes, quick
//!   start is off, no program is on a skip list on any card, and no draw uses another pipeline
//!   until its own is made. A pipeline the driver refuses is still not drawn, and counted.
//! - Replacement shaders put a run in the native-enhanced track and fail nothing since v4: the
//!   receipt says how many of the title's programs run from the `shader-replace` folder in place of
//!   their translation. (Before, they were the gate G1b.)
//! - G2, ray tracing: nothing is dropped for an unbuilt top level, no card falls back to software
//!   rays, and every structure that could not be built is counted. Below DXR tier 1.1 the gate is
//!   N/A-CARD, which is not a pass.
//! - G3, presents: a present waits for the queues to run what they hold by their own fences and
//!   memory values, with no limit and no way to set one; a watchdog warns while a present waits.
//! - G4, loops and mesh work: translated loops have no iteration limit, a mesh dispatch passes its
//!   x, y and z as given, an indirect one runs from its 12-byte record, and indirect dispatches
//!   run whole. What is cut to Direct3D's own 65,535 groups in a dimension is counted and holds the
//!   gate, as the rubric has it for a true limit of the API.
//! - G5, frames: frame generation is off; presents Windows took, generated frames and generated
//!   frames dropped are counted apart, from the start of the run.
//! - G6, the preset: the run is locked to a declared Series S or Series X preset ([`lock`]) and
//!   the receipt checks the sizes and the upscaler it sees against it.
//!
//! The counters are kept in release builds (here) and written as a "Shiraz benchmark receipt"
//! every [`RECEIPT_EVERY`] and once at the first present.

pub mod lock;
mod sha256;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Whether Benchmark mode is on (`SHIRAZ_BENCHMARK` is `1`, `on`, `true` or `yes`). Read once.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| larp_shader::emit::benchmark())
}

/// A counter of the receipt: kept whether or not Benchmark mode is on (an add is all it costs).
pub(crate) struct Count(AtomicU64);

impl Count {
    const fn new() -> Count {
        Count(AtomicU64::new(0))
    }
    pub(crate) fn add(&self, n: u64) {
        self.0.fetch_add(n, Relaxed);
    }
    pub(crate) fn one(&self) {
        self.add(1);
    }
    fn get(&self) -> u64 {
        self.0.load(Relaxed)
    }
}

// G1
/// Direct draws and mesh dispatches not drawn because their pipeline was not made (or refused).
pub(crate) static NOT_READY_SKIPS: Count = Count::new();
/// Draws and dispatches not run for any reason (no pipeline, no bind, invalid set-up).
pub(crate) static NOT_RUN: Count = Count::new();
/// Indirect executions dropped, or drawn in part (rectangles without vertex inputs, whose second
/// triangles are lost).
pub(crate) static INDIRECT_DROPPED: Count = Count::new();
/// Draws made with another pipeline than their own (a quad mask variant that could not be made is
/// drawn with its base pipeline, whole).
pub(crate) static STAND_INS: Count = Count::new();
// G2
/// Dispatches of ray-traced programs dropped (host side not ready, unbuilt top level).
pub(crate) static RT_SKIPPED: Count = Count::new();
/// Top levels the title had not built yet, traced as the empty one.
pub(crate) static RT_UNBUILT_EMPTY: Count = Count::new();
/// Top levels traced at the title's own address before their build was known here: the card's order says what the rays
/// meet, as on the console (`crate::rt::first_level`; not a failure).
pub(crate) static RT_AHEAD: Count = Count::new();
/// Structure builds and copies refused for what the title asked.
pub(crate) static RT_REFUSED_BUILDS: Count = Count::new();
/// Builds and copies that left the title's structure without one of the host's, whatever the
/// reason: refused as above, no memory, no scratch, no source to copy, no list.
pub(crate) static RT_LOST: Count = Count::new();
/// Copies of triangles' positions and instance arrays refused because the pool was full.
pub(crate) static RT_POOL_FULL: Count = Count::new();
// G3
/// Fence and memory-value waits passed unmet when a present forced its queues on.
pub(crate) static UNMET_WAITS: Count = Count::new();
/// Held submissions run by a present before their waits were met.
pub(crate) static FORCED_RUNS: Count = Count::new();
/// Presents that forced what their queues still held (normal play; never in Benchmark mode).
pub(crate) static PRESENTS_FORCED: Count = Count::new();
/// Presents that waited for the queues to settle by themselves (not a failure).
pub(crate) static PRESENTS_HELD: Count = Count::new();
static LONGEST_SETTLE_US: AtomicU64 = AtomicU64::new(0);
// G4
/// Dispatches cut to 65,535 groups in a dimension, or that asked more there than the host runs:
/// direct ones, and records of indirect ones the argument clamp cut or emptied.
pub(crate) static COMPUTE_CUT: Count = Count::new();
/// Mesh dispatches with more than one group in y or z.
pub(crate) static MESH_YZ: Count = Count::new();
/// Mesh dispatches cut to 65,535 groups in a dimension.
pub(crate) static MESH_CUT: Count = Count::new();
/// Indirect mesh dispatches (`DispatchMeshX` with an argument address) not run.
pub(crate) static MESH_INDIRECT_DROPPED: Count = Count::new();
/// Indirect mesh dispatches run through indirect execution.
pub(crate) static MESH_INDIRECT_RUN: Count = Count::new();

// G5
/// The title's presents.
static PRESENTS: AtomicU64 = AtomicU64::new(0);
/// Presents Windows took: the title's frames, and generated ones where a generator presents.
static SHOWN: Count = Count::new();
/// Of those, the ones Windows answered with "nothing visible" (the window minimised or covered).
static SHOWN_HIDDEN: Count = Count::new();
/// Presents Windows refused.
static SHOWN_FAILED: Count = Count::new();
/// Frames of the title's that reached no present of the host's.
pub(crate) static NOT_SHOWN: Count = Count::new();
// G6
/// The size of the last presented picture, width above height; 0 before the first.
static OUTPUT: AtomicU64 = AtomicU64::new(0);
/// Upscales the upscaler could not run.
pub(crate) static UPSCALES_FAILED: Count = Count::new();
/// Presented pictures of another size than the preset's.
static OUTPUT_OFF: Count = Count::new();

/// How often the G3 watchdog warns while a present is still waiting for its queues.
const WATCHDOG_EVERY: Duration = Duration::from_secs(5);

/// Watchdog warnings said in a run (the first [`WATCHDOG_SAID_MAX`]).
static WATCHDOG_SAID: AtomicU64 = AtomicU64::new(0);
const WATCHDOG_SAID_MAX: u64 = 32;

/// Presents that the watchdog warned about (each counted once, said or not).
static PRESENTS_WATCHDOG: AtomicU64 = AtomicU64::new(0);

/// G3 at a present, in Benchmark mode: runs `step` (one unforced pass over the queues; true
/// once nothing is held) until the queues have run what they hold by their own fences and memory
/// values, as long as it takes: nothing is forced, and a watchdog warns every [`WATCHDOG_EVERY`]
/// while the present still waits. (To 3.3 `SHIRAZ_BENCH_SETTLE_MS` could end the wait.)
pub(crate) fn settle_at_present(mut step: impl FnMut() -> bool) {
    if step() {
        return;
    }
    let started = Instant::now();
    let mut next_warning = WATCHDOG_EVERY;
    let mut warned = false;
    loop {
        std::thread::sleep(Duration::from_micros(200));
        if step() {
            break;
        }
        let waited = started.elapsed();
        if waited >= next_warning {
            next_warning += WATCHDOG_EVERY;
            if !warned {
                warned = true;
                PRESENTS_WATCHDOG.fetch_add(1, Relaxed);
            }
            if WATCHDOG_SAID.fetch_add(1, Relaxed) < WATCHDOG_SAID_MAX {
                tracing::warn!(
                    waited_ms = waited.as_millis() as u64,
                    queues = ?crate::queue::held_count(),
                    "Shiraz benchmark: G3 watchdog: a present has waited {} s for its queues, which still hold \
                     work behind unmet waits; nothing is forced, the present keeps waiting (the first {} \
                     warnings are said)",
                    waited.as_secs(),
                    WATCHDOG_SAID_MAX,
                );
            }
        }
    }
    let us = started.elapsed().as_micros() as u64;
    LONGEST_SETTLE_US.fetch_max(us, Relaxed);
    PRESENTS_HELD.one();
    if warned {
        tracing::warn!(
            waited_ms = us / 1000,
            "Shiraz benchmark: G3 watchdog: the present that waited ran after {} ms, its queues settled by \
             their own fences and memory values (nothing forced)",
            us / 1000,
        );
    }
}

/// The card's ray-tracing tier as D3D12 numbers it (11 is 1.1), once known.
static TIER: AtomicU64 = AtomicU64::new(u64::MAX);

/// The card's ray-tracing tier (`crate::nort`), for the receipt's G2 line.
pub fn note_tier(tier: i32) {
    TIER.store(u64::try_from(tier).unwrap_or(0), Relaxed);
}

/// The build, for G0: its version, its build id (commit and time) and the digest of the
/// replacement shaders it was built with (empty where the build has none). Called once at the
/// start of a run; hashes the running program on a thread of its own.
pub fn note_build(version: &'static str, id: &'static str, shaders: &'static str) {
    if !on() || BUILD.set(Build { version, id, shaders }).is_err() {
        return;
    }
    let hash = || {
        let hash = std::env::current_exe().ok().and_then(|exe| std::fs::read(exe).ok()).map(|b| sha256::hex(&b));
        let _ = PROGRAM.set(hash.unwrap_or_else(|| "not read".to_owned()));
    };
    if std::thread::Builder::new().name("bench hash".to_owned()).spawn(hash).is_err() {
        let _ = PROGRAM.set("not read".to_owned());
    }
}

struct Build {
    version: &'static str,
    id: &'static str,
    shaders: &'static str,
}

static BUILD: OnceLock<Build> = OnceLock::new();
/// The running program's SHA-256.
static PROGRAM: OnceLock<String> = OnceLock::new();

/// A picture of the title's of this size goes to the window (G6).
pub(crate) fn note_output(width: u32, height: u32) {
    OUTPUT.store(u64::from(width) << 32 | u64::from(height), Relaxed);
    if lock::locked().is_some_and(|(p, _)| p.output != (width, height)) {
        OUTPUT_OFF.one();
    }
}

/// What Windows answered to a Present of the swap chain (G5).
pub(crate) fn note_present(result: i32) {
    /// `DXGI_STATUS_OCCLUDED`: a success code, with nothing on the screen.
    const OCCLUDED: i32 = 0x087A_0001;
    if result < 0 {
        SHOWN_FAILED.one();
        return;
    }
    SHOWN.one();
    if result == OCCLUDED {
        SHOWN_HIDDEN.one();
    }
}

/// How often a receipt is written.
const RECEIPT_EVERY: Duration = Duration::from_secs(15);

/// At each present of the title's: counts it and, in Benchmark mode, writes a receipt at the
/// first present and every [`RECEIPT_EVERY`].
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Relaxed);
    if !on() {
        say_what_was_forced();
        return;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    static LAST: OnceLock<std::sync::Mutex<Instant>> = OnceLock::new();
    let start = *START.get_or_init(Instant::now);
    let last = LAST.get_or_init(|| std::sync::Mutex::new(start));
    static FIRST: AtomicBool = AtomicBool::new(true);
    let due = FIRST.swap(false, Relaxed) || {
        let mut at = last.lock().unwrap_or_else(|e| e.into_inner());
        if at.elapsed() >= RECEIPT_EVERY {
            *at = Instant::now();
            true
        } else {
            false
        }
    };
    if due {
        tracing::info!("{}", text(&seen(), start.elapsed()));
    }
}

/// How often [`say_what_was_forced`] writes its line.
const FORCED_EVERY: Duration = Duration::from_secs(60);

/// In normal play, once a minute: what the card was made to do before its time, and what its rays went without. All of
/// it is counted from the start and is expected to be 0, but for the structures traced ahead of their build, which the
/// card's order settles. (Benchmark mode says more, in its receipt.)
fn say_what_was_forced() {
    static NEXT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    {
        let mut next = NEXT.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let due = *next.get_or_insert(now + FORCED_EVERY);
        if now < due {
            return;
        }
        *next = Some(now + FORCED_EVERY);
    }
    tracing::info!(
        "waits kept: of {} pictures, {} went out by forcing work that still waited ({} pieces of work, {} waits passed); \
         rays: {} blocks began with an empty structure, {} looks at one before its build was known, {} given an empty \
         one instead, {} left out, {} builds refused, {} structures lost",
        PRESENTS.load(Relaxed),
        PRESENTS_FORCED.get(),
        FORCED_RUNS.get(),
        UNMET_WAITS.get(),
        crate::rt::first_level::built(),
        RT_AHEAD.get(),
        RT_UNBUILT_EMPTY.get(),
        RT_SKIPPED.get(),
        RT_REFUSED_BUILDS.get(),
        RT_LOST.get(),
    );
}

/// A gate's state, in the rubric's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Every counter of it is 0 so far.
    Pass,
    Fail,
    /// Something this run cannot show, or has not shown yet.
    Hold,
    /// The card has no DXR tier 1.1 (G2 only). Not a pass.
    NotThisCard,
}

impl Verdict {
    fn text(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Hold => "HOLD",
            Verdict::NotThisCard => "N/A-CARD",
        }
    }

    /// PASS where every one of `counters` is 0, else FAIL.
    fn of(counters: &[(&str, u64)]) -> Verdict {
        if counters.iter().all(|&(_, n)| n == 0) { Verdict::Pass } else { Verdict::Fail }
    }
}

struct Gate {
    name: &'static str,
    title: &'static str,
    verdict: Verdict,
    /// The violation counters: any above 0 fails the gate.
    counters: Vec<(&'static str, u64)>,
    /// What a true limit of Direct3D cut: any above 0 holds the gate where nothing fails it.
    limits: Vec<(&'static str, u64)>,
    note: String,
}

impl Gate {
    fn line(&self) -> String {
        let counters: Vec<String> = self.counters.iter().chain(&self.limits).map(|(k, v)| format!("{k}={v}")).collect();
        let note = if self.note.is_empty() { String::new() } else { format!(" ({})", self.note) };
        format!("{} {}: {} | {}{note}", self.name, self.title, self.verdict.text(), counters.join(" "))
    }
}

/// What a receipt is written from.
#[derive(Default, Clone)]
struct Seen {
    // G0
    version: &'static str,
    build: &'static str,
    /// The running program's SHA-256, once taken.
    program: Option<String>,
    /// The replacement shaders' digest: the build's own (empty: none was recorded) and the one of
    /// the folder in use.
    shaders_built: &'static str,
    shaders_used: Option<String>,
    // G1
    not_ready_skips: u64,
    not_run: u64,
    indirect_dropped: u64,
    stand_ins: u64,
    /// The title's programs with a file in the replacement folder.
    rewrites: usize,
    // G2
    /// The card's ray-tracing tier (11 is 1.1), once known.
    tier: Option<u64>,
    /// Rays run in Shiraz's software path.
    software_rays: bool,
    rt_skipped: u64,
    instance_misses: u64,
    refused_builds: u64,
    structures_lost: u64,
    pool_full: u64,
    unbuilt_empty: u64,
    // G3
    unmet_waits: u64,
    forced_runs: u64,
    presents_forced: u64,
    presents_held: u64,
    longest_wait_ms: u64,
    presents_warned: u64,
    // G4
    /// 0: none.
    loop_limit: u64,
    compute_cut: u64,
    mesh_cut: u64,
    mesh_indirect_dropped: u64,
    mesh_yz: u64,
    mesh_indirect_run: u64,
    // G5
    title_presents: u64,
    shown: u64,
    hidden: u64,
    present_failed: u64,
    not_shown: u64,
    generated: u64,
    generated_dropped: u64,
    // G6
    preset: Option<(&'static lock::Preset, usize)>,
    /// The last presented picture; (0, 0) before the first.
    output: (u32, u32),
    output_off: u64,
    upscaler: u32,
    upscaler_says: String,
    /// The last upscale's render and output size.
    upscale: Option<[u32; 4]>,
    upscales_failed: u64,
    textures_thinned: u64,
    // Cold or warm
    shaders_cached: u64,
    shaders_translated: u64,
}

/// The rubric's track for a build with rewritten shaders or a renderer of its own.
const TRACK: &str = "native-enhanced";

/// Why this run is in [`TRACK`].
fn track(s: &Seen) -> String {
    format!(
        "{TRACK} ({} of the game's programs run as the rewrites in the release's shader-replace folder, in place of their \
         translation and all the time, never while something compiles; their sources are in shaders/replace)",
        s.rewrites
    )
}

fn gates(s: &Seen) -> [Gate; 7] {
    let g0 = {
        let folder = match (s.shaders_built, s.shaders_used.as_deref()) {
            ("", _) | (_, None) => None,
            (built, Some(used)) => Some(built == used),
        };
        let counters = vec![("replacement_shaders_changed", u64::from(folder == Some(false)))];
        Gate {
            name: "G0",
            title: "Provenance (check 1)",
            // A program's log cannot prove which program wrote it.
            verdict: if folder == Some(false) { Verdict::Fail } else { Verdict::Hold },
            counters,
            limits: Vec::new(),
            note: format!(
                "Shiraz {}, build {}, vodka.exe SHA-256 {}, replacement shaders {}; compare the hash with vodka.exe in \
                 the release's zip, whose own hash is in its SHA256SUMS.txt; source of the tag, GPL-3.0 licence and \
                 lineage: github.com/2archiver/Shiraz, LICENSE, UPSTREAMS.md, docs/CREDITS.md",
                s.version,
                s.build,
                s.program.as_deref().unwrap_or("being taken"),
                match folder {
                    Some(true) => "as built",
                    Some(false) => "NOT the build's own",
                    None => "not checked (this build recorded none)",
                }
            ),
        }
    };
    let counted = |name, title, counters: Vec<(&'static str, u64)>, note| Gate {
        name,
        title,
        verdict: Verdict::of(&counters),
        counters,
        limits: Vec::new(),
        note,
    };
    let g1 = counted(
        "G1",
        "Whole world (check 2)",
        vec![
            ("not_ready_skips", s.not_ready_skips),
            ("draws_and_dispatches_not_run", s.not_run),
            ("indirect_dropped", s.indirect_dropped),
            ("stand_in_pipelines", s.stand_ins),
        ],
        "every wait for a pipeline is without a limit, no program is on a skip list, and jobs the card finds empty run all \
         the same"
            .to_owned(),
    );
    let tier = s.tier.map_or("not known".to_owned(), |t| format!("{}.{}", t / 10, t % 10));
    let mut g2 = counted(
        "G2",
        "Ray tracing (check 2)",
        vec![
            ("dispatches_skipped", s.rt_skipped),
            ("instance_misses", s.instance_misses),
            ("refused_builds", s.refused_builds),
            ("structures_lost", s.structures_lost),
            ("positions_pool_full", s.pool_full),
            ("unbuilt_traced_empty", s.unbuilt_empty),
            ("software_rays", u64::from(s.software_rays)),
        ],
        format!("card ray-tracing tier {tier}"),
    );
    match s.tier {
        Some(t) if t < 11 => {
            g2.verdict = Verdict::NotThisCard;
            g2.counters.clear();
            g2.note = format!(
                "this card's ray-tracing tier is {tier}, below DXR 1.1: rays run in Shiraz's no-RT path and find \
                 nothing. This is not a pass; the gate needs a run on a DXR 1.1 card"
            );
        }
        None if g2.verdict == Verdict::Pass => g2.verdict = Verdict::Hold,
        _ => {}
    }
    let g3 = counted(
        "G3",
        "Present sync (check 4)",
        vec![
            ("unmet_waits", s.unmet_waits),
            ("forced_runs", s.forced_runs),
            ("presents_forced", s.presents_forced),
        ],
        format!(
            "no wait limit; presents that waited for their queues: {}, longest wait {} ms, presents the watchdog \
             warned about: {}",
            s.presents_held, s.longest_wait_ms, s.presents_warned
        ),
    );
    let mut g4 = counted(
        "G4",
        "Loops & mesh (check 3)",
        vec![("loop_limit", s.loop_limit), ("indirect_mesh_dropped", s.mesh_indirect_dropped)],
        format!(
            "the game's shapes are drawn with its mesh programs; mesh dispatches with y or z groups, passed as given: {}; indirect mesh dispatches run through \
             ExecuteIndirect: {}; the two *_over_api_limit counts are dispatches that asked for more than Direct3D's \
             65,535 groups in a dimension and hold the gate",
            s.mesh_yz, s.mesh_indirect_run
        ),
    );
    g4.limits = vec![("compute_over_api_limit", s.compute_cut), ("mesh_over_api_limit", s.mesh_cut)];
    if g4.verdict == Verdict::Pass && Verdict::of(&g4.limits) == Verdict::Fail {
        g4.verdict = Verdict::Hold;
    }
    let g5 = counted(
        "G5",
        "Honest frames (check 4)",
        vec![
            ("generated", s.generated),
            ("generated_dropped", s.generated_dropped),
            ("title_frames_not_shown", s.not_shown),
            ("presents_failed", s.present_failed),
        ],
        format!(
            "raw frames: the game presented {}, Windows took {}, of them {} with the window hidden; frame generation \
             is off; a PresentMon capture of the same run has to agree",
            s.title_presents, s.shown, s.hidden
        ),
    );
    [g0, g1, g2, g3, g4, g5, preset_gate(s)]
}

/// G6: the run against its declared preset.
fn preset_gate(s: &Seen) -> Gate {
    let title = "Fair defaults (check 5)";
    let Some((p, removed)) = s.preset else {
        return Gate {
            name: "G6",
            title,
            verdict: Verdict::Fail,
            counters: vec![("no_declared_preset", 1)],
            limits: Vec::new(),
            note: "the run was not locked to a preset".to_owned(),
        };
    };
    let counters = vec![
        ("pictures_of_another_size", s.output_off),
        ("wrong_upscaler", u64::from(s.upscaler != p.upscaler)),
        (
            "wrong_render_size",
            u64::from(s.upscale.is_some_and(|[rw, rh, ow, oh]| {
                (ow, oh) != p.output || p.render.is_some_and(|render| render != (rw, rh))
            })),
        ),
        ("upscales_failed", s.upscales_failed),
        ("textures_thinned", s.textures_thinned),
    ];
    // Nothing presented, or nothing upscaled where the preset has it, shows nothing yet.
    let shown = s.output != (0, 0) && (p.render.is_none() || s.upscale.is_some());
    let verdict = match Verdict::of(&counters) {
        Verdict::Pass if !shown => Verdict::Hold,
        v => v,
    };
    let render = match s.upscale {
        Some([rw, rh, ow, oh]) => format!("upscaled from {rw}x{rh} to {ow}x{oh}"),
        None if p.render.is_none() => "the game's own render size".to_owned(),
        None => "nothing upscaled yet".to_owned(),
    };
    Gate {
        name: "G6",
        title,
        verdict,
        counters,
        limits: Vec::new(),
        note: format!(
            "entry point scored: vodka.exe run in Benchmark mode (SHIRAZ_BENCHMARK=1, the launcher's Benchmark mode with \
             the Default renderer), not normal play; declared preset {}: {}; seen: presents {}x{}, {render}{}{}; switches taken out for it: {removed}. Benchmark \
             mode is itself a switch, off by default: normal play does not run this preset and is non-parity",
            p.name,
            p.about,
            s.output.0,
            s.output.1,
            if s.upscaler_says.is_empty() { "" } else { ", " },
            s.upscaler_says.trim_end_matches('.'),
        ),
    }
}

/// The rubric's score for `gates`, as far as one log can say it: never a full pass.
fn result(gates: &[Gate]) -> String {
    let with = |v: Verdict| -> Vec<&str> { gates.iter().filter(|g| g.verdict == v).map(|g| g.name).collect() };
    let (failed, held) = (with(Verdict::Fail), with(Verdict::Hold));
    let card = if with(Verdict::NotThisCard).is_empty() {
        String::new()
    } else {
        "; G2 is N/A-CARD, so this card cannot give a full pass".to_owned()
    };
    if !failed.is_empty() {
        return format!("REJECT ({}){card}", failed.join(", "));
    }
    let left = "a full pass is the reviewers' to give, on Series S and Series X runs, each cold and warm, on a DXR 1.1 \
                card, with PresentMon captures";
    match held.as_slice() {
        [] => format!("no violation counted so far{card}; {left}"),
        ["G0"] => format!("HOLD (G0 only: the hash is for the reviewers to compare); no violation counted so far{card}; {left}"),
        held => format!("HOLD ({}){card}", held.join(", ")),
    }
}

/// The receipt's text.
fn text(s: &Seen, elapsed: Duration) -> String {
    let gates = gates(s);
    let lines: Vec<String> = gates.iter().map(|g| format!("  {}", g.line())).collect();
    format!(
        "Shiraz benchmark receipt (rubric v4) after {} presents, {:.0} s; every counter counts from the start of the \
         run:\n  track: {}\n{}\n  shaders: {} from the cache, {} translated this run (none from the cache is a cold run)\n  \
         result: {}",
        s.title_presents,
        elapsed.as_secs_f64(),
        track(s),
        lines.join("\n"),
        s.shaders_cached,
        s.shaders_translated,
        result(&gates),
    )
}

/// What this run has counted so far.
fn seen() -> Seen {
    let build = BUILD.get();
    let limit = larp_shader::emit::loop_limit();
    let tier = TIER.load(Relaxed);
    let output = OUTPUT.load(Relaxed);
    let (shaders_cached, shaders_translated) = crate::shader_cache::counts();
    Seen {
        version: build.map_or("not known", |b| b.version),
        build: build.map_or("not known", |b| b.id),
        program: PROGRAM.get().cloned(),
        shaders_built: build.map_or("", |b| b.shaders),
        shaders_used: crate::shader_replace::folder_digest(),
        not_ready_skips: NOT_READY_SKIPS.get(),
        not_run: NOT_RUN.get(),
        indirect_dropped: INDIRECT_DROPPED.get(),
        stand_ins: STAND_INS.get(),
        rewrites: crate::shader_replace::replaced(),
        tier: (tier != u64::MAX).then_some(tier),
        software_rays: larp_shader::soft_rt(),
        rt_skipped: RT_SKIPPED.get(),
        instance_misses: crate::rt::instance_misses_total().unwrap_or(0),
        refused_builds: RT_REFUSED_BUILDS.get(),
        structures_lost: RT_LOST.get(),
        pool_full: RT_POOL_FULL.get(),
        unbuilt_empty: RT_UNBUILT_EMPTY.get(),
        unmet_waits: UNMET_WAITS.get(),
        forced_runs: FORCED_RUNS.get(),
        presents_forced: PRESENTS_FORCED.get(),
        presents_held: PRESENTS_HELD.get(),
        longest_wait_ms: LONGEST_SETTLE_US.load(Relaxed) / 1000,
        presents_warned: PRESENTS_WATCHDOG.load(Relaxed),
        loop_limit: if limit == larp_shader::emit::NO_LOOP_LIMIT { 0 } else { u64::from(limit) },
        compute_cut: COMPUTE_CUT.get(),
        mesh_cut: MESH_CUT.get(),
        mesh_indirect_dropped: MESH_INDIRECT_DROPPED.get(),
        mesh_yz: MESH_YZ.get(),
        mesh_indirect_run: MESH_INDIRECT_RUN.get(),
        title_presents: PRESENTS.load(Relaxed),
        shown: SHOWN.get(),
        hidden: SHOWN_HIDDEN.get(),
        present_failed: SHOWN_FAILED.get(),
        not_shown: NOT_SHOWN.get(),
        generated: crate::dlssfg::generated_total(),
        generated_dropped: crate::dlssfg::dropped_total(),
        preset: lock::locked(),
        output: ((output >> 32) as u32, output as u32),
        output_off: OUTPUT_OFF.get(),
        upscaler: crate::dlss::upscaler(),
        upscaler_says: crate::dlss::status(),
        upscale: crate::dlss::dispatch_sizes(),
        upscales_failed: UPSCALES_FAILED.get(),
        textures_thinned: u64::from(crate::cardmem::pressure_level() + crate::cardmem::texture_drop()),
        shaders_cached,
        shaders_translated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Series S run on a DXR 1.1 card with nothing dropped.
    fn clean() -> Seen {
        Seen {
            version: "3.4",
            build: "VODKA-BUILD-ID:abc;",
            program: Some("00ff".to_owned()),
            shaders_built: "d1",
            shaders_used: Some("d1".to_owned()),
            tier: Some(11),
            title_presents: 100,
            shown: 100,
            preset: Some((&lock::SERIES_S, 0)),
            output: (1920, 1080),
            upscaler: crate::dlss::FSR,
            upscale: Some([1280, 720, 1920, 1080]),
            ..Seen::default()
        }
    }

    fn verdict(s: &Seen, name: &str) -> Verdict {
        gates(s).iter().find(|g| g.name == name).unwrap().verdict
    }

    #[test]
    fn benchmark_receipt_of_a_clean_run_holds_only_on_the_hash_and_claims_no_full_pass() {
        let s = clean();
        for name in ["G1", "G2", "G3", "G4", "G5", "G6"] {
            assert_eq!(verdict(&s, name), Verdict::Pass, "{name}");
        }
        assert_eq!(verdict(&s, "G0"), Verdict::Hold);
        let text = text(&s, Duration::from_secs(15));
        assert!(text.contains("result: HOLD (G0 only"), "{text}");
        assert!(!text.contains("FULL PASS") && !text.contains("PASS-C"), "{text}");
        for name in ["G0", "G1", "G2", "G3", "G4", "G5", "G6"] {
            assert!(text.contains(&format!("\n  {name} ")), "{name}: {text}");
        }
    }

    /// Rewritten shaders choose the track and fail nothing since the rubric's v4.
    #[test]
    fn benchmark_receipt_puts_rewritten_shaders_in_the_native_enhanced_track() {
        let s = Seen { rewrites: 123, ..clean() };
        assert!(gates(&s).iter().all(|g| g.verdict != Verdict::Fail));
        let text = text(&s, Duration::from_secs(15));
        assert!(text.contains("\n  track: native-enhanced (123 of the game's programs"), "{text}");
    }

    /// Any one counted drop, cap or force fails its gate and the run: a counter is never a note.
    #[test]
    fn benchmark_receipt_fails_the_gate_of_every_violation() {
        type Break = fn(&mut Seen);
        let breaks: &[(&str, Break)] = &[
            ("G0", |s| s.shaders_used = Some("other".to_owned())),
            ("G1", |s| s.not_ready_skips = 1),
            ("G1", |s| s.not_run = 1),
            ("G1", |s| s.indirect_dropped = 1),
            ("G1", |s| s.stand_ins = 1),
            ("G2", |s| s.rt_skipped = 1),
            ("G2", |s| s.instance_misses = 1),
            ("G2", |s| s.refused_builds = 1),
            ("G2", |s| s.structures_lost = 1),
            ("G2", |s| s.pool_full = 1),
            ("G2", |s| s.unbuilt_empty = 1),
            ("G2", |s| s.software_rays = true),
            ("G3", |s| s.unmet_waits = 1),
            ("G3", |s| s.forced_runs = 1),
            ("G3", |s| s.presents_forced = 1),
            ("G4", |s| s.loop_limit = 1 << 20),
            ("G4", |s| s.mesh_indirect_dropped = 1),
            ("G5", |s| s.generated = 1),
            ("G5", |s| s.generated_dropped = 1),
            ("G5", |s| s.not_shown = 1),
            ("G5", |s| s.present_failed = 1),
            ("G6", |s| s.preset = None),
            ("G6", |s| s.output_off = 1),
            ("G6", |s| s.upscaler = crate::dlss::XESS),
            ("G6", |s| s.upscale = Some([960, 540, 1920, 1080])),
            ("G6", |s| s.upscales_failed = 1),
            ("G6", |s| s.textures_thinned = 1),
        ];
        for (n, (name, change)) in breaks.iter().enumerate() {
            let mut s = clean();
            change(&mut s);
            assert_eq!(verdict(&s, name), Verdict::Fail, "{n}: {name}");
            assert_eq!(result(&gates(&s)), format!("REJECT ({name})"), "{n}");
        }
    }

    /// The rubric's one exception: what only Direct3D's own limit cut holds G4, counted, and never passes it.
    #[test]
    fn benchmark_receipt_holds_on_a_true_limit_of_direct3d() {
        for cut in [|s: &mut Seen| s.compute_cut = 1, |s: &mut Seen| s.mesh_cut = 1] {
            let mut s = clean();
            cut(&mut s);
            assert_eq!(verdict(&s, "G4"), Verdict::Hold);
            assert!(gates(&s).iter().any(|g| g.line().contains("_over_api_limit=1")));
            s.loop_limit = 1;
            assert_eq!(verdict(&s, "G4"), Verdict::Fail);
        }
    }

    #[test]
    fn benchmark_receipt_says_not_this_card_below_dxr_1_1_and_never_a_pass() {
        let s = Seen { tier: Some(10), software_rays: true, ..clean() };
        assert_eq!(verdict(&s, "G2"), Verdict::NotThisCard);
        let line = gates(&s)[2].line();
        assert!(line.starts_with("G2 Ray tracing (check 2): N/A-CARD"), "{line}");
        assert!(result(&gates(&s)).contains("cannot give a full pass"));
        // A card nobody asked about is not a pass either.
        assert_eq!(verdict(&Seen { tier: None, ..clean() }, "G2"), Verdict::Hold);
    }

    #[test]
    fn benchmark_receipt_holds_the_preset_until_a_picture_shows_it() {
        assert_eq!(verdict(&Seen { upscale: None, ..clean() }, "G6"), Verdict::Hold);
        assert_eq!(verdict(&Seen { output: (0, 0), ..clean() }, "G6"), Verdict::Hold);
        let x = Seen {
            preset: Some((&lock::SERIES_X, 0)),
            output: (3840, 2160),
            upscaler: crate::dlss::OWN,
            upscale: None,
            ..clean()
        };
        assert_eq!(verdict(&x, "G6"), Verdict::Pass);
    }

    #[test]
    fn benchmark_wait_at_a_present_ends_only_when_the_queues_settle() {
        let mut left = 40;
        settle_at_present(|| {
            left -= 1;
            left == 0
        });
        assert_eq!(left, 0);
    }
}
