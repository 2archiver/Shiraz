//! The lock of a motion task's node (`SHIRAZ_STEP_LOCKS`): one that is never given back freezes the game for good.
//!
//! The title works on a motion task in steps of two halves, one kind of step with a time (title+0x217e10) and one without
//! (title+0x50e4b70). The first half takes the lock of the task's node and returns with it held, the second gives it back.
//! Between the two a step can ask for another turn of its job, and the lock stays held until then. The driver of the steps
//! (title+0x50e4750) and each half first ask whether the task is to be left out now (title+0x50e49a0: its network is gone,
//! or physics moves its body), and when it is they answer "finished" at once. That can change while a step is open:
//! - a step left out with its lock held is over, and nobody gives the lock back. The next thread that wants the node
//!   sleeps for ever, the frame does not end, and half a minute later the title stops itself;
//! - when only the first half is left out, the second gives back a lock that was never taken, and from then on two threads
//!   fit in the node.
//!
//! So the three places that ask note which steps hold their lock. One that is left out while it holds it gives it back, and
//! a second half that does not hold it takes it first. All else is the title's own, and so is each answer, but for a second
//! half that cannot have its lock. A lock that is lost in some other way is for [`wait`].
//!
//! On by default; `SHIRAZ_STEP_LOCKS=0` (or `off`) leaves the title's code. From Bedrock 0.9.1 (sanzaru-js,
//! `guards/motion.rs`), after Tequila (recompdev, `node_lock.rs` and `node_wait.rs`; both GPL-3.0-or-later).

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::{AcqRel, Acquire};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::place::{self, DetourError};

mod wait;

/// `(network, task) -> bool`, two fields of a node: whether the task is to be left out.
const ASK: usize = 0x50E_49A0;
/// `(lock, permits, what the caller saw in it) -> bool`: gives them to threads that sleep on the lock. False when it had
/// changed, with what the caller saw brought up to date.
const WAKE: usize = 0x62D0;

/// The calls of [`ASK`] in the driver and in the two kinds of halves.
const DRIVER: usize = 0x50E_477F;
const TIMED: usize = 0x21_7E36;
const UNTIMED: usize = 0x50E_4B88;

/// The way to each of the three calls and what becomes of the answer, the state of a task, and the two functions called
/// from here. The title's load of its thread's blocks (title+0x62df) is left out: the loader writes it anew.
const RELIES_ON: [(usize, &[u8]); 7] = [
    // The driver, with the task in rcx and in r8b whether the step has a time: push ..; sub rsp,30h; mov rax,[rcx+50h];
    // mov bpl,1; test rax,rax; je out; mov rdi,rdx; mov rsi,rcx; mov rcx,[rax+20h]; mov rdx,[rax+28h]; mov r15d,r8d;
    // call ASK; test al,al; jne out
    (
        0x50E_4750,
        &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8B, 0x41, 0x50, 0x40,
            0xB5, 0x01, 0x48, 0x85, 0xC0, 0x0F, 0x84, 0xEB, 0x01, 0x00, 0x00, 0x48, 0x89, 0xD7, 0x48, 0x89, 0xCE, 0x48, 0x8B,
            0x48, 0x20, 0x48, 0x8B, 0x50, 0x28, 0x45, 0x89, 0xC7, 0xE8, 0x1C, 0x02, 0x00, 0x00, 0x84, 0xC0, 0x0F, 0x85, 0xCD,
            0x01, 0x00, 0x00,
        ],
    ),
    // mov ecx,[rsi+60h]; mov r14,rax; mov eax,ecx; shr al,1; test r15b,r15b; movzx eax,al; cmovne eax,ecx; test al,1; je:
    // the step waits when its bit of the state is clear, the first bit with a time and the second without
    (
        0x50E_47C0,
        &[
            0x8B, 0x4E, 0x60, 0x49, 0x89, 0xC6, 0x89, 0xC8, 0xD0, 0xE8, 0x45, 0x84, 0xFF, 0x0F, 0xB6, 0xC0, 0x0F, 0x45, 0xC1,
            0xA8, 0x01, 0x0F, 0x84, 0xB7, 0x00, 0x00, 0x00,
        ],
    ),
    // A half with a time, with the node in rcx and in r8b whether it is the first: push ..; sub rsp,50h;
    // vmovaps [rsp+40h],xmm6; mov rdi,rcx; mov rcx,[rcx+20h]; mov ebx,r8d; vmovaps xmm6,xmm1; mov rdx,[rdi+28h]; call ASK;
    // mov sil,1; test al,al; jne out; test bl,bl; je
    (
        0x21_7E10,
        &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x50, 0xC5, 0xF8, 0x29, 0x74, 0x24,
            0x40, 0x48, 0x89, 0xCF, 0x48, 0x8B, 0x49, 0x20, 0x44, 0x89, 0xC3, 0xC5, 0xF8, 0x28, 0xF1, 0x48, 0x8B, 0x57, 0x28,
            0xE8, 0x65, 0xCB, 0xEC, 0x04, 0x40, 0xB6, 0x01, 0x84, 0xC0, 0x0F, 0x85, 0x39, 0x02, 0x00, 0x00, 0x84, 0xDB, 0x74,
            0x5C,
        ],
    ),
    // One without, the same in rcx and dl: push ..; sub rsp,40h; mov rsi,rcx; mov ebx,edx; mov rcx,[rcx+20h];
    // mov rdx,[rsi+28h]; call ASK; test al,al; jne out; test bl,bl; je
    (
        0x50E_4B70,
        &[
            0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x48, 0x89, 0xCE, 0x89, 0xD3, 0x48, 0x8B, 0x49,
            0x20, 0x48, 0x8B, 0x56, 0x28, 0xE8, 0x13, 0xFE, 0xFF, 0xFF, 0x84, 0xC0, 0x0F, 0x85, 0x8B, 0x01, 0x00, 0x00, 0x84,
            0xDB, 0x0F, 0x84, 0xE6, 0x00, 0x00, 0x00,
        ],
    ),
    // test rcx,rcx; je yes; ..; test byte [rax+90h],2; jne; xor eax,eax; ret; mov rcx,[rax+80h]; jmp; ..; yes: mov al,1; ret
    (
        ASK,
        &[
            0x48, 0x85, 0xC9, 0x74, 0x44, 0x48, 0x8B, 0x42, 0x38, 0x0F, 0xB6, 0x0D, 0xC8, 0xD9, 0x86, 0x05, 0x48, 0x8B, 0x80,
            0x98, 0x00, 0x00, 0x00, 0x0F, 0xB6, 0x8C, 0x08, 0xC0, 0x00, 0x00, 0x00, 0x48, 0x81, 0xF9, 0xFF, 0x00, 0x00, 0x00,
            0x74, 0x1D, 0x48, 0x8B, 0x44, 0xC8, 0x10, 0xF6, 0x80, 0x90, 0x00, 0x00, 0x00, 0x02, 0x75, 0x03, 0x31, 0xC0, 0xC3,
            0x48, 0x8B, 0x88, 0x80, 0x00, 0x00, 0x00, 0xE9, 0x1B, 0x37, 0x13, 0xFB, 0x31, 0xC0, 0xEB, 0xE4, 0xB0, 0x01, 0xC3,
        ],
    ),
    // push ..; sub rsp,20h; mov esi,edx; mov edx,[title+0x6e08b2c]
    (WAKE, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x89, 0xD6, 0x8B, 0x15, 0x4D, 0x28, 0xE0, 0x06]),
    // The rest of it: mov r9,[r8]; ..; lock cmpxchg [rcx],.. with the permits added to its high half; jne; ..; call; mov al,1;
    // ..; ret; mov [r8],rax; xor eax,eax; jmp
    (
        0x630C,
        &[
            0x4D, 0x8B, 0x08, 0x44, 0x89, 0xCA, 0x44, 0x89, 0xC8, 0xF7, 0xD2, 0x24, 0x7F, 0x83, 0xE2, 0x7F, 0x83, 0xFA, 0x01,
            0x19, 0xD2, 0x08, 0xC2, 0x4C, 0x89, 0xC8, 0x48, 0xC1, 0xE8, 0x20, 0x41, 0x89, 0xC3, 0x41, 0xF7, 0xDB, 0x41, 0x39,
            0xF3, 0x76, 0x1F, 0x49, 0x89, 0xF3, 0x4C, 0x89, 0xC8, 0x49, 0xC1, 0xE3, 0x20, 0x4D, 0x01, 0xCB, 0xF0, 0x4C, 0x0F,
            0xB1, 0x19, 0x49, 0x39, 0xC1, 0x75, 0x3E, 0x4C, 0x89, 0xD1, 0x41, 0x89, 0xF0, 0xEB, 0x27, 0x44, 0x89, 0xCF, 0x01,
            0xF0, 0x81, 0xE7, 0x80, 0xFF, 0xFF, 0x7F, 0x48, 0xC1, 0xE0, 0x20, 0x48, 0x8D, 0x74, 0x38, 0x7F, 0x4C, 0x89, 0xC8,
            0xF0, 0x48, 0x0F, 0xB1, 0x31, 0x49, 0x39, 0xC1, 0x75, 0x15, 0x4C, 0x89, 0xD1, 0x45, 0x89, 0xD8, 0xE8, 0x90, 0x3E,
            0xDA, 0x04, 0xB0, 0x01, 0x48, 0x83, 0xC4, 0x20, 0x5B, 0x5F, 0x5E, 0xC3, 0x49, 0x89, 0x00, 0x31, 0xC0, 0xEB, 0xF1,
        ],
    ),
];

/// In a node: its lock, its network and its task. In a task: the state of its steps, which the driver keeps.
const LOCK: usize = 0x8;
const NETWORK: usize = 0x20;
const TASK: usize = 0x28;
const STATE: usize = 0x60;

/// One permit of a lock. Its high half is a signed count: 1 when it is free, 0 when it is held, and one less for each
/// thread that sleeps on it. The low half is the title's own.
const ONE: u64 = 1 << 32;

/// How long a second half waits for a lock it has to take. The title holds it for microseconds, or for a few turns of a
/// job. To wait without end would be the same freeze again.
const PATIENCE: Duration = Duration::from_millis(100);

static GIVEN_BACK: AtomicU64 = AtomicU64::new(0);
static TAKEN: AtomicU64 = AtomicU64::new(0);
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

/// [`WAKE`] or [`wait::SLEEP`].
type OnLock = unsafe extern "system" fn(lock: *const AtomicU64, permits: u32, seen: *mut u64) -> u8;

/// The two kinds of steps of a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Timed,
    Untimed,
}

impl Step {
    /// By a flag of the title's, whose upper bytes it leaves as they were.
    fn of(timed: u32) -> Self {
        if timed as u8 != 0 { Self::Timed } else { Self::Untimed }
    }

    /// Whether this step waits for another turn, by the state of its task.
    fn waits(self, state: u8) -> bool {
        let done = match self {
            Self::Timed => 1,
            Self::Untimed => 2,
        };
        state & done == 0
    }
}

/// The steps that hold the lock of their node now, a few at any time. A node belongs to one task.
struct Held([Shard; 64]);

/// On a cache line of its own: most steps are noted and dropped by the same thread, and no other should notice.
#[repr(align(64))]
struct Shard(Mutex<Vec<(usize, Step)>>);

impl Held {
    fn new() -> Self {
        Self([const { Shard(Mutex::new(Vec::new())) }; 64])
    }

    fn of(&self, node: usize) -> MutexGuard<'_, Vec<(usize, Step)>> {
        let shard = &self.0[((node >> 4) ^ (node >> 10)) % self.0.len()];
        shard.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn note(&self, node: usize, step: Step) {
        let mut held = self.of(node);
        if !held.contains(&(node, step)) {
            held.push((node, step));
        }
    }

    /// Drops the note of a step. False when there was none.
    fn end(&self, node: usize, step: Step) -> bool {
        let mut held = self.of(node);
        let at = held.iter().position(|&noted| noted == (node, step));
        at.map(|at| held.swap_remove(at)).is_some()
    }
}

/// What the stubs hand to the functions here, for as long as the title runs.
struct Motion {
    base: usize,
    held: Held,
    sleepers: wait::Sleepers,
}

impl Motion {
    /// The title's answer for the task of `node`.
    ///
    /// # Safety
    /// `node` is a node of the title's that is there.
    unsafe fn ask(&self, node: usize) -> u8 {
        type Ask = unsafe extern "system" fn(usize, usize) -> u8;
        // SAFETY: the title's function, with what its own callers have just read from the node for it.
        unsafe {
            let ask: Ask = std::mem::transmute(self.base + ASK);
            ask(((node + NETWORK) as *const usize).read(), ((node + TASK) as *const usize).read())
        }
    }

    /// The title's function at `at`, [`WAKE`] or [`wait::SLEEP`].
    fn on_lock(&self, at: usize) -> OnLock {
        // SAFETY: both take and return this, and the title stays mapped.
        unsafe { std::mem::transmute::<usize, OnLock>(self.base + at) }
    }

    /// The step is left out: it gives its lock back if it holds it.
    ///
    /// # Safety
    /// As [`Motion::ask`].
    unsafe fn leave_out(&self, node: usize, step: Step) {
        // SAFETY: by contract.
        if self.held.end(node, step) && unsafe { give_back(lock_of(node), self.on_lock(WAKE)) } {
            tell(&GIVEN_BACK, node, step, "a step is left out while it holds its node's lock, which is given back");
        }
    }
}

/// # Safety
/// As [`Motion::ask`].
unsafe fn lock_of<'a>(node: usize) -> &'a AtomicU64 {
    // SAFETY: by contract; the title changes it with locked instructions only.
    unsafe { &*((node + LOCK) as *const AtomicU64) }
}

fn count(lock: u64) -> i32 {
    (lock >> 32) as i32
}

/// Gives the lock back as the title's second half does. Not one that is free: one permit more would let two threads in.
///
/// # Safety
/// `wake` is [`WAKE`], and the lock one of the title's.
unsafe fn give_back(lock: &AtomicU64, wake: OnLock) -> bool {
    let mut seen = lock.load(Acquire);
    loop {
        match count(seen) {
            1.. => return false,
            0 => match lock.compare_exchange(seen, seen + ONE, AcqRel, Acquire) {
                Ok(_) => return true,
                Err(now) => seen = now,
            },
            _ => {
                // SAFETY: by contract; threads sleep on it.
                if unsafe { wake(lock, 1, &mut seen) } != 0 {
                    return true;
                }
            }
        }
    }
}

/// Takes the lock if it is free within `patience`.
fn take(lock: &AtomicU64, patience: Duration) -> bool {
    let began = Instant::now();
    loop {
        let seen = lock.load(Acquire);
        if count(seen) > 0 {
            if lock.compare_exchange(seen, seen - ONE, AcqRel, Acquire).is_ok() {
                return true;
            }
        } else if began.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            return false;
        }
    }
}

#[cold]
fn tell(times: &AtomicU64, node: usize, step: Step, what: &str) {
    if let Some(count) = super::guard::worth_a_line(times) {
        tracing::warn!(count, ?step, node = format_args!("{node:#x}"), "step locks: {what}");
    }
}

/// In place of the question of the driver, about to go on with a step of `task`, whose node is `node`.
unsafe extern "system" fn driver_asks(motion: &'static Motion, task: usize, timed: u32, node: usize) -> u8 {
    let step = Step::of(timed);
    // SAFETY: the task whose turn is on this thread, and the node the title has just read from it.
    unsafe {
        let left_out = motion.ask(node);
        if left_out != 0 && step.waits(((task + STATE) as *const u8).read()) {
            motion.leave_out(node, step);
        }
        left_out
    }
}

/// In place of the question of a half, the first or the second, of a step of the task of `node`.
unsafe extern "system" fn half_asks(motion: &'static Motion, node: usize, first: u32, timed: u32) -> u8 {
    let (first, step) = (first as u8 != 0, Step::of(timed));
    // SAFETY: the node the half works on.
    let (left_out, lock) = unsafe { (motion.ask(node), lock_of(node)) };
    match (first, left_out) {
        // It takes the lock next.
        (true, 0) => motion.held.note(node, step),
        // It takes none. A note of a node that was here before goes.
        (true, _) => {
            motion.held.end(node, step);
        }
        // SAFETY: as above.
        (false, 1..) => unsafe { motion.leave_out(node, step) },
        // It gives the lock back at its end. One that is free is not held by this step, whatever an old note says.
        (false, 0) => {
            if motion.held.end(node, step) && count(lock.load(Acquire)) <= 0 {
                return 0;
            }
            if !take(lock, PATIENCE) {
                tell(&LEFT_OUT, node, step, "the second half of a step does not hold its node's lock, which stays taken: left out");
                return 1;
            }
            tell(&TAKEN, node, step, "the second half of a step does not hold its node's lock, and takes it first");
        }
    }
    left_out
}

/// `call to`, at `at`.
fn call_at(at: usize, to: usize) -> [u8; 5] {
    let mut call = [0xE8; 5];
    call[1..].copy_from_slice(&(to.wrapping_sub(at + 5) as u32).to_le_bytes());
    call
}

/// `<lead>; mov rcx,<motion>; mov rax,<to>; jmp rax`: `to` returns to the title, and the stack stays one the system can walk.
fn stub(lead: &[u8], motion: &'static Motion, to: usize) -> Vec<u8> {
    let mut stub = lead.to_vec();
    stub.extend([0x48, 0xB9]);
    stub.extend((std::ptr::from_ref(motion) as usize).to_le_bytes());
    stub.extend([0x48, 0xB8]);
    stub.extend(to.to_le_bytes());
    stub.extend([0xFF, 0xE0]);
    stub
}

/// Puts it in the image at `base` if that is the build it is for and the switch has not turned it off. Before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    super::guard::install(blake3_hex, base, "SHIRAZ_STEP_LOCKS", "a step of a movement that is left out gives its lock back", place);
}

/// # Safety
/// The image is mapped at `base` and no title thread runs yet; for the build the addresses are from.
unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: the caller's promise.
    let motion = unsafe { put(base) }?;
    if let Err(error) = wait::watch(motion) {
        tracing::warn!(%error, "step locks: nothing looks after the threads that sleep on a lock");
    }
    Ok(())
}

/// [`place`] without the thread that looks after the sleepers.
///
/// # Safety
/// As [`place`].
unsafe fn put(base: usize) -> Result<&'static Motion, DetourError> {
    let (half, driver, sleeps) =
        (half_asks as *const () as usize, driver_asks as *const () as usize, wait::sleeps as *const () as usize);
    // Each call, the function it names, how the stub finds what ours takes, and ours. The three questions pass on fields of
    // the node, which ours reads again. In this order each one can stand without the next, should a write fail.
    let asks: [(usize, usize, &[u8], usize); 3] = [
        // mov rdx,rdi (the node); mov r8d,ebx (whether it is the first half); mov r9d,1
        (TIMED, ASK, &[0x48, 0x89, 0xFA, 0x41, 0x89, 0xD8, 0x41, 0xB9, 0x01, 0x00, 0x00, 0x00], half),
        // mov rdx,rsi (the node); mov r8d,ebx; xor r9d,r9d
        (UNTIMED, ASK, &[0x48, 0x89, 0xF2, 0x41, 0x89, 0xD8, 0x45, 0x31, 0xC9], half),
        // mov rdx,rsi (the task); mov r8d,r15d (whether the step has a time); mov r9,rax (the node)
        (DRIVER, ASK, &[0x48, 0x89, 0xF2, 0x45, 0x89, 0xF8, 0x49, 0x89, 0xC1], driver),
    ];
    let calls = [&asks[..], &wait::CALLS.map(|at| (at, wait::SLEEP, wait::LEAD, sleeps))[..]].concat();
    // SAFETY: all of it compared before the first is changed. A call of the title's leaves the volatile registers to the
    // function it names, and each of ours takes what its stub hands on and answers as that function does.
    unsafe {
        super::guard::compare(base, &RELIES_ON)?;
        super::guard::compare(base, &wait::RELIES_ON)?;
        for &(at, names, ..) in &calls {
            super::guard::compare(base, &[(at, &call_at(at, names))])?;
        }
        let motion: &'static Motion = Box::leak(Box::new(Motion { base, held: Held::new(), sleepers: Default::default() }));
        for (at, names, lead, ours) in calls {
            place::call_stub(base + at, &call_at(at, names), &stub(lead, motion, ours))?;
        }
        Ok(motion)
    }
}

#[cfg(test)]
mod tests {
    use super::super::guard::testing::Image;
    use super::*;
    use std::cell::Cell;
    use std::sync::atomic::Ordering::Relaxed;

    const FREE: u64 = ONE | 0x7F;
    /// The title's count of tries before it sleeps, and the place its sleepers are at.
    const SLEPT_ON: u64 = (0x20 << 7) | 5;
    const STEPS: [Step; 2] = [Step::Timed, Step::Untimed];
    const FIRST: bool = true;
    const SECOND: bool = false;

    thread_local! {
        /// What the title answers next: whether the task is left out.
        static ANSWER: Cell<Option<bool>> = const { Cell::new(None) };
    }

    /// In place of [`ASK`].
    extern "system" fn answer(network: usize, task: usize) -> u8 {
        assert_eq!((network, task), (0x4E7, 0x7A5C));
        ANSWER.take().expect("asked once").into()
    }

    /// In place of [`WAKE`], and like it for one permit: with more sleepers than that the place stays, else it is free.
    unsafe extern "system" fn wake(lock: *const AtomicU64, permits: u32, seen: *mut u64) -> u8 {
        // SAFETY: the lock and the copy of a test.
        let (lock, seen) = unsafe { (&*lock, &mut *seen) };
        assert_eq!(permits, 1);
        let place = if count(*seen) < -1 { *seen & 0xFFFF_FFFF } else { (*seen & 0xFFFF_FFFF) | 0x7F };
        let next = (u64::from((count(*seen) + 1) as u32) << 32) | place;
        match lock.compare_exchange(*seen, next, AcqRel, Acquire) {
            Ok(_) => 1,
            Err(now) => {
                *seen = now;
                0
            }
        }
    }

    /// `jmp to`, at `at`.
    fn jump_at(at: usize, to: usize) -> [u8; 5] {
        let mut jump = call_at(at, to);
        jump[0] = 0xE9;
        jump
    }

    /// The title's code around the calls, with ends of ours: each of the three functions returns 0 when it goes on.
    fn code() -> Image {
        let image = Image::new();
        for (at, bytes) in RELIES_ON.into_iter().chain(wait::RELIES_ON) {
            image.write(at, bytes);
        }
        for at in wait::CALLS {
            image.write(at, &call_at(at, wait::SLEEP));
        }
        // mov eax,ebp; add rsp,30h; pop ..; ret
        const DRIVER_ENDS: usize = 0x50E_4959;
        image.write(
            DRIVER_ENDS,
            &[0x89, 0xE8, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5C, 0x41, 0x5E, 0x41, 0x5F, 0xC3],
        );
        image.write(0x50E_478C, &[0x31, 0xED]); // xor ebp,ebp
        image.write(0x50E_478E, &jump_at(0x50E_478E, DRIVER_ENDS));
        // vmovaps xmm6,[rsp+40h]; mov eax,esi; add rsp,50h; pop ..; ret
        const TIMED_ENDS: usize = 0x21_807F;
        image.write(
            TIMED_ENDS,
            &[
                0xC5, 0xF8, 0x28, 0x74, 0x24, 0x40, 0x89, 0xF0, 0x48, 0x83, 0xC4, 0x50, 0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5C, 0x41,
                0x5E, 0x41, 0x5F, 0xC3,
            ],
        );
        for goes_on in [0x21_7E4A, 0x21_7EA6] {
            image.write(goes_on, &[0x31, 0xF6]); // xor esi,esi
            image.write(goes_on + 2, &jump_at(goes_on + 2, TIMED_ENDS));
        }
        // add rsp,40h; pop ..; ret: with the answer still in al
        const UNTIMED_ENDS: usize = 0x50E_4D20;
        image.write(UNTIMED_ENDS, &[0x48, 0x83, 0xC4, 0x40, 0x5B, 0x5F, 0x5E, 0x41, 0x5E, 0x41, 0x5F, 0xC3]);
        for goes_on in [0x50E_4B9D, 0x50E_4C83] {
            image.write(goes_on, &jump_at(goes_on, UNTIMED_ENDS));
        }
        image
    }

    /// The code above with the guard in it, a task and its node as the title lays them out.
    pub(super) struct Title {
        pub(super) image: Image,
        pub(super) motion: &'static Motion,
        node: [AtomicU64; 6],
        task: [AtomicU64; 13],
    }

    impl Title {
        pub(super) fn new() -> Self {
            let image = code();
            // SAFETY: code of this test, in memory of its own.
            let motion = unsafe { put(image.base()) }.unwrap();
            let title = Self { image, motion, node: Default::default(), task: Default::default() };
            title.stand_in(ASK, answer as *const ());
            title.stand_in(WAKE, wake as *const ());
            title.lock().store(FREE, Relaxed);
            title.node[NETWORK / 8].store(0x4E7, Relaxed);
            title.node[TASK / 8].store(0x7A5C, Relaxed);
            title
        }

        /// `mov rax,<with>; jmp rax` at the start of a function of the title's.
        pub(super) fn stand_in(&self, at: usize, with: *const ()) {
            let jump = [&[0x48u8, 0xB8][..], &(with as usize).to_le_bytes(), &[0xFF, 0xE0]].concat();
            self.image.write(at, &jump);
        }

        pub(super) fn node(&self) -> usize {
            self.node.as_ptr() as usize
        }

        pub(super) fn lock(&self) -> &AtomicU64 {
            &self.node[LOCK / 8]
        }

        /// What the lock counts, and how many steps are noted.
        fn state(&self) -> (i32, usize) {
            let noted = self.motion.held.0.iter().map(|shard| shard.0.lock().unwrap().len()).sum();
            (count(self.lock().load(Relaxed)), noted)
        }

        /// The driver has its turn for a step, one that `waits` or not: whether it ends at once.
        fn turn(&self, step: Step, waits: bool, left_out: bool) -> bool {
            let done = match (waits, step) {
                (false, _) => 3,
                (true, Step::Timed) => 2,
                (true, Step::Untimed) => 1,
            };
            self.task[0x50 / 8].store(self.node() as u64, Relaxed);
            self.task[STATE / 8].store(0xAB00 | done, Relaxed);
            ANSWER.set(Some(left_out));
            // SAFETY: the title's code or ours in the image, for a task and a node of this test.
            let ended = unsafe {
                let driver: unsafe extern "system" fn(usize, usize, u32) -> u8 = std::mem::transmute(self.image.base() + 0x50E_4750);
                driver(self.task.as_ptr() as usize, 0, flag(step == Step::Timed))
            };
            assert_eq!(ANSWER.take(), None);
            ended == 1
        }

        /// A half has its turn, with what the title's does to the lock: whether it is left out.
        fn half(&self, step: Step, first: bool, left_out: bool) -> bool {
            ANSWER.set(Some(left_out));
            let base = self.image.base();
            // SAFETY: as above.
            let ended = unsafe {
                match step {
                    Step::Timed => {
                        let half: unsafe extern "system" fn(usize, f32, u32) -> u8 = std::mem::transmute(base + 0x21_7E10);
                        half(self.node(), 0.5, flag(first))
                    }
                    Step::Untimed => {
                        let half: unsafe extern "system" fn(usize, u32) -> u8 = std::mem::transmute(base + 0x50E_4B70);
                        half(self.node(), flag(first))
                    }
                }
            };
            assert_eq!(ANSWER.take(), None);
            if ended == 0 && first {
                assert!(take(self.lock(), Duration::ZERO));
            } else if ended == 0 {
                self.lock().fetch_add(ONE, Relaxed);
            }
            ended == 1
        }
    }

    /// A flag as the title passes it: only its last byte counts.
    fn flag(on: bool) -> u32 {
        0xCAFE_0000 | u32::from(on)
    }

    #[test]
    fn a_step_that_runs_to_its_end_is_left_to_the_title() {
        let title = Title::new();
        for step in STEPS {
            assert!(!title.turn(step, false, false));
            assert!(!title.half(step, FIRST, false));
            assert_eq!(title.state(), (0, 1));
            // It asked for another turn, and its task still counts.
            assert!(!title.turn(step, true, false));
            assert!(!title.half(step, SECOND, false));
            assert_eq!(title.state(), (1, 0));
            // Left out from its start to its end it takes no lock at all.
            assert!(title.turn(step, false, true));
            assert!(title.half(step, FIRST, true));
            assert!(title.half(step, SECOND, true));
            assert_eq!(title.state(), (1, 0));
        }
        assert_eq!(title.lock().load(Relaxed), FREE);
    }

    #[test]
    fn a_step_left_out_in_a_later_turn_gives_its_lock_back() {
        let title = Title::new();
        for (step, other) in [(STEPS[0], STEPS[1]), (STEPS[1], STEPS[0])] {
            title.half(step, FIRST, false);
            // The task's other step is left out too, whether it waits or not: the lock is not its own.
            assert!(title.turn(other, false, true) && title.turn(other, true, true));
            assert_eq!(title.state(), (0, 1));
            assert!(title.turn(step, true, true));
            assert_eq!(title.state(), (1, 0));
            assert!(title.turn(step, true, true));
            assert_eq!(title.state(), (1, 0));
            // The task counts again: the step still waits for its second half, which has to take the lock now.
            assert!(!title.turn(step, true, false));
            assert!(!title.half(step, SECOND, false));
            assert_eq!(title.state(), (1, 0));
        }
    }

    #[test]
    fn a_second_half_left_out_gives_the_lock_to_a_sleeper() {
        let title = Title::new();
        for step in STEPS {
            title.lock().store(FREE, Relaxed);
            title.half(step, FIRST, false);
            title.lock().store((u64::from(-2i32 as u32) << 32) | SLEPT_ON, Relaxed);
            assert!(title.half(step, SECOND, true));
            assert_eq!(title.state(), (-1, 0));
            assert_eq!(title.lock().load(Relaxed) as u32, SLEPT_ON as u32);
        }
        // SAFETY: a lock of this test, and what stands in for the title's function.
        assert!(unsafe { give_back(title.lock(), wake) });
        assert_eq!(title.lock().load(Relaxed), SLEPT_ON | 0x7F);
    }

    #[test]
    fn a_second_half_without_its_first_takes_the_lock_or_is_left_out() {
        let title = Title::new();
        for step in STEPS {
            title.lock().store(FREE, Relaxed);
            assert!(title.half(step, FIRST, true));
            assert!(!title.half(step, SECOND, false));
            assert_eq!(title.state(), (1, 0), "never two permits");
            // Somebody else has it, and keeps it: no wait without end, and nothing is given back.
            title.lock().store(0x7F, Relaxed);
            let began = Instant::now();
            assert!(title.half(step, SECOND, false));
            assert!(began.elapsed() >= PATIENCE);
            assert_eq!(title.state(), (0, 0));
        }
    }

    #[test]
    fn an_old_note_frees_nothing() {
        let title = Title::new();
        for step in STEPS {
            // A node with a free lock lies where one with an open step was.
            title.half(step, FIRST, false);
            title.lock().store(FREE, Relaxed);
            assert!(title.turn(step, true, true));
            assert_eq!(title.state(), (1, 0));
            title.motion.held.note(title.node(), step);
            assert!(!title.half(step, SECOND, false));
            assert_eq!(title.state(), (1, 0));
            title.motion.held.note(title.node(), step);
            assert!(title.half(step, FIRST, true));
            assert_eq!(title.state(), (1, 0));
        }
    }

    #[test]
    fn other_bytes_anywhere_change_nothing() {
        let calls = [DRIVER, TIMED, UNTIMED].into_iter().chain(wait::CALLS);
        let relied_on = RELIES_ON.into_iter().chain(wait::RELIES_ON).map(|(at, bytes)| at + bytes.len() - 1);
        for at in calls.clone().chain(relied_on) {
            let image = code();
            image.write(at, &[0x90]);
            let before: Vec<_> = calls.clone().map(|at| image.read(at, 5)).collect();
            // SAFETY: as above.
            assert!(matches!(unsafe { put(image.base()) }, Err(DetourError::OtherCode(_))), "{at:#x}");
            assert!(calls.clone().map(|at| image.read(at, 5)).eq(before), "{at:#x}");
        }
    }
}
