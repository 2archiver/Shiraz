//! Shiraz's Benchmark mode in the native renderer (`SHIRAZ_BENCHMARK=1`, `docs/BENCHMARK.md`): a "Shiraz benchmark receipt" in the log at the end of
//! the first frame and every [`EVERY`] after it, with the gates G0 to G6 of the testers' rubric v4 as far as this renderer counts them ([`gates`]). It counts and says, and changes nothing that is drawn, waited for or shown.
//!
//! The counters here are added to where something is not done as the console does it, which is never on the way of an ordinary draw; with Benchmark
//! mode off the end of a frame costs one look at a kept answer ([`on`]).
mod gates;
mod sha256;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::recorder::Renderer;
use super::submit::Submission;

/// How often a receipt is written.
const EVERY: Duration = Duration::from_secs(15);

/// How many passes a translated loop of `render.pack` makes at the most, unless it counts to a constant: the highest of darner-shader's limits, which
/// are made into the pack (`lower::count_iteration`: 128 in a pixel program, 256 in a vertex or mesh one, 4,096 in a compute one). (Its own copy here:
/// this crate does not link the converter. Change both together.)
const LOOP_LIMIT: u64 = 1 << 12;

/// The title's programs `render.pack` has a rewrite of ours for (`native/darner/shaders/replace`, `<hash>.<stage>.hlsl`), which runs in place of the
/// translation: they put a run in the rubric's native-enhanced track. (Its own copy, as [`LOOP_LIMIT`]; the test below counts the folder.)
const REWRITES: u64 = 101;

#[cfg(test)]
#[test]
fn the_rewrites_of_the_receipt_are_those_of_the_folder() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../darner/shaders/replace");
    let names = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
    assert_eq!(names.filter(|n| n.strip_suffix(".hlsl").is_some_and(|n| n.split('.').count() == 2)).count() as u64, REWRITES);
}

/// Direct3D runs no more groups than this in a dimension of a dispatch or a mesh draw.
pub(super) const MOST_GROUPS: u32 = 65_535;

/// A counter of the receipt: kept whether or not Benchmark mode is on (an add is all it costs).
pub(super) struct Count(AtomicU64);

impl Count {
    const fn new() -> Count {
        Count(AtomicU64::new(0))
    }

    pub(super) fn one(&self) {
        self.0.fetch_add(1, Relaxed);
    }

    fn get(&self) -> u64 {
        self.0.load(Relaxed)
    }
}

// G1
/// Draws, dispatches, clears and copies not recorded because there was no list of the engine's or of ours for them.
pub(super) static NO_LIST: Count = Count::new();
/// Indirect draws and dispatches not recorded because their arguments lie outside the title's memory on the card.
pub(super) static INDIRECT_DROPPED: Count = Count::new();
/// Draws and dispatches of a light pass the player leaves out ([`super::light`]), and of those the ones that need rays.
pub(super) static LIGHT_LEFT_OUT: Count = Count::new();
pub(super) static RAY_PASSES_LEFT_OUT: Count = Count::new();
// G2
/// The reflections' misses recorded as "nothing found" because rays are off.
pub(super) static MISSES_WITHOUT_RAYS: Count = Count::new();
// G3
/// Waits of the engine's queues that no queue was given: no fence could be made for the word.
pub(super) static WAITS_NOT_MADE: Count = Count::new();
// G4
/// Direct dispatches and mesh draws with more groups in a dimension than Direct3D runs ([`MOST_GROUPS`]): passed as given.
pub(super) static OVER_LIMIT: Count = Count::new();
// G5
/// Presents of the window's buffers that Windows took, of them those it answered with "nobody sees the window", and those it refused.
pub(super) static PRESENTS_TAKEN: Count = Count::new();
pub(super) static PRESENTS_HIDDEN: Count = Count::new();
pub(super) static PRESENTS_FAILED: Count = Count::new();
/// Frames the engine showed that came to no picture in the window ([`super::screen`]'s "not shown").
pub(super) static NOT_SHOWN: Count = Count::new();
/// Generated pictures of ours left out because the next frame overtook them, and the engine's frames left out with all of theirs ([`super::generate::Pace`]).
pub(super) static GENERATED_LEFT_OUT: Count = Count::new();
pub(super) static FRAMES_DROPPED: Count = Count::new();
// G6
/// Upscales of ours the engine asked for and that were not done.
pub(super) static UPSCALES_FAILED: Count = Count::new();
/// The last upscale of ours: from which size, to which (width above height; 0: none yet).
static UPSCALED_FROM: AtomicU64 = AtomicU64::new(0);
static UPSCALED_TO: AtomicU64 = AtomicU64::new(0);

/// The engine's frames since the first receipt's.
static FRAMES: AtomicU64 = AtomicU64::new(0);
/// When the next receipt is due, in milliseconds from the first.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Whether Benchmark mode is on (`SHIRAZ_BENCHMARK` is `1`). Read once.
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SHIRAZ_BENCHMARK").is_ok_and(|v| v.trim() == "1"))
}

/// The engine asked an upscaler of ours for a picture of `output` from one of `render`.
pub(super) fn upscaled(render: [u32; 2], output: [u32; 2]) {
    let pair = |[w, h]: [u32; 2]| u64::from(w) << 32 | u64::from(h);
    UPSCALED_FROM.store(pair(render), Relaxed);
    UPSCALED_TO.store(pair(output), Relaxed);
}

/// At the end of each of the engine's frames: in Benchmark mode a receipt at the first and every [`EVERY`].
pub(super) fn frame_ends(r: &Renderer, lists: &Submission, device: &super::device::Device) {
    if !on() {
        return;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    let start = *START.get_or_init(|| {
        hash_the_build();
        Instant::now()
    });
    let frames = FRAMES.fetch_add(1, Relaxed) + 1;
    let now = start.elapsed();
    let ms = now.as_millis() as u64;
    if ms < NEXT.load(Relaxed) {
        return;
    }
    NEXT.store(ms + EVERY.as_millis() as u64, Relaxed);
    let seen = seen(r, lists, device, frames);
    tracing::info!("{}", gates::text(&seen, now));
}

/// The hashes of G0, once taken.
struct Hashes {
    program: String,
    library: String,
    pack: String,
    pack_for: Option<String>,
}

static HASHES: OnceLock<Hashes> = OnceLock::new();

/// Hashes the running program, the library it begins in and the shader pack beside it, on a thread of its own: the pack is large. The thread is in
/// Windows' background mode, so its reads of the disk go after the game's.
fn hash_the_build() {
    let hash = || {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        // SAFETY: this thread's own. (Without it the hashes are taken all the same.)
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
        let folder = std::env::current_exe().ok().and_then(|exe| Some((exe.parent()?.to_path_buf(), exe)));
        let of = |path: Option<PathBuf>| path.map_or_else(|| "not read: no folder".to_owned(), |p| sha256::of_file(&p).unwrap_or_else(|e| format!("not read: {e}")));
        let (folder, exe) = folder.unzip();
        let beside = |name: &str| folder.as_deref().map(|f: &Path| f.join(name));
        let _ = HASHES.set(Hashes {
            program: of(exe),
            library: of(beside("shiraz_native.dll")),
            pack: of(beside("render.pack")),
            pack_for: beside("render.pack.for").and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.trim().to_owned()),
        });
    };
    if std::thread::Builder::new().name("benchmark hashes".to_owned()).spawn(hash).is_err() {
        let no = || "not read: no thread for it".to_owned();
        let _ = HASHES.set(Hashes { program: no(), library: no(), pack: no(), pack_for: None });
    }
}

/// What this run has counted so far.
fn seen(r: &Renderer, lists: &Submission, device: &super::device::Device, frames: u64) -> gates::Seen {
    static VERSION: OnceLock<String> = OnceLock::new();
    static TIER: OnceLock<Option<i32>> = OnceLock::new();
    let n = |v: &AtomicU64| v.load(Relaxed);
    let hashes = HASHES.get();
    let card = super::card::get();
    let [lists_lost, lists_stale] = lists.not_run();
    let [given_real, given_generated] = super::frames::given_so_far();
    let pipelines = r.programs.waits();
    let pair = |v: &AtomicU64| Some(n(v)).filter(|&v| v != 0).map(|v| [(v >> 32) as u32, v as u32]);
    let upscale = pair(&UPSCALED_FROM).zip(pair(&UPSCALED_TO)).map(|([rw, rh], [ow, oh])| [rw, rh, ow, oh]);
    let upscaler = super::upscaler::taken_now().map(|who| match who {
        super::upscaler::Who::Own => gates::Up::Own,
        super::upscaler::Who::Dlss => gates::Up::Dlss,
        super::upscaler::Who::Fsr => gates::Up::Fsr,
        super::upscaler::Who::Xess => gates::Up::Xess,
    });
    gates::Seen {
        version: VERSION.get_or_init(|| std::env::var("SHIRAZ_VERSION").ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).unwrap_or_else(|| "unknown".to_owned())).clone(),
        program: hashes.map(|h| h.program.clone()),
        library: hashes.map(|h| h.library.clone()),
        pack: hashes.map(|h| h.pack.clone()),
        pack_for: hashes.and_then(|h| h.pack_for.clone()),
        left_out: n(&r.counts.left_out),
        not_made: n(&r.counts.not_made),
        masked: n(&r.counts.masked),
        light_left_out: LIGHT_LEFT_OUT.get(),
        late: n(&r.programs.counts.late),
        refused: n(&r.programs.counts.without),
        no_list: NO_LIST.get(),
        indirect_dropped: INDIRECT_DROPPED.get(),
        lists_lost,
        lists_stale,
        wait_without_limit: r.programs.wait() == super::programs::WITHOUT_LIMIT,
        rewrites: REWRITES,
        card_known: card.is_some(),
        traces: super::card::traces(),
        tier: *TIER.get_or_init(|| card.map(|c| super::card::rays_of(&c.device))),
        rays_on: r.rays.on(),
        ray_passes_left_out: RAY_PASSES_LEFT_OUT.get(),
        misses_without_rays: MISSES_WITHOUT_RAYS.get(),
        structures_without_memory: n(&r.rays.counts.refused),
        traced_before_built: n(&r.rays.counts.early),
        waits_not_made: WAITS_NOT_MADE.get(),
        engine_waits_timed_out: device.waits_timed_out(),
        loop_limit: LOOP_LIMIT,
        over_limit: OVER_LIMIT.get(),
        loops_stopped: super::loops::stopped(),
        frames,
        shown: super::frames::so_far(),
        given_real,
        given_generated,
        presents_taken: PRESENTS_TAKEN.get(),
        presents_hidden: PRESENTS_HIDDEN.get(),
        presents_failed: PRESENTS_FAILED.get(),
        not_shown: NOT_SHOWN.get(),
        generated_left_out: GENERATED_LEFT_OUT.get(),
        frames_dropped: FRAMES_DROPPED.get(),
        generation_asked: super::generate::asked(),
        console: std::env::var("DARNER_CONSOLE").ok(),
        output: super::figures::output(),
        upscaler,
        upscale,
        upscales_failed: UPSCALES_FAILED.get(),
        own_part: f32::from_bits(crate::scale::wished()),
        mip_bias: super::samplers::bias_added(),
        coarser_levels: crate::engine::levels_left_out(),
        sharper_textures: crate::engine::finer::wanted(),
        anisotropy: super::samplers::anisotropy(),
        sharpening: super::sharpen::strength(),
        hdr: super::hdr::on(),
        pipelines_loaded: pipelines.loaded,
        pipelines_made: pipelines.compiled,
    }
}
