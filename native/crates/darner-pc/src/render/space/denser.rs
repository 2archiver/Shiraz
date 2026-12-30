//! Shiraz 4.1: granules that lie scattered over nearly empty heaps move together, so that those heaps go back to the card (`SHIRAZ_DENSER=0`: they stay).
//!
//! One granule in use keeps its heap. The engine takes a large stretch, gives most of it back, and what is left keeps the heaps: in a player's session on a
//! card with 4 GiB they held 1,368 to 1,500 MiB for 977 to 1,317 MiB of buffers, while Windows had 1,000 to 1,570 MiB of the card's memory in the PC's, which
//! the card reads over the bus in every frame. New granules go into the fullest heap already ([`Backing::take_tile`]); this is for those that are there.
//!
//! The emptiest heaps' granules go into the holes of the fullest ones, at a frame's end, while no list is being recorded and the card is through with all of
//! them ([`Lists::quiet`](super::super::recorder::Lists::quiet)), and while nobody writes through [`Space::write`]. Every address stays as it is: in the
//! granule's own window, in the one before, in those for texels of 12 bytes, and below 2 GiB.
//!
//! The card has to come to rest for it, which takes about as long as a frame. So while the world is played it has to be worth it ([`PLAYED`]), and comes some
//! minutes apart; while one of the game's menus is up nobody sees it, and little is enough ([`IN_A_MENU`]).
//!
//! The way it is done (copies on the mapping queue, then the windows) is from Tequila's `together.rs` by Ememas07 (`df9a9679`, `547263fb`, GPL-3.0), by way of
//! Visix (`3991679`, `13b6207`). When it is done, how much of it, and what a menu has to do with it are Shiraz's.
use std::collections::HashSet;
use std::time::Duration;

use super::super::mapper::Copied;
use super::*;

/// When it is worth it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Worth {
    /// So many bytes of heaps have to go.
    least: u64,
    /// So many bytes move at the most: the card copies them in some 20 ms.
    most: u64,
    /// So long everybody waits for the card at the most.
    wait: Duration,
    /// Not again for so long. (Twice as long each time the card was not through soon enough.)
    pause: Duration,
}
const PLAYED: Worth = Worth { least: 128 << 20, most: 160 << 20, wait: Duration::from_millis(250), pause: Duration::from_secs(180) };
const IN_A_MENU: Worth = Worth { least: 24 << 20, most: 256 << 20, wait: Duration::from_millis(120), pause: Duration::from_secs(8) };
const EVERY: Duration = Duration::from_secs(2);

pub(super) struct Turn {
    /// When it is looked at again, and when it may be done in play again.
    look: Instant,
    play: Instant,
    /// It is to be done at a frame's end from now on.
    wanted: Option<Worth>,
    /// So many times in a row the card was not through soon enough.
    late: u32,
    /// Something went wrong with it: no more of it in this run.
    over: bool,
    /// Since the start: how often, bytes of heaps that went, bytes that moved, how often it was not through, and the milliseconds it all took.
    times: u64,
    went: u64,
    moved: u64,
    not: u64,
    took: f64,
}

impl Default for Turn {
    fn default() -> Turn {
        let now = Instant::now();
        Turn { look: now + EVERY, play: now + PLAYED.pause, wanted: None, late: 0, over: false, times: 0, went: 0, moved: 0, not: 0, took: 0.0 }
    }
}

/// Which heaps run empty when what is in them moves into the others: of these (the number, how many of its granules are in use, and how many it has). At least
/// `spare` granules stay free in those. None: too little would come of it.
fn emptied(mut heaps: Vec<(u32, u32, u32)>, spare: u32, worth: Worth) -> Vec<u32> {
    // (One with nothing in it goes by itself.)
    heaps.retain(|h| h.1 != 0);
    heaps.sort_unstable_by_key(|&(n, used, _)| (used, std::cmp::Reverse(n)));
    let mut room: u32 = heaps.iter().map(|h| h.2 - h.1).sum();
    let (mut moves, mut bytes, mut going) = (0, 0, Vec::new());
    for &(n, used, all) in &heaps {
        let left = room - (all - used);
        if u64::from(moves + used) * GRANULE > worth.most || moves + used + spare > left {
            break;
        }
        (moves, room, bytes) = (moves + used, left, bytes + u64::from(all) * GRANULE);
        going.push(n);
    }
    if bytes < worth.least {
        going.clear();
    }
    going
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| shiraz_fixes::careful::new("SHIRAZ_DENSER"))
}

impl Space {
    fn turn(&self) -> MutexGuard<'_, Turn> {
        self.turn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn sparse(b: &Backing, worth: Worth) -> Vec<u32> {
        // (Those dealt out in pieces, on the card.)
        let dealt = b.heaps.iter().enumerate().filter(|(_, t)| t.heap.as_ref().is_some_and(|h| !h.spill) && !t.shows.is_empty());
        emptied(dealt.map(|(n, t)| (n as u32, t.used, t.shows.len() as u32)).collect(), low() as u32, worth)
    }

    /// Whether granules are to move together at this frame's end, and how long the card may be waited for. `short`: the card is short of memory; `menu`: one
    /// of the game's menus is up.
    pub(crate) fn wants_denser(&self, short: bool, menu: bool) -> Option<Duration> {
        if !on() || !short {
            return None;
        }
        self.wants_denser_if(menu)
    }

    fn wants_denser_if(&self, menu: bool) -> Option<Duration> {
        let (mut turn, now) = (self.turn(), Instant::now());
        if turn.over {
            return None;
        }
        let worth = if menu { IN_A_MENU } else { PLAYED };
        if turn.wanted.is_some_and(|w| w != worth) {
            turn.wanted = None;
        }
        if turn.wanted.is_none() && turn.look <= now && (menu || turn.play <= now) {
            turn.look = now + EVERY;
            turn.wanted = (!Self::sparse(&self.lock(), worth).is_empty()).then_some(worth);
        }
        turn.wanted.map(|w| w.wait)
    }

    /// The card was not through soon enough: it was `waited` for in vain.
    pub(crate) fn not_denser(&self, waited: Duration) {
        let mut turn = self.turn();
        let worth = turn.wanted.take().unwrap_or(PLAYED);
        turn.late += 1;
        let pause = worth.pause * (1 << turn.late.min(4));
        let next = Instant::now() + pause;
        if worth == PLAYED { turn.play = next } else { turn.look = next }
        (turn.not, turn.took) = (turn.not + 1, turn.took + waited.as_secs_f64() * 1e3);
    }

    /// Moves them. Only while the card is through with all lists and nobody begins one ([`Lists::quiet`](super::super::recorder::Lists::quiet)), which took
    /// `waited`. The heaps go some frames later: whoever read through a pointer just now finds the same bytes there until then.
    pub(crate) fn make_denser(&self, waited: Duration) {
        let began = Instant::now();
        let worth = self.turn().wanted.take().unwrap_or(PLAYED);
        let done = self.moved_together(worth);
        let took = (waited + began.elapsed()).as_secs_f64() * 1e3;
        let mut turn = self.turn();
        let now = Instant::now();
        (turn.look, turn.play, turn.late, turn.took) = (now + EVERY.max(IN_A_MENU.pause), now + PLAYED.pause, 0, turn.took + took);
        match done {
            Ok((went, moved)) => {
                (turn.times, turn.went, turn.moved) = (turn.times + u64::from(went != 0), turn.went + went, turn.moved + moved);
                drop(turn);
                if went != 0 {
                    tracing::info!(
                        "PC renderer: buffers moved together: {} MiB of them, for {} MiB of heaps that go back to the card, in {took:.0} ms ({:.0} until the card was through){}",
                        moved >> 20,
                        went >> 20,
                        waited.as_secs_f64() * 1e3,
                        if worth == IN_A_MENU { ", behind a menu" } else { "" }
                    );
                }
            }
            Err(why) => {
                turn.over = true;
                drop(turn);
                tracing::warn!(why, "PC renderer: buffers did not move together, and stay where they are from now on");
            }
        }
    }

    /// The bytes of the heaps that go, and of what moved.
    fn moved_together(&self, worth: Worth) -> Result<(u64, u64), String> {
        let _nobody_writes = self.moving.write().unwrap_or_else(|e| e.into_inner());
        let mut b = self.lock();
        let going: HashSet<u32> = Self::sparse(&b, worth).into_iter().collect();
        // (The fullest heaps are filled first, those with nothing in them not at all.)
        let mut room: Vec<(u32, u32)> = b.free.iter().copied().filter(|t| !going.contains(&t.0) && b.heaps[t.0 as usize].used != 0).collect();
        room.sort_by_key(|t| (std::cmp::Reverse(b.heaps[t.0 as usize].used), *t));
        let mut moves: Vec<((u32, u32), u64)> = b.places.iter().filter(|(_, t)| going.contains(&t.0)).map(|(g, t)| (*t, *g)).collect();
        moves.sort_unstable();
        // (Not worth it any more, or something else lies in one of them than what the books of places have.)
        let used: u64 = going.iter().map(|&n| u64::from(b.heaps[n as usize].used)).sum();
        if going.is_empty() || moves.len() > room.len() || moves.len() as u64 != used {
            return Ok((0, 0));
        }
        let place = |t: (u32, u32)| u64::from(t.1) * GRANULE;
        let mut copies: Vec<Copied> = Vec::with_capacity(moves.len());
        for (&(old, _), &new) in moves.iter().zip(&room) {
            let (from, to) = (&b.heaps[old.0 as usize].there()._whole, &b.heaps[new.0 as usize].there()._whole);
            match copies.last_mut() {
                // (In a row on both sides: one copy.)
                Some(c) if c.from == *from && c.to == *to && c.at + c.len == place(old) && c.into + c.len == place(new) => c.len += GRANULE,
                _ => copies.push(Copied { from: from.clone(), at: place(old), to: to.clone(), into: place(new), len: GRANULE }),
            }
        }
        // (Before the books change: if the card has no list for it, everything stays as it is.)
        let list = self.mapper.copy_tiles(&copies)?;
        let mut runs = Runs::default();
        let mut pointers: Vec<(u64, usize, usize)> = Vec::new();
        for (&(old, g), &new) in moves.iter().zip(&room) {
            b.free.remove(&new);
            b.heaps[old.0 as usize].used -= 1;
            b.heaps[new.0 as usize].used += 1;
            b.places.insert(g, new);
            // Every place in the windows that shows it: its own, a second address, the window before, those for texels of 12 bytes.
            let mut shows: Vec<Place> = b.heaps[old.0 as usize].shows[old.1 as usize].iter().copied().filter(|p| b.shown.get(p) == Some(&old)).collect();
            shows.sort_unstable();
            shows.dedup();
            shows.into_iter().for_each(|(window, earlier, to)| runs.add(window.into(), earlier.into(), to, new));
            let (from, to) = (b.heaps[old.0 as usize].there().cpu, b.heaps[new.0 as usize].there().cpu);
            if from != 0 && to != 0 {
                pointers.push((g, from + place(old) as usize, to + place(new) as usize));
            }
        }
        if let Err(why) = self.map(&mut b, runs.0) {
            // (Only a window that is not there fails, and these are.)
            tracing::error!(why, "PC renderer: memory of buffers that moved together is not shown everywhere");
            self.turn().over = true;
        }
        let heaps: Vec<Heap> = going.iter().filter_map(|&n| self.nothing_leads_to(&mut b, n)).collect();
        self.mapper.settle();
        drop(list);
        for (g, old, new) in pointers {
            // (What is shown in place meanwhile keeps its own.)
            if self.granule(g) == old {
                self.set_granule(g, new);
            }
        }
        let (went, now) = (heaps.iter().map(|h| h.bytes).sum(), self.frame.load(Relaxed));
        b.moved_out.extend(heaps.into_iter().map(|h| (now, h)));
        Ok((went, moves.len() as u64 * GRANULE))
    }

    /// For the log's line.
    pub(super) fn denser_line(&self) -> String {
        let t = self.turn();
        format!(
            "; {} times {} MiB of buffers moved together, for {} MiB of heaps, {} times the card was not through for it, {:.0} ms in all",
            t.times,
            t.moved >> 20,
            t.went >> 20,
            t.not,
            t.took
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::testgpu::Gpu;

    const PER_HEAP: u32 = (HEAP / GRANULE) as u32;
    /// (So that a test need not fill hundreds of MiB.)
    const SOME: Worth = Worth { least: 16 << 20, most: 64 << 20, wait: Duration::ZERO, pause: Duration::from_secs(1) };

    fn all(heaps: impl IntoIterator<Item = (u32, u32)>) -> Vec<(u32, u32, u32)> {
        heaps.into_iter().map(|(n, used)| (n, used, PER_HEAP)).collect()
    }

    #[test]
    fn only_heaps_whose_granules_fit_into_the_others_run_empty_and_only_for_enough() {
        let per_mib = (1 << 20) / GRANULE as u32;
        // Half of all: the emptier half goes, but for what stays free; and no more than may move at once.
        let going = emptied(all((0..200).map(|n| (n, PER_HEAP / 2))), 128, PLAYED);
        assert_eq!(going.len() as u32, 160 * per_mib / (PER_HEAP / 2));
        assert!(going.contains(&199) && !going.contains(&0), "the last ones go");
        // The emptiest first; those with nothing in them are no business of this.
        let mixed = all((0..40).map(|n| (n, 0)).chain((40..80).map(|n| (n, 4))).chain((80..100).map(|n| (n, 50))));
        let going = emptied(mixed, 64, PLAYED);
        assert!(!going.is_empty() && going.iter().all(|n| (40..80).contains(n)), "{going:?}");
        // Full ones, a few, none: nothing comes of it. A menu is content with less.
        assert!(emptied(all((0..400).map(|n| (n, PER_HEAP - 1))), 128, PLAYED).is_empty() && emptied(Vec::new(), 128, PLAYED).is_empty());
        let few = || all((0..20).map(|n| (n, 1)));
        assert!(emptied(few(), 128, PLAYED).is_empty());
        assert!(!emptied(few(), 128, IN_A_MENU).is_empty());
    }

    /// Everything reads the same at the same addresses afterwards, for the card and the processor, what the card wrote as well; and the heaps go.
    fn moves_together(copies: bool) {
        let Some(gpu) = Gpu::get() else { return };
        let space = Space::made(&gpu.device, copies).expect("the space");
        // 32 heaps full; then three of four granules go, but for some. It crosses the seam of two windows.
        const COUNT: u64 = 32 * PER_HEAP as u64;
        let from = 5 * STEP - COUNT / 2 * GRANULE;
        let at = |n: u64| from + n * GRANULE;
        let word = |n: u64| [n as u32 ^ 0x5a5a_0000, n as u32];
        for n in 0..COUNT {
            let bytes = word(n);
            space.hold(at(n), GRANULE).expect("held");
            // SAFETY: eight bytes of ours.
            unsafe { space.write(at(n) + 0x100, bytes.as_ptr().cast(), 8) }.expect("written");
        }
        let seam = 5 * STEP;
        space.hold(seam - GRANULE, 2 * GRANULE).expect("held");
        let stays = |n: u64| n % 4 == 0 || at(n) == seam || at(n) == seam - GRANULE;
        (0..COUNT).filter(|&n| !stays(n)).for_each(|n| space.let_go(at(n), GRANULE));
        (0..=FRAMES).for_each(|_| space.frame());
        // One leaves while others move: it goes when its frames are over, all the same.
        let leaves = COUNT - 4;
        space.let_go(at(leaves), GRANULE);
        // A second address, a window for texels of 12 bytes, and something the card wrote.
        let low = space.short(at(8), 64).expect("a second address");
        let twelve = space.on_twelve(at(12) + 0x100, 120).map(|(window, at, _)| (window.clone(), at));
        crate::render::mapper::tests::before(&gpu.device, &gpu.queue);
        let (window, place) = space.place(at(16)).expect("a window");
        // SAFETY: inside windows that are live.
        gpu.run(|list| unsafe { list.CopyBufferRegion(window, place + 0x200, space.place(at(20)).unwrap().0, space.place(at(20)).unwrap().1 + 0x100, 8) });
        let before = space.counts.heaps.load(Relaxed);
        space.turn().wanted = Some(SOME);
        space.make_denser(Duration::from_millis(7));
        assert_eq!(space.turn().times, 1, "{}", space.denser_line());
        // With nothing to gain by now it is over at once.
        space.turn().wanted = Some(SOME);
        space.make_denser(Duration::ZERO);
        assert_eq!((space.turn().times, space.turn().wanted), (1, None));
        crate::render::mapper::tests::before(&gpu.device, &gpu.queue);
        let read = |at: u64| {
            let (window, place) = space.place(at).expect("a window");
            let bytes = gpu.read_buffer(window, place, 8);
            [0, 4].map(|n| u32::from_le_bytes(bytes[n..n + 4].try_into().unwrap()))
        };
        for n in (0..COUNT).filter(|&n| stays(n)) {
            if !copies {
                let mut own = [0u32; 2];
                // SAFETY: eight bytes of ours.
                assert!(unsafe { space.read(at(n) + 0x100, own.as_mut_ptr().cast(), 8) } && own == word(n), "the processor at {n}: {own:x?}");
            }
            assert_eq!(read(at(n) + 0x100), word(n), "the card at {n}");
        }
        assert_eq!(read(at(16) + 0x200), word(20), "what the card wrote");
        assert_eq!(read(low + 0x100), word(8), "at the second address");
        if let Some((window, place)) = twelve {
            assert_eq!(gpu.read_buffer(&window, place, 4), word(12)[0].to_le_bytes(), "in a window that begins earlier");
        }
        // What is written now is seen, and what is held anew has memory.
        for n in 0..32 {
            space.hold(at(4 * n + 1), GRANULE).expect("held");
            let bytes = word(9000 + n);
            // SAFETY: eight bytes of ours.
            unsafe { space.write(at(4 * n + 1), bytes.as_ptr().cast(), 8).and(space.write(at(4 * n), bytes.as_ptr().cast(), 8)) }.expect("written");
        }
        crate::render::mapper::tests::before(&gpu.device, &gpu.queue);
        (0..32).for_each(|n| assert_eq!((read(at(4 * n)), read(at(4 * n + 1)), read(at(4 * n) + 0x100)), (word(9000 + n), word(9000 + n), word(4 * n))));
        (0..=2 * FRAMES).for_each(|_| space.frame());
        assert!(!space.lock().places.contains_key(&(at(leaves) / GRANULE)), "it left");
        let after = space.counts.heaps.load(Relaxed);
        assert!(before - after >= SOME.least, "{} MiB of {}", (before - after) >> 20, before >> 20);
        println!("{} of {} MiB of heaps went{}", (before - after) >> 20, before >> 20, space.denser_line());
    }

    #[test]
    fn buffers_that_move_together_read_the_same_and_their_heaps_go() {
        moves_together(false);
    }

    #[test]
    fn they_do_so_where_the_processor_does_not_reach_the_card() {
        moves_together(true);
    }

    /// Others write all the time while buffers move, and every time what they wrote last is there.
    #[test]
    fn nothing_written_while_they_move_is_lost() {
        for copies in [false, true] {
            let Some(gpu) = Gpu::get() else { return };
            let space = Space::made(&gpu.device, copies).expect("the space");
            const COUNT: u64 = 32 * PER_HEAP as u64;
            let at = |n: u64| (9 << 32) + n * GRANULE;
            (0..COUNT).for_each(|n| _ = space.hold(at(n), GRANULE).expect("held"));
            (0..COUNT).filter(|n| n % 4 != 0).for_each(|n| space.let_go(at(n), GRANULE));
            (0..=FRAMES).for_each(|_| space.frame());
            let over = AtomicBool::new(false);
            let last: Vec<u32> = std::thread::scope(|s| {
                let writers: Vec<_> = (0..4u64)
                    .map(|w| {
                        let (space, over) = (&space, &over);
                        s.spawn(move || {
                            let mut round = 0u32;
                            while !over.load(Relaxed) || round < 3 {
                                round += 1;
                                for n in (0..COUNT / 4).filter(|n| n % 4 == w) {
                                    // SAFETY: four bytes of ours.
                                    unsafe { space.write(at(4 * n), (&raw const round).cast(), 4) }.expect("written");
                                }
                            }
                            round
                        })
                    })
                    .collect();
                std::thread::sleep(Duration::from_millis(20));
                space.turn().wanted = Some(SOME);
                space.make_denser(Duration::ZERO);
                assert_eq!(space.turn().times, 1);
                std::thread::sleep(Duration::from_millis(5));
                over.store(true, Relaxed);
                writers.into_iter().map(|w| w.join().unwrap()).collect()
            });
            crate::render::mapper::tests::before(&gpu.device, &gpu.queue);
            for n in (0..COUNT / 4).step_by(7) {
                let (window, place) = space.place(at(4 * n)).expect("a window");
                assert_eq!(gpu.read_buffer(window, place, 4), last[(n % 4) as usize].to_le_bytes(), "at {n}, copies {copies}");
            }
        }
    }

    #[test]
    fn a_menu_is_content_with_less_and_a_card_that_is_behind_is_left_alone() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Space::made(&gpu.device, true).expect("the space");
        const COUNT: u64 = 16 * PER_HEAP as u64;
        let at = |n: u64| (9 << 32) + n * GRANULE;
        (0..COUNT).for_each(|n| _ = space.hold(at(n), GRANULE).expect("held"));
        (0..COUNT).filter(|n| n % 8 != 0).for_each(|n| space.let_go(at(n), GRANULE));
        (0..=FRAMES).for_each(|_| space.frame());
        let soon = || (space.turn().look, space.turn().play) = (Instant::now(), Instant::now());
        assert_eq!(space.wants_denser(false, true), None, "the card has room");
        soon();
        assert_eq!(space.wants_denser_if(false), None, "64 MiB of heaps are not worth it in play");
        soon();
        assert_eq!(space.wants_denser_if(true), Some(IN_A_MENU.wait));
        assert_eq!(space.wants_denser_if(true), Some(IN_A_MENU.wait), "until it is done");
        space.not_denser(Duration::from_millis(120));
        assert_eq!(space.wants_denser_if(true), None);
        let first = space.turn().look;
        space.not_denser(Duration::from_millis(120));
        assert!(space.turn().play > Instant::now() + PLAYED.pause && space.turn().look == first, "longer each time");
        soon();
        assert!(space.wants_denser_if(true).is_some() && space.wants_denser_if(false).is_none(), "the menu closed meanwhile");
    }
}
