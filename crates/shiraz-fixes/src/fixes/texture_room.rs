//! Room for more of the records the title's streaming keeps, one a texture (`super::tables::TexturePool`,
//! `SHIRAZ_TEXTURE_ROOM`).
//!
//! The title makes the pool once at its start, of 40,000 records by its own settings. In a long session, or as a mission loads another part of
//! the world, it can run empty, and the title stops itself at the next take (`0x80000003` at +0x3E425DA).
//!
//! The one call that makes it asks for 60,000 here. All that hangs on the count is made from it there and right after: the
//! records, the bits of the free ones, and a table a little longer to find them by.
//!
//! On by default: it only fixes that stop, for less than a megabyte. `SHIRAZ_TEXTURE_ROOM=0` (or `off`) leaves the title's
//! count. Nothing is placed unless the call the table names is there.
// Adapted: see docs/credits.md.

use std::sync::OnceLock;

use super::tables::TexturePool;
use super::place::{Regs, redirect_call};

static POOL: OnceLock<TexturePool> = OnceLock::new();

/// The records the pool is made with where the title asks for `asked`: none stays none, and more than ours is the title's.
fn room(pool: &TexturePool, asked: u32) -> u32 {
    if asked == 0 { 0 } else { asked.max(pool.most) }
}

/// Before the pool is made, with the call's registers: RDX the count, R8 the bytes of a record, 32 bits each.
unsafe extern "C" fn making(regs: *mut Regs) {
    let Some(pool) = POOL.get() else { return };
    // SAFETY: the registers the thunk saved, ours until it goes on.
    let regs = unsafe { &mut *regs };
    let asked = regs.rdx as u32;
    let given = room(pool, asked);
    if given != asked {
        regs.rdx = u64::from(given);
    }
    tracing::info!(
        "texture records: the title's pool holds {given}, it asked for {asked} ({} KB more; SHIRAZ_TEXTURE_ROOM)",
        (u64::from(given - asked) * u64::from(regs.r8 as u32)) >> 10
    );
}

/// Has the pool made with more room in the image at `base` if there is a table for its build and the switch has not turned
/// it off. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_TEXTURE_ROOM") {
        tracing::info!("texture records: the title's own count (SHIRAZ_TEXTURE_ROOM)");
        return;
    }
    let Some(table) = super::tables::hooks(blake3_hex).and_then(|h| h.texture_pool) else {
        return;
    };
    let _ = POOL.set(table);
    // SAFETY: the table is for this exact image (its hash), mapped at `base`; the call is compared first; no title code runs
    // yet.
    if let Err(e) = unsafe { redirect_call(base + table.made.rva, base + table.made.target, making) } {
        tracing::warn!("texture records: {e:#}: a long session may end as the pool runs empty");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

    fn table() -> TexturePool {
        super::super::tables::hooks(BUILD).and_then(|h| h.texture_pool).expect("the build's entry")
    }

    /// An index is 16 bits and 0xFFFE, the lowest mark known, is no record's; twice the title's count would pass it.
    #[test]
    fn every_index_stays_under_the_marks() {
        let t = table();
        assert!(t.most > t.stock && t.most + t.table_more <= 0xFFFE && t.stock * 2 > 0xFFFE);
        assert_eq!([0, 1, t.stock, t.most, 60_001].map(|asked| room(&t, asked)), [0, 60_000, 60_000, 60_000, 60_001]);
    }

    /// The count alone changes, whole, and a larger one stays.
    #[test]
    fn the_call_is_given_the_larger_count_and_nothing_else() {
        let _ = POOL.set(table());
        let mut regs = Regs { r11: 1, r10: 2, r9: 3, r8: 16, rdx: 0xAB_0000_9C40, rcx: 5, rax: 6, flags: 7, ret: 8 };
        // SAFETY: registers of the test's own.
        unsafe { making(&mut regs) };
        assert_eq!((regs.rdx, regs.r11, regs.r10, regs.r9, regs.r8), (60_000, 1, 2, 3, 16));
        assert_eq!((regs.rcx, regs.rax, regs.flags, regs.ret), (5, 6, 7, 8));
        regs.rdx = 0xAB_0000_EA61;
        // SAFETY: as above.
        unsafe { making(&mut regs) };
        assert_eq!(regs.rdx, 0xAB_0000_EA61);
    }
}
