//! The title's alias pool on the host: its resources' host copies share
//! memory where the title has them share physical pages.
//!
//! The title's render targets, the other textures its passes write and its
//! pass-lifetime buffers lie in one reservation, the alias pool, whose
//! address pages show few physical pages: resources whose passes do not
//! overlap are given the same pages.
//! A drive as a Series S had 1,739 MiB of addresses over 360 MiB of pages.
//! A host copy of memory of its own for each resource holds what the
//! addresses come to, not what the pages do: 1,072 MiB for the 530
//! resources used in one run, 1,645 for all 644.
//!
//! Here the pool's resources are placed in one heap, and two of them
//! overlap in it only if the title has them share a physical page. That
//! restriction is what makes the title's own records enough: the title
//! takes a resource into use by a barrier from the undefined layout, with
//! the discard flag or a clear behind it for a texture, and at that barrier
//! puts every resource that shares a page with it back to undefined
//! (`crate::barriers` passes them unchanged), which is what D3D12 asks of
//! resources that share memory. Two resources the title does not have
//! share get no such barriers between them, however far apart their passes
//! are, so they never overlap here. The title's pages cannot be followed
//! page by page: it gives a resource pages that are not next to each
//! other, and a placed resource is one range of its heap. So the layer
//! packs them itself under the restriction, which came to 387 MiB for
//! those 530 resources and 476 for the 644.
//!
//! **Tiled.** A placed resource is one range of its heap, so the packing
//! above held 476-499 MB for 272 MB of the title's pages. Where the host
//! has one heap for any resource and tiled resources of the second tier,
//! the copies are reserved instead and their 64 KiB tiles mapped to the
//! heap's tiles as the title maps its pages ([`tile_layout`], [`map`]):
//! a heap tile for each of the title's pages, each copy's tiles over its
//! pages in address order. The restriction holds tile by tile: a heap tile
//! holds only members that share a page with each other. A copy larger
//! than the title's (a depth and stencil format of 8 bytes for the
//! console's 5) takes tiles past its pages wherever every member there
//! shares with it; what the host refuses to reserve (depth and stencil) is
//! placed whole in the same heap, over the pages of its own. The mappings
//! go to the graphics queue ahead of the next submission's lists
//! ([`send`]). A drive as a Series S: 389 MB for the 644 resources.
//! (larpcity/larp#5693).
//!
//! **The members** are the title's objects at addresses in the pool
//! ([`member`], at `crate::resource` `create_at_address`; [`gone`] at their
//! end). The title places the pool and creates every object of it before
//! any is used, at start-up and again at a frame reset, where it frees the
//! reservation and takes a new one.
//!
//! **The layout** of a reservation is made at the first host copy asked
//! for in it ([`texture`], [`buffer`]): each member's size and alignment
//! from the device, the physical pages under it from `larp_hle`
//! (`crate::regions::pool_pages`), the members packed largest first at the
//! lowest offset where everything they would overlap shares a page with
//! them, and a heap of what that comes to. A host whose heaps hold one kind
//! of resource gets a heap for targets, one for other textures and one for
//! buffers. A member made after the layout, or whose description is not
//! the one laid out, gets memory of its own as before (counted).
//!
//! A placed resource holds its heap (private data), so a layout whose
//! reservation the title freed is dropped here and its heap goes with the
//! last resource in it.
//!
//! Sharing is for a card that has no room for a host copy each
//! (`crate::cardmem::share_pool`); with room, nothing here is used.
//! Even when sharing, the previous scene colour sampled by water gets
//! disjoint memory by default where the budget permits ([`AliasPolicy`]).
//!
//! Lock order: [`STATE`] is taken under a texture's own lock
//! (`crate::resource` `hosted`); a buffer's copy asks for its place with no
//! lock of `crate::shadow`'s held. Under it only the reservations' lock
//! (`crate::regions`) is taken, and `larp_hle`'s table of pages is
//! asked without waiting for it. A place is fixed per member and nothing
//! is reserved by asking: a copy made and let go unused (another thread's
//! was stored first) leaves nothing behind.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS, D3D12_FEATURE_DATA_D3D12_OPTIONS, D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESIDENCY_PRIORITY, D3D12_RESIDENCY_PRIORITY_HIGH, D3D12_RESIDENCY_PRIORITY_LOW,
    D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_DIMENSION_TEXTURE3D, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_HEAP_TIER_2, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
    D3D12_TILE_MAPPING_FLAG_NONE, D3D12_TILE_REGION_SIZE, D3D12_TILED_RESOURCE_COORDINATE,
    D3D12_TILED_RESOURCES_TIER_2, D3D12_TILED_RESOURCES_TIER_3, ID3D12Device1, ID3D12CommandQueue, ID3D12Heap, ID3D12Pageable, ID3D12Resource,
};
use windows::core::Interface;

use crate::poolpieces::{self, Cut, Group};

const PAGE: usize = 64 << 10;

/// A title object at an address of the pool.
struct Member {
    /// The object (several may be made at one address; the last is the
    /// member).
    object: usize,
    placement: u64,
    /// The end of its title memory.
    end: usize,
    /// Its host copy's description (a buffer's: its bytes on 64 KiB), and
    /// the formats a texture's host copy is made castable to
    /// (`crate::formatviews::casts_for`).
    desc: D3D12_RESOURCE_DESC,
    casts: Box<[u32]>,
}

/// Where a member's host copy lies.
struct Place {
    heap: usize,
    offset: u64,
    desc: D3D12_RESOURCE_DESC,
    /// In a layout of tiles: the heap tile of each of its tiles.
    tiles: Option<Arc<[u32]>>,
}

/// Where a host copy goes ([`texture`], [`buffer_where`]): placed in a heap at an
/// offset, or reserved with its tiles mapped to the heap's tiles named
/// ([`map`]) (larpcity/larp#5693).
pub(crate) enum Where {
    Placed(ID3D12Heap, u64, Under),
    Tiled(Arc<Cut>, Arc<[u32]>),
}

/// The pieces a host copy lies on (`crate::poolpieces`; Shiraz 4.1), a bit each.
#[derive(Clone, Default)]
pub(crate) struct Under(pub(crate) Option<(Arc<Group>, u64)>);

/// The heap of the layout before, for the next one (Shiraz 3.9, after Beer 0.15.6's `poolheap.rs`, `State::take_spare`
/// and `short_spare`; GPL-3.0-or-later, https://git.gtahub.st/Beer-XOF/Beer).
///
/// The title places its pool again at a frame reset (the upscaler or its mode changed). A second heap made then beside the
/// old one does not fit on a full card: Windows makes room among what every frame needs, and leaves it so. The first 3.8
/// log went from 9.4 to 6.2 fps that way, Beer's authors had three runs that ended at 1.4 to 1.9. So the new layout goes
/// into the heap that is there: what is placed in it lies over the old layout's resources, as members of one layout lie
/// over each other, and the title has given those up. Asked first: that the card is through with everything sent so far.
/// Unlike there, the heap is then filled with zeros, as a new one comes, and where the card is still busy it is waited for
/// a moment. `SHIRAZ_ALIAS_REUSE_HEAP=0`: a new heap each time, as before.
#[derive(Default)]
struct Spare(Vec<ID3D12Heap>);

/// How long a new layout waits for the card to be through with what was sent before it.
const IDLE_MS: u64 = 400;

impl Spare {
    /// The layout `old` goes: its heap is kept for the next one, if it has one heap (of any kind of resource), or its pieces.
    fn keep(&mut self, old: &mut Layout) {
        if !reuse_heap() || !(old.cut.heaps.len() == 1 || old.cut.group.is_some()) {
            return;
        }
        // SAFETY: plain queries on live heaps.
        let bytes = |heaps: &[ID3D12Heap]| heaps.iter().map(|heap| unsafe { heap.GetDesc() }.SizeInBytes).sum::<u64>();
        // (Two reservations are not seen in the title; the larger heap then.)
        if bytes(&self.0) < bytes(&old.cut.heaps) {
            self.leave();
            self.0.clone_from(&old.cut.heaps);
            old.kept = true;
        }
    }

    /// No layout takes it: it goes with the last resource placed in it.
    fn leave(&mut self) {
        self.0.drain(..).for_each(|heap| first_to_go(&heap));
    }

    /// The heap for a layout that asks for `desc`, and its size: one that is big enough, or, where the card has no room
    /// for a new one (`tight`), one that holds enough of the layout (`left_out`: the bytes of the members beyond a size).
    fn take(&mut self, host: &crate::host::Host, desc: &D3D12_HEAP_DESC, tight: bool, left_out: impl Fn(u64) -> u64) -> Option<(ID3D12Heap, u64)> {
        let [old] = &self.0[..] else { return None };
        // SAFETY: a plain query on a live heap.
        let has = unsafe { old.GetDesc() };
        let same = has.Flags == desc.Flags && has.Alignment >= desc.Alignment && desc.Flags == D3D12_HEAP_FLAG_NONE;
        if !same || !worth_taking(has.SizeInBytes, desc.SizeInBytes, tight, left_out) {
            return None;
        }
        let began = std::time::Instant::now();
        if !crate::host::idle_within(std::time::Duration::from_millis(IDLE_MS)) {
            tracing::info!("alias pool: the old heap is not taken over: the card is not through with what was sent before");
            return None;
        }
        let idle_ms = began.elapsed().as_millis() as u64;
        if !host.zero_heap(old, has.SizeInBytes) {
            tracing::warn!("alias pool: the old heap is not taken over: it could not be emptied");
            return None;
        }
        tracing::info!(
            heap_mb = has.SizeInBytes >> 20,
            needed_mb = desc.SizeInBytes >> 20,
            idle_ms,
            emptied_ms = began.elapsed().as_millis() as u64 - idle_ms,
            "alias pool: the new layout is placed in the old one's heap, no second heap is made (after Beer; \
             SHIRAZ_ALIAS_REUSE_HEAP=0 makes one)"
        );
        self.0.pop().map(|heap| (heap, has.SizeInBytes))
    }

    /// The same for a layout in pieces that need so many bytes each: old ones that fit, emptied. The others go, before new ones are made.
    fn take_pieces(&mut self, host: &crate::host::Host, needs: &[u64], alignment: u64) -> Vec<Option<ID3D12Heap>> {
        let mut out: Vec<Option<ID3D12Heap>> = vec![None; needs.len()];
        if self.0.is_empty() {
            return out;
        }
        // SAFETY: plain queries on live heaps.
        let descs: Vec<D3D12_HEAP_DESC> = self.0.iter().map(|heap| unsafe { heap.GetDesc() }).collect();
        let old: Vec<u64> = descs.iter().map(|d| if d.Flags == D3D12_HEAP_FLAG_NONE && d.Alignment >= alignment { d.SizeInBytes } else { 0 }).collect();
        let which = poolpieces::taken(&old, needs);
        let began = std::time::Instant::now();
        if which.iter().any(Option::is_some) && crate::host::idle_within(std::time::Duration::from_millis(IDLE_MS)) {
            for (out, at) in out.iter_mut().zip(which) {
                *out = at.map(|at| (&self.0[at], old[at])).filter(|&(heap, bytes)| host.zero_heap(heap, bytes)).map(|(heap, _)| heap.clone());
            }
            tracing::info!(
                pieces = needs.len(),
                taken = out.iter().flatten().count(),
                ms = began.elapsed().as_millis() as u64,
                "alias pool: the new layout goes into the old one's pieces where they fit (SHIRAZ_ALIAS_REUSE_HEAP=0 makes new ones)"
            );
        }
        self.0.retain(|heap| !out.iter().flatten().any(|taken| taken == heap));
        self.leave();
        out
    }
}

/// Whether a layout that needs `needs` bytes goes into an old heap of `has`: not into one far too big for good (up to twice
/// the size where a new one does not fit), and into one too small only on a full card, as long as what is left out, which
/// then gets memory of its own, is less than a new heap.
fn worth_taking(has: u64, needs: u64, tight: bool, left_out: impl Fn(u64) -> u64) -> bool {
    if has >= needs {
        has <= needs.saturating_add(needs / if tight { 1 } else { 4 })
    } else {
        tight && left_out(has) < needs
    }
}

/// Whether a member at `offset` with `size` bytes, or on `tiles` of the heap, lies whole in its first `room` bytes.
fn lies_within(room: u64, offset: u64, size: u64, tiles: Option<&[u32]>) -> bool {
    match tiles {
        Some(tiles) => tiles.iter().all(|&tile| (u64::from(tile) + 1) * PAGE as u64 <= room),
        None => offset.saturating_add(size) <= room,
    }
}

/// `SHIRAZ_ALIAS_REUSE_HEAP`, on unless `0`.
fn reuse_heap() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("SHIRAZ_ALIAS_REUSE_HEAP").is_ok_and(|v| v.trim() == "0"))
}

/// A reservation's layout.
struct Layout {
    range: (usize, usize),
    /// Which placement of the pool it is of
    /// (`crate::regions::pool_placements`).
    placement: u64,
    cut: Arc<Cut>,
    /// Its heaps wait for the next layout ([`Spare`]).
    kept: bool,
    places: HashMap<usize, Place>,
    /// Object-view keys (index AND generation), never host pointers or COM
    /// references. The layout and its heaps can still drop immediately.
    released: Vec<u64>,
}

/// After VODKA 0.9.1 7ace602e (skuzadev, GPL-3.0): a layout's heaps lose their HIGH
/// residency priority when the layout is retired (a frame reset lays the pool out again).
/// Lists and title objects of the old placement can keep its heaps for a while (2.8 log4:
/// 861 MB held beside the new 789 MB pool for up to two minutes); at HIGH they outranked
/// the live pool and every other heap when Windows chose what to move to the PC's memory.
/// VODKA lowers them outside its layout lock; here the layout drops in `place` under
/// `STATE`, which only adds the driver's priority call there, once a reset.
/// Shiraz 3.9: to LOW, where VODKA has NORMAL. Nothing reads the old pool any more, but it was
/// in use a moment ago, so at NORMAL Windows moved the textures of the frame off the card before
/// it to make room for the new pool, and they stayed away (first 3.8 log: 9.4 -> 6.2 fps for good
/// after the upscaler's mode changed). At LOW it is the first to go.
impl Drop for Layout {
    fn drop(&mut self) {
        if let Some(group) = &self.cut.group {
            group.ends();
        }
        if !self.kept {
            self.cut.heaps.iter().for_each(first_to_go);
        }
    }
}

/// Nothing uses `heap` any more ([`Layout`]'s end): the first to leave a full card.
fn first_to_go(heap: &ID3D12Heap) {
    if !alias_pool_high() {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    let Ok(dev1) = host.device.cast::<ID3D12Device1>() else { return };
    if let Ok(pageable) = heap.cast::<ID3D12Pageable>() {
        let objects = [Some(pageable)];
        let priorities = [D3D12_RESIDENCY_PRIORITY_LOW];
        // SAFETY: one live heap's pageable and a matching priority.
        let _ = unsafe { dev1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::info!("alias pool: a replaced layout's heaps are the first to leave a full card (LOW residency priority; after VODKA 0.9.1)"));
}

#[derive(Default)]
struct State {
    /// By address.
    members: BTreeMap<usize, Member>,
    layouts: Vec<Layout>,
    /// Reservations (with their placement) no heap could be made for: not
    /// tried again.
    refused: Vec<(usize, usize, u64)>,
    reset: ResetViews,
    spare: Spare,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keys from superseded placements only. As in slotfree, allow three submit
/// frames for lists recorded before a reset to reach the queues. The host
/// must still drain those queues before changing any shader-visible slot.
#[derive(Default)]
struct ResetViews {
    after: u64,
    keys: HashSet<u64>,
}

impl ResetViews {
    fn add(&mut self, layout: &mut Layout, placement: u64, frame: u64) {
        if layout.placement < placement && !layout.released.is_empty() {
            self.keys.extend(layout.released.drain(..));
            // Rapid successive resets share a pass after the last one's grace period.
            self.after = self.after.max(frame.saturating_add(3));
        }
    }

    /// Keys of a replaced placement's object let go of after its layout
    /// went (Shiraz): cleared at the next reset pass, after the same grace.
    fn add_late(&mut self, keys: Vec<u64>, frame: u64) {
        if keys.is_empty() {
            return;
        }
        self.keys.extend(keys);
        self.after = self.after.max(frame.saturating_add(3));
    }

    fn take(&mut self, frame: u64, (started, finished): (u64, u64)) -> Option<HashSet<u64>> {
        if self.keys.is_empty() || frame < self.after || started != finished {
            return None;
        }
        Some(std::mem::take(self).keys)
    }
}

/// Fast negative check at each submission. Only written under STATE.
static RESET_AFTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn reset_due() -> bool {
    let after = RESET_AFTER.load(Acquire);
    after != 0 && crate::frame::current() >= after
}

/// Under the submission lock after settling. Another reset may have
/// extended the wait since reset_due, so recheck while taking the keys.
pub(crate) fn reset_views() -> Option<HashSet<u64>> {
    let mut g = state();
    let keys = g.as_mut()?.reset.take(crate::frame::current(), crate::host::submissions())?;
    RESET_AFTER.store(0, Release);
    Some(keys)
}

// Since the start.
const LAID_OUT: usize = 0;
const PLACED_TEXTURES: usize = 1;
const PLACED_BUFFERS: usize = 2;
/// A host copy asked for at a pool address that the layout does not have
/// (made after it), and one whose description is not the one laid out.
const LATE: usize = 3;
const UNLIKE: usize = 4;
/// The pages could not be asked without waiting; a heap was refused; a
/// placement was refused (the caller then makes the copy on its own).
const BUSY: usize = 5;
const NO_HEAP: usize = 6;
const REFUSED: usize = 7;
/// A reserved copy with more tiles than laid out (or that could not hold
/// its heap): made on its own.
const MORE_TILES: usize = 8;
const COUNTS: usize = 9;
static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// Of the layout made last: members, the bytes of a host copy each, the
/// heaps' bytes.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The title made `object`, of host description `desc`, at `[address,
/// end)` (a buffer's: its bytes on 64 KiB): a member, if the address is in
/// the pool.
/// `casts`: the formats a texture's host copy is made castable to.
pub(crate) fn member(object: usize, address: usize, end: usize, desc: D3D12_RESOURCE_DESC, casts: Box<[u32]>) {
    if crate::regions::pool_range_of(address).is_none() {
        return;
    }
    let placement = crate::regions::pool_placements();
    state().get_or_insert_with(State::default).members.insert(address, Member { object, placement, end, desc, casts });
}

/// `object` at `address` ended.
pub(crate) fn gone(object: usize, address: usize) {
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    let Some(member) = s.members.get(&address).filter(|m| m.object == object) else { return };
    let placement = member.placement;
    s.members.remove(&address);
    let matches = |l: &Layout| l.placement == placement && l.places.contains_key(&address);
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // Shiraz: a member of a placement the title has since replaced. Its
    // layout went when the new one was made, so where the title lets go of
    // its old objects after the new pool's first host copy, their views
    // were never cleared: a title slot the title does not write again kept
    // its host copy, and that copy its whole heap (about 1 GB a mode change
    // of the upscaler, seen as the AliasPool count climbing to 4 GB).
    let replaced = superseded_member(placement, crate::regions::pool_placements(), late_views_on());
    if !(s.layouts.iter().any(matches) || replaced) || !*ON.get_or_init(|| crate::enabled_by_default("LARP_ALIAS_LET_GO")) {
        return;
    }
    // Resource::drop calls us just before descriptor::forget invalidates
    // the object's views. Never take the view table lock under STATE.
    drop(g);
    let keys = crate::descriptor::pool_view_keys(object);
    if keys.is_empty() {
        return;
    }
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    if let Some(layout) = s.layouts.iter_mut().find(|l| matches(l)) {
        layout.released.extend(keys);
    } else if replaced {
        LATE_VIEWS.fetch_add(keys.len() as u64, Relaxed);
        s.reset.add_late(keys, crate::frame::current());
        RESET_AFTER.store(s.reset.after, Release);
    }
}

/// Shiraz 2.9, with the card memory summary: the title's objects of
/// replaced placements of the pool still alive, and the bytes of title
/// memory they span. A replaced placement's heaps stay while any host copy
/// placed in them does (2.8 log4: the AliasPool count went 861 -> 1650 MB
/// after two TAA changes, each a frame reset that lays the pool out again,
/// 789 MB each time), so these name what holds them. Said when there are
/// any, and when the count changes.
pub(crate) fn held_line() {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let current = crate::regions::pool_placements();
    let (n, bytes, oldest, sample) = {
        let g = state();
        let Some(s) = g.as_ref() else { return };
        let old: Vec<(&usize, &Member)> = s.members.iter().filter(|(_, m)| m.placement < current).collect();
        let bytes: u64 = old.iter().map(|(a, m)| (m.end.saturating_sub(**a)) as u64).sum();
        let oldest = old.iter().map(|(_, m)| m.placement).min();
        let sample: Vec<String> = old
            .iter()
            .take(6)
            .map(|(a, m)| {
                format!("{:#x} {}x{} format {} placement {}", a, m.desc.Width, m.desc.Height, m.desc.Format.0, m.placement)
            })
            .collect();
        (old.len() as u64, bytes, oldest, sample)
    };
    let before = SAID.swap(n, Relaxed);
    if n == 0 && before == 0 {
        return;
    }
    tracing::info!(
        objects = n,
        title_mb = bytes >> 20,
        placement_now = current,
        oldest_placement = oldest,
        first = %sample.join("; "),
        "alias pool: title objects of replaced placements still alive (a host copy of one placed in its placement's heaps keeps those heaps)"
    );
}

/// `SHIRAZ_ALIAS_LATE_VIEWS=0` leaves the views of objects let go after
/// their placement was replaced as they were (2.1 and before).
fn late_views_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = late_views_asked(std::env::var("SHIRAZ_ALIAS_LATE_VIEWS").ok().as_deref());
        tracing::info!(on, "alias pool: views of objects the title lets go of after a frame reset are cleared too (SHIRAZ_ALIAS_LATE_VIEWS=0 turns this off)");
        on
    })
}

fn late_views_asked(value: Option<&str>) -> bool {
    value.map(str::trim) != Some("0")
}

/// Whether a member of `placement` let go of when the pool is at
/// `current` belongs to a placement the title has replaced.
fn superseded_member(placement: u64, current: u64, on: bool) -> bool {
    on && placement < current
}

/// Views of replaced placements' objects sent to be cleared by [`gone`]
/// after their layout had gone (Shiraz).
static LATE_VIEWS: AtomicU64 = AtomicU64::new(0);

/// [`LATE_VIEWS`] so far.
pub(crate) fn late_views() -> u64 {
    LATE_VIEWS.load(Relaxed)
}

/// Where the host copy of the texture at `address`, of host description
/// `desc`, goes: placed in a heap or reserved with its tiles mapped
/// (larpcity/larp#5693). `None`: it is made with memory of its own.
pub(crate) fn texture(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<Where> {
    let found = place(address, desc);
    if found.is_some() {
        COUNT[PLACED_TEXTURES].fetch_add(1, Relaxed);
    }
    found
}

/// As [`texture`], for the host copy of the buffer at `address` of `size`
/// bytes (on 64 KiB) (larpcity/larp#5693).
pub(crate) fn buffer_where(address: usize, size: u64) -> Option<Where> {
    let found = place(address, &buffer_desc(size));
    if found.is_some() {
        COUNT[PLACED_BUFFERS].fetch_add(1, Relaxed);
    }
    found
}

/// A placement the host refused: the caller made the copy on its own.
pub(crate) fn refused() {
    COUNT[REFUSED].fetch_add(1, Relaxed);
}

/// The private data a resource placed in the pool's heap holds it by
/// ([`hold`]). {8E0B2F64-6C1D-4E57-9A33-51D0C7A4E2B9}
const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x8e0b2f64_6c1d_4e57_9a33_51d0c7a4e2b9);

/// Whether `resource` was placed in the alias pool's heap ([`hold`]), so
/// shares its memory with other members. Ported from LarpCity larp
/// `3f516a15` (GPL-3.0).
pub(crate) fn pooled(resource: &ID3D12Resource) -> bool {
    let mut size = 0u32;
    // SAFETY: a plain query on a live object; no data is asked for, only its size.
    let asked = unsafe { resource.GetPrivateData(&KEY, &mut size, None) };
    held(&asked, size)
}

/// Whether a size query of [`KEY`] that answered `asked` with `size` found
/// the data: with no buffer the runtime may answer S_OK or
/// DXGI_ERROR_MORE_DATA, each with the size.
fn held(asked: &windows::core::Result<()>, size: u32) -> bool {
    size != 0 && asked.as_ref().map_or_else(|e| e.code() == windows::Win32::Graphics::Dxgi::DXGI_ERROR_MORE_DATA, |()| true)
}

/// `resource`, placed in `heap`, holds it until the host destroys it.
/// `false` where it cannot be made to (said once): the caller lets the
/// resource go and makes the copy on its own.
pub(crate) fn hold(resource: &ID3D12Resource, heap: &ID3D12Heap) -> bool {
    hold_as(resource, heap, 0)
}

/// Which pieces the resources made lately lie on, until whoever keeps them asks ([`pieces_under`]).
static LIES_ON: Mutex<Vec<(usize, Under)>> = Mutex::new(Vec::new());

/// `resource`, a texture's or buffer's host copy in the pool, lies on these pieces.
fn lies_on(resource: &ID3D12Resource, under: &Under) {
    if under.0.is_none() {
        return;
    }
    let mut all = LIES_ON.lock().unwrap_or_else(|e| e.into_inner());
    let at = resource.as_raw() as usize;
    all.retain(|entry| entry.0 != at);
    // (Buffers do not ask, nor does a texture that was let go at once.)
    if all.len() >= 256 {
        all.remove(0);
    }
    all.push((at, under.clone()));
}

/// The pieces a texture made a moment ago lies on, once.
pub(crate) fn pieces_under(resource: &ID3D12Resource) -> Option<(Arc<Group>, u64)> {
    let mut all = LIES_ON.lock().unwrap_or_else(|e| e.into_inner());
    let at = all.iter().position(|entry| entry.0 == resource.as_raw() as usize)?;
    all.swap_remove(at).1.0
}

/// [`hold`], for one placed on these pieces.
pub(crate) fn hold_placed(resource: &ID3D12Resource, heap: &ID3D12Heap, under: &Under) -> bool {
    lies_on(resource, under);
    hold(resource, heap)
}

/// The same for the `n`th heap that one resource holds. (By the first of them it is known as the pool's: [`pooled`].)
fn hold_as(resource: &ID3D12Resource, heap: &ID3D12Heap, n: u128) -> bool {
    let key = windows::core::GUID::from_u128(KEY.to_u128() ^ n << 32);
    // SAFETY: a plain call on a live object; the host takes a reference of
    // its own to the heap and releases it when it destroys the resource.
    match unsafe { resource.SetPrivateDataInterface(&key, heap) } {
        Ok(()) => true,
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "alias pool: a resource placed in its heap could not be made to hold the heap: made on its own (said once)"));
            false
        }
    }
}

/// The description of a host buffer of `size` bytes, as
/// `Host::uav_buffer_from` makes it.
pub(crate) fn buffer_desc(size: u64) -> D3D12_RESOURCE_DESC {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

fn same(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    (a.Dimension, a.Width, a.Height, a.DepthOrArraySize, a.MipLevels, a.Format, a.SampleDesc.Count, a.SampleDesc.Quality, a.Flags)
        == (b.Dimension, b.Width, b.Height, b.DepthOrArraySize, b.MipLevels, b.Format, b.SampleDesc.Count, b.SampleDesc.Quality, b.Flags)
}

fn place(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<Where> {
    let range = crate::regions::pool_range_of(address)?;
    if !crate::cardmem::share_pool() {
        return None;
    }
    let placement = crate::regions::pool_placements();
    let mut g = state();
    let s = g.as_mut()?;
    if !s.layouts.iter().any(|l| l.range == range && l.placement == placement) {
        // The layouts of placements before this one go, and of reservations
        // the title freed: their heaps stay with what is still placed in
        // them.
        let live = crate::regions::pool_ranges();
        let frame = crate::frame::current();
        s.layouts.retain_mut(|l| {
            s.reset.add(l, placement, frame);
            let stays = l.placement == placement && live.contains(&l.range);
            if !stays {
                s.spare.keep(l);
            }
            stays
        });
        RESET_AFTER.store(s.reset.after, Release);
        s.refused.retain(|r| r.2 == placement && live.contains(&(r.0, r.1)));
        if s.refused.contains(&(range.0, range.1, placement)) {
            return None;
        }
        match lay_out(&s.members, range, placement, &mut s.spare) {
            Ok(layout) => {
                s.spare.leave();
                s.layouts.push(layout);
            }
            Err(Why::Busy) => {
                COUNT[BUSY].fetch_add(1, Relaxed);
                return None;
            }
            Err(Why::NoHeap) => {
                COUNT[NO_HEAP].fetch_add(1, Relaxed);
                s.spare.leave();
                s.refused.push((range.0, range.1, placement));
                return None;
            }
            Err(Why::Dry(_)) => {
                COUNT[BUSY].fetch_add(1, Relaxed);
                return None;
            }
        }
    }
    let layout = s.layouts.iter().find(|l| l.range == range && l.placement == placement)?;
    let Some(place) = layout.places.get(&address) else {
        COUNT[LATE].fetch_add(1, Relaxed);
        return None;
    };
    if !same(&place.desc, desc) {
        COUNT[UNLIKE].fetch_add(1, Relaxed);
        return None;
    }
    Some(match &place.tiles {
        Some(tiles) => Where::Tiled(layout.cut.clone(), tiles.clone()),
        None => {
            let under = Under(layout.cut.group.as_ref().map(|group| (group.clone(), 1 << place.heap)));
            Where::Placed(layout.cut.heaps[place.heap].clone(), place.offset, under)
        }
    })
}

/// The bytes a reserved texture of `desc` takes in tiles (as the host lays
/// it out in 64 KiB tiles of undefined swizzle).
fn tiled_size(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC) -> Option<u64> {
    let desc = reserved_desc(desc);
    // SAFETY: a plain query on a live device.
    let info = unsafe { host.device.GetResourceAllocationInfo(0, &[desc]) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some(info.SizeInBytes)
}

/// `desc` as a reserved resource is made: a texture in 64 KiB tiles.
pub(crate) fn reserved_desc(desc: &D3D12_RESOURCE_DESC) -> D3D12_RESOURCE_DESC {
    let mut desc = *desc;
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER {
        desc.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE;
    }
    desc.Alignment = 0;
    desc
}

/// Mappings to send ahead of the next submission's lists ([`send`]): each
/// resource, the layout's heaps, what of them its tiles go to in order, a call for
/// each heap, and its tiles.
struct Mapping {
    resource: ID3D12Resource,
    cut: Arc<Cut>,
    runs: Vec<poolpieces::Runs>,
    tiles: u32,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Mapping {}

static MAPPINGS: Mutex<Vec<Mapping>> = Mutex::new(Vec::new());
static MAPPINGS_DUE: AtomicBool = AtomicBool::new(false);

/// Reserved `resource` ([`Where::Tiled`]) gets its tiles mapped to the tiles of the
/// layout's heaps that `tiles` names, on the graphics queue ahead of the next
/// submission's lists ([`send`]), and holds those heaps ([`hold`]). `false`
/// where it has more tiles than laid out, or cannot hold the heap: the
/// caller lets it go and makes the copy on its own.
pub(crate) fn map(resource: &ID3D12Resource, cut: &Arc<Cut>, tiles: &[u32]) -> bool {
    let Some(host) = crate::host::host() else { return false };
    let mut count = 0u32;
    // SAFETY: a plain query on a live reserved resource; only the count is
    // asked for.
    unsafe { host.device.GetResourceTiling(resource, Some(&mut count), None, None, None, 0, std::ptr::null_mut()) };
    let its = tiles.get(..count as usize).unwrap_or_default();
    let runs = poolpieces::runs(&cut.starts, its);
    if count == 0 || its.is_empty() || !runs.iter().enumerate().all(|(n, r)| hold_as(resource, &cut.heaps[r.piece], n as u128)) {
        COUNT[MORE_TILES].fetch_add(1, Relaxed);
        return false;
    }
    if let Some(group) = &cut.group {
        lies_on(resource, &Under(Some((group.clone(), poolpieces::pieces_of(&cut.starts, its.iter().copied())))));
    }
    let mapping = Mapping { resource: resource.clone(), cut: cut.clone(), runs, tiles: count };
    MAPPINGS.lock().unwrap_or_else(|e| e.into_inner()).push(mapping);
    MAPPINGS_DUE.store(true, Release);
    true
}

/// The mappings made since the last submission ([`map`]), on the graphics
/// queue ahead of this one's lists (`Host::submit`, as `crate::sparse`'s):
/// new mappings, which nothing sent before reaches.
pub(crate) fn send(host: &crate::host::Host) {
    if !MAPPINGS_DUE.swap(false, Acquire) {
        return;
    }
    let mappings = std::mem::take(&mut *MAPPINGS.lock().unwrap_or_else(|e| e.into_inner()));
    if mappings.is_empty() {
        return;
    }
    host.tiles_send(false, |queue| {
        for m in &mappings {
            // SAFETY: our queue, a live reserved resource and heaps; the runs are of as many tiles, inside the heaps (laid out so).
            unsafe { map_on(queue, &m.resource, &m.cut.heaps, &m.runs, m.tiles) };
        }
    });
    // Signal `tiles_fence` on the graphics queue after all alias-pool tile
    // mappings so the copy queue (`Host::copies_behind_tiles` in `small_send`)
    // waits for both the tile mappings and any earlier graphics flights using
    // those physical tiles before copying into a newly mapped tiled buffer.
    host.geometry_tiles_sent();
}

/// Maps all `tiles` of a reserved resource, in its tile order, a call for each heap that has some of them.
///
/// # Safety
/// Live objects of one device; each of `runs` goes over that many tiles, and what it maps lies inside its heap.
pub(crate) unsafe fn map_on(queue: &ID3D12CommandQueue, resource: &ID3D12Resource, heaps: &[ID3D12Heap], runs: &[poolpieces::Runs], tiles: u32) {
    let first = [D3D12_TILED_RESOURCE_COORDINATE::default()];
    let size = [D3D12_TILE_REGION_SIZE { NumTiles: tiles, UseBox: false.into(), ..Default::default() }];
    for r in runs {
        // SAFETY: by contract; one region of every tile, and ranges as many as their arrays, which live for the call.
        unsafe {
            queue.UpdateTileMappings(
                resource,
                1,
                Some(first.as_ptr()),
                Some(size.as_ptr()),
                &heaps[r.piece],
                r.firsts.len() as u32,
                Some(r.flags.as_ptr()),
                Some(r.firsts.as_ptr()),
                Some(r.counts.as_ptr()),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
    }
}

enum Why {
    Busy,
    NoHeap,
    /// A layout only worked out, not made: the bytes its heaps would hold
    /// ([`lay_out`] compares the strict tiles with the placed heaps).
    Dry(u64),
}

/// How a reservation's members are laid out ([`try_layout`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Placed resources under the common-byte limit (Shiraz 1.8.1 on).
    Placed,
    /// VODKA's tiles (`LARP_ALIAS_TILED=1`).
    Tiled,
    /// Shiraz 2.8: tiles, where two members share a heap tile only if on
    /// every console page they share they cover the same bytes of it.
    Strict,
}

/// Adapted from ka1qux/clancy-larp adae0edb. Even a whole-page overlap
/// can destroy the previous frame's R11G11B10 scene colour. Keep the
/// format separate on both packers, without disabling sharing globally.
/// The existing byte and HDR limits can only restrict sharing further.
#[derive(Clone, Debug)]
struct AliasPolicy {
    own: Vec<i32>,
    whole: Vec<i32>,
    min: f64,
    automatic: bool,
}

impl AliasPolicy {
    fn new(own: Option<&str>, whole: Option<&str>, min: Option<&str>) -> Self {
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R11G11B10_FLOAT;
        let formats = |text: &str| {
            text.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|v| v.parse::<i32>().ok()).collect()
        };
        Self {
            // Explicitly empty disables just this rule, leaving the older safeguards intact.
            own: own.map_or_else(|| vec![DXGI_FORMAT_R11G11B10_FLOAT.0], formats),
            whole: whole.map_or_else(Vec::new, formats),
            // VODKA already gives each member its own memory on roomy cards.
            // Do not raise the global overlap threshold on tight budgets.
            min: min.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
            automatic: own.is_none(),
        }
    }

    fn current() -> &'static Self {
        static POLICY: std::sync::LazyLock<AliasPolicy> = std::sync::LazyLock::new(|| {
            AliasPolicy::new(
                std::env::var("LARP_ALIAS_OWN").ok().as_deref(),
                std::env::var("LARP_ALIAS_WHOLE").ok().as_deref(),
                std::env::var("LARP_ALIAS_SHARE_MIN").ok().as_deref(),
            )
        });
        &POLICY
    }

    /// Count distinct shared guest pages against the smaller member's
    /// original page count. The tile packer also indexes pages directly,
    /// so denying a pair in the matrix alone would not keep it apart.
    fn sharing(
        &self,
        formats: &[i32],
        pages: &mut [Vec<[usize; 2]>],
        by_page: &HashMap<[usize; 2], Vec<usize>>,
        tiled: bool,
    ) -> Vec<Vec<bool>> {
        let n = pages.len();
        let mut shares = vec![vec![false; n]; n];
        let own: Vec<_> = formats.iter().map(|f| self.own.contains(f)).collect();
        if self.min == 0.0 && self.whole.is_empty() {
            // Usual path. Preserve the original page walk without
            // calculating fractions or looking up each member's pages.
            for there in by_page.values() {
                for &i in there {
                    if own[i] {
                        if tiled {
                            pages[i].clear();
                        }
                    } else {
                        for &j in there {
                            shares[i][j] = i != j && !own[j];
                        }
                    }
                }
            }
            return shares;
        }
        let whole: Vec<_> = formats.iter().map(|f| self.whole.contains(f)).collect();
        let mut detach = own.clone();
        let mut counts = vec![0usize; n];
        for i in 0..n {
            if own[i] {
                continue;
            }
            counts.fill(0);
            for page in &pages[i] {
                for &j in &by_page[page] {
                    counts[j] += 1;
                }
            }
            for j in i + 1..n {
                if own[j] || counts[j] == 0 {
                    continue;
                }
                let smaller = if pages[i].len() <= pages[j].len() { i } else { j };
                let fraction = counts[j] as f64 / pages[smaller].len() as f64;
                let min = if whole[i] || whole[j] { 1.0 } else { self.min };
                if fraction >= min {
                    shares[i][j] = true;
                    shares[j][i] = true;
                } else {
                    detach[smaller] = true;
                }
            }
        }
        if tiled {
            for (indices, detach) in pages.iter_mut().zip(detach) {
                if detach {
                    indices.clear();
                }
            }
        }
        shares
    }

    fn fits(&self, memory: Option<crate::cardmem::Figures>, bytes: u64) -> bool {
        !self.automatic || memory.is_some_and(|f| {
            bytes <= f.target().saturating_sub(f.used).saturating_sub(f.reserve())
        })
    }
}

/// Which heap a resource of `desc` goes in on a host whose heaps hold one
/// kind: targets, other textures, buffers.
fn kind(desc: &D3D12_RESOURCE_DESC) -> usize {
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        2
    } else if (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0 {
        0
    } else {
        1
    }
}

/// The layout of reservation `range`, the pool's `placement`th, for
/// `members` (module comment).
fn lay_out(members: &BTreeMap<usize, Member>, range: (usize, usize), placement: u64, spare: &mut Spare) -> Result<Layout, Why> {
    let policy = AliasPolicy::current();
    // Shiraz 3.9: asked once for all tries (the ask does not wait: two at once would refuse one).
    let pages = &crate::regions::pool_pages(range.0, range.1).ok_or(Why::Busy)?;
    let (mode, bytes) = choose_mode(members, range, pages, placement, policy);
    let isolates = || members.range(range.0..range.1).any(|(_, m)| policy.own.contains(&m.desc.Format.0));
    // Shiraz 3.9: the size is known here. Where the card has no room for it the layout below is
    // refused after all its work (a third of a second at a frame reset in the first 3.8 log), so
    // the one without the isolation is made at once: the same outcome.
    if policy.automatic && isolates() && bytes.is_some_and(|b| !policy.fits(crate::cardmem::fresh_figures(), b)) {
        tracing::info!(bytes, "alias pool: no room on the card for the automatic R11G11B10 isolation; laid out without it");
        let fallback = AliasPolicy { own: Vec::new(), automatic: false, ..policy.clone() };
        return try_layout(members, range, pages, placement, &fallback, mode, Some(spare));
    }
    match try_layout(members, range, pages, placement, policy, mode, Some(&mut *spare)) {
        Err(Why::NoHeap) if policy.automatic && isolates() =>
        {
            // Retry before publishing any places. Never fall straight to
            // a committed allocation for *every* member on an 8 GiB card.
            tracing::warn!("alias pool: retrying without automatic R11G11B10 isolation");
            let fallback = AliasPolicy { own: Vec::new(), automatic: false, ..policy.clone() };
            try_layout(members, range, pages, placement, &fallback, mode, Some(spare))
        }
        result => result,
    }
}

/// How the pool was laid out last: 1 and the mode's place; 0: not yet.
static POOL_IS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// For the log (`picture_line`).
pub(crate) fn laid_out() -> &'static str {
    match POOL_IS.load(Relaxed) {
        0 => "not laid out yet",
        n if n == 1 + Mode::Strict as u32 => "strict tiles",
        n if n == 1 + Mode::Placed as u32 => "placed heaps",
        _ => "tiles",
    }
}

/// Shiraz 2.8: the layout to make. `LARP_ALIAS_TILED=1` (the launcher's
/// "Sharper focus slow-motion" off) is VODKA's tiles. Otherwise the strict
/// tiles ([`Mode::Strict`]) and the placed heaps of 1.8.1 are both worked
/// out, nothing made, and the one that holds less card memory is made: a
/// 2.7 session held 1109 MB in placed heaps where VODKA 0.9's tiles held
/// 555 MB, on a card that was 2 GB over its budget all session. Both keep
/// the focus fix's rule (no member loses console bytes outside the ones it
/// shares). `SHIRAZ_ALIAS_STRICT_TILES=0` keeps the placed heaps.
///
/// Shiraz 3.9: not with the title's own upscaler. Its pool has other members
/// (648 of them, where it is 644 with XeSS or FSR in its place), and focus in
/// slow motion has blocks with it in strict tiles (3.8, a GTX 1650) and had
/// none in placed heaps (1.8.1 to 2.1, the same 648). What the console keeps
/// there that the tiles lose is not known, so it has the layout that was
/// good: 1217 MB on that card for the tiles' 956.
fn choose_mode(members: &BTreeMap<usize, Member>, range: (usize, usize), pages: &[(usize, [usize; 2])], placement: u64, policy: &AliasPolicy) -> (Mode, Option<u64>) {
    let chosen = weigh_modes(members, range, pages, placement, policy);
    POOL_IS.store(1 + chosen.0 as u32, Relaxed);
    chosen
}

fn weigh_modes(members: &BTreeMap<usize, Member>, range: (usize, usize), pages: &[(usize, [usize; 2])], placement: u64, policy: &AliasPolicy) -> (Mode, Option<u64>) {
    if alias_tiled() {
        return (Mode::Tiled, None);
    }
    if !alias_strict_tiles() {
        return (Mode::Placed, None);
    }
    let own_upscaler = !crate::dlss::on();
    let bytes = |mode| match try_layout(members, range, pages, placement, policy, mode, None) {
        Err(Why::Dry(bytes)) => Some(bytes),
        _ => None,
    };
    if keeps_placed(own_upscaler, strict_tiles_asked()) {
        let placed = bytes(Mode::Placed);
        tracing::info!(
            placed_mb = placed.map(|b| b >> 20),
            "alias pool: placed heaps, for the title runs its own upscaler: focus had blocks with it in strict tiles (Shiraz 3.9; \
             SHIRAZ_ALIAS_STRICT_TILES=1 has them there too)"
        );
        return (Mode::Placed, placed);
    }
    // Shiraz 3.9: both at once; the title's frame waits for this at a frame reset.
    let (strict, placed) = std::thread::scope(|s| {
        let strict = std::thread::Builder::new().spawn_scoped(s, || bytes(Mode::Strict));
        let placed = bytes(Mode::Placed);
        (strict.map_or_else(|_| bytes(Mode::Strict), |t| t.join().unwrap_or(None)), placed)
    });
    let mode = match (strict, placed) {
        (Some(s), Some(p)) if s < p => Mode::Strict,
        (Some(_), None) => Mode::Strict,
        _ => Mode::Placed,
    };
    tracing::info!(
        strict_tiles_mb = strict.map(|b| b >> 20),
        placed_mb = placed.map(|b| b >> 20),
        chosen = ?mode,
        "alias pool: strict tiles against placed heaps, the smaller is made (Shiraz 2.8; SHIRAZ_ALIAS_STRICT_TILES=0 keeps \
         the placed heaps)"
    );
    (mode, if mode == Mode::Strict { strict } else { placed })
}

/// Whether the pool stays in placed heaps whatever they take: with the title's own upscaler, unless the tiles are asked for.
fn keeps_placed(own_upscaler: bool, tiles_asked: bool) -> bool {
    own_upscaler && !tiles_asked
}

/// `SHIRAZ_ALIAS_STRICT_TILES=1`: strict tiles with the title's own upscaler too.
fn strict_tiles_asked() -> bool {
    std::env::var("SHIRAZ_ALIAS_STRICT_TILES").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
}

/// Whether the strict tiles are tried against the placed heaps
/// (`SHIRAZ_ALIAS_STRICT_TILES`: unset or anything but `0`/`off`/`false` is on).
fn alias_strict_tiles() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = !std::env::var("SHIRAZ_ALIAS_STRICT_TILES")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"));
        tracing::info!(on, "alias pool: strict tiles tried against the placed heaps (SHIRAZ_ALIAS_STRICT_TILES)");
        on
    })
}

/// Whether two members cover the same bytes of every console page they
/// share (spans: page, first byte, end).
fn same_spans(a: &[([usize; 2], usize, usize)], b: &[([usize; 2], usize, usize)]) -> bool {
    let within = |x: &[([usize; 2], usize, usize)], y: &[([usize; 2], usize, usize)]| {
        x.iter().all(|&(page, lo, hi)| y.iter().filter(|s| s.0 == page).all(|&(_, l, h)| l == lo && h == hi))
    };
    within(a, b) && within(b, a)
}

fn try_layout(
    members: &BTreeMap<usize, Member>,
    range: (usize, usize),
    pages: &[(usize, [usize; 2])],
    placement: u64,
    policy: &AliasPolicy,
    mode: Mode,
    // None: only worked out ([`Why::Dry`]).
    spare: Option<&mut Spare>,
) -> Result<Layout, Why> {
    let dry = spare.is_none();
    let host = crate::host::host().ok_or(Why::NoHeap)?;
    // (The pages come in address order.)
    let under = |from: usize, to: usize| {
        let first = pages.partition_point(|p| p.0 < from & !(PAGE - 1));
        pages[first..].iter().take_while(move |p| p.0 < to).map(|p| p.1)
    };
    struct One {
        address: usize,
        desc: D3D12_RESOURCE_DESC,
        size: u64,
        alignment: u64,
        heap: usize,
        /// Console byte span and per-page sub-ranges (`larpcity/larp#1816`).
        bytes: u64,
        spans: Vec<([usize; 2], usize, usize)>,
        /// Where each of `spans` starts, in bytes from the member's start.
        starts: Vec<usize>,
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a structure of the size given.
    let one_heap = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    }
    .is_ok()
        && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0;
    // Tiles (module comment, "Tiled"): one heap of any resource, every tile
    // of a reserved texture mapped (3D textures need the third tier).
    let tier = options.TiledResourcesTier.0;
    // (Measured on Windows NVIDIA only: AMD and Wine keep the placed layout
    // until they are tried, CONTRIBUTING.md Rule 2.)
    let tiled = mode != Mode::Placed
        && one_heap
        && tier >= D3D12_TILED_RESOURCES_TIER_2.0
        && !host.is_amd()
        && !crate::host::on_wine();
    // A dry run of the strict tiles on a host without them: nothing to compare.
    if dry && mode == Mode::Strict && !tiled {
        return Err(Why::NoHeap);
    }
    let strict = tiled && mode == Mode::Strict;
    let mut ones: Vec<One> = Vec::new();
    let mut by_page: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    // Each member's pages, in address order, each once.
    let mut pages_of: Vec<Vec<[usize; 2]>> = Vec::new();
    for (&address, m) in members.range(range.0..range.1) {
        // One the title gave no pages has no memory of the pool's.
        let mut its: Vec<[usize; 2]> = Vec::new();
        for page in under(address, m.end) {
            if !its.contains(&page) {
                its.push(page);
            }
        }
        if its.is_empty() {
            continue;
        }
        let (size, alignment) = if m.desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
            (m.desc.Width.next_multiple_of(PAGE as u64), PAGE as u64)
        } else {
            // SAFETY: a plain query on a live device.
            let info = unsafe { host.device.GetResourceAllocationInfo(0, &[m.desc]) };
            if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
                continue;
            }
            // What it takes made castable, where the host says: no less
            // than that; and laid out in tiles, where tiles are used.
            let castable = castable_info(host, &m.desc, &m.casts);
            let in_tiles = tiled.then(|| tiled_size(host, &m.desc)).flatten();
            (
                info.SizeInBytes.max(castable.map_or(0, |c| c.0)).max(in_tiles.unwrap_or(0)),
                info.Alignment.max(castable.map_or(0, |c| c.1)).max(PAGE as u64),
            )
        };
        for &page in &its {
            by_page.entry(page).or_default().push(ones.len());
        }
        pages_of.push(its);
        let first = pages.partition_point(|p| p.0 < address & !(PAGE - 1));
        let spans = pages[first..]
            .iter()
            .take_while(|p| p.0 < m.end)
            .map(|p| (p.1, address.max(p.0) - p.0, m.end.min(p.0 + PAGE) - p.0))
            .collect();
        let starts = pages[first..].iter().take_while(|p| p.0 < m.end).map(|p| address.max(p.0) - address).collect();
        ones.push(One {
            address,
            desc: m.desc,
            size,
            alignment,
            heap: if one_heap { 0 } else { kind(&m.desc) },
            bytes: (m.end - address) as u64,
            spans,
            starts,
        });
    }
    let formats: Vec<_> = ones.iter().map(|o| o.desc.Format.0).collect();
    let mut shares = policy.sharing(&formats, &mut pages_of, &by_page, tiled);
    // Issue #215 / larpcity #1816 (hasmangreg, ivorycrayon): two alias-pool members
    // that share a console physical page usually overlap on only part of their bytes,
    // and the title reads retained bytes from the non-overlapping part even across an
    // UNDEFINED barrier. Allowing arbitrary host overlap overwrote those bytes and
    // produced bright red/blue/purple outlines along water edges and silhouettes over
    // water. Limit host overlap to each pair's common console bytes scaled to host size.
    //
    // PR #443 (rison1337, issues #295 / #322): even with exact guest page overlap,
    // the shoreline RGBA32F UAV and R11G11B10_FLOAT RT+UAV have incompatible opaque
    // native layouts when only partially overlapping — keep them disjoint on both
    // the tiled (#5693) and placed packers.
    let limit_overlap = !tiled && alias_overlap_limit();
    let common_bytes = |a: &One, b: &One| -> u64 {
        let mut total = 0u64;
        for &(pa, a0, a1) in &a.spans {
            for &(pb, b0, b1) in &b.spans {
                if pa == pb && a1.min(b1) > a0.max(b0) {
                    total += (a1.min(b1) - a0.max(b0)) as u64;
                }
            }
        }
        total
    };
    let mut tiled_conflicts = Vec::new();
    let mut disjoint = 0usize;
    let keep_disjoint = tiled && tiled_disjoint_apart();
    // Strict tiles: a member placed whole (depth and stencil, a 3D texture
    // under the third tier) takes tiles by offset, not by page, so it
    // shares none.
    let whole_of = |o: &One| {
        (o.desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL).0 != 0
            || (o.desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D && tier < D3D12_TILED_RESOURCES_TIER_3.0)
    };
    if strict {
        for i in 0..ones.len() {
            if whole_of(&ones[i]) && !pages_of[i].is_empty() {
                pages_of[i].clear();
                for k in 0..shares.len() {
                    shares[i][k] = false;
                    shares[k][i] = false;
                }
            }
        }
    }
    for i in 0..ones.len() {
        for j in (i + 1)..ones.len() {
            if !shares[i][j] {
                continue;
            }
            let (a, b) = (&ones[i], &ones[j]);
            // Shiraz: two members side by side in one console page (no
            // byte in common) would land on the same host tile, and each
            // host copy uses all of its tile, so they overwrite each other
            // with no barrier between them (the tiled green and smeared
            // blocks over the focus slow-motion). Keep such pairs apart.
            if keep_disjoint && common_bytes(a, b) == 0 {
                shares[i][j] = false;
                shares[j][i] = false;
                let smaller = if a.size <= b.size { i } else { j };
                if !pages_of[smaller].is_empty() {
                    pages_of[smaller].clear();
                    disjoint += 1;
                }
                continue;
            }
            let conflict = if tiled {
                (strict && !same_spans(&a.spans, &b.spans))
                    || incompatible_tiled_2d_pair((&a.desc, a.bytes), (&b.desc, b.bytes), || common_bytes(a, b))
            } else {
                is_shoreline_float_pair(&a.desc, &b.desc)
                    && incompatible_float_alias((&a.desc, a.bytes), (&b.desc, b.bytes), common_bytes(a, b))
            };
            if !conflict {
                continue;
            }
            if tiled {
                tiled_conflicts.push((i, j));
            } else {
                shares[i][j] = false;
                shares[j][i] = false;
            }
        }
    }
    let had_pages: Vec<bool> = pages_of.iter().map(|p| !p.is_empty()).collect();
    let isolated = if tiled && !tiled_conflicts.is_empty() {
        let sizes: Vec<u64> = ones.iter().map(|o| o.size).collect();
        isolate_tiled_conflicts(&sizes, &mut tiled_conflicts, &mut pages_of, &mut shares)
    } else {
        0
    };
    if isolated != 0 && !dry {
        if strict {
            // Shiraz 3.2: what the members given tiles of their own take, and at most how much
            // of it could be shared among them again: members of one format and size with the
            // same bytes on a console page they both have (so the title never has both alive),
            // each group needing only its largest. An upper bound for a later change, not a
            // layout: nothing is shared by it.
            let mine: Vec<usize> = (0..ones.len()).filter(|&i| had_pages[i] && pages_of[i].is_empty()).collect();
            let [own, could] = isolated_could_share(&mine, |i| ones[i].size, |i, j| {
                let (a, b) = (&ones[i], &ones[j]);
                a.desc.Format == b.desc.Format
                    && a.size == b.size
                    && same_spans(&a.spans, &b.spans)
                    && a.spans.iter().any(|s| b.spans.iter().any(|t| t.0 == s.0))
            });
            tracing::info!(
                isolated,
                own_mb = own >> 20,
                at_most_shared_again_mb = could >> 20,
                "alias pool: strict tiles: members given tiles of their own (partial overlaps)"
            );
        } else {
            tracing::info!(isolated, "alias pool: separated partially overlapping HDR textures in the tiled heap");
        }
    }
    if disjoint != 0 && !dry {
        tracing::info!(disjoint, "alias pool: kept apart textures that share a console page but no bytes");
    }
    let mut geo: HashMap<(usize, usize), Shared> = HashMap::new();
    let common: Vec<Vec<u64>> = if limit_overlap {
        let mut on_page: HashMap<[usize; 2], Vec<(usize, usize, usize, usize)>> = HashMap::new();
        for (i, one) in ones.iter().enumerate() {
            for (&(page, lo, hi), &start) in one.spans.iter().zip(&one.starts) {
                on_page.entry(page).or_default().push((i, lo, hi, start));
            }
        }
        let mut c = vec![vec![0u64; ones.len()]; ones.len()];
        for there in on_page.values() {
            for &(i, a0, a1, sa) in there {
                for &(j, b0, b1, sb) in there {
                    if i != j && a1.min(b1) > a0.max(b0) {
                        let (x0, x1) = (a0.max(b0), a1.min(b1));
                        c[i][j] += (x1 - x0) as u64;
                        // Shiraz 1.9.2: where in each member the shared bytes are.
                        let (i0, i1) = ((sa + x0 - a0) as u64, (sa + x1 - a0) as u64);
                        let (j0, j1) = ((sb + x0 - b0) as u64, (sb + x1 - b0) as u64);
                        geo.entry((i, j))
                            .and_modify(|g| g.add(i0, i1, j0, j1))
                            .or_insert(Shared { first: (i0, j0), mine: (i0, i1), theirs: (j0, j1) });
                    }
                }
            }
        }
        c
    } else {
        Vec::new()
    };
    let heaps_n = if one_heap { 1 } else { 3 };
    let mut tile_maps: Vec<Option<Arc<[u32]>>> = vec![None; ones.len()];
    let (offsets, placed) = if tiled {
        // Tiles (module comment, "Tiled"): what cannot be reserved (depth
        // and stencil, which the host refuses in tiles; a 3D texture under
        // the third tier) is placed whole in the same heap
        // (larpcity/larp#5693).
        let whole: Vec<bool> = ones
            .iter()
            .map(|o| {
                (o.desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL).0 != 0
                    || (o.desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D && tier < D3D12_TILED_RESOURCES_TIER_3.0)
            })
            .collect();
        let sizes: Vec<(u64, u64)> = ones.iter().map(|o| (o.size, o.alignment)).collect();
        let (offsets, maps, top) = tile_layout_with(&sizes, &whole, &pages_of, &shares, strict);
        let mut placed: Vec<(u64, u64, usize)> =
            (0..ones.len()).filter(|&i| whole[i]).map(|i| (offsets[i], offsets[i] + ones[i].size, i)).collect();
        for (i, map) in maps.into_iter().enumerate() {
            tile_maps[i] = map.map(Into::into);
        }
        placed.push((0, top * PAGE as u64, usize::MAX));
        (offsets, vec![placed])
    } else if limit_overlap {
        // Largest first, each at the lowest offset (0, or the end of one
        // placed) where everything placed that it would overlap shares a page
        // with it, by no more than the common-byte limit above.
        let allow = |i: usize, j: usize| -> u64 {
            let (a, b) = (&ones[i], &ones[j]);
            let common = common[i][j];
            if incompatible_float_alias((&a.desc, a.bytes), (&b.desc, b.bytes), common) {
                return 0;
            }
            allowed_overlap(common, a.bytes, a.size, b.bytes, b.size)
        };
        let limited: Vec<Limited> = ones
            .iter()
            .map(|o| Limited { size: o.size, alignment: o.alignment, heap: o.heap, address: o.address, bytes: o.bytes })
            .collect();
        let keep_place = alias_console_place();
        let (offsets, placed) = place_limited(&limited, &shares, allow, &geo, heaps_n, keep_place);
        (offsets, placed)
    } else {
        let packed: Vec<Packed> = ones
            .iter()
            .map(|o| Packed { size: o.size, alignment: o.alignment, heap: o.heap, address: o.address })
            .collect();
        pack(&packed, &shares, heaps_n)
    };
    let flags: [D3D12_HEAP_FLAGS; 3] = if one_heap {
        [D3D12_HEAP_FLAG_NONE; 3]
    } else {
        [D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS]
    };
    let heap_size = |there: &[(u64, u64, usize)]| {
        let top = there.iter().map(|p| p.1).max().unwrap_or(0).max(PAGE as u64).next_multiple_of(PAGE as u64);
        let alignment =
            there.iter().map(|p| ones.get(p.2).map_or(PAGE as u64, |o| o.alignment)).max().unwrap_or(PAGE as u64);
        (top.next_multiple_of(alignment), alignment)
    };
    if dry {
        return Err(Why::Dry(placed.iter().map(|there| heap_size(there).0).sum()));
    }
    let protected_bytes = ones.iter().filter(|o| policy.own.contains(&o.desc.Format.0)).map(|o| o.size).sum::<u64>();
    if protected_bytes != 0 && policy.automatic {
        let bytes = placed.iter().map(|there| heap_size(there).0).sum::<u64>();
        let memory = crate::cardmem::fresh_figures();
        if !policy.fits(memory, bytes) {
            tracing::info!(bytes, ?memory, "alias pool: isolated layout cannot confirm streaming headroom");
            return Err(Why::NoHeap);
        }
    }
    let mut heaps: Vec<ID3D12Heap> = Vec::new();
    let mut held = 0u64;
    let mut spare = spare;
    // Shiraz 4.1: in pieces (`crate::poolpieces`), or, where one of them cannot be made, in one heap as before.
    let cut = match (&placed[..], spare.as_deref_mut()) {
        ([there], Some(spare)) if one_heap && poolpieces::on() => {
            let (size, alignment) = heap_size(there);
            let whole: Vec<(u64, u64)> = there.iter().filter(|p| p.2 != usize::MAX).map(|p| (p.0 / PAGE as u64, p.1.div_ceil(PAGE as u64))).collect();
            let starts = poolpieces::cut(size / PAGE as u64, &whole, alignment / PAGE as u64);
            let has_buffer = |i: usize| ones[i].desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER;
            let stay = (0..ones.len()).filter(|&i| has_buffer(i) && ones[i].size != 0).fold(0, |bits, i| {
                let its = match tile_maps[i].as_deref() {
                    Some(tiles) => poolpieces::pieces_of(&starts, tiles.iter().copied()),
                    None => poolpieces::pieces_of(&starts, (offsets[i] / PAGE as u64) as u32..(offsets[i] + ones[i].size).div_ceil(PAGE as u64) as u32),
                };
                bits | its
            });
            pieces(&host, spare, starts, size, alignment, stay, range)
        }
        _ => None,
    };
    if let Some(cut) = &cut {
        held = cut.heaps.iter().map(|heap| unsafe { heap.GetDesc() }.SizeInBytes).sum();
    }
    // Shiraz 3.9: the members beyond the end of an old heap smaller than this layout ([`Spare`]): each gets memory of
    // its own, as one made after the layout does.
    let mut room = u64::MAX;
    let beyond = |room: u64, i: usize| !lies_within(room, offsets[i], ones[i].size, tile_maps[i].as_deref());
    for (n, there) in placed.iter().enumerate().take(if cut.is_some() { 0 } else { usize::MAX }) {
        let (size, alignment) = heap_size(there);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: size,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: alignment,
            Flags: flags[n],
        };
        if placed.len() == 1
            && let Some(spare) = spare.as_deref_mut()
        {
            let tight = crate::cardmem::fresh_figures().is_some_and(|f| f.used.saturating_add(size) > f.system);
            let left_out = |room: u64| (0..ones.len()).filter(|&i| beyond(room, i)).map(|i| ones[i].size).sum::<u64>();
            if let Some((heap, has)) = spare.take(&host, &desc, tight, left_out) {
                room = has;
                held += has;
                heaps.push(heap);
                continue;
            }
            // (Before the new one is made: Windows makes room for it with this.)
            spare.leave();
        }
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
        let Some(heap) = made.as_ref().ok().and(heap) else {
            tracing::warn!(
                error = ?made.err(),
                bytes = desc.SizeInBytes,
                "alias pool: could not allocate the shared heap"
            );
            return Err(Why::NoHeap);
        };
        crate::hostmem::heap(crate::hostmem::Pool::AliasPool, &heap);
        crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, heap {n}", range.0, range.1 - range.0));
        // larpcity #3789 / #4650: the pool's members are the title's render targets and
        // depth buffers. Left at WDDM's default priority on cards under 10 GiB, this heap
        // (about 0.5 GiB) is the first thing the system moves to PC memory when a new heap
        // needs room, and the wait for the card then stays at ~100 ms a frame (#4650:
        // 25.9 -> 7.7 fps without it, 26.5 -> 18-20 fps with it). Keep it at HIGH, as
        // LarpCity does since v1.3.1-rc.2 (`LARP_RESIDENCY_ALIAS_POOL`, default on, `0`
        // turns it off).
        if alias_pool_high()
            && let Ok(dev1) = host.device.cast::<ID3D12Device1>()
            && let Ok(pageable) = heap.cast::<ID3D12Pageable>()
        {
            let objects = [Some(pageable)];
            // Shiraz 3.3 (Darner 67f13888, TrustNo1/Darner GPL-3.0): HIGH plus the heap's size in
            // 10 MB steps, as Windows ranks committed targets of that size; at HIGH alone this
            // heap of the title's targets ranked under every committed target over 10 MB.
            // Shiraz 3.4: HIGH alone again (3.2) unless `SHIRAZ_DARNER_RANKS=1`.
            let steps = if crate::residency_priority::darner_ranks() { (desc.SizeInBytes / 10_000_000).min(0xFFFF) as i32 } else { 0 };
            let priorities = [D3D12_RESIDENCY_PRIORITY(D3D12_RESIDENCY_PRIORITY_HIGH.0 | steps)];
            // SAFETY: single valid heap pageable and matching priority pointer.
            let _ = unsafe { dev1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
        }
        held += desc.SizeInBytes;
        heaps.push(heap);
    }
    let out: Vec<bool> = (0..ones.len()).map(|i| beyond(room, i)).collect();
    if out.contains(&true) {
        tracing::info!(
            members = out.iter().filter(|&&o| o).count(),
            mb = ones.iter().zip(&out).filter(|&(_, &o)| o).map(|(one, _)| one.size).sum::<u64>() >> 20,
            "alias pool: members beyond the old heap's end get memory of their own"
        );
    }
    let own: u64 = ones.iter().map(|o| o.size).sum();
    COUNT[LAID_OUT].fetch_add(1, Relaxed);
    LAST[0].store(ones.len() as u64, Relaxed);
    LAST[1].store(own, Relaxed);
    LAST[2].store(held, Relaxed);
    // Once a layout (a few a run): at info, as the card memory summary.
    tracing::info!(
        own_formats = ?policy.own, whole_formats = ?policy.whole, minimum = policy.min, protected_bytes,
        "alias pool: {:#x}+{:#x} laid out on the host: {} members of {} with pages under them, {} MB with memory of its \
         own each, {} MB in {} heap(s) of {} (the title's pages: {} MB), members overlapping only where the title has \
         them share a page{}",
        range.0,
        range.1 - range.0,
        ones.len(),
        members.range(range.0..range.1).count(),
        own >> 20,
        held >> 20,
        cut.as_ref().map_or(heaps.len(), |cut| cut.heaps.len()),
        if strict { "strict tiles" } else if tiled { "tiles" } else { "placed resources" },
        (by_page.len() * PAGE) >> 20,
        cut.as_ref().and_then(|cut| cut.group.as_ref()).map_or(String::new(), |group| format!("; {} pieces with buffers on them stay", group.staying())),
    );
    let starts = cut.as_ref().map(|cut| cut.starts.clone());
    // (Of one that is placed whole: the piece it lies in, and how far.)
    let lies = |heap: usize, offset: u64| match &starts {
        Some(starts) => {
            let piece = starts.partition_point(|&s| u64::from(s) * PAGE as u64 <= offset) - 1;
            (piece, offset - u64::from(starts[piece]) * PAGE as u64)
        }
        None => (heap, offset),
    };
    let cut = Arc::new(cut.unwrap_or_else(|| Cut { starts: vec![0; heaps.len()], heaps, group: None }));
    let places = ones
        .iter()
        .zip(tile_maps)
        .enumerate()
        .filter(|&(i, _)| !out[i])
        .map(|(i, (o, tiles))| {
            let (heap, offset) = lies(o.heap, offsets[i]);
            (o.address, Place { heap, offset, desc: o.desc, tiles })
        })
        .collect();
    Ok(Layout { range, placement, cut, kept: false, places, released: Vec::new() })
}

/// The heaps for a layout of `size` bytes cut at `starts`: old ones that fit, the others new. `None`: it needs no more than one, or one cannot be made.
fn pieces(host: &crate::host::Host, spare: &mut Spare, starts: Vec<u32>, size: u64, alignment: u64, stay: u64, range: (usize, usize)) -> Option<Cut> {
    if starts.len() < 2 || starts.len() > 64 {
        return None;
    }
    let ends = starts.iter().skip(1).map(|&s| u64::from(s) * PAGE as u64).chain([size]);
    let needs: Vec<u64> = starts.iter().zip(ends).map(|(&s, end)| end - u64::from(s) * PAGE as u64).collect();
    let mut heaps = Vec::with_capacity(needs.len());
    for (n, (old, &need)) in spare.take_pieces(host, &needs, alignment).into_iter().zip(&needs).enumerate() {
        let heap = match old {
            Some(heap) => heap,
            None => {
                let desc = D3D12_HEAP_DESC {
                    SizeInBytes: need,
                    Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    Alignment: alignment,
                    Flags: D3D12_HEAP_FLAG_NONE,
                };
                let mut heap: Option<ID3D12Heap> = None;
                // SAFETY: plain creation.
                let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
                let Some(heap) = made.as_ref().ok().and(heap) else {
                    tracing::warn!(error = ?made.err(), bytes = need, "alias pool: a piece of its memory could not be made: one heap is asked for instead");
                    return None;
                };
                crate::hostmem::heap(crate::hostmem::Pool::AliasPool, &heap);
                heap
            }
        };
        crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, piece {n}", range.0, range.1 - range.0));
        // (As the one heap below: at HIGH.)
        if alias_pool_high() {
            piece_ranks(&host.device, &heap, true);
        }
        heaps.push(heap);
    }
    // SAFETY: plain queries on live heaps.
    let bytes = heaps.iter().map(|heap| unsafe { heap.GetDesc() }.SizeInBytes).collect();
    let group = Arc::new(Group::new(heaps.clone(), bytes, stay, crate::resting::now()));
    if alias_pool_high() {
        crate::resting::pieces(&group);
    }
    Some(Cut { heaps, starts, group: Some(group) })
}

/// A piece counts as the frame's targets do, or as the first to leave a full card.
pub(crate) fn piece_ranks(device: &windows::Win32::Graphics::Direct3D12::ID3D12Device, heap: &ID3D12Heap, high: bool) {
    let Some((dev1, pageable)) = device.cast::<ID3D12Device1>().ok().zip(heap.cast::<ID3D12Pageable>().ok()) else { return };
    let priorities = [if high { D3D12_RESIDENCY_PRIORITY_HIGH } else { D3D12_RESIDENCY_PRIORITY_LOW }];
    // SAFETY: one live heap's pageable and a matching priority.
    let _ = unsafe { dev1.SetResidencyPriority(1, [Some(pageable)].as_ptr(), priorities.as_ptr()) };
}

/// The layout of a heap of tiles for members of `sizes` (bytes, alignment),
/// the title's pages under each (`pages_of`, in address order, each once)
/// and which share a page (`shares`): each member's offset (of one placed
/// `whole`, else 0), each other one's heap tile for each of its tiles, and
/// the heap's tiles.
///
/// Every heap tile has the members on it, and a member goes on a tile only
/// if it shares a page with every member there: so two members overlap
/// only where the title has them share a page, as placed members do
/// ([`pack`]), tile by tile. A heap tile stands for each of the title's
/// pages, ordered first by the pages of the whole members, in address
/// order, so that one finds its own pages next to each other; a member in
/// tiles maps its tiles to its pages in address order. Then the whole
/// members, largest first, each at the lowest offset on its alignment
/// where every tile takes it; then the tiles a member has past its pages
/// (the host's copy larger than the title's), each at the first tile that
/// takes it, new tiles past the end where none does.
fn tile_layout(
    sizes: &[(u64, u64)],
    whole: &[bool],
    pages_of: &[Vec<[usize; 2]>],
    shares: &[Vec<bool>],
) -> (Vec<u64>, Vec<Option<Vec<u32>>>, u64) {
    tile_layout_with(sizes, whole, pages_of, shares, false)
}

/// [`tile_layout`]; `strict` (Shiraz 2.8, [`Mode::Strict`]): a member's tiles
/// past its pages (its host copy larger than the title's) go only on tiles
/// no other member is on, since on the console it has no bytes there.
fn tile_layout_with(
    sizes: &[(u64, u64)],
    whole: &[bool],
    pages_of: &[Vec<[usize; 2]>],
    shares: &[Vec<bool>],
    strict: bool,
) -> (Vec<u64>, Vec<Option<Vec<u32>>>, u64) {
    let tile = PAGE as u64;
    let n = sizes.len();
    let tiles_of = |i: usize| sizes[i].0.div_ceil(tile) as usize;
    // The members in tiles over each page (a member's pages past its tiles
    // are not its).
    let mut over: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    for i in (0..n).filter(|&i| !whole[i]) {
        for &page in pages_of[i].iter().take(tiles_of(i)) {
            over.entry(page).or_default().push(i);
        }
    }
    let mut index: HashMap<[usize; 2], u32> = HashMap::new();
    let mut on: Vec<Vec<usize>> = Vec::new();
    let fits = |there: &[usize], i: usize| there.iter().all(|&j| j == i || shares[i][j]);
    // The whole members first, largest first, each at the lowest offset on
    // its alignment where every tile takes it; a page of its not given a
    // tile yet goes on the tile it lies on there (with the members over
    // it), so the members over its pages share its tiles.
    let mut offsets = vec![0u64; n];
    let mut wholes: Vec<usize> = (0..n).filter(|&i| whole[i]).collect();
    wholes.sort_by_key(|&i| (std::cmp::Reverse(sizes[i].0), i));
    let empty = Vec::new();
    for i in wholes {
        let (count, step) = (tiles_of(i), (sizes[i].1 / tile).max(1) as usize);
        let pages = &pages_of[i];
        let takes = |at: usize| {
            (0..count).all(|k| {
                let there = on.get(at + k).unwrap_or(&empty);
                let fresh = pages.get(k).filter(|p| !index.contains_key(*p));
                fits(there, i)
                    && fresh.is_none_or(|p| {
                        over.get(p).unwrap_or(&empty).iter().all(|&m| !there.contains(&m) && fits(there, m))
                    })
            })
        };
        let mut at = 0;
        while !takes(at) {
            at += step;
        }
        if on.len() < at + count {
            on.resize(at + count, Vec::new());
        }
        for k in 0..count {
            on[at + k].push(i);
            if let Some(&page) = pages.get(k)
                && !index.contains_key(&page)
            {
                index.insert(page, (at + k) as u32);
                on[at + k].extend(over.get(&page).unwrap_or(&empty));
            }
        }
        offsets[i] = at as u64 * tile;
    }
    // Every other page, in the order of their names, on the first tile
    // whose members all share a page with every member over it (a whole
    // one's past its own pages, mostly), else on a new tile.
    let mut rest: Vec<[usize; 2]> = over.keys().filter(|p| !index.contains_key(*p)).copied().collect();
    rest.sort_unstable();
    let whole_tiles = on.len();
    for page in rest {
        let members = &over[&page];
        // (Never a tile a member over it is on already: two of its own
        // tiles would be one.)
        let at = (0..whole_tiles).find(|&t| members.iter().all(|&m| !on[t].contains(&m) && fits(&on[t], m)));
        let at = at.unwrap_or_else(|| {
            on.push(Vec::new());
            on.len() - 1
        });
        index.insert(page, at as u32);
        on[at].extend(members);
    }
    // The tiles of members in tiles over their pages.
    let mut maps: Vec<Option<Vec<u32>>> = vec![None; n];
    for i in (0..n).filter(|&i| !whole[i]) {
        maps[i] = Some(pages_of[i].iter().take(tiles_of(i)).map(|p| index[p]).collect());
    }
    let takes = |on: &[Vec<usize>], t: usize, i: usize| {
        on.get(t).is_none_or(|there| fits(there, i) && (!strict || there.is_empty()))
    };
    for i in 0..n {
        let Some(map) = maps[i].as_mut() else { continue };
        let mut t = 0;
        while map.len() < tiles_of(i) {
            if t == on.len() {
                on.push(Vec::new());
            }
            if !on[t].contains(&i) && takes(&on, t, i) {
                on[t].push(i);
                map.push(t as u32);
            }
            t += 1;
        }
    }
    (offsets, maps, on.len() as u64)
}

/// A member (or its tiles of its own) as [`pack`] lays it out.
struct Packed {
    size: u64,
    alignment: u64,
    heap: usize,
    address: usize,
}

/// The offsets of `ones` in `heaps_n` heaps, and each heap's members (from,
/// to, member): largest first, each at the lowest offset (0, or the end of
/// one placed) where everything placed that it would overlap shares a page
/// with it (`shares`). Those of no bytes are left at 0, in no heap.
fn pack(ones: &[Packed], shares: &[Vec<bool>], heaps_n: usize) -> (Vec<u64>, Vec<Vec<(u64, u64, usize)>>) {
    let mut order: Vec<usize> = (0..ones.len()).filter(|&i| ones[i].size > 0).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(ones[i].size), ones[i].address));
    let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps_n];
    let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps_n];
    let mut offsets = vec![0u64; ones.len()];
    for &i in &order {
        let one = &ones[i];
        let there = &mut placed[one.heap];
        let at = ends[one.heap]
            .iter()
            .map(|&end| end.next_multiple_of(one.alignment))
            .find(|&at| there.iter().all(|&(from, to, j)| to <= at || from >= at + one.size || shares[i][j]))
            .unwrap_or(0);
        offsets[i] = at;
        there.push((at, at + one.size, i));
        let end = at + one.size;
        let ends = &mut ends[one.heap];
        if let Err(spot) = ends.binary_search(&end) {
            ends.insert(spot, end);
        }
    }
    (offsets, placed)
}

/// The console bytes two alias-pool members have in common (Shiraz 1.9.2):
/// where they lie in each member, in bytes from its start (`mine` for the
/// first of the pair, `theirs` for the second), and where the first of them
/// lies in each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shared {
    first: (u64, u64),
    mine: (u64, u64),
    theirs: (u64, u64),
}

impl Shared {
    fn add(&mut self, i0: u64, i1: u64, j0: u64, j1: u64) {
        if i0 < self.first.0 {
            self.first = (i0, j0);
        }
        self.mine = (self.mine.0.min(i0), self.mine.1.max(i1));
        self.theirs = (self.theirs.0.min(j0), self.theirs.1.max(j1));
    }
}

/// A member as [`place_limited`] lays it out: its host size and alignment,
/// its heap, its console address and its console byte span.
struct Limited {
    size: u64,
    alignment: u64,
    heap: usize,
    address: usize,
    bytes: u64,
}

/// `at` bytes into a member of `bytes` console bytes, scaled to its host `size`.
fn on_host(at: u64, bytes: u64, size: u64) -> u64 {
    (at as u128 * size as u128 / bytes.max(1) as u128) as u64
}

/// The placed layout with the common-byte limit: largest first. Up to 1.9.1
/// each went at the lowest offset where every overlap was within the limit,
/// so a member that sits in the middle (or the end) of a larger one on the
/// console was laid over the larger one's start, over bytes the title keeps
/// there (the Ammu-Nation gun preview drawn into the blurred backdrop, best
/// guess; it was only partly blurred with the tiled layout, which keeps each
/// console page's place). Now a member may overlap one already placed only
/// where the two share their console bytes, scaled to host size (within one
/// alignment either way, the host's layouts being its own), and the first
/// offsets tried are those that put it beside each partner as the console
/// has it; then the ends of those placed, as before. `keep_place` false is
/// the 1.9.1 layout.
///
/// Shiraz 4.1: a second order is tried, those first that take room from the most others for their size, and taken where the heaps come out smaller for it.
/// (That two orders are worth comparing: Mandy, by way of LarpCity c2a2d2e3b, GPL-3.0-or-later.)
fn place_limited(
    ones: &[Limited],
    shares: &[Vec<bool>],
    allow: impl Fn(usize, usize) -> u64,
    geo: &HashMap<(usize, usize), Shared>,
    heaps_n: usize,
    keep_place: bool,
) -> (Vec<u64>, Vec<Vec<(u64, u64, usize)>>) {
    let mut order: Vec<usize> = (0..ones.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(ones[i].size), ones[i].address));
    let largest = place_limited_in(&order, ones, shares, &allow, geo, heaps_n, keep_place);
    if !repack() {
        return largest;
    }
    order.sort_by_cached_key(|&i| {
        let apart = (0..ones.len()).filter(|&j| j != i && ones[j].heap == ones[i].heap && !shares[i][j]).count();
        (std::cmp::Reverse((u128::from(ones[i].size) * apart as u128, ones[i].size)), ones[i].address)
    });
    let second = place_limited_in(&order, ones, shares, &allow, geo, heaps_n, keep_place);
    let bytes = |(_, placed): &(Vec<u64>, Vec<Vec<(u64, u64, usize)>>)| -> u64 {
        let top = |heap: &Vec<(u64, u64, usize)>| heap.iter().map(|p| p.1).max().unwrap_or(0).next_multiple_of(PAGE as u64);
        placed.iter().map(top).sum()
    };
    let (first_bytes, second_bytes) = (bytes(&largest), bytes(&second));
    if second_bytes >= first_bytes {
        return largest;
    }
    tracing::info!("alias pool: {} KiB in another order, {} KiB by size (SHIRAZ_ALIAS_REPACK=0: always by size)", second_bytes >> 10, first_bytes >> 10);
    second
}

fn repack() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| shiraz_fixes::careful::new("SHIRAZ_ALIAS_REPACK"))
}

/// [`place_limited`] in this order.
fn place_limited_in(
    order: &[usize],
    ones: &[Limited],
    shares: &[Vec<bool>],
    allow: impl Fn(usize, usize) -> u64,
    geo: &HashMap<(usize, usize), Shared>,
    heaps_n: usize,
    keep_place: bool,
) -> (Vec<u64>, Vec<Vec<(u64, u64, usize)>>) {
    let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps_n];
    let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps_n];
    let mut offsets = vec![0u64; ones.len()];
    for &i in order {
        let one = &ones[i];
        let at = {
            let there = &placed[one.heap];
            let slack = one.alignment.max(PAGE as u64);
            let inside = |h: (u64, u64), c: (u64, u64), bytes: u64, size: u64| {
                h.0 + slack >= on_host(c.0, bytes, size) && h.1 <= on_host(c.1, bytes, size) + slack
            };
            let fits = |at: u64| {
                there.iter().all(|&(from, to, j)| {
                    if to <= at || from >= at + one.size {
                        return true;
                    }
                    let (lo, hi) = (from.max(at), to.min(at + one.size));
                    if !shares[i][j] || hi - lo > allow(i, j) {
                        return false;
                    }
                    if !keep_place {
                        return true;
                    }
                    let Some(g) = geo.get(&(i, j)) else { return false };
                    let other = &ones[j];
                    inside((lo - at, hi - at), g.mine, one.bytes, one.size)
                        && inside((lo - from, hi - from), g.theirs, other.bytes, other.size)
                })
            };
            let beside = there.iter().filter(|_| keep_place).filter_map(|&(from, _, j)| {
                let g = geo.get(&(i, j))?;
                let want = (from + on_host(g.first.1, ones[j].bytes, ones[j].size))
                    .checked_sub(on_host(g.first.0, one.bytes, one.size))?;
                Some(want / one.alignment * one.alignment)
            });
            let after = ends[one.heap].iter().map(|&end| end.next_multiple_of(one.alignment));
            let top = ends[one.heap].last().copied().unwrap_or(0).next_multiple_of(one.alignment);
            beside.chain(after).find(|&at| fits(at)).unwrap_or(top)
        };
        offsets[i] = at;
        placed[one.heap].push((at, at + one.size, i));
        let end = at + one.size;
        let ends = &mut ends[one.heap];
        if let Err(spot) = ends.binary_search(&end) {
            ends.insert(spot, end);
        }
    }
    (offsets, placed)
}

/// The size and alignment of a texture of `desc` made castable to `casts`,
/// where there are any and the host has the call that says.
fn castable_info(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC, casts: &[u32]) -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_MIP_REGION, D3D12_RESOURCE_DESC1, ID3D12Device12};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
    use windows::core::Interface;
    if casts.is_empty() {
        return None;
    }
    let device: ID3D12Device12 = host.device.cast().ok()?;
    let desc1 = D3D12_RESOURCE_DESC1 {
        Dimension: desc.Dimension,
        Alignment: desc.Alignment,
        Width: desc.Width,
        Height: desc.Height,
        DepthOrArraySize: desc.DepthOrArraySize,
        MipLevels: desc.MipLevels,
        Format: desc.Format,
        SampleDesc: desc.SampleDesc,
        Layout: desc.Layout,
        Flags: desc.Flags,
        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
    };
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let (count, list) = (formats.len() as u32, formats.as_ptr());
    // SAFETY: one description, its one list of `count` formats.
    let info = unsafe { device.GetResourceAllocationInfo3(0, 1, &desc1, Some(&count), Some(&list), None) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some((info.SizeInBytes, info.Alignment))
}

/// The diagnostics report's line.
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].load(Relaxed));
    let members = state().as_ref().map_or(0, |s| s.members.len());
    tracing::debug!(
        "memory of the alias pool, shared on the host (on: {}): {members} title objects in it now; layouts made {}, the last \
         of {} members, {} MB with memory of its own each, {} MB in its heaps; host copies placed in a heap since the start: \
         {} textures, {} buffers; made with memory of their own: {} not in the layout (made after it), {} of another \
         description than laid out, {} whose placement the host refused, {} with more tiles than laid out (each \
         expected 0); layouts put off because the pages' table was busy {}, heaps refused {}",
        u8::from(crate::cardmem::share_pool()),
        c[LAID_OUT],
        LAST[0].load(Relaxed),
        LAST[1].load(Relaxed) >> 20,
        LAST[2].load(Relaxed) >> 20,
        c[PLACED_TEXTURES],
        c[PLACED_BUFFERS],
        c[LATE],
        c[UNLIKE],
        c[REFUSED],
        c[MORE_TILES],
        c[BUSY],
        c[NO_HEAP],
    );
}

/// Whether the alias pool uses 64 KiB reserved/tiled resources (`#5693`) on
/// supported GPUs (`LARP_ALIAS_TILED`).
///
/// Shiraz: off unless `LARP_ALIAS_TILED=1`. The tiled layout puts every
/// member over one of the title's pages on the same 64 KiB host tile, the
/// whole tile, however few bytes of that page they have in common; each host
/// copy uses all of its tile, so a member keeps none of the bytes the title
/// leaves it outside the shared ones (larpcity/larp#1816). Placed heaps keep
/// the common-byte limit ([`alias_overlap_limit`]). The focus slow-motion
/// screen showed it on a GTX 1650: 128 by 128 pixel blocks of other targets
/// over the slowed picture, which is one 64 KiB tile of a 4-byte texture.
/// Memory: VODKA's notes put the placed packing at 476 to 499 MB; a 1.8.0
/// log had 514 MB in tiles. With the common-byte limit it may be more.
fn alias_tiled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = tiled_asked(std::env::var("LARP_ALIAS_TILED").ok().as_deref());
        tracing::info!(
            on,
            "alias pool: tiled layout (LARP_ALIAS_TILED=1 to turn on; Shiraz uses placed heaps, which keep the common-byte limit)"
        );
        on
    })
}

/// `LARP_ALIAS_TILED`: only `1` (or `on`/`true`) turns the tiled layout on.
fn tiled_asked(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("on") || v.eq_ignore_ascii_case("true"))
}

/// Whether, in the tiled layout, members that share a console page but no
/// byte of it are kept on host tiles of their own (`SHIRAZ_ALIAS_DISJOINT`:
/// unset or anything but `0` is on). Shiraz's fix for the focus slow-motion
/// blocks; costs some card memory.
fn tiled_disjoint_apart() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("SHIRAZ_ALIAS_DISJOINT")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: page neighbours kept apart in tiles (SHIRAZ_ALIAS_DISJOINT)");
        on
    })
}

/// Whether the alias pool's heaps are kept at `D3D12_RESIDENCY_PRIORITY_HIGH`
/// (`LARP_RESIDENCY_ALIAS_POOL`: unset or anything but `0` is on), on every card.
fn alias_pool_high() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_RESIDENCY_ALIAS_POOL")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: heaps at HIGH residency priority (LARP_RESIDENCY_ALIAS_POOL)");
        on
    })
}

/// Whether alias-pool host overlaps are bounded to each pair's common console bytes
/// (`LARP_ALIAS_OVERLAP_LIMIT`: unset or anything but `0` is on; issue #215 / larpcity #1816).
/// Whether the placed layout keeps each overlap where the console has it
/// (`SHIRAZ_ALIAS_CONSOLE_PLACE`: unset or anything but `0` is on; Shiraz 1.9.2).
fn alias_console_place() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("SHIRAZ_ALIAS_CONSOLE_PLACE")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: overlaps kept where the console has them (SHIRAZ_ALIAS_CONSOLE_PLACE)");
        on
    })
}

fn alias_overlap_limit() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_ALIAS_OVERLAP_LIMIT")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: common-byte overlap limit (LARP_ALIAS_OVERLAP_LIMIT)");
        on
    })
}

/// Quick format/dimension/flag check for the shoreline RGBA32F UAV and
/// R11G11B10_FLOAT RT+UAV pair (PR #443, rison1337; issues #295 / #322).
fn is_shoreline_float_pair(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    };
    let (storage, target) = match (a.Format, b.Format) {
        (DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R11G11B10_FLOAT) => (a, b),
        (DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT) => (b, a),
        _ => return false,
    };
    storage.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && target.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && storage.Flags == D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
        && target.Flags == (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)
}

/// The shoreline pass writes an RGBA32F UAV (691c456b95e4519f) and later
/// samples it (ee153b918d4ef2c9). A packed-float render target aliases
/// part of it on the console. On D3D12 those textures have opaque native
/// layouts: even matching the guest page offsets left a blue fringe (#322).
fn incompatible_float_alias(
    (a, bytes_a): (&D3D12_RESOURCE_DESC, u64),
    (b, bytes_b): (&D3D12_RESOURCE_DESC, u64),
    common: u64,
) -> bool {
    if common >= bytes_a && common >= bytes_b {
        return false;
    }
    is_shoreline_float_pair(a, b)
}

/// Cross-format HDR writes through partially shared tiles can leave bright
/// fringes on foliage and water (#729, adwen-007). Check the descriptors
/// before walking the page spans. Only equal-sized allocations can fully overlap.
fn incompatible_tiled_2d_pair(
    (a, bytes_a): (&D3D12_RESOURCE_DESC, u64),
    (b, bytes_b): (&D3D12_RESOURCE_DESC, u64),
    common: impl FnOnce() -> u64,
) -> bool {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    };
    if a.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || b.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D {
        return false;
    }
    if a.Format == b.Format {
        return false;
    }
    let rw = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    let is_hdr_float_rw = |d: &D3D12_RESOURCE_DESC| {
        (d.Flags & rw).0 != 0
            && matches!(
                d.Format,
                DXGI_FORMAT_R11G11B10_FLOAT
                    | DXGI_FORMAT_R16G16B16A16_FLOAT
                    | DXGI_FORMAT_R32G32B32A32_FLOAT
            )
    };
    is_hdr_float_rw(a) && is_hdr_float_rw(b) && (bytes_a != bytes_b || common() < bytes_a)
}

/// Resolves incompatible tiled HDR pairs by detaching the smaller partner
/// from shared guest pages. Processing conflicts in descending order of the
/// smaller member's size and skipping already-detached members avoids
/// cascading detachments onto compatible smaller textures, while clearing
/// the detached member's row/column in `shares` keeps `shares` consistent
/// with `pages_of`. (VODKA 0.9 16437d323, skuza-oss/vodka#4803 by
/// yadavsachinX, GPL-3.0; Shiraz 2.8 also sends its strict tiles' partial
/// overlaps through it.)
fn isolate_tiled_conflicts(
    sizes: &[u64],
    conflicts: &mut [(usize, usize)],
    pages_of: &mut [Vec<[usize; 2]>],
    shares: &mut [Vec<bool>],
) -> usize {
    conflicts.sort_by_key(|&(i, j)| (std::cmp::Reverse(sizes[i].min(sizes[j])), i, j));
    let mut isolated = 0usize;
    for &(i, j) in conflicts.iter() {
        if pages_of[i].is_empty() || pages_of[j].is_empty() {
            shares[i][j] = false;
            shares[j][i] = false;
            continue;
        }
        let smaller = if sizes[i] <= sizes[j] { i } else { j };
        pages_of[smaller].clear();
        for k in 0..shares.len() {
            shares[smaller][k] = false;
            shares[k][smaller] = false;
        }
        isolated += 1;
    }
    isolated
}

/// Shiraz 3.2: the bytes the members `mine` take, and at most how many of them could go if
/// members that `pair` says may share were grouped, each group keeping only its largest
/// (greedy: each member joins the first group whose first member it may share with).
fn isolated_could_share(mine: &[usize], size: impl Fn(usize) -> u64, pair: impl Fn(usize, usize) -> bool) -> [u64; 2] {
    let mut groups: Vec<(usize, u64, u64)> = Vec::new();
    for &i in mine {
        match groups.iter_mut().find(|g| pair(g.0, i)) {
            Some(g) => {
                g.1 += size(i);
                g.2 = g.2.max(size(i));
            }
            None => groups.push((i, size(i), size(i))),
        }
    }
    let own = groups.iter().map(|g| g.1).sum();
    [own, groups.iter().map(|g| g.1 - g.2).sum()]
}

/// Maximum host byte overlap allowed between two alias-pool members that share `common`
/// console bytes, scaled to the smaller of each member's host size fraction.
fn allowed_overlap(common: u64, bytes_a: u64, size_a: u64, bytes_b: u64, size_b: u64) -> u64 {
    let scaled = |bytes: u64, size: u64| {
        (common.min(bytes) as u128 * size as u128 / bytes.max(1) as u128) as u64
    };
    scaled(bytes_a, size_a).min(scaled(bytes_b, size_b))
}

#[cfg(test)]
mod spare_tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn an_old_heap_is_taken_where_that_saves_a_new_one() {
        let nothing = |_: u64| 0;
        // Balanced to performance in the first 3.8 log: 861 MB there, 789 asked for.
        assert!(worth_taking(861 * MB, 789 * MB, true, nothing));
        assert!(worth_taking(861 * MB, 789 * MB, false, nothing));
        assert!(!worth_taking(1200 * MB, 789 * MB, false, nothing), "over a quarter too big, with room for a new one");
        assert!(worth_taking(1200 * MB, 789 * MB, true, nothing));
        assert!(!worth_taking(1600 * MB, 789 * MB, true, nothing), "over twice the size");
        // And back: as far as it goes, on a full card only, and not where most of it stays outside.
        assert!(worth_taking(789 * MB, 861 * MB, true, |_| 100 * MB));
        assert!(!worth_taking(789 * MB, 861 * MB, false, |_| 100 * MB));
        assert!(!worth_taking(200 * MB, 861 * MB, true, |_| 900 * MB));
    }

    #[test]
    fn a_member_lies_within_the_heap_whole_or_not_at_all() {
        let page = PAGE as u64;
        assert!(lies_within(4 * page, 2 * page, 2 * page, None));
        assert!(!lies_within(4 * page, 3 * page, 2 * page, None));
        assert!(lies_within(4 * page, 9 * page, 9 * page, Some(&[0, 3])), "tiles count, not the offset");
        assert!(!lies_within(4 * page, 0, page, Some(&[0, 4])));
        assert!(lies_within(u64::MAX, 3 * page, page, None) && lies_within(u64::MAX, 0, 0, Some(&[7])));
    }
}

#[cfg(test)]
mod alias_policy_tests {
    use super::*;
    use crate::cardmem::Figures;

    fn fixture(policy: AliasPolicy, tiled: bool) -> (Vec<Vec<[usize; 2]>>, Vec<Vec<bool>>) {
        // The first two share all their pages. The third shares only
        // one, and the last is disjoint from all the others.
        let mut pages = vec![
            vec![[0, 1], [0, 2]],
            vec![[0, 1], [0, 2]],
            vec![[0, 2], [0, 3]],
            vec![[1, 2]],
        ];
        let mut by_page = HashMap::new();
        for (i, here) in pages.iter().enumerate() {
            for &page in here {
                by_page.entry(page).or_insert_with(Vec::new).push(i);
            }
        }
        let shares = policy.sharing(&[26, 10, 28, 28], &mut pages, &by_page, tiled);
        (pages, shares)
    }

    #[test]
    fn the_titles_own_upscaler_has_its_pool_in_placed_heaps() {
        assert!(super::keeps_placed(true, false));
        assert!(!super::keeps_placed(false, false), "XeSS and FSR: the smaller of the two");
        assert!(!super::keeps_placed(true, true) && !super::keeps_placed(false, true));
    }

    #[test]
    fn the_tiled_layout_is_off_unless_asked_for() {
        assert!(!tiled_asked(None));
        assert!(!tiled_asked(Some("")));
        assert!(!tiled_asked(Some("0")));
        assert!(tiled_asked(Some("1")));
        assert!(tiled_asked(Some(" on ")));
        assert!(tiled_asked(Some("TRUE")));
    }

    #[test]
    fn water_copy_is_disjoint_in_placed_and_tiled_layouts() {
        let policy = AliasPolicy::new(None, None, None);
        assert_eq!(policy.own, [26]);
        assert!(policy.automatic);
        let p = PAGE as u64;
        let (_, placed) = fixture(policy.clone(), false);
        assert!(placed[0].iter().all(|&v| !v));
        assert!(placed.iter().all(|row| !row[0]));
        assert!(placed[1][2] && placed[2][1]);
        let sizes = [(2 * p, p), (2 * p, p), (2 * p, p), (p, p)];
        let packed: Vec<_> = sizes.iter().enumerate().map(|(address, &(size, alignment))| {
            Packed { size, alignment, heap: 0, address }
        }).collect();
        let (offsets, _) = pack(&packed, &placed, 1);
        assert_eq!(offsets, [0, 2 * p, 2 * p, 4 * p]);
        let (pages, tiled) = fixture(policy, true);
        assert_eq!(tiled, placed);
        for whole in [[false; 4], [false, true, false, false], [true, false, false, false]] {
            let (offsets, maps, _) = tile_layout(&sizes, &whole, &pages, &tiled);
            let tiles = |i: usize| {
                maps[i].clone().unwrap_or_else(|| {
                    let from = (offsets[i] / p) as u32;
                    (from..from + (sizes[i].0 / p) as u32).collect()
                })
            };
            let water = tiles(0);
            for i in 1..4 {
                assert!(tiles(i).iter().all(|t| !water.contains(t)));
            }
        }
    }

    #[test]
    fn empty_own_restores_sharing_and_explicit_lists_override_the_default() {
        let (pages, baseline) = fixture(AliasPolicy::new(Some(""), None, None), true);
        assert!(pages.iter().all(|p| !p.is_empty()));
        assert!(baseline[0][1] && baseline[0][2] && baseline[1][2]);
        assert!(baseline[3].iter().all(|&v| !v));
        let policy = AliasPolicy::new(Some("10, 28  invalid"), Some("26"), None);
        assert_eq!(policy.own, [10, 28]);
        let (_, shares) = fixture(policy, true);
        assert!(shares.iter().flatten().all(|&v| !v));
        let (_, forced) = fixture(AliasPolicy::new(Some("26"), Some("26"), Some("0")), true);
        assert!(!forced[0][1] && forced[1][2]);
    }

    #[test]
    fn whole_and_fraction_thresholds_use_the_original_guest_page_counts() {
        let (pages, shares) = fixture(AliasPolicy::new(Some(""), Some("26"), None), true);
        assert!(shares[0][1] && !shares[0][2] && shares[1][2]);
        assert!(pages[0].is_empty() || pages[2].is_empty());
        for (setting, partial) in [("0.5", true), ("0.51", false), ("2", false), ("-1", true), ("NaN", true)] {
            let (_, shares) = fixture(AliasPolicy::new(Some(""), None, Some(setting)), true);
            assert!(shares[0][1]);
            assert_eq!(shares[0][2], partial);
            assert_eq!(shares[1][2], partial);
            assert!(shares[3].iter().all(|&v| !v));
        }
    }

    #[test]
    fn automatic_isolation_keeps_streaming_reserve_on_an_eight_gib_card() {
        let auto = AliasPolicy::new(None, None, None);
        let memory = Figures { system: 8 << 30, budget: 7 << 30, used: 5 << 30 };
        let room = memory.target() - memory.used - memory.reserve();
        assert!(auto.fits(Some(memory), room));
        assert!(!auto.fits(Some(memory), room + 1));
        assert!(!auto.fits(Some(Figures { used: 8 << 30, ..memory }), 1));
        assert!(!auto.fits(None, 1));
        let forced = AliasPolicy::new(Some("26"), None, None);
        assert!(forced.fits(None, 1));
    }
}

#[cfg(test)]
mod reset_tests {
    use super::*;

    fn layout(placement: u64, key: u64) -> Layout {
        Layout {
            range: (0, PAGE),
            placement,
            cut: Arc::new(Cut { heaps: Vec::new(), starts: Vec::new(), group: None }),
            kept: false,
            places: HashMap::new(),
            released: vec![key],
        }
    }

    #[test]
    fn reset_views_require_both_recording_grace_and_completed_submissions() {
        let mut reset = ResetViews::default();
        reset.add(&mut layout(1, 42), 2, 10);
        assert!(reset.take(12, (50, 50)).is_none());
        assert!(reset.take(13, (60, 59)).is_none());
        assert_eq!(reset.take(14, (60, 60)), Some(HashSet::from([42])));
        assert!(reset.take(15, (61, 61)).is_none());
    }

    #[test]
    fn reset_views_ignore_current_ranges_and_wait_for_the_latest_reset() {
        let mut reset = ResetViews::default();
        let mut active = layout(2, 22);
        reset.add(&mut active, 2, 10);
        assert!(reset.keys.is_empty());
        assert_eq!(active.released, [22]);
        reset.add(&mut layout(1, 11), 2, 10);
        reset.add(&mut active, 3, 12);
        assert!(reset.take(14, (60, 60)).is_none());
        assert_eq!(reset.take(15, (60, 60)), Some(HashSet::from([11, 22])));
    }

    /// Shiraz: views of an object of a replaced placement, let go of after
    /// its layout went, are cleared at the next pass like the rest.
    #[test]
    fn late_views_of_a_replaced_placement_are_cleared_after_the_grace() {
        let mut reset = ResetViews::default();
        reset.add_late(Vec::new(), 10);
        assert_eq!(reset.after, 0);
        reset.add_late(vec![7, 8], 20);
        assert!(reset.take(22, (5, 5)).is_none());
        reset.add(&mut layout(1, 9), 2, 21);
        assert!(reset.take(23, (5, 5)).is_none());
        assert_eq!(reset.take(24, (5, 5)), Some(HashSet::from([7, 8, 9])));
        assert!(super::superseded_member(1, 2, true));
        assert!(!super::superseded_member(2, 2, true));
        assert!(!super::superseded_member(1, 2, false));
        assert!(super::late_views_asked(None));
        assert!(super::late_views_asked(Some("1")));
        assert!(!super::late_views_asked(Some(" 0")));
    }
}

#[cfg(test)]
mod overlap_tests {
    use super::{
        allowed_overlap, incompatible_float_alias, incompatible_tiled_2d_pair, isolate_tiled_conflicts, same_spans,
        tile_layout, tile_layout_with, PAGE,
    };

    #[test]
    fn isolated_members_that_may_share_count_only_beyond_their_largest() {
        let sizes = [10u64, 10, 4, 10];
        // 0, 1 and 3 may share; 2 shares with none.
        let pair = |a: usize, b: usize| a != 2 && b != 2;
        assert_eq!(super::isolated_could_share(&[0, 1, 2, 3], |i| sizes[i], pair), [34, 20]);
        assert_eq!(super::isolated_could_share(&[2], |i| sizes[i], pair), [4, 0]);
        assert_eq!(super::isolated_could_share(&[], |i| sizes[i], pair), [0, 0]);
    }

    #[test]
    fn same_spans_only_where_every_shared_page_has_the_same_bytes() {
        let (p, q) = ([0, 1], [0, 2]);
        assert!(same_spans(&[(p, 0, PAGE), (q, 0, 0x8000)], &[(p, 0, PAGE), (q, 0, 0x8000)]));
        // Pages the other does not have do not count.
        assert!(same_spans(&[(p, 0, PAGE)], &[(p, 0, PAGE), (q, 0, 0x100)]));
        // Half of a page each: the focus slow-motion's blocks.
        assert!(!same_spans(&[(p, 0, 0x8000)], &[(p, 0x8000, PAGE)]));
        assert!(!same_spans(&[(p, 0, PAGE)], &[(p, 0, 0x8000)]));
    }

    #[test]
    fn strict_tiles_past_the_pages_go_on_empty_tiles() {
        // Member 0 has one page and two tiles; member 1 shares that page.
        let sizes = [(2 * PAGE as u64, PAGE as u64), (PAGE as u64, PAGE as u64)];
        let whole = [false, false];
        let pages_of = vec![vec![[0, 0]], vec![[0, 0]]];
        let shares = vec![vec![false, true], vec![true, false]];
        let (_, maps, top) = tile_layout_with(&sizes, &whole, &pages_of, &shares, true);
        let m0 = maps[0].as_ref().unwrap();
        let m1 = maps[1].as_ref().unwrap();
        assert_eq!(m0[0], m1[0], "the shared page is one tile");
        assert!(!m1.contains(&m0[1]), "the extra tile is member 0's alone");
        assert_eq!(top, 2);
        let (_, maps, _) = tile_layout(&sizes, &whole, &pages_of, &shares);
        assert_eq!(maps[0].as_ref().unwrap().len(), 2);
    }

    #[test]
    fn isolate_tiled_conflicts_prevents_cascading_detachments_and_clears_shares() {
        // VODKA 16437d323 (#4803)'s test.
        let sizes = [8 << 20, 4 << 20, 16 << 20, 4 << 20];
        let mut conflicts = [(0, 1), (0, 2)];
        let mut pages_of = vec![
            vec![[0, 0], [0, 1]],
            vec![[0, 0]],
            vec![[0, 0], [0, 1], [0, 2], [0, 3]],
            vec![[0, 0]],
        ];
        let mut shares = vec![vec![false; 4]; 4];
        for i in 0..4 {
            for j in 0..4 {
                shares[i][j] = i != j;
            }
        }
        let isolated = isolate_tiled_conflicts(&sizes, &mut conflicts, &mut pages_of, &mut shares);
        assert_eq!(isolated, 1);
        assert!(pages_of[0].is_empty(), "intermediate texture B should be detached");
        assert!(!pages_of[1].is_empty(), "smaller texture C must not be detached by B");
        assert!(!pages_of[2].is_empty(), "largest texture A remains shared");
        assert!(!pages_of[3].is_empty(), "compatible texture D remains shared");
        for k in 0..4 {
            assert!(!shares[0][k] && !shares[k][0], "detached B row/col must be cleared");
        }
        assert!(shares[1][3] && shares[3][1], "compatible C/D pair stays shared");
    }

    #[test]
    fn shoreline_float_views_cannot_share_a_partial_allocation() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let storage = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let target = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            Flags: storage.Flags | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..storage
        };
        let full = 4 << 20;
        let part = 960 << 10;
        assert!(incompatible_float_alias((&storage, full), (&target, part), part));
        assert!(incompatible_float_alias((&target, part), (&storage, full), part));
        assert!(!incompatible_float_alias((&storage, full), (&target, full), full));
        assert!(incompatible_tiled_2d_pair((&storage, full), (&target, part), || part));
        assert!(!incompatible_tiled_2d_pair((&storage, full), (&target, full), || full));
        let mask = D3D12_RESOURCE_DESC { Format: DXGI_FORMAT_R8_UNORM, ..target };
        assert!(!incompatible_float_alias((&storage, full), (&mask, part), part));
        let sampled = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..target };
        assert!(!incompatible_float_alias((&storage, full), (&sampled, part), part));
    }

    #[test]
    fn tiled_hdr_float_cross_format_pairs_cannot_partially_alias() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let hdr16 = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let hdr11 = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..hdr16
        };
        let hdr32 = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..hdr16
        };
        let full = 4 << 20;
        let part = 1 << 20;
        assert!(incompatible_tiled_2d_pair((&hdr16, full), (&hdr11, part), || panic!("unequal sizes")));
        assert!(incompatible_tiled_2d_pair((&hdr11, part), (&hdr16, full), || part));
        assert!(incompatible_tiled_2d_pair((&hdr32, full), (&hdr16, part), || part));
        assert!(incompatible_tiled_2d_pair((&hdr32, full), (&hdr11, full), || part));
        // Full overlap or same-format pairs are still allowed to share tiles.
        assert!(!incompatible_tiled_2d_pair((&hdr16, full), (&hdr11, full), || full));
        assert!(!incompatible_tiled_2d_pair((&hdr16, full), (&hdr16, part), || part));
        // HDR paired with non-HDR UNORM stays shared to keep the tiled heap compact.
        let r8 = D3D12_RESOURCE_DESC { Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..hdr11 };
        let sampled = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..hdr11 };
        let volume = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D, ..hdr11 };
        for other in [r8, sampled, volume] {
            assert!(!incompatible_tiled_2d_pair((&hdr16, full), (&other, full), || panic!("unneeded page scan")));
        }
        // Placed heaps retain the narrower shoreline rule.
        assert!(!incompatible_float_alias((&hdr16, full), (&hdr11, part), part));
    }

    #[test]
    fn detached_tiled_partner_gets_disjoint_tiles_when_shares_cleared() {
        let p = PAGE as u64;
        let sizes = [(4 * p, p), (2 * p, p)];
        let whole = [false, false];
        // Member 1 detached from shared guest page indices and `shares` cleared.
        let pages_of = vec![vec![[0, 0], [0, 1], [0, 2], [0, 3]], Vec::new()];
        let shares = vec![vec![false; 2]; 2];
        let (_offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
        let a = maps[0].as_ref().unwrap();
        let b = maps[1].as_ref().unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(b.len(), 2);
        assert!(b.iter().all(|t| !a.contains(t)), "incompatible pair must not share tiles: {a:?} vs {b:?}");
        assert_eq!(top, 6);
    }

    #[test]
    fn allowed_overlap_scales_common_console_bytes_to_host_size() {
        // 1 MiB shared out of a 4 MiB (host 4 MiB) and 2 MiB (host 3 MiB) member -> min(1 MiB, 1.5 MiB) = 1 MiB.
        assert_eq!(allowed_overlap(1 << 20, 4 << 20, 4 << 20, 2 << 20, 3 << 20), 1 << 20);
        // Zero common bytes allows zero host overlap even if pages touch.
        assert_eq!(allowed_overlap(0, 4 << 20, 4 << 20, 2 << 20, 2 << 20), 0);
        // Full overlap caps at the smaller member's host size.
        assert_eq!(allowed_overlap(2 << 20, 4 << 20, 4 << 20, 2 << 20, 2 << 20), 2 << 20);
    }
}

#[cfg(test)]
mod placed_position_tests {
    use super::{place_limited, place_limited_in, Limited, Shared, PAGE};
    use std::collections::HashMap;

    fn member(size: u64, bytes: u64, address: usize) -> Limited {
        Limited { size, alignment: PAGE as u64, heap: 0, address, bytes }
    }

    /// Member 0 holds members 1 and 2 on the console, 1 at `at1` and 2 at
    /// the start; 1 and 2 share nothing.
    fn nested(at1: u64, scale: u64) -> (Vec<Limited>, Vec<Vec<bool>>, HashMap<(usize, usize), Shared>) {
        let p = PAGE as u64;
        let ones = vec![member(4 * p * scale, 4 * p, 0), member(p * scale, p, 1), member(p * scale, p, 2)];
        let mut shares = vec![vec![false; 3]; 3];
        let mut geo = HashMap::new();
        for (k, at) in [(1, at1), (2, 0)] {
            shares[0][k] = true;
            shares[k][0] = true;
            geo.insert((0, k), Shared { first: (at, 0), mine: (at, at + p), theirs: (0, p) });
            geo.insert((k, 0), Shared { first: (0, at), mine: (0, p), theirs: (at, at + p) });
        }
        (ones, shares, geo)
    }

    fn allow_all(_: usize, _: usize) -> u64 {
        u64::MAX
    }

    #[test]
    fn a_member_inside_another_goes_where_the_console_has_it() {
        let p = PAGE as u64;
        let (ones, shares, geo) = nested(2 * p, 1);
        let (offsets, placed) = place_limited(&ones, &shares, allow_all, &geo, 1, true);
        assert_eq!(offsets, [0, 2 * p, 0]);
        let top = placed[0].iter().map(|x| x.1).max().unwrap();
        assert_eq!(top, 4 * p, "no more memory than the console layout");
    }

    #[test]
    fn switched_off_it_is_the_old_layout() {
        let p = PAGE as u64;
        let (ones, shares, geo) = nested(2 * p, 1);
        let (offsets, _) = place_limited(&ones, &shares, allow_all, &geo, 1, false);
        assert_eq!(offsets, [0, 0, p], "1.9.1 laid member 1 over member 0's start");
    }

    #[test]
    fn host_scaling_keeps_the_relative_place() {
        let p = PAGE as u64;
        let (ones, shares, geo) = nested(2 * p, 2);
        let (offsets, _) = place_limited(&ones, &shares, allow_all, &geo, 1, true);
        assert_eq!(offsets, [0, 4 * p, 0]);
    }

    #[test]
    fn a_member_that_cannot_line_up_with_its_partner_is_kept_apart() {
        let p = PAGE as u64;
        // Member 1 (2 pages) shares only its second page with member 0's
        // last page; its first page is elsewhere on the console, so on the
        // host it can neither overlap member 0's start nor its third page.
        let ones = vec![member(4 * p, 4 * p, 0), member(2 * p, 2 * p, 1)];
        let shares = vec![vec![false, true], vec![true, false]];
        let mut geo = HashMap::new();
        geo.insert((0, 1), Shared { first: (3 * p, p), mine: (3 * p, 4 * p), theirs: (p, 2 * p) });
        geo.insert((1, 0), Shared { first: (p, 3 * p), mine: (p, 2 * p), theirs: (3 * p, 4 * p) });
        let (offsets, _) = place_limited(&ones, &shares, |_, _| p, &geo, 1, true);
        assert_eq!(offsets, [0, 4 * p]);
    }

    #[test]
    fn another_order_is_taken_only_where_it_needs_less_and_keeps_strangers_apart() {
        let p = PAGE as u64;
        let top = |placed: &[(u64, u64, usize)]| placed.iter().map(|x| x.1).max().unwrap();
        let mut seed = 7u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % n
        };
        let mut better = 0;
        for _ in 0..200 {
            let n = 4 + next(8) as usize;
            let ones: Vec<Limited> = (0..n).map(|i| member(p * u64::from(1 + next(9)), p, i)).collect();
            let mut shares = vec![vec![false; n]; n];
            for i in 0..n {
                for j in 0..i {
                    let both = next(2) == 0;
                    (shares[i][j], shares[j][i]) = (both, both);
                }
            }
            let mut by_size: Vec<usize> = (0..n).collect();
            by_size.sort_by_key(|&i| (std::cmp::Reverse(ones[i].size), ones[i].address));
            let (_, old) = place_limited_in(&by_size, &ones, &shares, allow_all, &HashMap::new(), 1, false);
            let (offsets, new) = place_limited(&ones, &shares, allow_all, &HashMap::new(), 1, false);
            assert!(top(&new[0]) <= top(&old[0]));
            better += usize::from(top(&new[0]) < top(&old[0]));
            assert_eq!(new[0].len(), n);
            for &(from, to, i) in &new[0] {
                assert_eq!((from, to - from), (offsets[i], ones[i].size));
                assert!(new[0].iter().all(|&(f, t, j)| i == j || shares[i][j] || t <= from || f >= to));
            }
        }
        assert!(better > 0, "none of 200 pools came out smaller");
    }

    #[test]
    fn members_with_nothing_in_common_stay_apart() {
        let p = PAGE as u64;
        let ones = vec![member(2 * p, 2 * p, 0), member(p, p, 1)];
        let shares = vec![vec![false, true], vec![true, false]];
        let (offsets, _) = place_limited(&ones, &shares, |_, _| 0, &HashMap::new(), 1, true);
        assert_eq!(offsets, [0, 2 * p]);
    }
}

#[cfg(test)]
mod tiled_layout_tests {
    // Ported from larpcity/larp#5693.
    use super::*;

    #[test]
    fn a_resources_tiles_go_to_the_heap_in_runs() {
        let ranges = |tiles: &[u32]| poolpieces::runs(&[0], tiles).into_iter().flat_map(|r| r.firsts.into_iter().zip(r.counts)).collect::<Vec<_>>();
        assert_eq!(ranges(&[4, 5, 6, 0, 1, 9]), vec![(4, 3), (0, 2), (9, 1)]);
        assert_eq!(ranges(&[]), vec![]);
        assert_eq!(ranges(&[7, 7]), vec![(7, 1), (7, 1)]);
    }

    #[test]
    fn members_overlap_only_where_they_share_a_page() {
        let one = |size: u64, address: usize| Packed { size, alignment: 1, heap: 0, address };
        // A (8) shares with C (4); B (6) with none; D has no bytes.
        let ones = [one(8, 0), one(6, 1), one(4, 2), one(0, 3)];
        let mut shares = vec![vec![false; 4]; 4];
        shares[0][2] = true;
        shares[2][0] = true;
        let (offsets, placed) = pack(&ones, &shares, 1);
        assert_eq!(offsets[..3], [0, 8, 0]);
        assert_eq!(placed[0].iter().map(|p| p.1).max(), Some(14));
        assert_eq!(placed[0].len(), 3);
    }

    #[test]
    fn page_neighbours_with_no_common_bytes_get_tiles_of_their_own() {
        const T: u64 = PAGE as u64;
        // Two small targets side by side in one console page: each host
        // copy is one full tile. Shared, both land on the page's tile.
        let sizes = [(T, T), (T, T)];
        let whole = [false, false];
        let shared = vec![vec![false, true], vec![true, false]];
        let pages_of = vec![vec![[1, 1]], vec![[1, 1]]];
        let (_, maps, _) = tile_layout(&sizes, &whole, &pages_of, &shared);
        assert_eq!(maps[0], maps[1], "the overwrite the fix removes");
        // Kept apart (shares off, the smaller detached from the page),
        // they never meet on a tile.
        let apart = vec![vec![false; 2]; 2];
        let pages_of = vec![vec![[1, 1]], Vec::new()];
        let (_, maps, top) = tile_layout(&sizes, &whole, &pages_of, &apart);
        assert_ne!(maps[0], maps[1]);
        assert_eq!(top, 2);
    }

    #[test]
    fn a_heap_tile_holds_only_members_that_share_a_page() {
        const T: u64 = PAGE as u64;
        let page = |n: usize| [1, n];
        // 0: placed whole (depth), two tiles over pages 1 and 2. 1: three
        // tiles over page 1 alone; shares with 0. 2: one tile over page 3.
        let sizes = [(2 * T, T), (3 * T, T), (T, T)];
        let whole = [true, false, false];
        let pages_of = vec![vec![page(1), page(2)], vec![page(1)], vec![page(3)]];
        let mut shares = vec![vec![false; 3]; 3];
        shares[0][1] = true;
        shares[1][0] = true;
        let (offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
        // The whole one on its own pages; 1 over its page, then on 0's
        // second tile (they share), then a new tile (not 2's).
        assert_eq!(offsets[0], 0);
        assert!(maps[0].is_none());
        assert_eq!(maps[1].as_deref(), Some(&[0, 1, 3][..]));
        assert_eq!(maps[2].as_deref(), Some(&[2][..]));
        assert_eq!(top, 4);
        // Sound: no tile holds two members that do not share.
        let mut on = vec![Vec::new(); top as usize];
        for t in 0..2 {
            on[t].push(0);
        }
        for (i, map) in maps.iter().enumerate() {
            for &t in map.iter().flatten() {
                on[t as usize].push(i);
            }
        }
        assert!(on.iter().all(|there| there.iter().all(|&i| there.iter().all(|&j| i == j || shares[i][j]))));
    }

    #[test]
    fn random_pools_never_put_members_that_share_nothing_on_one_tile() {
        const T: u64 = PAGE as u64;
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..200 {
            let n = 2 + rnd(30) as usize;
            let pool = 4 + rnd(60) as usize;
            let mut sizes = Vec::new();
            let mut whole = Vec::new();
            let mut pages_of: Vec<Vec<[usize; 2]>> = Vec::new();
            for _ in 0..n {
                let count = 1 + rnd(8) as usize;
                let mut its: Vec<[usize; 2]> = Vec::new();
                for _ in 0..count {
                    let page = [0, rnd(pool as u64) as usize];
                    if !its.contains(&page) {
                        its.push(page);
                    }
                }
                // Host copies larger or smaller than the title's pages.
                let tiles = (its.len() as u64 + rnd(4)).saturating_sub(1).max(1);
                sizes.push((tiles * T, T << rnd(2)));
                whole.push(rnd(4) == 0);
                pages_of.push(its);
            }
            let mut shares = vec![vec![false; n]; n];
            for i in 0..n {
                for j in 0..n {
                    shares[i][j] = i != j && pages_of[i].iter().any(|p| pages_of[j].contains(p));
                }
            }
            let (offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
            let mut on: Vec<Vec<usize>> = vec![Vec::new(); top as usize];
            for i in 0..n {
                if whole[i] {
                    assert!(maps[i].is_none());
                    assert_eq!(offsets[i] % sizes[i].1, 0, "a whole one keeps its alignment");
                    for t in offsets[i] / T..(offsets[i] + sizes[i].0).div_ceil(T) {
                        on[t as usize].push(i);
                    }
                } else {
                    let map = maps[i].as_ref().unwrap();
                    assert_eq!(map.len() as u64, sizes[i].0 / T, "every tile mapped");
                    let mut seen = map.clone();
                    seen.sort_unstable();
                    seen.dedup();
                    assert_eq!(seen.len(), map.len(), "no two of a member's tiles on one heap tile");
                    for &t in map {
                        on[t as usize].push(i);
                    }
                }
            }
            for there in &on {
                for &i in there {
                    for &j in there {
                        assert!(i == j || shares[i][j], "members {i} and {j} share no page but a tile");
                    }
                }
            }
        }
    }

    #[test]
    fn a_reserved_texture_is_made_in_tiles_and_a_buffer_as_it_is() {
        let texture = D3D12_RESOURCE_DESC {
            Dimension: windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 65536,
            ..Default::default()
        };
        assert_eq!(reserved_desc(&texture).Layout, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE);
        assert_eq!(reserved_desc(&texture).Alignment, 0);
        let buffer = buffer_desc(1 << 16);
        assert_eq!(reserved_desc(&buffer).Layout, buffer.Layout);
    }
}

#[cfg(test)]
mod pooled_tests {
    // Ported from LarpCity larp 3f516a15 (GPL-3.0).
    use super::held;
    use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_MORE_DATA, DXGI_ERROR_NOT_FOUND};

    #[test]
    fn a_size_query_finds_the_pool_with_either_answer() {
        assert!(held(&Ok(()), 8));
        assert!(held(&Err(DXGI_ERROR_MORE_DATA.into()), 8));
        assert!(!held(&Ok(()), 0));
        assert!(!held(&Err(DXGI_ERROR_MORE_DATA.into()), 0));
        assert!(!held(&Err(DXGI_ERROR_NOT_FOUND.into()), 0));
        assert!(!held(&Err(DXGI_ERROR_NOT_FOUND.into()), 8));
    }
}
