//! What the driver and Windows do about pipelines beside us (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! NVIDIA's driver and Windows each keep something of every pipeline, in files that belong to the path of the program ([`files`]).
//!
//! Windows' has the finished code of the card ([`Place`]). Nothing else has it: neither what the driver gives us to keep nor a library of Direct3D's. A pipeline
//! that is there takes the driver a thousandth of a second or two; one that is not up to 700, although we have kept what it gave us, and threads of its own
//! compile on behind for a quarter of a second ([`behind`]). So that file is as good as a part of the game, and stays.
//!
//! The driver's own is of no use to us: without it everything goes as fast. It opens it at the first pipeline it has to compile, and reads it whole. With
//! the one of all of the game's pipelines the game stood still for two seconds, and had 3.6 GB less memory from then on. So whoever has had them compiled
//! deletes it ([`forget`]), and what there is of it the driver has to open while the game starts, for a program nobody needs ([`wake`]).
use std::collections::BTreeSet;
use std::ffi::c_void;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Memory::{MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows::Win32::System::ProcessStatus::K32GetMappedFileNameW;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetThreadPriority, GetThreadTimes, OpenThread, SetThreadPriority, THREAD_PRIORITY, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_QUERY_LIMITED_INFORMATION,
    THREAD_SET_LIMITED_INFORMATION,
};
use windows::core::Interface;

use super::filling::Memory;
use crate::d3d::err;

const WAKE: &[u8] = include_bytes!("../../shaders/wake.dxil");
/// Where such files are, below the user's `AppData\Local`.
const FOLDERS: [&str; 5] = [r"NVIDIA\DXCache\", r"D3DSCache\", r"AMD\DxCache\", r"AMD\DxcCache\", r"Intel\ShaderCache\"];

/// Where the PC is set up for developers a program can switch Windows' copy and the driver's own off, and v2026.12.23.01 did. Then nothing keeps the finished
/// code: 12 runs of three PCs took 33 to 72 ms for a pipeline from disk, 8 where Windows had refused it 2 to 6. So they are switched on, in case that lasts;
/// where the PC is not set up so, they are on anyway. What came of it, for the log.
pub(super) fn with_its_own(device: &ID3D12Device) -> &'static str {
    let kinds = D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_D3D_CACHE_FOR_DRIVER | D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_DRIVER_MANAGED;
    // SAFETY: a plain call.
    match device.cast::<ID3D12Device9>().and_then(|d| unsafe { d.ShaderCacheControl(kinds, D3D12_SHADER_CACHE_CONTROL_FLAG_ENABLE) }) {
        Ok(()) => "is switched on",
        Err(_) => "stays on",
    }
}

/// Tells the driver that nothing it has found out about the programs while they ran is of use any more. By that it compiles some of them again, on two
/// threads of its own beside the game, and puts them into Windows' file: `DARNER_PC_RENDER_LEARN=0` says it every second, to see what the learning is
/// worth and what it costs. (Not to do such a thing at all it can only be told where the PC is set up for developers.)
pub(super) fn learnt_nothing(device: &ID3D12Device) -> Result<(), String> {
    let device = device.cast::<ID3D12Device6>().map_err(err("a device that learns"))?;
    // SAFETY: a plain call; there is nothing to signal.
    unsafe { device.SetBackgroundProcessingMode(D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED, D3D12_MEASUREMENTS_ACTION_DISCARD_PREVIOUS, None, None) }
        .map_err(err("what the driver learnt"))
}

/// `1`: the driver goes on with that beside the game.
const LEARNS: &str = "SHIRAZ_NATIVE_DRIVER_LEARNS";

/// Shiraz: asks that the driver compiles nothing again beside the game from here on. On a GTX 1650 with an i7-10750H its threads took 1.2 to 1.6
/// processors for the first 22 to 35 minutes of every session (12-30), and one cooler is for the card and the processor. Shiraz's Default renderer has asked
/// for this since 2.7, and in all logs of that PC they stood still from that second on. Windows grants it only where the PC is set up for developers; else
/// nothing changes, and they keep to a few processors ([`keep_back`]). What is compiled before play, by another process, is not touched.
pub(super) fn learns_no_more(device: &ID3D12Device) {
    if std::env::var(LEARNS).is_ok_and(|v| v.trim() == "1") {
        return;
    }
    // SAFETY: a plain call; there is nothing to signal.
    let asked = device.cast::<ID3D12Device6>().and_then(|device| unsafe {
        device.SetBackgroundProcessingMode(D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK, D3D12_MEASUREMENTS_ACTION_KEEP_ALL, None, None)
    });
    match asked {
        Ok(()) => tracing::info!("PC renderer: the driver compiles nothing again beside the game from now on ({LEARNS}=1: it does)"),
        Err(why) => tracing::info!("PC renderer: the driver goes on compiling beside the game: only a PC that is set up for developers can tell it not to ({why})"),
    }
}

/// A number no start had before, as far as anybody can tell.
fn now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as u32)
}

/// Has the driver compile something it never saw, and says how long that took.
pub(super) fn wake(device: &ID3D12Device) -> Result<Duration, String> {
    compile(device, now())
}

/// A small program under a root signature with `number` in it: that makes it another one to the driver.
fn compile(device: &ID3D12Device, number: u32) -> Result<Duration, String> {
    let range = |kind| D3D12_DESCRIPTOR_RANGE1 { RangeType: kind, NumDescriptors: 1, ..Default::default() };
    let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV)];
    let table = |of: &D3D12_DESCRIPTOR_RANGE1| D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: of } },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let unused = D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            // (The highest spaces are Windows' own.)
            Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 1, RegisterSpace: number & 0x7fff_ffff, Num32BitValues: 1 },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let parameters = [table(&ranges[0]), table(&ranges[1]), unused];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        MaxLOD: f32::MAX,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        ..Default::default()
    };
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: parameters.len() as u32,
                pParameters: parameters.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            },
        },
    };
    // SAFETY: descriptions that live for the calls; a program of ours.
    unsafe {
        let mut blob = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).map_err(err("a root signature to wake the driver with"))?;
        let blob = blob.ok_or("no root signature")?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        let signature: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("a root signature to wake the driver with"))?;
        let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(signature)),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: WAKE.as_ptr().cast(), BytecodeLength: WAKE.len() },
            ..Default::default()
        };
        let began = Instant::now();
        let made = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc);
        let took = began.elapsed();
        std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
        made.map(|_| took).map_err(err("a pipeline to wake the driver with"))
    }
}

/// The part of a file's name below `AppData\Local`, if it is one of those the driver or Windows keep shaders in.
fn of_shaders(file: &str) -> Option<&str> {
    const LOCAL: &str = r"\AppData\Local\";
    let name = &file[file.find(LOCAL)? + LOCAL.len()..];
    FOLDERS.iter().any(|f| name.starts_with(f)).then_some(name)
}

/// The files the driver and Windows keep this process' shaders in, as far as they are open now, below the user's `AppData\Local`.
pub(super) fn files() -> Vec<String> {
    let mut all = BTreeSet::new();
    let mut at = 0usize;
    loop {
        let mut of = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: a plain question about addresses of this process.
        if unsafe { VirtualQuery(Some(at as *const c_void), &mut of, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        if of.State == MEM_COMMIT && of.Type == MEM_MAPPED && of.BaseAddress == of.AllocationBase {
            let mut name = [0u16; 520];
            // SAFETY: as above; the name is cut to the room there is.
            let len = unsafe { K32GetMappedFileNameW(GetCurrentProcess(), of.BaseAddress, &mut name) } as usize;
            let name = String::from_utf16_lossy(&name[..len.min(name.len())]);
            all.extend(of_shaders(&name).map(str::to_owned));
        }
        let end = of.BaseAddress as usize + of.RegionSize;
        if end <= at {
            break;
        }
        at = end;
    }
    all.into_iter().collect()
}

const WINDOWS: &str = r"D3DSCache\";

fn number(n: &str) -> bool {
    (1..=16).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_hexdigit())
}

/// So much memory has to be left for the game and everybody else.
const FOR_THE_GAME: u64 = 12 << 30;
/// Shiraz: how long [`Place::stay_near`] takes for the whole file, and what has to be free for it to go on.
const TURN_NEAR: Duration = Duration::from_secs(100);
const LEAST_NEAR: u64 = 2 << 30;
/// The journal Windows writes new programs into before they go to the file.
static JOURNAL: OnceLock<PathBuf> = OnceLock::new();

/// Shiraz: how long the journal is, for a line of a program that took long: Windows works it into the file now and then, and everybody waits meanwhile.
pub(super) fn journal() -> String {
    JOURNAL.get().and_then(|file| std::fs::metadata(file).ok()).map_or(String::new(), |f| format!("; Windows' journal has {} KiB", f.len() >> 10))
}

/// Reads a file of no more than so many bytes for nothing but that Windows has it in memory then.
fn read_through(file: &Path, most: u64) -> std::io::Result<Option<u64>> {
    if std::fs::metadata(file)?.len() > most {
        return Ok(None);
    }
    read_in_pieces(file, &mut |_, _| true).map(Some)
}

/// Reads a file piece by piece. `each` hears how long a piece was and how long that took, and says whether to go on. How many bytes that were.
fn read_in_pieces(file: &Path, each: &mut dyn FnMut(usize, Duration) -> bool) -> std::io::Result<u64> {
    let mut file = std::fs::File::open(file)?;
    let (mut some, mut all) = (vec![0u8; PIECE], 0);
    loop {
        let began = Instant::now();
        let n = file.read(&mut some)?;
        all += n as u64;
        if n == 0 || !each(n, began.elapsed()) {
            return Ok(all);
        }
    }
}
const PIECE: usize = 4 << 20;

fn local() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// Where Windows keeps the finished code of a program's pipelines: the file of a folder that is named after the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// The folder's name.
    pub name: String,
    /// When the file was made. (Another one is made when somebody deletes it.)
    pub made: u64,
    /// How long it was when somebody looked. (It only grows.)
    pub bytes: u64,
}

impl Place {
    /// The one among a program's files, `names` as [`files`] said them there. (Only the smallest of the folder's files is seen in the process.)
    pub(super) fn among(names: &[String]) -> Option<Place> {
        Self::among_in(&local()?, names)
    }

    fn among_in(local: &Path, names: &[String]) -> Option<Place> {
        let folder = names.iter().find_map(|name| name.strip_prefix(WINDOWS)?.split_once('\\')?.0.into()).filter(|name: &&str| number(name))?;
        Self::now(local, folder)
    }

    fn now(local: &Path, folder: &str) -> Option<Place> {
        Self::file(local, folder).map(|(_, file)| Place { name: folder.to_owned(), made: file.creation_time(), bytes: file.len() })
    }

    /// Windows' file itself.
    fn file(local: &Path, folder: &str) -> Option<(PathBuf, std::fs::Metadata)> {
        let all = std::fs::read_dir(local.join(WINDOWS).join(folder)).ok()?.flatten().map(|file| file.path());
        // (There is one more for Direct3D's own. Both begin with the same length.)
        let of_card = |path: &PathBuf| path.extension().is_some_and(|e| e == "dxcache") && path.to_string_lossy().contains("_VEN_");
        all.filter(of_card).filter_map(|path| std::fs::metadata(&path).ok().map(|file| (path, file))).max_by_key(|(_, file)| file.len())
    }

    /// Reads Windows' file from one end to the other if the PC has the memory for it, and for all the game takes: Windows keeps what was read as long as
    /// nobody needs the memory. The driver looks a program up in hundreds of small reads, and a draw waits for that when it is one no run has drawn with
    /// before. So many bytes; none: there is too little memory.
    pub(super) fn read_ahead(&self) -> std::io::Result<Option<u64>> {
        let file = local().and_then(|local| Self::file(&local, &self.name)).ok_or(std::io::ErrorKind::NotFound)?.0;
        let free = Memory::now().map_or(0, |m| m.free());
        read_through(&file, free.saturating_sub(FOR_THE_GAME))
    }

    /// Shiraz: reads Windows' file and its journal again and again, a piece every now and then, for as long as the program runs, so that Windows keeps
    /// them in memory. What is read once goes again as soon as other files want the room: after 18 minutes of play on a PC with 32 GB (12-29) each new
    /// program took 0.6 s from one moment to the next, for three minutes; and with a start that did not read the file ahead it began like that. A turn
    /// takes [`TURN_NEAR`], and a piece that is still there a thousandth of a second. `rests`: waits so long; false: it is over.
    pub(super) fn stay_near(&self, rests: &mut dyn FnMut(Duration) -> bool) {
        let mut turns = 0u32;
        loop {
            let Some((file, _)) = local().and_then(|local| Self::file(&local, &self.name)) else { return };
            let mut journal = file.clone().into_os_string();
            journal.push("-wal");
            let files = [file, PathBuf::from(journal)];
            let _ = JOURNAL.set(files[1].clone());
            let bytes: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|f| f.len()).sum();
            let rest = TURN_NEAR / (bytes / PIECE as u64 + 1).max(1) as u32;
            let (mut goes_on, mut again) = (true, 0u64);
            for file in &files {
                let mut each = |n: usize, took: Duration| {
                    // (Memory gives some GB a second, a drive less than two.)
                    if took.as_secs_f64() > n as f64 / 1.5e9 + 0.002 {
                        again += n as u64;
                    }
                    goes_on = rests(rest) && Memory::now().is_none_or(|m| m.free() >= LEAST_NEAR);
                    goes_on
                };
                // (No journal, or a file somebody has for himself now: the next turn looks again.)
                let _ = read_in_pieces(file, &mut each);
            }
            turns += 1;
            if again > bytes / 20 && turns > 1 {
                tracing::info!("PC renderer: {} of {} MiB of the finished programs came slowly: they had gone from memory, or nobody had a processor for this", again >> 20, bytes >> 20);
            }
            // (With little memory left it is the game's.)
            if !goes_on && !rests(TURN_NEAR) || goes_on && !rests(rest) {
                return;
            }
        }
    }

    /// It is there still, with all that was in it.
    pub(super) fn is_there(&self) -> bool {
        local().is_some_and(|local| self.is_in(&local))
    }

    fn is_in(&self, local: &Path) -> bool {
        number(&self.name) && Self::now(local, &self.name).is_some_and(|now| now.made == self.made && now.bytes >= self.bytes)
    }
}

/// The time the threads of this process took that the driver compiles on with behind everybody.
pub(super) fn behind() -> Duration {
    let of = |id| {
        // SAFETY: a handle for the one question, closed behind it.
        unsafe {
            let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id).ok()?;
            let [mut made, mut gone, mut kernel, mut user] = [FILETIME::default(); 4];
            let asked = GetThreadTimes(thread, &mut made, &mut gone, &mut kernel, &mut user);
            let _ = CloseHandle(thread);
            asked.ok()?;
            let hundreds = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
            Some(Duration::from_nanos((hundreds(kernel) + hundreds(user)) * 100))
        }
    };
    darner_loader::Thread::others().iter().filter(|t| t.name().starts_with("D3D Background")).filter_map(|t| of(t.id())).sum()
}

// ---- Shiraz: where those threads work ----------------------------------------------------------------------------------------------------------
//
// In play they compile again what the driver has learnt about, on nearly three processors of an i7-10750H for 23 minutes on end (12-29). Windows gives them
// only what nobody else wants, but a laptop's card and processor share one cooling, and the card was held back by its heat. So while somebody plays they
// keep to a few processors, and get all of them in menus and while the game loads. And a draw that stands at the lock of Windows' file has them go first,
// for one of them has the lock, and would else wait for a processor behind everybody ([`first`]).

/// Whether they are to keep to a few (`SHIRAZ_NATIVE_DRIVER_THREADS=0`: never).
const FEW: &str = "SHIRAZ_NATIVE_DRIVER_THREADS";

/// One of those threads, open.
struct Open {
    handle: HANDLE,
    id: u32,
    /// What it has when nobody hurries it.
    own: THREAD_PRIORITY,
}
// SAFETY: a thread's handle may be used from any thread.
unsafe impl Send for Open {}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: our own handle.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

#[derive(Default)]
struct Theirs {
    open: Vec<Open>,
    /// So many draws have them go first now.
    hurried: u32,
    /// They keep to a few processors, as far as nobody hurries them.
    few: bool,
}

static THEIRS: Mutex<Theirs> = Mutex::new(Theirs { open: Vec::new(), hurried: 0, few: false });
static HURRIED: AtomicU64 = AtomicU64::new(0);
static HURRIED_US: AtomicU64 = AtomicU64::new(0);

fn theirs() -> std::sync::MutexGuard<'static, Theirs> {
    THEIRS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Theirs {
    /// Places one of them, and gives it its rank.
    fn put(&self, one: &Open) {
        let hurried = self.hurried > 0;
        crate::system::cores::few(one.handle.0, self.few && !hurried);
        // SAFETY: an open handle with the right to do this.
        let _ = unsafe { SetThreadPriority(one.handle, if hurried { THREAD_PRIORITY_ABOVE_NORMAL } else { one.own }) };
    }

    fn put_all(&self) {
        self.open.iter().for_each(|one| self.put(one));
    }
}

/// Once a second or less: finds those that are new, and has them keep to a few processors while somebody plays. (It asks Windows for every thread.)
pub(super) fn keep_back(plays: bool) {
    static OFF: OnceLock<bool> = OnceLock::new();
    let few = plays && !*OFF.get_or_init(|| std::env::var(FEW).is_ok_and(|v| v.trim() == "0"));
    let there: Vec<u32> = darner_loader::Thread::others().iter().filter(|t| t.name().starts_with("D3D Background")).map(|t| t.id()).collect();
    let mut all = theirs();
    all.open.retain(|one| there.contains(&one.id));
    let changed = std::mem::replace(&mut all.few, few) != few;
    for id in there {
        if all.open.iter().any(|one| one.id == id) {
            continue;
        }
        // SAFETY: a thread of this process; the handle is closed with what holds it.
        let Ok(handle) = (unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_LIMITED_INFORMATION, false, id) }) else { continue };
        // SAFETY: a plain question.
        let own = THREAD_PRIORITY(unsafe { GetThreadPriority(handle) });
        all.open.push(Open { handle, id, own });
        let new = all.open.len() - 1;
        all.put(&all.open[new]);
    }
    if changed {
        all.put_all();
        static SAID: AtomicBool = AtomicBool::new(false);
        if few && !SAID.swap(true, Relaxed) {
            tracing::info!("PC renderer: the driver's {} threads that compile again keep to {} processors while somebody plays", all.open.len(), crate::system::cores::FEW);
        }
    }
}

/// As long as this lives, the driver's threads go first ([`super::programs`]).
pub(super) struct First(Instant);

pub(super) fn first() -> First {
    let mut all = theirs();
    all.hurried += 1;
    if all.hurried == 1 {
        all.put_all();
    }
    HURRIED.fetch_add(1, Relaxed);
    First(Instant::now())
}

impl Drop for First {
    fn drop(&mut self) {
        let mut all = theirs();
        all.hurried -= 1;
        if all.hurried == 0 {
            all.put_all();
        }
        HURRIED_US.fetch_add(self.0.elapsed().as_micros() as u64, Relaxed);
    }
}

/// How often draws had them go first, for the regular line.
pub(super) fn line() -> String {
    format!("the driver's threads went first {} times, for {} ms", HURRIED.load(Relaxed), HURRIED_US.load(Relaxed) / 1000)
}

/// Thousandths of a millisecond a second, by the last two looks.
static LATELY: AtomicU64 = AtomicU64::new(0);

/// Looks at how much those threads do. `last`: what the last look left. (It asks Windows for every thread of the process: not in a frame's way.)
pub(super) fn look(last: &mut Option<(Instant, Duration)>) {
    let now = (Instant::now(), behind());
    if let Some((when, was)) = last.replace(now) {
        // (One of them may have ended, and its time with it.)
        LATELY.store((now.1.saturating_sub(was).as_secs_f64() / (now.0 - when).as_secs_f64().max(0.001) * 1e6) as u64, Relaxed);
    }
}

/// How many milliseconds they worked in a second.
pub(super) fn lately() -> f64 {
    LATELY.load(Relaxed) as f64 / 1000.0
}

/// Waits until those threads have nothing more to do. `look` gets the time they have taken, again and again, and says whether to go on waiting.
pub(super) fn quiet(look: &mut dyn FnMut(Duration) -> bool) {
    /// What they do in this time is nothing, if it comes to no more than that.
    const LOOKS: Duration = Duration::from_millis(100);
    const NOTHING: Duration = Duration::from_millis(2);
    /// They are done when they did nothing for so long.
    const DONE: Duration = Duration::from_secs(3);
    let mut last = (behind(), Instant::now());
    while last.1.elapsed() < DONE && look(last.0) {
        std::thread::sleep(LOOKS);
        let now = behind();
        if now > last.0 + NOTHING {
            last = (now, Instant::now());
        }
    }
}

/// What belongs to one program among the driver's own files. (Of the other makers' nobody has looked at that yet.)
fn of_program(name: &str) -> Option<&str> {
    name.strip_prefix(r"NVIDIA\DXCache\")?.strip_suffix(".nvph").is_some_and(number).then_some(name)
}

/// Deletes what the driver kept by itself for a program that compiled everything and has ended: `names` as [`files`] said them there. How many
/// bytes that were.
pub(super) fn forget(names: &[String]) -> u64 {
    local().map_or(0, |local| forget_in(&local, names))
}

fn forget_in(local: &Path, names: &[String]) -> u64 {
    let all: BTreeSet<PathBuf> = names.iter().filter_map(|name| of_program(name)).map(|name| local.join(name)).collect();
    let mut bytes = 0;
    for path in all {
        let had = std::fs::metadata(&path).map_or(0, |m| m.len());
        match std::fs::remove_file(&path) {
            Ok(()) => bytes += had,
            Err(why) => tracing::info!("{}: {why}; it stays", path.display()),
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::testgpu::Gpu;

    #[test]
    fn what_the_driver_kept_for_one_program_goes_and_nothing_else() {
        let local = crate::render::compiled::tests::folder("forget");
        let file = |name: &str| {
            let path = local.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, [7; 100]).unwrap();
        };
        let ours = [r"NVIDIA\DXCache\0002a91ab3aa6b95.nvph", r"NVIDIA\DXCache\7c2aa91a6a9d96db.nvph"];
        let others = [
            r"D3DSCache\c20a976f3ebf293a\6F75932F-7DFC.dxcache-shm",
            r"NVIDIA\DXCache\7c2aa91ab3aa6b95.nvph",
            r"NVIDIA\DXCache\settings.txt",
            r"D3DSCache\61e0fc577efe3f6\A.dxcache",
            r"D3DSCache\loose.txt",
            r"AMD\DxCache\1234.bin",
            r"Else\1234\5.bin",
        ];
        ours.iter().chain(&others).for_each(|f| file(f));
        let mut names: Vec<String> = ours.iter().chain(&others[..1]).map(|n| (*n).to_owned()).collect();
        // (Names that nobody says, and that nothing may come of.)
        names.extend([r"NVIDIA\DXCache\settings.txt", r"NVIDIA\DXCache\..\..\Else\1234", r"D3DSCache\loose.txt", r"D3DSCache\..\Else", ""].map(str::to_owned));
        names.extend([others[5].to_owned(), others[6].to_owned(), r"D3DSCache\ffff\gone.bin".to_owned()]);
        assert_eq!(forget_in(&local, &names), 200);
        assert!(ours.iter().all(|name| !local.join(name).exists()));
        for name in others {
            assert!(local.join(name).exists(), "{name}");
        }
        let _ = std::fs::remove_dir_all(&local);
    }

    #[test]
    fn a_file_is_read_through_if_there_is_room_for_it() {
        let local = crate::render::compiled::tests::folder("through");
        std::fs::create_dir_all(&local).unwrap();
        let file = local.join("some.dxcache");
        std::fs::write(&file, vec![3; (4 << 20) + 5]).unwrap();
        assert_eq!(read_through(&file, 5 << 20).unwrap(), Some((4 << 20) + 5));
        assert_eq!(read_through(&file, 4 << 20).unwrap(), None);
        assert!(read_through(&local.join("none"), u64::MAX).is_err() && Memory::now().unwrap().free() > 0);
        let _ = std::fs::remove_dir_all(&local);
    }

    #[test]
    fn windows_file_and_its_journal_are_read_again_and_again() {
        let local = crate::render::compiled::tests::folder("near");
        std::fs::create_dir_all(&local).unwrap();
        let file = local.join("some.dxcache");
        std::fs::write(&file, vec![3; 2 * PIECE + 5]).unwrap();
        let mut pieces = Vec::new();
        let all = read_in_pieces(&file, &mut |n, _| {
            pieces.push(n);
            true
        });
        assert_eq!((all.unwrap(), pieces), ((2 * PIECE + 5) as u64, vec![PIECE, PIECE, 5]));
        assert_eq!(read_in_pieces(&file, &mut |_, _| false).unwrap(), PIECE as u64, "it ends when it is told to");
        // A place with no file is left alone at once.
        Place { name: "0000".into(), made: 0, bytes: 0 }.stay_near(&mut |_| panic!("there is nothing to read"));
        let _ = std::fs::remove_dir_all(&local);
    }

    /// A thread of the name the driver's have keeps back while somebody plays, goes first while a draw waits, and is as before afterwards.
    #[test]
    fn the_drivers_threads_keep_back_in_play_and_go_first_when_a_draw_waits() {
        use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, THREAD_PRIORITY_IDLE};
        let (tell, told) = std::sync::mpsc::channel::<()>();
        let (says, said) = std::sync::mpsc::channel();
        let hand = std::thread::Builder::new().name("D3D Background Thread 77".into()).spawn(move || {
            // SAFETY: this thread's own rank and number.
            let id = unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE).unwrap();
                GetCurrentThreadId()
            };
            says.send(id).unwrap();
            let _ = told.recv();
        });
        let id = said.recv().unwrap();
        let rank = || {
            let all = theirs();
            let one = all.open.iter().find(|one| one.id == id).expect("it is found by its name");
            // SAFETY: a plain question about an open handle.
            unsafe { GetThreadPriority(one.handle) }
        };
        keep_back(true);
        assert!(theirs().few);
        assert_eq!(rank(), THREAD_PRIORITY_IDLE.0);
        {
            let _one = first();
            assert_eq!(rank(), THREAD_PRIORITY_ABOVE_NORMAL.0);
            let _two = first();
        }
        assert_eq!(rank(), THREAD_PRIORITY_IDLE.0);
        keep_back(false);
        assert!(!theirs().few);
        tell.send(()).unwrap();
        hand.unwrap().join().unwrap();
        keep_back(false);
        assert!(theirs().open.iter().all(|one| one.id != id), "one that ended is let go");
    }

    #[test]
    fn what_the_driver_learnt_may_be_thrown_away() {
        let Some(gpu) = Gpu::get() else { return };
        // (Without Windows' developer mode. To keep it from learning at all would take that.)
        assert_eq!(learnt_nothing(&gpu.device), Ok(()));
        // Asked for or refused: pipelines are made as before.
        learns_no_more(&gpu.device);
        assert!(wake(&gpu.device).is_ok());
        assert_eq!(learnt_nothing(&gpu.device), Ok(()));
    }

    #[test]
    fn windows_file_is_the_same_until_somebody_deletes_it() {
        let local = crate::render::compiled::tests::folder("place");
        let folder = local.join(r"D3DSCache\5b2c7ac7e4c6900b");
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str, bytes: usize| std::fs::write(folder.join(name), vec![1; bytes]).unwrap();
        let names = [r"NVIDIA\DXCache\0002a91a6a9d96db.nvph", r"D3DSCache\5b2c7ac7e4c6900b\6F75_VEN_10DE&DEV_2F04.dxcache-shm"].map(str::to_owned);
        assert_eq!(Place::among_in(&local, &names), None, "nothing is in it");
        file("F4EB.dxcache", 4000);
        assert_eq!(Place::among_in(&local, &names), None, "the other one");
        file("6F75_VEN_10DE&DEV_2F04.dxcache", 1000);
        file("6F75_VEN_10DE&DEV_2F04.dxcache-wal", 5000);
        let place = Place::among_in(&local, &names).unwrap();
        assert_eq!((&*place.name, place.bytes), ("5b2c7ac7e4c6900b", 1000));
        assert!(place.is_in(&local));
        file("6F75_VEN_10DE&DEV_2F04.dxcache", 1200);
        assert!(place.is_in(&local), "it grew");
        file("6F75_VEN_10DE&DEV_2F04.dxcache", 900);
        assert!(!place.is_in(&local));
        // (Made anew, Windows gives it the time of the one before if that is only just gone.)
        let other = Place { made: place.made - 1, bytes: 900, ..place.clone() };
        assert!(!other.is_in(&local) && Place { bytes: 900, ..place.clone() }.is_in(&local));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!place.is_in(&local));
        // (Names nobody says, which nothing may come of.)
        for name in [r"D3DSCache\..\Else", r"D3DSCache\loose.txt", ""] {
            assert_eq!(Place::among_in(&local, &[name.to_owned()]), None);
        }
        assert!(!Place { name: "..".into(), made: 0, bytes: 0 }.is_in(&local));
        let _ = std::fs::remove_dir_all(&local);
    }

    #[test]
    fn only_files_of_shaders_are_named() {
        let at = |rest: &str| format!(r"\Device\HarddiskVolume3\Users\Somebody\AppData\Local\{rest}");
        assert_eq!(of_shaders(&at(r"NVIDIA\DXCache\0002a91ab9e2d87c.nvph")), Some(r"NVIDIA\DXCache\0002a91ab9e2d87c.nvph"));
        assert_eq!(of_shaders(&at(r"D3DSCache\61e0fc577efe3f6\A.dxcache-shm")), Some(r"D3DSCache\61e0fc577efe3f6\A.dxcache-shm"));
        for other in [at(r"NVIDIA\Other\a.bin"), at("game.pack"), r"\Device\HarddiskVolume2\NVIDIA\DXCache\a.nvph".to_owned(), String::new()] {
            assert_eq!(of_shaders(&other), None, "{other}");
        }
    }

    /// A new number is new to the driver; a known one is not compiled again.
    #[test]
    fn the_driver_compiles_what_it_is_woken_with() {
        let Some(gpu) = Gpu::get() else { return };
        let first = wake(&gpu.device).expect("a pipeline");
        let number = now();
        let took = [number, number, number, number ^ 1, number ^ 2].map(|n| compile(&gpu.device, n).expect("a pipeline").as_secs_f64() * 1000.0);
        println!("woken in {:.1} ms; then a new number, twice the same, two new: {took:.2?} ms", first.as_secs_f64() * 1000.0);
        println!("kept in {:?}: {:?}", files(), Place::among(&files()));
        let mut looks = 0;
        quiet(&mut |_| {
            looks += 1;
            true
        });
        println!("its own threads took {:?} until now; {looks} looks", behind());
        assert!(looks > 5);
        assert_eq!(gpu.complaints(), Vec::<String>::new());
    }
}
