//! Where the fixes stand in the game's code: this one build's places (game 1.0.2.1), each with the length and the hash of the code that is
//! there. None of the game's bytes are here ([`Code`]). From Mandy's `shiraz-game` (`hooks.rs`, `mips.rs`, GPL-3.0-or-later).

use super::code::{Code, Expected};

/// A direct call (`call rel32`) in title code: where it is and what it calls.
#[derive(Debug, Clone, Copy)]
pub struct CallSite {
    pub rva: usize,
    pub target: usize,
}

impl CallSite {
    /// Its five bytes: a call that names its target from where it stands.
    pub const fn bytes(&self) -> [u8; 5] {
        call_bytes(self.rva, self.target)
    }

    /// The five bytes of a jump there in place of the call.
    pub const fn jump_bytes(&self) -> [u8; 5] {
        let [_, a, b, c, d] = self.bytes();
        [0xE9, a, b, c, d]
    }

    /// Whether that call is at its place in the image mapped at `base`.
    ///
    /// # Safety
    /// The image is mapped at `base` and the call lies inside it.
    pub unsafe fn stands(&self, base: usize) -> bool {
        // SAFETY: this function's contract.
        unsafe { self.bytes().read(base + self.rva) }.is_some()
    }
}

/// A direct call at `site` of `target`.
const fn call_bytes(site: usize, target: usize) -> [u8; 5] {
    let [a, b, c, d] = ((target as i64 - (site as i64 + 5)) as i32).to_le_bytes();
    [0xE8, a, b, c, d]
}

/// A title function to detour.
#[derive(Debug, Clone, Copy)]
pub struct Function {
    /// Its offset in the image.
    pub rva: usize,
    /// Its first whole instructions, five bytes or more: what the detour's
    /// jump displaces. None is a relative branch or a branch's target.
    pub entry: Code,
    /// Offsets in `entry` of the 32-bit displacements of RIP-relative
    /// operands.
    pub rip_relative: &'static [usize],
}

impl Function {
    /// Whether the code at its place in the image mapped at `base` is the one expected.
    ///
    /// # Safety
    /// The image is mapped at `base` and the function lies inside it.
    pub unsafe fn stands(&self, base: usize) -> bool {
        // SAFETY: this function's contract.
        unsafe { self.entry.read(base + self.rva) }.is_some()
    }
}

/// An instruction or a few in title code rewritten in place: the code there
/// (`old`), the bytes written over it (`to`, from its byte `at` on) and what
/// it then is (`new`, the same length).
#[derive(Debug, Clone, Copy)]
pub struct Load {
    pub rva: usize,
    pub old: Code,
    pub at: usize,
    pub to: &'static [u8],
    pub new: Code,
}

/// The frame task graph's pool of parallel-for batch contexts (`jobpool.rs`):
/// scaled at boot so that heavy frames do not run out of them and stop at the `int3` at title+0x8F67E7.
#[derive(Debug, Clone, Copy)]
pub struct JobPool {
    pub size_lookup: CallSite,
    pub lookup: usize,
    pub hash: u32,
    pub default: u32,
    pub pool: usize,
    pub element_size_at: usize,
    pub count_at: usize,
    pub in_use_at: usize,
    pub element_size: u32,
}

/// The title's take from one of its element pools (`pool_take.rs`).
///
/// `take(kind, source, key, flag, extra) -> element or 0` pops the pool's lock-free free list
/// and makes an element in the slot. When the list is empty (head `empty`) or the pool's storage
/// was never made, it runs an `int3` instead of returning its null, which every caller tests.
///
/// Signature, from the function's code and its four call sites (Microsoft x64): `ecx` kind,
/// `rdx` source, `r8` pointer to the key (a pointer-sized key, read at once), `r9` a flag of
/// which only `r9b` is read (a site sets only `r9b`, so the upper bits are not defined), and one
/// 32-bit argument at `[rsp+0x28]` on entry (every site stores a dword at `[rsp+0x20]` before
/// the call). The code reads no stack past it (`[rsp+0x80]` after its prologue is that
/// argument) and no sixth argument. It returns the element or 0 in `rax`.
#[derive(Debug, Clone, Copy)]
pub struct PoolTake {
    pub take: Function,
    /// The window holding the null return (`xor edi, edi; jmp` to the epilogue), the `int3` both
    /// checks branch to, and the `xor edi, edi` after it. `new` makes the `int3` a short jump
    /// back to the null return.
    pub trap: Load,
    /// The title's global that points at the pool, and in the pool its storage pointer, elements
    /// in use and free-list head.
    pub pool: usize,
    pub storage_at: usize,
    pub in_use_at: usize,
    pub head_at: usize,
    /// The head's low 32 bits when no element is free.
    pub empty: u32,
}

/// Two loops of the title over the children of an entity made of others
/// (title+0xDAB060 and after; `child_guard.rs`). Both read a
/// child's table of virtual functions and call through it at once, and a
/// child destroyed while the array still names it has a null one.
#[derive(Debug, Clone, Copy)]
pub struct ChildGuard {
    /// The first loop hands the parent's state on: `mov rax, [r15]` (the
    /// child) and `call [rax + slot]`. (Not a function: the two instructions
    /// a stub replaces. No branch enters at the second.)
    pub hand_on: Function,
    pub slot: u8,
    /// Where that loop tests whether a child is left, past the copy of the
    /// state into the child.
    pub hand_on_next: usize,
    /// The second loop asks each child (rdi) what it is, three times: the
    /// one instruction its first question starts with (`mov edx`, a hash).
    pub ask: Function,
    /// Where that loop goes on to the next child.
    pub ask_next: usize,
}

/// One of the title's two unsubscribes (`late_unsubscribe.rs`): `(registry, entry)`, no result. A
/// registry of subscribers has two lists, each with a lock word and two arrays of records that name an entry by its
/// key; each list has an unsubscribe of its own, which takes the entry out of the list and its key out of the arrays.
#[derive(Debug, Clone, Copy)]
pub struct Unsubscribe {
    /// The function; the entry is what a replacement writes over.
    pub function: Function,
    /// The whole of it.
    pub whole: Code,
    /// Offsets in the registry: the list's lock word (1 while taken) and its first entry.
    pub lock_at: usize,
    pub first_at: usize,
    /// The first array's count and its records (48 bytes each, the key at `KEY_AT`): one of the entry's is taken out,
    /// the last put in its place.
    pub records_count_at: usize,
    pub records_at: usize,
    /// The second array's: one of the entry's stays, its key made -1.
    pub marked_count_at: usize,
    pub marked_at: usize,
    pub marked_size: usize,
    pub marked_key_at: usize,
}

impl Unsubscribe {
    pub const RECORD: usize = 0x30;
    pub const KEY_AT: usize = 0x24;
}

/// One of the title's two small pools of slots (`slot_pools.rs`): a 64-bit word with a bit for each free
/// slot, and the slots.
#[derive(Debug, Clone, Copy)]
pub struct SlotPool {
    /// Takes the lowest free slot: no arguments, its address. The entry is what a replacement writes over.
    pub take: Function,
    /// The whole of it.
    pub whole: Code,
    /// Gives a slot back: its address. As above.
    pub give: Function,
    pub give_whole: Code,
    /// Offsets in the image: the word, and the first slot.
    pub free: usize,
    pub slots: usize,
    pub stride: usize,
    pub count: u32,
}

/// The title's pool of jobs it hands to its workers, where it is found empty and where a job goes back (`apps/shiraz`
/// `spare_jobs.rs`).
#[derive(Debug, Clone, Copy)]
pub struct SpareJobs {
    /// From the look at the pool's head to the end of the wait for a job. (Not a function: only compared.)
    pub taking: Function,
    /// The wait's first instruction, `mov [rsp + 0x28], r14`: the pool in `r12`, the request in `rsi`.
    pub empty: Function,
    /// Where the title goes on with its job in `rbx`.
    pub taken: usize,
    /// What gives a job (`rsi`) back to the pool. (Not a function: only compared.)
    pub giving: Function,
    /// Its first instruction, the load of the pool into `rcx`.
    pub give: Function,
    /// Where the title goes on once it is back.
    pub given: usize,
    /// The offset in the image of the pool's address.
    pub pool: usize,
}

impl SpareJobs {
    /// In a request's flags (at 8): the caller wants the job's number in the pool as well.
    pub const NUMBERED: u8 = 0x10;
    /// The bytes of a job, and where the pool has them.
    pub const JOB: usize = 0x130;
    pub const STRIDE: usize = 8;
}

/// A search in the title's table of what a frame draws that has no end where there is nothing to find (`apps/shiraz`
/// `list_search.rs`). Every other search of the table ends at a group with a place never used.
#[derive(Debug, Clone, Copy)]
pub struct ListSearch {
    /// The function, whole.
    pub whole: Function,
    /// The jump with which it goes on to the next group (`eax`, counted up right before), and the look it goes back to.
    pub next: usize,
    pub look: usize,
    /// Its own way out, with nothing done.
    pub leave: usize,
}

impl ListSearch {
    /// The jump's five bytes.
    pub const fn jump(&self) -> [u8; 5] {
        CallSite { rva: self.next, target: self.look }.jump_bytes()
    }
}

/// How the title makes an entry of the pool a clearing of the world walks (`late_mark.rs`): it marks the
/// place as taken before the entry is made.
#[derive(Debug, Clone, Copy)]
pub struct LateMark {
    /// The function, whole.
    pub whole: Function,
    /// The mark: two loads from the pool and the `or` into the place's word. (Not a function: what a patch takes out.)
    pub mark: Function,
    /// The last step: `(at, number)`, a store.
    pub last: CallSite,
    /// The offset in the image of the pool's address.
    pub pool: usize,
}

/// Two steps of the title's graph of a frame's simulation that do not wait for each other: one places people in the world, one clears it
/// (`world_clear.rs`). (Only `asks` is changed; the rest is compared.)
#[derive(Debug, Clone, Copy)]
pub struct WorldClear {
    /// Where the function that makes the graph puts the placing's step in its frame, and the call behind it.
    pub placing: Function,
    /// How far up its frame that is.
    pub kept: u32,
    /// The making of the clearing's step, up to the load behind [`Self::asks`].
    pub clearing: Function,
    /// The call that asks for the step just made: of `current`.
    pub asks: CallSite,
    /// `(step, 1)`: the step on top of the stack waits for this one too.
    pub waits_for: Function,
    /// `() -> step`: the one on top of the stack.
    pub current: Function,
}

/// The title's request to clear its light cache (`light_cache.rs`).
#[derive(Debug, Clone, Copy)]
pub struct LightCache {
    /// `mov byte [flag], 1`, the request: it writes the byte behind the flag instead, which says that the last frame had a loading screen.
    pub asks: Load,
    /// `cmp [that byte], bl`, by which each frame's preparation decides whether the cache is cleared. It is only compared.
    pub decides: Function,
}

/// The pool of what the title's streaming knows of each texture, made once, of a fixed count (`apps/shiraz`
/// `texture_room.rs`). The title stops itself where a take finds it empty (`+0x3E425DA`).
#[derive(Debug, Clone, Copy)]
pub struct TexturePool {
    /// The one call of what makes it: `(pool, count, bytes of a record)`.
    pub made: CallSite,
    /// The records the title asks for, and the most there can be: an index is 16 bits, the highest few are marks, and the
    /// table made after it from the same count is `table_more` longer.
    pub stock: u32,
    pub most: u32,
    pub table_more: u32,
    /// Where that table's length is worked out: `table_more`, then the pool's own count added to it.
    pub table_made: usize,
}

/// A global of the title that holds a pointer, and an instruction that loads it: a `mov` of seven bytes, the distance to the
/// global from its fourth on. It is compared before the global is read.
#[derive(Debug, Clone, Copy)]
pub struct Loaded {
    pub at: usize,
    pub by: usize,
}

impl Loaded {
    /// Where the distance is in the image, and what it is.
    pub const fn distance(&self) -> (usize, [u8; 4]) {
        (self.by + 3, (self.at.wrapping_sub(self.by + 7) as u32).to_le_bytes())
    }
}

/// A callback of the title's frame reset that makes a pass's states again from the pass's render target and its effect, and
/// reads through both without a look (`reset_pass.rs`).
#[derive(Debug, Clone, Copy)]
pub struct ResetPass {
    /// Takes nothing; nobody uses what it returns.
    pub pass: Function,
    /// The pointers to the target and to the effect.
    pub target: Loaded,
    pub effect: Loaded,
}

/// Two questions of the title as what was fixed to an object that broke goes over to its other half (`apps/shiraz`
/// `broken_halves.rs`).
#[derive(Debug, Clone, Copy)]
pub struct BrokenHalves {
    /// `(skeleton, number, out) -> record` of the first half: the bone a thing is fixed to. The one call of it.
    pub bone: CallSite,
    /// The function, whole.
    pub bone_code: Function,
    /// `(skeleton, out, name)` of the other half: the bone of that name.
    pub named: CallSite,
    pub named_code: Function,
    /// `(part, object, number, kind) -> made`: what moves one part of an object, by the bone of the same number. The one
    /// call of it; its caller takes "not made" for an answer.
    pub part: CallSite,
    pub part_code: Function,
    /// `(the object's, its own) -> skeleton`, as `part` asks for it.
    pub skeleton: Function,
    /// Other calls of `bone` with a number nobody compared with how many there are, whose callers have no word for "none".
    pub unsure: &'static [usize],
    /// Those whose callers have one: a bone without a name, or with nothing below it.
    pub unsure_or_none: &'static [usize],
    /// `(skeleton, number)`, no result: something is noted for a bone of the other half, by the number its name has in the
    /// first one.
    pub noted: CallSite,
    /// `(skeleton, 1, (table, its length), who has the list, 0)`: the places of all bones go into a table on the stack, one for
    /// each. The caller then reads it by the numbers in the list, which nobody compared with the length.
    pub places: CallSite,
}

/// A hit nobody survives, and the part of an object it needs without a look at whether it is there (`apps/shiraz`
/// `missing_part.rs`).
#[derive(Debug, Clone, Copy)]
pub struct MissingPart {
    /// `(object, flag, hit)`, no result.
    pub hit: Function,
    /// `(what was kept for it)`, no result: work put off, which looks for the part itself and then calls `hit`.
    pub put_off: Function,
    /// `(number) -> part`, or null; whole.
    pub part: Function,
    /// Asks for a part to be made: `(maker, object, kind, part, 1, 1, 1, 1, 5)`, no result.
    pub ask: Function,
    /// The pointer to the maker, as `hit` loads it.
    pub maker: Loaded,
}

/// The collection of the scripts' objects as a session ends (`script_end.rs`), between the scripts' end
/// and that of the pools the objects are in.
#[derive(Debug, Clone, Copy)]
pub struct ScriptEnd {
    /// The calls around it, one after the other.
    pub around: Function,
    /// The one call of it there.
    pub once: CallSite,
    /// The collection, whole: no arguments, `al` whether any object had something to do at its end.
    pub collect: Function,
}

/// The further points a vehicle's distances to the cameras are worked out from: a list on the heap that one function
/// adds to every frame, and that another copies now and then into 256 floats on its stack (`apps/shiraz`
/// `detail_points.rs`).
#[derive(Debug, Clone, Copy)]
pub struct DetailPoints {
    /// The function that copies them and empties the list, whole. (Only compared.)
    pub reader: Function,
    /// What adds a point: from the load of `rdx` ahead of [`Self::room`] to the jump behind it. (Not a function.)
    pub around: Function,
    /// In there, `mov eax, [rbp + COUNT]` and `cmp eax, [rbp + ROOM]`: the list's owner in `rbp`.
    pub room: Function,
}

impl DetailPoints {
    /// In the owner: how many the list has room for, how many it has, and where they are.
    pub const ROOM: usize = 0x4C8;
    pub const COUNT: usize = 0x4CC;
    pub const POINTS: usize = 0x4D0;
}

/// The title's sets of state records, whose sizes are 16-bit
/// (`record_sets.rs`).
#[derive(Debug, Clone, Copy)]
pub struct RecordSets {
    /// Adds a record of kind 0x1A (0x30 bytes) to the set in `rcx`: the only
    /// function that makes that kind, which a new record never replaces.
    pub push: Function,
    /// The same function's code up to the call that takes the record's room
    /// (its kind and size are in it); compared, not changed, like the rest.
    pub push_code: Function,
    /// Drops the record in `rcx`: gives back what it holds and makes its
    /// kind 0.
    pub drop_record: Function,
    /// Takes the dropped records out of the set in `rcx`.
    pub close_gaps: Function,
    /// Where a set's new capacity, worked out in 32 bits, is stored in 16.
    pub capacity_store: Function,
}

impl RecordSets {
    /// The code relied on, beside the entry that is hooked.
    pub fn code(&self) -> [Function; 4] {
        [self.push_code, self.drop_record, self.close_gaps, self.capacity_store]
    }
}

/// The title's pool of 48-byte draw records (the records
/// `gpupool_record48_rebuild_q` writes, `HeapEvents::record_pool`), made
/// once at start for 20,000 records, and its allocator's exit with none left
/// (`draw_records.rs`, `SHIRAZ_DRAW_RECORDS`). With every
/// record taken the allocator returns null and its caller writes the record
/// there: an access violation writing at title+0x4F3FC13 in dense scenes.
#[derive(Debug, Clone, Copy)]
pub struct DrawRecordRoom {
    /// The call of the function that lays the frame heaps out
    /// (title+0xCC8170); the pool is made later, from the extent it wrote.
    pub laid_out: CallSite,
    /// Offsets in the image: the records' address (u64) and their size in
    /// bytes (u32), as the layout writes them.
    pub records: usize,
    pub bytes: usize,
    /// The address and size (u64 each) of the region the layout reserves
    /// and commits whole; the records are the last thing in it, and the rest
    /// of it is unused.
    pub region: usize,
    pub region_size: usize,
    /// A record's size, and the most records the title's code holds: the
    /// list of records given back in a frame (image+0x8F71F50) has 40,000
    /// places and no bound check.
    pub record: usize,
    pub most: usize,
    /// In the allocator (title+0x4F3FAD0), after its lock is released:
    /// `mov [rsi],eax` (the index, to the caller) and `mov rax,rdi` (the
    /// address). With no record left rdi is null there.
    pub taken: Function,
    /// Offset in the image of the index (u32) of the record that stands for
    /// none: made first, what a set starts with, never given back.
    pub none: usize,
}

/// The record pool (R3) as `gpupool_record48_rebuild_q` writes it.
#[derive(Debug, Clone, Copy)]
pub struct RecordPool {
    /// In the set: the word that is negative when a record is to be
    /// written (i64).
    pub rebuild_at: usize,
    /// The bits of the return value that are the record's index.
    pub index_mask: u64,
    /// Offset in the image of the pool's descriptor Q (a pointer); in Q the
    /// records' base (a pointer) and their stride (u32); a record's size.
    pub pool: usize,
    pub records_at: usize,
    pub stride_at: usize,
    pub record: usize,
}

/// The title's heap of its materials' constants (`constant_room.rs`): the blocks each material of what is
/// loaded keeps its numbers and its list of textures in, for the card to read, cut by the 16 bytes from one stretch of the
/// graphics regions. A block changed while the card may read it is cut anew, the old one put on a list and given back
/// some frames later.
///
/// The allocator (`allocator`) looks through a bitmap, a set bit for each free unit, twice around. It has no way to say
/// that it found nothing: the block then handed out is the 16 bytes before the heap, or it reads on far past the bitmap.
#[derive(Debug, Clone, Copy)]
pub struct ConstantRoom {
    /// `(out, bytes)`: cuts a block. Compared whole: the places below are in it.
    pub allocator: (usize, Code),
    /// `(block, bytes, 16)`: gives one back, its bits set again with nothing checked.
    pub free: (usize, Code),
    /// Offsets in the image: the heap's address and its bytes (u64 each), its bitmap (a pointer), the bitmap's words of 32
    /// units and the units (u32 each), and the byte set once the heap is made.
    pub heap: usize,
    pub bytes: usize,
    pub bitmap: usize,
    pub words: usize,
    pub units: usize,
    pub made: usize,
    /// How many blocks each of the lists of those to give back later holds (u32).
    pub waiting: [usize; 3],
    pub growth: ConstantGrowth,
}

impl ConstantRoom {
    /// The bytes of a unit.
    pub const UNIT: usize = 16;
}

/// Where that heap is made, and where its allocator finds no room.
///
/// The heap is laid out with the title's frame heaps ([`DrawRecordRoom`]), the last thing but the draw records in a region
/// the title reserves and commits whole and does not fill: what it asks for is kept in a global before the heap is made,
/// and the records are laid behind it by that same global, read again after.
#[derive(Debug, Clone, Copy)]
pub struct ConstantGrowth {
    /// The call `(heap, bytes)` that makes the heap, and the code around it: what it asks for stored, the call, the global
    /// read again.
    pub make: CallSite,
    pub around: (usize, Code),
    /// What makes it, compared whole: the function called and the one it calls, which sets the globals.
    pub maker: [(usize, Code); 2],
    /// The heap's bytes as the layout keeps them (u64).
    pub laid_bytes: usize,
    /// In the allocator, where it finds no run after its second time around: two moves, entered at the first alone.
    /// `rcx` is where the block goes and `rdx` the units asked for. (Where it finds every word of the bitmap empty it
    /// goes on elsewhere, but with units past those it counts always free it finds none empty.)
    pub no_run: (usize, Code),
    /// Its end, which hands out the block in `rax`.
    pub given: usize,
}

/// The two of the build in [`hooks`] (a constant: a replacement has no other way to know which list it stands for).
pub const UNSUBSCRIBES: [Unsubscribe; 2] = [
    Unsubscribe {
        // push rax; mov r8d, 1.
        function: Function { rva: 0x507_F850, entry: Code::new(7, 0x11e2_044a_70a9_8827), rip_relative: &[] },
        whole: Code::new(0x131, 0x83fc_01b3_d105_a9a5),
        lock_at: 0x4C,
        first_at: 0x40,
        records_count_at: 0x24,
        records_at: 0x28,
        marked_count_at: 0x34,
        marked_at: 0x38,
        marked_size: 0x28,
        marked_key_at: 0x24,
    },
    Unsubscribe {
        function: Function { rva: 0x540_25C0, entry: Code::new(7, 0x11e2_044a_70a9_8827), rip_relative: &[] },
        whole: Code::new(0x135, 0xc582_2182_1305_bc73),
        lock_at: 0x7C,
        first_at: 0x70,
        records_count_at: 0x54,
        records_at: 0x58,
        marked_count_at: 0x64,
        marked_at: 0x68,
        marked_size: 0x50,
        marked_key_at: 0x48,
    },
];

/// The two of the build in [`hooks`] (a constant: a replacement has no other way to know which pool it stands for): the
/// events the batches of jobs are waited for with, and locks. The title's set-up frees 40 and 16 of them.
pub const SLOT_POOLS: [SlotPool; 2] = [
    SlotPool {
        // mov rax, [rip + ...].
        take: Function { rva: 0x55D_43A0, entry: Code::new(7, 0x07c2_6fc7_512e_9dea), rip_relative: &[3] },
        whole: Code::new(48, 0xef36_c9a9_4fd7_0874),
        // lea rax, [rip + ...].
        give: Function { rva: 0x503_0CD0, entry: Code::new(7, 0x2cda_9ea7_3ca8_76bd), rip_relative: &[3] },
        give_whole: Code::new(31, 0x1d0f_8259_0675_a75f),
        free: 0x9FE_5F00,
        slots: 0x9FE_5BC0,
        stride: 8,
        count: 40,
    },
    SlotPool {
        take: Function { rva: 0xAD_5DB0, entry: Code::new(7, 0xd0c4_8284_7f5b_b83f), rip_relative: &[3] },
        whole: Code::new(55, 0xccfd_5ed6_4f72_9824),
        give: Function { rva: 0x44_8320, entry: Code::new(7, 0xc71b_ca11_bfc1_6d76), rip_relative: &[3] },
        give_whole: Code::new(37, 0x72f6_2cac_8b61_b570),
        free: 0x9FE_5F08,
        slots: 0x9FE_5D00,
        stride: 0x20,
        count: 16,
    },
];

/// [`SpareJobs`] of build 1.0.2.1.
pub const SPARE_JOBS: SpareJobs = SpareJobs {
    taking: Function { rva: 0x5_4907, entry: Code::new(318, 0x5c43_1f12_c146_c554), rip_relative: &[] },
    empty: Function { rva: 0x5_4982, entry: Code::new(5, 0x47bc_5304_92b6_955a), rip_relative: &[] },
    taken: 0x5_4A45,
    giving: Function { rva: 0x256_FD63, entry: Code::new(146, 0xc6fa_acce_a9ba_8bfa), rip_relative: &[] },
    give: Function { rva: 0x256_FD63, entry: Code::new(7, 0xa836_f32e_8666_918a), rip_relative: &[3] },
    given: 0x256_FDF5,
    pool: 0x764_A8F0,
};

/// All of them, for one build.
#[derive(Debug, Clone, Copy)]
pub struct Hooks {
    pub job_pool: Option<JobPool>,
    pub pool_take: Option<PoolTake>,
    pub child_guard: Option<ChildGuard>,
    pub unsubscribes: Option<[Unsubscribe; 2]>,
    pub slot_pools: Option<[SlotPool; 2]>,
    pub spare_jobs: Option<SpareJobs>,
    pub list_search: Option<ListSearch>,
    pub late_mark: Option<LateMark>,
    /// The streaming thread's own call of the pass over the textures' levels, once in each pass of its loop: `()` (`late_pass.rs`).
    pub stream_pass: Option<CallSite>,
    pub world_clear: Option<WorldClear>,
    pub light_cache: Option<LightCache>,
    pub texture_pool: Option<TexturePool>,
    pub reset_pass: Option<ResetPass>,
    pub broken_halves: Option<BrokenHalves>,
    pub missing_part: Option<MissingPart>,
    pub script_end: Option<ScriptEnd>,
    pub detail_points: Option<DetailPoints>,
    pub record_sets: Option<RecordSets>,
    pub draw_record_room: Option<DrawRecordRoom>,
    pub constant_room: Option<ConstantRoom>,
}

const HOOKS: Hooks = Hooks {
    job_pool: Some(JobPool {
        // `call sub_1450CEF40` at title+0x5ADA160 in `sub_145ADA140`.
        size_lookup: CallSite { rva: 0x5AD_A160, target: 0x50C_EF40 },
        lookup: 0x50C_EF40,
        hash: 0x2B86_8553,
        default: 1,
        pool: 0x99A_AD38,
        element_size_at: 0x8,
        count_at: 0xC,
        in_use_at: 0x10,
        element_size: 0x9660,
    }),
    pool_take: Some(PoolTake {
        take: Function {
            rva: 0xC3_2580,
            entry: Code::new(8, 0x98a9_81f6_60ac_e64d),
            rip_relative: &[],
        },
        // xor edi, edi; jmp +0xA6 (the null return at +0x3B); int3; xor edi, edi.
        // The `int3` at +0x42 and the first byte of the `xor` after it become `jmp -9`, to
        // `xor edi, edi` at +0x3B; the window's last byte is left as it is. The two branches to
        // the `int3` are the `je` at +0x65 and +0x9F (title+0xC325E3, +0xC3261F). A scan of every
        // executable section for a short or near jmp, jcc or call to +0x42, +0x43 or +0x44 finds
        // only those two: 0 branches to +0x43 or +0x44.
        trap: Load {
            rva: 0xC3_263B,
            old: Code::new(10, 0xad62_df7e_addf_8156),
            at: 7,
            to: &[0xEB, 0xF7],
            new: Code::new(10, 0xdb99_7a7f_58c6_8b7d),
        },
        pool: 0xA9E_C960,
        storage_at: 0x0,
        in_use_at: 0x10,
        head_at: 0x20,
        empty: 0x1_FFFE,
    }),
    child_guard: Some(ChildGuard {
        hand_on: Function { rva: 0xDA_B0EE, entry: Code::new(6, 0xb2a4_7997_c4eb_a353), rip_relative: &[] },
        slot: 0x28,
        hand_on_next: 0xDA_B11F,
        ask: Function { rva: 0xDA_B157, entry: Code::new(5, 0x2f95_67cb_c4a6_d4a9), rip_relative: &[] },
        ask_next: 0xDA_B196,
    }),
    unsubscribes: Some(UNSUBSCRIBES),
    slot_pools: Some(SLOT_POOLS),
    spare_jobs: Some(SPARE_JOBS),
    list_search: Some(ListSearch {
        whole: Function { rva: 0x50E_B750, entry: Code::new(881, 0x857e_ebfd_91af_0300), rip_relative: &[] },
        next: 0x50E_B9D3,
        look: 0x50E_B80F,
        leave: 0x50E_B910,
    }),
    late_mark: Some(LateMark {
        whole: Function { rva: 0xE5_0F40, entry: Code::new(272, 0x55f6_aaf3_37e2_fb0c), rip_relative: &[] },
        mark: Function { rva: 0xE5_0F92, entry: Code::new(11, 0xecac_06d4_b997_eadf), rip_relative: &[] },
        last: CallSite { rva: 0xE5_1040, target: 0x4EA_3F00 },
        pool: 0xA04_EC10,
    }),
    stream_pass: Some(CallSite { rva: 0x259_324F, target: 0x1B_2B00 }),
    world_clear: Some(WorldClear {
        placing: Function { rva: 0x2E1_DB5F, entry: Code::new(10, 0x20c4_c967_7540_d595), rip_relative: &[] },
        kept: 0x50,
        clearing: Function { rva: 0x2E1_DCFB, entry: Code::new(69, 0x6369_89af_8d60_ba6a), rip_relative: &[] },
        asks: CallSite { rva: 0x2E1_DD38, target: 0x12E_C1F0 },
        waits_for: Function { rva: 0x190_2FD0, entry: Code::new(16, 0xe5bc_0d28_c2ff_5132), rip_relative: &[] },
        current: Function { rva: 0x12E_C1F0, entry: Code::new(16, 0x689c_b5fb_2b8c_34b9), rip_relative: &[] },
    }),
    light_cache: Some(LightCache {
        asks: Load { rva: 0x570_97D1, old: Code::new(7, 0x2c37_9464_c069_6781), at: 2, to: &[0x01], new: Code::new(7, 0x7bb7_3532_1d9d_e0ea) },
        decides: Function { rva: 0x22_CCDE, entry: Code::new(6, 0x889c_87ab_40a7_9a60), rip_relative: &[] },
    }),
    texture_pool: Some(TexturePool {
        made: CallSite { rva: 0x5DC_1061, target: 0x5B5_5A90 },
        stock: 40_000,
        most: 60_000,
        table_more: 4_096,
        table_made: 0x1D4_B850,
    }),
    reset_pass: Some(ResetPass {
        // push r14, rsi, rdi, rbp.
        pass: Function { rva: 0x577_D3C0, entry: Code::new(5, 0x46f5_a0ae_9142_b9a8), rip_relative: &[] },
        target: Loaded { at: 0x7B9_7610, by: 0x577_D590 },
        effect: Loaded { at: 0x861_5FE8, by: 0x577_D44D },
    }),
    broken_halves: Some(BrokenHalves {
        bone: CallSite { rva: 0x131_A8FA, target: 0x4DA_1090 },
        bone_code: Function { rva: 0x4DA_1090, entry: Code::new(81, 0xee8f_c7b7_89ac_dbc1), rip_relative: &[] },
        named: CallSite { rva: 0x131_A940, target: 0x6_E840 },
        named_code: Function { rva: 0x6_E840, entry: Code::new(52, 0xb33b_ace0_9aa2_bb8f), rip_relative: &[] },
        part: CallSite { rva: 0x269_1D0D, target: 0x269_1D80 },
        part_code: Function { rva: 0x269_1D80, entry: Code::new(189, 0x41d5_0c05_82bf_0f84), rip_relative: &[] },
        skeleton: Function { rva: 0x4E2_5940, entry: Code::new(70, 0xc652_f846_fd31_598a), rip_relative: &[] },
        unsure: &[
            0x6_E9B0, 0x6_EB00, 0x10_A8B3, 0x17_1691, 0x19_3BB7, 0x19_FF44, 0x1A_0030, 0x1A_03BA, 0x1A_04A5,
            0x37_2679, 0x9D_6E10, 0xA8_AF92, 0xC3_2CC9, 0xC3_3833, 0xC3_3954, 0xE4_3205, 0xFB_0351, 0x143_A528,
            0x152_737A, 0x167_9098, 0x16D_0AD1, 0x17A_6B5E, 0x17A_6B6F, 0x19D_03E0, 0x1C3_1866, 0x1C3_1942,
            0x1C3_1DBF, 0x1C3_2300, 0x1C3_2637, 0x1C3_281D, 0x245_4140, 0x245_43D8, 0x250_6DF5, 0x250_6F26,
            0x250_7208, 0x2C8_704D, 0x300_B09C, 0x30D_E410, 0x31B_6D5A, 0x33F_9E34, 0x350_D3A9, 0x3A0_69FD,
            0x3A0_6DB6, 0x3D0_2694, 0x3D0_2BBA, 0x40A_8FD2, 0x40A_92DF, 0x42E_2626, 0x436_FD24, 0x4E3_5039,
            0x4E3_519C, 0x4F5_2893, 0x506_6282, 0x512_6362, 0x518_EB7D, 0x518_F931, 0x528_AB64, 0x532_C6DC,
            0x532_F385, 0x532_F66A, 0x542_B9F3, 0x5BE_7405, 0x5D8_9B1D,
        ],
        unsure_or_none: &[0x40A_EDF2, 0x43C_02BF, 0x43C_034D, 0x522_919C, 0x528_A96E],
        noted: CallSite { rva: 0x208_E91D, target: 0x6_E9F0 },
        places: CallSite { rva: 0x50B_7751, target: 0x3_4860 },
    }),
    missing_part: Some(MissingPart {
        // push r15; push r14; push r12.
        hit: Function { rva: 0x2B8_31E0, entry: Code::new(6, 0xfe94_e844_7ef0_8eb7), rip_relative: &[] },
        // push r15; push r14; push rsi.
        put_off: Function { rva: 0x3BB_31A0, entry: Code::new(5, 0x32e7_a4b4_3d7f_319c), rip_relative: &[] },
        part: Function { rva: 0x504_9640, entry: Code::new(101, 0x7095_d7ef_7fa0_c13e), rip_relative: &[] },
        ask: Function { rva: 0x52_A0C0, entry: Code::new(19, 0x6b6b_f828_8b85_4d55), rip_relative: &[] },
        maker: Loaded { at: 0xAB5_6E30, by: 0x2B8_364F },
    }),
    script_end: Some(ScriptEnd {
        around: Function { rva: 0x29D_FB5A, entry: Code::new(36, 0x6640_fa8f_53d3_b460), rip_relative: &[] },
        once: CallSite { rva: 0x29D_FB69, target: 0x404_6C20 },
        collect: Function { rva: 0x404_6C20, entry: Code::new(31, 0x4a2b_6165_6a37_3ebe), rip_relative: &[] },
    }),
    detail_points: Some(DetailPoints {
        reader: Function { rva: 0x3D4_3BD0, entry: Code::new(4261, 0xa90d_e379_ac70_d7ca), rip_relative: &[] },
        around: Function { rva: 0x314_BC8F, entry: Code::new(23, 0x8dbe_9061_c726_3d43), rip_relative: &[] },
        room: Function { rva: 0x314_BC94, entry: Code::new(12, 0xf3c7_6adc_5100_a4d1), rip_relative: &[] },
    }),
    record_sets: Some(RecordSets {
        // push r14, rsi, rdi, rbx; sub rsp, 28h.
        push: Function { rva: 0x4E4_E010, entry: Code::new(9, 0x1c97_65a5_486c_d103), rip_relative: &[] },
        push_code: Function { rva: 0x4E4_E010, entry: Code::new(29, 0x9fcd_9a71_6d93_8fb7), rip_relative: &[] },
        drop_record: Function { rva: 0x4E4_E790, entry: Code::new(36, 0x71b3_6451_034a_dd64), rip_relative: &[] },
        close_gaps: Function { rva: 0x529_6600, entry: Code::new(48, 0x3c18_5f2e_a2e7_da21), rip_relative: &[] },
        capacity_store: Function { rva: 0x4DA_2EAC, entry: Code::new(9, 0x6fd6_9534_947c_3379), rip_relative: &[] },
    }),
    draw_record_room: Some(DrawRecordRoom {
        laid_out: CallSite { rva: 0xCB_A720, target: 0xCC_8170 },
        records: 0x77A_E2F8,
        bytes: 0x77A_E300,
        region: 0x77A_EB08,
        region_size: 0x77A_EB18,
        record: 48,
        most: 40_000,
        // mov [rsi],eax; mov rax,rdi.
        taken: Function { rva: 0x4F3_FC06, entry: Code::new(5, 0xc2e1_1931_ed5c_46f3), rip_relative: &[] },
        none: 0x6BA_7C30,
    }),
    constant_room: Some(ConstantRoom {
        allocator: (0xF_9F00, Code::new(0x1B0, 0xbac6_e52e_40ef_44cb)),
        free: (0x4FB_0330, Code::new(0x50, 0x1819_86e7_8645_f48e)),
        heap: 0x760_E158,
        bytes: 0x760_E160,
        bitmap: 0x760_E170,
        words: 0x760_E178,
        units: 0x760_E17C,
        made: 0x760_E1E0,
        waiting: [0x760_E1A4, 0x760_E1B4, 0x760_E1C4],
        growth: ConstantGrowth {
            make: CallSite { rva: 0xCC_8863, target: 0x5AC_F0E0 },
            around: (0xCC_883F, Code::new(0x30, 0x73e3_d4cf_2a50_bf65)),
            maker: [
                (0x5AC_F0E0, Code::new(0x15, 0xef9b_c41f_1a07_68a9)),
                (0x5AC_F100, Code::new(0x58, 0x4360_25b7_b9bb_f67f)),
            ],
            laid_bytes: 0x77A_E388,
            no_run: (0xF_A018, Code::new(9, 0x0e2e_d979_c092_aa1c)),
            given: 0xF_A09A,
        },
    }),
};

/// The places of the build whose program has this BLAKE3, if it is the one known.
pub fn hooks(blake3_hex: &str) -> Option<&'static Hooks> {
    (blake3_hex == super::BUILD).then_some(&HOOKS)
}
