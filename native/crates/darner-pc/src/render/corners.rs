//! Mesh programs run as the vertex programs they once were, which NVIDIA's cards draw faster: those the pack has the two programs for
//! ([`Vertices`], [`super::pack::Pack::numbers`]).
//!
//! The engine draws with `{groups, 1, 1}`, which the card wrote itself. A vertex program wants a list of numbers of corners, and how many. Both
//! are made on the card in a list of ours that runs right in front of the one with the draws ([`super::recorder::Open::ahead`]): first the
//! arguments of each draw (one dispatch for all of a buffer: `shaders/corners_arguments.hlsl`), then the numbers, by a program that was cut out
//! of the mesh program (a compute pipeline like any other, with a root signature of its own: [`signature`]), one
//! dispatch a draw. So the arguments, and whatever else the program that writes the numbers reads, have to be written when the draws' list
//! begins: the recorder begins a new list in front of a draw when its list has written memory ([`super::recorder::Recorder::draw`]).
//!
//! Both the idea and the code are SlopFactory's (v0.1.1, `render/corners.rs`), by way of Visix 1.0.7, which made the two programs without a tool beside
//! Shiraz's converter (GPL-3.0-or-later both). Shiraz's: when a draw takes which form ([`super::programs::Programs::vertex`]), and that the card is asked
//! what it is worth ([`shiraz_fixes::shapes`]).
//!
//! **In quarters.** Mesh programs whose threads ask each other (surfaces the engine has cut finer: the terrain, `MST_DS_..`) have no vertex form.
//! The pack has some of them as groups of 32 threads, 32 corners and 32 triangles for the console's 128: a group keeps room for all it declares
//! until its triangles are drawn, with twelve rows a corner 24 KB, so only one of the large ones was at work on each of the card's processors.
//! They are drawn with `{4, groups, 1}`, which the list in front makes of the engine's arguments, too: which quarter, and of which group.
//!
//! **Memory.** One buffer: [`SLOTS`] slots of 32 bytes (a draw's arguments and the numbers' dispatch), the ring's counter, the ring of numbers
//! ([`ROOM`] words). Both are used again without anyone waiting for the frames, because only the card writes them, and only in these lists in
//! front: each begins with a barrier that waits for all the queue was given before it, so what an earlier list's draws read is not written
//! before they are through; and between a list in front and its list nothing else runs (all on the graphics queue, one behind the other). What
//! is left: one list in front must not take a slot twice or more numbers than the ring has. It has [`DRAWS`] draws at most and its slots from
//! fewer than all stretches ([`Corners::reserve`]); a list that is full is ended. How many numbers its draws take only the card knows, so the
//! counter is read back behind every list in front, some frames late: once a list takes more than half of the ring, lists end after fewer draws
//! ([`Corners::full`]), and after more again when that is long ago. What a frame's lists take **together** does not matter: some thirty of them
//! share it out, and in play it is often more than the ring. (Until 2026-12-28 that ended all such draws for the rest of the run: a
//! standstill of half a second, and every frame after it slower.)
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::pipelines::Made;
use super::views::{SYSTEM, Views};

/// The switch: `0` turns this off, the name of a `.txt` file leaves out the mesh programs it lists (hashes in hex, one a line), a folder takes its
/// programs in the place of the pack's.
pub(super) const SWITCH: &str = "DARNER_PC_RENDER_VERTEX";

/// Which mesh programs are drawn as vertex programs.
#[derive(Debug, PartialEq)]
pub(crate) enum Vertices {
    /// Those the pack has them for, but these.
    Packed(HashSet<u64>),
    /// Those with `<hash>.vertex.dxil` and `<hash>.corners.dxil` in this folder, and in quarters those with `<hash>.quarters.dxil`.
    Folder(PathBuf),
    Off,
}

impl Default for Vertices {
    fn default() -> Vertices {
        Vertices::Off
    }
}

impl Vertices {
    /// What [`SWITCH`] says; nothing: what [`shiraz_fixes::shapes`] does (Shiraz: on NVIDIA's cards, until this one was measured to be faster without).
    pub(super) fn asked() -> Vertices {
        let nvidia = super::card::get().is_some_and(|card| card.vendor == super::driver_profile::NVIDIA);
        Vertices::of_for(&std::env::var(SWITCH).unwrap_or_default(), || shiraz_fixes::shapes::on(nvidia))
    }

    pub(super) fn of_for(switch: &str, usual: impl FnOnce() -> bool) -> Vertices {
        match switch.trim() {
            "" => if usual() { Vertices::Packed(HashSet::new()) } else { Vertices::Off },
            "1" | "on" | "true" => Vertices::Packed(HashSet::new()),
            "0" | "off" | "false" => Vertices::Off,
            file if file.to_ascii_lowercase().ends_with(".txt") => match std::fs::read_to_string(file) {
                Ok(text) => Vertices::Packed(text.lines().filter_map(|l| u64::from_str_radix(l.trim(), 16).ok()).collect()),
                // (Somebody wants fewer of them: without knowing which, none.)
                Err(why) => {
                    tracing::warn!("PC renderer: {file}: {why}; no mesh program runs as a vertex program");
                    Vertices::Off
                }
            },
            folder => Vertices::Folder(folder.into()),
        }
    }
}

/// Slots for arguments; a slot's bytes.
const SLOTS: u64 = 65536;
const SLOT: u64 = 32;
/// A list takes its slots in stretches of so many.
const STRETCH: u32 = 64;
/// Where the ring's counter and the ring begin.
const COUNTER: u64 = SLOTS * SLOT;
const NUMBERS: u64 = COUNTER + (64 << 10);
/// Words of the default 64 MiB ring (`1 << 24` uint32s) and compact 32 MiB ring (`1 << 23` uint32s) for <= 8 GiB GPUs.
const ROOM: u32 = 1 << 24;
const ROOM_COMPACT: u32 = 1 << 23;
const TRIANGLES: u32 = 128;
/// Set in a slot's number: its draw is of a mesh program in quarters (the program that makes the arguments has this bit too).
const IN_QUARTERS: u32 = 1 << 31;
/// The most draws of a list in front.
pub(super) const DRAWS: usize = 4096;

/// Chooses the corners index-ring size in uint32 words: 64 MiB (`1 << 24`) by default on all GPUs
/// (a 32 MiB ring triggers frequent `cut()` list splits on heavy scenes); override with `DARNER_PC_CORNERS_RING_MB=32|64`.
fn ring_words_for(switch: Option<&str>, _dedicated_vram: Option<u64>) -> u32 {
    match switch.map(str::trim) {
        Some("32") => ROOM_COMPACT,
        _ => ROOM,
    }
}

fn max_groups_for(room: u32) -> u32 {
    (room / 2) / (3 * TRIANGLES)
}
/// Words of the mesh program's constants, at most.
pub(super) const WORDS: usize = 32;
/// Views of the mesh program's (t0 on, space 2) the program that writes the numbers may read.
pub(super) const VIEWS: usize = 8;
/// Root descriptors in space 1 that the programs may read: t2, t3, t128 (SRVs) and b128 (CBV).
pub(super) const ADDRS: usize = 4;
/// Readings of the counter that are under way, and how many frames after its list a reading is looked at; the frames whose first reading is known.
const READINGS: usize = 4096;
const LATE: u64 = 4;
const FRAMES: usize = 8;
/// Lists in front are never cut to fewer draws than this, and get twice as many again after so many frames without a large one.
const LEAST: u32 = 64;
const CALM: u32 = 600;

/// The arguments of many draws (`shaders/corners_arguments.hlsl`).
const ARGUMENTS: &[u8] = include_bytes!("../../shaders/corners_arguments.dxil");

/// What a mesh draw draws with.
#[derive(Clone, Copy)]
pub(crate) enum Form<'a> {
    /// What the engine draws with.
    Itself,
    /// The vertex program, behind the program that writes its numbers.
    Vertices(&'a Made),
    /// The mesh program in quarters.
    Quarters,
}

/// A draw whose numbers are still to be made.
#[derive(Clone, Copy)]
pub(super) struct Draw {
    /// The engine's arguments: the card's address of the buffer, and where in it.
    pub(super) base: u64,
    pub(super) at: u32,
    /// The program that writes its numbers; null: a mesh program in quarters, which wants its arguments alone. (The pipelines keep every [`Made`] for as long as they live, and its state while draws want it.)
    pub(super) program: *const Made,
    /// The words of its mesh program, and the slots of its views ([`NULL`]: none).
    pub(super) words: [u32; WORDS],
    pub(super) views: [u32; VIEWS],
    /// Root GPU addresses in space 1: `[t2, t3, t128, b128]`.
    pub(super) addrs: [u64; ADDRS],
}

/// What stands in front of the list that is being recorded.
#[derive(Default)]
pub(super) struct Front {
    draws: Vec<(u32, Draw)>,
    /// The next slot of the stretch, and how many it has left.
    slot: u32,
    left: u32,
    /// The first stretch this list took.
    first: Option<u64>,
    /// (Room for [`Corners::record`].)
    places: Vec<(u64, u32, u32)>,
}

impl Front {
    pub(super) fn len(&self) -> usize {
        self.draws.len()
    }

    pub(super) fn clear(&mut self) {
        self.draws.clear();
        self.left = 0;
        self.first = None;
    }
}

/// Why a draw of a mesh program that has a vertex program kept the mesh program.
#[derive(Clone, Copy)]
pub(super) enum Kept {
    /// A query is open, and the list cannot be ended.
    Query,
    /// Neither a mesh draw of the engine's nor in a list that can draw.
    Other,
    /// More groups than one draw may have.
    Groups,
    /// A list of few draws wanted more than the ring of numbers.
    Ring,
    /// Its program has more words than the one that writes the numbers takes.
    Words,
    /// Its pipelines are not there (yet: they are compiled meanwhile).
    Pipeline,
}

const KEPT: [&str; 6] = ["a query open", "drawn in another way", "too many groups", "ring too small", "too many words", "no pipeline yet"];

/// What has been counted ([`Corners::line`]).
#[derive(Default)]
pub(super) struct Counts {
    pub(super) drawn: AtomicU64,
    pub(super) fronts: AtomicU64,
    pub(super) divided: AtomicU64,
    kept: [AtomicU64; 6],
    /// By the card's counter: numbers made, frames they were made in, the most in one frame, and frames that wanted over a third of the ring.
    numbers: AtomicU64,
    frames: AtomicU64,
    most: AtomicU64,
    heavy: AtomicU64,
    /// The most numbers of one list in front, and how often lists were cut to fewer draws.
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

/// The most draws lists in front may have now that one of `draws` took `words` numbers. None: it had few, and still took more than there is.
fn cut(most: u32, draws: u32, words: u32, room: u32) -> Option<u32> {
    if words <= room / 2 {
        return Some(most);
    }
    if draws <= LEAST {
        return (words <= room).then_some(LEAST);
    }
    // (To a quarter of the ring, were all its draws alike.)
    Some(((u64::from(draws) * u64::from(room / 4) / u64::from(words)) as u32).clamp(LEAST, most))
}

pub(super) struct Corners {
    /// A few draws alone wanted more than the ring: no more of them.
    off: AtomicBool,
    /// The most draws of a list in front, for now.
    limit: AtomicU32,
    /// Active ring capacity in uint32 words (`1 << 23` = 32 MiB on <= 8 GiB, `1 << 24` = 64 MiB on 10+ GiB).
    room: u32,
    max_groups: u32,
    arguments: ID3D12PipelineState,
    arguments_root: ID3D12RootSignature,
    root: ID3D12RootSignature,
    pool: ID3D12Resource,
    va: u64,
    /// Stretches of slots given out.
    stretches: AtomicU64,
    /// Readings of the counter, for the processor: where they are mapped, the draws of the list each stands behind, the readings so far, the
    /// frames so far, and how many readings there were when each of the last frames began.
    readings: ID3D12Resource,
    mapped: usize,
    asked: Box<[AtomicU32]>,
    next: AtomicU64,
    frame: AtomicU64,
    begins: [AtomicU64; FRAMES],
    seen: std::sync::Mutex<Seen>,
    pub(super) counts: Counts,
}

fn err<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> String {
    let what = what.to_owned();
    move |e| format!("{what}: {e}")
}

fn compute(device: &ID3D12Device, root: &ID3D12RootSignature, code: &[u8]) -> Result<ID3D12PipelineState, String> {
    let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: the code and the signature live for the call; the signature's count is given back behind it.
    unsafe {
        let made = device.CreateComputePipelineState(&desc);
        std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
        made.map_err(err("a program for numbers of corners"))
    }
}

fn buffer(device: &ID3D12Device, heap: D3D12_HEAP_TYPE, bytes: u64, flags: D3D12_RESOURCE_FLAGS) -> Result<ID3D12Resource, String> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    let state = if heap == D3D12_HEAP_TYPE_READBACK { D3D12_RESOURCE_STATE_COPY_DEST } else { D3D12_RESOURCE_STATE_COMMON };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation (of memory that begins as noughts: the counter does).
    unsafe { device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }
        .map_err(err("memory for numbers of corners"))?;
    made.ok_or_else(|| "no memory for numbers of corners".to_owned())
}

impl Corners {
    pub(super) fn new(device: &ID3D12Device) -> Result<Corners, String> {
        let room = ring_words_for(
            std::env::var("DARNER_PC_CORNERS_RING_MB").ok().as_deref(),
            super::card::get().map(|c| c.memory),
        );
        let max_groups = max_groups_for(room);
        if room < ROOM {
            tracing::info!(
                "PC renderer: corners index ring set to {} MiB to spare VRAM on <= 8 GiB cards (DARNER_PC_CORNERS_RING_MB=64 forces 64 MiB)",
                (u64::from(room) * 4) >> 20
            );
        }
        let arguments_root = signature_of_arguments(device)?;
        let pool = buffer(device, D3D12_HEAP_TYPE_DEFAULT, NUMBERS + 4 * u64::from(room), D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)?;
        let readings = buffer(device, D3D12_HEAP_TYPE_READBACK, 4 * READINGS as u64, D3D12_RESOURCE_FLAG_NONE)?;
        let mut mapped = std::ptr::null_mut();
        // SAFETY: a buffer the processor reads, mapped for as long as it lives.
        unsafe { readings.Map(0, None, Some(&mut mapped)) }.map_err(err("memory the counter is read into"))?;
        // SAFETY: a live buffer.
        let va = unsafe { pool.GetGPUVirtualAddress() };
        // SAFETY: a root signature D3D12 wrote itself.
        let root = unsafe { device.CreateRootSignature(0, &signature()?) }.map_err(err("a root signature for numbers of corners"))?;
        Ok(Corners {
            off: AtomicBool::new(false),
            limit: AtomicU32::new(DRAWS as u32),
            room,
            max_groups,
            arguments: compute(device, &arguments_root, ARGUMENTS)?,
            arguments_root,
            root,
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

    /// There are no more draws with vertex programs ([`Kept::Ring`]).
    #[inline]
    pub(super) fn off(&self) -> bool {
        self.off.load(Relaxed)
    }

    /// This list in front has as many draws as it may have for now: it has to end before the next one.
    #[inline]
    pub(super) fn full(&self, front: &Front) -> bool {
        front.draws.len() >= self.limit.load(Relaxed) as usize
    }

    /// Sees to it that the list in front has room for one draw more: a slot, from a stretch it may have. False: the list has to end first.
    pub(super) fn reserve(&self, front: &mut Front) -> bool {
        if front.draws.len() >= DRAWS {
            return false;
        }
        if front.left == 0 {
            let stretch = self.stretches.fetch_add(1, Relaxed);
            // (Other threads take stretches meanwhile: after all there are, the list's first one is dealt out again.)
            if stretch - *front.first.get_or_insert(stretch) >= SLOTS / u64::from(STRETCH) {
                return false;
            }
            front.slot = ((stretch % (SLOTS / u64::from(STRETCH))) * u64::from(STRETCH)) as u32;
            front.left = STRETCH;
        }
        true
    }

    pub(super) fn kept(&self, why: Kept) {
        self.counts.kept[why as usize].fetch_add(1, Relaxed);
    }

    /// Maximum mesh groups per single vertex-form draw for the active ring size.
    #[inline]
    pub(super) fn max_groups(&self) -> u32 {
        self.max_groups
    }

    /// The index buffer of every such draw: the whole ring.
    pub(super) fn numbers(&self) -> (u64, u32) {
        (self.va + NUMBERS, 4 * self.room)
    }

    /// Takes a draw and records it: its arguments are what the list in front of this one writes into its slot.
    ///
    /// # Safety
    /// The list has everything else for the draw ([`Self::numbers`] as its index buffer); `one` is a signature of one indexed draw, for a mesh
    /// program in quarters of one mesh dispatch.
    /// [`Self::reserve`] said yes since the last draw.
    pub(super) unsafe fn draw(&self, list: &ID3D12GraphicsCommandList7, one: &ID3D12CommandSignature, front: &mut Front, draw: Draw) {
        let has = self.reserve(front);
        debug_assert!(has);
        let slot = front.slot;
        (front.slot, front.left) = (slot + 1, front.left - 1);
        front.draws.push((slot, draw));
        // SAFETY: the caller's; a place in the pool.
        unsafe { list.ExecuteIndirect(one, 1, &self.pool, u64::from(slot) * SLOT, None, 0) };
    }

    /// Records what stands in front of a list: arguments and numbers of all its draws. `room`: so many bytes the card can read, its address of
    /// them and where to write. `dispatch` is a signature of one dispatch.
    ///
    /// There is no barrier at the end: every list of ours begins with one for everything ([`super::layouts::Tracker::enter`]), which stands in
    /// front of its first draw.
    ///
    /// # Safety
    /// An open list of ours with the views' heaps; `front`'s draws name live buffers and views.
    pub(super) unsafe fn record(
        &self,
        list: &ID3D12GraphicsCommandList7,
        front: &mut Front,
        views: &Views,
        dispatch: &ID3D12CommandSignature,
        room: impl FnOnce(u64) -> (u64, *mut u32),
    ) {
        front.places.clear();
        front.places.extend(front.draws.iter().map(|(slot, d)| (d.base, d.at, if d.program.is_null() { *slot | IN_QUARTERS } else { *slot })));
        // SAFETY: the caller's.
        unsafe {
            self.record_arguments(list, &mut front.places, room);
            let slots = self.va;
            list.SetComputeRootSignature(&self.root);
            list.SetComputeRootDescriptorTable(1, views.card(SYSTEM));
            list.SetComputeRootUnorderedAccessView(2, self.va + NUMBERS);
            list.SetComputeRootShaderResourceView(3, slots);
            // Each compute dispatch writes to its own slot-allocated region in the ring, so draws in `front`
            // are order-independent: sorting by (program, views, addrs) batches Compute PSOs and descriptors.
            front.draws.sort_unstable_by_key(|(_, d)| (d.program as usize, d.views, d.addrs));
            // Only what another draw changed is set again.
            let (mut program, mut words, mut shown, mut shown_addrs) = (std::ptr::null(), None::<&[u32; WORDS]>, [u32::MAX; VIEWS], [0u64; ADDRS]);
            for (slot, d) in front.draws.iter().filter(|(_, d)| !d.program.is_null()) {
                if program != d.program {
                    program = d.program;
                    // (There is a state: a draw wanted it a moment ago.)
                    (*program).set(list);
                }
                let (from, to) = match words {
                    None => (0, WORDS),
                    Some(was) => {
                        let from = was.iter().zip(&d.words).position(|(a, b)| a != b).unwrap_or(WORDS);
                        (from, was.iter().zip(&d.words).rposition(|(a, b)| a != b).map_or(from, |at| at + 1))
                    }
                };
                if from < to {
                    list.SetComputeRoot32BitConstants(0, (to - from) as u32, d.words[from..to].as_ptr().cast(), from as u32);
                }
                words = Some(&d.words);
                for (n, (was, &now)) in shown.iter_mut().zip(&d.views).enumerate() {
                    if *was != now {
                        *was = now;
                        list.SetComputeRootDescriptorTable(5 + n as u32, views.card(now));
                    }
                }
                for (n, (was, &now)) in shown_addrs.iter_mut().zip(&d.addrs).enumerate() {
                    if *was != now && now != 0 {
                        *was = now;
                        let param = 5 + VIEWS as u32 + n as u32;
                        if n < 3 {
                            list.SetComputeRootShaderResourceView(param, now);
                        } else {
                            list.SetComputeRootConstantBufferView(param, now);
                        }
                    }
                }
                list.SetComputeRoot32BitConstants(4, 1, std::ptr::from_ref(slot).cast(), 0);
                list.ExecuteIndirect(dispatch, 1, &self.pool, u64::from(*slot) * SLOT + 20, None, 0);
            }
        }
        self.counts.drawn.fetch_add(front.draws.len() as u64, Relaxed);
        self.counts.fronts.fetch_add(1, Relaxed);
    }

    /// The first half of [`Self::record`]: the barriers around one dispatch for each buffer of the engine's arguments. `places`: of each draw the
    /// buffer, where in it its arguments lie, and its slot.
    ///
    /// # Safety
    /// As there.
    pub(super) unsafe fn record_arguments(&self, list: &ID3D12GraphicsCommandList7, places: &mut [(u64, u32, u32)], room: impl FnOnce(u64) -> (u64, *mut u32)) {
        places.sort_unstable_by_key(|p| p.0);
        let (pairs, write) = room(8 * places.len() as u64);
        for (i, &(_, at, slot)) in places.iter().enumerate() {
            // SAFETY: the room is this long.
            unsafe { write.add(2 * i).cast::<[u32; 2]>().write_unaligned([at, slot]) };
        }
        // Every list in front takes the counter along.
        let n = self.next.fetch_add(1, Relaxed) as usize % READINGS;
        self.asked[n].store(places.len() as u32, Relaxed);
        // SAFETY: the caller's; live objects of ours, and addresses with memory behind them.
        unsafe {
            // Synchronize only stages that produce mesh/indirect arguments or consume the corners ring/slots:
            // avoid SYNC_ALL so pixel shading, render targets, depth, and ray tracing keep overlapping on the GPU.
            let before_sync = D3D12_BARRIER_SYNC_COMPUTE_SHADING.0
                | D3D12_BARRIER_SYNC_INDEX_INPUT.0
                | D3D12_BARRIER_SYNC_EXECUTE_INDIRECT.0
                | D3D12_BARRIER_SYNC_COPY.0;
            let before_access = D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0
                | D3D12_BARRIER_ACCESS_INDEX_BUFFER.0
                | D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT.0
                | D3D12_BARRIER_ACCESS_COPY_DEST.0
                | D3D12_BARRIER_ACCESS_COPY_SOURCE.0;
            let after_access = D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0 | D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0;
            global(
                list,
                (D3D12_BARRIER_SYNC(before_sync), D3D12_BARRIER_ACCESS(before_access)),
                (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS(after_access)),
            );
            list.SetComputeRootSignature(&self.arguments_root);
            list.SetPipelineState(&self.arguments);
            list.SetComputeRootUnorderedAccessView(0, self.va);
            let mut first = 0;
            for of_buffer in places.chunk_by(|a, b| a.0 == b.0) {
                let count = of_buffer.len() as u32;
                let constants = [count, self.room, self.max_groups];
                list.SetComputeRootShaderResourceView(1, of_buffer[0].0);
                list.SetComputeRootShaderResourceView(2, pairs + 8 * first);
                list.SetComputeRoot32BitConstants(3, 3, constants.as_ptr().cast(), 0);
                list.Dispatch(count.div_ceil(64), 1, 1);
                first += u64::from(count);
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
    pub(super) fn frame(&self) {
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
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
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
        self.counts.most.fetch_max(u64::from(taken), Relaxed);
        self.counts.heavy.fetch_add(u64::from(taken > self.room / 3), Relaxed);
        // (With a reading missing, a list's numbers would count as the next one's.)
        if whole && seen.frame == Some(then - 1) {
            let most = self.limit.load(Relaxed);
            let (mut limit, mut last) = (most, 0);
            for &(sum, draws) in &lists {
                let words = sum - last;
                last = sum;
                self.counts.most_of_list.fetch_max(u64::from(words), Relaxed);
                match cut(limit, draws, words, self.room) {
                    Some(fewer) => limit = fewer,
                    None if !self.off.swap(true, Relaxed) => {
                        tracing::warn!("PC renderer: {draws} draws wanted {} MiB of numbers of corners: mesh programs stay mesh programs from here on", words >> 18);
                    }
                    None => {}
                }
                if words > self.room / 2 {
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

    pub(super) fn line(&self) -> String {
        let c = &self.counts;
        let n = |v: &AtomicU64| v.load(Relaxed);
        let kept: Vec<String> = KEPT.iter().zip(&c.kept).map(|(why, v)| format!("{why} {}", n(v))).collect();
        format!(
            "; vertex programs for mesh programs: {} draws, {} lists in front, {} lists divided for them, {} groups a frame (at most {:.1} MiB of numbers, \
             {} frames over a third of the ring; at most {:.1} MiB in one list, cut {} times, to {} draws now); kept their mesh program: {}",
            n(&c.drawn),
            n(&c.fronts),
            n(&c.divided),
            n(&c.numbers) / u64::from(3 * TRIANGLES) / n(&c.frames).max(1),
            n(&c.most) as f64 * 4.0 / (1 << 20) as f64,
            n(&c.heavy),
            n(&c.most_of_list) as f64 * 4.0 / (1 << 20) as f64,
            n(&c.cut),
            self.limit.load(Relaxed),
            kept.join(", ")
        )
    }
}

/// One barrier of all memory: what was done, and what waits for it.
unsafe fn global(list: &ID3D12GraphicsCommandList7, before: (D3D12_BARRIER_SYNC, D3D12_BARRIER_ACCESS), after: (D3D12_BARRIER_SYNC, D3D12_BARRIER_ACCESS)) {
    let g = D3D12_GLOBAL_BARRIER { SyncBefore: before.0, SyncAfter: after.0, AccessBefore: before.1, AccessAfter: after.1 };
    // SAFETY: the description lives for the call; a list of ours.
    unsafe { list.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &g } }]) };
}

fn parameter(kind: D3D12_ROOT_PARAMETER_TYPE, anonymous: D3D12_ROOT_PARAMETER1_0) -> D3D12_ROOT_PARAMETER1 {
    D3D12_ROOT_PARAMETER1 { ParameterType: kind, Anonymous: anonymous, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL }
}

fn constants(register: u32, space: u32, count: u32) -> D3D12_ROOT_PARAMETER1 {
    let of = D3D12_ROOT_CONSTANTS { ShaderRegister: register, RegisterSpace: space, Num32BitValues: count };
    parameter(D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, D3D12_ROOT_PARAMETER1_0 { Constants: of })
}

fn view_in(kind: D3D12_ROOT_PARAMETER_TYPE, register: u32, space: u32) -> D3D12_ROOT_PARAMETER1 {
    let of = D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: register, RegisterSpace: space, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE };
    parameter(kind, D3D12_ROOT_PARAMETER1_0 { Descriptor: of })
}

fn view(kind: D3D12_ROOT_PARAMETER_TYPE, register: u32) -> D3D12_ROOT_PARAMETER1 {
    view_in(kind, register, 7)
}

fn table(range: &D3D12_DESCRIPTOR_RANGE1) -> D3D12_ROOT_PARAMETER1 {
    let of = D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: range };
    parameter(D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, D3D12_ROOT_PARAMETER1_0 { DescriptorTable: of })
}

fn serialize(params: &[D3D12_ROOT_PARAMETER1], flags: D3D12_ROOT_SIGNATURE_FLAGS) -> Result<Vec<u8>, String> {
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: params.len() as u32, pParameters: params.as_ptr(), Flags: flags, ..Default::default() },
        },
    };
    let mut blob: Option<ID3DBlob> = None;
    // SAFETY: everything the description points at lives until the calls return; the blob is read within its size.
    unsafe {
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).map_err(err("a root signature for numbers of corners"))?;
        let blob = blob.ok_or("no root signature for numbers of corners")?;
        Ok(std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()).to_vec())
    }
}

fn range(register: u32, count: u32, space: u32, flags: D3D12_DESCRIPTOR_RANGE_FLAGS) -> D3D12_DESCRIPTOR_RANGE1 {
    D3D12_DESCRIPTOR_RANGE1 {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: count,
        BaseShaderRegister: register,
        RegisterSpace: space,
        Flags: flags,
        OffsetInDescriptorsFromTableStart: 0,
    }
}

/// Of the programs that write the numbers, serialized: the words of the mesh program, the table every program has, what is written, what is
/// read, two numbers, and a table of one view for each of the mesh program's t0 to t7 in space 2.
pub(super) fn signature() -> Result<Vec<u8>, String> {
    let every = D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_STATIC_KEEPING_BUFFER_BOUNDS_CHECKS;
    let system = range(252, super::plan::SYSTEM_VIEWS, 1, every);
    let views: [D3D12_DESCRIPTOR_RANGE1; VIEWS] =
        std::array::from_fn(|n| range(n as u32, 1, 2, D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE));
    let mut params = vec![
        constants(0, 0, WORDS as u32),
        table(&system),
        view(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        view(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
        constants(1, 7, 2),
    ];
    params.extend(views.iter().map(table));
    params.push(view_in(D3D12_ROOT_PARAMETER_TYPE_SRV, 2, 1));
    params.push(view_in(D3D12_ROOT_PARAMETER_TYPE_SRV, 3, 1));
    params.push(view_in(D3D12_ROOT_PARAMETER_TYPE_SRV, 128, 1));
    params.push(view_in(D3D12_ROOT_PARAMETER_TYPE_CBV, 128, 1));
    serialize(&params, D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED)
}

/// Of the program that makes the arguments: the slots, a buffer of the engine's, the draws, and (count, room, max_groups).
fn signature_of_arguments(device: &ID3D12Device) -> Result<ID3D12RootSignature, String> {
    let read = |register| view(D3D12_ROOT_PARAMETER_TYPE_SRV, register);
    let bytes = serialize(&[view(D3D12_ROOT_PARAMETER_TYPE_UAV, 0), read(0), read(1), constants(0, 7, 3)], D3D12_ROOT_SIGNATURE_FLAG_NONE)?;
    // SAFETY: a root signature D3D12 wrote itself.
    unsafe { device.CreateRootSignature(0, &bytes) }.map_err(err("a root signature for numbers of corners"))
}

#[cfg(test)]
#[path = "corners_tests.rs"]
mod tests;
