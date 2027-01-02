//! The pipelines of the engine's pipeline objects ([`super::pipelines`] has them by description).
//!
//! The engine draws with an object of its device's; what it described when it created the object was written down then
//! ([`super::device::described`]). An object's address is used again when it is gone, so the description decides: another one at the same address
//! is another pipeline.
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use super::ahead::{Drawn, Wanted, may_fade, name_of};
use super::corners::Form;
use super::created;
use super::desc::Pipeline;
use super::fast::Map;
use super::light;
use super::pipelines::{KEPT, Made, Pipelines, VertexForms};
use super::slow::{self, On};

/// After so many turns what was drawn with in them is written down ([`Drawn::lately`]).
const LATELY: u32 = 120;

/// How many of the pipelines this PC drew with a start makes, where so many may stay ([`super::pipelines::kept_with`]). The rest of the room is for what is
/// new. A PC with 32 GB or more leaves a sixteenth: one that had drawn with 6,661 left 517 of them out, and in play each came from disk while a frame waited
/// for it. (A GTX 1650's list in Shiraz's logs had 6,290 where 6,144 were made.) One with less memory leaves a quarter: each takes 0.3 to 0.5 MB of it.
fn at_start(most: usize) -> usize {
    if most > KEPT { most * 15 / 16 } else { most * 3 / 4 }
}

/// What the engine's object stands for.
pub(crate) struct Program {
    of: Pipeline,
    /// The engine's words for it.
    words: Arc<[u8]>,
    /// As drawn as a rule, and the form that leaves out pixels of each four ([`super::engine::quad_pixels`]).
    whole: OnceLock<Arc<Made>>,
    quad: OnceLock<Arc<Made>>,
    /// The vertex (or quarters) form that draws in the place of a mesh pipeline ([`super::corners`]).
    forms: Option<Box<VertexForms>>,
    /// Shiraz: whether this run draws with it ([`Programs::vertex`]).
    way: OnceLock<bool>,
    vertex_whole: OnceLock<Arc<Made>>,
    vertex_quad: OnceLock<Arc<Made>>,
    writes: OnceLock<Arc<Made>>,
    /// The raw form of a dispatch behind the reflections ([`super::rr::raw`]).
    raw: Option<Arc<Made>>,
    pub(crate) samples: u32,
    pub(crate) sample_mask: u32,
    /// Which of the passes a player can leave out it is of ([`light::part_of`]).
    light: u8,
    /// What of ours follows it while rays find nothing.
    pub(crate) role: Option<super::recorder::estimate::Role>,
    /// Its dispatches are held to what a card may be given ([`super::runaway`]).
    pub(crate) bounded: bool,
    /// Shiraz: it draws things of the world ([`solid`]), and a draw stopped waiting for it ([`Programs::most`]).
    solid: bool,
    late: AtomicBool,
}

/// Shiraz: how long something of the world waits for its pipeline while somebody plays, all of them in a frame together: a quarter of a second, as with the
/// Default renderer (`SHIRAZ_LATE_PIPELINE_WAIT_MS`), and far less in the frames after one that took it (`shiraz_fixes::patience`). It is left out behind that until the driver is through with it. Before, each waited five seconds:
/// frames of 5.2, 7.9 and 11.7 s in 33 minutes of an RTX 2050, and up to 26.7 s with 29 waits one behind the other on a GTX 1660 Ti (4.1).
const SOON: Duration = Duration::from_millis(250);

/// Whether what such a pipeline draws is drawn again in the next frame: a shape of the world, with a mesh program, into pictures and behind a depth test.
/// Nothing else is ever left out for being late: a dispatch, a full picture, shadows, and what the engine draws once and keeps (tables of its lighting, a
/// character's tattoos and dirt). None of the twelve programs known for that has a depth test in the engine's list of its pipelines.
fn solid(of: &Pipeline) -> bool {
    of.mesh.is_some() && of.pixel.is_some() && of.graphics.as_ref().is_some_and(|g| g.depth.DepthEnable.as_bool() && g.depth_format.0 != 0 && g.targets.NumRenderTargets > 0)
}

/// What of [`SOON`] is left.
static WAITED: Mutex<shiraz_fixes::patience::Patience> = Mutex::new(shiraz_fixes::patience::Patience::new());

/// The words the engine described an object with.
pub(crate) type Describe = Box<dyn Fn(usize) -> Option<Arc<[u8]>> + Send + Sync>;

/// The pipeline of a dispatch's raw form ([`super::pack::Pack::with_raw`]).
fn raw_form(of: &Pipeline) -> Pipeline {
    Pipeline { compute: of.compute.map(super::pack::raw_of), ..of.clone() }
}

type Known = (Arc<[u8]>, Option<Arc<Program>>);

pub(crate) struct Programs {
    pub(crate) pipelines: Pipelines,
    /// Whether a compute program has a raw form.
    has_raw: Box<dyn Fn(u64) -> bool + Send + Sync>,
    describe: Describe,
    by_object: RwLock<Map<usize, Known>>,
    /// Draws wait this long for a pipeline that is not made yet; then they are left out.
    wait: Duration,
    /// The list of what is drawn with, for the next start.
    drawn: Option<Drawn>,
    /// Shiraz: what is drawn together when the engine first wants an effect.
    families: super::family::Families,
    pub(crate) counts: Counts,
    failed: Mutex<Vec<String>>,
}

#[derive(Default)]
pub(crate) struct Counts {
    objects: AtomicU64,
    /// Objects nobody described, or whose description says something new.
    unknown: AtomicU64,
    /// Draws and dispatches left out because their pipeline was not there yet, and because there never will be one.
    pub(crate) late: AtomicU64,
    pub(crate) without: AtomicU64,
    waited_us: AtomicU64,
    /// Made because a draw waited for one that earlier runs met beside them.
    beside: AtomicU64,
    /// Shiraz: compiled beside one of the same effect a draw waited for.
    effect: AtomicU64,
    /// Threads whose draw waits now.
    standing: AtomicU64,
    /// Shiraz: draws that went on with the whole form of their pipeline while the one for the quad mask came.
    whole: AtomicU64,
}

impl Program {
    /// Its programs' hashes: compute, vertex, pixel.
    pub(super) fn hashes(&self) -> [Option<u64>; 3] {
        [self.of.compute, self.of.vertex, self.of.pixel]
    }

    /// Whether this pipeline has a vertex (or quarters) form ([`super::corners`]).
    pub(crate) fn has_vertex_form(&self) -> bool {
        self.forms.is_some()
    }

    /// Its programs' hashes, for people.
    pub(crate) fn names(&self) -> String {
        let of = &self.of;
        let mut names: Vec<String> = Vec::new();
        for (stage, hash) in [("cs", of.compute), ("ms", of.mesh), ("vs", of.vertex), ("ps", of.pixel)] {
            names.extend(hash.map(|h| format!("{stage}={h:016x}")));
        }
        names.join(" ")
    }
}

/// `SHIRAZ_NATIVE_LATE_SHAPES=0`: solid things wait as long for their pipelines as all others.
fn late_shapes() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| shiraz_fixes::careful::new("SHIRAZ_NATIVE_LATE_SHAPES"))
}

/// The wait of a draw for its pipeline in Benchmark mode: none is too long.
pub(super) const WITHOUT_LIMIT: Duration = Duration::MAX;

impl Programs {
    pub(crate) fn new(pipelines: Pipelines, describe: Describe, wait: Duration) -> Programs {
        Programs { pipelines, has_raw: Box::new(|_| false), describe, by_object: RwLock::default(), wait, drawn: None, families: Default::default(), counts: Counts::default(), failed: Mutex::default() }
    }

    /// With the raw forms of `pack`.
    pub(crate) fn with_raw_of(self, pack: Arc<super::pack::Pack>) -> Programs {
        Programs { has_raw: Box::new(move |hash| pack.has_raw(hash, super::desc::Stage::Compute)), ..self }
    }

    /// Writes down from now on what is drawn with.
    pub(crate) fn noted_in(self, drawn: Option<Drawn>) -> Programs {
        Programs { drawn, ..self }
    }

    /// Makes what a draw of `of` will take ([`Self::vertex`]), behind what draws wait for.
    fn prepare_one(&self, of: &Pipeline, quad: bool) {
        match self.pipelines.vertex_forms_of(of).filter(|forms| self.vertex_is_sooner(of, forms, quad)) {
            Some(VertexForms { draws, writes }) => {
                drop(self.pipelines.drawing_for(&draws, quad, name_of(of, quad), true));
                writes.iter().for_each(|writes| drop(self.pipelines.prepare(writes, false)));
            }
            None => drop(self.pipelines.prepare(of, quad)),
        }
    }

    /// Whether a draw has it without the driver compiling anything, in one form or the other.
    fn is_kept_on_disk(&self, of: &Pipeline, quad: bool) -> bool {
        let ready = |p: &Pipeline, q: bool| self.pipelines.missing(p, q).is_ok_and(|(what, _)| what == super::pipelines::Missing::Nothing);
        ready(of, quad) || self.pipelines.vertex_forms_of(of).is_some_and(|f| ready(&f.draws, quad) && f.writes.as_ref().is_none_or(|w| ready(w, false)))
    }

    /// Makes what was drawn with in earlier runs, the first of `before` first, and leaves room for what is new. (Behind what a draw waits for.)
    pub(crate) fn ahead(&self, before: &[Wanted]) {
        before.iter().take(at_start(self.pipelines.most())).for_each(|(of, quad)| self.prepare_one(of, *quad));
    }

    /// Makes what runs usually draw with ([`super::usual`]), as far as the room of [`Self::ahead`] goes, behind the `before` of this PC's own runs.
    /// Those.
    /// (Shiraz: and what the Default renderer drew with on this PC, whose lists are in `folder`: [`super::used`].)
    pub(crate) fn usual(&self, lists: &[std::path::PathBuf], folder: &std::path::Path, before: &[Wanted]) -> Vec<Wanted> {
        let room = at_start(self.pipelines.most()).saturating_sub(before.len());
        let mut all = super::usual::wanted(lists, before);
        if room > all.len() {
            let listed: Vec<Pipeline> = lists.iter().flat_map(|list| created::pipelines(list).unwrap_or_default()).collect();
            let more = super::used::Used::read(folder).among(&listed, &[before, &all].concat());
            all.extend(more);
        }
        // (One that is not on disk would be compiled beside the game. That is for the step before play.)
        all.retain(|(of, quad)| self.is_kept_on_disk(of, *quad));
        all.truncate(room);
        all.iter().for_each(|(of, quad)| self.prepare_one(of, *quad));
        all
    }

    /// The engine has just created what no list knows ([`super::met`]): made now, not when a draw stands still for it.
    pub(crate) fn soon(&self, of: &Pipeline) {
        // (Not behind the thousands a start makes ahead: it is drawn with in the next frames, and takes up to half a second.)
        if self.pipelines.most() > KEPT && may_fade(of) {
            drop(self.pipelines.prepare_next(of, true));
        }
        drop(self.pipelines.prepare_next(of, false));
        let named = [("compute", of.compute), ("mesh", of.mesh), ("vertex", of.vertex), ("pixel", of.pixel)];
        let named: Vec<_> = named.iter().filter_map(|(stage, hash)| hash.map(|h| format!("{stage} {h:016x}"))).collect();
        tracing::info!("PC renderer: a pipeline no list has is made as soon as it was created: {}", named.join(" with "));
    }

    /// Has the driver compile what is in this PC's own list ([`super::met`]) and not kept yet: some pipelines more after each run. How many that were.
    /// (Shiraz: `rests` comes back when nobody plays. After 4.0 had given some 5,600 of them a new name this went on through 45 minutes of play on an
    /// i7-10750H, a thread of it and one of the driver's own, beside a card that its heat holds back: 12-30.)
    pub(crate) fn keep(&self, list: &Path, rests: &dyn Fn()) -> usize {
        let all = created::pipelines(list).unwrap_or_default();
        // (Shiraz: what is drawn as vertex programs now wants no pipeline of its mesh program, but where the driver refuses the other.)
        let kept = |of: &Pipeline| self.pipelines.keep(of, false);
        let each = |of: &&Pipeline| {
            rests();
            match self.pipelines.vertex_forms_of(of) {
                Some(VertexForms { draws, writes }) => match (kept(&draws), writes.as_ref().map_or(Ok(false), kept)) {
                    (Ok(a), Ok(b)) => a || b,
                    _ => kept(of) == Ok(true),
                },
                None => kept(of) == Ok(true),
            }
        };
        all.iter().filter(each).count()
    }

    /// A turn of the pipelines is over ([`Pipelines::turn`]). Now and then it is written down what was drawn with lately.
    ///
    /// # Safety
    /// As there.
    pub(crate) unsafe fn turn(&self, through: &dyn Fn(Instant) -> bool) {
        // SAFETY: the caller's.
        let now = unsafe { self.pipelines.turn(through) };
        if now.is_multiple_of(LATELY)
            && let Some(d) = &self.drawn
        {
            d.lately(&self.pipelines.wanted_since(now - LATELY));
        }
    }

    fn note(&self, of: &Pipeline, quad: bool, words: &[u8]) {
        if let Some(d) = &self.drawn {
            d.note(of, quad, words);
        }
    }

    /// What an API object of the engine's draws with. `None`: nobody knows it.
    pub(crate) fn of(&self, object: usize) -> Option<Arc<Program>> {
        let words = (self.describe)(object)?;
        if let Some((w, p)) = self.by_object.read().unwrap_or_else(|e| e.into_inner()).get(&object)
            && Arc::ptr_eq(w, &words)
        {
            return p.clone();
        }
        let program = match created::pipeline(&words) {
            Ok(of) => {
                let forms = self.pipelines.vertex_forms_of(&of).map(Box::new);
                let whole = OnceLock::new();
                if forms.is_none() {
                    let _ = whole.set(self.pipelines.get(&of, false));
                }
                self.note(&of, false, &words);
                // (Not noted: the list is of what the engine described.)
                let raw = of.compute.filter(|&hash| (self.has_raw)(hash)).map(|_| self.pipelines.get(&raw_form(&of), false));
                let (samples, sample_mask) = of.graphics.as_ref().map_or((1, 1), |g| (g.samples.Count.max(1), g.sample_mask));
                self.counts.objects.fetch_add(1, Relaxed);
                let light = light::part_of(&of);
                Some(Arc::new(Program {
                    light,
                    role: super::recorder::estimate::role_of(&of),
                    bounded: super::runaway::bounds(of.compute),
                    solid: solid(&of),
                    late: AtomicBool::new(false),
                    of,
                    words: words.clone(),
                    whole,
                    quad: OnceLock::new(),
                    forms,
                    way: OnceLock::new(),
                    vertex_whole: OnceLock::new(),
                    vertex_quad: OnceLock::new(),
                    writes: OnceLock::new(),
                    raw,
                    samples,
                    sample_mask,
                }))
            }
            Err(why) => {
                self.counts.unknown.fetch_add(1, Relaxed);
                self.say(&format!("a pipeline's description: {why}"));
                None
            }
        };
        self.by_object.write().unwrap_or_else(|e| e.into_inner()).insert(object, (words, program.clone()));
        program
    }

    /// The pipeline to draw with now. `None`: not yet, or never (counted), or the player wants none of it.
    pub(crate) fn ready<'a>(&self, p: &'a Program, quad: bool) -> Option<&'a Arc<Made>> {
        if light::left_out(p.light) {
            super::receipt::LIGHT_LEFT_OUT.one();
            if light::needs_rays(p.light) {
                super::receipt::RAY_PASSES_LEFT_OUT.one();
            }
            return None;
        }
        // (Shiraz: its vertex form is being compiled and nobody waits for that any more. The mesh program's own would only be compiled beside it.)
        if self.is_late(p) && p.way.get() == Some(&true) && !self.has_mesh(p, quad) {
            let failed = [&p.vertex_whole, &p.vertex_quad, &p.writes].into_iter().filter_map(OnceLock::get).any(|m| m.failed().is_some());
            if !failed {
                self.counts.late.fetch_add(1, Relaxed);
                return None;
            }
        }
        // (Until it is made, and if it never is, the usual one goes on.)
        if let Some(raw) = p.raw.as_ref().filter(|_| super::rr::raw()) {
            if self.pipelines.want(raw) {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| tracing::info!("Ray Reconstruction: the programs behind the reflections run in their raw forms"));
                return Some(raw);
            }
            if raw.failed().is_none() {
                // (Its state may have gone while nobody wanted it.)
                let _ = self.pipelines.get(&raw_form(&p.of), false);
            }
        }
        // (Shiraz: what fades in or out is drawn with the form for the quad mask, which leaves pixels out. The whole one draws all of the same thing. So where
        // that is there nobody waits for the other: for a moment the thing stands there whole instead of fading, and the game goes on.)
        let whole = || quad && self.wait != WITHOUT_LIMIT && p.whole.get().is_some_and(|m| self.pipelines.want(m));
        let with_mask = || {
            self.note(&p.of, true, &p.words);
            if whole() || self.whole_is_sooner(p, quad) { self.pipelines.prepare_next(&p.of, true) } else { self.pipelines.get(&p.of, true) }
        };
        let made = if quad { p.quad.get_or_init(with_mask) } else { p.whole.get_or_init(|| self.pipelines.get(&p.of, false)) };
        if self.pipelines.want(made) {
            if p.late.load(Relaxed) {
                p.late.store(false, Relaxed);
            }
            return Some(made);
        }
        if let Some(why) = made.failed() {
            self.counts.without.fetch_add(1, Relaxed);
            self.say(why);
            return None;
        }
        if whole() {
            // (Its state may have gone because nobody wanted it for long.)
            let _ = self.pipelines.prepare_next(&p.of, true);
            self.counts.whole.fetch_add(1, Relaxed);
            return p.whole.get();
        }
        // (Nor where it only has to come from disk, and the other one from the driver: up to two seconds on an i7-10750H, 12-30.)
        if self.whole_is_sooner(p, quad) {
            let _ = self.pipelines.prepare_next(&p.of, true);
            let whole = self.ready(p, false)?;
            self.counts.whole.fetch_add(1, Relaxed);
            return Some(whole);
        }
        // (It may only have been asked for ahead of its time, or its state went because nobody wanted it for long: now it is wanted.)
        let _ = self.pipelines.get(&p.of, quad);
        if let Some(of) = made.stuck().filter(|_| self.wait != WITHOUT_LIMIT) {
            self.counts.late.fetch_add(1, Relaxed);
            self.say(&format!("{of}: the driver has been compiling it for more than half a minute; what it draws is left out until it is there"));
            return None;
        }
        let began = Instant::now();
        self.counts.standing.fetch_add(1, Relaxed);
        self.beside(&p.of, quad);
        self.rest_of_the_effect(&p.of, quad);
        let there = if self.wait == WITHOUT_LIMIT { self.stand_until_made(p, quad, made) } else { self.stand(p, [Some(made), None]) };
        self.counts.standing.fetch_sub(1, Relaxed);
        self.counts.waited_us.fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        slow::spent(On::Programs, began.elapsed());
        if !there {
            // (Whoever asks only once would else never hear why.)
            made.failed().inspect(|why| self.say(why));
            self.counts.late.fetch_add(1, Relaxed);
        }
        there.then_some(made)
    }

    /// Shiraz: the form for the quad mask would have to be compiled while a draw waits, and the whole one is on disk.
    fn whole_is_sooner(&self, p: &Program, quad: bool) -> bool {
        quad && self.wait != WITHOUT_LIMIT && p.whole.get().is_none_or(|m| m.failed().is_none()) && !self.pipelines.at_hand(&p.of, true) && self.pipelines.at_hand(&p.of, false)
    }

    /// Shiraz: waits for `made`. What takes longer than usual stands at the lock of Windows' file, which the driver's own threads hold while they put
    /// something in there; those run only where nobody else wants the processor, and in play somebody always does. So for that time they go first.
    fn stand(&self, p: &Program, these: [Option<&Made>; 2]) -> bool {
        const USUAL: Duration = Duration::from_millis(6);
        let (most, soon) = self.most(p);
        let one = |made: &Made, most: Duration| {
            made.wait(USUAL.min(most)).is_some() || made.failed().is_none() && most > USUAL && {
                let _first = super::driver::first();
                made.wait(most - USUAL).is_some()
            }
        };
        let began = Instant::now();
        let there = !most.is_zero() && these.into_iter().flatten().all(|made| one(made, if soon { most.saturating_sub(began.elapsed()) } else { most }));
        if soon {
            WAITED.lock().unwrap_or_else(|e| e.into_inner()).spent(super::frames::now(), Instant::now(), began.elapsed(), SOON);
            if !there && !p.late.swap(true, Relaxed) {
                static SAID: AtomicU64 = AtomicU64::new(0);
                let n = SAID.fetch_add(1, Relaxed) + 1;
                if n.is_power_of_two() {
                    tracing::info!(n, of = p.names(), "PC renderer: something of the world is left out until its pipeline is compiled, and the game goes on (SHIRAZ_NATIVE_LATE_SHAPES=0: it waits)");
                }
            }
        }
        there
    }

    /// How long a draw with `p` waits now at the most, and whether that is what is left of [`SOON`].
    fn most(&self, p: &Program) -> (Duration, bool) {
        if !p.solid || self.wait == WITHOUT_LIMIT || self.wait <= SOON || !super::frames::somebody_plays() || !late_shapes() {
            return (self.wait, false);
        }
        let left = WAITED.lock().unwrap_or_else(|e| e.into_inner()).left(super::frames::now(), Instant::now(), SOON);
        (if p.late.load(Relaxed) { Duration::ZERO } else { left }, true)
    }

    fn is_late(&self, p: &Program) -> bool {
        p.late.load(Relaxed) && self.most(p) == (Duration::ZERO, true)
    }

    /// Benchmark mode (gate G1a): the draw stands until its pipeline is made or the driver refuses it, however long that takes, and the log says so
    /// now and then. Whether it was made.
    fn stand_until_made(&self, p: &Program, quad: bool, made: &Made) -> bool {
        const SAY_EVERY: Duration = Duration::from_secs(30);
        let began = Instant::now();
        let mut say = SAY_EVERY;
        loop {
            if made.wait(SAY_EVERY).is_some() {
                return true;
            }
            if made.failed().is_some() {
                return false;
            }
            if began.elapsed() >= say {
                say += SAY_EVERY;
                tracing::warn!(s = began.elapsed().as_secs(), of = p.names(), "Shiraz benchmark: G1a: a draw is still waiting for its pipeline; it waits as long as the driver takes");
            }
            // (Its state may have gone between, because nobody had wanted it for long: it is asked for again.)
            std::thread::sleep(Duration::from_millis(1));
            let _ = self.pipelines.get(&p.of, quad);
        }
    }

    /// A draw waits for a pipeline: has those made that earlier runs met beside it. Only what is kept on disk: whoever has no more than the one to
    /// compile gets the processor for that.
    fn beside(&self, of: &Pipeline, quad: bool) {
        let kept = |of: &Pipeline, quad: bool| self.pipelines.missing(of, quad).is_ok_and(|(what, _)| what == super::pipelines::Missing::Nothing);
        let Some(drawn) = self.drawn.as_ref().filter(|_| !self.wait.is_zero()) else { return };
        let mut others = drawn.beside(of, quad, self.pipelines.turn_now(), super::pipelines::STAYS).peekable();
        if others.peek().is_some() && kept(of, quad) {
            others.filter(|(of, quad)| kept(of, *quad)).for_each(|(of, quad)| {
                self.counts.beside.fetch_add(1, Relaxed);
                drop(self.pipelines.prepare(of, *quad));
            });
        }
    }

    /// Shiraz: reads what [`Self::rest_of_the_effect`] looks in, on the thread of a start.
    pub(crate) fn reads_families(&self, lists: &[std::path::PathBuf]) {
        self.families.read(lists);
    }

    /// Shiraz: a second draw in a short time waits for the compiler with the same vertex program: the others of that effect are compiled beside it
    /// ([`super::family`]), not each when its own draw has come to stand.
    fn rest_of_the_effect(&self, of: &Pipeline, quad: bool) {
        if of.vertex.is_none() || self.wait.is_zero() || self.pipelines.at_hand(of, quad) {
            return;
        }
        let others = self.families.waits(of);
        let n = others.iter().filter(|other| !self.pipelines.at_hand(other, false)).map(|other| self.pipelines.prepare_beside(other, false)).count();
        if n > 0 {
            self.counts.effect.fetch_add(n as u64, Relaxed);
            tracing::info!("PC renderer: two draws of an effect waited for the driver: the {n} others that aren't on disk are compiled beside them (SHIRAZ_NATIVE_FAMILIES=0: one after the other)");
        }
    }

    /// What to draw with now in the place of the mesh program's pipeline ([`super::corners`]). `None`: the mesh program's own.
    ///
    /// (Shiraz: which of the two it is in this run is settled once, by what is on disk. A draw takes the vertex program where nobody has to compile it. Where
    /// only the mesh program is there it stays with that, and the other is made while nobody plays: [`Self::keep`], or before the next start. With
    /// neither the vertex program is compiled, which is the shorter of the two.)
    pub(crate) fn vertex<'a>(&self, p: &'a Program, quad: bool) -> Option<(&'a Made, Form<'a>)> {
        let forms = &**p.forms.as_ref()?;
        let VertexForms { draws, writes: numbers } = forms;
        if light::left_out(p.light) || !*p.way.get_or_init(|| self.vertex_is_sooner(&p.of, forms, false)) {
            return None;
        }
        let made = |quad: bool, now: bool| {
            let slot = if quad { &p.vertex_quad } else { &p.vertex_whole };
            &**slot.get_or_init(|| {
                if quad {
                    self.note(&p.of, true, &p.words);
                }
                self.pipelines.drawing_for(draws, quad, name_of(&p.of, quad), !now)
            })
        };
        let writes = numbers.as_ref().map(|of| &**p.writes.get_or_init(|| self.pipelines.get(of, false)));
        let form = writes.map_or(Form::Quarters, Form::Vertices);
        let there = |m: Option<&Made>| m.is_none_or(|m| self.pipelines.want(m));
        let numbered = there(writes);
        // (As with mesh programs: where the form without the quad mask is there, nobody waits for the one with it.)
        let whole = || quad && numbered && self.wait != WITHOUT_LIMIT && p.vertex_whole.get().is_some_and(|m| there(Some(m)));
        let one = made(quad, !whole());
        if numbered && there(Some(one)) {
            return Some((one, form));
        }
        if one.failed().is_some() || writes.is_some_and(|m| m.failed().is_some()) {
            return None;
        }
        let again = |now: bool| {
            drop(self.pipelines.drawing_for(draws, quad, name_of(&p.of, quad), !now));
            numbers.iter().for_each(|of| drop(self.pipelines.get(of, false)));
        };
        if whole() {
            again(false);
            self.counts.whole.fetch_add(1, Relaxed);
            return p.vertex_whole.get().map(|m| (&**m, form));
        }
        // (Its state may have gone because nobody wanted it for long.)
        again(true);
        let mesh = if quad { p.quad.get() } else { p.whole.get() };
        if mesh.is_some_and(|m| self.pipelines.want(m)) {
            return None;
        }
        let began = Instant::now();
        self.counts.standing.fetch_add(1, Relaxed);
        let there = self.stand(p, [Some(one), writes]);
        self.counts.standing.fetch_sub(1, Relaxed);
        self.counts.waited_us.fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        slow::spent(On::Programs, began.elapsed());
        there.then_some((one, form))
    }

    /// Shiraz: whether the mesh program's own pipeline is there for a draw that would take the vertex form.
    #[inline]
    pub(crate) fn has_mesh(&self, p: &Program, quad: bool) -> bool {
        let there = |made: &OnceLock<Arc<Made>>| made.get().is_some_and(|m| self.pipelines.want(m));
        there(&p.whole) && (!quad || there(&p.quad))
    }

    /// Shiraz: gets the mesh programs' own pipelines of what is drawn with vertex forms now, from disk and beside the game, so that the two can be compared
    /// ([`shiraz_fixes::shapes`]). Nothing is compiled for that. Whether nearly all of them came.
    pub(crate) fn fetches_meshes(&self) -> bool {
        const LONGEST: Duration = Duration::from_secs(60);
        let drawn: Vec<Arc<Program>> = self.by_object.read().unwrap_or_else(|e| e.into_inner()).values().filter_map(|(_, p)| p.clone()).collect();
        let since = self.pipelines.turn_now().saturating_sub(LATELY);
        let (mut wanted, mut coming) = (0, Vec::new());
        for p in &drawn {
            for (quad, form, own) in [(false, &p.vertex_whole, &p.whole), (true, &p.vertex_quad, &p.quad)] {
                if !form.get().is_some_and(|m| m.was_wanted(since)) {
                    continue;
                }
                wanted += 1;
                if self.pipelines.at_hand(&p.of, quad) {
                    coming.push(own.get_or_init(|| self.pipelines.prepare(&p.of, quad)).clone());
                }
            }
        }
        let began = Instant::now();
        while began.elapsed() < LONGEST && coming.iter().any(|m| !self.pipelines.want(m) && m.failed().is_none()) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let there = coming.iter().filter(|m| self.pipelines.want(m)).count();
        tracing::info!("shapes: of {wanted} pipelines drawn with lately, {there} are there with their mesh programs too");
        there >= 100 && there * 10 >= wanted * 8
    }

    /// Shiraz: whether a draw has the vertex form of `of` sooner than the pipeline itself, or as soon.
    fn vertex_is_sooner(&self, of: &Pipeline, forms: &VertexForms, quad: bool) -> bool {
        self.forms_at_hand(forms, quad) || !self.pipelines.at_hand(of, quad)
    }

    fn forms_at_hand(&self, forms: &VertexForms, quad: bool) -> bool {
        self.pipelines.at_hand(&forms.draws, quad) && forms.writes.as_ref().is_none_or(|w| self.pipelines.at_hand(w, false))
    }

    fn say(&self, why: &str) {
        let mut f = self.failed.lock().unwrap_or_else(|e| e.into_inner());
        if f.len() < 40 && !f.iter().any(|w| w == why) {
            tracing::warn!(why, "PC renderer: a pipeline that will not draw");
            f.push(why.to_owned());
        }
    }

    pub(crate) fn waiting(&self) -> u64 {
        self.pipelines.stats().waiting
    }

    /// How draws wait, for the player ([`crate::panels::building`]).
    pub(super) fn waits(&self) -> crate::panels::building::Counts {
        let s = self.pipelines.stats();
        let [standing, waited] = [&self.counts.standing, &self.counts.waited_us].map(|n| n.load(Relaxed));
        crate::panels::building::Counts { standing, waited, compiled: s.made.saturating_sub(s.from_disk), loaded: s.from_disk }
    }

    /// How long a draw waits for its pipeline before it is left out.
    pub(super) fn wait(&self) -> Duration {
        self.wait
    }

    /// Draws left out until their pipeline was there, and pipelines made.
    pub(super) fn late(&self) -> u64 {
        self.counts.late.load(Relaxed)
    }

    pub(super) fn made(&self) -> u64 {
        self.pipelines.stats().made
    }

    pub(crate) fn line(&self) -> String {
        let (c, s) = (&self.counts, self.pipelines.stats());
        let n = |v: &AtomicU64| v.load(Relaxed);
        format!(
            "pipelines: {} objects of the engine's ({} not understood), {} made in {:.0} ms of threads (longest {:.0} ms), {} of them from disk in {:.0} ms, {} gone again ({} \
             may stay), {} waiting, {} failed; \
             {} draws left out until theirs is there, {} for good; waited {} ms, {} of them were being made ahead; {} root signatures; {}; {} drawn with so far, in all runs; {} asked for beside one a draw waited for, {} more of its effect; {} draws of what fades were whole until that form was there; {}; {}",
            n(&c.objects),
            n(&c.unknown),
            s.made,
            s.milliseconds,
            s.longest_milliseconds,
            s.from_disk,
            s.from_disk_milliseconds,
            s.gone,
            self.pipelines.most(),
            s.waiting,
            s.failed,
            n(&c.late),
            n(&c.without),
            n(&c.waited_us) / 1000,
            s.raised,
            s.signatures,
            self.pipelines.kept(),
            self.drawn.as_ref().map_or(0, Drawn::len),
            n(&c.beside),
            n(&c.effect),
            n(&c.whole),
            shiraz_fixes::mesh_room::line(),
            super::driver::line()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_solid_things_of_the_world_may_be_late() {
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_UNKNOWN};
        let of = |targets: u32, depth: bool| {
            let mut g = super::super::desc::Graphics {
                blend: Default::default(),
                sample_mask: 1,
                rasterizer: Default::default(),
                depth: Default::default(),
                inputs: Vec::new(),
                strip_cut: Default::default(),
                topology: 4,
                targets: Default::default(),
                depth_format: if depth { DXGI_FORMAT_D32_FLOAT } else { DXGI_FORMAT_UNKNOWN },
                samples: Default::default(),
            };
            g.depth.DepthEnable = depth.into();
            g.targets.NumRenderTargets = targets;
            Pipeline { compute: None, mesh: Some(1), vertex: None, pixel: Some(2), graphics: Some(g) }
        };
        assert!(solid(&of(6, true)) && solid(&of(1, true)));
        // Shadows, a full picture, and what is drawn into a texture that is kept.
        assert!([of(0, true), of(6, false), of(5, false)].iter().all(|p| !solid(p)));
        assert!(!solid(&Pipeline { mesh: None, vertex: Some(1), ..of(6, true) }));
        assert!(!solid(&Pipeline { pixel: None, ..of(6, true) }));
        assert!(!solid(&Pipeline { compute: Some(1), mesh: None, vertex: None, pixel: None, graphics: None }));
    }
}
