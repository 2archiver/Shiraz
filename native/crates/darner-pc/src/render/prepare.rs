//! Everything compiled before play (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! What the driver makes of a pipeline is of use to that driver alone. So in a first start, with a new driver or with new programs, the game would
//! stand still at every first sight of something, for hours of play. As other games of the PC do, the start then has everything compiled that the
//! engine is known to create, and shows how far that is ([`waiting`]). Whoever does not want to wait goes on at once, and the next start goes on where
//! this one stopped.
//!
//! A process of its own does it ([`compile_everything`]), so that what the compiler takes and leaves behind is not the game's. It is this program once
//! more, from the same place: half of what is compiled Windows keeps for the program's path alone ([`driver`]), and says nowhere for what, so that is written
//! down here ([`Finished`]). The two processes share a [`Sheet`].
//!
//! Where there is no list of what the engine creates, what a program alone makes is compiled ([`alone`]): that is known from the pack.
//!
//! Shiraz 3.9: play waits only for what play uses ([`super::used`]), a few thousand of the 115,000: all of them took an i7-10750H more than an hour.
//! Where little is known of that (a first start on a PC the Default renderer never ran on), the step goes on with the others for a while ([`FIRST`]).
//! What is left is made while the game loads and shows its menus ([`beside_the_game`]), by such a process, too, and in play nothing.
//!
//! Whether something is missing takes two seconds to find out. So once nothing is, that is written down with all it depends on ([`Ready`]).
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Deref;
use std::os::windows::{io::AsRawHandle, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetCurrentThread, IDLE_PRIORITY_CLASS, OpenProcess, PROCESS_SYNCHRONIZE, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END, THREAD_PRIORITY_LOWEST, WaitForSingleObject,
};

use super::ahead::{Wanted, in_order};
use super::broken::{self, InHand};
use super::compiled::{self, NAMELESS, Name};
use super::desc::{Pipeline, Stage};
use super::driver::Place;
use super::filling::{self, Memory};
use super::finished::Finished;
use super::pack::Pack;
use super::pipelines::{Missing, Pipelines};
use super::start::{Places, broken as known_broken, folder, kept, known};
use super::used::{self, Used};
use super::{ahead, card, created, driver, frames, trial};
use crate::panels::waiting::{self, Wish};
use crate::system::{gone, log_beside, roomy};

/// So many threads do it (1: all of the processor's but two), and then the process ends.
const COMPILES: &str = "DARNER_PC_RENDER_COMPILE";
/// `0`: the start does not look whether something is missing. `later: <why>`: nor does it, for darner.exe did just before; the starts after it that
/// the menu makes have that too, but for one that is to look ([`begins_again`]).
const LOOKS: &str = "DARNER_PC_RENDER_PREPARE";
/// For the process that compiles: handles of the sheet and of the game's process.
const SHARED: &str = "HUSTLER_SHARED";

/// Shiraz: `1`: every pipeline the engine is known to create is made before play, however long that takes (as Shiraz 3.8 did).
const ALL: &str = "SHIRAZ_PREPARE_ALL";
/// Shiraz: `0`: what play has not used yet is not made beside the loading game ([`beside_the_game`]).
const REST_BESIDE: &str = "SHIRAZ_PREPARE_REST";
/// For the process that compiles: it is beside the game, which has the files open.
const BESIDE: &str = "SHIRAZ_PREPARE_BESIDE";
/// What that process makes goes there, in the folder of the others, until the next start takes it in ([`compiled::join`]).
const BESIDE_FOLDER: &str = "beside";
/// So many that a run drew with on this PC, of either renderer, are what play uses. With fewer of them known the step goes on with the others until
/// so long after its beginning.
const ENOUGH: usize = 1000;
const FIRST: Duration = Duration::from_secs(600);
/// How long the process beside the game has to end what it is at, once the world is there.
const AWAY: Duration = Duration::from_secs(3);

/// With less to do than this there is no window: it would be gone before anybody had read it. (See [`Far::work`]; here that is four seconds.)
const SEEN: u32 = 60_000;
/// Nor when it takes no longer than this. (On a slow drive it may take longer only to find out what is missing.)
const LONG: Duration = Duration::from_secs(6);
/// Until it says how much there is to do, the other process gives a sign of life within this time, or it is taken for one that hangs.
const SILENT: Duration = Duration::from_secs(120);
/// What a pipeline costs whose programs the driver has just had, as [`Pipelines::work`] counts.
const AGAIN: u32 = 3;
/// And one of which the first half is kept: so many times less than the whole.
const REST: u32 = 6;
/// How often each process looks at what the other says, and how often the log says how far it is.
const LOOK: Duration = Duration::from_millis(50);
const SAID: Duration = Duration::from_secs(60);
/// How long the other process has to end what it has begun when nobody wants to wait any more. (A few pipelines take the driver seconds.)
const PATIENCE: Duration = Duration::from_secs(12);
/// How long the driver's own threads are waited for at the end.
const BETTERED: Duration = Duration::from_secs(30);
/// The same behind a pipeline that is made alone because it may be the one the driver crashes on.
const CALM: Duration = Duration::from_secs(5);
/// When so many could not be written, there is no room on the disk, and the rest would be compiled for nothing.
const LOST: u64 = 64;

// ---- Whether there is anything to do -----------------------------------------------------------------------------------------------------

/// What says that nothing is missing: for which card, driver and Direct3D, programs and lists that was so.
struct Ready {
    folder: PathBuf,
    /// One for each path the program is started from ([`Place`]).
    file: PathBuf,
    of: Name,
}

impl Ready {
    /// (2 did not know which pipelines fade in a first start, 4 not all of them: [`super::ahead::in_order`]. 3 was also said where Windows kept nothing: [`super::finished`].)
    const TAG: &[u8; 8] = b"HPCDONE5";
    /// Shiraz: only what play uses is there.
    const USED: &[u8; 8] = b"SHZUSED1";

    /// `head`: names the card and what belongs to it ([`compiled::card`]). `files`: a file that is another one has another length or time.
    fn new(folder: &Path, program: &Path, head: &[u8], files: &[PathBuf]) -> Ready {
        let program = compiled::name(NAMELESS, program.to_string_lossy().to_lowercase().as_bytes());
        let of = files.iter().fold(compiled::name(NAMELESS, head), |of, file| {
            let is = std::fs::metadata(file).ok();
            let time = is.as_ref().and_then(|m| m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
            compiled::name(compiled::name(of, &is.map_or(u64::MAX, |m| m.len()).to_le_bytes()), &time.to_le_bytes())
        });
        let of = super::kin::word(of);
        // (Other programs in a shorter form: their pipelines are others, and are made before play and not in it.)
        let of = match super::shorter::named() {
            NAMELESS => of,
            named => compiled::name(of, &named.to_le_bytes()),
        };
        Ready { folder: folder.to_owned(), file: folder.join(format!("ready-{:016x}.bin", program as u64)), of }
    }

    /// How long the list of what is kept is now.
    fn kept(&self) -> u64 {
        std::fs::metadata(self.folder.join(compiled::LIST)).map_or(0, |m| m.len())
    }

    /// (Somebody may have deleted what is kept: then the list is shorter than it was, or Windows' file is another one.)
    #[cfg(test)]
    fn is(&self) -> bool {
        self.place().is_some()
    }

    /// If nothing play waits for is missing: where the finished half is (without a name: nobody knows), and what is there.
    fn place(&self) -> Option<(Place, Made)> {
        let have = std::fs::read(&self.file).unwrap_or_default();
        let made = if have.starts_with(Self::USED) { Made::Used } else { Made::All };
        let have = have.strip_prefix(Self::TAG).or(have.strip_prefix(Self::USED)).and_then(|have| have.strip_prefix(&self.of.to_le_bytes()));
        let ([len, since, bytes], name) = have.and_then(|have| have.split_first_chunk::<24>()).map(|(numbers, name)| {
            let [len, made, bytes] = [0, 8, 16].map(|at| u64::from_le_bytes(numbers[at..at + 8].try_into().expect("eight bytes")));
            ([len, made, bytes], String::from_utf8_lossy(name).into_owned())
        })?;
        let place = Place { name, made: since, bytes };
        (len > 0 && self.kept() >= len && (place.name.is_empty() || place.is_there())).then_some((place, made))
    }

    /// `place`: where Windows keeps its half, if that is known. `what` is there now.
    fn say(&self, place: Option<&Place>, what: Made) -> std::io::Result<()> {
        let tag = if what == Made::All { Self::TAG } else { Self::USED };
        let (name, made, bytes) = place.map_or(("", 0, 0), |p| (&*p.name, p.made, p.bytes));
        let numbers = [self.kept(), made, bytes].map(u64::to_le_bytes).concat();
        std::fs::write(&self.file, [&tag[..], &self.of.to_le_bytes(), &numbers, name.as_bytes()].concat())
    }

    fn no_longer(&self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

/// For a start the player asked for in the menu: `look`: whether everything is there is looked at again; `clear`: and nothing of what was compiled
/// for this card stays.
pub(crate) const ANEW: &str = "DARNER_PC_RENDER_AGAIN";

/// Does what [`ANEW`] says, once: the starts after this one have it no more. Nobody else is at the files yet.
pub(crate) fn begins_again(places: &Places) {
    let Ok(what) = std::env::var(ANEW) else { return };
    // SAFETY: the start's thread; nobody of ours reads the environment beside it yet.
    unsafe { std::env::remove_var(ANEW) };
    let (Some(folder), what @ ("look" | "clear")) = (folder(places), what.trim()) else { return };
    if std::env::var(LOOKS).is_ok_and(|v| not_now(&v).is_some()) {
        // SAFETY: as above.
        unsafe { std::env::remove_var(LOOKS) };
    }
    // (What darner.exe wrote down of it beside this program: if the player waits for nothing now, its next start has to look, too.)
    if let Some(note) = std::env::current_exe().ok().and_then(|own| Some(own.parent()?.join(DONE))) {
        let _ = std::fs::remove_file(note);
    }
    match gone_from(&folder, what == "clear") {
        Ok(n) => tracing::info!("PC renderer: the player wants the pipelines looked at again ({what}): {n} files are gone from {}", folder.display()),
        Err(why) => tracing::warn!("PC renderer: {}: {why}; what is kept stays", folder.display()),
    }
}

/// `apps/darner`'s note that everything is made (its `native/prepare.rs` has the same name).
const DONE: &str = "prepared.txt";

/// Why darner.exe, which has just looked, wants no other look in this start.
fn not_now(asked: &str) -> Option<&str> {
    asked.trim().strip_prefix("later:").map(str::trim)
}

/// Removes what says that nothing is missing, and with `all` what was compiled, the names of what is finished and of what the driver crashes on. The lists
/// of what to compile stay.
fn gone_from(folder: &Path, all: bool) -> std::io::Result<usize> {
    let ours = |name: &str| {
        let numbered = |of: &str| name.starts_with(of) && name.ends_with(".bin");
        numbered("ready-") || all && (numbered("finished-") || [compiled::CODE, compiled::LIST, broken::FILE].contains(&name))
    };
    if all && folder.join(BESIDE_FOLDER).is_dir() {
        std::fs::remove_dir_all(folder.join(BESIDE_FOLDER))?;
    }
    let mut n = 0;
    for file in std::fs::read_dir(folder)?.flatten().filter(|file| file.file_name().to_str().is_some_and(ours)) {
        std::fs::remove_file(file.path())?;
        n += 1;
    }
    Ok(n)
}

/// How many threads compile before play; nought: all but two.
static THREADS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn set_threads(n: u32) {
    THREADS.store(n, Relaxed);
}

/// How much is compiled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Made {
    /// Some of what play waits for is missing.
    #[default]
    Some,
    /// What play uses, as far as that is known.
    Used,
    /// Everything the engine is known to create.
    All,
}

// ---- What the two processes tell each other ----------------------------------------------------------------------------------------------

/// How far it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Far {
    /// So many of those the engine creates have been looked at, to find out what is missing.
    looked: u32,
    /// So many pipelines have to be compiled, and so many of them are.
    missing: u32,
    made: u32,
    /// The same by what they cost ([`Pipelines::work`]): half of them take the driver a few seconds, and one alone may take it fifteen.
    work: u32,
    done: u32,
    /// Shiraz: it goes on for so many seconds more at the most; nought: for as long as it takes.
    most: u32,
}

/// (Noughts at first.)
#[repr(C)]
struct Sheet {
    /// [`Far`], in its order.
    far: [AtomicU32; 6],
    /// The game wants to begin now.
    stop: AtomicU32,
    /// [`Made`], as a number.
    whole: AtomicU32,
    /// The files the driver and Windows keep something of it in: so many bytes, a line for each.
    len: AtomicU32,
    text: [AtomicU8; 16 << 10],
    /// So many pipelines were found that the driver's compiler crashes on, by all processes that had this sheet.
    listed: AtomicU32,
    /// What each thread compiles. It is read by the next process when this one crashed.
    hand: InHand,
}
/// (`apps/darner` has the same number.)
const _: () = assert!(size_of::<Sheet>() == 31_784);

impl Sheet {
    fn is(&self, far: Far) {
        let Far { looked, missing, made, work, done, most } = far;
        self.far.iter().zip([looked, missing, made, work, done, most]).for_each(|(to, n)| to.store(n, Release));
    }

    fn far(&self) -> Far {
        let [looked, missing, made, work, done, most] = std::array::from_fn(|i| self.far[i].load(Acquire));
        Far { looked, missing, made, work, done, most }
    }

    fn came(&self) -> Made {
        [Made::Some, Made::Used, Made::All][self.whole.load(Acquire).min(2) as usize]
    }

    /// (As many of them as there is room for.)
    fn write(&self, names: &[String]) {
        let mut len = 0;
        for name in names.iter().map(|n| format!("{n}\n")) {
            let Some(room) = self.text.get(len..len + name.len()) else { break };
            room.iter().zip(name.bytes()).for_each(|(to, byte)| to.store(byte, Relaxed));
            len += name.len();
        }
        self.len.store(len as u32, Release);
    }

    fn names(&self) -> Vec<String> {
        let len = (self.len.load(Acquire) as usize).min(self.text.len());
        let text: Vec<u8> = self.text[..len].iter().map(|b| b.load(Relaxed)).collect();
        String::from_utf8_lossy(&text).lines().map(str::to_owned).collect()
    }
}

/// A handle that goes with its owner.
struct Owned(HANDLE);
// SAFETY: a number for something of Windows' that any thread may use.
unsafe impl Send for Owned {}
// SAFETY: as above.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: ours, once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Owned {
    /// Its number, for a process that inherits it.
    fn number(&self) -> usize {
        self.0.0 as usize
    }
}

/// The sheet in this process, for as long as this lives.
struct Shared {
    memory: Owned,
    at: *const Sheet,
}
// SAFETY: a view of memory that is all atomics.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

impl Shared {
    /// A new one. A process started from here on can have it, too.
    fn new() -> Result<Shared, String> {
        let inherited = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
        // SAFETY: a plain creation: memory without a file or a name.
        let memory = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&inherited), PAGE_READWRITE, 0, size_of::<Sheet>() as u32, None) };
        Self::of(Owned(memory.map_err(|e| format!("memory for two processes: {e}"))?))
    }

    fn of(memory: Owned) -> Result<Shared, String> {
        // SAFETY: a view of all of it.
        let at = unsafe { MapViewOfFile(memory.0, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size_of::<Sheet>()) }.Value;
        if at.is_null() {
            return Err(format!("memory of two processes: {}", windows::core::Error::from_thread()));
        }
        Ok(Shared { memory, at: at.cast() })
    }
}

impl Deref for Shared {
    type Target = Sheet;

    fn deref(&self) -> &Sheet {
        // SAFETY: a view as large as a sheet, there as long as this; whatever its bytes are, they are one.
        unsafe { &*self.at }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: the view made in `of`, once.
        let _ = unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.at.cast_mut().cast() }) };
    }
}

// ---- The game's side ---------------------------------------------------------------------------------------------------------------------

/// Before the game begins: has everything compiled that is missing for this card, its driver and these programs. Whatever comes of it, the game can
/// begin behind this; what is not kept is compiled when it is first drawn with.
/// Says what is.
pub(super) fn before_play(device: &ID3D12Device, places: &Places) -> Made {
    everything_before(device, places, None).unwrap_or_else(|why| {
        tracing::warn!(why, "PC renderer: pipelines are not compiled before play");
        Made::Some
    })
}

/// Shiraz 3.7: the launcher's Prepare Shaders. The game's PC program does what it does before play, with no window and no game behind it, and writes
/// how far it is into the file `SHIRAZ_PREPARE_ONLY` names (`done work made missing seconds-left`, a line, written anew each time), for
/// `shiraz-native-start prepare` to say. Its end: 0 play has what it waits for, 3 not all of it (stopped), 1 it could not be done.
const PREPARE_ONLY: &str = "SHIRAZ_PREPARE_ONLY";

/// Where the launcher wants to hear how far the preparing is, if this process is only for that.
pub fn prepare_only() -> Option<PathBuf> {
    std::env::var_os(PREPARE_ONLY).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The launcher's Prepare Shaders ([`PREPARE_ONLY`]): its end code.
pub fn prepare_for_the_launcher(places: &Places, report: &Path) -> i32 {
    let Some(card::Card { device, .. }) = card::get() else {
        tracing::warn!("PC renderer: there is no device to prepare for");
        return 1;
    };
    let device = device.clone();
    match everything_before(&device, places, Some(report)) {
        Ok(Made::Some) => 3,
        Ok(_) => 0,
        Err(why) => {
            tracing::warn!(why, "PC renderer: pipelines are not compiled");
            1
        }
    }
}

/// Has everything compiled that play waits for; with `report`, for the launcher, without a window. What is compiled now.
fn everything_before(device: &ID3D12Device, places: &Places, report: Option<&Path>) -> Result<Made, String> {
    // Shiraz 3.7: in play too, how far it is goes to the launcher (a line of this program's output, as `shiraz-native-start` says it in Prepare
    // Shaders), not into a window of its own: what a player sees before the game is in Shiraz's launcher.
    let said = std::cell::Cell::new(None::<Instant>);
    let tell = |far: Far, left: Option<Duration>| {
        let left = left.map_or(-1, |l| l.as_secs() as i64);
        let line = format!("{} {} {} {} {left}", far.done, far.work, far.made, far.missing);
        if let Some(report) = report {
            let _ = std::fs::write(report, format!("{line}\n"));
        } else if far.done >= far.work || said.get().is_none_or(|then| then.elapsed() >= Duration::from_millis(500)) {
            said.set(Some(Instant::now()));
            use std::io::Write as _;
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "shiraz-native pipelines {line}");
            let _ = out.flush();
        }
    };
    let Some(folder) = folder(places) else { return Err("nothing is kept (DARNER_PC_RENDER_KEEP=0)".into()) };
    // (Why there is no card to name is said where what is kept is opened.)
    let head = compiled::card(device).map_err(|why| format!("no card to name: {why}"))?;
    match compiled::join(&folder, &folder.join(BESIDE_FOLDER), head) {
        Ok(0) => {}
        Ok(n) => tracing::info!("PC renderer: {n} pipelines that were made while the game loaded the last time are taken in"),
        Err(why) => tracing::warn!("PC renderer: what was made while the game loaded the last time is left where it is: {why}"),
    }
    let asked = std::env::var(LOOKS).unwrap_or_default();
    if report.is_none() && asked.trim() == "0" {
        tracing::info!("PC renderer: whether pipelines are missing is not looked at before play ({LOOKS}=0)");
        return Ok(Made::Some);
    }
    if let Some(why) = not_now(&asked).filter(|_| report.is_none()) {
        tracing::info!("PC renderer: pipelines that are missing are not made before play: {why}");
        return Ok(Made::Some);
    }
    let program = std::env::current_exe().map_err(|e| format!("this program: {e}"))?;
    let ready = Ready::new(&folder, &program, &head, &depends(places));
    // (With `SHIRAZ_PREPARE_ALL=1` what play uses is not enough.)
    if let Some((place, made)) = ready.place().filter(|(_, made)| *made == Made::All || !makes_all()) {
        if report.is_none() {
            reads_ahead(place);
        }
        let what = if made == Made::All { "every pipeline" } else { "every pipeline that play is known to use" };
        tracing::info!("PC renderer: {what} is compiled already for this card, driver and programs");
        tell(Far { work: 1, done: 1, ..Far::default() }, Some(Duration::ZERO));
        return Ok(made);
    }
    if !roomy(&folder) {
        return Err(format!("there is too little room for them in {}", folder.display()));
    }
    ready.no_longer();
    let (began, mut speed) = (Instant::now(), Speed::default());
    let (mut tried, mut shown, mut said, mut last) = (false, false, false, Far::default());
    let mut look = |far: Far| {
        last = far;
        // (No window of its own: the launcher shows how far it is.)
        tell(far, far.at_most(speed.left(Instant::now(), far)));
        let _ = (&mut tried, SEEN, LONG);
        if !said && far.missing > 0 {
            said = true;
            let n = far.missing;
            tracing::info!("PC renderer: {n} of the engine's pipelines that are made before play are not finished for this driver, these programs and this place");
        }
        if !shown {
            return true;
        }
        waiting::at(far.done as f32 / far.work.max(1) as f32, speed.left(Instant::now(), far));
        let wish = waiting::wish();
        // (What the other process has begun may take some more seconds.)
        match wish {
            Wish::Wait => {}
            Wish::GoOn => {
                tracing::info!("PC renderer: the player pressed Play now at {:.0} % of the pipelines' work: play goes on while they are missing", far.done as f64 * 100.0 / far.work.max(1) as f64);
                waiting::begins()
            }
            Wish::End => waiting::over(),
        }
        wish == Wish::Wait
    };
    let mut other = Command::new(&program);
    // (`1` is what the other process calls all but two.)
    let threads = match THREADS.load(Relaxed) {
        0 => "1".to_owned(),
        1 => "one".to_owned(),
        n => n.to_string(),
    };
    other.env(COMPILES, threads).envs(card::chosen().map(|which| (card::CHOSEN_BY, which)));
    let came = by_another(other, false, &mut look);
    let whole = came.as_ref().map_or(Made::Some, |came| came.0);
    let (Far { looked, missing, made, work, done, .. }, minutes) = (last, began.elapsed().as_secs_f64() / 60.0);
    match came {
        Ok((what @ (Made::Used | Made::All), names)) => {
            let all = if what == Made::All { "everything" } else { "what play is known to use" };
            tracing::info!("PC renderer: {all} is compiled before play: {made} pipelines, {minutes:.1} minutes");
            let place = Place::among(&names);
            if let Err(why) = ready.say(place.as_ref(), what) {
                tracing::warn!("PC renderer: {}: {why}; the next start looks again", folder.display());
            }
            // (Compiling wrote many times what Windows keeps in memory: what came first is on the drive alone by now.)
            // (Only where the game follows: not in the launcher's Prepare Shaders.)
            place.into_iter().filter(|_| report.is_none()).for_each(reads_ahead);
        }
        Ok(_) if missing == 0 => {
            tracing::info!("PC renderer: {looked} pipelines were looked at in {minutes:.1} minutes, and nobody waited for the rest; the next start looks again");
        }
        Ok(_) => {
            let part = f64::from(done) / f64::from(work.max(1)) * 100.0;
            tracing::info!(
                "PC renderer: {made} of {missing} pipelines ({part:.0} % of the work) are compiled before play, {minutes:.1} minutes; the next start goes \
                 on there"
            );
        }
        Err(why) => return Err(why),
    }
    if report.is_some() {
        tell(last, if whole == Made::Some { None } else { Some(Duration::ZERO) });
        return Ok(whole);
    }
    if shown && waiting::wish() == Wish::End {
        tracing::info!("the player closed the window before the game had begun");
        gone(0);
    }
    // (It goes when the game's own window is there.)
    waiting::begins();
    Ok(whole)
}

impl Far {
    /// How long the rest takes, if it takes `left` at this speed: no longer than it goes on.
    fn at_most(self, left: Option<Duration>) -> Option<Duration> {
        let most = (self.most > 0).then(|| Duration::from_secs(self.most.into()));
        match (left, most) {
            (Some(left), Some(most)) => Some(left.min(most)),
            (left, most) => left.or(most),
        }
    }
}

fn makes_all() -> bool {
    std::env::var(ALL).is_ok_and(|v| v.trim() == "1")
}

/// Shiraz: what play has not used yet is made while the game loads and shows its menus, those of compute first, which one draws longest on: by a process
/// of its own on a few threads that take only what nobody else wants of the processor. With the first picture of the world it ends (in play the driver's
/// and Windows' locks would hold up draws, and a laptop's processor would heat its card). Its files are its own, for the game has the others open; the
/// next start takes them in. Behind what the game itself makes when it starts. Whether it was so.
pub(super) fn beside_the_game(device: &ID3D12Device, places: &Places) -> bool {
    if std::env::var(REST_BESIDE).is_ok_and(|v| v.trim() == "0") || super::receipt::on() || frames::world_drawn() {
        return false;
    }
    let Some(folder) = folder(places).filter(|folder| roomy(folder)) else { return false };
    let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
    let Some(threads) = Memory::now().and_then(|m| threads_beside(m.free, m.promise, processors)) else {
        tracing::info!("PC renderer: what play has not used yet is not made beside the game: too little memory is free");
        return false;
    };
    let Ok(program) = std::env::current_exe() else { return false };
    let mut other = Command::new(&program);
    other.env(COMPILES, if threads == 1 { "one".into() } else { threads.to_string() }).env(BESIDE, "1");
    other.envs(card::chosen().map(|which| (card::CHOSEN_BY, which)));
    let (began, mut last) = (Instant::now(), Far::default());
    let came = by_another(other, true, &mut |far| {
        last = far;
        // (The game has loaded by and by, and what is left is for it.)
        !frames::world_drawn() && Memory::now().is_none_or(|m| m.free > 2 << 30 && m.promise > 4 << 30)
    });
    let seconds = began.elapsed().as_secs_f64();
    match came {
        Ok((Made::All, names)) => {
            tracing::info!("PC renderer: every pipeline is compiled now: the last {} were made while the game loaded", last.made);
            let said = compiled::card(device).map(|head| Ready::new(&folder, &program, &head, &depends(places)).say(Place::among(&names).as_ref(), Made::All));
            if !matches!(said, Ok(Ok(()))) {
                tracing::warn!("PC renderer: that nothing is missing could not be written down");
            }
        }
        Ok(_) => tracing::info!(
            "PC renderer: while the game loaded, {} of {} pipelines that play has not used yet were made in {seconds:.0} s on {threads} threads; the next start takes them in",
            last.made,
            last.missing
        ),
        Err(why) => {
            tracing::warn!(why, "PC renderer: what play has not used yet is not made beside the game");
            return false;
        }
    }
    true
}

/// On how many threads that is made with so much memory free, by itself and with the page file. Such a process takes a gigabyte on several, a third of
/// that on one, and the game has yet to load. (Shiraz: a player's PC with 16 GB had less than six free both times, so nothing was made there: 193 of them were
/// compiled in the middle of 33 minutes of play, 4.1.)
fn threads_beside(free: u64, promise: u64, processors: usize) -> Option<usize> {
    const GIB: u64 = 1 << 30;
    if free >= 6 * GIB && promise >= 10 * GIB {
        Some((processors / 4).max(1))
    } else {
        (free >= 4 * GIB && promise >= 8 * GIB).then_some(1)
    }
}

#[cfg(test)]
#[test]
fn a_pc_with_16_gb_makes_some_on_one_thread() {
    const GIB: u64 = 1 << 30;
    assert_eq!(threads_beside(20 * GIB, 30 * GIB, 16), Some(4));
    assert_eq!(threads_beside(5 * GIB, 15 * GIB, 16), Some(1));
    assert_eq!([threads_beside(3 * GIB, 15 * GIB, 16), threads_beside(8 * GIB, 7 * GIB, 16)], [None, None]);
    assert_eq!(threads_beside(20 * GIB, 30 * GIB, 2), Some(1));
}

/// `0`: the finished programs are read from the drive one by one, as draws want them.
const READS: &str = "DARNER_PC_RENDER_READ_FINISHED";

/// Has Windows keep the finished programs in memory if there is room beside everything else: a draw that wants one no run drew with before waits for the
/// drive otherwise.
fn reads_ahead(place: Place) {
    if place.name.is_empty() || std::env::var(READS).is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let read = move || {
        // (Shiraz: not in the background mode this had: what such a thread reads is the first that Windows takes from memory again.)
        // SAFETY: this thread, until it ends.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
        let began = Instant::now();
        match place.read_ahead() {
            Ok(Some(bytes)) => {
                tracing::info!("PC renderer: the finished programs' {} MiB are read ahead, in {:.0} ms", bytes >> 20, began.elapsed().as_secs_f64() * 1000.0);
                place.stay_near(&mut |time| {
                    std::thread::sleep(time);
                    true
                });
            }
            Ok(None) => tracing::info!("PC renderer: the finished programs are not read ahead: the PC has too little free memory for that"),
            Err(why) => tracing::info!("PC renderer: the finished programs are not read ahead: {why}"),
        }
    };
    let _ = std::thread::Builder::new().name("pc-reads-programs".into()).spawn(read);
}

/// What the names of kept pipelines come from: the programs, and the lists that do not grow while the game runs. (This PC's own is looked at beside
/// the game: [`Programs::keep`](super::programs::Programs::keep).)
fn depends(places: &Places) -> Vec<PathBuf> {
    let own = own_list(places);
    // (Named only where it is: nobody without mods looks through everything again for it.)
    let more = Some(places.more()).filter(|more| more.is_file());
    // (Shiraz: what the Default renderer drew with: a run of it that drew with more has that made, too.)
    let more = more.into_iter().chain(used::lists(&places.pipelines));
    std::iter::once(places.programs.clone()).chain(more).chain(known(places).into_iter().filter(|list| *list != own)).collect()
}

/// This PC's own list ([`super::met`]).
pub(super) fn own_list(places: &Places) -> PathBuf {
    places.pipelines.join("pc").join(super::met::PIPELINES)
}

/// The processes that compile, one after another: when one crashes, the next goes on, and how far they are counts for all of them together.
#[derive(Default)]
struct Runs {
    crashes: u32,
    /// So many of them one after another that made nothing and found nothing out.
    idle: u32,
    listed: u32,
    /// What those that crashed had made, and the same by what it costs.
    made: u32,
    done: u32,
    shown: Far,
}

impl Runs {
    /// With more crashes than this it is the driver or the PC, and not some pipelines.
    const MOST: u32 = 30;
    const IDLE: u32 = 3;

    /// How far all of them are, when this one is so far. `over`: it has ended, and not because somebody wanted that.
    fn far(&mut self, now: Far, over: bool) -> Far {
        let Far { looked, missing, made, work, done, most } = now;
        // (While another one looks for what is missing, it stays as it was.)
        if self.crashes == 0 || missing > 0 || over && looked > 0 {
            self.shown = Far { looked, missing: self.made + missing, made: self.made + made, work: self.done + work, done: self.done + done, most };
        }
        self.shown
    }

    /// One crashed that was so far; `listed` pipelines were found to be the cause by now. Whether to start another.
    fn again(&mut self, now: Far, listed: u32) -> bool {
        self.crashes += 1;
        self.idle = if now.made > 0 || listed > self.listed { 0 } else { self.idle + 1 };
        (self.listed, self.made, self.done) = (listed, self.made + now.made, self.done + now.done);
        self.crashes < Self::MOST && self.idle < Self::IDLE
    }
}

/// Whether a process that ended so crashed: Windows ended it for an error (0xc...). One that was ended from outside, or ended itself, has another code;
/// a console that was closed and a session that ends have these three.
fn crashed(ended: ExitStatus) -> bool {
    const FROM_OUTSIDE: [u32; 3] = [0xc000_013a, 0xc000_0142, 0xc000_026b];
    ended.code().is_some_and(|code| code as u32 >> 30 == 3 && !FROM_OUTSIDE.contains(&(code as u32)))
}

/// The compiler ends with its parent even if it is blocked inside the driver. (Mandy 834af9090.)
fn compiler_job() -> windows::core::Result<Owned> {
    // SAFETY: this unnamed job has a non-inheritable handle.
    let job = Owned(unsafe { CreateJobObjectW(None, None)? });
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the live job and the information structure match the requested class.
    unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32)? };
    Ok(job)
}

fn assign_compiler(job: &Owned, child: &Child) -> windows::core::Result<()> {
    // SAFETY: both handles stay live for the call.
    unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())) }
}

/// Has another process compile ([`compile_everything`]), and one more when that crashes ([`Runs`]). `look` gets how far it is, again and again, and says
/// whether to go on. Then what is finished, and the files the driver and Windows have of it. `beside`: the game runs beside it.
fn by_another(mut other: Command, beside: bool, look: &mut dyn FnMut(Far) -> bool) -> Result<(Made, Vec<String>), String> {
    let sheet = Shared::new()?;
    // SAFETY: a handle of this process that says no more than whether it still runs; one started from here on can have it.
    let own = Owned(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, true, std::process::id()) }.map_err(|e| format!("a handle of this process: {e}"))?);
    other.env(SHARED, format!("{},{}", sheet.memory.number(), own.number())).creation_flags(if beside { IDLE_PRIORITY_CLASS.0 } else { BELOW_NORMAL_PRIORITY_CLASS.0 });
    let patience = if beside { AWAY } else { PATIENCE };
    let job = compiler_job().inspect_err(|why| tracing::warn!("PC renderer: the process that compiles may outlive the game: {why}")).ok();
    let mut start = move || {
        match log_beside("pipelines") {
            Some(log) => other.env("SHIRAZ_NATIVE_LOG_FILE", log),
            None => other.env_remove("SHIRAZ_NATIVE_LOG_FILE"),
        };
        let child = other.spawn().map_err(|e| format!("another process: {e}"))?;
        if let Some(job) = &job
            && let Err(why) = assign_compiler(job, &child)
        {
            tracing::warn!("PC renderer: the process that compiles may outlive the game: {why}");
        }
        Ok::<_, String>(child)
    };
    let mut other = start()?;
    let ((mut heard, mut last), mut stopped, mut runs, mut hung) = ((Instant::now(), Far::default()), None::<Instant>, Runs::default(), false);
    let ended = loop {
        match other.try_wait() {
            Ok(None) => {}
            Ok(Some(ended)) if stopped.is_none() && !hung && crashed(ended) => {
                let far = sheet.far();
                if !runs.again(far, sheet.listed.load(Acquire)) {
                    tracing::warn!("PC renderer: the process that compiles crashed {} times, now with {ended}; it is not started again", runs.crashes);
                    break ended;
                }
                tracing::warn!("PC renderer: the process that compiles crashed ({ended}) when it had made {} of {}; another one goes on", far.made, far.missing);
                sheet.is(Far::default());
                (heard, last) = (Instant::now(), Far::default());
                other = start()?;
            }
            Ok(Some(ended)) => break ended,
            Err(e) => {
                let _ = other.kill();
                return Err(format!("the process that compiles: {e}"));
            }
        }
        let far = sheet.far();
        if far != last {
            (heard, last) = (Instant::now(), far);
        }
        if !look(runs.far(far, false)) && stopped.is_none() {
            sheet.stop.store(1, Release);
            stopped = Some(Instant::now());
        }
        // (Later on one pipeline alone may take a slow processor longer than that, and there is a window to say so.)
        hung |= far.missing == 0 && heard.elapsed() > SILENT;
        if hung || stopped.is_some_and(|since| since.elapsed() > patience) {
            let _ = other.kill();
        }
        std::thread::sleep(LOOK);
    };
    look(runs.far(sheet.far(), stopped.is_none()));
    let names = sheet.names();
    // (Not files the game has open.)
    let freed = if beside { 0 } else { driver::forget(&names) };
    if freed > 0 {
        tracing::info!("PC renderer: {} MiB that the driver had kept of the same are deleted", freed >> 20);
    }
    match (sheet.came(), ended.success() || stopped.is_some()) {
        (whole, true) => Ok((whole, names)),
        (_, false) => Err(format!("the process that compiles ended with {ended}")),
    }
}

/// How fast it goes, by the last half minute.
#[derive(Default)]
struct Speed(VecDeque<(Instant, u32)>);

impl Speed {
    /// How long the rest takes; nothing: that is not known yet.
    fn left(&mut self, now: Instant, Far { done, work, .. }: Far) -> Option<Duration> {
        const BACK: Duration = Duration::from_secs(30);
        const FIRST: Duration = Duration::from_secs(5);
        if self.0.back().is_none_or(|(then, _)| now - *then >= Duration::from_secs(1)) {
            self.0.push_back((now, done));
        }
        while self.0.get(1).is_some_and(|(then, _)| now - *then >= BACK) {
            self.0.pop_front();
        }
        let &(then, was) = self.0.front()?;
        let (time, made) = (now - then, done.saturating_sub(was));
        (time >= FIRST && made > 0).then(|| time.mul_f64(f64::from(work.saturating_sub(done)) / f64::from(made)))
    }
}

// ---- The other process -------------------------------------------------------------------------------------------------------------------

/// Whether this process only compiles, and on how many threads.
pub fn only_compiles() -> Option<usize> {
    let threads = std::env::var(COMPILES).ok()?;
    if threads.trim() == "one" {
        return Some(1);
    }
    match threads.trim().parse().ok()? {
        0 => None,
        1 => Some(std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2)).max(1)),
        n => Some(n),
    }
}

/// The game that started this process.
struct ByGame {
    sheet: Shared,
    process: Owned,
}

impl ByGame {
    /// (Without one somebody started the step by hand.)
    fn handed() -> Option<ByGame> {
        let of = std::env::var(SHARED).ok()?;
        let (sheet, process) = of.split_once(',')?;
        let [sheet, process] = [sheet, process].map(|n| n.parse::<usize>().ok().map(|n| Owned(HANDLE(n as *mut _))));
        Some(ByGame { sheet: Shared::of(sheet?).inspect_err(|why| tracing::warn!(why, "nobody hears how far it is")).ok()?, process: process? })
    }

    /// Tells it how far it is. Whether it wants more. (If it is gone, so is this process.)
    fn goes_on(&self, far: Far) -> bool {
        self.sheet.is(far);
        // SAFETY: a handle that is ours.
        if unsafe { WaitForSingleObject(self.process.0, 0) } != WAIT_TIMEOUT {
            tracing::info!("the game that wanted this is gone");
            gone(0);
        }
        self.sheet.stop.load(Acquire) == 0
    }
}

/// Shiraz: the pipelines draws take, in the place of those of mesh programs that are drawn as vertex programs ([`super::corners`]): the vertex pipeline,
/// and before the first that wants it the one that writes the corners' numbers.
fn as_drawn(pipelines: &Pipelines, wanted: Vec<(u8, Wanted)>) -> Vec<(u8, Wanted)> {
    let mut written = HashSet::new();
    let mut out = Vec::with_capacity(wanted.len());
    for (kind, (of, quad)) in wanted {
        match pipelines.vertex_forms_of(&of) {
            Some(forms) => {
                out.extend(forms.writes.filter(|w| written.insert(w.compute)).map(|w| (kind, (w, false))));
                out.push((kind, (forms.draws, quad)));
            }
            None => out.push((kind, (of, quad))),
        }
    }
    out
}

/// Compiles everything that is missing. This is all such a process does; behind [`super::card`].
pub fn compile_everything(places: &Places, threads: usize) -> Result<(), String> {
    filling::watch(Memory::is_too_much);
    let card::Card { device, graphics, .. } = card::get().ok_or("PC renderer: there is no device")?;
    // Shiraz: beside the game the files are the game's: what is in them is only read, and what is made goes into others.
    let shared = folder(places);
    let beside = std::env::var_os(BESIDE).is_some();
    let own = shared.as_ref().map(|shared| if beside { shared.join(BESIDE_FOLDER) } else { shared.clone() });
    let (compiled, _, drawn) = kept(device, graphics, own.as_deref());
    let compiled = compiled.ok_or("PC renderer: pipelines cannot be kept")?;
    let drawn = shared.as_deref().filter(|_| beside).map_or(drawn, ahead::read);
    let how = match shared.as_deref() {
        Some(shared) if beside => How::Beside(compiled::names(shared, &compiled::card(device)?)),
        _ if makes_all() => How::All,
        _ => How::First(FIRST),
    };
    let finished = finished(device, own.as_deref());
    let pack = Pack::open(&places.programs)?.with_others(std::env::var_os("DARNER_PC_RENDER_SWAP").map(Into::into)).with_more(&places.more()).with_vertices(super::corners::Vertices::asked());
    // (Beside the game, which loads from the same drive, that comes last. What the game has read of it is in memory.)
    // SAFETY: this thread's own priority.
    let quiet = |mode| if beside { _ = unsafe { SetThreadPriority(GetCurrentThread(), mode) } };
    quiet(THREAD_MODE_BACKGROUND_BEGIN);
    pack.read_ahead();
    quiet(THREAD_MODE_BACKGROUND_END);
    let pack = Arc::new(pack);
    let broken = known_broken(device, folder(places).as_deref());
    let pipelines = Pipelines::with(device, pack.clone(), 0, Some(compiled))?.finishing(finished).without(broken);
    if let Some(over) = trial::asked(&pipelines, &drawn, &known(places), threads) {
        return over;
    }
    work(pipelines, &pack, &known(places), drawn, &Used::read(&places.pipelines), &how, threads, ByGame::handed())
}

/// What is made, and in which order.
enum How {
    /// Everything ([`in_order`]).
    All,
    /// What play uses; where little is known of that, others as well until so long after the beginning.
    First(Duration),
    /// All others: compute first. These are there already.
    Beside(HashSet<Name>),
}

/// What Windows has finished of what is kept in `folder`, for this program.
fn finished(device: &ID3D12Device, folder: Option<&Path>) -> Option<Finished> {
    let folder = folder?;
    // (It is opened when something is compiled.)
    driver::wake(device).inspect_err(|why| tracing::warn!(why, "PC renderer: the driver's compiler")).ok()?;
    let Some(place) = Place::among(&driver::files()) else {
        tracing::info!("PC renderer: Windows keeps nothing for this driver");
        return None;
    };
    let opened = compiled::card(device).and_then(|head| Finished::open(folder, &head, &place).map_err(|e| e.to_string()));
    opened.inspect_err(|why| tracing::warn!(why, "PC renderer: what is finished cannot be written down")).ok()
}

#[allow(clippy::too_many_arguments)]
fn work(pipelines: Pipelines, pack: &Pack, lists: &[PathBuf], drawn: Vec<Wanted>, used: &Used, how: &How, threads: usize, game: Option<ByGame>) -> Result<(), String> {
    let hand = game.as_ref().map(|g| &g.sheet.hand);
    let suspects = game.as_ref().map_or_else(HashMap::new, |g| after_a_crash(&pipelines, &g.sheet));
    let (said, whole) = all(&pipelines, pack, lists, drawn, used, how, threads, hand, &suspects, &|far| game.as_ref().is_none_or(|g| g.goes_on(far)))?;
    // (While they are open.)
    let files = driver::files();
    // Behind this all of it is on disk.
    drop(pipelines);
    if let Some(game) = &game {
        game.sheet.write(&files);
        game.sheet.whole.store(whole as u32, Release);
    }
    tracing::info!("PC renderer: the driver and Windows have something of it in: {}", files.join("; "));
    let end = match whole {
        Made::All => "every pipeline is compiled and there is nothing else to do",
        Made::Used => "every pipeline that play is known to use is compiled",
        Made::Some => "not every pipeline is compiled",
    };
    tracing::info!("PC renderer: {end}: {said}");
    Ok(())
}

/// What the process before this one left when it crashed: the pipeline it crashed on alone goes on the list, those it had in hand are to be made alone.
fn after_a_crash(pipelines: &Pipelines, sheet: &Sheet) -> HashMap<Name, usize> {
    let suspects = sheet.hand.left(&mut |name, of| {
        tracing::warn!("PC renderer: the driver's compiler crashed on this pipeline again, or took too much memory, when it was made alone, so it is left out from now on: {name:032x} {of}");
        if let Some(broken) = pipelines.broken() {
            broken.add(name, of);
        }
        sheet.listed.fetch_add(1, Release);
    });
    if !suspects.is_empty() {
        tracing::warn!("PC renderer: the process that compiled before crashed; {} pipelines that were in hand then are made first, one at a time:", suspects.len());
        suspects.iter().for_each(|(name, &at)| tracing::warn!("PC renderer: was in hand: {name:032x} {}", sheet.hand.called(at)));
    }
    suspects
}

/// Compiles every pipeline the engine is known to create (`lists`: [`created`]; one that is not there is passed over) that is not kept on disk yet.
/// It can be broken off at any time: what is written stays. `look` gets how far it is, again and again, and says whether to go on. What came of it, in
/// words, and what is there now. (Without a list nobody knows that: [`alone`].) `hand`: where it says what each thread compiles; `suspects`: what
/// goes first, one at a time, with its places there ([`after_a_crash`]).
#[allow(clippy::too_many_arguments)]
fn all(
    pipelines: &Pipelines,
    pack: &Pack,
    lists: &[PathBuf],
    mut drawn: Vec<Wanted>,
    used: &Used,
    how: &How,
    threads: usize,
    hand: Option<&InHand>,
    suspects: &HashMap<Name, usize>,
    look: &dyn Fn(Far) -> bool,
) -> Result<(String, Made), String> {
    let start = Instant::now();
    let mut listed = Vec::new();
    for list in lists.iter().filter(|l| l.exists()) {
        match created::pipelines(list) {
            Ok(some) => listed.extend(some),
            Err(why) => tracing::warn!(why, "PC renderer: a list of pipelines is passed over"),
        }
    }
    // (A first start with nobody's list: the engine shows them while it runs, and [`super::met`] writes them down.)
    let has_list = !listed.is_empty();
    if !has_list {
        listed = alone(pack);
        tracing::info!("PC renderer: no list of the engine's pipelines is there yet: the {} of compute programs are compiled, which need none", listed.len());
    }
    // (What this PC drew with, by either renderer, and what first runs did.)
    let own = drawn.len();
    drawn.extend(used.among(&listed, &drawn));
    let enough = own + used.by_default >= ENOUGH;
    if has_list {
        tracing::info!("PC renderer: play is known to use {} pipelines: this renderer drew with {own} here, the Default renderer with {}", drawn.len(), used.by_default);
    }
    let mut wanted = in_order(listed, drawn);
    match how {
        How::First(_) if enough && has_list => wanted.retain(|(kind, _)| *kind == 0),
        How::Beside(_) => wanted.iter_mut().for_each(|(kind, (of, _))| *kind = if of.compute.is_some() { 0 } else { *kind + 1 }),
        _ => {}
    }
    let wanted = as_drawn(&pipelines, wanted);
    // (Shiraz: what a draw has something as good for already comes last: nobody waits for it.)
    let waits_for_nobody = |i: usize| match how {
        How::Beside(there) => pipelines.stands_in(&wanted[i].1.0, wanted[i].1.1).is_some_and(|name| there.contains(&name)),
        _ => false,
    };
    let last = Mutex::new(HashSet::<usize>::new());
    let there_already = |name: &Name| matches!(how, How::Beside(there) if there.contains(name));
    let (failed, missing) = (Mutex::new(Vec::<String>::new()), Mutex::new(Vec::<(usize, Missing)>::new()));
    let (first, never) = (Mutex::new(HashMap::<usize, usize>::new()), AtomicUsize::new(0));
    let mut looks = |n: usize| look(Far { looked: n as u32, ..Far::default() });
    let looked = each(wanted.len(), threads, &mut looks, &|i| match pipelines.missing(&wanted[i].1.0, wanted[i].1.1) {
        Ok((Missing::Nothing, _)) => {}
        Ok((Missing::Never, _)) => drop(never.fetch_add(1, Relaxed)),
        Ok((_, name)) if there_already(&name) => {}
        Ok((what, name)) => {
            lock(&missing).push((i, what));
            if waits_for_nobody(i) {
                lock(&last).insert(i);
            }
            if let Some(&at) = suspects.get(&name) {
                lock(&first).insert(i, at);
            }
        }
        Err(why) => lock(&failed).push(why),
    });
    let mut missing = missing.into_inner().unwrap_or_else(PoisonError::into_inner);
    missing.sort_unstable_by_key(|(i, _)| *i);
    let never = never.into_inner();
    let there = wanted.len() - missing.len() - lock(&failed).len() - never;
    let mut turn = in_turn(&wanted, &missing, &|of| pipelines.work(of));
    let first = first.into_inner().unwrap_or_else(PoisonError::into_inner);
    let last = last.into_inner().unwrap_or_else(PoisonError::into_inner);
    turn.sort_by_key(|(i, _)| (!first.contains_key(i), last.contains(i)));
    if let Some(hand) = hand.filter(|_| looked) {
        // (Made after all, before the crash, or not wanted any more.)
        suspects.values().filter(|at| !first.values().any(|a| a == *at)).for_each(|&at| hand.ends(at));
    }
    let work: u32 = turn.iter().map(|(_, work)| work).sum();
    let (done, took, began) = (AtomicU32::new(0), AtomicU32::new(0), Instant::now());
    let said = |made: usize| {
        let (done, took, minutes, failed) = (done.load(Relaxed), took.load(Relaxed), began.elapsed().as_secs_f64() / 60.0, lock(&failed));
        format!(
            "{made} of {} compiled in {minutes:.1} minutes, {:.0} % of the work ({done} ms expected, {took} on {threads} threads), {there} of {} were \
             there, {} cannot be{}; {}{}",
            turn.len(),
            f64::from(done) / f64::from(work.max(1)) * 100.0,
            wanted.len(),
            failed.len(),
            if never > 0 { format!(", {never} the driver's compiler crashes on") } else { String::new() },
            pipelines.kept(),
            failed.first().map_or(String::new(), |f| format!("; the first that cannot be: {f}"))
        )
    };
    // What play uses, and what of it is not there yet; when the step ends that goes on with the others.
    let (needed, needed_work) = turn.iter().filter(|(i, _)| wanted[*i].0 == 0).fold((0, 0), |(n, sum), (_, work)| (n + 1, sum + work));
    let left = AtomicUsize::new(needed);
    let until = match how {
        How::First(time) if !enough && has_list => Some(*time),
        _ => None,
    };
    let (mut last, mut at) = (Instant::now(), 0);
    let mut looks = |made: usize| {
        at = made;
        if last.elapsed() >= SAID {
            last = Instant::now();
            tracing::info!("PC renderer: compiling before play: {}", said(made));
        }
        let (done, left) = (done.load(Relaxed), left.load(Relaxed));
        let mut far = Far { looked: wanted.len() as u32, missing: turn.len() as u32, made: made as u32, work, done, most: 0 };
        let mut over = false;
        if let Some(until) = until {
            let more = until.saturating_sub(start.elapsed());
            over = more.is_zero() && left == 0;
            far.most = if left == 0 { more.as_secs() as u32 } else { 0 };
            // (What will be done by then is all there is to do.)
            far.work = by_then(far, needed_work, began.elapsed(), more);
            far.missing = far.missing.min(far.made.max(needed as u32).max(1));
        }
        look(far) && !over && pipelines.not_kept() < LOST
    };
    let make = |k: usize| {
        let (i, work) = turn[k];
        let (_, (of, quad)) = &wanted[i];
        let (began, suspect) = (Instant::now(), first.get(&i).copied());
        let mut place = suspect;
        let mut begins = |name, of: &dyn std::fmt::Display| {
            if let Some(hand) = hand {
                match suspect {
                    Some(at) => hand.alone(at),
                    None => place = hand.begins(name, of),
                }
            }
        };
        if let Err(why) = pipelines.keep_told(of, *quad, &mut begins) {
            lock(&failed).push(why);
        }
        took.fetch_add(began.elapsed().as_millis() as u32, Relaxed);
        if suspect.is_some() {
            // (The driver's own threads may be the ones that crash on it.)
            let since = Instant::now();
            driver::quiet(&mut |_| since.elapsed() < CALM);
        }
        if let Some((hand, at)) = hand.zip(place) {
            hand.ends(at);
        }
        done.fetch_add(work, Relaxed);
        if wanted[i].0 == 0 {
            left.fetch_sub(1, Relaxed);
        }
    };
    let alone = turn.iter().filter(|(i, _)| first.contains_key(i)).count();
    let whole = looked
        && (alone == 0 || each(alone, 1, &mut looks, &make))
        && each(turn.len() - alone, threads, &mut |made| looks(alone + made), &|k| make(alone + k));
    if whole && !turn.is_empty() {
        // (What it gives Windows it betters behind everybody's back.)
        let since = Instant::now();
        driver::quiet(&mut |_| since.elapsed() < BETTERED && looks(turn.len()));
    }
    if pipelines.not_kept() >= LOST {
        tracing::warn!("PC renderer: what is compiled cannot be written: is the disk full?");
    }
    let came = match how {
        _ if !has_list => Made::Some,
        How::First(_) if whole && enough || !whole && looked && left.load(Relaxed) == 0 => Made::Used,
        _ if whole => Made::All,
        _ => Made::Some,
    };
    Ok((said(at), came))
}

/// How much there is to do for a step that ends in `more`: what play uses at least, and what is done until then at the speed so far.
fn by_then(far: Far, needed: u32, since: Duration, more: Duration) -> u32 {
    let time = since.as_secs_f64();
    if time < 5.0 || far.done == 0 {
        return far.work;
    }
    let more = f64::from(far.done) / time * more.as_secs_f64();
    far.work.min(far.done.saturating_add(more as u32).max(needed))
}

/// The pipelines that are a program of the pack and nothing else: those of compute. (What draws has a state besides, which only the engine says.) The
/// engine creates one of each, and of what a first session has compiled they are most of the work (`docs/PC_RENDER.md`).
fn alone(pack: &Pack) -> Vec<Pipeline> {
    let of = |hash| Pipeline { compute: Some(hash), mesh: None, vertex: None, pixel: None, graphics: None };
    pack.programs().filter(|(_, stage)| *stage == Stage::Compute).map(|(hash, _)| of(hash)).collect()
}

/// The order to compile `missing` in (places in `wanted`: [`in_order`]), each with what it costs.
///
/// When the driver has just had the programs of a pipeline it is through with it in no time; but two threads with the same programs at the same time do
/// all of it twice. So of what is wanted alike, one with each pair of programs goes first, and of these the largest: the game would stand still for
/// longest because of them, and at the end the last of them would keep everybody waiting for one thread.
fn in_turn(wanted: &[(u8, Wanted)], missing: &[(usize, Missing)], work: &dyn Fn(&Pipeline) -> u32) -> Vec<(usize, u32)> {
    let mut known = HashSet::new();
    let costs = |&(i, what): &(usize, Missing)| {
        let (of, quad) = &wanted[i].1;
        let new = known.insert(([of.compute, of.mesh, of.vertex, of.pixel], *quad));
        let whole = if new { work(of).max(AGAIN) } else { AGAIN };
        (i, if what == Missing::Rest { whole.div_ceil(REST) } else { whole })
    };
    let mut turn: Vec<_> = missing.iter().map(costs).collect();
    turn.sort_by_key(|&(i, work)| (wanted[i].0, Reverse(work)));
    turn
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does something for every number below `n`, on so many threads. Meanwhile `look` gets how many are done and says whether to go on; if not, what
/// is begun is brought to its end. Whether all were done.
fn each(n: usize, threads: usize, look: &mut dyn FnMut(usize) -> bool, does: &(dyn Fn(usize) + Sync)) -> bool {
    let (next, done, goes_on) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(true));
    std::thread::scope(|s| {
        let work = || {
            while goes_on.load(Relaxed) {
                let i = next.fetch_add(1, Relaxed);
                if i >= n {
                    break;
                }
                does(i);
                done.fetch_add(1, Relaxed);
            }
        };
        let all: Vec<_> = (0..threads.max(1)).map(|_| s.spawn(work)).collect();
        while all.iter().any(|t| !t.is_finished()) {
            if !look(done.load(Relaxed)) {
                goes_on.store(false, Relaxed);
            }
            std::thread::sleep(LOOK);
        }
    });
    look(done.load(Relaxed));
    done.load(Relaxed) == n
}

#[cfg(test)]
#[path = "prepare_tests.rs"]
mod tests;
