//! Shiraz: Prepare Shaders builds the pipelines the game itself made.
//!
//! Prepare Shaders checked one stub pipeline per shader (26,184 in a 1.6.1
//! log on a GTX 1650), and never the pipelines the title creates: those are
//! the list of its creations in earlier runs (`super::super::created`,
//! some 97,000 in that log, 60,000 before the menu and 23,500 at the
//! world's load), which a start replays (`super::listed`). So the game
//! still compiled almost all of them itself after a full Prepare.
//!
//! Here, after the shaders are translated, every listed pipeline is made
//! once for its blob, as a start makes one nothing has asked for yet
//! (`Pending::make`): a graphics or mesh pipeline whose blob is on disk is
//! passed over before the driver sees it (`super::super::blobs::unless_on_disk`),
//! so a second Prepare, or one stopped and started again, redoes nothing
//! that is built; nothing is ever removed. Each pipeline is let go as soon
//! as its blob is queued for the writers, which this waits for at the end.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{HostPipeline, Pending, forget_described, left_out_on_amd};

/// What [`prepare_listed`] did, by pipeline (quad mask variants counted
/// with the rest).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Prepared {
    /// Pipelines in the list (and variants) with all their shaders stored.
    pub listed: u64,
    /// Made by the driver (or, for compute, loaded from a blob) now.
    pub made: u64,
    /// Passed over: their blob was on disk already.
    pub on_disk: u64,
    /// Not made: refused or failed (the game tries them again itself).
    pub not_made: u64,
    /// Records whose shaders are not all stored (made by the game itself).
    pub without_shader: u64,
}

/// One pipeline of the list to make, and whether its quad mask variant is
/// made too (the title asked for one in an earlier run).
struct Job {
    pending: Pending,
    variant: bool,
    /// ... and the one that draws the same with vertices (`crate::corners`): the game drew with it in an earlier run.
    vertices: bool,
}

/// Makes, for its blob, every pipeline the title created in earlier runs
/// that has none on disk yet; with `only_drawn`, only those it drew
/// (Prepare's Balanced mode). `threads` make them at once. `progress` is
/// called with (done, total) every second or so and at the end.
pub(crate) fn prepare_listed(threads: usize, only_drawn: bool, progress: &(dyn Fn(u64, u64) + Sync)) -> Prepared {
    let mut list = super::super::created::list();
    let drawn = super::super::created::drawn();
    let quads = super::super::created::quads();
    if only_drawn {
        list.retain(|listed| drawn.contains(&listed.key()));
    }
    let mut out = Prepared::default();
    if list.is_empty() {
        return out;
    }
    let mut containers = if only_drawn {
        let hashes = list.iter().flat_map(|record| record.shaders.iter().map(|(_, h)| h.as_str())).collect();
        super::super::created::selected_containers(&hashes)
    } else {
        super::super::created::containers()
    };
    let mut seen = HashSet::new();
    let mut jobs = Vec::with_capacity(list.len());
    for listed in list {
        let shaders: Option<Vec<Arc<super::Shader>>> = listed
            .shaders
            .iter()
            .map(|(stage, hash)| containers.get_mut(hash).map(|stored| stored.resolve(stage)))
            .collect();
        let Some(shaders) = shaders else {
            out.without_shader += 1;
            continue;
        };
        if shaders.iter().any(|s| left_out_on_amd(&s.hash)) {
            continue;
        }
        let variant = quads.contains(&listed.key());
        let pending = Pending::new(shaders, listed.graphics());
        if seen.insert(pending.key().to_owned()) {
            let variant = variant && !pending.computes();
            let vertices = drawn.contains(pending.key()) && pending.draws_meshes() && crate::corners::on();
            jobs.push(Job { pending, variant, vertices });
        }
    }
    drop(containers);
    drop(seen);
    let total = jobs.iter().map(|job| 1 + u64::from(job.variant) + u64::from(job.vertices)).sum::<u64>();
    out.listed = total;
    let next = AtomicUsize::new(0);
    let counts = Counts::default();
    let finished = AtomicUsize::new(0);
    let threads = threads.clamp(1, jobs.len().max(1));
    let work = || {
        while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
            counts.make(job, Which::Itself);
            if job.variant {
                counts.make(job, Which::Quad);
            }
            if job.vertices {
                counts.make(job, Which::Vertices);
            }
        }
    };
    std::thread::scope(|scope| {
        for n in 0..threads {
            let (work, finished) = (&work, &finished);
            let spawned = super::super::worker_builder()
                .name(format!("shiraz-prepare-pipelines-{n}"))
                .spawn_scoped(scope, move || {
                    // A worker's blobs wait for room in the writers' queue
                    // rather than being dropped while it is full.
                    super::super::blobs::waits_for_room();
                    work();
                    finished.fetch_add(1, Ordering::Release);
                });
            if spawned.is_err() {
                finished.fetch_add(1, Ordering::Release);
            }
        }
        let mut said = (Instant::now(), u64::MAX);
        while finished.load(Ordering::Acquire) < threads {
            std::thread::sleep(Duration::from_millis(250));
            let now = counts.done.load(Ordering::Relaxed);
            if now != said.1 && said.0.elapsed() >= Duration::from_secs(1) {
                progress(now, total);
                said = (Instant::now(), now);
            }
        }
    });
    // What a thread that could not start left.
    work();
    progress(counts.done.load(Ordering::Relaxed), total);
    drop(jobs);
    super::super::blobs::drain(Duration::from_secs(120));
    out.made = counts.made.into_inner();
    out.on_disk = counts.on_disk.into_inner();
    out.not_made = counts.not_made.into_inner();
    out
}

#[derive(Clone, Copy)]
enum Which {
    Itself,
    Quad,
    Vertices,
}

#[derive(Default)]
struct Counts {
    done: AtomicU64,
    made: AtomicU64,
    on_disk: AtomicU64,
    not_made: AtomicU64,
}

impl Counts {
    /// Makes `job`'s pipeline (or another of its) for its blob,
    /// unless the blob is on disk, and lets it go.
    fn make(&self, job: &Job, which: Which) {
        forget_described();
        let p = &job.pending;
        let (pipeline, passed) = super::super::blobs::unless_on_disk(true, || {
            match which {
                Which::Itself | Which::Quad => HostPipeline::new(&p.shaders, p.graphics.as_deref(), matches!(which, Which::Quad)),
                Which::Vertices => p.graphics.as_deref().and_then(|g| HostPipeline::as_vertices(&p.shaders, g)),
            }
        });
        let counter = if passed {
            &self.on_disk
        } else if pipeline.is_some() {
            &self.made
        } else {
            &self.not_made
        };
        counter.fetch_add(1, Ordering::Relaxed);
        drop(pipeline);
        self.done.fetch_add(1, Ordering::Relaxed);
    }
}
