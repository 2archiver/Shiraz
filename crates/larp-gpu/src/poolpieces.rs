//! Shiraz 4.1: the alias pool's memory in pieces of some 16 MiB in place of one heap (`SHIRAZ_ALIAS_PIECES=0`: one, as before).
//!
//! On a GTX 1650 the pool ([`crate::poolheap`]) was one heap of 861 MB, for 271 MB of the title's pages: a heap is on the card whole or not at all, and
//! this one has the highest rank there is, because the targets of every frame are in it. So the targets of the map, a scope, a photograph and of every
//! effect that was never seen stood there with them, while as much of what each frame reads lay in the PC's memory.
//!
//! The layout is the same, tile by tile. It is only cut into runs of tiles, each with a heap of its own; a member that is placed whole is never cut. A
//! texture in tiles may have some in several of them. What lies on a piece is known, and a list that names a texture says so ([`Group::used`]): a piece of
//! which nothing was named for some time of play gives up its rank ([`crate::resting`]), and Windows moves it away before anything else. The first list that
//! names something on it gives the rank back. Pieces with buffers on them keep it for good, for nobody says when a buffer is used.
//!
//! That one large heap is worse than several is LarpCity's find (`01d42d501`, GPL-3.0-or-later, for placed pools); how a pool of tiles is cut, and that
//! pieces rest, is Shiraz's.
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

/// Tiles of 64 KiB in a piece, if it can be so.
const TILES: u64 = 256;
/// No more pieces than there are bits in a mask of them.
const MOST: u64 = 60;

/// `SHIRAZ_ALIAS_PIECES`, on unless `0`.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = shiraz_fixes::careful::new("SHIRAZ_ALIAS_PIECES") && !crate::bench::on();
        tracing::info!(on, "alias pool: its memory in pieces, of which those nothing uses give their place to what each frame needs (SHIRAZ_ALIAS_PIECES)");
        on
    })
}

/// The memory of a layout: heaps, and the first tile of each in the layout's own count.
pub(crate) struct Cut {
    pub(crate) heaps: Vec<ID3D12Heap>,
    pub(crate) starts: Vec<u32>,
    /// Which of them are used. (None for one heap.)
    pub(crate) group: Option<Arc<Group>>,
}

/// Where to cut `top` tiles with these runs of them (from, to) that have to stay whole, at multiples of `step`: the first tile of each piece.
pub(crate) fn cut(top: u64, whole: &[(u64, u64)], step: u64) -> Vec<u32> {
    let mut within = vec![false; top as usize + 1];
    for &(from, to) in whole {
        (from + 1..to.min(top)).for_each(|t| within[t as usize] = true);
    }
    let may = |t: u64| t.is_multiple_of(step.max(1)) && !within[t as usize];
    let long = TILES.max(top.div_ceil(MOST));
    let mut starts = vec![0u32];
    let mut from = 0;
    while top - from > long {
        // (Not after a few tiles: what is left of a piece in front of a long member goes with it.)
        let Some(next) = (from + long / 4..=from + long).rev().chain(from + long + 1..top).find(|&t| may(t)) else { break };
        starts.push(next as u32);
        from = next;
    }
    starts
}

/// In which piece a tile lies.
fn piece_of(starts: &[u32], tile: u32) -> usize {
    starts.partition_point(|&s| s <= tile) - 1
}

/// The pieces these tiles lie in, a bit each. (More than there are bits for: none.)
pub(crate) fn pieces_of(starts: &[u32], tiles: impl IntoIterator<Item = u32>) -> u64 {
    tiles.into_iter().fold(0, |bits, t| bits | 1u64.checked_shl(piece_of(starts, t) as u32).unwrap_or(0))
}

/// What one call maps of a texture's tiles, in their order: runs of tiles that lie next to each other in one piece, counted from its beginning, and runs
/// that this call leaves alone, for they lie in others.
#[derive(Debug, PartialEq)]
pub(crate) struct Runs {
    pub(crate) piece: usize,
    pub(crate) flags: Vec<D3D12_TILE_RANGE_FLAGS>,
    pub(crate) firsts: Vec<u32>,
    pub(crate) counts: Vec<u32>,
}

/// A call for each piece that has some of `tiles`.
pub(crate) fn runs(starts: &[u32], tiles: &[u32]) -> Vec<Runs> {
    let mut pieces: Vec<usize> = tiles.iter().map(|&t| piece_of(starts, t)).collect();
    pieces.sort_unstable();
    pieces.dedup();
    let of = |piece: usize| {
        let mut r = Runs { piece, flags: Vec::new(), firsts: Vec::new(), counts: Vec::new() };
        for &t in tiles {
            let its = piece_of(starts, t) == piece;
            let (flag, first) = if its { (D3D12_TILE_RANGE_FLAG_NONE, t - starts[piece]) } else { (D3D12_TILE_RANGE_FLAG_SKIP, 0) };
            let goes_on = r.flags.last() == Some(&flag) && (!its || r.firsts.last().zip(r.counts.last()).is_some_and(|(f, n)| f + n == first));
            if goes_on {
                *r.counts.last_mut().expect("as many as flags") += 1;
            } else {
                r.flags.push(flag);
                r.firsts.push(first);
                r.counts.push(1);
            }
        }
        r
    };
    pieces.into_iter().map(of).collect()
}

const HIGH: u8 = 0;
const RESTS: u8 = 1;

/// The pieces of one layout, and when something on each was named last.
pub(crate) struct Group {
    heaps: Vec<ID3D12Heap>,
    bytes: Vec<u64>,
    /// (A bit each.) Those with buffers on them.
    stay: u64,
    used: Vec<AtomicU32>,
    is: Vec<AtomicU8>,
    /// The title gave the layout up.
    over: AtomicBool,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Group {}
// SAFETY: as above.
unsafe impl Sync for Group {}

impl Group {
    pub(crate) fn new(heaps: Vec<ID3D12Heap>, bytes: Vec<u64>, stay: u64, now: u32) -> Group {
        let n = heaps.len();
        Group { heaps, bytes, stay, used: (0..n).map(|_| AtomicU32::new(now)).collect(), is: (0..n).map(|_| AtomicU8::new(HIGH)).collect(), over: AtomicBool::new(false) }
    }

    fn of(&self, pieces: u64) -> impl Iterator<Item = usize> {
        let n = self.heaps.len();
        (0..n).filter(move |&i| pieces >> i & 1 != 0)
    }

    /// Something on these pieces is named now. Whether one of them is at rest.
    pub(crate) fn used(&self, pieces: u64, now: u32) -> bool {
        self.of(pieces).fold(false, |rests, i| {
            self.used[i].store(now, Relaxed);
            rests | (self.is[i].load(Relaxed) == RESTS)
        })
    }

    /// Those of `pieces` that rest do no more. How many did. (The caller holds what keeps ranks in order.)
    pub(crate) fn back(&self, pieces: u64, rank: &dyn Fn(&ID3D12Heap, bool)) -> u64 {
        if self.over.load(Relaxed) {
            return 0;
        }
        self.of(pieces).filter(|&i| self.is[i].swap(HIGH, Relaxed) == RESTS).inspect(|&i| rank(&self.heaps[i], true)).count() as u64
    }

    /// Those that nothing named for `rest` seconds of play go to rest. (As above.)
    pub(crate) fn look(&self, now: u32, rest: u32, rank: &dyn Fn(&ID3D12Heap, bool)) {
        if self.over.load(Relaxed) {
            return;
        }
        let due = |i: usize| now.saturating_sub(self.used[i].load(Relaxed)) >= rest;
        for i in self.of(!self.stay).filter(|&i| self.is[i].load(Relaxed) == HIGH && due(i)) {
            self.is[i].store(RESTS, Relaxed);
            // (Named meanwhile? Whoever did may not have seen it rest.)
            if due(i) {
                rank(&self.heaps[i], false);
            } else {
                self.is[i].store(HIGH, Relaxed);
            }
        }
    }

    /// Nobody changes the ranks of its heaps from here on.
    pub(crate) fn ends(&self) {
        self.over.store(true, Relaxed);
    }

    /// How many there are, how many rest, and the bytes of either.
    pub(crate) fn figures(&self) -> [u64; 4] {
        let rests = |i: &usize| self.is[*i].load(Relaxed) == RESTS;
        let n = self.heaps.len();
        [n as u64, (0..n).filter(rests).count() as u64, self.bytes.iter().sum(), (0..n).filter(rests).map(|i| self.bytes[i]).sum()]
    }

    /// How many never rest.
    pub(crate) fn staying(&self) -> u32 {
        self.stay.count_ones()
    }

    pub(crate) fn is_over(&self) -> bool {
        self.over.load(Relaxed)
    }
}

/// Of the old heaps (bytes each), the one for each piece that `needs` so many: the smallest that is large enough, and not by more than a quarter.
pub(crate) fn taken(old: &[u64], needs: &[u64]) -> Vec<Option<usize>> {
    let mut free: Vec<bool> = vec![true; old.len()];
    needs
        .iter()
        .map(|&need| {
            let fits = |&i: &usize| free[i] && old[i] >= need && old[i] <= need + need / 4;
            let best = (0..old.len()).filter(fits).min_by_key(|&i| old[i])?;
            free[best] = false;
            Some(best)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_is_cut_into_pieces_and_no_whole_member_is() {
        // 861 MB, as on a GTX 1650, with nothing whole in it.
        let top = 861 * 16;
        let starts = cut(top, &[], 1);
        assert_eq!((starts.len(), &starts[..3]), (54, &[0, 256, 512][..]));
        assert!(starts.windows(2).all(|w| w[1] - w[0] == 256) && top - u64::from(*starts.last().unwrap()) <= 256);
        // Members that stay whole: one over the first place to cut at, one as long as three pieces.
        let whole = [(500, 530), (900, 2400)];
        let starts = cut(top, &whole, 1);
        assert_eq!(&starts[..7], &[0, 256, 500, 756, 900, 2400, 2656], "{starts:?}");
        for &s in &starts {
            assert!(whole.iter().all(|&(from, to)| u64::from(s) <= from || u64::from(s) >= to), "{s}");
        }
        // On the boundaries a heap of theirs has to begin at.
        assert!(cut(top, &whole, 64).iter().all(|s| s % 64 == 0));
        // Small ones, and one that is a single member, stay in one piece; a very large one has no more pieces than bits.
        assert_eq!((cut(1, &[], 1), cut(256, &[], 1), cut(4000, &[(0, 4000)], 1)), (vec![0], vec![0], vec![0]));
        assert!(cut(200_000, &[], 1).len() <= 60);
    }

    /// What the calls say, done as D3D12 does it.
    fn mapped(starts: &[u32], tiles: &[u32]) -> Vec<Option<(usize, u32)>> {
        let mut there = vec![None; tiles.len()];
        for call in runs(starts, tiles) {
            assert_eq!((call.flags.len(), call.firsts.len()), (call.counts.len(), call.counts.len()));
            let mut at = 0;
            for ((&flag, &first), &count) in call.flags.iter().zip(&call.firsts).zip(&call.counts) {
                for n in 0..count {
                    if flag == D3D12_TILE_RANGE_FLAG_NONE {
                        assert_eq!(there[at], None, "mapped once");
                        there[at] = Some((call.piece, first + n));
                    }
                    at += 1;
                }
            }
            assert_eq!(at, tiles.len(), "every call goes over all of the texture's tiles");
        }
        there
    }

    #[test]
    fn each_tile_goes_to_its_place_in_its_piece() {
        let starts = [0, 512, 700];
        let tiles = [510, 511, 512, 513, 3, 699, 700, 701, 702, 9, 10];
        let want: Vec<_> = [(0, 510), (0, 511), (1, 0), (1, 1), (0, 3), (1, 187), (2, 0), (2, 1), (2, 2), (0, 9), (0, 10)].map(Some).into();
        assert_eq!(mapped(&starts, &tiles), want);
        assert_eq!(pieces_of(&starts, tiles), 0b111);
        assert_eq!(pieces_of(&starts, [512, 699]), 0b010);
        // In one heap it is what it was: one call, no run left alone.
        let one = runs(&[0], &[7, 8, 9, 2]);
        assert_eq!(one, [Runs { piece: 0, flags: vec![D3D12_TILE_RANGE_FLAG_NONE; 2], firsts: vec![7, 2], counts: vec![3, 1] }]);
        // Nor does one before the first piece's end count as another's.
        assert_eq!(runs(&starts, &[511]).len(), 1);
    }

    #[test]
    fn old_heaps_are_taken_where_they_fit() {
        assert_eq!(taken(&[32, 32, 20, 100], &[32, 30, 32]), [Some(0), Some(1), None]);
        // The smallest that is large enough, and none far too large.
        assert_eq!(taken(&[40, 33], &[32, 32, 32]), [Some(1), Some(0), None]);
        assert_eq!((taken(&[], &[5]), taken(&[100], &[32])), (vec![None], vec![None]));
    }

    /// On Windows' software card: bytes written through a buffer in tiles are found in the heaps where the calls put them.
    #[test]
    fn windows_maps_the_runs_as_they_say() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, IDXGIAdapter, IDXGIFactory4};
        use windows::core::Interface as _;
        const TILE: u64 = 64 << 10;
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creations and a copy there and back, waited for; everything lives to the end; the mapped bytes are inside the buffers.
        unsafe {
            let Ok(warp) = CreateDXGIFactory2::<IDXGIFactory4>(Default::default()).and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else { return };
            if D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_12_0, &mut device).is_err() {
                return;
            }
            let device = device.expect("just made");
            let buffer = |bytes: u64| D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let heap = |tiles: u64| {
                let desc = D3D12_HEAP_DESC {
                    SizeInBytes: tiles * TILE,
                    Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
                    ..Default::default()
                };
                let mut heap: Option<ID3D12Heap> = None;
                device.CreateHeap(&desc, &mut heap).expect("a heap");
                heap.expect("a heap")
            };
            let mapped = |kind, bytes: u64| {
                let properties = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
                let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COPY_DEST };
                let mut made: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, &buffer(bytes), state, None, &mut made).expect("a buffer");
                let made = made.expect("a buffer");
                let mut at = std::ptr::null_mut();
                made.Map(0, None, Some(&mut at)).expect("mapped");
                (made, at.cast::<u32>())
            };
            // Three pieces of 3, 2 and 4 tiles, and a buffer whose tiles go back and forth between them.
            let (starts, sizes) = ([0u32, 3, 5], [3u64, 2, 4]);
            let tiles = [4u32, 5, 6, 0, 3, 2, 8];
            let heaps = sizes.map(heap);
            let mut reserved: Option<ID3D12Resource> = None;
            device.CreateReservedResource(&buffer(tiles.len() as u64 * TILE), D3D12_RESOURCE_STATE_COMMON, None, &mut reserved).expect("a buffer in tiles");
            let reserved = reserved.expect("a buffer in tiles");
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default()).expect("a queue");
            crate::poolheap::map_on(&queue, &reserved, &heaps, &runs(&starts, &tiles), tiles.len() as u32);
            let (upload, words) = mapped(D3D12_HEAP_TYPE_UPLOAD, tiles.len() as u64 * TILE);
            for n in 0..tiles.len() {
                words.add(n * TILE as usize / 4).write(0x1000 + n as u32);
            }
            let (back, found) = mapped(D3D12_HEAP_TYPE_READBACK, 9 * TILE);
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("an allocator");
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).expect("a list");
            list.CopyBufferRegion(&reserved, 0, &upload, 0, tiles.len() as u64 * TILE);
            // (All that lies on a tile of a heap may be another resource's: a barrier between them.)
            let alias = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
                Anonymous: D3D12_RESOURCE_BARRIER_0 { Aliasing: std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER::default()) },
                ..Default::default()
            };
            list.ResourceBarrier(&[alias]);
            let mut placed = Vec::new();
            for (heap, (&start, &size)) in heaps.iter().zip(starts.iter().zip(&sizes)) {
                let mut whole: Option<ID3D12Resource> = None;
                device.CreatePlacedResource(heap, 0, &buffer(size * TILE), D3D12_RESOURCE_STATE_COMMON, None, &mut whole).expect("placed");
                let whole = whole.expect("placed");
                list.CopyBufferRegion(&back, u64::from(start) * TILE, &whole, 0, size * TILE);
                placed.push(whole);
            }
            list.Close().expect("closed");
            queue.ExecuteCommandLists(&[Some(list.cast().expect("a list"))]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
            queue.Signal(&fence, 1).expect("a signal");
            fence.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default()).expect("done");
            for (n, &tile) in tiles.iter().enumerate() {
                assert_eq!(found.add(tile as usize * TILE as usize / 4).read(), 0x1000 + n as u32, "tile {n} of the buffer lies on tile {tile} of the pool");
            }
        }
    }

    #[test]
    fn a_piece_rests_when_nothing_on_it_was_named_for_a_while() {
        use std::cell::RefCell;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, IDXGIAdapter, IDXGIFactory4};
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creations.
        let heaps: Vec<ID3D12Heap> = unsafe {
            let Ok(warp) = CreateDXGIFactory2::<IDXGIFactory4>(Default::default()).and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else { return };
            if D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_12_0, &mut device).is_err() {
                return;
            }
            let desc = D3D12_HEAP_DESC {
                SizeInBytes: 64 << 10,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
                ..Default::default()
            };
            (0..3)
                .map(|_| {
                    let mut heap: Option<ID3D12Heap> = None;
                    device.as_ref().expect("just made").CreateHeap(&desc, &mut heap).expect("a heap");
                    heap.expect("a heap")
                })
                .collect()
        };
        let which = |heap: &ID3D12Heap| heaps.iter().position(|h| h == heap).expect("one of them");
        let said = RefCell::new(Vec::new());
        let rank = |heap: &ID3D12Heap, high: bool| said.borrow_mut().push((which(heap), high));
        // The last has buffers on it.
        let group = Group::new(heaps.clone(), vec![10, 20, 30], 0b100, 100);
        group.look(119, 20, &rank);
        assert!(!group.used(0b001, 119) && said.borrow().is_empty());
        group.look(120, 20, &rank);
        assert_eq!((said.take(), group.figures()), (vec![(1, false)], [3, 1, 60, 20]));
        // Not once more; the next that names it says so, and it has its rank back.
        group.look(121, 20, &rank);
        assert!(said.borrow().is_empty() && !group.used(0b001, 121) && group.used(0b011, 121));
        assert_eq!((group.back(0b011, &rank), group.back(0b011, &rank), said.take()), (1, 0, vec![(1, true)]));
        // Once the title has given the pool up nobody touches its heaps.
        group.ends();
        group.look(1000, 20, &rank);
        assert!(said.borrow().is_empty() && group.is_over());
    }
}
