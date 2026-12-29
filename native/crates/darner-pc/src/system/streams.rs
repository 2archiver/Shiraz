//! The engine's streams of reads (docs/PC_SYSTEM.md, "Files"): it puts reads into one, hands them in together, and asks now and then whether all
//! of them are done. Each was a queue of the console's storage service. The engine only ever calls a stream's functions, so what a stream is made
//! of is ours.
//!
//! Shiraz: what is put into a stream while the batch before it is still asked about stays there for the next hand-in; it was forgotten, and what it
//! was to bring never came. From VODKA Continued (a8a92705, GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use super::files::GameFile;
use super::reads::{self, Left, Packing, Read, Source, Underway};

#[repr(C)]
struct Stream {
    tag: u64,
    /// 0, 1 or 2: the higher, the more urgent.
    urgent: i32,
    /// Whether its reads are from memory (1) or from files (0).
    memory: i32,
    /// The engine's object whose functions these are: it calls them through this.
    device: usize,
    _0: [u64; 9],
    room: u32,
    /// How many reads there are in it, and one more once they are handed in.
    count: AtomicU32,
    _1: [u64; 2],
    handed_in: AtomicBool,
    lane: usize,
    batch: Mutex<Batch>,
    submitted: Condvar,
    left: Arc<Left>,
}

#[derive(Default)]
struct Batch {
    new: Vec<Underway>,
    /// Waiters already here share a completion, even if another one consumes it first.
    consumed: u64,
    /// Only one waiter follows the shared read counter. The others wait for this batch's completion.
    draining: bool,
}

const _: () = {
    assert!(std::mem::offset_of!(Stream, device) == 0x10 && std::mem::offset_of!(Stream, room) == 0x60);
    assert!(std::mem::offset_of!(Stream, count) == 0x64 && std::mem::offset_of!(Stream, handed_in) == 0x78);
};

/// One of a file's pieces, as the engine describes it with a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    /// How many bytes it has in the file, and how far behind it the next one begins.
    stored: u32,
    step: u32,
    /// How many it has unpacked.
    bytes: u32,
    packed: bool,
}

impl Piece {
    fn of(word: u64, kind: u8) -> Piece {
        let long = |shift: u32| (word >> shift) as u32 & 0xFFF_FFF0;
        let (step, unused, bytes, how) = match kind {
            2 => (long(28), word >> 58 & 0xF, (word as u32 & 0xFF_FFFF) << 4, word >> 62),
            3 => {
                let half = |shift: u32| 0x1_0000 - ((word >> shift) as u32 & 0xFFFF);
                let unused = word >> 16 & 0xF;
                (half(16) + unused as u32, unused, half(0), word >> 60)
            }
            4 => (long(24), word >> 52 & 0xF, word as u32 & 0xFFF_FFFF, word >> 56),
            _ => (0, 0, 0, 0),
        };
        Piece { stored: step.saturating_sub(unused as u32), step, bytes, packed: how & 3 == 3 }
    }
}

/// # Safety
/// `stream` is one of [`make`]'s that stays alive for the call.
unsafe fn stream<'a>(stream: *mut Stream) -> &'a Stream {
    // SAFETY: by the contract.
    unsafe { &*stream }
}

impl Stream {
    fn pending(&self) -> MutexGuard<'_, Batch> {
        self.batch.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, pending: &mut Batch, read: Read) {
        pending.new.push(Underway::new(read, self.left.clone()));
        self.count.fetch_add(1, Relaxed);
    }

    /// One piece: from a file, or from memory.
    fn add_piece(&self, pending: &mut Batch, from: usize, at: u64, to: usize, piece: Piece) {
        let from = if self.memory != 0 {
            Source::Memory(from + at as usize)
        } else {
            // SAFETY: the engine's object of a file, which is there for good.
            Source::File(unsafe { &*(from as *const GameFile) }.file(), at)
        };
        let (packing, bytes) = if piece.packed { (Packing::Stream, piece.bytes) } else { (Packing::None, piece.stored) };
        self.add(pending, Read { from, stored: piece.stored, packing, to, bytes });
    }

    /// The engine can already be filling the next batch as it polls the previous one.
    fn reset(&self, pending: &Batch) {
        self.count.store(pending.new.len() as u32, Relaxed);
    }

    fn consume(&self, pending: &mut Batch) {
        self.reset(pending);
        self.handed_in.store(false, Relaxed);
        pending.consumed = pending.consumed.wrapping_add(1);
        pending.draining = false;
        self.submitted.notify_all();
    }

    fn wait<'a>(&'a self, mut pending: MutexGuard<'a, Batch>) {
        let consumed = pending.consumed;
        while pending.consumed == consumed {
            if pending.draining || !self.handed_in.load(Relaxed) {
                pending = self.submitted.wait(pending).unwrap_or_else(|e| e.into_inner());
            } else if !self.left.none() {
                pending.draining = true;
                drop(pending);
                self.left.wait();
                pending = self.pending();
                pending.draining = false;
            } else {
                self.consume(&mut pending);
            }
        }
    }
}

extern "system" fn make(device: usize, room: u32, _pins: u8, urgent: i32, memory: i32) -> *mut Stream {
    let lane = match urgent {
        2 => reads::URGENT,
        _ if memory == 1 => reads::URGENT,
        1 => reads::SOON,
        _ => reads::SOMETIME,
    };
    Box::into_raw(Box::new(Stream {
        tag: 0x6D73_6473,
        urgent,
        memory,
        device,
        _0: [0; 9],
        room,
        count: AtomicU32::new(0),
        _1: [0; 2],
        handed_in: AtomicBool::new(false),
        lane,
        batch: Mutex::default(),
        submitted: Condvar::new(),
        left: Arc::default(),
    }))
}

extern "system" fn end(_device: usize, stream: *mut Stream) {
    if !stream.is_null() {
        // SAFETY: made by `make`, and the engine is done with it.
        let stream = unsafe { Box::from_raw(stream) };
        let pending = stream.batch.into_inner().unwrap_or_else(|e| e.into_inner());
        reads::close(&stream.left, pending.new);
    }
}

/// One piece.
extern "system" fn read(_device: usize, this: *mut Stream, from: usize, at: u64, to: usize, further: usize, word: u64, kind: u8) -> u64 {
    // SAFETY: the engine's stream.
    let stream = unsafe { stream(this) };
    stream.add_piece(&mut stream.pending(), from, at, to + further, Piece::of(word, kind));
    1
}

/// Bytes of a file, by their places in what is unpacked.
extern "system" fn read_file(_device: usize, this: *mut Stream, file: *const GameFile, at: u64, to: usize, further: usize, bytes: u64) -> u64 {
    // SAFETY: the engine's stream, and its object of a file.
    let (stream, file) = unsafe { (stream(this), &*file) };
    match file.reads(at, to + further, bytes) {
        Some(reads) => {
            let mut pending = stream.pending();
            for read in reads {
                stream.add(&mut pending, read);
            }
        }
        None => tracing::error!("files: {}: {bytes} bytes from {at:#x} on cannot be streamed", file.file().name),
    }
    1
}

/// Room for something: where, how many bytes.
#[repr(C)]
struct Range {
    at: usize,
    bytes: u64,
}

/// A list of the engine's.
#[repr(C)]
struct Listed<T> {
    first: *const T,
    count: u32,
}

/// Pieces that lie one behind the other, into ranges, each of which has room for some of them. Those before `first` are there already.
#[allow(clippy::too_many_arguments)]
extern "system" fn read_many(
    _device: usize,
    this: *mut Stream,
    from: usize,
    at: u64,
    first: u32,
    ranges: *const Listed<Range>,
    words: *const Listed<u64>,
    kind: u8,
) -> u64 {
    // SAFETY: the engine's stream and its lists.
    let (stream, words, ranges) = unsafe {
        let (words, ranges) = (&*words, &*ranges);
        if words.count == 0 {
            return 1;
        }
        (stream(this), std::slice::from_raw_parts(words.first, words.count as usize), std::slice::from_raw_parts(ranges.first, ranges.count as usize))
    };
    let mut pending = stream.pending();
    let (mut at, mut range, mut within) = (at, 0, 0u64);
    for (i, &word) in words.iter().enumerate() {
        let piece = Piece::of(word, kind);
        let Some(into) = ranges.get(range) else {
            tracing::error!("files: {} pieces, and room for {i} of them", words.len());
            break;
        };
        if i >= first as usize {
            stream.add_piece(&mut pending, from, at, into.at + within as usize, piece);
        }
        within += u64::from(piece.bytes);
        at += u64::from(piece.step);
        if within >= into.bytes {
            within = 0;
            range += 1;
        }
    }
    1
}

/// How many reads that takes.
extern "system" fn reads_for(_device: usize, _stream: *mut Stream, file: *const GameFile, at: u64, bytes: u64) -> u64 {
    // SAFETY: the engine's object of a file.
    unsafe { &*file }.reads(at, 0, bytes).map_or(0, |reads| reads.len() as u64)
}

extern "system" fn hand_in(_device: usize, this: *mut Stream) -> u64 {
    // SAFETY: the engine's stream.
    let stream = unsafe { stream(this) };
    let mut pending = stream.pending();
    if !pending.new.is_empty() {
        let new = std::mem::take(&mut pending.new);
        stream.left.add(new.len());
        reads::start(stream.lane, new);
        stream.count.fetch_add(1, Relaxed);
    }
    stream.handed_in.store(true, Relaxed);
    stream.submitted.notify_all();
    1
}

/// Whether everything handed in is there. (The stream can take new reads then, but it counts as handed in until somebody waits for it.)
extern "system" fn done(_device: usize, this: *mut Stream) -> u8 {
    // SAFETY: the engine's stream.
    let stream = unsafe { stream(this) };
    let pending = stream.pending();
    if !stream.handed_in.load(Relaxed) || !stream.left.none() {
        return 0;
    }
    stream.reset(&pending);
    1
}

/// Until everything is there.
extern "system" fn wait(_device: usize, this: *mut Stream) -> u64 {
    // SAFETY: the engine keeps this stream alive while it waits.
    let stream = unsafe { stream(this) };
    stream.wait(stream.pending());
    1
}

/// Orders to the console for its page tables go with a stream. There are none.
extern "system" fn pages(_device: usize, _stream: *mut Stream, _order: u32, _at: usize, _bytes: usize) -> u8 {
    1
}

/// # Safety
/// `base` is where the game's program is mapped, of the build this is for, and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    let replace = |what: &str, rva: usize, entry: &[u8], ours: usize| {
        // SAFETY: a function of the build's, compared with how it begins, and ours takes what it takes.
        unsafe { super::take(&format!("the streams, {what}"), base, rva, entry, ours) }
    };
    const FIVE: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
    replace("a new one", 0x28C_9460, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57], make as *const () as usize)?;
    replace("the end of one", 0x28C_9610, &[0x56, 0x48, 0x83, 0xEC, 0x20], end as *const () as usize)?;
    replace("a piece", 0x28C_9680, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54], read as *const () as usize)?;
    replace("a part of a file", 0x28C_9730, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53], read_file as *const () as usize)?;
    replace("many pieces", 0x28C_97C0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54], read_many as *const () as usize)?;
    replace("how many reads", 0x51D_2460, &[0x48, 0x8B, 0x4C, 0x24, 0x28], reads_for as *const () as usize)?;
    replace("handing in", 0xE_88F0, &FIVE, hand_in as *const () as usize)?;
    replace("waiting", 0xE_8960, &FIVE, wait as *const () as usize)?;
    replace("whether it is done", 0x4F6_5820, &FIVE, done as *const () as usize)?;
    replace("pages", 0x28C_9910, &FIVE, pages as *const () as usize)
}

#[cfg(test)]
#[path = "streams_tests.rs"]
mod tests;
