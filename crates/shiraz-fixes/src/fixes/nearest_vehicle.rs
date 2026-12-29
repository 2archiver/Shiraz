//! The search for the nearest vehicle, past one whose model is gone (`SHIRAZ_NEAREST_VEHICLE`).
//!
//! The game's scripts ask for the vehicle nearest a place. The filter that looks at each vehicle finds its model's record by the
//! model's number and reads on in it without looking whether there is one. A vehicle that is just being taken away has none: the
//! game ends there with `0xc0000005`, reading address 0x650. Fast driving through heavy traffic takes many away at once.
//!
//! Such a vehicle is now none of those searched for: the filter goes to its own "no". Every other vehicle is read as before.
//!
//! On by default: it only acts where the game would end. `SHIRAZ_NEAREST_VEHICLE=0` (or `off`) leaves the game's code.
//!
//! The place is Darner's find, from a player's log (`trainer/direct.rs`, for its trainer's own searches); that every search needs it is
//! DarlingLucia's (Praisser, `vehicle_search.rs`; all GPL-3.0-or-later). The code is Shiraz's.

use std::sync::atomic::AtomicU64;

use super::place::{self, DetourError};

/// `mov rax,[rax+650h]`: the record's part that is read next.
const READ: usize = 0x4BE_BB60;
const READ_IS: [u8; 7] = [0x48, 0x8B, 0x80, 0x50, 0x06, 0x00, 0x00];
/// `xor edi,edi; mov eax,edi; add rsp,28h; pop rbx; pop rbp; pop rdi; pop rsi; ret`: the filter's "no", in the same frame.
const NO: usize = 0x4BE_BBB1;

const RELIES_ON: [(usize, &[u8]); 3] = [
    (READ, &READ_IS),
    // movsxd rcx,[rax+10h]: what is read, read in turn.
    (READ + 7, &[0x48, 0x63, 0x48, 0x10]),
    (NO, &[0x31, 0xFF, 0x89, 0xF8, 0x48, 0x83, 0xC4, 0x28, 0x5B, 0x5D, 0x5F, 0x5E, 0xC3]),
];

static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

extern "system" fn left_out() {
    if let Some(count) = super::guard::worth_a_line(&LEFT_OUT) {
        tracing::warn!(count, "nearest vehicle: one whose model is gone is left out of the search");
    }
}

/// In place of [`READ`]: the same, unless the record or that part of it is not there. Then [`left_out`] is told and the return goes to
/// [`NO`], which reads no volatile register. (The stack is a multiple of 16 at [`READ`], as wherever the title calls something.)
fn stub(tell: usize) -> Vec<u8> {
    const GONE: u8 = 18;
    let mut code = vec![0x48, 0x85, 0xC0]; // test rax,rax
    code.extend([0x74, GONE - 5]); // je .gone
    code.extend(READ_IS);
    code.extend([0x48, 0x85, 0xC0]); // test rax,rax
    code.extend([0x74, GONE - 17]); // je .gone
    code.push(0xC3); // ret
    debug_assert_eq!(code.len(), GONE.into()); // .gone:
    code.extend([0x48, 0x83, 0xEC, 0x28]); // sub rsp,28h
    code.extend([0x48, 0xB8]); // mov rax,tell
    code.extend((tell as u64).to_le_bytes());
    code.extend([0xFF, 0xD0]); // call rax
    code.extend([0x48, 0x83, 0xC4, 0x28]); // add rsp,28h
    code.extend([0x48, 0x83, 0x04, 0x24, (NO - READ - 5) as u8]); // add qword [rsp],NO - behind the call
    code.push(0xC3); // ret
    code
}

/// Puts it in the image at `base` if that is the build it is for and the switch has not turned it off. Before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, "SHIRAZ_NEAREST_VEHICLE", "the nearest vehicle is never one whose model is gone", place);
}

/// # Safety
/// The image is mapped at `base` and no title thread runs yet; for the build the addresses are from.
unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: the caller's promise. One whole instruction, compared with what is around it; the stub does what it did.
    unsafe {
        super::guard::compare(base, &RELIES_ON)?;
        place::call_stub(base + READ, &READ_IS, &stub(left_out as *const () as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::super::guard::testing::Image;
    use super::*;
    use std::sync::atomic::Ordering::SeqCst;

    /// `push rsi; push rdi; push rbp; push rbx; sub rsp,28h; mov rax,rcx`, in front of [`READ`].
    const BEGINS: [u8; 11] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xC8];

    fn title() -> Image {
        let image = Image::new();
        for (at, bytes) in RELIES_ON {
            image.write(at, bytes);
        }
        image.write(READ - BEGINS.len(), &BEGINS);
        // mov eax,ecx; add rsp,28h; pop rbx; pop rbp; pop rdi; pop rsi; ret
        image.write(READ + 11, &[0x89, 0xC8, 0x48, 0x83, 0xC4, 0x28, 0x5B, 0x5D, 0x5F, 0x5E, 0xC3]);
        image
    }

    #[test]
    fn a_vehicle_without_a_model_is_not_the_nearest() {
        let image = title();
        // SAFETY: the code written above, for this signature: it reads the record given, and what that names.
        let filter: extern "system" fn(*const u64) -> i32 = unsafe { std::mem::transmute(image.base() + READ - BEGINS.len()) };
        let part = [0u32, 0, 0, 0, 77];
        let mut record = [0u64; 0x650 / 8 + 1];
        record[0x650 / 8] = part.as_ptr() as u64;
        assert_eq!(filter(record.as_ptr()), 77);
        // SAFETY: no other thread runs this code.
        unsafe { place(image.base()) }.unwrap();
        assert_eq!((filter(record.as_ptr()), LEFT_OUT.load(SeqCst)), (77, 0));
        assert_eq!((filter(std::ptr::null()), LEFT_OUT.load(SeqCst)), (0, 1));
        record[0x650 / 8] = 0;
        assert_eq!((filter(record.as_ptr()), LEFT_OUT.load(SeqCst)), (0, 2));
    }

    #[test]
    fn other_bytes_at_any_place_change_nothing() {
        for (other, _) in RELIES_ON {
            let image = title();
            image.write(other, &[0x90]);
            let all = || RELIES_ON.map(|(at, bytes)| image.read(at, bytes.len()));
            let before = all();
            // SAFETY: memory of this test, whose code does not run.
            assert!(matches!(unsafe { place(image.base()) }, Err(DetourError::OtherCode(there)) if there == image.base() + other));
            assert_eq!(all(), before);
        }
    }
}
