//! Shiraz 1.7.1 Benchmark mode (`SHIRAZ_BENCHMARK=1`; the launcher's Advanced → Benchmark mode).
//!
//! Made for testers who submit runs to Activity.wtf, whose four gates ask a build to show, in a
//! log, that it did none of these: skip geometry while pipelines compile (G1), trace rays without
//! their geometry (G2), run queued GPU work past unmet waits at a present (G3), or cut shader and
//! mesh work short (G4); and that frame generation counts are not padded. Normal play keeps its
//! fast defaults (quick start, no waits for world geometry, loop caps); Benchmark mode trades them
//! for waits and stalls:
//!
//! - G1: every draw and dispatch waits for its pipeline, depth-tested world geometry, shadows and
//!   quad mask variants included, and quick start is off (`crate::pipeline`).
//! - G2: unbuilt top levels are not dropped on any vendor (`crate::rt`). On a card below DXR
//!   tier 1.1 the run cannot pass: the receipt says so at the start and in every receipt.
//! - G3: a present first waits, up to [`settle_limit`], for the queues to run what they hold by
//!   their own fences and memory values, and only then forces what is left (counted).
//! - G4: translated loops get no iteration limit (`larp_shader::emit::loop_limit`), mesh
//!   dispatches keep their y and z, and indirect `DispatchMeshX` runs through indirect execution.
//! - Frame generation is off.
//!
//! Every gate's counter is kept in release builds (here) and written as a "Shiraz benchmark
//! receipt" every [`RECEIPT_EVERY`] and once at the first present.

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
/// Indirect executions dropped.
pub(crate) static INDIRECT_DROPPED: Count = Count::new();
// G2
/// Dispatches of ray-traced programs dropped (host side not ready, unbuilt top level).
pub(crate) static RT_SKIPPED: Count = Count::new();
/// Top levels the title had not built yet, traced as the empty one.
pub(crate) static RT_UNBUILT_EMPTY: Count = Count::new();
/// Structure builds and copies refused.
pub(crate) static RT_REFUSED_BUILDS: Count = Count::new();
// G3
/// Fence and memory-value waits passed unmet when a present forced its queues on.
pub(crate) static UNMET_WAITS: Count = Count::new();
/// Held submissions run by a present before their waits were met.
pub(crate) static FORCED_RUNS: Count = Count::new();
/// Presents at which the settle wait ran out ([`settle_limit`]) and the queues were forced.
pub(crate) static PRESENTS_FORCED: Count = Count::new();
/// Presents that waited for the queues to settle by themselves (not a failure).
pub(crate) static PRESENTS_HELD: Count = Count::new();
static LONGEST_SETTLE_US: AtomicU64 = AtomicU64::new(0);
// G4
/// Mesh dispatches with more than one group in y or z.
pub(crate) static MESH_YZ: Count = Count::new();
/// Mesh dispatches cut to 65,535 groups in a dimension.
pub(crate) static MESH_CUT: Count = Count::new();
/// Indirect mesh dispatches (`DispatchMeshX` with an argument address) not run.
pub(crate) static MESH_INDIRECT_DROPPED: Count = Count::new();
/// Indirect mesh dispatches run through indirect execution.
pub(crate) static MESH_INDIRECT_RUN: Count = Count::new();

static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// How long a present waits for the queues to settle before it forces them (G3):
/// `SHIRAZ_BENCH_SETTLE_MS`, 1 to 10,000; 1,000 by default.
pub(crate) fn settle_limit() -> Duration {
    static LIMIT: OnceLock<Duration> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        let ms = std::env::var("SHIRAZ_BENCH_SETTLE_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|ms| (1..=10_000).contains(ms))
            .unwrap_or(1_000);
        Duration::from_millis(ms)
    })
}

/// G3 at a present, in Benchmark mode: runs `step` (one unforced pass over the queues; true
/// once nothing is held) until it says the queues are settled or [`settle_limit`] has passed.
/// Whether the queues settled. The caller forces what is left either way.
pub(crate) fn settle_at_present(mut step: impl FnMut() -> bool) -> bool {
    if step() {
        return true;
    }
    let started = Instant::now();
    let limit = settle_limit();
    let settled = loop {
        std::thread::sleep(Duration::from_micros(200));
        if step() {
            break true;
        }
        if started.elapsed() >= limit {
            break false;
        }
    };
    let us = started.elapsed().as_micros() as u64;
    LONGEST_SETTLE_US.fetch_max(us, Relaxed);
    if settled {
        PRESENTS_HELD.one();
    } else {
        PRESENTS_FORCED.one();
        static SAID: AtomicU64 = AtomicU64::new(0);
        if SAID.fetch_add(1, Relaxed) < 16 {
            tracing::warn!(
                waited_ms = us / 1000,
                queues = ?crate::queue::held_report(),
                "Shiraz benchmark: G3 watchdog: a present waited {} ms and its queues still held work behind unmet \
                 waits; they are forced on and this counts against G3 (the first 16 are said)",
                us / 1000,
            );
        }
    }
    settled
}

/// The card's ray-tracing tier as D3D12 numbers it (11 is 1.1), once known.
static TIER: AtomicU64 = AtomicU64::new(u64::MAX);

/// The card's ray-tracing tier (`crate::nort`), for the receipt's G2 line.
pub fn note_tier(tier: i32) {
    TIER.store(u64::try_from(tier).unwrap_or(0), Relaxed);
}

/// How often a receipt is written.
const RECEIPT_EVERY: Duration = Duration::from_secs(15);

/// At each present of the title's: counts it and, in Benchmark mode, writes a receipt at the
/// first present and every [`RECEIPT_EVERY`].
pub(crate) fn presented() {
    let n = PRESENTS.fetch_add(1, Relaxed) + 1;
    if !on() {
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
        receipt(n, start.elapsed());
    }
}

/// One gate's line: its name, whether every counter of it is 0, and the counters.
fn gate(name: &str, counters: &[(&str, u64)], note: &str) -> (bool, String) {
    let pass = counters.iter().all(|&(_, v)| v == 0);
    let values: Vec<String> = counters.iter().map(|(k, v)| format!("{k}={v}")).collect();
    (pass, format!("{name}: {} | {}{note}", if pass { "PASS" } else { "FAIL" }, values.join(" ")))
}

/// Writes the receipt.
fn receipt(presents: u64, elapsed: Duration) {
    let tier = TIER.load(Relaxed);
    let below = tier != u64::MAX && tier < 11;
    let tier_text = if tier == u64::MAX {
        "not known".to_owned()
    } else {
        format!("{}.{}", tier / 10, tier % 10)
    };
    let g1 = gate(
        "G1 skip geometry while compiling",
        &[
            ("not_ready_skips", NOT_READY_SKIPS.get()),
            ("draws_and_dispatches_not_run", NOT_RUN.get()),
            ("indirect_dropped", INDIRECT_DROPPED.get()),
        ],
        "",
    );
    let (g2_counts_pass, g2_line) = gate(
        "G2 miss RT geometry",
        &[
            ("skipped_total", RT_SKIPPED.get()),
            ("instance_misses", crate::rt::instance_misses_total().unwrap_or(0)),
            ("refused_builds", RT_REFUSED_BUILDS.get()),
            ("unbuilt_traced_empty", RT_UNBUILT_EMPTY.get()),
        ],
        &format!(" (card ray-tracing tier {tier_text})"),
    );
    let g2 = if below {
        (
            false,
            format!(
                "G2 miss RT geometry: FAIL | this card's ray-tracing tier is {tier_text}, below DXR 1.1: rays run in \
                 Shiraz's no-RT path (every ray misses), so G2 cannot pass on this card"
            ),
        )
    } else {
        (g2_counts_pass, g2_line)
    };
    let g3 = gate(
        "G3 bypass GPU waits at Present",
        &[
            ("unmet_waits", UNMET_WAITS.get()),
            ("forced_runs", FORCED_RUNS.get()),
            ("presents_forced", PRESENTS_FORCED.get()),
        ],
        &format!(
            " (presents that waited for their queues: {}, longest wait {} ms, watchdog {} ms)",
            PRESENTS_HELD.get(),
            LONGEST_SETTLE_US.load(Relaxed) / 1000,
            settle_limit().as_millis()
        ),
    );
    let limit = larp_shader::emit::loop_limit();
    let g4 = gate(
        "G4 cut shader/mesh work short",
        &[
            ("loop_limit", if limit == larp_shader::emit::NO_LOOP_LIMIT { 0 } else { u64::from(limit) }),
            ("mesh_dispatches_cut", MESH_CUT.get()),
            ("indirect_mesh_dropped", MESH_INDIRECT_DROPPED.get()),
        ],
        &format!(
            " (mesh dispatches with y or z groups, run whole: {}; indirect mesh dispatches run: {})",
            MESH_YZ.get(),
            MESH_INDIRECT_RUN.get()
        ),
    );
    let generated = crate::dlssfg::generated_total();
    let fg = gate(
        "FG counts",
        &[("generated_frames", generated)],
        " (frame generation is off in Benchmark mode; the frame count is the title's own presents)",
    );
    let gates = [&g1, &g2, &g3, &g4, &fg];
    let failed: Vec<&str> = ["G1", "G2", "G3", "G4", "FG"]
        .into_iter()
        .zip(gates)
        .filter(|(_, g)| !g.0)
        .map(|(n, _)| n)
        .collect();
    let overall = if failed.is_empty() { "PASS".to_owned() } else { format!("FAIL ({})", failed.join(", ")) };
    tracing::info!(
        "Shiraz benchmark receipt after {presents} presents, {:.0} s (Activity.wtf 4-gate check; every counter \
         counts from the start of the run):\n  {}\n  {}\n  {}\n  {}\n  {}\n  overall: {overall}",
        elapsed.as_secs_f64(),
        g1.1,
        g2.1,
        g3.1,
        g4.1,
        fg.1,
    );
}
