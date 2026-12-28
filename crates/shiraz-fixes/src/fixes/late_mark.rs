//! An entry of one of the title's pools counts as there once it is made, not before (`super::tables::LateMark`,
//! `SHIRAZ_LATE_MARK`).
//!
//! The pool keeps a word for each place: the next free place, or a mark that says the place is taken. To make an entry
//! the title takes a free place, marks it, then has its memory committed, makes the entry in it and stores the
//! addresses the entry goes by. Another thread that clears the world walks the pool by the marks, meets the entry in
//! between, and writes through an address that is not stored yet: `0xc0000005`, writing to address 0 or to what the
//! memory held before. Clearing the world while people are placed in it is what a teleport does.
//!
//! The mark is now set by the last step instead, with an instruction that lets nothing before it come after. Nobody
//! else can take the place meanwhile, as it has left the list of free ones, and nothing between the two asks for it.
//!
//! On by default: it only closes that gap. `SHIRAZ_LATE_MARK=0` (or `off`) leaves the title's code. Nothing is placed
//! unless the code the table names is there, whole.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use super::tables::LateMark;

/// Where the title keeps the pool's address.
static POOL: AtomicUsize = AtomicUsize::new(0);

/// Offsets in the pool: the places' words, and the mark.
const WORDS_AT: usize = 0x28;
const MARK_AT: usize = 0x30;

/// Marks place `number` of `pool` as taken.
///
/// # Safety
/// `pool` is a pool of the title's with a place of that number.
unsafe fn mark(pool: *const u8, number: usize) {
    // SAFETY: by the contract; the title reads and changes the words with atomic instructions too.
    unsafe {
        let words = pool.add(WORDS_AT).cast::<*mut u32>().read();
        let taken = pool.add(MARK_AT).cast::<u32>().read();
        AtomicU32::from_ptr(words.add(number)).fetch_or(taken, Ordering::AcqRel);
    }
}

/// In place of the last step, a store of the entry's number in the entry: the same, then the mark.
///
/// # Safety
/// Called by the title only, at the end of the making of an entry, with what it gives the function this stands for.
unsafe extern "system" fn number_stored(at: *mut u64, number: u64) {
    let pool = POOL.load(Ordering::Relaxed) as *const *const u8;
    // SAFETY: by the contract; the title has the pool while it makes an entry of it.
    unsafe {
        at.write(number);
        mark(pool.read(), number as usize);
    }
}

/// Moves the mark, or changes nothing.
///
/// # Safety
/// `base` is where the image the table is for is mapped, and no title code runs yet.
unsafe fn place(table: &LateMark, base: usize) -> Result<(), String> {
    // SAFETY: mapped code of this image, read before anything is written.
    let there = unsafe { (table.whole.entry.read(base + table.whole.rva), table.mark.entry.read(base + table.mark.rva)) };
    let (Some(_), Some(mark)) = there else {
        return Err("the title's code is not the one the table names".into());
    };
    POOL.store(base + table.pool, Ordering::Relaxed);
    let (last, call) = (base + table.last.rva, table.last.bytes());
    // SAFETY: a direct call of this exact image (its function compared whole), of a function of two arguments; what stands
    // in for it does what it did; no title code runs yet.
    unsafe { super::place::call_site(last, &call, number_stored as *const () as usize) }.map_err(|e| e.to_string())?;
    // The last step marks from here on; the first mark goes.
    // SAFETY: three whole instructions that nobody jumps into and whose registers are made anew after them.
    let gone = unsafe { super::place::patch(base + table.mark.rva, &mark[..], &vec![0x90; mark.len()]) };
    // (With the first one still there the title does as it always did, and marks twice.)
    gone.map_err(|e| format!("the first mark stays: {e}"))
}

/// Moves the mark in the image at `base` if there is a table for its build and the switch has not turned it off. Call
/// before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_LATE_MARK") {
        tracing::info!("late mark: off (SHIRAZ_LATE_MARK)");
        return;
    }
    let Some(table) = super::tables::hooks(blake3_hex).and_then(|h| h.late_mark) else {
        return;
    };
    // SAFETY: the table is for this exact image (its hash), mapped at `base`; no title code runs yet.
    match unsafe { place(&table, base) } {
        Ok(()) => tracing::info!("hook: an entry of the title's pool counts as there once it is made (SHIRAZ_LATE_MARK)"),
        Err(e) => tracing::warn!("late mark: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

    /// The place's mark comes with its number, and no other place's word changes.
    #[test]
    fn the_last_step_marks_the_place() {
        const TAKEN: u32 = 0x1_FFFF;
        // The free places' words name the next one; the high bits are the place's own.
        let mut words = [0x40_0001u32, 0x40_0002, 0x40_0003, 0x40_0004];
        let mut pool = [0u64; 8];
        pool[WORDS_AT / 8] = words.as_mut_ptr() as u64;
        pool[MARK_AT / 8] = u64::from(TAKEN);
        let held = pool.as_ptr().cast::<u8>();
        POOL.store(&raw const held as usize, Ordering::Relaxed);
        let mut entry = 7u64;
        // SAFETY: the pool and the entry above.
        unsafe { number_stored(&mut entry, 2) };
        assert_eq!(entry, 2);
        // SAFETY: the words above.
        let words = unsafe { (&raw const words).read_volatile() };
        assert_eq!(words, [0x40_0001, 0x40_0002, 0x40_0003 | TAKEN, 0x40_0004]);
    }
}
