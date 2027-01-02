//! Textures of ours that nobody writes any more (`docs/PC_RENDER.md`, "Textures nobody writes").
//!
//! A texture the game draws into has memory from the first time something is done with it until the engine gives it up, and it gives up few: what the map,
//! a photograph, a scope or a lamp in some room once needed stays. A player's card had 1268 MiB of them after five minutes and 1794 after an hour and a
//! half. The log says how many are old, of which sizes, and how much of that is surely no part of the picture any more ([`over_with`]).
//!
//! In some starts the engine makes the pictures of a frame twice while it loads, draws one frame into the first set and keeps it: 250 MiB at 2560x1440,
//! 500 at 3840x2160.
//!
//! When there is not enough of the card's memory for everybody, Windows puts away what counts least, and what was ever drawn into counts more than all the
//! rest by itself: so the textures of the files went, which the picture is made of, and the forgotten ones stayed. (Shiraz: on a 4 GB GTX 1650 Darner's
//! log had the card at up to 1.9 times its limit, with 564 MiB of them unwritten for two minutes.) What is surely over with counts least instead. Nothing
//! of it is lost, and it counts as before from the moment something is done with it again.
//! `SHIRAZ_NATIVE_STALE_AWAY=0`: it counts as all others do.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

/// Nobody wrote it for so many frames: two minutes at thirty a second. (Frames and not a clock: while the game stands still, nothing grows old.)
pub(super) const OLD: u32 = 3600;
/// A picture of the frame's size that is none of the frame's is over with sooner: the frame's own are written in every one.
pub(super) const OLD_PICTURE: u32 = 1200;
/// Shiraz: one of the engine's pool is over with after so many (ten seconds at twelve a second), if what lies on the same memory of the console's by turns
/// with it was written since ([`turns_over`]).
pub(super) const OLD_TURN: u32 = 120;
/// After so many frames they are looked for again.
const EVERY: u32 = 600;
/// Written lately: within so many.
const LATELY: u32 = 600;
/// A size so many were written in lately is one of the frame's pictures, from this width on; what is square is as a rule a map of shadows or of the world.
const PICTURES: usize = 8;
const WIDE: u64 = 640;

/// Whether the card is full is looked at after so many frames, and it is when less than so much is left of what Windows gives us: what is made then
/// lies outside, and Windows leaves it there. (Shiraz: as much as where the textures of the files begin to lose detail, `card::SHORT`. With less, they
/// did so while pictures that are surely over with still lay on a card with 6 or 8 GB. Darner's `14ea15af` found that.)
const LOOK: u32 = 30;
const LEFT: u64 = super::card::SHORT;
/// So many bytes go beside the card at a time, and so many textures.
const AT_A_TIME: u64 = 32 << 20;
const FEW: usize = 16;

/// Frames since the start.
static NOW: AtomicU32 = AtomicU32::new(0);

/// A frame ended. Its number, when it is time to look for old ones.
pub(super) fn frame() -> Option<u32> {
    counts(&NOW, menu())
}

/// Whether nothing but a menu is drawn. Shiraz: what the world was drawn into isn't written then, but the menu goes on reading it for what it shows
/// behind itself. Counted on, those pictures grew old after 3,600 frames of a pause, were laid beside the full card, and the same menu took 26 ms of a
/// GTX 1650's time instead of 10 from there on: 60 frames a second for the first minute, 38 after it (3.9; the next pause had two minutes).
fn menu() -> bool {
    shiraz_fixes::settings_pages::rests()
}

/// Such a frame does not count.
fn counts(frames: &AtomicU32, menu: bool) -> Option<u32> {
    if menu {
        return None;
    }
    let now = frames.fetch_add(1, Relaxed) + 1;
    now.is_multiple_of(EVERY).then_some(now)
}

/// The frame's number, when it is time to look whether the card is full, and it is.
pub(super) fn full() -> Option<u32> {
    if menu() {
        return None;
    }
    let now = NOW.load(Relaxed);
    (now.is_multiple_of(LOOK) && super::card::memory_used().is_some_and(|[used, room]| used + LEFT > room)).then_some(now)
}

/// The number of the frame.
pub(super) fn now() -> u32 {
    NOW.load(Relaxed)
}

/// A size as the one it is counted with: the second set of pictures is rounded up to 32, 3840x2176 beside a frame of 3840x2160.
fn rounded(size: [u64; 2]) -> [u64; 2] {
    size.map(|n| n.next_multiple_of(32))
}

/// When something was last done with a texture.
pub(super) struct Used {
    last: AtomicU32,
    /// It counts least.
    least: AtomicBool,
}

impl Used {
    pub(super) fn now() -> Used {
        Used { last: AtomicU32::new(NOW.load(Relaxed)), least: AtomicBool::new(false) }
    }

    /// The same for one that takes its place, beside the card or on it again. (Beside it, it counts least until something is done with it.)
    pub(super) fn of_another(last: u32, beside: bool) -> Used {
        Used { last: AtomicU32::new(last), least: AtomicBool::new(beside) }
    }

    /// Something is written into it, or copied out of it. `true`: it counted least until now.
    #[inline]
    pub(super) fn again(&self) -> bool {
        let now = NOW.load(Relaxed);
        if self.last.load(Relaxed) != now {
            self.last.store(now, Relaxed);
        }
        self.least.load(Relaxed) && self.least.swap(false, Relaxed)
    }

    pub(super) fn last(&self) -> u32 {
        self.last.load(Relaxed)
    }

    pub(super) fn is_least(&self) -> bool {
        self.least.load(Relaxed)
    }

    /// It counts least from here on. `false`: it does so already.
    pub(super) fn goes_first(&self) -> bool {
        !self.least.swap(true, Relaxed)
    }

    #[cfg(test)]
    pub(super) fn was(&self, frame: u32) {
        self.last.store(frame, Relaxed);
    }
}

pub(super) fn is_old(last: u32, now: u32) -> bool {
    now.saturating_sub(last) >= OLD
}

/// A texture: where the engine has it in its memory (0: nobody knows), how much it takes there, its size, and when it was last written.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lies {
    pub(super) at: u64,
    pub(super) bytes: u64,
    pub(super) size: [u64; 2],
    pub(super) last: u32,
}

/// Which of these are no part of the picture any more:
///
/// * nobody wrote it for [`OLD`], and another was written since in the same memory of the engine's, so on the console nothing of it is left;
/// * nobody wrote it for [`OLD_PICTURE`], it is as large as the pictures a frame is made of ([`rounded`]), and is none of them. (One that is still shown, behind a
///   menu, is read once a frame.)
/// * nobody wrote it for [`OLD`], and it has the shape of the frame's pictures and is larger than any: the map and the menus draw into pictures of the
///   interface's size, 3840x2160 whatever the output has, and at 1920x1080 a player's card kept five of them, 169 MiB, while it was 150 over its memory.
///
/// All others may be read without being written: maps of shadows and of the world are.
pub(super) fn over_with(all: &[Lies], now: u32) -> Vec<bool> {
    // (As they are counted, the first of them as it is, and how many.)
    let mut sizes: Vec<([u64; 2], [u64; 2], usize)> = Vec::new();
    for l in all.iter().filter(|l| l.size[0] >= WIDE && l.size[0] != l.size[1] && now.saturating_sub(l.last) < LATELY) {
        match sizes.iter_mut().find(|(size, ..)| *size == rounded(l.size)) {
            Some((.., n)) => *n += 1,
            None => sizes.push((rounded(l.size), l.size, 1)),
        }
    }
    let picture = |l: &Lies| l.size[0] != l.size[1] && sizes.iter().any(|&(size, _, n)| size == rounded(l.size) && n >= PICTURES);
    // (Within a fiftieth: a frame of 1088 lines is one of 1080. Not of the rounded size: 1280x720 is counted as 1280x736, which has another shape.)
    let shaped = |a: [u64; 2], b: [u64; 2]| (a[0] * b[1]).abs_diff(a[1] * b[0]) * 50 <= a[0] * b[1];
    // (A screen is wider than high, and no more than four times.)
    let upright = |[wide, high]: [u64; 2]| wide > high && wide <= 4 * high;
    // (Of its own shape only: maps of shadows of 2048x128 or 1536x1748 are written in every frame too, and are no pictures.)
    let larger = |l: &Lies| {
        let mut frames = sizes.iter().filter(|&&(_, size, n)| n >= PICTURES && upright(size) && shaped(l.size, size)).map(|&(size, ..)| size).peekable();
        frames.peek().is_some() && frames.all(|frame| rounded(l.size)[0] > frame[0] && rounded(l.size)[1] > frame[1])
    };
    let over = |l: &Lies| l.at != 0 && all.iter().any(|o| o.last > l.last && o.at != 0 && o.at < l.at.saturating_add(l.bytes) && l.at < o.at.saturating_add(o.bytes));
    all.iter().map(|l| (now.saturating_sub(l.last) >= OLD_PICTURE && picture(l)) || (is_old(l.last, now) && (larger(l) || over(l)))).collect()
}

/// Which of these are over with because their turn is: the engine lays some 640 of its pictures over one another, on pages of 64 KiB, and what is on a page
/// is whose was written there last. `pages`: the numbers of each one's (none: it is not of that pool). Nothing written over at an address of the
/// engine's is seen by [`over_with`] there: each of them has addresses of its own.
///
/// (That the engine's pages tell so is Tequila's finding, 2e1260be, GPL-3.0-or-later. There such a picture is given up; here it goes beside the card
/// with all that is in it, like the others, so nothing is lost where a rule is wrong.)
pub(super) fn turns_over<'a>(all: &[Lies], pages: impl Fn(usize) -> &'a [u32], now: u32) -> Vec<bool> {
    let most = (0..all.len()).flat_map(|n| pages(n)).max().map_or(0, |&page| page as usize + 1);
    let mut last = vec![0u32; most];
    for (n, l) in all.iter().enumerate() {
        pages(n).iter().for_each(|&page| last[page as usize] = last[page as usize].max(l.last));
    }
    // (Two that were written in one frame have no order.)
    all.iter().enumerate().map(|(n, l)| now.saturating_sub(l.last) >= OLD_TURN && pages(n).iter().any(|&page| last[page as usize] > l.last + 1)).collect()
}

/// One of those that may go beside the card: its bytes, for how long nobody may have written it, when it was last written, and how often it came back
/// from there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Idle {
    pub(super) bytes: u64,
    pub(super) old: u32,
    pub(super) last: u32,
    pub(super) back: u32,
}

/// Which of these go beside the card now: those nobody wrote for as long as it takes, the largest first. One that came back stays twice as long each time.
pub(super) fn go_beside(all: &[Idle], now: u32) -> Vec<usize> {
    let mut old: Vec<usize> = (0..all.len()).filter(|&i| now.saturating_sub(all[i].last) >= all[i].old << all[i].back.min(8)).collect();
    old.sort_by_key(|&i| std::cmp::Reverse(all[i].bytes));
    let mut bytes = 0;
    old.retain(|&i| {
        let goes = bytes == 0 || bytes + all[i].bytes <= AT_A_TIME;
        bytes += if goes { all[i].bytes } else { 0 };
        goes
    });
    old.truncate(FEW);
    old
}

/// These count least when the card has not enough for everybody, or as much as others that are drawn into.
pub(super) fn count(these: &[ID3D12Resource], least: bool) {
    let Some(one) = these.first() else { return };
    let how = vec![if least { D3D12_RESIDENCY_PRIORITY_MINIMUM } else { D3D12_RESIDENCY_PRIORITY_HIGH }; these.len()];
    let all: Vec<Option<ID3D12Pageable>> = these.iter().map(|r| r.cast().ok()).collect();
    let mut device: Option<ID3D12Device1> = None;
    // SAFETY: live textures with memory of their own; both lists live for the call. (If it fails they count as they did.)
    unsafe {
        if one.GetDevice(&mut device).is_ok()
            && let Some(device) = device
        {
            let _ = device.SetResidencyPriority(all.len() as u32, all.as_ptr(), how.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_IS: u32 = 10 * OLD;

    fn lies(at: u64, size: [u64; 2], ago: u32) -> Lies {
        Lies { at, bytes: size[0] * size[1] * 4, size, last: NOW_IS - ago }
    }

    /// However long the game is paused, what is behind the menu is as old as when the pause began.
    #[test]
    fn nothing_grows_old_behind_a_menu() {
        let frames = AtomicU32::new(EVERY - 2);
        assert_eq!(counts(&frames, false), None);
        assert!((0..10 * OLD).all(|_| counts(&frames, true).is_none()));
        assert_eq!(counts(&frames, false), Some(EVERY), "and play goes on from there");
    }

    #[test]
    fn what_another_was_written_over_is_over_with() {
        let map = [1024, 1024];
        let all = [
            lies(0x1000_0000, map, OLD),
            // Written later, into the end of it.
            lies(0x1000_0000 + (4 << 20) - 0x1000, map, 5),
            // Behind both: nobody wrote there since.
            lies(0x1100_0000, map, 5 * OLD),
            // Written over by one that is old by now as well: that one is the last there and may be read.
            lies(0x1200_0000, map, 3 * OLD),
            lies(0x1200_0000, map, 2 * OLD),
            // Not old enough, and one whose place nobody knows.
            lies(0x1000_0000, map, OLD - 1),
            lies(0, map, 5 * OLD),
        ];
        assert_eq!(over_with(&all, NOW_IS), [true, false, false, true, false, false, false]);
    }

    #[test]
    fn a_picture_whose_page_another_has_now_is_over_with_soon() {
        let map = [1024, 1024];
        // By turns on page 3; alone on 5 and 6; both of a frame on 7; on 8 the older one was written last but one frame before; on no page.
        let pages: [&[u32]; 9] = [&[1, 2, 3], &[3, 4], &[5, 6], &[7], &[7], &[8], &[8], &[], &[3]];
        let ago = [OLD_TURN, 0, 9 * OLD, OLD_TURN, OLD_TURN, OLD_TURN + 1, OLD_TURN, 9 * OLD, OLD_TURN - 1];
        let all: Vec<Lies> = ago.iter().map(|&ago| lies(0, map, ago)).collect();
        assert_eq!(turns_over(&all, |n| pages[n], NOW_IS), [true, false, false, false, false, false, false, false, false]);
        assert!(turns_over(&[], |_| &[], NOW_IS).is_empty());
    }

    #[test]
    fn one_whose_turn_is_over_goes_sooner_and_later_each_time_it_came_back() {
        let idle = |ago: u32, back: u32| Idle { bytes: 1 << 20, old: OLD_TURN, last: NOW_IS - ago, back };
        assert_eq!(go_beside(&[idle(OLD_TURN, 0), idle(OLD_TURN - 1, 0), idle(OLD_TURN, 1), idle(2 * OLD_TURN, 1)], NOW_IS), [0, 3]);
    }

    #[test]
    fn an_old_picture_as_large_as_the_frames_is_over_with() {
        let (frame, other, map) = ([2560, 1440], [1920, 1080], [2048, 2048]);
        let mut all: Vec<Lies> = (0..PICTURES as u64).flat_map(|i| [lies(0, frame, 1), lies(0, map, 1), lies(0x10_0000 * i, [64, 32], 1)]).collect();
        // (Of the other size too few are written for it to be one of the frame's.)
        all.extend((1..PICTURES).map(|_| lies(0, other, 1)));
        let n = all.len();
        all.extend([lies(0, frame, OLD_PICTURE), lies(0, frame, OLD_PICTURE - 1), lies(0, map, 9 * OLD), lies(0, other, 9 * OLD), lies(0, [64, 32], 9 * OLD)]);
        let found = over_with(&all, NOW_IS);
        assert!(!found[..n].contains(&true));
        assert_eq!(found[n..], [true, false, false, false, false]);
    }

    /// The interface's pictures after the map was shown, at 2560x1440 from 1704x960, beside the wide maps of shadows every frame writes (sizes of a real run).
    #[test]
    fn maps_of_shadows_do_not_hide_what_is_larger_than_a_frame() {
        let mut all: Vec<Lies> = Vec::new();
        for (size, n) in [([1704, 960], 40), ([852, 480], 20), ([2048, 128], 9), ([1536, 1748], 12), ([1024, 2048], 10), ([2560, 1440], 6)] {
            all.extend((0..n).map(|_| lies(0, size, 1)));
        }
        let frame = all.len();
        all.extend((0..4).map(|_| lies(0, [3840, 2160], OLD)));
        all.push(lies(0, [3840, 2160], OLD - 1));
        all.push(lies(0, [4096, 256], OLD));
        let over = over_with(&all, NOW_IS);
        assert!(over[..frame].iter().all(|over| !over), "what is written stays");
        assert_eq!(over[frame..], [true, true, true, true, false, false]);
    }

    #[test]
    fn an_old_picture_of_the_frames_shape_and_larger_is_over_with() {
        for frame in [[1920, 1080], [1920, 1088], [2560, 1440]] {
            let mut all = vec![lies(0, frame, 1); PICTURES];
            let interface = [3840, 2160];
            // The one that is drawn, one that was just now, an old one; an old sheet as wide and one as tall, a map, and a smaller picture.
            all.extend([lies(0, interface, 1), lies(0, interface, OLD - 1), lies(0, interface, OLD)]);
            all.extend([[4096, 1024], [2048, 8192], [4096, 4096], [1280, 720]].map(|size| lies(0, size, 9 * OLD)));
            assert_eq!(over_with(&all, NOW_IS)[PICTURES..], [false, false, true, false, false, false, false], "{frame:?}");
        }
        // Also of frames whose size is counted as one of another shape: 1280x736, 1504x864, 1152x640.
        for frame in [[1280, 720], [1484, 835], [1129, 635], [960, 540]] {
            let mut all = vec![lies(0, frame, 1); PICTURES];
            all.extend([lies(0, [3840, 2160], OLD), lies(0, [3840, 2160], OLD - 1), lies(0, [4096, 4096], 9 * OLD)]);
            assert_eq!(over_with(&all, NOW_IS)[PICTURES..], [true, false, false], "{frame:?}");
        }
        // With no frame being drawn nothing says how large its pictures are.
        assert_eq!(over_with(&[lies(0, [3840, 2160], 9 * OLD)], NOW_IS), [false]);
    }

    #[test]
    fn the_second_set_is_a_little_larger_than_the_frame() {
        for (frame, set, other) in [([3840, 2160], [3840, 2176], [3840, 2208]), ([1920, 1080], [1920, 1088], [1920, 1024]), ([2560, 1440], [2560, 1440], [2560, 1472])] {
            let mut all = vec![lies(0, frame, 1); PICTURES];
            all.extend([lies(0, set, OLD_PICTURE), lies(0, set, 1), lies(0, other, OLD_PICTURE)]);
            assert_eq!(over_with(&all, NOW_IS)[PICTURES..], [true, false, false], "{frame:?}");
        }
    }

    /// The card is full: the largest nobody wrote for long go beside it, no more at a time than a frame has room for, and one that came back stays longer.
    #[test]
    fn the_largest_old_ones_go_beside_the_card_a_few_at_a_time() {
        const MIB: u64 = 1 << 20;
        let idle = |mib: u64, ago: u32, back: u32| Idle { bytes: mib * MIB, old: OLD, last: NOW_IS - ago, back };
        let all = [idle(8, OLD, 0), idle(60, OLD - 1, 0), idle(16, 2 * OLD, 0), idle(12, OLD, 0), idle(20, OLD, 1), idle(1, 9 * OLD, 0)];
        assert_eq!(go_beside(&all, NOW_IS), [2, 3, 5], "32 MiB at a time, and what is written or came back lately stays");
        assert_eq!(go_beside(&[idle(20, 2 * OLD, 1), idle(20, 2 * OLD, 2), idle(20, 4 * OLD, 2)], NOW_IS), [0]);
        assert_eq!(go_beside(&[idle(127, OLD, 0), idle(1, OLD, 0)], NOW_IS), [0], "one goes however large it is");
        assert_eq!(go_beside(&[idle(1, OLD, 0); 40], NOW_IS).len(), 16);
        assert!(go_beside(&all[1..2], NOW_IS).is_empty());
    }

    #[test]
    fn it_counts_as_before_once_something_is_done_with_it() {
        let used = Used::now();
        assert!(!used.again() && !used.is_least());
        assert!(used.goes_first() && !used.goes_first() && used.is_least());
        assert!(used.again() && !used.again() && !used.is_least());
    }
}
