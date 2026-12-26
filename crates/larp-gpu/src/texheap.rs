//! Host textures for the textures the title places, cut from heaps that
//! stay.
//!
//! A committed texture is an allocation of the graphics kernel's on
//! Microsoft's runtime, and the title places textures by the thousand a
//! second while it streams: a capture of a drive had 171,774 of them in
//! 150 s at 0.31 ms each on the title's render thread, 72% of the time of
//! its long frames. A texture placed in a heap that
//! is there already asks the kernel for nothing.
//!
//! The heaps and their pieces are D3D12 Memory Allocator's (`d3d12ma/`,
//! built by `build.rs`). The shim keeps separate pools by size and use,
//! and takes a piece back when the host destroys the texture placed in it
//! (the piece is the texture's private data).
//!
//! Whether a heap may be made for a texture is the budget's word
//! (`crate::cardmem::may_grow`): while the card's use with one more heap is
//! at or under the target, it may; from there a texture takes free space of
//! the heaps there are, which `crate::mips` holds free by dropping kept
//! textures. A texture that finds no room there has a heap made all the
//! same, counted: it is one the title shows. A texture larger than a heap
//! has a heap of its own, counted.
//!
//! A texture that takes 128 KiB or less at the default 64 KiB is placed
//! on 4 KiB instead where the host allows it and it then takes less
//! (`d3d12ma/shim.cpp` `on_4k`): the title streams tens of thousands of
//! textures smaller than 64 KiB, and at the default each takes that. They
//! have heaps of their own, so that their coming and going leaves the
//! larger textures' heaps whole spaces.
//! Counted with the budget's line (`crate::cardmem`).
//!
//! The layer lets a texture go only once the submissions that name
//! it have finished, so a piece is not taken again while the card may use
//! it. A piece holds what the texture before it held: the levels a
//! placement shows are uploaded before they are read
//! (`crate::texevents`).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4};
use windows::core::{HRESULT, Interface};

unsafe extern "C" {
    fn larp_d3d12ma_create(device: *mut c_void, adapter: *mut c_void, block: u64, flags: u32, heaps: *mut *mut c_void) -> HRESULT;
    fn larp_d3d12ma_texture(
        heaps: *mut c_void,
        device: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        state: i32,
        grow: i32,
        far: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_bytes(heaps: *mut c_void, all: *mut u64, taken: *mut u64);
    fn larp_d3d12ma_far(heaps: *mut c_void, far_bytes: *mut u64, far_taken: *mut u64, near_bytes: *mut u64, near_taken: *mut u64);
    fn larp_d3d12ma_blocks(heaps: *mut c_void, count: *mut u64, bytes: *mut u64);
    fn larp_d3d12ma_ram_pool(heaps: *mut c_void, device: *mut c_void, ram_blocks: u32, way: *mut u32);
    fn larp_d3d12ma_ram(heaps: *mut c_void, count: *mut u64, bytes: *mut u64, taken: *mut u64);
    // LarpCity PR #5691: heap compaction.
    fn larp_d3d12ma_where(heaps: *mut c_void, texture: *mut c_void, heap: *mut u64, taken: *mut u64, size: *mut u64);
    fn larp_d3d12ma_sparse(heaps: *mut c_void, most: u64, sparse: *mut u64, cap: u64, count: *mut u64, free: *mut u64);
    fn larp_d3d12ma_relocate(
        heaps: *mut c_void,
        device: *mut c_void,
        old: *mut c_void,
        state: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
    ) -> HRESULT;
    #[cfg(test)]
    fn larp_d3d12ma_info_key_equal(a: *const D3D12_RESOURCE_DESC, b: *const D3D12_RESOURCE_DESC) -> i32;
}

/// `larp_d3d12ma_create`'s flags (`d3d12ma/shim.cpp`).
const INFO_CACHE: u32 = 1;
const NARROW_SEARCH: u32 = 2;
/// Shiraz 3.4: the far twins of the pools ([`far_textures`]).
const FAR_POOLS: u32 = 4;

/// Whether the device's answers for a description are kept, and a
/// texture's bytes taken from its placing.
fn info_cache() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_TEXTURE_ALLOC_INFO_CACHE", "placed textures' allocation info asked once")
}

/// Whether the allocator's search of a heap looks only where a texture could fit.
fn narrow_search() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_TEXHEAP_FAST_SEARCH", "placed textures' heap search narrowed")
}

fn allocator_flags() -> u32 {
    u32::from(info_cache()) * INFO_CACHE | u32::from(narrow_search()) * NARROW_SEARCH | u32::from(far_textures()) * FAR_POOLS
}

/// Shiraz 3.4 (`SHIRAZ_FAR_TEXTURES=1`, off by default): far textures go off the card first.
///
/// Every streamed texture is placed in the same heaps whatever its distance, and the heaps all stay
/// at Windows' default residency priority, so with the card past its budget Windows has nothing to
/// tell a texture in front of the camera from one far off when it moves memory to the PC's. With
/// this on, the shim has a far twin of each pool of textures that are no targets
/// (`d3d12ma/shim.cpp` `far_twin`), whose heaps are made at a priority under the default, and a mip
/// handle's texture that holds only the title's coarsest levels (`crate::texevents::Hosted`, from
/// [`FAR_FIRST_LEVEL`]) is placed there: in a twin's heaps, else in the free space of its own pool's
/// heaps, and a heap made for it is the twin's. So no heap is made that would not be made without
/// it, and no texture is moved or made smaller: the picture is the same. A texture whose band
/// changes is a new texture of the title's (a change of its own, `crate::mips`), placed by its own
/// levels; one moved by the heap compaction stays in its pool. The textures the title loads whole
/// and the targets keep their place and priority. Its line: [`far_line`].
pub(crate) fn far_textures() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        // Never with Benchmark mode, whose runs are compared with the reviewers' rubric.
        // Shiraz 3.4: off unless `SHIRAZ_FAR_TEXTURES=1`. It changes which memory Windows moves
        // off the card first, as 3.3's ranks did, and 3.4 goes back to 3.2's handling of that.
        let on = std::env::var("SHIRAZ_FAR_TEXTURES").is_ok_and(|v| v.trim() == "1") && !crate::bench::on();
        tracing::info!(on, "placed textures: far streamed textures leave the card first (SHIRAZ_FAR_TEXTURES=1 turns it on)");
        on
    })
}

/// An on-by-default switch's value: off for 0, off, false or no.
pub(crate) fn switch_off(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|v| ["0", "off", "false", "no"].iter().any(|w| v.eq_ignore_ascii_case(w)))
}

/// Shiraz 3.4: the first title level from which a mip handle's texture is far ([`far_textures`]).
/// The title asks for a streamed texture's levels by band, one level a band, 3 the finest and
/// nearest (`apps/larp` `hooks.rs` `stream_band`), so a texture whose first level is 3 is in the
/// coarsest band the title or the streaming pressure (`crate::cardmem` `adaptive_drop`) left it.
pub(crate) const FAR_FIRST_LEVEL: u32 = 3;

std::thread_local! {
    /// Set while a far texture is placed on this thread ([`placing_far`]).
    static FAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Shiraz 3.4: `place` with the textures it places in a heap on this thread asked for a far twin's
/// heaps ([`far_textures`]).
pub(crate) fn placing_far<T>(place: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            FAR.with(|f| f.set(self.0));
        }
    }
    let _back = Back(FAR.with(|f| f.replace(true)));
    place()
}

/// Shiraz 3.4 ([`far_textures`]): for the 30 s card memory line by Windows' counters
/// (`crate::gpucounters`), beside what Windows moved off the card: the far textures' MB and their
/// heaps' at the lower priority, the other streamed textures' at the default.
pub(crate) fn far_line() -> Option<String> {
    let [fb, ft, nb, nt, placed] = far()?;
    let mb = |b: u64| b >> 20;
    Some(format!(
        "below normal {} MB in {} MB of heaps ({placed} placed so far), normal {} MB in {} MB of heaps",
        mb(ft),
        mb(fb),
        mb(nt),
        mb(nb)
    ))
}

/// Shiraz 3.4: placed far ([`far_textures`]) since the start.
static FAR_PLACED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Shiraz 3.4 ([`far_textures`]): the far twins' heaps and the bytes taken in them, the same of the
/// other pools of textures that are no targets, and the far textures placed since the start; `None`
/// with it off or before the first texture.
pub(crate) fn far() -> Option<[u64; 5]> {
    if !far_textures() {
        return None;
    }
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut fb, mut ft, mut nb, mut nt) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_far(allocator.raw, &mut fb, &mut ft, &mut nb, &mut nt) };
    Some([fb, ft, nb, nt, FAR_PLACED.load(std::sync::atomic::Ordering::Relaxed)])
}

// Larger blocks amortize driver heap creation, but each size pool can
// retain an empty block and compaction waits for three top blocks of slack.
// The choice lasts for the run. Allow for a 10-12 GiB launch budget falling
// below 10 GiB while streaming (#871), even with ample room at startup.
const BLOCK: u64 = 64 << 20;
const BLOCK_COMPACT: u64 = 32 << 20;
const BLOCK_STREAMING: u64 = 128 << 20;

fn select_block_size(override_mb: Option<&str>, figures: Option<crate::cardmem::Figures>) -> u64 {
    if let Some(raw) = override_mb
        && let Ok(mb) = raw.trim().parse::<u64>()
        && (8..=256).contains(&mb)
    {
        return mb << 20;
    }
    match figures {
        Some(f) if f.budget < 10 << 30 || f.target().saturating_sub(f.used) < 4 << 30 => {
            BLOCK_COMPACT
        }
        Some(f) if f.budget > 12 << 30 => BLOCK_STREAMING,
        _ => BLOCK,
    }
}

/// The heap size of the pools now: the allocator's base block
/// (`Allocator::block`), or the default before the first texture.
/// (`crate::mips` `compact` sizes the stranded space by it.)
pub(crate) fn block() -> u64 {
    ALLOCATOR.get().and_then(|a| a.as_ref()).map_or(BLOCK, |a| a.block)
}

/// The allocator and its pools (the shim's `Heaps`), kept for the run.
struct Allocator {
    raw: *mut c_void,
    block: u64,
}
// SAFETY: D3D12 Memory Allocator's allocator is made for use from any
// thread (its own locks).
unsafe impl Send for Allocator {}
// SAFETY: as above.
unsafe impl Sync for Allocator {}

static ALLOCATOR: OnceLock<Option<Allocator>> = OnceLock::new();

fn allocator(host: &crate::host::Host) -> Option<&'static Allocator> {
    if let Some(a) = ALLOCATOR.get() {
        return a.as_ref();
    }
    // Query budget before entering `OnceLock::get_or_init` to avoid any re-entrancy
    // through `cardmem::look() -> texheap::bytes()`.
    let override_mb = std::env::var("LARP_TEX_BLOCK_MB").ok();
    let block = select_block_size(override_mb.as_deref(), crate::cardmem::figures());
    ALLOCATOR
        .get_or_init(|| {
            // SAFETY: plain queries and object creation; the allocator
            // holds the device and the adapter it is given.
            let made = unsafe {
                (|| -> windows::core::Result<Allocator> {
                    let adapter: IDXGIAdapter = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))?
                        .EnumAdapterByLuid(host.device.GetAdapterLuid())?;
                    let mut allocator = std::ptr::null_mut();
                    larp_d3d12ma_create(host.device.as_raw(), adapter.as_raw(), block, allocator_flags(), &mut allocator).ok()?;
                    // Darner's Reverse ReBAR (`crate::rrb`): its pool of heaps in the PC's memory.
                    let ram_blocks = u32::try_from(rrb_mb().div_ceil(block >> 20)).unwrap_or(u32::MAX);
                    if ram_blocks > 0 {
                        let mut way = 0u32;
                        larp_d3d12ma_ram_pool(allocator, host.device.as_raw(), ram_blocks, &mut way);
                        match way {
                            0 => tracing::warn!("Reverse ReBAR: the device takes no texture heap in the PC's memory: it is off"),
                            w => tracing::info!(
                                rrb = "on",
                                most_mb = u64::from(ram_blocks) * (block >> 20),
                                way = if w == 1 { "no CPU access" } else { "write-combined" },
                                "Reverse ReBAR: streamed textures past its line go to the PC's memory, up to this much \
                                 (SHIRAZ_RRB, SHIRAZ_RRB_MB)"
                            ),
                        }
                    }
                    Ok(Allocator { raw: allocator, block })
                })()
            };
            match made {
                Ok(allocator) => {
                    tracing::info!(
                        "placed textures: host textures cut from D3D12 Memory Allocator's size-segregated pools \
                         (top block {} MiB)",
                        block >> 20
                    );
                    Some(allocator)
                }
                Err(e) => {
                    tracing::error!(error = %e, "placed textures: no allocator for their host textures: none is made");
                    None
                }
            }
        })
        .as_ref()
}

/// A host texture of `desc` (the host's layout) in `state`, placed in a
/// piece of a heap of the allocator's (module comment: whether one may be
/// made for it). `None`, said once, if the allocator or the host refuses
/// it.
#[track_caller]
pub(crate) fn texture(
    host: &crate::host::Host,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<(ID3D12Resource, u64)> {
    let allocator = allocator(host)?;
    let mut texture = std::ptr::null_mut();
    let (mut bytes, mut how, mut saved) = (0u64, 0u32, 0u64);
    // Darner's Reverse ReBAR (`crate::rrb`): no new card heap past its line, so a texture that finds
    // no room in the card's heaps goes to the PC's memory.
    let grow = crate::cardmem::may_grow(allocator.block)
        && (!crate::rrb::on() || crate::cardmem::rrb_room(allocator.block, false));
    // Shiraz 3.4 ([`far_textures`]): never set with it off.
    let far = FAR.with(std::cell::Cell::get) && far_textures();
    // SAFETY: the allocator and the device are live; `desc` is a whole
    // description the caller holds; the out pointers are ours.
    let made = unsafe {
        larp_d3d12ma_texture(
            allocator.raw,
            host.device.as_raw(),
            desc,
            state.0,
            grow.into(),
            far.into(),
            &mut texture,
            &mut bytes,
            &mut how,
            &mut saved,
        )
    };
    if made.is_err() || texture.is_null() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::error!(
                error = %windows::core::Error::from(made),
                bytes,
                "placed textures: a host texture could not be placed in a heap: none is made (said once)"
            );
        });
        return None;
    }
    if how & 8 != 0 {
        let n = RRB_PLACED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n.is_power_of_two() {
            let [heaps, mb, taken] = rrb().unwrap_or_default();
            tracing::info!(textures = n, heaps, heaps_mb = mb >> 20, in_use_mb = taken >> 20, "Reverse ReBAR: a texture placed in the PC's memory");
        }
    }
    match how & 3 {
        1 => crate::cardmem::add(crate::cardmem::PAST_TARGET, 1),
        2 => crate::cardmem::add(crate::cardmem::OWN_HEAP, 1),
        _ => {}
    }
    crate::cardmem::add(crate::cardmem::PLACED, 1);
    if far {
        FAR_PLACED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if how & 4 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_SMALL, 1);
        crate::cardmem::add(crate::cardmem::PLACED_SMALL_SAVED, saved);
    }
    crate::made::at("texture placed in a heap", bytes);
    // SAFETY: a reference the call gave us.
    Some((unsafe { ID3D12Resource::from_raw(texture) }, bytes))
}

/// The bytes of the heaps on the card and, of them, those in pieces taken
/// (the allocator's own counts); `None` before the first texture. A piece
/// given back is free space of its heap, for the next texture: the heap
/// itself goes back to the system only when it is empty, so letting
/// textures go lowers the second figure and, as a rule, not the card's
/// memory in use.
/// Darner's Reverse ReBAR (`crate::rrb`): the most of the PC's memory, MB, its streamed textures
/// take (`SHIRAZ_RRB_MB`, 8192 by default, 64 to 16384); 0 with it off. Past it, textures take the
/// card's heaps as without it.
fn rrb_mb() -> u64 {
    static MB: OnceLock<u64> = OnceLock::new();
    *MB.get_or_init(|| {
        if !crate::rrb::on() {
            return 0;
        }
        std::env::var("SHIRAZ_RRB_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(8192).clamp(64, 16384)
    })
}

/// Textures Reverse ReBAR placed in the PC's memory, for its lines.
static RRB_PLACED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Reverse ReBAR's heaps in the PC's memory: their count, bytes and bytes in pieces taken; `None`
/// before the first texture (all zero with it off).
pub(crate) fn rrb() -> Option<[u64; 3]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut count, mut bytes, mut taken) = (0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_ram(allocator.raw, &mut count, &mut bytes, &mut taken) };
    Some([count, bytes, taken])
}

pub(crate) fn bytes() -> Option<[u64; 2]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut heaps, mut taken) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_bytes(allocator.raw, &mut heaps, &mut taken) };
    Some([heaps, taken])
}

/// The heap `texture` was placed in, as a number (never 0); `None` for a
/// texture with a heap of its own, or one not placed here.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn heap_of(texture: &ID3D12Resource) -> Option<u64> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut heap, mut taken, mut size) = (0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run, the texture is the caller's
    // live reference; the out pointers are ours.
    unsafe { larp_d3d12ma_where(allocator.raw, texture.as_raw(), &mut heap, &mut taken, &mut size) };
    (heap != 0).then_some(heap)
}

/// The heaps of the pools for textures that are no targets that hold at
/// most `most_milli` thousandths of their size, those that hold least first
/// (at most `cap`), and the free bytes of the other heaps of those pools.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn sparse(most_milli: u64, cap: usize) -> Option<(Vec<u64>, u64)> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let mut heaps = vec![0u64; cap];
    let (mut count, mut free) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; `heaps` has room for `cap`
    // numbers; the out pointers are ours.
    unsafe { larp_d3d12ma_sparse(allocator.raw, most_milli, heaps.as_mut_ptr(), cap as u64, &mut count, &mut free) };
    heaps.truncate(count as usize);
    Some((heaps, free))
}

/// A texture like `old` (its description, in the copy-destination state),
/// placed in the free space of a heap that holds more than `old`'s heap: no
/// heap is made for it. `None` where there is no such room, or `old` was not
/// placed in a pool's heap. `old` is left as it is: the caller copies it into
/// the new texture and lets it go, and its heap empties with the last.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn relocate(host: &crate::host::Host, old: &ID3D12Resource) -> Option<(ID3D12Resource, u64)> {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_COPY_DEST;
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let mut texture = std::ptr::null_mut();
    let mut bytes = 0u64;
    // SAFETY: the allocator, the device and `old` are live; the out pointers
    // are ours.
    let made = unsafe {
        larp_d3d12ma_relocate(
            allocator.raw,
            host.device.as_raw(),
            old.as_raw(),
            D3D12_RESOURCE_STATE_COPY_DEST.0,
            &mut texture,
            &mut bytes,
        )
    };
    if made.is_err() || texture.is_null() {
        return None;
    }
    crate::made::at("texture moved to a fuller heap", bytes);
    // SAFETY: a reference the call gave us.
    Some((unsafe { ID3D12Resource::from_raw(texture) }, bytes))
}

/// Whether the pools' heaps hold enough free space for their textures to be
/// moved together ([`sparse`], `crate::mips` `compact`): `heaps` bytes of
/// heaps, `taken` of them in pieces. Past [`COMPACT_SLACK_BLOCKS`] heaps'
/// worth and a quarter of the heaps, the free space is stranded in heaps
/// that hold a few textures each. With the card past its target
/// (`card_over`), the quarter is not waited for: the streaming pressure
/// thins textures then.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn compaction_wanted(heaps: u64, taken: u64, block: u64, card_over: bool) -> bool {
    let free = heaps.saturating_sub(taken);
    block != 0 && free >= block * COMPACT_SLACK_BLOCKS && (card_over || free * 4 >= heaps)
}

/// [`compaction_wanted`]'s free space, in heaps. (LarpCity PR #5691.)
const COMPACT_SLACK_BLOCKS: u64 = 3;

/// The pools' heaps, their count and bytes, and the bytes of all the
/// allocator's heaps (the rest are heaps of one texture); `None` before
/// the first texture. A pass over the heaps: for a line, not a frame.
pub(crate) fn blocks() -> Option<[u64; 3]> {
    block_usage().map(|[count, pooled, all, _]| [count, pooled, all])
}

/// Same pass, including allocated bytes for compaction.
pub(crate) fn block_usage() -> Option<[u64; 4]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut count, mut pooled, mut all, mut taken) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe {
        larp_d3d12ma_blocks(allocator.raw, &mut count, &mut pooled);
        larp_d3d12ma_bytes(allocator.raw, &mut all, &mut taken);
    }
    Some([count, pooled, all, taken])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cache's key holds every field of a description: two that differ
    /// in any one are two keys.
    #[cfg(windows)]
    #[test]
    fn every_field_of_a_description_is_in_its_key() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC7_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        let base = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: 512,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 10,
            Format: DXGI_FORMAT_BC7_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };
        let equal = |a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC| {
            // SAFETY: two whole descriptions.
            unsafe { larp_d3d12ma_info_key_equal(a, b) == 1 }
        };
        assert!(equal(&base, &base.clone()));
        let changes: [fn(&mut D3D12_RESOURCE_DESC); 11] = [
            |d| d.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE3D,
            |d| d.Alignment = 4096,
            |d| d.Width = 1024,
            |d| d.Height = 512,
            |d| d.DepthOrArraySize = 6,
            |d| d.MipLevels = 9,
            |d| d.Format = DXGI_FORMAT_R8G8B8A8_UNORM,
            |d| d.SampleDesc.Count = 4,
            |d| d.SampleDesc.Quality = 1,
            |d| d.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
            |d| d.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut other = base;
            change(&mut other);
            assert!(!equal(&base, &other), "field {i}");
        }
    }

    // LarpCity PR #5691: heap compaction.
    #[test]
    fn compaction_waits_for_stranded_space() {
        const B: u64 = 32 << 20;
        // Full heaps, or one heap's worth free: nothing to gain.
        assert!(!super::compaction_wanted(20 * B, 20 * B, B, false));
        assert!(!super::compaction_wanted(20 * B, 19 * B, B, false));
        // A drive on a 6 GB card: 37 heaps holding 16 heaps' worth.
        assert!(super::compaction_wanted(37 * B, 16 * B, B, false));
        // Three heaps free of forty: under a quarter.
        assert!(!super::compaction_wanted(40 * B, 37 * B, B, false));
        // No heaps, or an allocator not made.
        assert!(!super::compaction_wanted(0, 0, B, false));
        assert!(!super::compaction_wanted(10 * B, 0, 0, false));
    }

    // LarpCity PR #5691: heap compaction.
    #[test]
    fn past_the_cards_target_the_slack_alone_decides() {
        const B: u64 = 32 << 20;
        // 31 heaps with 182 MB free: under a quarter, taken only when the card is over.
        let (heaps, taken) = (31 * B, 31 * B - (182 << 20));
        assert!(!super::compaction_wanted(heaps, taken, B, false));
        assert!(super::compaction_wanted(heaps, taken, B, true));
        // The allocator's own slack is never moved for.
        assert!(!super::compaction_wanted(40 * B, 38 * B, B, true));
        assert!(!super::compaction_wanted(10 * B, 0, 0, true));
    }

    unsafe extern "C" {
        fn larp_d3d12ma_fail_growths(count: i32);
    }

    /// Shiraz 3.6: the shim's count of growths to fail is one for the process, so the two tests
    /// that place through the shim take turns (the Windows checks on 90be24dc3 failed both when
    /// one took the other's failures).
    static SHIM_FAILS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The shim's counts of its heaps grow a map and a list, which throw where
    /// memory is short: the shim answers a failure and gives the allocator's
    /// piece back, and nothing is thrown across to Rust (which would end the
    /// process). On WARP, which every Windows has.
    /// (LarpCity PR #5691.)
    #[test]
    fn a_failed_growth_of_the_shims_counts_is_an_answer_and_gives_the_piece_back() {
        let _alone = SHIM_FAILS.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Foundation::E_OUTOFMEMORY;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::CreateDXGIFactory1;
        // SAFETY: plain DXGI and D3D12 calls; the shim's on a device and
        // allocator made here, with pointers to live locals.
        unsafe {
            let Ok(adapter) = CreateDXGIFactory1::<IDXGIFactory4>().and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else {
                eprintln!("no WARP adapter: skipped");
                return;
            };
            let mut device: Option<ID3D12Device> = None;
            if D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).is_err() {
                eprintln!("no WARP device: skipped");
                return;
            }
            let device = device.expect("device");
            let mut heaps = std::ptr::null_mut();
            larp_d3d12ma_create(device.as_raw(), adapter.as_raw(), BLOCK_COMPACT, allocator_flags(), &mut heaps).ok().expect("allocator");
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 64,
                Height: 64,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let place = |texture: &mut *mut c_void| {
                let (mut bytes, mut how, mut saved) = (0, 0, 0);
                larp_d3d12ma_texture(heaps, device.as_raw(), &desc, D3D12_RESOURCE_STATE_COMMON.0, 1, 0, texture, &mut bytes, &mut how, &mut saved)
            };
            let taken = || {
                let (mut all, mut taken) = (0, 0);
                larp_d3d12ma_bytes(heaps, &mut all, &mut taken);
                taken
            };

            // Both tries (on 4 KiB, then at the default alignment) fail to count their piece.
            larp_d3d12ma_fail_growths(2);
            let mut texture = std::ptr::null_mut();
            assert_eq!(place(&mut texture), E_OUTOFMEMORY);
            assert!(texture.is_null());
            assert_eq!(taken(), 0, "the allocator's piece is given back");

            // And the shim works on: no lock is left taken, nothing is counted twice.
            larp_d3d12ma_fail_growths(0);
            place(&mut texture).ok().expect("placed once memory is there");
            let texture = ID3D12Resource::from_raw(texture);
            assert!(taken() > 0);

            // The sparse heaps' list cannot grow: none is found, nothing is free.
            let (mut sparse, mut count, mut free) = ([0u64; 4], 7, 7);
            larp_d3d12ma_fail_growths(1);
            larp_d3d12ma_sparse(heaps, 1000, sparse.as_mut_ptr(), 4, &mut count, &mut free);
            assert_eq!((count, free), (0, 0));
            larp_d3d12ma_sparse(heaps, 1000, sparse.as_mut_ptr(), 4, &mut count, &mut free);
            assert_eq!(count, 1, "the heap the texture is in, once the list can grow");

            drop(texture);
            assert_eq!(taken(), 0);
        }
    }

    /// Shiraz 3.4: `switch_off`, for the switches on by default (`SHIRAZ_FIRST_WORLD_WAIT`).
    #[test]
    fn an_on_by_default_switch_is_on_unless_turned_off() {
        for on in [None, Some(""), Some("1"), Some("on"), Some("2")] {
            assert!(!switch_off(on), "{on:?}");
        }
        for off in ["0", "off", "false", "no", " 0 ", "OFF"] {
            assert!(switch_off(Some(off)), "{off}");
        }
    }

    /// Shiraz 3.4 (`SHIRAZ_FAR_TEXTURES`): without the far pools, a texture asked for far is placed
    /// as any other, in the same heap (the 3.3 path). With them, it takes a far heap's room, then the
    /// other textures' heap's, and a heap made for it is a far one, so no heap is made for it that
    /// would not be made without the twins. On WARP.
    #[test]
    fn far_textures_go_to_their_own_heaps_only_when_one_is_made_for_them_on_warp() {
        let _alone = SHIM_FAILS.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::CreateDXGIFactory1;
        // SAFETY: plain DXGI and D3D12 calls; the shim's on a device and allocators made here,
        // with pointers to live locals.
        unsafe {
            let Ok(adapter) = CreateDXGIFactory1::<IDXGIFactory4>().and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else {
                eprintln!("no WARP adapter: skipped");
                return;
            };
            let mut device: Option<ID3D12Device> = None;
            if D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).is_err() {
                eprintln!("no WARP device: skipped");
                return;
            }
            let device = device.expect("device");
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 256,
                Height: 256,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            // 16 MiB: two fill a heap of the pool of the largest textures (32 MiB with this block).
            let big = D3D12_RESOURCE_DESC { Width: 2048, Height: 2048, ..desc };
            let place_of = |desc: &D3D12_RESOURCE_DESC, heaps: *mut c_void, grow: i32, far: i32| {
                let (mut texture, mut bytes, mut how, mut saved) = (std::ptr::null_mut(), 0, 0, 0);
                larp_d3d12ma_texture(heaps, device.as_raw(), desc, D3D12_RESOURCE_STATE_COMMON.0, grow, far, &mut texture, &mut bytes, &mut how, &mut saved)
                    .ok()
                    .expect("placed");
                ID3D12Resource::from_raw(texture)
            };
            let place = |heaps: *mut c_void, grow: i32, far: i32| place_of(&desc, heaps, grow, far);
            let heap = |heaps: *mut c_void, t: &ID3D12Resource| {
                let (mut heap, mut taken, mut size) = (0, 0, 0);
                larp_d3d12ma_where(heaps, t.as_raw(), &mut heap, &mut taken, &mut size);
                assert_ne!(heap, 0, "placed in a pool's heap");
                heap
            };
            let far = |heaps: *mut c_void| {
                let mut f = [0u64; 4];
                larp_d3d12ma_far(heaps, &mut f[0], &mut f[1], &mut f[2], &mut f[3]);
                f
            };

            // Off: the far pools are not made, and far changes nothing.
            let mut off = std::ptr::null_mut();
            larp_d3d12ma_create(device.as_raw(), adapter.as_raw(), BLOCK_COMPACT, 0, &mut off).ok().expect("allocator");
            let near = place(off, 1, 0);
            let asked_far = place(off, 1, 1);
            assert_eq!(heap(off, &near), heap(off, &asked_far), "the same heap as without the switch");
            let [fb, ft, nb, nt] = far(off);
            assert_eq!((fb, ft), (0, 0), "no far heap");
            assert!(nb > 0 && nt > 0);

            // On: a far texture takes the free space of the other textures' heap first, even where
            // a heap may be made, so no heap is made for it that would not be made without the twins.
            let mut on = std::ptr::null_mut();
            larp_d3d12ma_create(device.as_raw(), adapter.as_raw(), BLOCK_COMPACT, FAR_POOLS, &mut on).ok().expect("allocator");
            let near_on = place_of(&big, on, 1, 0);
            let squeezed = place_of(&big, on, 1, 1);
            assert_eq!(heap(on, &near_on), heap(on, &squeezed), "no heap made for it");
            assert_eq!(far(on)[0], 0, "no far heap yet");
            // That heap full: the heap made for the next far texture is a far one.
            let far_one = place_of(&big, on, 1, 1);
            assert_ne!(heap(on, &far_one), heap(on, &near_on), "a far heap");
            let [fb, ft, ..] = far(on);
            assert!(fb > 0 && ft > 0, "far heaps counted: {fb} {ft}");
            // The next far texture fills the far heap, with no heap made.
            let far_two = place_of(&big, on, 0, 1);
            assert_eq!(heap(on, &far_two), heap(on, &far_one), "the far heap first");
            // A texture not far never goes to a far heap: with the near heap full, a new one.
            let near_two = place_of(&big, on, 1, 0);
            assert_ne!(heap(on, &near_two), heap(on, &far_one));
            assert_ne!(heap(on, &near_two), heap(on, &near_on));
            drop((near, asked_far, near_on, squeezed, far_one, far_two, near_two));
        }
    }

    #[test]
    fn streaming_blocks_require_budget_and_headroom() {
        const GIB: u64 = 1 << 30;
        let card = |budget, used| Some(crate::cardmem::Figures { budget, used, system: 16 * GIB });
        assert_eq!(select_block_size(None, None), BLOCK);
        assert_eq!(select_block_size(None, card(7 * GIB, GIB)), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, card(10 * GIB - 1, 0)), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, card(10 * GIB, 0)), BLOCK);
        assert_eq!(select_block_size(None, card(12 * GIB, 0)), BLOCK);
        assert_eq!(select_block_size(None, card(12 * GIB + 1, 0)), BLOCK_STREAMING);
        for (budget, expected) in [(11 * GIB, BLOCK), (16 * GIB, BLOCK_STREAMING)] {
            let used = card(budget, 0).unwrap().target() - 4 * GIB;
            assert_eq!(select_block_size(None, card(budget, used)), expected);
            assert_eq!(select_block_size(None, card(budget, used + 1)), BLOCK_COMPACT);
            assert_eq!(select_block_size(None, card(budget, budget + 1)), BLOCK_COMPACT);
        }
    }

    #[test]
    fn launch_block_allows_compaction_after_a_budget_drop() {
        // #871: the budget fell to 9864 MiB with 10195 MiB in use. The
        // original 128 MiB blocks left 375 MiB just below the slack gate.
        let launch = crate::cardmem::Figures {
            budget: 11175 << 20,
            system: 11175 << 20,
            used: 1295 << 20,
        };
        let block = select_block_size(None, Some(launch));
        assert_eq!(block, BLOCK);
        assert!(compaction_wanted(1408 << 20, 1033 << 20, block, true));
        assert!(!compaction_wanted(1408 << 20, 1033 << 20, BLOCK_STREAMING, true));
    }

    #[test]
    fn explicit_block_size_takes_precedence_over_budget() {
        let small = Some(crate::cardmem::Figures { budget: 5 << 30, used: 0, system: 16 << 30 });
        let roomy = Some(crate::cardmem::Figures { budget: 16 << 30, used: 0, system: 16 << 30 });
        assert_eq!(select_block_size(Some(" 8 "), roomy), 8 << 20);
        assert_eq!(select_block_size(Some("256"), small), 256 << 20);
        assert_eq!(select_block_size(Some("128"), None), BLOCK_STREAMING);
        assert_eq!(select_block_size(Some("auto"), None), BLOCK);
        assert_eq!(select_block_size(Some("7"), small), BLOCK_COMPACT);
        assert_eq!(select_block_size(Some("257"), roomy), BLOCK_STREAMING);
    }
}
