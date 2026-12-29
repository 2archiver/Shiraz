//! What the fixes that came as Bedrock's guards share: the title's bytes compared at every place at once, and a count
//! that is worth a line. From Bedrock 0.9.1 (sanzaru-js, `guards/mod.rs`, GPL-3.0-or-later).

use std::sync::atomic::{AtomicU64, Ordering};

use super::place::DetourError;

/// Whether the title holds, at each offset, the bytes given.
///
/// # Safety
/// The title is mapped at `base`.
pub(super) unsafe fn compare(base: usize, sites: &[(usize, &[u8])]) -> Result<(), DetourError> {
    for &(at, bytes) in sites {
        // SAFETY: inside the mapped title, by contract.
        if unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } != bytes {
            return Err(DetourError::OtherCode(base + at));
        }
    }
    Ok(())
}

/// One more of `count`: how many there are, when that is worth a line in the log (1, 2, 4, 8 and so on).
pub(super) fn worth_a_line(count: &AtomicU64) -> Option<u64> {
    let n = count.fetch_add(1, Ordering::Relaxed) + 1;
    n.is_power_of_two().then_some(n)
}

/// Puts a fix in its place and says so, unless its switch is off or this is another build than the places are for.
pub(super) fn install(blake3_hex: &str, base: usize, switch: &str, what: &str, put: unsafe fn(usize) -> Result<(), DetourError>) {
    if blake3_hex != super::BUILD {
        return;
    }
    if !super::switch::on_by_default(switch) {
        tracing::info!("{what}: left as the title has it ({switch}=0)");
        return;
    }
    // SAFETY: the build the places are for, mapped at `base`; no title code runs yet.
    match unsafe { put(base) } {
        Ok(()) => tracing::info!("hook: {what} ({switch})"),
        Err(e) => tracing::warn!("{what}: not placed, the title's code stays as it is: {e}"),
    }
}

#[cfg(test)]
pub(super) mod testing;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_told_at_powers_of_two() {
        let count = AtomicU64::new(0);
        let told: Vec<_> = (0..20).filter_map(|_| worth_a_line(&count)).collect();
        assert_eq!(told, [1, 2, 4, 8, 16]);
    }

    #[test]
    fn another_build_is_left_alone() {
        // Nothing is mapped there: a read would fault.
        install("0000", 0x1000, "SHIRAZ_NO_SUCH_SWITCH", "a test", |_| unreachable!());
    }
}
