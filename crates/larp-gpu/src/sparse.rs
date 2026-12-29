//! Buffers whose card memory follows their use: ray tracing's structure memory and positions'
//! pool (`crate::rt`) and the buffers of streamed geometry's pieces (`crate::pieces`), named by
//! addresses that must not change but used in a part of their size.
//!
//! A [`Sparse`] is a D3D12 reserved buffer (`CreateReservedResource`): its address range is its
//! whole size, and card memory is mapped into it chunk by chunk, a chunk a whole number of
//! 64 KiB tiles (`ID3D12CommandQueue::UpdateTileMappings`, whose ranges count "in tiles (not
//! bytes)"; a reserved resource may "have tiles from multiple heaps"). The memory of a chunk is
//! a piece of a heap of `crate::heaps` (kind `Card`, [`crate::heaps::Tiles`]), counted in the
//! memory account (`crate::hostmem`, the pool of the buffer's [`Class`]) while the chunk holds
//! it and back in the heaps when it does not. A buffer's layout is row-major, reserved or not, so its bytes
//! are where a whole buffer's are.
//!
//! Reserved resources need tiled resources tier 1 (`D3D12_FEATURE_D3D12_OPTIONS`); below it
//! they "cannot be used, not even for buffers". There, or where the creation fails,
//! [`Sparse::new`] makes nothing and the caller makes the buffer whole.
//!
//! "Mappings start off all NULL when a resource is initially created", and on tier 1 "GPU
//! reads or writes to NULL mappings are undefined": nothing may touch a chunk that is not
//! mapped. So what uses bytes of a buffer holds a [`Span`] of them ([`Sparse::span`]): each
//! chunk it touches counts one more user, and a chunk with no memory takes its piece then, at
//! the call, so that a want of heap memory is known where the work can still be refused. The
//! span's drop counts the users down. A chunk is unmapped (no memory), taken (its piece, the
//! mapping not yet on a queue) or mapped. A taken chunk whose users go to none gives its piece
//! back at once: nothing on a queue maps it. A mapped chunk with no user for [`IDLE_US`] is
//! unmapped: a structure freed and another built in its place a frame later costs no queue
//! operation.
//!
//! Acceleration structures (the ray-tracing specification, "Acceleration structure memory
//! restrictions"): "if a tile is ever mapped into an ASB and a non-ASB simultaneously ... this
//! is an error", so a piece is in one buffer at a time: it goes back to the heaps only after
//! its mapping to NULL has run ([`send`]), and a buffer that ends maps its chunks to NULL
//! before its pieces go. "Mapping a tile into or out of an acceleration structure invalidates
//! that tile's contents": a chunk is mapped before the first build into it, and unmapped only
//! with no user, so with no structure that lies in it.
//!
//! The queue operations ([`send`], from `Host::submit` beside the layer's other sends, ahead of
//! the submission's lists and under the submission lock): every taken chunk is mapped, on the
//! graphics queue, the send marked so that every compute submission from here on goes behind
//! it; every chunk to be unmapped is mapped to NULL there, behind every compute flight in the
//! air, and its piece goes back once the submission has finished (`crate::host::retire`). All
//! of a buffer's mappings go to the one queue, so they run in the order they were decided. A
//! span taken while a list is recorded has its chunks mapped at the start of the next
//! submission, whichever it is, ahead of that submission's lists; the list is submitted then or
//! later, behind the mapping in the graphics queue's order or by the compute queue's wait for
//! the sends.
//!
//! The pieces' buffers ([`Class::Geometry`]) are written from the copy queue (a piece's bytes
//! going up, `Host::pieces_send`), which nothing above orders against the graphics queue. So
//! every send that maps a chunk of theirs is followed by a signal of a fence of its own on the
//! graphics queue (`Host::geometry_tiles_sent`), and the copy queue waits for it before the
//! copies of that submission or any later one (`Host::copies_behind_tiles`): a copy into a
//! piece runs with the piece's chunks mapped. With resource-wide ordering, also signal for
//! idle unmaps: a later copy can write another chunk of the same live buffer. Dead buffers
//! cannot receive new copies. Before unmapping, graphics always waits on copies already
//! submitted (`Host::tiles_send`). Geometry still needs tier 2 for reads rounded past a
//! piece's end into an unmapped chunk to give zeros.
//!
//! Lock order: [`SPARSE`] is taken under any of `crate::rt`'s locks (a span dropped with a
//! structure's record, a range of the positions' pool, what a top level holds or what a heap
//! slot shows, under the lock of what held it) and under `crate::pieces`' state (a piece's
//! span taken and dropped), never before one; under it only the heaps'
//! lock is taken (a chunk's piece taken or given back), and under that the list of what was
//! made (`crate::made`, a new heap). The submission lock is held around
//! [`send`] and never taken under [`SPARSE`]; nothing is retired under it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

/// D3D12's tile.
const TILE: u64 = D3D12_TILED_RESOURCE_TILE_SIZE_IN_BYTES as u64;

/// How long a mapped chunk stands with no user before it is unmapped, in microseconds.
const IDLE_US: u64 = 2_000_000;

/// What a buffer is for, for the counts.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// The positions' pool.
    Positions = 0,
    /// The title's structure memory.
    Structures = 1,
    /// The buffers of streamed geometry's pieces.
    Geometry = 2,
}

/// How many [`Class`]es there are.
const CLASSES: usize = 3;

impl Class {
    /// The pool of the memory account its chunks' memory is counted in.
    fn pool(self) -> crate::hostmem::Pool {
        match self {
            Class::Positions | Class::Structures => crate::hostmem::Pool::RayTracing,
            Class::Geometry => crate::hostmem::Pool::Geometry,
        }
    }

    /// The least tiled resources tier a buffer of it is reserved at: where nothing touches a
    /// chunk that is not mapped, the first; where a read or a late write may (module comment,
    /// the pieces' buffers), the second.
    fn tier(self) -> i32 {
        match self {
            Class::Positions | Class::Structures => D3D12_TILED_RESOURCES_TIER_1.0,
            Class::Geometry => D3D12_TILED_RESOURCES_TIER_2.0,
        }
    }
}

/// A reserved buffer, mapped where it is used. Its memory is let go when the last holder drops
/// it: the owner and every [`Span`] of it.
pub(crate) struct Sparse {
    id: u64,
    resource: ID3D12Resource,
    width: u64,
    /// A chunk's bytes: whole tiles.
    chunk: u64,
    class: Class,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Sparse {}
// SAFETY: as above.
unsafe impl Sync for Sparse {}

/// Chunks `first` to `last` of a [`Sparse`] in use: mapped from the next submission on, and not
/// unmapped while the span is held.
pub(crate) struct Span {
    sparse: Arc<Sparse>,
    first: u32,
    last: u32,
}

/// A chunk with memory: its users, its piece, whether its mapping was sent, and since when it
/// has had no user (the time its last user went, in [`crate::host::now_us`]'s microseconds).
struct Chunk {
    users: u32,
    tiles: crate::heaps::Tiles,
    mapped: bool,
    idle_at: Option<u64>,
}

/// A buffer alive, by its id: its chunks with memory, by index. `dead`: its owner and spans are
/// gone; its mapped chunks are mapped to NULL at the next [`send`], then it goes.
struct Entry {
    resource: ID3D12Resource,
    chunk: u64,
    width: u64,
    class: Class,
    chunks: BTreeMap<u32, Chunk>,
    dead: bool,
}

/// The buffers alive and the work for the next [`send`]: chunks taken (to be mapped), chunks
/// whose last user went (by that time, oldest first; one used again since is passed over), and
/// buffers ended with chunks mapped.
struct Registry {
    buffers: BTreeMap<u64, Entry>,
    next: u64,
    to_map: BTreeSet<(u64, u32)>,
    idle: VecDeque<(u64, u64, u32)>,
    dead: Vec<u64>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Registry {}

static SPARSE: Mutex<Registry> =
    Mutex::new(Registry { buffers: BTreeMap::new(), next: 0, to_map: BTreeSet::new(), idle: VecDeque::new(), dead: Vec::new() });

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    SPARSE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether [`send`] has immediate work (`to_map` or `dead` non-empty):
/// set under [`SPARSE`]'s lock, read without it.
static URGENT: AtomicBool = AtomicBool::new(false);

/// Earliest `crate::host::now_us()` timestamp at which the oldest entry in
/// `idle` becomes eligible to unmap (`u64::MAX`: `idle` is empty). Avoids
/// locking [`SPARSE`] on every submission during the 2 s idle grace period.
static NEXT_IDLE_US: AtomicU64 = AtomicU64::new(u64::MAX);

/// The device's tiled resources tier, asked once (-1: not yet).
static TIER: AtomicI32 = AtomicI32::new(-1);

/// Per [`Class`]: reserved buffers alive, their bytes, bytes of chunks with memory, chunks
/// mapped; buffers made whole in place of reserved ones and spans refused for want of heap
/// memory, since the start; chunks mapped and unmapped since the last report.
static BUFFERS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static RESERVED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static HELD: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static MAPPED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static WHOLE: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static REFUSED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static MAPS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static UNMAPS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];

/// The device's tiled resources tier (0 where it is not known).
fn tier(device: &ID3D12Device) -> i32 {
    let known = TIER.load(Ordering::Relaxed);
    if known >= 0 {
        return known;
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32)
    };
    let mut tier = if asked.is_ok() { options.TiledResourcesTier.0 } else { 0 };
    // NVIDIA's driver can exhaust GPU address mappings under vkd3d
    // (PR #204). Leave Radeon and native Windows on their existing path.
    let whole = std::env::var("LARP_WINE_NO_SPARSE").map_or_else(
        |_| crate::host::on_wine() && larp_shader::emit::host_nvidia(),
        |v| v.trim() != "0",
    );
    if whole && tier >= D3D12_TILED_RESOURCES_TIER_1.0 {
        tracing::info!(tier, "LARP_WINE_NO_SPARSE: using whole buffers");
        TIER.store(0, Ordering::Relaxed);
        return 0;
    }
    // `LARP_RT_WHOLE`: the buffers are made whole whatever the device has, for a frame
    // capture: a replay builds the structures again in buffers it maps itself, and one of a
    // capture with reserved buffers stopped the card in a structure build (NVIDIA Nsight
    // Graphics 2026.4 under Proton; whether the mappings are why is not shown).
    if tier >= D3D12_TILED_RESOURCES_TIER_1.0 && std::env::var_os("LARP_RT_WHOLE").is_some() {
        tracing::info!(
            tier,
            "LARP_RT_WHOLE: ray tracing's structure memory and positions' pool are made whole although the host \
             device has tiled resources"
        );
        tier = 0;
        TIER.store(tier, Ordering::Relaxed);
        return tier;
    }
    TIER.store(tier, Ordering::Relaxed);
    if tier < D3D12_TILED_RESOURCES_TIER_1.0 {
        tracing::warn!(
            tier,
            "no tiled resources on the host device: ray tracing's structure memory and positions' pool and the buffers of \
             streamed geometry are made whole"
        );
    } else {
        tracing::info!(
            tier,
            "tiled resources on the host device: ray tracing's structure memory and positions' pool are reserved buffers, \
             mapped where they are used; the buffers of streamed geometry too from tier 2"
        );
    }
    tier
}

/// A buffer of `class` was made whole where a reserved one was asked for (counted).
pub(crate) fn whole(class: Class) {
    WHOLE[class as usize].fetch_add(1, Ordering::Relaxed);
}

impl Sparse {
    /// A reserved buffer of `size` bytes (on `chunk`, whole tiles) starting in `state`, with
    /// unordered access, nothing mapped. `None` below the tiled resources tier its class needs
    /// ([`Class::tier`]) or where it cannot be made (said once): the caller makes the buffer
    /// whole.
    pub(crate) fn new(size: u64, chunk: u64, state: D3D12_RESOURCE_STATES, class: Class) -> Option<Arc<Sparse>> {
        let host = crate::host::host()?;
        if tier(&host.device) < class.tier() || chunk == 0 || !chunk.is_multiple_of(TILE) {
            return None;
        }
        let width = size.max(1).next_multiple_of(chunk);
        if width / chunk > u64::from(u32::MAX) {
            return None;
        }
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: width,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        let r = unsafe { host.device.CreateReservedResource(&desc, state, None, &mut made) };
        let Some(resource) = r.as_ref().ok().and(made) else {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(error = ?r.err(), size, "a reserved buffer could not be made: made whole instead (said once)");
            });
            return None;
        };
        let id = {
            let mut r = registry();
            let id = r.next;
            r.next += 1;
            r.buffers.insert(
                id,
                Entry { resource: resource.clone(), chunk, width, class, chunks: BTreeMap::new(), dead: false },
            );
            id
        };
        BUFFERS[class as usize].fetch_add(1, Ordering::Relaxed);
        RESERVED[class as usize].fetch_add(width, Ordering::Relaxed);
        Some(Arc::new(Sparse { id, resource, width, chunk, class }))
    }

    /// The buffer (its width the size asked for, on its chunk).
    pub(crate) fn resource(&self) -> &ID3D12Resource {
        &self.resource
    }

    /// A span of the `len` bytes at `at` (from its start): every chunk they touch counts a user
    /// more, and one with no memory takes a piece of a heap now. `None` (counted, said once)
    /// where a piece cannot be had: nothing is taken. `None` too for bytes past its end (not
    /// reached: its users' ranges lie in it).
    pub(crate) fn span(self: &Arc<Self>, at: u64, len: u64) -> Option<Span> {
        if at >= self.width {
            return None;
        }
        let end = (at + len.max(1)).min(self.width);
        let (first, last) = ((at / self.chunk) as u32, ((end - 1) / self.chunk) as u32);
        let host = crate::host::host()?;
        let mut r = registry();
        let Registry { buffers, to_map, .. } = &mut *r;
        let entry = buffers.get_mut(&self.id)?;
        for c in first..=last {
            if let Some(k) = entry.chunks.get_mut(&c) {
                k.users += 1;
                k.idle_at = None;
                continue;
            }
            match crate::heaps::tiles(&host.device, crate::heaps::Kind::Card, self.class.pool(), self.chunk) {
                Some(tiles) => {
                    entry.chunks.insert(c, Chunk { users: 1, tiles, mapped: false, idle_at: None });
                    to_map.insert((self.id, c));
                    HELD[self.class as usize].fetch_add(self.chunk, Ordering::Relaxed);
                }
                None => {
                    if c > first {
                        release(&mut r, self.id, first, c - 1);
                    }
                    REFUSED[self.class as usize].fetch_add(1, Ordering::Relaxed);
                    static SAID: std::sync::Once = std::sync::Once::new();
                    SAID.call_once(|| {
                        tracing::warn!(
                            bytes = self.chunk,
                            "no heap memory for a chunk of a reserved buffer: what would use it is refused (said once, \
                             counted)"
                        );
                    });
                    return None;
                }
            }
        }
        if !r.to_map.is_empty() {
            URGENT.store(true, Ordering::Release);
        }
        Some(Span { sparse: self.clone(), first, last })
    }
}

impl Drop for Sparse {
    /// Its chunks that are not mapped give their pieces back now; those mapped are mapped to
    /// NULL at the next [`send`], and the buffer goes then. (No span of it is left: each holds
    /// it.)
    fn drop(&mut self) {
        let ended = {
            let mut r = registry();
            let Some(entry) = r.buffers.get_mut(&self.id) else { return };
            let before = entry.chunks.len() as u64;
            entry.chunks.retain(|_, k| k.mapped);
            let freed = before - entry.chunks.len() as u64;
            HELD[self.class as usize].fetch_sub(freed * self.chunk, Ordering::Relaxed);
            if entry.chunks.is_empty() {
                RESERVED[self.class as usize].fetch_sub(self.width, Ordering::Relaxed);
                BUFFERS[self.class as usize].fetch_sub(1, Ordering::Relaxed);
                r.buffers.remove(&self.id).map(|e| e.resource)
            } else {
                entry.dead = true;
                r.dead.push(self.id);
                URGENT.store(true, Ordering::Release);
                None
            }
        };
        // (a submission running now may have used it)
        if let Some(resource) = ended {
            crate::host::retire(resource);
        }
    }
}

impl Span {
    /// Its chunks: the buffer's id, the first and the last.
    pub(crate) fn chunks(&self) -> (u64, u32, u32) {
        (self.sparse.id, self.first, self.last)
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        release(&mut registry(), self.sparse.id, self.first, self.last);
    }
}

/// Chunks `first` to `last` of buffer `id` count a user less (under [`SPARSE`]'s lock). One
/// left with none gives its piece back if it is not mapped (nothing on a queue maps it), else
/// stands idle from now.
fn release(r: &mut Registry, id: u64, first: u32, last: u32) {
    let Registry { buffers, to_map, idle, .. } = r;
    let Some(entry) = buffers.get_mut(&id) else { return };
    let now = crate::host::now_us();
    for c in first..=last {
        let Some(k) = entry.chunks.get_mut(&c) else { continue };
        k.users = k.users.saturating_sub(1);
        if k.users > 0 {
            continue;
        }
        if k.mapped {
            k.idle_at = Some(now);
            idle.push_back((now, id, c));
            if let Some(&(front_at, _, _)) = idle.front() {
                NEXT_IDLE_US.store(front_at.saturating_add(IDLE_US), Ordering::Release);
            }
        } else {
            entry.chunks.remove(&c);
            to_map.remove(&(id, c));
            HELD[entry.class as usize].fetch_sub(entry.chunk, Ordering::Relaxed);
        }
    }
}

/// A mapping to send: tiles of `resource` from `tile`, `tiles` of them, to a heap's tiles from
/// the second of `heap`, or to NULL.
struct Op {
    resource: ID3D12Resource,
    tile: u32,
    tiles: u32,
    heap: Option<(ID3D12Heap, u32)>,
}

/// The buffers' queue operations, ahead of the lists of the submission being prepared
/// (`Host::submit`, under the submission lock): every taken chunk mapped; every chunk idle for
/// [`IDLE_US`], and every mapped chunk of a buffer that ended, mapped to NULL, its piece going
/// back once this submission has finished (and an ended buffer with it).
pub(crate) fn send(host: &crate::host::Host) {
    moves(host);
    let urgent = URGENT.load(Ordering::Acquire);
    let now = if urgent {
        crate::host::now_us()
    } else {
        let next = NEXT_IDLE_US.load(Ordering::Acquire);
        if next == u64::MAX {
            return;
        }
        let now = crate::host::now_us();
        #[cfg(all(test, windows))]
        let now = idle_test::NOW.take().unwrap_or(now);
        if now < next {
            return;
        }
        now
    };
    let (mut maps, mut unmaps) = (Vec::new(), Vec::new());
    // Whether a chunk of the pieces' buffers is among those mapped (module comment).
    let mut geometry = false;
    let mut idle_geometry = false;
    let mut back: Vec<crate::heaps::Tiles> = Vec::new();
    let mut ended: Vec<ID3D12Resource> = Vec::new();
    {
        let mut r = registry();
        let Registry { buffers, to_map, idle, dead, .. } = &mut *r;
        for (id, c) in std::mem::take(to_map) {
            let Some(e) = buffers.get_mut(&id) else { continue };
            let Some(k) = e.chunks.get_mut(&c) else { continue };
            if k.mapped {
                continue;
            }
            k.mapped = true;
            geometry |= e.class == Class::Geometry;
            let tiles = (e.chunk / TILE) as u32;
            maps.push(Op {
                resource: e.resource.clone(),
                tile: c * tiles,
                tiles,
                heap: Some((k.tiles.heap().clone(), (k.tiles.at() / TILE) as u32)),
            });
            MAPPED[e.class as usize].fetch_add(1, Ordering::Relaxed);
            MAPS[e.class as usize].fetch_add(1, Ordering::Relaxed);
        }
        while let Some(&(at, id, c)) = idle.front() {
            if at + IDLE_US > now {
                break;
            }
            idle.pop_front();
            let Some(e) = buffers.get_mut(&id).filter(|e| !e.dead) else { continue };
            if !e.chunks.get(&c).is_some_and(|k| k.mapped && k.users == 0 && k.idle_at == Some(at)) {
                continue;
            }
            let Some(k) = e.chunks.remove(&c) else { continue };
            idle_geometry |= e.class == Class::Geometry;
            let tiles = (e.chunk / TILE) as u32;
            unmaps.push(Op { resource: e.resource.clone(), tile: c * tiles, tiles, heap: None });
            back.push(k.tiles);
            let class = e.class as usize;
            MAPPED[class].fetch_sub(1, Ordering::Relaxed);
            UNMAPS[class].fetch_add(1, Ordering::Relaxed);
            HELD[class].fetch_sub(e.chunk, Ordering::Relaxed);
        }
        for id in std::mem::take(dead) {
            let Some(e) = buffers.remove(&id) else { continue };
            let (tiles, class) = ((e.chunk / TILE) as u32, e.class as usize);
            for (c, k) in e.chunks {
                unmaps.push(Op { resource: e.resource.clone(), tile: c * tiles, tiles, heap: None });
                back.push(k.tiles);
                MAPPED[class].fetch_sub(1, Ordering::Relaxed);
                UNMAPS[class].fetch_add(1, Ordering::Relaxed);
                HELD[class].fetch_sub(e.chunk, Ordering::Relaxed);
            }
            RESERVED[class].fetch_sub(e.width, Ordering::Relaxed);
            BUFFERS[class].fetch_sub(1, Ordering::Relaxed);
            ended.push(e.resource);
        }
        URGENT.store(!to_map.is_empty() || !dead.is_empty(), Ordering::Release);
        NEXT_IDLE_US.store(
            idle.front().map_or(u64::MAX, |&(at, _, _)| at.saturating_add(IDLE_US)),
            Ordering::Release,
        );
    }
    if !unmaps.is_empty() {
        host.tiles_send(true, |queue| update(queue, &mut unmaps));
    }
    if !maps.is_empty() {
        host.tiles_send(false, |queue| update(queue, &mut maps));
    }
    if geometry || (idle_geometry && host.tiles_after_copies()) {
        host.geometry_tiles_sent();
    }
    // The buffers before their pieces: no buffer left maps a piece given back.
    if !back.is_empty() || !ended.is_empty() {
        crate::host::retire((ended, back));
    }
}

/// Shiraz 3.3: whether live chunks of the pieces' buffers are moved out of nearly empty heaps
/// ([`moves`]). 3.3 did so in play, its two long logs fell to 3 fps, and 3.4 to 3.9 left them where
/// they are. After 3.9: while a menu stands before a world that isn't drawn ([`world_rests`]), where
/// nothing reads them and a late frame shows nowhere. In a long 3.9 log the heaps held 314 MB of
/// pieces in 718 MB, on a card 1 GB over its budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moves {
    /// `SHIRAZ_GEOMETRY_COMPACT=0`.
    Never,
    InMenus,
    /// `SHIRAZ_GEOMETRY_COMPACT=1`: 3.3's.
    Always,
}

fn moves_when(asked: Option<&str>) -> Moves {
    match asked.map(str::trim) {
        Some("0" | "off") => Moves::Never,
        Some("1" | "on") => Moves::Always,
        _ => Moves::InMenus,
    }
}

fn moves_on() -> Moves {
    static ON: std::sync::OnceLock<Moves> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let when = moves_when(std::env::var("SHIRAZ_GEOMETRY_COMPACT").ok().as_deref());
        tracing::info!(
            ?when,
            "geometry chunks: live ones are moved out of heaps that are at least half empty, so that \
             those heaps can go (SHIRAZ_GEOMETRY_COMPACT=0 never, 1 in play too)"
        );
        when
    })
}

static WORLD_RESTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a menu stands before a world that isn't drawn, as every frame begins (the game's own
/// pause, `shiraz_fixes::settings_pages`).
pub fn world_rests(rests: bool) {
    WORLD_RESTS.store(rests, Ordering::Relaxed);
}

/// Shiraz 3.3: the least free room in the pieces' heaps for chunks to be moved: under it the
/// room is what the heaps keep for the next pieces anyway.
const MOVE_FROM_FREE: u64 = 64 << 20;
/// Shiraz 3.3: the most chunks moved in one submission, and how often a submission moves any.
/// 4 of 256 KiB four times a second is 4 MB a second of copies on the card.
const MOVES_AT_ONCE: usize = 4;
const MOVE_EVERY_MS: u64 = 250;
/// After 3.9: in a menu 8 of them twenty times a second, 40 MB a second: 250 MB of room is had back in some seconds.
const MOVES_AT_ONCE_IN_MENUS: usize = 8;
const MOVE_EVERY_MS_IN_MENUS: u64 = 50;

/// Shiraz 3.3: the moves since the start: chunks and their bytes, and when they were last said.
static MOVED: AtomicU64 = AtomicU64::new(0);
static MOVED_BYTES: AtomicU64 = AtomicU64::new(0);
static MOVES_SAID_MS: AtomicU64 = AtomicU64::new(0);
static NEXT_MOVE_MS: AtomicU64 = AtomicU64::new(0);

/// Shiraz 3.3: a chunk to move and where to.
struct Move {
    resource: ID3D12Resource,
    at: u64,
    len: u64,
    to: ID3D12Resource,
}

/// Shiraz 3.3: live chunks of the pieces' buffers ([`Class::Geometry`]) moved out of heaps that
/// are at least half empty into fuller ones, a few each time (`send`, under the submission lock).
///
/// In the first long 3.2 log the pieces' heaps held 24 MB free at 02:32 and 327 MB in 251 heaps
/// of 4 MB by 03:23, with the card over its budget: the pieces had gone from 937 to about 650 MB
/// held, but each heap kept a chunk or two that is still used, so none could go. A buffer's
/// addresses are its own whatever memory its tiles are mapped to, so a chunk can move without
/// anything that names it knowing: on the graphics queue, behind the copies already sent (the
/// pieces' bytes going up) and behind every compute flight in the air (both as for an unmap,
/// [`crate::host::Host::tiles_send`]), its bytes are copied into its new piece (through a
/// placed buffer there; "the synchronization definition of ExecuteCommandLists is equivalent to
/// an aliasing barrier"), then its tiles are mapped to the new piece, and the copy queue waits
/// for that before any later copy into it ([`crate::host::Host::geometry_tiles_sent`]). The old
/// piece goes back only once this submission has finished (`crate::host::retire`), so what reads
/// the chunk before the mapping changes, on either queue, reads the old piece with the same
/// bytes. A chunk is moved only while it is mapped, used and not waiting to be unmapped, and only
/// into a heap that had less room than its own, so heaps empty and go
/// (`crate::heaps::put_back`). Never a new heap.
fn moves(host: &crate::host::Host) {
    let rests = WORLD_RESTS.load(Ordering::Relaxed);
    let on = match moves_on() {
        Moves::Never => false,
        Moves::InMenus => rests,
        Moves::Always => true,
    };
    if !on || TIER.load(Ordering::Relaxed) < Class::Geometry.tier() {
        return;
    }
    let (at_once, every_ms) = if rests { (MOVES_AT_ONCE_IN_MENUS, MOVE_EVERY_MS_IN_MENUS) } else { (MOVES_AT_ONCE, MOVE_EVERY_MS) };
    let now = crate::host::now_ms();
    if now < NEXT_MOVE_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_MOVE_MS.store(now + every_ms, Ordering::Relaxed);
    let kind = crate::heaps::Kind::CardGeometryTiles;
    let heaps = crate::heaps::free_by_heap(kind);
    let free: u64 = heaps.iter().flatten().map(|&(f, _)| f).sum();
    if free < MOVE_FROM_FREE {
        say_moves(now, free);
        return;
    }
    let free_of = |n: usize| heaps.get(n).copied().flatten();
    let mut chosen: Vec<(u64, u64, u32)> = Vec::new();
    let mut ops = Vec::new();
    let mut copies = Vec::new();
    let mut back: Vec<crate::heaps::Tiles> = Vec::new();
    {
        let mut r = registry();
        let Registry { buffers, to_map, .. } = &mut *r;
        // The chunks in the emptiest heaps first.
        let mut candidates: Vec<(u64, u64, u32)> = Vec::new();
        for (&id, e) in buffers.iter() {
            if e.dead || e.class != Class::Geometry {
                continue;
            }
            for (&c, k) in &e.chunks {
                if !k.mapped || k.users == 0 || k.idle_at.is_some() || to_map.contains(&(id, c)) {
                    continue;
                }
                if k.tiles.kind() != kind {
                    continue;
                }
                let Some((f, size)) = free_of(k.tiles.number()) else { continue };
                if 2 * f >= size && f < size {
                    candidates.push((f, id, c));
                }
            }
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, id, c) in candidates {
            if chosen.len() >= at_once {
                break;
            }
            let Some(e) = buffers.get_mut(&id) else { continue };
            let (len, resource) = (e.chunk, e.resource.clone());
            let Some(k) = e.chunks.get_mut(&c) else { continue };
            let (number, pool) = (k.tiles.number(), e.class.pool());
            // Its heap's room now: earlier moves of this round may have changed it.
            let Some((f, _)) = crate::heaps::free_by_heap(kind).get(number).copied().flatten() else { continue };
            let Some(new) = crate::heaps::tiles_in_fuller(kind, pool, len, f, number) else { break };
            let Some(to) = placed(host, &new, len) else {
                drop(new);
                break;
            };
            let tiles = (len / TILE) as u32;
            ops.push(Op { resource: resource.clone(), tile: c * tiles, tiles, heap: Some((new.heap().clone(), (new.at() / TILE) as u32)) });
            copies.push(Move { resource, at: c as u64 * len, len, to });
            back.push(std::mem::replace(&mut k.tiles, new));
            chosen.push((len, id, c));
        }
    }
    if ops.is_empty() {
        say_moves(now, free);
        return;
    }
    let Some(list) = copy_list(host, &copies) else {
        // Nothing was sent: the chunks keep their new pieces, which still hold none of their
        // bytes, so they are put back where they were. Only a failed list creation comes here.
        let mut r = registry();
        for ((_, id, c), old) in chosen.iter().zip(back.drain(..)) {
            if let Some(k) = r.buffers.get_mut(id).and_then(|e| e.chunks.get_mut(c)) {
                drop(std::mem::replace(&mut k.tiles, old));
            }
        }
        return;
    };
    let lists = [Some(list.1.cast::<ID3D12CommandList>().expect("a graphics command list is a command list"))];
    host.tiles_send(true, |queue| {
        // SAFETY: our queue and a closed list of ours; the copies, then the mappings, in its order.
        unsafe { queue.ExecuteCommandLists(&lists) };
        update(queue, &mut ops);
    });
    host.geometry_tiles_sent();
    let bytes: u64 = chosen.iter().map(|c| c.0).sum();
    MOVED.fetch_add(chosen.len() as u64, Ordering::Relaxed);
    MOVED_BYTES.fetch_add(bytes, Ordering::Relaxed);
    let tos: Vec<ID3D12Resource> = copies.into_iter().map(|m| m.to).collect();
    crate::host::retire((list, lists, tos, back));
    say_moves(now, free);
}

/// Shiraz 3.3: every 30 s with moves since the start, what they gave back.
fn say_moves(now: u64, free: u64) {
    let moved = MOVED.load(Ordering::Relaxed);
    if moved == 0 || now < MOVES_SAID_MS.load(Ordering::Relaxed) + 30_000 {
        return;
    }
    MOVES_SAID_MS.store(now, Ordering::Relaxed);
    let [_, _, _, held, released] = crate::heaps::counts();
    tracing::info!(
        chunks = moved,
        moved_mb = MOVED_BYTES.load(Ordering::Relaxed) >> 20,
        free_in_geometry_heaps_mb = free >> 20,
        heaps_held = held,
        heaps_released_since_start = released,
        "geometry chunks moved out of half-empty heaps since the start (SHIRAZ_GEOMETRY_COMPACT)"
    );
}

/// Shiraz 3.3: a buffer of `len` bytes placed over `tiles`, for a move's copy.
fn placed(host: &crate::host::Host, tiles: &crate::heaps::Tiles, len: u64) -> Option<ID3D12Resource> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: len,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a live heap of buffers and a range of it (whole tiles) no other buffer holds.
    let r = unsafe {
        host.device.CreatePlacedResource(tiles.heap(), tiles.at(), &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made)
    };
    if let Err(e) = r {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!(error = %e, "geometry chunks: a buffer for a move could not be made (said once)"));
        return None;
    }
    made
}

/// Shiraz 3.3: a closed direct list of the moves' copies, with its allocator.
fn copy_list(host: &crate::host::Host, moves: &[Move]) -> Option<(ID3D12CommandAllocator, ID3D12GraphicsCommandList)> {
    // SAFETY: plain creations on our device, then copies between live buffers: a reserved
    // buffer's mapped range (promoted to a copy source) into a buffer placed for it (to a copy
    // destination), both buffers, so their states decay back at the end of the list.
    unsafe {
        let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).ok()?;
        let list: ID3D12GraphicsCommandList =
            host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).ok()?;
        for m in moves {
            list.CopyBufferRegion(&m.to, 0, &m.resource, m.at, m.len);
        }
        list.Close().ok()?;
        Some((allocator, list))
    }
}

/// A coalesced tile run within one `(resource, heap)` `UpdateTileMappings` batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TileRun {
    tile: u32,
    tiles: u32,
    heap_tile: Option<u32>,
}

/// Coalesces adjacent contiguous tile runs sorted by `tile` within one `(resource, heap)` group.
fn coalesce_runs(sorted: impl IntoIterator<Item = TileRun>) -> Vec<TileRun> {
    let mut out: Vec<TileRun> = Vec::new();
    for run in sorted {
        if let Some(prev) = out.last_mut()
            && prev.tile.checked_add(prev.tiles) == Some(run.tile)
            && let Some(merged_tiles) = prev.tiles.checked_add(run.tiles)
        {
            let heap_contiguous = match (prev.heap_tile, run.heap_tile) {
                (None, None) => true,
                (Some(a), Some(b)) => a.checked_add(prev.tiles) == Some(b),
                _ => false,
            };
            if heap_contiguous {
                prev.tiles = merged_tiles;
                continue;
            }
        }
        out.push(run);
    }
    out
}

/// `ops` on `queue`: one `UpdateTileMappings` a buffer and heap (to NULL: a buffer),
/// with contiguous tile runs coalesced into fewer regions/ranges.
fn update(queue: &ID3D12CommandQueue, ops: &mut [Op]) {
    let group_key = |o: &Op| (o.resource.as_raw() as usize, o.heap.as_ref().map_or(0, |h| h.0.as_raw() as usize));
    ops.sort_by_key(|o| (group_key(o), o.tile));
    for group in ops.chunk_by(|a, b| group_key(a) == group_key(b)) {
        let runs = coalesce_runs(group.iter().map(|o| TileRun {
            tile: o.tile,
            tiles: o.tiles,
            heap_tile: o.heap.as_ref().map(|h| h.1),
        }));
        let coords: Vec<D3D12_TILED_RESOURCE_COORDINATE> =
            runs.iter().map(|r| D3D12_TILED_RESOURCE_COORDINATE { X: r.tile, Y: 0, Z: 0, Subresource: 0 }).collect();
        let sizes: Vec<D3D12_TILE_REGION_SIZE> =
            runs.iter().map(|r| D3D12_TILE_REGION_SIZE { NumTiles: r.tiles, UseBox: false.into(), ..Default::default() }).collect();
        let flag = if group[0].heap.is_some() { D3D12_TILE_RANGE_FLAG_NONE } else { D3D12_TILE_RANGE_FLAG_NULL };
        let flags: Vec<D3D12_TILE_RANGE_FLAGS> = vec![flag; runs.len()];
        let offsets: Vec<u32> = runs.iter().map(|r| r.heap_tile.unwrap_or(0)).collect();
        let counts: Vec<u32> = runs.iter().map(|r| r.tiles).collect();
        let n = runs.len() as u32;
        // SAFETY: our queue, a live reserved buffer and heap; arrays of `n` each; the regions lie
        // in the buffer and the heap ranges in the heap (pieces of it).
        unsafe {
            queue.UpdateTileMappings(
                &group[0].resource,
                n,
                Some(coords.as_ptr()),
                Some(sizes.as_ptr()),
                group[0].heap.as_ref().map(|h| &h.0),
                n,
                Some(flags.as_ptr()),
                Some(offsets.as_ptr()),
                Some(counts.as_ptr()),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
    }
}

/// A class's counts for the ray-tracing report.
#[cfg(feature = "diagnostics")]
pub(crate) struct Counts {
    /// The device's tiled resources tier (0: none, or not asked yet).
    pub(crate) tier: i32,
    /// Reserved buffers alive, their bytes, bytes with memory (chunks taken or mapped), chunks
    /// mapped.
    pub(crate) buffers: u64,
    pub(crate) reserved: u64,
    pub(crate) held: u64,
    pub(crate) mapped: u64,
    /// Since the start: buffers made whole in place of reserved ones, spans refused for want
    /// of heap memory.
    pub(crate) whole: u64,
    pub(crate) refused: u64,
    /// Since the last report: chunks mapped, unmapped.
    pub(crate) maps: u64,
    pub(crate) unmaps: u64,
}

/// [`Counts`] of `class` (the report takes those since the last).
#[cfg(feature = "diagnostics")]
pub(crate) fn counts(class: Class) -> Counts {
    let i = class as usize;
    let get = |a: &[AtomicU64; CLASSES]| a[i].load(Ordering::Relaxed);
    Counts {
        tier: TIER.load(Ordering::Relaxed).max(0),
        buffers: get(&BUFFERS),
        reserved: get(&RESERVED),
        held: get(&HELD),
        mapped: get(&MAPPED),
        whole: get(&WHOLE),
        refused: get(&REFUSED),
        maps: MAPS[i].swap(0, Ordering::Relaxed),
        unmaps: UNMAPS[i].swap(0, Ordering::Relaxed),
    }
}

#[cfg(all(test, windows))]
pub(crate) mod idle_test {
    use super::*;
    use crate::host::Host;

    thread_local! {
        pub(super) static NOW: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    }

    pub(crate) fn two_tiles(host: &Host) -> (Arc<Sparse>, Span, Span) {
        assert!(registry().buffers.is_empty(), "run the hardware test in isolation");
        let buffer = Sparse::new(2 * TILE, TILE, D3D12_RESOURCE_STATE_COMMON, Class::Geometry)
            .expect("reserved geometry needs tiled resources tier 2");
        // Seed the two pending chunks from a 4 MiB heap instead of opening
        // the normal 64/128 MiB geometry pool for this tiny fixture.
        {
            let mut r = registry();
            for c in 0..2 {
                let tiles = crate::heaps::tiles(
                    &host.device,
                    crate::heaps::Kind::CardTilesFixed,
                    Class::Geometry.pool(),
                    TILE,
                )
                .expect("back one geometry tile");
                r.buffers.get_mut(&buffer.id).unwrap().chunks.insert(
                    c,
                    Chunk { users: 0, tiles, mapped: false, idle_at: None },
                );
                r.to_map.insert((buffer.id, c));
                HELD[Class::Geometry as usize].fetch_add(TILE, Ordering::Relaxed);
            }
        }
        let first = buffer.span(0, TILE).unwrap();
        let second = buffer.span(TILE, TILE).unwrap();
        send(host);
        (buffer, first, second)
    }

    pub(crate) fn unmap_first(host: &Host, buffer: &Sparse, first: Span) {
        drop(first);
        let deadline = NEXT_IDLE_US.load(Ordering::Acquire);
        {
            let r = registry();
            assert!(!URGENT.load(Ordering::Acquire));
            assert!(r.to_map.is_empty() && r.dead.is_empty());
            assert_eq!(r.idle.len(), 1);
            let (at, id, chunk) = r.idle[0];
            assert_eq!((id, chunk), (buffer.id, 0));
            assert_eq!(deadline, at + IDLE_US);
        }
        // Inject only the next non-urgent send's clock sample on this thread.
        NOW.set(Some(deadline));
        send(host);
        assert_eq!(NOW.take(), None, "missed the idle-only path");
        let r = registry();
        let entry = &r.buffers[&buffer.id];
        assert!(!entry.dead && r.idle.is_empty());
        assert_eq!(entry.chunks.len(), 1);
        assert!(entry.chunks[&1].mapped && entry.chunks[&1].users == 1);
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn pieces_are_moved_in_menus_unless_asked_otherwise() {
        assert_eq!([None, Some(""), Some("0"), Some(" 1 ")].map(super::moves_when), { use super::Moves::*; [InMenus, InMenus, Never, Always] });
    }
    use super::{TileRun, coalesce_runs};

    #[test]
    fn coalesce_contiguous_mapped_and_null_runs() {
        let null_runs = coalesce_runs([
            TileRun { tile: 0, tiles: 16, heap_tile: None },
            TileRun { tile: 16, tiles: 16, heap_tile: None },
            TileRun { tile: 48, tiles: 16, heap_tile: None },
            TileRun { tile: 64, tiles: 16, heap_tile: None },
        ]);
        assert_eq!(
            null_runs,
            vec![
                TileRun { tile: 0, tiles: 32, heap_tile: None },
                TileRun { tile: 48, tiles: 32, heap_tile: None },
            ]
        );

        let mapped_runs = coalesce_runs([
            TileRun { tile: 0, tiles: 16, heap_tile: Some(100) },
            TileRun { tile: 16, tiles: 16, heap_tile: Some(116) },
            // Resource contiguous, heap NOT contiguous -> must NOT merge
            TileRun { tile: 32, tiles: 16, heap_tile: Some(200) },
            TileRun { tile: 48, tiles: 16, heap_tile: Some(216) },
        ]);
        assert_eq!(
            mapped_runs,
            vec![
                TileRun { tile: 0, tiles: 32, heap_tile: Some(100) },
                TileRun { tile: 32, tiles: 32, heap_tile: Some(200) },
            ]
        );
    }
}
