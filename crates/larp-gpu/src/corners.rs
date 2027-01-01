//! Shiraz: the game's mesh programs drawn as the vertex programs they once were, for the Default renderer (`SHIRAZ_SHAPES`; Native has its own,
//! `native/crates/darner-pc/src/render/corners.rs`, which this follows).
//!
//! The title draws the world with mesh programs: groups of up to 128 corners, `{groups, 1, 1}` of them as the card itself counted. A card of a PC keeps
//! room for all a group may put out until the last of its triangles is drawn. Its studio wrote these programs as vertex programs, and a tool wrapped them.
//! Out of the wrapping they go through the part of the card that was made for corners. SlopFactory found it and measured it, Visix took the programs apart
//! with no other tool (both GPL-3.0-or-later): the split (`larp_shader::emit::mesh_as_vertices`), the ring of numbers and the program for the arguments are
//! theirs. How it is fitted to this renderer is Shiraz's own:
//!
//! - Both forms have the same root parameters for their first stage. So a draw binds its vertex program as any other, and the program that writes the
//!   numbers of its corners gets the very values the list was just given ([`Draw`]): nothing is looked up twice.
//! - Those programs run in a list in front of the one with the draws ([`record`]), which is a part of that host list: the same submission sends it,
//!   behind the uploads the list needs and in front of the list. What it reads must not have been written by the list itself, so a title list goes on in a
//!   new host list in front of such a draw if it wrote a buffer since it began (`crate::list`).
//! - A pipeline is made for every mesh pipeline an earlier run drew with, at the start with the others, and none while the game is played. The mesh
//!   pipelines are there anyway: a draw this cannot do is drawn as ever ([`Kept`]), and the card is asked which is faster ([`shiraz_fixes::shapes`]).
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::HostList;
use crate::pipeline::host::Corners as Program;

/// Slots for arguments; a slot's bytes.
const SLOTS: u64 = 65536;
pub(crate) const SLOT: u64 = 32;
/// A list takes its slots in stretches of so many.
const STRETCH: u32 = 64;
/// Where the ring's counter and the ring begin.
const COUNTER: u64 = SLOTS * SLOT;
const NUMBERS: u64 = COUNTER + (64 << 10);
/// Words of the ring (64 MiB).
const ROOM: u32 = 1 << 24;
const TRIANGLES: u32 = 128;
/// Half of the ring: twice as many still fit in there.
const MOST_GROUPS: u32 = ROOM / 2 / (3 * TRIANGLES);
/// The most draws of a list in front.
const DRAWS: usize = 4096;
/// Readings of the counter that are under way, and how many frames after its list a reading is looked at; the frames whose first reading is known.
const READINGS: usize = 4096;
const LATE: u64 = 4;
const FRAMES: usize = 8;
/// Lists in front are never cut to fewer draws than this, and get twice as many again after so many frames without a large one.
const LEAST: u32 = 64;
const CALM: u32 = 600;
/// A title list goes on in a new host list for this so many times. (Each is a wait for what was drawn in the one before.)
pub(crate) const DIVIDES: u32 = 24;
/// So many pipelines are enough to compare the two ways.
const ENOUGH: u64 = 48;
/// Draws of a frame with the world in it.
const WORLD: u64 = 800;

/// The arguments of many draws (`corners/arguments.hlsl`).
const ARGUMENTS: &[u8] = include_bytes!("corners/arguments.dxil");

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a frame of so many draws is one of play.
pub(crate) fn plays(draws: u64) -> bool {
    draws >= WORLD && !shiraz_fixes::settings_pages::paused() && !crate::pipeline::startup_active()
}

/// Whether this run draws that way.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    if let Some(&on) = ON.get() {
        return on;
    }
    let Some(host) = crate::host::made_host() else { return false };
    *ON.get_or_init(|| {
        let on = host.mesh_shaders() && shiraz_fixes::shapes::on(larp_shader::emit::host_nvidia());
        if on {
            shiraz_fixes::shapes::measures(crate::bench::on());
        }
        on
    })
}

/// Pipelines with vertex programs that were made, and mesh pipelines that have none.
static PIPELINES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

pub(crate) fn pipeline_made(made: bool) {
    PIPELINES[usize::from(!made)].fetch_add(1, Relaxed);
}

/// Why a draw of a mesh pipeline that has one with a vertex program kept the mesh program.
#[derive(Clone, Copy)]
pub(crate) enum Kept {
    /// Its list wrote buffers and went on in new lists often enough.
    Wrote,
    /// A mask of the title's for some of each four pixels.
    Masked,
    /// The program for its corners reads what its own list copied for it, or something the list was not given.
    Copied,
    /// A draw alone wanted more than the ring of numbers.
    Ring,
}
const KEPT: [&str; 4] = ["in a list that writes", "for some of the pixels", "with what its list copies", "ring too small"];

#[derive(Default)]
struct Counts {
    drawn: AtomicU64,
    fronts: AtomicU64,
    divided: AtomicU64,
    kept: [AtomicU64; KEPT.len()],
    /// By the card's counter: numbers made, frames they were made in, the most of one list, and how often lists were cut to fewer draws.
    numbers: AtomicU64,
    frames: AtomicU64,
    most_of_list: AtomicU64,
    cut: AtomicU64,
}

/// What the readings said so far.
#[derive(Default)]
struct Seen {
    /// The counter behind the last list looked at.
    value: Option<u32>,
    /// The frame it is of, if all its readings were there.
    frame: Option<u64>,
    /// Frames since a list took too much of the ring.
    calm: u32,
}

/// A draw whose numbers are still to be made.
struct Draw {
    /// The title's arguments: the card's address of the buffer, and where in it.
    base: u64,
    at: u32,
    slot: u32,
    program: &'static Program,
    /// Its heaps, among the front's; its values: from where to where.
    heaps: u32,
    values: (u32, u32),
}

/// What stands in front of the list that is being recorded.
#[derive(Default)]
pub(crate) struct Front {
    draws: Vec<Draw>,
    /// The values of the draws' root parameters: for each one that is read a word with the parameter, what it is and how many words follow, then those.
    values: Vec<u32>,
    /// The sets of heaps the draws were made with, by the title's two.
    heaps: Vec<([usize; 2], [Option<ID3D12DescriptorHeap>; 2])>,
    /// Memory the card reads for each stretch: where each of its draws' arguments are, and its slot.
    pairs: Vec<(u64, usize)>,
    /// The next slot of the stretch, and how many it has left.
    slot: u32,
    left: u32,
    /// The first stretch this list took.
    first: Option<u64>,
}
// SAFETY: free-threaded objects of D3D12's.
unsafe impl Send for Front {}

impl Front {
    pub(crate) fn clear(&mut self) {
        self.draws.clear();
        self.values.clear();
        self.heaps.clear();
        self.pairs.clear();
        self.left = 0;
        self.first = None;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.draws.is_empty()
    }
}

/// What a root parameter has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub(crate) enum Is {
    Srv,
    Cbv,
    Table,
    Constants,
}
const IS: [Is; 4] = [Is::Srv, Is::Cbv, Is::Table, Is::Constants];

/// The values of one draw, put down as they are asked for.
pub(crate) struct Values<'a>(&'a mut Vec<u32>);

impl Values<'_> {
    pub(crate) fn put(&mut self, param: u32, is: Is, words: &[u32]) {
        self.0.push(param | (is as u32) << 8 | (words.len() as u32) << 16);
        self.0.extend_from_slice(words);
    }
}

pub(crate) struct Corners {
    /// A few draws alone wanted more than the ring: no more of them.
    off: AtomicBool,
    /// The most draws of a list in front, for now.
    limit: AtomicU32,
    arguments: ID3D12PipelineState,
    arguments_root: ID3D12RootSignature,
    /// A signature of one dispatch.
    dispatch: ID3D12CommandSignature,
    /// ... and of one indexed draw.
    pub(crate) one: ID3D12CommandSignature,
    pub(crate) pool: ID3D12Resource,
    va: u64,
    /// Stretches of slots given out.
    stretches: AtomicU64,
    /// Readings of the counter, for the processor: where they are mapped, the draws of the list each stands behind, the readings so far, the frames so
    /// far, and how many readings there were when each of the last frames began.
    readings: ID3D12Resource,
    mapped: usize,
    asked: Box<[AtomicU32]>,
    next: AtomicU64,
    frame: AtomicU64,
    begins: [AtomicU64; FRAMES],
    seen: Mutex<Seen>,
    counts: Counts,
}
// SAFETY: free-threaded objects of D3D12's, and a mapped buffer that is read whole words at a time.
unsafe impl Send for Corners {}
// SAFETY: as above.
unsafe impl Sync for Corners {}

/// The most draws lists in front may have now that one of `draws` took `words` numbers. None: it had few, and still took more than there is.
fn cut(most: u32, draws: u32, words: u32) -> Option<u32> {
    if words <= ROOM / 2 {
        return Some(most);
    }
    if draws <= LEAST {
        return (words <= ROOM).then_some(LEAST);
    }
    // (To a quarter of the ring, were all its draws alike.)
    Some(((u64::from(draws) * u64::from(ROOM / 4) / u64::from(words)) as u32).clamp(LEAST, most))
}

static CORNERS: OnceLock<Option<Corners>> = OnceLock::new();

/// What all lists share: made when the first draw wants it.
pub(crate) fn get() -> Option<&'static Corners> {
    if !on() {
        return None;
    }
    CORNERS
        .get_or_init(|| {
            let made = crate::host::host().and_then(Corners::new);
            if made.is_none() {
                tracing::warn!("shapes: no memory or no program for the numbers of corners; drawn with the game's mesh programs");
            }
            made
        })
        .as_ref()
        .filter(|corners| !corners.off.load(Relaxed))
}

impl Corners {
    fn new(host: &crate::host::Host) -> Option<Corners> {
        let device = &host.device;
        let arguments_root = signature_of_arguments(device)?;
        let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(arguments_root.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: ARGUMENTS.as_ptr().cast(), BytecodeLength: ARGUMENTS.len() },
            ..Default::default()
        };
        // SAFETY: the code and the signature live for the call; the signature's count is given back behind it.
        let arguments = unsafe {
            let made = device.CreateComputePipelineState(&desc);
            std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
            made.map_err(|e| tracing::warn!(%e, "shapes: the program for the draws' arguments")).ok()?
        };
        let pool = host.uav_buffer(crate::hostmem::Pool::Bind, NUMBERS + 4 * u64::from(ROOM))?;
        let readings = host.read_back_buffer(crate::hostmem::Pool::Bind, 4 * READINGS as u64)?;
        let mut mapped = std::ptr::null_mut();
        // SAFETY: a buffer the processor reads, mapped for as long as it lives.
        unsafe { readings.Map(0, None, Some(&mut mapped)) }.ok()?;
        // SAFETY: a live buffer.
        let va = unsafe { pool.GetGPUVirtualAddress() };
        Some(Corners {
            off: AtomicBool::new(false),
            limit: AtomicU32::new(DRAWS as u32),
            arguments,
            arguments_root,
            dispatch: crate::draw::host_signature_cloned(2, 12)?,
            one: crate::draw::host_signature_cloned(1, 20)?,
            pool,
            va,
            stretches: AtomicU64::new(0),
            readings,
            mapped: mapped as usize,
            asked: (0..READINGS).map(|_| AtomicU32::new(0)).collect(),
            next: AtomicU64::new(0),
            frame: AtomicU64::new(0),
            begins: Default::default(),
            seen: Default::default(),
            counts: Counts::default(),
        })
    }

    pub(crate) fn kept(&self, why: Kept) {
        self.counts.kept[why as usize].fetch_add(1, Relaxed);
    }

    /// Draws so far, and lists that ran in front of another.
    #[cfg(test)]
    pub(crate) fn drawn(&self) -> [u64; 2] {
        [&self.counts.drawn, &self.counts.fronts].map(|v| v.load(Relaxed))
    }

    pub(crate) fn divided(&self) {
        self.counts.divided.fetch_add(1, Relaxed);
    }

    /// Sees to it that `front` has room for one draw more: a slot, from a stretch it may have. False: its list has to end first.
    pub(crate) fn reserve(&self, list: &HostList, front: &mut Front) -> bool {
        if front.draws.len() >= self.limit.load(Relaxed) as usize {
            return false;
        }
        if front.left == 0 {
            let stretch = self.stretches.fetch_add(1, Relaxed);
            // (Other threads take stretches meanwhile: after all there are, the list's first one is dealt out again.)
            if stretch - *front.first.get_or_insert(stretch) >= SLOTS / u64::from(STRETCH) {
                return false;
            }
            // (Now, not when it is recorded: by then there is no way back.)
            let Some((gpu, to)) = list.scratch(u64::from(8 * STRETCH)) else { return false };
            front.pairs.push((gpu, to as usize));
            front.slot = ((stretch % (SLOTS / u64::from(STRETCH))) * u64::from(STRETCH)) as u32;
            front.left = STRETCH;
        }
        true
    }

    /// The index buffer of every such draw: the whole ring.
    pub(crate) fn numbers(&self) -> D3D12_INDEX_BUFFER_VIEW {
        D3D12_INDEX_BUFFER_VIEW {
            BufferLocation: self.va + NUMBERS,
            SizeInBytes: 4 * ROOM,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_UINT,
        }
    }

    /// Takes a draw with the arguments at `base` + `at`: where in the pool what it is drawn with will be. `heaps`: the list's; `values` puts down what
    /// `program` reads, or says that it cannot (then nothing is taken). [`Self::reserve`] said yes since the last draw.
    pub(crate) fn take(
        &self,
        front: &mut Front,
        (base, at): (u64, u32),
        program: &'static Program,
        (key, heaps): ([usize; 2], impl FnOnce() -> [Option<ID3D12DescriptorHeap>; 2]),
        values: impl FnOnce(&mut Values<'_>) -> bool,
    ) -> Option<u64> {
        debug_assert!(front.left != 0);
        let from = front.values.len();
        if !values(&mut Values(&mut front.values)) {
            front.values.truncate(from);
            return None;
        }
        if front.heaps.last().is_none_or(|(its, _)| *its != key) {
            front.heaps.push((key, heaps()));
        }
        let slot = front.slot;
        (front.slot, front.left) = (slot + 1, front.left - 1);
        let values = (from as u32, front.values.len() as u32);
        front.draws.push(Draw { base, at, slot, program, heaps: front.heaps.len() as u32 - 1, values });
        Some(u64::from(slot) * SLOT)
    }

    /// Records what stands in front of a list: arguments and numbers of all its draws.
    ///
    /// # Safety
    /// An open list of ours; what `front` names lives until it has run.
    unsafe fn record(&self, list: &ID3D12GraphicsCommandList7, front: &mut Front) {
        // Each dispatch writes its own part of the ring, so they can go in any order: the same program in a row.
        front.draws.sort_unstable_by_key(|d| (std::ptr::from_ref(d.program) as usize, d.heaps, d.slot));
        // SAFETY: the caller's.
        unsafe {
            self.record_arguments(list, front);
            let (mut program, mut root, mut heaps, mut had): (_, _, _, &[u32]) = (std::ptr::null(), 0, u32::MAX, &[]);
            for d in &front.draws {
                if heaps != d.heaps {
                    heaps = d.heaps;
                    let set = &front.heaps[heaps as usize].1;
                    let count = set.iter().take_while(|h| h.is_some()).count();
                    list.SetDescriptorHeaps(&set[..count]);
                    (program, root) = (std::ptr::null(), 0);
                }
                if program != std::ptr::from_ref(d.program) {
                    program = d.program;
                    list.SetPipelineState(&d.program.pso);
                    let its = windows::core::Interface::as_raw(&d.program.root) as usize;
                    if root != its {
                        root = its;
                        list.SetComputeRootSignature(&d.program.root);
                    }
                    // (Of another program, though maybe with the same signature: all of it again.)
                    list.SetComputeRootShaderResourceView(d.program.own + 1, self.va);
                    list.SetComputeRootUnorderedAccessView(d.program.own + 2, self.va + NUMBERS);
                    had = &[];
                }
                let values = &front.values[d.values.0 as usize..d.values.1 as usize];
                set_values(list, values, had);
                had = values;
                list.SetComputeRoot32BitConstants(d.program.own, 1, std::ptr::from_ref(&d.slot).cast(), 0);
                list.ExecuteIndirect(&self.dispatch, 1, &self.pool, u64::from(d.slot) * SLOT + 20, None, 0);
            }
            let sync = D3D12_BARRIER_SYNC_INDEX_INPUT.0 | D3D12_BARRIER_SYNC_EXECUTE_INDIRECT.0;
            let access = D3D12_BARRIER_ACCESS_INDEX_BUFFER.0 | D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT.0;
            global(
                list,
                (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS),
                (D3D12_BARRIER_SYNC(sync), D3D12_BARRIER_ACCESS(access)),
            );
        }
        self.counts.drawn.fetch_add(front.draws.len() as u64, Relaxed);
        self.counts.fronts.fetch_add(1, Relaxed);
    }

    /// The first half of [`Self::record`]: the barriers around one dispatch for each buffer of the title's arguments.
    ///
    /// # Safety
    /// As there.
    unsafe fn record_arguments(&self, list: &ID3D12GraphicsCommandList7, front: &Front) {
        let mut places: Vec<(u64, u32, u32)> = front.draws.iter().map(|d| (d.base, d.at, d.slot)).collect();
        places.sort_unstable();
        for (stretch, &(_, to)) in places.chunks(STRETCH as usize).zip(&front.pairs) {
            for (i, &(_, at, slot)) in stretch.iter().enumerate() {
                // SAFETY: a stretch's room.
                unsafe { (to as *mut [u32; 2]).add(i).write_unaligned([at, slot]) };
            }
        }
        // Every list in front takes the counter along.
        let n = self.next.fetch_add(1, Relaxed) as usize % READINGS;
        self.asked[n].store(places.len() as u32, Relaxed);
        // SAFETY: the caller's; live objects of ours, and addresses with memory behind them.
        unsafe {
            // What wrote the title's arguments and what the programs read (dispatches and copies of earlier lists), and what the draws in front of this
            // read of the ring and the slots. Pixels, targets and depth of those may still be under way.
            let sync = D3D12_BARRIER_SYNC_COMPUTE_SHADING.0 | D3D12_BARRIER_SYNC_INDEX_INPUT.0 | D3D12_BARRIER_SYNC_EXECUTE_INDIRECT.0 | D3D12_BARRIER_SYNC_COPY.0;
            let access = D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0
                | D3D12_BARRIER_ACCESS_INDEX_BUFFER.0
                | D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT.0
                | D3D12_BARRIER_ACCESS_COPY_DEST.0
                | D3D12_BARRIER_ACCESS_COPY_SOURCE.0;
            let reads = D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0 | D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0 | D3D12_BARRIER_ACCESS_CONSTANT_BUFFER.0;
            global(
                list,
                (D3D12_BARRIER_SYNC(sync), D3D12_BARRIER_ACCESS(access)),
                (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS(reads)),
            );
            list.SetComputeRootSignature(&self.arguments_root);
            list.SetPipelineState(&self.arguments);
            list.SetComputeRootUnorderedAccessView(0, self.va);
            for (stretch, &(pairs, _)) in places.chunks(STRETCH as usize).zip(&front.pairs) {
                let mut first = 0;
                for of_buffer in stretch.chunk_by(|a, b| a.0 == b.0) {
                    let count = of_buffer.len() as u32;
                    let constants = [count, ROOM, MOST_GROUPS];
                    list.SetComputeRootShaderResourceView(1, of_buffer[0].0);
                    list.SetComputeRootShaderResourceView(2, pairs + 8 * first);
                    list.SetComputeRoot32BitConstants(3, 3, constants.as_ptr().cast(), 0);
                    // (A group of threads is a stretch.)
                    list.Dispatch(1, 1, 1);
                    first += u64::from(count);
                }
            }
            let sync = D3D12_BARRIER_SYNC_COMPUTE_SHADING.0 | D3D12_BARRIER_SYNC_EXECUTE_INDIRECT.0 | D3D12_BARRIER_SYNC_COPY.0;
            let access = D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0 | D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT.0 | D3D12_BARRIER_ACCESS_COPY_SOURCE.0;
            global(
                list,
                (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS),
                (D3D12_BARRIER_SYNC(sync), D3D12_BARRIER_ACCESS(access)),
            );
            list.CopyBufferRegion(&self.readings, 4 * n as u64, &self.pool, COUNTER, 4);
        }
    }

    /// A frame ended. What the counter said behind each list of some frames ago is looked at.
    fn looks(&self) {
        let now = self.frame.fetch_add(1, Relaxed) + 1;
        let next = self.next.load(Relaxed);
        self.begins[now as usize % FRAMES].store(next, Relaxed);
        let Some(then) = now.checked_sub(LATE) else { return };
        let [begin, end] = [then, then + 1].map(|frame| self.begins[frame as usize % FRAMES].load(Relaxed));
        // (None, or so many since that the first ones are written over.)
        if begin == end || next - begin > READINGS as u64 {
            return;
        }
        let read = |n: u64| {
            let n = n as usize % READINGS;
            // SAFETY: a mapped buffer of so many words. (Should the card be later than that, the word is an older one: told below.)
            (unsafe { ((self.mapped as *const u32).add(n)).read_volatile() }, self.asked[n].load(Relaxed))
        };
        let mut seen = held(&self.seen);
        let Some(before) = seen.value else {
            seen.value = Some(read(end - 1).0);
            return;
        };
        // The lists were recorded side by side: in the counter's order they stand as the card ran them.
        let mut lists: Vec<(u32, u32)> = (begin..end).map(read).map(|(value, draws)| (value.wrapping_sub(before), draws)).filter(|l| l.0 < 1 << 31).collect();
        lists.sort_unstable();
        let whole = lists.len() as u64 == end - begin;
        let taken = lists.last().map_or(0, |l| l.0);
        self.counts.numbers.fetch_add(u64::from(taken), Relaxed);
        self.counts.frames.fetch_add(1, Relaxed);
        // (With a reading missing, a list's numbers would count as the next one's.)
        if whole && seen.frame == Some(then - 1) {
            let most = self.limit.load(Relaxed);
            let (mut limit, mut last) = (most, 0);
            for &(sum, draws) in &lists {
                let words = sum - last;
                last = sum;
                self.counts.most_of_list.fetch_max(u64::from(words), Relaxed);
                match cut(limit, draws, words) {
                    Some(fewer) => limit = fewer,
                    None if !self.off.swap(true, Relaxed) => {
                        tracing::warn!("shapes: {draws} draws wanted {} MiB of numbers of corners: mesh programs stay mesh programs from here on", words >> 18);
                    }
                    None => {}
                }
                if words > ROOM / 2 {
                    seen.calm = 0;
                }
            }
            seen.calm += 1;
            if limit < most {
                self.counts.cut.fetch_add(1, Relaxed);
            } else if most < DRAWS as u32 && seen.calm > CALM {
                (limit, seen.calm) = (2 * most, 0);
            }
            self.limit.store(limit.min(DRAWS as u32), Relaxed);
        }
        (seen.value, seen.frame) = (Some(before.wrapping_add(taken)), whole.then_some(then));
    }

    /// What it did since the last line.
    fn line(&self) -> String {
        let c = &self.counts;
        let n = |v: &AtomicU64| v.swap(0, Relaxed);
        let kept: Vec<String> = KEPT.iter().zip(&c.kept).map(|(why, v)| format!("{} {why}", n(v))).collect();
        let (frames, numbers) = (n(&c.frames).max(1), n(&c.numbers));
        format!(
            "{} draws with vertex programs in {} lists in front ({} title lists divided for them), {} groups a frame, at most {:.1} MiB of numbers in one list, \
             cut {} times to {} draws; with their mesh program: {}; {} pipelines have a vertex program, {} mesh pipelines have none",
            n(&c.drawn),
            n(&c.fronts),
            n(&c.divided),
            numbers / u64::from(3 * TRIANGLES) / frames,
            n(&c.most_of_list) as f64 * 4.0 / (1 << 20) as f64,
            n(&c.cut),
            self.limit.load(Relaxed),
            kept.join(", "),
            PIPELINES[0].load(Relaxed),
            PIPELINES[1].load(Relaxed),
        )
    }
}

/// Sets the root arguments in `values` that `had` (another draw's of the same program) has not, on the compute side.
///
/// # Safety
/// An open list with the program's root signature; the values are those a list was given for the same parameters.
unsafe fn set_values(list: &ID3D12GraphicsCommandList7, mut values: &[u32], mut had: &[u32]) {
    while let [head, rest @ ..] = values {
        let words = (head >> 16) as usize;
        let (its, next) = rest.split_at(words);
        let same = had.len() > words && had[0] == *head && had[1..=words] == *its;
        had = had.get(1 + words..).unwrap_or_default();
        values = next;
        if same {
            continue;
        }
        let param = head & 0xff;
        let value = || u64::from(its[0]) | u64::from(its[1]) << 32;
        // SAFETY: the caller's.
        unsafe {
            match IS[(head >> 8 & 3) as usize] {
                Is::Srv => list.SetComputeRootShaderResourceView(param, value()),
                Is::Cbv => list.SetComputeRootConstantBufferView(param, value()),
                Is::Table => list.SetComputeRootDescriptorTable(param, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: value() }),
                Is::Constants => list.SetComputeRoot32BitConstants(param, words as u32, its.as_ptr().cast(), 0),
            }
        }
    }
}

/// Records what stands in front of a list that closes into `to`, a list of ours that is open.
pub(crate) fn record(to: &ID3D12GraphicsCommandList7, front: &mut Front) {
    if let Some(corners) = CORNERS.get().and_then(Option::as_ref) {
        // SAFETY: the list with the draws keeps what they name until it has run, and this one runs with it.
        unsafe { corners.record(to, front) };
    }
}

/// The game showed a frame with so many draws.
pub(crate) fn frame(draws: u64) {
    if !on() {
        return;
    }
    let corners = CORNERS.get().and_then(Option::as_ref);
    if let Some(corners) = corners {
        corners.looks();
    }
    let paused = !plays(draws);
    if shiraz_fixes::shapes::frame(std::time::Instant::now(), paused) {
        // (The mesh pipelines are there in any case.)
        shiraz_fixes::shapes::fetched(corners.is_some() && PIPELINES[0].load(Relaxed) >= ENOUGH);
    }
    static SAID: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if let Some(corners) = corners
        && let Ok(mut said) = SAID.try_lock()
        && said.get_or_insert_with(std::time::Instant::now).elapsed().as_secs() >= 60
    {
        *said = Some(std::time::Instant::now());
        tracing::info!("shapes: {}", corners.line());
    }
}

/// One barrier of all memory: what was done, and what waits for it.
unsafe fn global(list: &ID3D12GraphicsCommandList7, before: (D3D12_BARRIER_SYNC, D3D12_BARRIER_ACCESS), after: (D3D12_BARRIER_SYNC, D3D12_BARRIER_ACCESS)) {
    let g = D3D12_GLOBAL_BARRIER { SyncBefore: before.0, SyncAfter: after.0, AccessBefore: before.1, AccessAfter: after.1 };
    // SAFETY: the description lives for the call; a list of ours.
    unsafe { list.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &g } }]) };
}

/// Of the program that makes the arguments: the slots, a buffer of the title's, the draws, and (count, room, the most groups).
fn signature_of_arguments(device: &ID3D12Device) -> Option<ID3D12RootSignature> {
    let view = |kind, register| D3D12_ROOT_PARAMETER1 {
        ParameterType: kind,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: register, RegisterSpace: 7, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let numbers = D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
        Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 7, Num32BitValues: 3 } },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let params = [view(D3D12_ROOT_PARAMETER_TYPE_UAV, 0), view(D3D12_ROOT_PARAMETER_TYPE_SRV, 0), view(D3D12_ROOT_PARAMETER_TYPE_SRV, 1), numbers];
    crate::pipeline::host::root_signature(device, &params, &[], D3D12_ROOT_SIGNATURE_FLAG_NONE).ok().map(|(root, _)| root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_that_takes_too_much_of_the_ring_gets_fewer_draws() {
        assert_eq!(cut(4096, 4096, ROOM / 2), Some(4096));
        assert_eq!(cut(4096, 1000, ROOM), Some(250));
        assert_eq!(cut(4096, 100, 2 * ROOM), Some(LEAST));
        assert_eq!(cut(4096, LEAST, ROOM), Some(LEAST));
        assert_eq!(cut(4096, LEAST, ROOM + 1), None);
    }

    #[test]
    fn values_are_put_down_one_after_the_other() {
        let mut all = Vec::new();
        let mut values = Values(&mut all);
        values.put(3, Is::Table, &[7, 8]);
        values.put(0, Is::Constants, &[1, 2, 3]);
        assert_eq!(all, [3 | 2 << 8 | 2 << 16, 7, 8, 3 << 8 | 3 << 16, 1, 2, 3]);
        assert_eq!(IS.map(|is| is as u32), [0, 1, 2, 3]);
    }
}
