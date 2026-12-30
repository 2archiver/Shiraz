//! What the Native renderer puts right in the game's own code beside the fixes here, for the Default one too: the same files, not copies of them.
//!
//! - `uploads`: a job goes on with a list of work that is empty by now, past the end of its thread's stack;
//! - `requests`: a request that is emptied while the game works on it is left alone;
//! - `shared_shader`: a shader the game gives up while a frame still draws with it stays.
//!
//! `SHIRAZ_NATIVE_FIXES=0` leaves them out. The files are Darner's, that Default can have them so is from Mandy classic (648b9a4a5; both
//! GPL-3.0-or-later).

#[path = "../../../../native/crates/darner-pc/src/engine/requests.rs"]
mod requests;
#[path = "../../../../native/crates/darner-pc/src/engine/shared_shader.rs"]
mod shared_shader;
#[path = "../../../../native/crates/darner-pc/src/engine/uploads.rs"]
mod uploads;

use super::place::{self, DetourError};

/// What those files call to change a place: `old`, compared, becomes `new`. What something else, a mod perhaps, changed before stays as it is.
///
/// # Safety
/// The program of [`super::BUILD`] is mapped at `base` and none of its code runs yet; `new` may stand where `old` does.
unsafe fn mend(base: usize, rva: usize, old: &[u8], new: &[u8], what: &str) -> Result<(), String> {
    // SAFETY: by contract; the bytes are compared.
    match unsafe { place::patch(base + rva, old, new) } {
        Err(DetourError::OtherCode(_)) => {
            tracing::warn!("the Native renderer's fixes: {what}: the place at +{rva:#x} is not as this build has it (a mod?); it stays so");
            Ok(())
        }
        done => done.map_err(|e| format!("{what} at +{rva:#x}: {e}")),
    }
}

/// As [`mend`], and another's change is an error (the files' tests compare the two).
#[cfg(test)]
unsafe fn change(base: usize, rva: usize, old: &[u8], new: &[u8], what: &str) -> Result<(), String> {
    // SAFETY: as in `mend`.
    unsafe { place::patch(base + rva, old, new) }.map_err(|e| format!("{what} at +{rva:#x}: {e}"))
}

pub(super) fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != super::BUILD {
        return;
    }
    if !super::switch::on_by_default("SHIRAZ_NATIVE_FIXES") {
        tracing::info!("the Native renderer's fixes: left out (SHIRAZ_NATIVE_FIXES)");
        return;
    }
    type Fix = unsafe fn(usize) -> Result<(), String>;
    let all: [Fix; 3] = [uploads::install, requests::install, shared_shader::install];
    let mut placed = 0;
    for fix in all {
        // SAFETY: this exact program (its hash), mapped at `base`; none of its code runs yet.
        match unsafe { fix(base) } {
            Ok(()) => placed += 1,
            Err(why) => tracing::warn!("the Native renderer's fixes: {why}; the game's own code stays there"),
        }
    }
    tracing::info!("the Native renderer's fixes: {placed} of {} in place (SHIRAZ_NATIVE_FIXES)", all.len());
}
