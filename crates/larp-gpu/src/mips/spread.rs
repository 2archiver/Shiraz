//! A burst of streamed textures goes out over a few frames (`SHIRAZ_TEXTURE_SPREAD`).
//!
//! The title counts the textures it makes finer in a frame, not their bytes, and other roads bring more: a drive has frames with hundreds of them where a
//! hundred are usual. Each one's texture is made, its copies are recorded and its slots are made again in front of one submission, and its bytes cross
//! the bus while the card draws nothing. Mandy found 59 % of a drive's long frames among those (RTX 4070 Laptop), Vodka Continued 6 to 15 ms of such a
//! frame in this one place.
//!
//! What may wait is only what nothing shows yet: finer levels of a handle that goes on showing its texture until the copies are sent
//! (`crate::texevents::handle_shows`). All else goes at once: a handle's first texture, one that is shown from the exchange on, coarser levels (their
//! memory is wanted back), a texture that only moves, and one loaded whole. What shares a texture or a handle stays together and in its order, so
//! nothing is read before it is filled, shown before its copies, or exchanged out of turn.
//!
//! - **What one costs**: its bytes, and [`EACH`] for the work on the processor, as small ones cost that alone.
//! - **A frame's share**: [`AT_LEAST`], or a quarter of all that waits where that is more. So a burst of any size is over in a few frames, and a load is
//!   not held back. (With a fixed share Vodka Continued had more long frames than without.)
//! - The oldest goes first, smaller ones fill what is left, and one that has waited [`FRAMES_AT_MOST`] frames goes past the share, one a frame.
//!
//! What goes together and what may not wait is from larp-more-better by way of Tequila and Mandy (`mips/pace.rs`), GPL-3.0-or-later; what one costs and how
//! large a share is are Shiraz's.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::Op;
use crate::host::FastMap;
use crate::texevents::Hosted;

/// The bytes that take the bus as long as the processor works on one texture (some 40 µs at 6 GB a second).
const EACH: u64 = 256 << 10;
/// A frame's share: 4 ms of a narrow bus (PCIe 3.0 x8), or a hundred small textures.
const AT_LEAST: u64 = 24 << 20;
/// The part of all that waits that a frame takes at least.
const PART: u64 = 4;
const FRAMES_AT_MOST: u32 = 3;
/// The longest a frame counts as one: a load may begin none.
const FRAME_AT_MOST: Duration = Duration::from_millis(250);

fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("SHIRAZ_TEXTURE_SPREAD").is_none_or(|v| v != "0");
        tracing::info!(on, "streamed textures: a burst of finer ones goes out over a few frames (SHIRAZ_TEXTURE_SPREAD)");
        on
    })
}

/// What waits for a submission.
pub(super) struct Waiting {
    /// In the order queued, and which of them go with the next drain.
    ops: Vec<Op>,
    now: Vec<usize>,
    /// What a drain left, before `ops` in the order, with the frames each has waited.
    left: Vec<(Op, u32)>,
    frame: Frame,
}

impl Waiting {
    pub(super) const fn new() -> Self {
        Self { ops: Vec::new(), now: Vec::new(), left: Vec::new(), frame: Frame { number: 0, since: None, spent: 0 } }
    }

    pub(super) fn extend(&mut self, ops: impl IntoIterator<Item = Op>) {
        self.ops.extend(ops);
    }

    /// The last one queued goes with the next drain, and all it is tied to.
    pub(super) fn last_goes_now(&mut self) {
        if let Some(last) = self.ops.len().checked_sub(1)
            && on()
        {
            self.now.push(last);
        }
    }

    /// What the submission about to start takes, in order.
    pub(super) fn take(&mut self) -> Vec<Op> {
        if !on() {
            return std::mem::take(&mut self.ops);
        }
        let first = self.frame.turns(crate::frame::current(), Instant::now());
        let now = std::mem::take(&mut self.now);
        let fresh = std::mem::take(&mut self.ops);
        if fresh.is_empty() && self.left.is_empty() {
            return fresh;
        }
        let before = self.left.len();
        let ops: Vec<(Op, u32)> =
            self.left.drain(..).map(|(op, waited)| (op, waited + u32::from(first))).chain(fresh.into_iter().map(|op| (op, 0))).collect();
        // (Late at a frame's first drain alone: one late group a frame.)
        let mut items: Vec<Item> = ops.iter().map(|(op, waited)| Item::of(op, first && *waited >= FRAMES_AT_MOST)).collect();
        for i in now {
            items[before + i].now = true;
        }
        let goes = self.frame.share(&items);
        let mut taken = Vec::with_capacity(ops.len());
        for ((op, waited), goes) in ops.into_iter().zip(goes) {
            if goes { taken.push(op) } else { self.left.push((op, waited)) }
        }
        if first {
            note(&self.left);
        }
        taken
    }
}

#[derive(Clone, Debug, Default)]
struct Item {
    /// The textures and the handle it names: addresses, and the handle's number, which has a bit that no address has ([`super::HANDLE`]).
    names: [u64; 2],
    cost: u64,
    /// It goes with this drain.
    now: bool,
    /// It has waited its most.
    late: bool,
}

impl Item {
    fn of(op: &Op, late: bool) -> Self {
        let name = |t: &Arc<Hosted>| Arc::as_ptr(t) as usize as u64;
        // (Filled before, or at rest in another state than a streamed one: something may have it already.)
        let now = |t: &Arc<Hosted>| t.ready() || t.rest() != crate::texevents::shader_read();
        match op {
            Op::Upload { into, copies, .. } => {
                Self { names: [name(into); 2], cost: copies.iter().map(|(_, f)| bytes(f)).sum(), now: now(into), late }
            }
            Op::GpuUpload { into, prepared, .. } => Self { names: [name(into); 2], cost: bytes(&prepared.footprint), now: now(into), late },
            Op::Copy { from, into, .. } => Self { names: [name(from), name(into)], cost: 0, now: now(into), late },
            Op::Shows { handle, hosted } => Self { names: [*handle, name(hosted)], cost: EACH, now: now(hosted), late },
        }
    }
}

/// The bytes of a level in its upload memory.
fn bytes(f: &windows::Win32::Graphics::Direct3D12::D3D12_PLACED_SUBRESOURCE_FOOTPRINT) -> u64 {
    let f = &f.Footprint;
    // (The block-compressed formats' numbers: blocks of four rows.)
    let rows = if matches!(f.Format.0, 70..=84 | 94..=99) { f.Height.div_ceil(4) } else { f.Height };
    u64::from(f.RowPitch) * u64::from(rows) * u64::from(f.Depth.max(1))
}

/// What the drains of one frame have taken.
struct Frame {
    number: u64,
    since: Option<Instant>,
    spent: u64,
}

impl Frame {
    /// A drain of frame `number`: whether it is the frame's first.
    fn turns(&mut self, number: u64, at: Instant) -> bool {
        if self.number == number && self.since.is_some_and(|since| at.duration_since(since) < FRAME_AT_MOST) {
            return false;
        }
        *self = Self { number, since: Some(at), spent: 0 };
        true
    }

    /// Which of `items` go with this drain.
    fn share(&mut self, items: &[Item]) -> Vec<bool> {
        let all = self.spent + items.iter().map(|item| item.cost).sum::<u64>();
        let share = AT_LEAST.max(all.div_ceil(PART));
        if all <= share {
            self.spent = all;
            return vec![true; items.len()];
        }
        let of = together(items);
        // At the place of each group's first: what the group costs, whether it goes now, whether it is late.
        let mut groups = vec![(0, false, false); items.len()];
        for (item, &first) in items.iter().zip(&of) {
            let group = &mut groups[first];
            *group = (group.0 + item.cost, group.1 | item.now, group.2 | item.late);
        }
        self.spent += groups.iter().filter(|(_, now, _)| *now).map(|(cost, ..)| cost).sum::<u64>();
        let mut past = false;
        let goes: Vec<bool> = groups
            .iter()
            .enumerate()
            .map(|(i, &(cost, now, late))| {
                if now || of[i] != i {
                    return now;
                }
                let fits = self.spent + cost <= share;
                let goes = fits || (!past && (late || self.spent == 0));
                if goes {
                    past |= !fits;
                    self.spent += cost;
                }
                goes
            })
            .collect();
        of.iter().map(|&first| goes[first]).collect()
    }
}

/// Of each the place of the first one it is tied to, by the names they share.
fn together(items: &[Item]) -> Vec<usize> {
    fn first(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = (0..items.len()).collect();
    let mut named: FastMap<u64, usize> = FastMap::default();
    for (i, item) in items.iter().enumerate() {
        for name in item.names {
            let other = *named.entry(name).or_insert(i);
            let (a, b) = (first(&mut up, i), first(&mut up, other));
            up[a.max(b)] = a.min(b);
        }
    }
    (0..items.len()).map(|i| first(&mut up, i)).collect()
}

/// Says now and then how many frames left some for the next.
fn note(left: &[(Op, u32)]) {
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    static MOST: AtomicU64 = AtomicU64::new(0);
    let textures = left.iter().filter(|(op, _)| matches!(op, Op::Shows { .. })).count() as u64;
    if textures == 0 {
        return;
    }
    let most = MOST.fetch_max(textures, Relaxed).max(textures);
    let frames = FRAMES.fetch_add(1, Relaxed) + 1;
    if frames.is_power_of_two() {
        tracing::info!(frames, textures, most, "streamed textures: frames that left some of a burst to the next (SHIRAZ_TEXTURE_SPREAD)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    /// A handle's finer levels: its upload, the levels it keeps, and what it shows.
    fn finer(handle: u64, from: u64, into: u64, cost: u64) -> [Item; 3] {
        [
            Item { names: [into; 2], cost, ..Item::default() },
            Item { names: [from, into], ..Item::default() },
            Item { names: [1 << 62 | handle, into], ..Item::default() },
        ]
    }

    fn many(n: u64, cost: u64) -> Vec<Item> {
        (0..n).flat_map(|i| finer(i, 1000 + i, 2000 + i, cost)).collect()
    }

    fn after(spent: u64) -> Frame {
        Frame { number: 0, since: None, spent }
    }

    #[test]
    fn a_few_go_at_once_and_a_handle_s_go_together() {
        assert_eq!(after(0).share(&many(3, 8 * MB)), [true; 9]);
        // Five of 10: two fit the share of 24, and a small one behind them.
        let mut items = many(5, 10 * MB);
        items.extend(finer(9, 1009, 2009, 2 * MB));
        assert_eq!(after(0).share(&items), [[true; 6].as_slice(), &[false; 9], &[true; 3]].concat());
    }

    #[test]
    fn what_may_not_wait_goes_and_takes_along_what_it_is_tied_to() {
        let mut items = many(4, 20 * MB);
        // Handle 3 goes on to a texture made of the one that waits, which a new handle shows at once.
        items.extend(finer(3, 2003, 3003, 0));
        items.push(Item { names: [1 << 62 | 777, 3003], now: true, ..Item::default() });
        assert_eq!(after(0).share(&items), [[false; 9].as_slice(), &[true; 7]].concat());
    }

    #[test]
    fn a_frame_that_has_its_share_takes_one_late_one() {
        let late = |t| Item { names: [t; 2], cost: 16 * MB, late: true, ..Item::default() };
        let young = |t| Item { late: false, ..late(t) };
        assert_eq!(after(24 * MB).share(&[young(1), late(2), late(3)]), [false, true, false]);
        // The oldest goes, however large, where nothing else has.
        assert_eq!(after(0).share(&[Item { cost: 64 * MB, ..young(1) }, young(2)]), [true, false]);
    }

    #[test]
    fn a_burst_of_any_size_is_over_in_a_few_frames() {
        // Twenty of the finest levels, and two thousand small ones. (Fewer in play, where what waited its most goes past the share.)
        for (n, cost, frames) in [(20, 16 * MB, 11), (2000, 512 << 10, 13)] {
            let mut items = many(n, cost);
            let (mut frame, at) = (after(0), Instant::now());
            let (mut count, mut largest) = (0, 0);
            while !items.is_empty() {
                count += 1;
                assert!(frame.turns(count, at));
                // Four drains a frame.
                for _ in 0..4 {
                    let goes = frame.share(&items);
                    let mut goes = goes.iter();
                    items.retain(|_| !goes.next().unwrap());
                }
                largest = largest.max(frame.spent);
            }
            assert!(count <= frames, "{n} in {count} frames");
            assert!(largest <= (n * cost).div_ceil(2), "{largest}");
        }
    }

    #[test]
    fn a_load_that_begins_no_frame_goes_on() {
        let (mut frame, at) = (after(0), Instant::now());
        assert!(frame.turns(7, at) && !frame.turns(7, at) && frame.turns(8, at));
        assert!(!frame.turns(8, at + FRAME_AT_MOST / 2) && frame.turns(8, at + FRAME_AT_MOST));
    }
}
