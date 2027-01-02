//! Lists that are done go to the card before the render thread waits for the next job.
//!
//! The jobs of a frame are recorded beside each other and sent in their order. For each in turn the render thread waits until it is done and puts its lists
//! into a group; a group goes on when it has [`USUAL`] lists, or with the last of a frame's part. So where the next job is not done yet, lists that are
//! done wait with it, and the card may have nothing to do meanwhile.
//!
//! Here a group of [`EARLY`] lists or more goes on if the job behind it is not done. Only the engine's own question for the group's size is another: it
//! counts, sends and tells of the group itself, as ever, and the order of the lists is the same. Fewer go together only as often as somebody would wait.
//! Whether the next job is done is read once, as a hint: a thread that ends it just then changes the size of a group at most.
//!
//! `SHIRAZ_EARLY_LISTS=0`: the engine's own size.
//!
//! By OreoFR for Mandy (15d6202cb, GPL-3.0-or-later), who tried it on the engine's own code. Nobody has measured it in play.
const SWITCH: &str = "SHIRAZ_EARLY_LISTS";

/// What the engine asks for, and what is enough where somebody would wait.
const USUAL: u32 = 32;
const EARLY: u32 = 8;

/// `cmp eax, 20h; setae al`: whether there are enough, behind the count. Only `al` is read behind it. No branch goes in between.
const ENOUGH: usize = 0x2A_451D;
const ASKS: [u8; 6] = [0x83, 0xF8, 0x20, 0x0F, 0x93, 0xC0];
/// Where the render thread's call comes back to that puts a job's lists into the group. There `r14` is the word of the job's turn, and `r12` how many jobs are
/// left with this one.
const ITS_TURN: usize = 0x43C_3D6E;
/// The code all this is known from: the render thread's loop; where a job is marked as not done and as done (32 bytes into its record); the jump to what
/// puts lists into a group; the beginning of that, which says where it keeps the two registers; the count; what follows the question; and the sending.
const KNOWN: [(usize, usize); 7] = [(0x43C_3D41, 50), (0x55C_C04D, 4), (0x4DE_B5B6, 4), (0x517_06A0, 5), (0x2A_42D0, 16), (0x2A_4500, 44), (0x2A_4576, 21)];
const IS: &str =
    "d1d5bed226698826f10cd601847d4b0f3d050973f4cbe65460fa443224cd0322";

/// In place of the question, called with the count in `eax` and where the render thread's call comes back to in `r10`. What puts lists into a group has 0x88
/// bytes of the stack behind its own return address, with `r12` and `r14` of its caller in them, and this call has eight more. The record of the next job
/// is 0x30 bytes on, the word of the turn is 0x28 into it and the mark that it is done 0x20.
#[unsafe(naked)]
unsafe extern "system" fn enough() {
    core::arch::naked_asm!(
        "cmp eax, {usual}",
        "jae 2f",
        "cmp eax, {early}",
        "jb 2f",
        "cmp [rsp + 0x90], r10", // (a recording thread that sends its own lists has the engine's size)
        "jne 2f",
        "cmp dword ptr [rsp + 0x70], 1", // (the last job has none behind it)
        "jbe 2f",
        "mov rcx, [rsp + 0x80]",
        "cmp byte ptr [rcx + 0x28], 0",
        "sete al",
        "ret",
        "2:",
        "cmp eax, {usual}",
        "setae al",
        "ret",
        usual = const USUAL,
        early = const EARLY,
    )
}

fn stub(base: usize) -> Vec<u8> {
    // mov r10, where the render thread's call comes back to; jmp [rip], and to where
    let mut code = vec![0x49, 0xBA];
    code.extend((base + ITS_TURN).to_le_bytes());
    code.extend([0xFF, 0x25, 0, 0, 0, 0]);
    code.extend((enough as *const () as usize).to_le_bytes());
    code
}

/// # Safety
/// The program is mapped at `base` and nothing of it runs yet.
unsafe fn place(base: usize) -> Result<(), String> {
    let mut all = blake3::Hasher::new();
    for (at, len) in KNOWN {
        // SAFETY: by contract: code of the program's.
        all.update(unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) });
    }
    let is = all.finalize().to_hex();
    if is.as_str() != IS {
        return Err(format!("other code ({is})"));
    }
    // SAFETY: by contract; the code was just compared.
    unsafe { darner_loader::call_stub(base + ENOUGH, &ASKS, &stub(base)) }.map_err(|e| e.to_string())
}

/// # Safety
/// As [`super::install`], before anything of the engine's sending is changed.
pub(super) unsafe fn install(base: usize) {
    if !shiraz_fixes::careful::new(SWITCH) {
        return tracing::info!("lists: a group goes on with {USUAL} of them ({SWITCH})");
    }
    // SAFETY: by contract.
    match unsafe { place(base) } {
        Ok(()) => tracing::info!("lists: a group of {EARLY} or more goes on where the next job is not done ({SWITCH})"),
        Err(why) => tracing::warn!("lists: a group goes on with {USUAL} of them: {why}"),
    }
}
