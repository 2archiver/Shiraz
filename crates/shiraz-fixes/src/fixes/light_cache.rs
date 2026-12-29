//! The light cache is cleared after a change of the graphics settings (`super::tables::LightCache`, `SHIRAZ_LIGHT_CACHE_CLEAR`).
//!
//! A change of the settings during play has the title make the buffers and pictures of its light cache again, with whatever their memory held before, and
//! ask for them to be cleared: it sets a flag. But the preparation of each frame writes that flag anew before anybody reads it, and only from whether a
//! loading screen has just gone. So the request is lost, and light keeps colours that were never there.
//!
//! The request now goes where the preparation looks: into the byte that says that the last frame had a loading screen, which lies right behind the flag.
//! The next frame has none, so its preparation finds that one has just gone and sets the flag itself. One byte of the title's code changes, the distance
//! to what it writes. The light itself stays as it is; only leftovers of other pictures no longer count as light.
//!
//! On by default; `SHIRAZ_LIGHT_CACHE_CLEAR=0` (or `off`) leaves the title's request. Nothing is written unless both places are the ones the table names.
//! From Mandy classic 567dce2e (GPL-3.0-or-later; docs/CREDITS.md).

use super::tables::LightCache;

/// # Safety
/// `base` is where the image the table is for is mapped, and no title code runs yet.
unsafe fn place(table: &LightCache, base: usize) -> Result<(), String> {
    let LightCache { asks, decides } = table;
    // SAFETY: the caller's; a few bytes of the image's code.
    if unsafe { decides.entry.read(base + decides.rva) }.is_none() {
        return Err("the title's code is not the one the table names".into());
    }
    // SAFETY: as above; the instruction is compared first and stays one of its length.
    unsafe { super::place::patch_part(base + asks.rva, &asks.old, asks.at, asks.to) }.map_err(|e| e.to_string())
}

/// Makes the change in the image at `base` if there is a table for its build and the switch has not turned it off. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_LIGHT_CACHE_CLEAR") {
        tracing::info!("light cache: not cleared after a change of the settings, as the title leaves it (SHIRAZ_LIGHT_CACHE_CLEAR=0)");
        return;
    }
    let Some(table) = super::tables::hooks(blake3_hex).and_then(|h| h.light_cache) else {
        return;
    };
    // SAFETY: the table is for this exact image (its hash), mapped at `base`; no title code runs yet.
    match unsafe { place(&table, base) } {
        Ok(()) => tracing::info!("hook: the light cache is cleared after a change of the graphics settings (SHIRAZ_LIGHT_CACHE_CLEAR)"),
        Err(e) => tracing::warn!("light cache: not cleared after a change of the settings: {e}"),
    }
}

#[cfg(test)]
mod tests {
    /// One byte of a seven-byte `mov` changes, the lowest of the distance.
    #[test]
    fn one_byte_of_the_request_changes() {
        use super::super::code::Expected;
        let t = super::super::tables::hooks(super::super::BUILD).and_then(|h| h.light_cache).expect("the build's entry");
        assert_eq!((t.asks.old.length(), t.asks.new.length(), t.asks.at, t.asks.to.len()), (7, 7, 2, 1));
    }
}
