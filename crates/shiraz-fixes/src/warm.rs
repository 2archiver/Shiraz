//! What the player's last sessions read of the game's files, read again into Windows' file cache while the drive has nothing else to do
//! (`SHIRAZ_WARM_FILES`), for both renderers. Hard disks only.
//!
//! On a hard disk the first minutes in the world after the PC was started are its slowest: thousands of reads wait at once, and the game stops the world
//! until they are through (12-30: 13 times in three minutes, up to eight seconds each). Once the same places are in Windows' cache nothing waits any
//! more, and a PC with much memory has room for them. Which places those will be is known well: the player goes on where he saved.
//!
//! So each session's reads are kept as pieces of [`PIECE`] with how long before its end they were last wanted, in one small file beside the saves; no
//! file of the game's is copied anywhere. In the next one they are read in that order, the latest first, by one thread at the lowest priority the drive
//! knows, and only while the game itself has wanted nothing for a moment: in loading, menus and pauses. It never takes memory from anyone: what is in
//! that cache is free memory to Windows.
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

const PIECE: u64 = 1 << 20;
/// At most so many pieces are read ahead, and so many are kept from session to session.
const MOST: usize = 8 << 10;
const KEEPS: usize = 12 << 10;
/// Free memory (Windows' cache counts as such) that must be there to begin, and to go on.
const BEGINS: u64 = 9 << 30;
const GOES_ON: u64 = 6 << 30;
/// The game has wanted nothing of its files for so long.
const QUIET: Duration = Duration::from_millis(250);
/// Pieces last wanted within the same so many seconds are read in the order they lie in.
const GROUP: u32 = 120;
/// The file is written this often.
const WRITTEN: Duration = Duration::from_secs(120);
const MARK: &[u8; 8] = b"SHZWARM1";

/// A file of the game's, open.
pub struct Opened {
    key: u64,
    path: PathBuf,
    /// For each piece: the second in which it was last wanted, and one more (0: not in this session).
    wanted: Box<[AtomicU32]>,
    /// Whether it was read ahead (1), and then counted (2).
    ahead: Box<[AtomicU8]>,
}

/// Known pieces: of which file, which one, and how many seconds before a session's end it was last wanted.
type Known = HashMap<(u64, u32), u32>;

static OPEN: Mutex<Vec<&'static Opened>> = Mutex::new(Vec::new());
static ON: AtomicBool = AtomicBool::new(false);
/// Pieces the game wanted for the first time in this session, and how many of them had been read ahead.
static FIRST: AtomicU64 = AtomicU64::new(0);
static HAD: AtomicU64 = AtomicU64::new(0);

fn began() -> Instant {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    *BEGAN.get_or_init(Instant::now)
}

fn second() -> u32 {
    u32::try_from(began().elapsed().as_secs()).unwrap_or(u32::MAX - 1) + 1
}

/// FNV-1a of a path as Windows compares it, and the file's size: a file that was updated is another one.
fn key(path: &str, bytes: u64) -> u64 {
    let sum = |sum: u64, byte: u8| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    let path = path.trim_start_matches(r"\\?\").bytes().map(|b| if b == b'/' { b'\\' } else { b.to_ascii_lowercase() });
    path.chain(bytes.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325, sum)
}

/// The game has opened this file of so many bytes. None: nothing is kept of it.
pub fn opened(path: &Path, bytes: u64) -> Option<&'static Opened> {
    if !ON.load(Relaxed) || bytes < PIECE {
        return None;
    }
    let key = key(&path.to_string_lossy(), bytes);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(same) = open.iter().find(|file| file.key == key) {
        return Some(same);
    }
    let pieces = usize::try_from(bytes.div_ceil(PIECE)).ok()?;
    let file = Opened {
        key,
        path: path.to_owned(),
        wanted: (0..pieces).map(|_| AtomicU32::new(0)).collect(),
        ahead: (0..pieces).map(|_| AtomicU8::new(0)).collect(),
    };
    // (There are some dozens, and the game keeps them open.)
    let file: &'static Opened = Box::leak(Box::new(file));
    open.push(file);
    Some(file)
}

impl Opened {
    /// The game reads `bytes` of it from `at` on.
    pub fn wanted(&self, at: u64, bytes: u64) {
        let now = second();
        let (Ok(from), Ok(to)) = (usize::try_from(at / PIECE), usize::try_from(at.saturating_add(bytes.max(1) - 1) / PIECE)) else { return };
        for piece in from..=to.min(self.wanted.len().saturating_sub(1)) {
            if self.wanted.get(piece).is_some_and(|wanted| wanted.swap(now, Relaxed) == 0) {
                FIRST.fetch_add(1, Relaxed);
                if self.ahead[piece].compare_exchange(1, 2, Relaxed, Relaxed).is_ok() {
                    HAD.fetch_add(1, Relaxed);
                }
            }
        }
    }
}

/// What to keep, now being `now`: this session's pieces, and those of the ones before that it did not want, as much later as it was long.
fn kept(before: &Known, this: impl Iterator<Item = ((u64, u32), u32)>, now: u32) -> Known {
    let mut all: Known = before.iter().map(|(&piece, &ago)| (piece, ago.saturating_add(now))).collect();
    all.extend(this.map(|(piece, wanted)| (piece, now.saturating_sub(wanted))));
    if all.len() > KEEPS {
        let mut agos: Vec<u32> = all.values().copied().collect();
        let (_, &mut last, _) = agos.select_nth_unstable(KEEPS - 1);
        // (As many of those that are as old as the last as there is room for.)
        let mut room = KEEPS - agos.iter().filter(|ago| **ago < last).count();
        all.retain(|_, ago| {
            let fits = *ago < last || (*ago == last && room > 0);
            room -= usize::from(fits && *ago == last);
            fits
        });
    }
    all
}

/// The order they are read in.
fn order(known: &Known) -> Vec<(u64, u32)> {
    let mut all: Vec<(u32, u64, u32)> = known.iter().map(|(&(file, piece), ago)| (ago / GROUP, file, piece)).collect();
    all.sort_unstable();
    all.into_iter().map(|(_, file, piece)| (file, piece)).take(MOST).collect()
}

fn written(known: &Known) -> Vec<u8> {
    let mut bytes = MARK.to_vec();
    for (&(file, piece), &ago) in known {
        bytes.extend(file.to_le_bytes());
        bytes.extend(piece.to_le_bytes());
        bytes.extend(ago.to_le_bytes());
    }
    bytes
}

fn read_back(bytes: &[u8]) -> Option<Known> {
    let rest = bytes.strip_prefix(MARK)?;
    if rest.len() % 16 != 0 || rest.len() / 16 > KEEPS {
        return None;
    }
    let word = |four: &[u8]| u32::from_le_bytes([four[0], four[1], four[2], four[3]]);
    Some(rest.chunks_exact(16).map(|one| ((u64::from(word(&one[4..])) << 32 | u64::from(word(one)), word(&one[8..])), word(&one[12..]))).collect())
}

/// Before the game opens a file; what is known is kept in `folder`.
pub fn install(folder: &Path) {
    if !crate::switch::on_by_default("SHIRAZ_WARM_FILES") {
        tracing::info!("files read ahead: off (SHIRAZ_WARM_FILES)");
        return;
    }
    let (_, at) = (began(), folder.join("warm-files.bin"));
    ON.store(true, Relaxed);
    if let Err(e) = std::thread::Builder::new().name("shiraz warm files".into()).spawn(move || work(&at)) {
        ON.store(false, Relaxed);
        tracing::warn!("files read ahead: {e}");
    }
}

/// Windows' free memory, in bytes.
fn free_memory() -> u64 {
    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        size: u32,
        load: u32,
        /// The PC's memory, and how much of it is free; then the same of other kinds.
        all: u64,
        free: u64,
        others: [u64; 5],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(out: *mut Memory) -> i32;
    }
    let mut memory = Memory { size: size_of::<Memory>() as u32, ..Memory::default() };
    // SAFETY: a structure of the size it says.
    if unsafe { GlobalMemoryStatusEx(&mut memory) } == 0 { 0 } else { memory.free }
}

/// The file once more, for reads that wait for everybody else's.
fn for_later(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::AsRawHandle as _;
    const SHARE_ALL: u32 = 7;
    /// `FileIoPriorityHintInfo`, and its very low.
    const PRIORITY: i32 = 12;
    #[repr(C, align(8))]
    struct Hint(i32);
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetFileInformationByHandle(file: *mut std::ffi::c_void, what: i32, info: *const Hint, size: u32) -> i32;
    }
    let file = File::options().read(true).share_mode(SHARE_ALL).open(path)?;
    // SAFETY: an open file, and a structure of the size given.
    if unsafe { SetFileInformationByHandle(file.as_raw_handle(), PRIORITY, &Hint(0), size_of::<Hint>() as u32) } == 0 {
        // SAFETY: as above, with the size of what is in it alone.
        if unsafe { SetFileInformationByHandle(file.as_raw_handle(), PRIORITY, &Hint(0), 4) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(file)
}

fn save(at: &Path, before: &Known) {
    let now = second();
    let open: Vec<&'static Opened> = OPEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let this = open.iter().flat_map(|file| {
        let wanted = file.wanted.iter().enumerate().map(|(piece, wanted)| (piece, wanted.load(Relaxed)));
        wanted.filter(|w| w.1 != 0).map(|(piece, wanted)| ((file.key, piece as u32), wanted))
    });
    let known = kept(before, this, now);
    let new = at.with_extension("new");
    if let Err(e) = std::fs::write(&new, written(&known)).and_then(|()| std::fs::rename(&new, at)) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!("files read ahead: what was read cannot be kept: {e}");
        }
    }
}

fn work(at: &Path) {
    let before = std::fs::read(at).ok().and_then(|bytes| read_back(&bytes)).unwrap_or_default();
    let mut first = None;
    while first.is_none() {
        std::thread::sleep(Duration::from_millis(500));
        first = OPEN.lock().unwrap_or_else(PoisonError::into_inner).first().copied();
    }
    let seeks = first.and_then(|file| File::open(&file.path).ok()).and_then(|file| crate::drive::seek_penalty(&file));
    if seeks != Some(true) {
        ON.store(false, Relaxed);
        tracing::info!("files read ahead: not needed, the game is on no hard disk");
        return;
    }
    let free = free_memory();
    let mut next = if free >= BEGINS { order(&before) } else { Vec::new() };
    next.truncate(usize::try_from(free.saturating_sub(GOES_ON) / PIECE).unwrap_or(0));
    tracing::info!(
        known_mb = before.len(),
        to_read_mb = next.len(),
        free_memory_mb = free >> 20,
        "files read ahead: what the last sessions read comes into Windows' file cache while the game wants nothing of the drive (SHIRAZ_WARM_FILES)"
    );
    next.reverse();
    let mut files: HashMap<u64, Option<(&'static Opened, File)>> = HashMap::new();
    let (mut buffer, mut later) = (vec![0u8; PIECE as usize], Vec::new());
    let (mut done, mut skipped, mut reading, mut saved, mut told) = (0u32, 0u32, Duration::ZERO, Instant::now(), false);
    let mut waited = Instant::now();
    loop {
        if saved.elapsed() >= WRITTEN {
            saved = Instant::now();
            save(at, &before);
        }
        // (Those of files the game had not opened yet have their turn a little later.)
        if next.is_empty() && !later.is_empty() && waited.elapsed() >= Duration::from_secs(5) {
            waited = Instant::now();
            std::mem::swap(&mut next, &mut later);
            next.reverse();
        }
        let over = next.is_empty() && (later.is_empty() || began().elapsed() > Duration::from_secs(900));
        if over && !told && done > 0 && began().elapsed() > Duration::from_secs(300) {
            told = true;
            tell(done, skipped, reading);
        }
        if next.is_empty() {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        if crate::reads::quiet() < QUIET {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if done % 64 == 0 && free_memory() < GOES_ON {
            tracing::info!("files read ahead: no more, the PC's memory is wanted elsewhere");
            (next, later) = (Vec::new(), Vec::new());
            continue;
        }
        let Some((key, piece)) = next.pop() else { continue };
        let file = match files.entry(key) {
            std::collections::hash_map::Entry::Occupied(file) => file.into_mut(),
            std::collections::hash_map::Entry::Vacant(place) => {
                let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner).iter().copied().find(|file| file.key == key);
                let Some(open) = open else {
                    later.push((key, piece));
                    continue;
                };
                let file = for_later(&open.path).inspect_err(|e| tracing::warn!("files read ahead: one cannot be: {e}")).ok();
                place.insert(file.map(|file| (open, file)))
            }
        };
        let Some((open, file)) = file else { continue };
        let Some(wanted) = open.wanted.get(piece as usize) else { continue };
        if wanted.load(Relaxed) != 0 {
            skipped += 1;
            continue;
        }
        let from = Instant::now();
        use std::os::windows::fs::FileExt as _;
        if file.seek_read(&mut buffer, u64::from(piece) * PIECE).is_ok() {
            open.ahead[piece as usize].store(1, Relaxed);
            done += 1;
        }
        reading += from.elapsed();
        if done == 1024 || done == 4096 {
            tell(done, skipped, reading);
        }
    }
}

fn tell(done: u32, skipped: u32, reading: Duration) {
    tracing::info!(
        ahead_mb = done,
        in_seconds = reading.as_secs(),
        already_wanted_mb = skipped,
        game_wanted_mb = FIRST.load(Relaxed),
        of_it_there_already_mb = HAD.load(Relaxed),
        "files read ahead: so far"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_goes_first_and_in_the_order_it_lies_in() {
        let known = Known::from([((1, 9), 10), ((1, 3), 100), ((2, 1), 50), ((1, 1), 130), ((1, 2), 5000)]);
        assert_eq!(order(&known), [(1, 3), (1, 9), (2, 1), (1, 1), (1, 2)]);
    }

    #[test]
    fn what_a_session_did_not_want_gets_older() {
        let before = Known::from([((1, 1), 10), ((1, 2), 20)]);
        let now = kept(&before, [((1, 2), 590), ((1, 3), 5)].into_iter(), 600);
        assert_eq!(now, Known::from([((1, 1), 610), ((1, 2), 10), ((1, 3), 595)]));
    }

    #[test]
    fn the_oldest_make_room() {
        let before: Known = (0..KEEPS as u32).map(|piece| ((1, piece), 40)).collect();
        let now = kept(&before, (0..100).map(|piece| ((2, piece), 1)), 2);
        assert_eq!((now.len(), now.keys().filter(|k| k.0 == 2).count()), (KEEPS, 100));
    }

    #[test]
    fn it_is_read_back_as_it_was_written_and_nothing_else_is() {
        let known = Known::from([((u64::MAX - 5, 9), 10), ((7, 0), u32::MAX)]);
        let bytes = written(&known);
        assert_eq!(read_back(&bytes), Some(known));
        assert_eq!((read_back(&bytes[..bytes.len() - 1]), read_back(b"something"), read_back(b"")), (None, None, None));
        assert_eq!(read_back(MARK), Some(Known::new()));
    }

    #[test]
    fn a_file_is_known_by_its_path_and_size() {
        assert_eq!(key(r"\\?\E:\Games\a.rpf", 5), key("e:/games/A.rpf", 5));
        assert_ne!(key(r"E:\a.rpf", 5), key(r"E:\a.rpf", 6));
    }

    #[test]
    fn windows_answers() {
        assert!(free_memory() > 0);
        let at = std::env::temp_dir().join(format!("shiraz-warm-{}.bin", std::process::id()));
        std::fs::write(&at, [7; 64]).unwrap();
        let file = for_later(&at).expect("the hint is taken");
        use std::os::windows::fs::FileExt as _;
        let mut bytes = [0; 64];
        assert_eq!((file.seek_read(&mut bytes, 0).unwrap(), bytes), (64, [7; 64]));
        drop(file);
        std::fs::remove_file(at).unwrap();
    }
}
