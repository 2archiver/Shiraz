//! The memory that vehicles' shapes are worked out in: no endless search in it, and no place in its lists twice (`SHIRAZ_VEHICLE_BUFFERS`).
//!
//! The title cuts that memory into stretches, in two lists: all in order, and the free ones. Two searches take a stretch from the free list, from its
//! begin or its end, and one gives a stretch back. Each walks until it finds what it wants or the list's end. Two games froze for good in the first: the
//! free list had a loop, a job went round in it with a lock held, and after 30 seconds the title's own watch ended the game.
//!
//! How a list gets a loop: a vehicle whose stretch is to grow gives it back and takes a longer one, in two steps. Two jobs at it for one vehicle can give
//! back once and take twice, and the vehicle is then in the lists two times. So:
//!
//! - Who takes while still in the lists gives back first.
//! - Before a walk of the title's the same walk is made here, over each stretch once at the most. One that does not end, or leaves the table, is not made:
//!   who takes is told the title's own "no room" (it tries again, and draws the vehicle without), and what is given back stays taken.
//! - One thread at a time.
//!
//! The find, the places and how the lists are laid out are larp-more-better's (`vehfree.rs`, `vehlock.rs`), by way of Tequila; GPL-3.0-or-later. Written
//! again for Shiraz.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use super::guard::worth_a_line;
use super::place::{self, DetourError};

const SWITCH: &str = "SHIRAZ_VEHICLE_BUFFERS";

/// Takes the first free stretch that is long enough, or the last; and gives one back. Their first instructions.
const TAKE_FIRST: (usize, &[u8]) = (0x262_6830, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
const TAKE_LAST: (usize, &[u8]) = (0x262_6930, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
const GIVE: (usize, &[u8]) = (0xAD_5100, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55]);

/// The title's words for the lists: how many stretches the table has, its address, the first number that is for free ones (the numbers before are the
/// vehicles'), and the begin and the end of the lists.
const MANY: usize = 0x908_F01C;
const TABLE: usize = 0x908_F020;
const FIRST_FREE: usize = 0x908_F02E;
const BEGIN: usize = 0x908_F030;
const END: usize = 0x908_F032;

const NONE: u16 = 0xFFFF;

/// A stretch as the title has it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Stretch {
    next: u16,
    before: u16,
    free_next: u16,
    free_before: u16,
    from: u32,
    long: u32,
    rest: u32,
}

impl Stretch {
    /// In neither list.
    fn out(&self) -> bool {
        self.long == 0 && [self.next, self.before, self.free_next, self.free_before] == [NONE; 4]
    }
}

struct Lists<'a> {
    table: &'a [Stretch],
    first_free: u16,
    begin: u16,
    end: u16,
}

impl Lists<'_> {
    fn at(&self, n: u16) -> Option<Stretch> {
        self.table.get(usize::from(n)).copied()
    }

    fn all_there(&self, numbers: &[u16]) -> bool {
        numbers.iter().all(|n| self.at(*n).is_some())
    }

    /// Goes from `n` on as `next` says until it says nothing: where that is. None if the walk does not end, or leaves the table.
    fn walk(&self, mut n: u16, next: impl Fn(&Stretch) -> Option<u16>) -> Option<(u16, Stretch)> {
        for _ in 0..=self.table.len() {
            let stretch = self.at(n)?;
            match next(&stretch) {
                Some(on) => n = on,
                None => return Some((n, stretch)),
            }
        }
        None
    }

    /// Whether taking one of `long` ends: from the begin of the free list, or `backward` from its end.
    fn takes(&self, long: u32, backward: bool) -> bool {
        let on = |s: &Stretch| if backward { s.free_before } else { s.free_next };
        let (from, to) = if backward { (self.end, self.begin) } else { (self.begin, self.end) };
        let Some(first) = self.at(from).map(|s| on(&s)) else { return false };
        if first == to {
            return true;
        }
        let Some((_, found)) = self.walk(first, |s| (s.long < long && on(s) != to).then(|| on(s))) else { return false };
        match found.long.cmp(&long) {
            std::cmp::Ordering::Less => true,
            // The vehicle's goes in beside it, and it goes out of both lists where nothing is left of it.
            std::cmp::Ordering::Equal => self.all_there(&[found.next, found.before, found.free_next, found.free_before]),
            std::cmp::Ordering::Greater => self.all_there(&[if backward { found.next } else { found.before }]),
        }
    }

    fn vehicle_s(&self, n: u16) -> Option<Stretch> {
        self.at(n).filter(|_| n < self.first_free && ![self.begin, self.end].contains(&n))
    }

    /// Whether giving back `n` ends. With a free neighbour the title makes one of the two; without, it takes the first unused number for free ones, and
    /// goes back over the vehicles' to the free one before, or the begin.
    fn gives(&self, n: u16) -> bool {
        let Some(own) = self.vehicle_s(n) else { return false };
        if own.out() {
            return true;
        }
        let (Some(before), Some(next)) = (self.at(own.before), self.at(own.next)) else { return false };
        let free = |n: u16| n >= self.first_free && ![self.begin, self.end].contains(&n);
        match (free(own.before), free(own.next)) {
            (true, true) => return self.all_there(&[next.next, next.free_next]),
            (true, false) | (false, true) => return true,
            (false, false) => {}
        }
        let unused = (self.first_free..).zip(self.table.iter().skip(self.first_free.into())).find(|(_, s)| s.long == 0).map(|(n, _)| n);
        if unused.is_none_or(|n| [self.begin, self.end].contains(&n)) {
            return false;
        }
        let last = if own.before >= self.first_free {
            Some((own.before, before))
        } else {
            self.walk(own.before, |s| (s.before < self.first_free).then_some(s.before)).and_then(|(_, s)| Some((s.before, self.at(s.before)?)))
        };
        last.is_some_and(|(n, s)| n != self.end && self.at(s.free_next).is_some())
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static FIRST: AtomicUsize = AtomicUsize::new(0);
static LAST: AtomicUsize = AtomicUsize::new(0);
static GIVEN: AtomicUsize = AtomicUsize::new(0);
/// Walks that were not made, and vehicles that took while still in the lists.
static ENDLESS: AtomicU64 = AtomicU64::new(0);
static TWICE: AtomicU64 = AtomicU64::new(0);

/// `f`, while no other thread is in here; the thread that is may come again (the title's functions call one another).
fn alone<R>(f: impl FnOnce() -> R) -> R {
    static LISTS: Mutex<()> = Mutex::new(());
    thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });
    if INSIDE.get() {
        return f();
    }
    let _one = LISTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    INSIDE.set(true);
    let answer = f();
    INSIDE.set(false);
    answer
}

/// What `look` says of the title's lists as they are now. None before they are made, or where they are no lists of this kind.
///
/// # Safety
/// The title's threads change them in here only ([`alone`]).
unsafe fn with_lists<R>(look: impl FnOnce(&Lists) -> R) -> Option<R> {
    let base = BASE.load(Relaxed);
    // SAFETY: the title's own words, in its image; the table has as many as it says, for as long as the title runs.
    unsafe {
        let word = |at: usize| ((base + at) as *const u16).read_volatile();
        let (many, table) = (((base + MANY) as *const u32).read_volatile() as usize, ((base + TABLE) as *const usize).read_volatile());
        // (The title reads a number as one with a sign.)
        if table == 0 || !table.is_multiple_of(align_of::<Stretch>()) || !(1..=0x8000).contains(&many) {
            return None;
        }
        Some(look(&Lists { table: std::slice::from_raw_parts(table as *const Stretch, many), first_free: word(FIRST_FREE), begin: word(BEGIN), end: word(END) }))
    }
}

fn left_out(what: &str, vehicle: u64) {
    if let Some(n) = worth_a_line(&ENDLESS) {
        tracing::warn!("vehicle buffers: {what} for {} would not have ended: left out ({n} so far; {SWITCH})", vehicle as u16);
    }
}

/// Gives back, if that ends: whether it did.
///
/// # Safety
/// As [`with_lists`].
unsafe fn give_back(vehicle: u64) -> Option<u64> {
    // SAFETY: by contract; then the title's function with its argument.
    unsafe {
        if with_lists(|lists| lists.gives(vehicle as u16)) == Some(false) {
            left_out("giving back", vehicle);
            return None;
        }
        Some(std::mem::transmute::<usize, extern "system" fn(u64) -> u64>(GIVEN.load(Relaxed))(vehicle))
    }
}

fn take(title_s: &AtomicUsize, backward: bool, vehicle: u64, long: u64) -> u64 {
    alone(|| {
        // SAFETY: inside `alone`; then the title's function with its arguments.
        unsafe {
            if with_lists(|lists| lists.vehicle_s(vehicle as u16).is_some_and(|own| !own.out())) == Some(true) {
                if let Some(n) = worth_a_line(&TWICE) {
                    tracing::info!("vehicle buffers: {} took a stretch while it had one: that is given back first ({n} so far; {SWITCH})", vehicle as u16);
                }
                if give_back(vehicle).is_none() {
                    return 0;
                }
            }
            if with_lists(|lists| lists.vehicle_s(vehicle as u16).is_some() && lists.takes(long as u32, backward)) == Some(false) {
                left_out("a search", vehicle);
                return 0;
            }
            std::mem::transmute::<usize, extern "system" fn(u64, u64) -> u64>(title_s.load(Relaxed))(vehicle, long)
        }
    })
}

extern "system" fn take_first(vehicle: u64, long: u64) -> u64 {
    take(&FIRST, false, vehicle, long)
}

extern "system" fn take_last(vehicle: u64, long: u64) -> u64 {
    take(&LAST, true, vehicle, long)
}

extern "system" fn give(vehicle: u64) -> u64 {
    // SAFETY: inside `alone`.
    alone(|| unsafe { give_back(vehicle) }.unwrap_or(0))
}

/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
unsafe fn put(base: usize) -> Result<(), DetourError> {
    // SAFETY: by contract; whole instructions at the begin of three functions, compared first, and hooks with their signatures.
    unsafe {
        super::guard::compare(base, &[TAKE_FIRST, TAKE_LAST, GIVE])?;
        BASE.store(base, Relaxed);
        // (Giving back first: the other two need it.)
        place::detour(base + GIVE.0, GIVE.1, &[], give as *const () as usize, &GIVEN)?;
        place::detour(base + TAKE_FIRST.0, TAKE_FIRST.1, &[], take_first as *const () as usize, &FIRST)?;
        place::detour(base + TAKE_LAST.0, TAKE_LAST.1, &[], take_last as *const () as usize, &LAST)
    }
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, SWITCH, "the lists of the vehicles' memory have no vehicle twice, and a search in them ends", put);
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn stretch(before: u16, next: u16, free_before: u16, free_next: u16, long: u32) -> Stretch {
        Stretch { next, before, free_next, free_before, from: 0, long, rest: 0 }
    }
    const OUT: Stretch = stretch(NONE, NONE, NONE, NONE, 0);

    /// Three vehicles (0 to 2; 2 is out), free ones 3 to 6, begin 7 and end 8: 7, 0, 3 (40 long), 1, 4 (100 long), 8.
    fn sound() -> [Stretch; 9] {
        [
            stretch(7, 3, NONE, NONE, 10),
            stretch(3, 4, NONE, NONE, 20),
            OUT,
            stretch(0, 1, 7, 4, 40),
            stretch(1, 8, 3, 8, 100),
            OUT,
            OUT,
            stretch(NONE, 0, NONE, 3, 0),
            stretch(4, NONE, 4, NONE, 0),
        ]
    }

    fn lists(table: &[Stretch]) -> Lists<'_> {
        Lists { table, first_free: 3, begin: 7, end: 8 }
    }

    #[test]
    fn a_stretch_is_laid_out_as_the_title_s() {
        assert_eq!((size_of::<Stretch>(), std::mem::offset_of!(Stretch, free_next), std::mem::offset_of!(Stretch, long)), (20, 4, 12));
    }

    #[test]
    fn every_walk_in_sound_lists_is_made() {
        let table = sound();
        let lists = lists(&table);
        for long in [1, 40, 41, 100, 101] {
            assert!(lists.takes(long, false) && lists.takes(long, true), "{long}");
        }
        assert!(lists.gives(0) && lists.gives(1) && lists.gives(2));
        assert!(lists.vehicle_s(2).unwrap().out() && !lists.vehicle_s(0).unwrap().out());
    }

    #[test]
    fn with_nothing_free_taking_ends_and_giving_back_goes_to_the_begin() {
        let mut table = [OUT; 9];
        (table[0], table[1]) = (stretch(7, 1, NONE, NONE, 10), stretch(0, 8, NONE, NONE, 20));
        (table[7], table[8]) = (stretch(NONE, 0, NONE, 8, 0), stretch(1, NONE, 7, NONE, 0));
        assert!(lists(&table).takes(5, false) && lists(&table).takes(5, true) && lists(&table).gives(1));
        // No number left for what gets free.
        for n in 3..7 {
            table[n].long = 1;
        }
        assert!(!lists(&table).gives(1));
    }

    #[test]
    fn a_loop_and_a_number_outside_the_table_are_found() {
        let mut table = sound();
        table[4].free_next = 3;
        assert!(!lists(&table).takes(101, false), "3, 4, 3, 4 and so on");
        assert!(lists(&table).takes(30, false), "it ends before the loop");
        table[4].free_next = 5000;
        assert!(!lists(&table).takes(101, false));
        let mut table = sound();
        table[3].free_before = 4;
        assert!(!lists(&table).takes(101, true));
        // A vehicle that is in the list twice: 1 before itself.
        let mut table = sound();
        (table[3], table[4]) = (OUT, OUT);
        (table[0].next, table[1].before, table[1].next) = (1, 1, 8);
        assert!(!lists(&table).gives(1));
        assert!(!lists(&sound()).gives(3) && !lists(&sound()).gives(7) && !lists(&sound()).gives(NONE), "no vehicle's");
    }

    #[test]
    fn a_thread_comes_in_again_and_others_wait() {
        static NOW: AtomicU64 = AtomicU64::new(0);
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    for _ in 0..200 {
                        alone(|| {
                            assert_eq!(NOW.fetch_add(1, Relaxed), 0);
                            alone(std::thread::yield_now);
                            NOW.fetch_sub(1, Relaxed);
                        });
                    }
                });
            }
        });
    }
}
