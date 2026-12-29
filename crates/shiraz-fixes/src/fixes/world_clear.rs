//! The world is cleared after the people of a frame are placed in it, not meanwhile (`super::tables::WorldClear`, `SHIRAZ_WORLD_CLEAR`).
//!
//! The title makes the steps of a frame's simulation into a graph once, and each step names those it waits for. One places people in the world, one
//! clears the world where a teleport or a script asked for that, and two later ones wait for both. But neither of the two waits for the other, so they
//! run at once on two threads: the clearing gives back entries of a pool that the other is filling. `super::late_mark` keeps it from entries that are
//! half made; this keeps the two apart. The clearing gets one line more in the graph, by the title's own function, where the title, with the
//! clearing's step just made, asks for the step on top of its stack.
//!
//! On by default: both run in every frame as they did, in the order the later ones take them to have. `SHIRAZ_WORLD_CLEAR=0` (or `off`) leaves the
//! title's graph. Nothing is placed unless all the code the table names is there. From Mandy classic 55f211f5 (GPL-3.0-or-later; docs/CREDITS.md).

use super::tables::WorldClear;

/// Bytes between the frame of the function that makes the graph and the stub's: its return address, and room for a call.
const DEEPER: u32 = 8 + 0x28;

/// What stands for the call of `current`, "the step on top": `waits_for(the step at [frame + kept], 1)` for that step first.
fn stub(kept: u32, waits_for: usize, current: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0x83, 0xEC, 0x28]; // sub rsp, 28h
    code.extend([0x48, 0x8B, 0x8C, 0x24]); // mov rcx, [rsp + kept + DEEPER]
    code.extend((kept + DEEPER).to_le_bytes());
    code.extend([0xBA, 1, 0, 0, 0]); // mov edx, 1
    for of in [waits_for, current] {
        code.extend([0x48, 0xB8]); // mov rax, of
        code.extend((of as u64).to_le_bytes());
        code.extend([0xFF, 0xD0]); // call rax
    }
    code.extend([0x48, 0x83, 0xC4, 0x28, 0xC3]); // add rsp, 28h; ret (the answer is that of the last call)
    code
}

/// # Safety
/// `base` is where the image the table is for is mapped, and no title code runs yet.
unsafe fn place(table: &WorldClear, base: usize) -> Result<(), String> {
    for f in [&table.placing, &table.clearing, &table.waits_for, &table.current] {
        // SAFETY: the caller's; mapped code of this image.
        if unsafe { f.entry.read(base + f.rva) }.is_none() {
            return Err(format!("the title's code at +{:#x} is not the one the table names", f.rva));
        }
    }
    let stub = stub(table.kept, base + table.waits_for.rva, base + table.current.rva);
    // SAFETY: a direct call of this exact image, compared first; what stands for it does the same after a call of the title's that the same function makes
    // in the same way elsewhere; both leave the registers a call must leave.
    unsafe { super::place::call_stub(base + table.asks.rva, &table.asks.bytes(), &stub) }.map_err(|e| e.to_string())
}

/// Puts the line in the graph of the image at `base` if there is a table for its build and the switch has not turned it off. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !super::switch::on_by_default("SHIRAZ_WORLD_CLEAR") {
        tracing::info!("world clear: at any time, as the title has it (SHIRAZ_WORLD_CLEAR=0)");
        return;
    }
    let Some(table) = super::tables::hooks(blake3_hex).and_then(|h| h.world_clear) else {
        return;
    };
    // SAFETY: the table is for this exact image (its hash), mapped at `base`; no title code runs yet.
    match unsafe { place(&table, base) } {
        Ok(()) => tracing::info!("hook: the world is cleared after people are placed in it, not meanwhile (SHIRAZ_WORLD_CLEAR)"),
        Err(e) => tracing::warn!("world clear: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The step in the caller's frame is found over the stub's own frame, and the stub gives back what it took of the stack.
    #[test]
    fn the_stub_reads_the_step_the_caller_kept() {
        let code = stub(0x50, 0x1111_2222_3333_4444, 0x5555_6666_7777_8888);
        assert_eq!(code[..4], [0x48, 0x83, 0xEC, 0x28]);
        assert_eq!(code[8..12], (0x50u32 + 0x30).to_le_bytes());
        assert_eq!(code[19..27], 0x1111_2222_3333_4444u64.to_le_bytes());
        assert_eq!(code[31..39], 0x5555_6666_7777_8888u64.to_le_bytes());
        assert_eq!(code[code.len() - 5..], [0x48, 0x83, 0xC4, 0x28, 0xC3]);
    }

    /// The table's own numbers: the call that is replaced lies in the code that is compared, and asks for the function that is called for it.
    #[test]
    fn the_call_lies_in_the_making_of_the_step() {
        let t = super::super::tables::hooks(super::super::BUILD).and_then(|h| h.world_clear).expect("the build's entry");
        use super::super::code::Expected;
        assert_eq!(t.asks.target, t.current.rva);
        assert!((t.clearing.rva..t.clearing.rva + t.clearing.entry.length()).contains(&t.asks.rva));
    }
}
