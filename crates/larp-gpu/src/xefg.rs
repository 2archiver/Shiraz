//! Intel XeSS frame generation (`LARP_XESS_FG=<2..4>`, the multiplier: 2x to 4x, within what the card offers) from
//! Intel's `libxess_fg.dll` and `libxell.dll` in `LARP_XESS_PATH`. Unlike [`crate::dlssfg`], whose own pacer shows
//! the frames it generates, XeSS FG is a swap chain: Intel's proxy is made in place of ours ([`swap_chain`]) and
//! generates and paces the frames itself at each present. It needs Intel's latency library (XeLL) beside it, whose
//! markers carry each frame's present id.
//!
//! Each frame's inputs are the ones the upscaler's dispatch gives frame generation ([`crate::dlssfg::dispatched`]:
//! our copies of its depth and motion vectors, its jitter and motion-vector scale, the camera), tagged on the list
//! that copies the frame into the back buffer ([`tag`]), with the picture before the title's interface planes as the
//! HUD-less picture: the interface is kept out of the generated frames. Works with any upscaler of the layer's (FSR,
//! XeSS, DLSS), not with the title's own (no dispatch of ours gives the inputs).
//!
//! Ported from MrEikka/jaxe (GPL-3.0, as larp), `crates/jaxe-gpu/src/xefg.rs`. While its swap chain presents,
//! FSR/DLSS frame generation ([`crate::dlssfg`]) and AMD's swap chain ([`crate::fsrfg`]) stay off: one generator.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_COMMAND_QUEUE_DESC, D3D12_COMMAND_QUEUE_PRIORITY_HIGH, D3D12_FENCE_FLAG_NONE, D3D12_RESOURCE_STATES,
    ID3D12CommandQueue, ID3D12Device, ID3D12Device4, ID3D12Fence, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4};
use windows::core::{GUID, Interface};

type Handle = *mut c_void;
type LogFn = unsafe extern "C" fn(*const c_char, u32, *mut c_void);

const SUCCESS: i32 = 0;
// xefg_swapchain.h, xefg_swapchain_d3d12.h, xell.h (XeSS SDK 3.0).
const INIT_INVERTED_DEPTH: u32 = 1 << 0;
const INIT_HIGH_RES_MV: u32 = 1 << 2;
const INIT_JITTERED_MV: u32 = 1 << 4;
const RES_HUDLESS_COLOR: u32 = 0;
const RES_DEPTH: u32 = 1;
const RES_MOTION_VECTOR: u32 = 2;
const RV_ONLY_NOW: u32 = 1;
const UI_MODE_BACKBUFFER_HUDLESS: u32 = 4;
const LOG_WARNING: u32 = 2;
const XELL_SIMULATION_START: u32 = 0;
const XELL_SIMULATION_END: u32 = 1;
const XELL_RENDERSUBMIT_START: u32 = 2;
const XELL_RENDERSUBMIT_END: u32 = 3;
const XELL_PRESENT_START: u32 = 4;
const XELL_PRESENT_END: u32 = 5;

#[repr(C)]
struct InitParams {
    application_swap_chain: *mut c_void,
    init_flags: u32,
    max_interpolated_frames: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
    ui_mode: u32,
}

#[repr(C)]
struct ResourceData {
    kind: u32,
    validity: u32,
    base: [u32; 2],
    size: [u32; 2],
    resource: *mut c_void,
    incoming_state: i32,
}

#[repr(C)]
struct FrameConstants {
    view: [f32; 16],
    projection: [f32; 16],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    reset_history: u32,
    frame_render_time: f32,
}

#[repr(C)]
#[derive(Default)]
struct PresentStatus {
    frames_presented: u32,
    frame_gen_result: i32,
    is_frame_gen_enabled: u32,
}

#[repr(C)]
#[derive(Default)]
struct Properties {
    required_descriptor_count: u32,
    temp_buffer_heap_size: u64,
    temp_texture_heap_size: u64,
    constant_buffer_size: u64,
    max_supported_interpolations: u32,
}

#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

#[repr(C)]
struct SleepParams {
    minimum_interval_us: u32,
    bits: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 72);
    assert!(size_of::<ResourceData>() == 40);
    assert!(size_of::<FrameConstants>() == 152);
    assert!(size_of::<Properties>() == 40);
};

type MemoryFor = unsafe extern "C" fn(Handle, *const InitParams, u32, u32, i32, *mut Properties) -> i32;
type NewMemory = unsafe extern "C" fn(Handle, *mut c_void, u64, *mut c_void, u64) -> i32;

struct Api {
    /// Where `libxess_fg.dll` is loaded.
    library: usize,
    create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    set_logging: unsafe extern "C" fn(Handle, u32, LogFn, *mut c_void) -> i32,
    set_latency: unsafe extern "C" fn(Handle, Handle) -> i32,
    init_from_desc: unsafe extern "C" fn(Handle, HWND, *const DXGI_SWAP_CHAIN_DESC1, *const c_void, *mut c_void, *mut c_void, *const InitParams) -> i32,
    swap_chain_ptr: unsafe extern "C" fn(Handle, *const GUID, *mut *mut c_void) -> i32,
    properties: unsafe extern "C" fn(Handle, *mut Properties) -> i32,
    /// `xefgSwapChainD3D12GetProperties` and `xefgSwapChainD3D12UpdateExternalHeapOnResize`; not both there: it makes
    /// its own memory.
    memory: Option<(MemoryFor, NewMemory)>,
    set_interpolated: unsafe extern "C" fn(Handle, u32) -> i32,
    set_enabled: unsafe extern "C" fn(Handle, u32) -> i32,
    tag_resource: unsafe extern "C" fn(Handle, *mut c_void, u32, *const ResourceData) -> i32,
    tag_constants: unsafe extern "C" fn(Handle, u32, *const FrameConstants) -> i32,
    set_present_id: unsafe extern "C" fn(Handle, u32) -> i32,
    last_status: unsafe extern "C" fn(Handle, *mut PresentStatus) -> i32,
    xell_create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    xell_sleep_mode: unsafe extern "C" fn(Handle, *const SleepParams) -> i32,
    xell_sleep: unsafe extern "C" fn(Handle, u32) -> i32,
    xell_marker: unsafe extern "C" fn(Handle, u32, u32) -> i32,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
static VERSION: OnceLock<String> = OnceLock::new();

/// `LARP_XESS_FG`, where it is set: 2 to 4, anything else off; fixed for
/// the run, as before Shiraz 2.9.
fn env_asked() -> Option<u32> {
    static ENV: OnceLock<Option<u32>> = OnceLock::new();
    *ENV.get_or_init(|| match std::env::var("LARP_XESS_FG") {
        Ok(v) if !v.trim().is_empty() => {
            Some(v.trim().trim_end_matches(['x', 'X']).parse().ok().filter(|n| (2..=4).contains(n)).unwrap_or(0))
        }
        _ => None,
    })
}

/// The multiplier asked for now (`LARP_XESS_FG`, or `settings.ini`
/// `frame_generator = xess` with `frame_generation`: 2 to 4; else 0).
/// Shiraz 2.9: read live, so F10 turns generation on and off on Intel's
/// swap chain made at the start ([`on`]).
fn asked() -> u32 {
    env_asked().unwrap_or_else(|| if live() { crate::dlssfg::asked_xess_multiplier() } else { at_start() })
}

/// The multiplier asked for when the run started.
fn at_start() -> u32 {
    static AT_START: OnceLock<u32> = OnceLock::new();
    *AT_START.get_or_init(|| env_asked().unwrap_or_else(crate::dlssfg::asked_xess_multiplier))
}

/// Shiraz 2.9: Intel's swap chain is made at the start whenever XeSS is the
/// generator, with frame generation on or off, so F10 can turn generation
/// on and off during play by Intel's own switch (`xefgSwapChainSetEnabled`)
/// with no swap chain made again. The path with generation switched off is
/// the one every run already takes in menus and loading screens (no inputs:
/// [`tag`]). `SHIRAZ_XEFG_LIVE=0`: as before, Intel's swap chain only where
/// generation was on at the start, and fixed for the run.
fn live() -> bool {
    static LIVE: OnceLock<bool> = OnceLock::new();
    *LIVE.get_or_init(|| {
        !std::env::var("SHIRAZ_XEFG_LIVE")
            .is_ok_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

/// Intel's swap chain is to present in this run: XeSS frame generation was
/// asked for at the start, or (Shiraz 2.9, [`live`]) XeSS is the generator.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        at_start() > 0 || (env_asked().is_none() && live() && crate::dlssfg::xess_generator_asked())
    })
}

/// XeSS frame generation is asked for now: the upscaler dispatch then
/// gathers its inputs, and Intel's swap chain generates.
pub(crate) fn generating_asked() -> bool {
    presents() && asked() > 0
}

/// Intel's swap chain presents in this run (made at the swap chain's creation). Read without [`RUNNING`]'s lock: the
/// presenting thread holds it through XeLL's wait ([`sleep`]), and other threads ask this each frame.
pub(crate) fn presents() -> bool {
    PRESENTS.load(Acquire)
}

static PRESENTS: AtomicBool = AtomicBool::new(false);

/// The frames shown to each of the title's while XeSS FG generates now (0: not generating).
static SHOWN_EACH: AtomicU32 = AtomicU32::new(0);
/// If the user asked for a higher multiplier than Intel's SDK allows on this GPU
/// (e.g. 3x/4x on NVIDIA/AMD, where Intel caps `libxess_fg` to 2x), stores the
/// capped multiplier (`> 0`) so the overlay and logs can explain why.
static CAPPED_TO: AtomicU32 = AtomicU32::new(0);
static GENERATED: AtomicU64 = AtomicU64::new(0);

/// For the overlay: XeSS FG's version and the multiplier while it generates.
pub(crate) fn status() -> Option<(String, u32)> {
    let each = SHOWN_EACH.load(Relaxed);
    (each > 1).then(|| (VERSION.get().cloned().unwrap_or_default(), each))
}

/// If XeSS FG was clamped below the requested multiplier (Intel caps non-Intel
/// GPUs at 2x), returns `(requested, active)`.
pub(crate) fn capped() -> Option<(u32, u32)> {
    let cap = CAPPED_TO.load(Relaxed);
    let asked = asked().max(2);
    (cap > 0 && asked > cap).then_some((asked, cap))
}

fn resolve_xess_dir() -> Result<std::path::PathBuf, String> {
    if let Ok(p) = std::env::var("LARP_XESS_PATH") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Ok(std::path::PathBuf::from(trimmed));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        for candidate in [parent.join("xess"), parent.to_path_buf()] {
            if candidate.join("libxess_fg.dll").is_file() && candidate.join("libxell.dll").is_file() {
                return Ok(candidate);
            }
        }
    }
    Err("LARP_XESS_PATH unset (and libxess_fg.dll/libxell.dll not found beside exe or in xess\\)".to_owned())
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let dir = resolve_xess_dir()?;
    let dir = dir.to_string_lossy();
    let open = |name: &str| -> Result<_, String> {
        let path = format!(r"{}\{name}", dir.trim_end_matches(['\\', '/']));
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() { Err(format!("no {path}")) } else { Ok(module) }
    };
    let xell = open("libxell.dll")?;
    let fg = open("libxess_fg.dll")?;
    let find = |m, name: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(m, name.as_ptr().cast()) }.map(|f| f as usize).ok_or_else(|| format!("no {}", name.to_string_lossy()))
    };
    macro_rules! f {
        ($m:expr, $n:literal) => {
            // SAFETY: the SDK's export of the field's signature.
            unsafe { std::mem::transmute::<usize, _>(find($m, $n)?) }
        };
    }
    let mut v = Version::default();
    let get_version: unsafe extern "C" fn(*mut Version) -> i32 = f!(fg, c"xefgSwapChainGetVersion");
    // SAFETY: room for the answer.
    if unsafe { get_version(&mut v) } == SUCCESS {
        let _ = VERSION.set(format!("{}.{}.{}", v.major, v.minor, v.patch));
    }
    let memory = find(fg, c"xefgSwapChainD3D12GetProperties").and_then(|asks| Ok((asks, find(fg, c"xefgSwapChainD3D12UpdateExternalHeapOnResize")?)));
    Ok(Api {
        library: fg as usize,
        // SAFETY: the SDK's exports of these signatures.
        memory: memory.ok().map(|(asks, new)| unsafe {
            (std::mem::transmute::<usize, MemoryFor>(asks), std::mem::transmute::<usize, NewMemory>(new))
        }),
        create: f!(fg, c"xefgSwapChainD3D12CreateContext"),
        set_logging: f!(fg, c"xefgSwapChainSetLoggingCallback"),
        set_latency: f!(fg, c"xefgSwapChainSetLatencyReduction"),
        init_from_desc: f!(fg, c"xefgSwapChainD3D12InitFromSwapChainDesc"),
        swap_chain_ptr: f!(fg, c"xefgSwapChainD3D12GetSwapChainPtr"),
        properties: f!(fg, c"xefgSwapChainGetProperties"),
        set_interpolated: f!(fg, c"xefgSwapChainSetNumInterpolatedFrames"),
        set_enabled: f!(fg, c"xefgSwapChainSetEnabled"),
        tag_resource: f!(fg, c"xefgSwapChainD3D12TagFrameResource"),
        tag_constants: f!(fg, c"xefgSwapChainTagFrameConstants"),
        set_present_id: f!(fg, c"xefgSwapChainSetPresentId"),
        last_status: f!(fg, c"xefgSwapChainGetLastPresentStatus"),
        xell_create: f!(xell, c"xellD3D12CreateContext"),
        xell_sleep_mode: f!(xell, c"xellSetSleepMode"),
        xell_sleep: f!(xell, c"xellSleep"),
        xell_marker: f!(xell, c"xellAddMarkerData"),
    })
}

fn api() -> Option<&'static Api> {
    match API.get_or_init(load) {
        Ok(api) => Some(api),
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(why, "XeSS frame generation: not loaded; frames are presented as they are");
            }
            None
        }
    }
}

unsafe extern "C" fn log(message: *const c_char, level: u32, _: *mut c_void) {
    if message.is_null() {
        return;
    }
    // SAFETY: the SDK passes a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::warn!(%text, "XeSS frame generation");
    } else {
        tracing::info!(%text, "XeSS frame generation");
    }
}

/// The running context: XeSS FG's and XeLL's, the present id both carry, the flags it was made with.
struct Running {
    fg: Handle,
    xell: Handle,
    id: u32,
    flags: u32,
    enabled: bool,
    tagged: bool,
    /// The frame id last given to `xellSleep`.
    slept: Option<u32>,
    meter: Meter,
    /// Shiraz 3.9: the memory it works in, where that is Shiraz's.
    room: Option<crate::intelmem::Room>,
    /// Shiraz 4.1: the queue its pictures are made on, where that is not the one that draws.
    beside: Option<Beside>,
}

/// What a log line every 5 s says of the presents through Intel's swap chain: the times between them, the pictures
/// shown, XeLL's waits, and the frames generation paused for (no inputs, or switched off and on again).
struct Meter {
    start: std::time::Instant,
    last: Option<std::time::Instant>,
    presents: u32,
    shown: u64,
    longest_ms: f32,
    over_50: u32,
    over_100: u32,
    untagged: u32,
    pauses: u32,
    sleep_ms: f64,
    sleep_longest_ms: f32,
}

impl Meter {
    fn new() -> Meter {
        Meter {
            start: std::time::Instant::now(),
            last: None,
            presents: 0,
            shown: 0,
            longest_ms: 0.0,
            over_50: 0,
            over_100: 0,
            untagged: 0,
            pauses: 0,
            sleep_ms: 0.0,
            sleep_longest_ms: 0.0,
        }
    }

    fn presented(&mut self, shown: u32) {
        let now = std::time::Instant::now();
        if let Some(last) = self.last {
            let ms = now.duration_since(last).as_secs_f32() * 1000.0;
            self.longest_ms = self.longest_ms.max(ms);
            self.over_50 += u32::from(ms > 50.0);
            self.over_100 += u32::from(ms > 100.0);
        }
        self.last = Some(now);
        self.presents += 1;
        self.shown += u64::from(shown.max(1));
        let secs = now.duration_since(self.start).as_secs_f64();
        // Shiraz 2.8: every 30 s (5 s before, a sixth of a 2.7 log's lines);
        // its longest gap and counts over 50 and 100 ms cover the 30 s.
        if secs >= 30.0 {
            tracing::info!(
                "XeSS frame generation: {:.1} presents a second, {:.1} pictures shown; between presents longest {:.1} ms, {} over 50 ms, {} over 100 ms; {} without inputs, {} paused; XeLL waited {:.1} ms a present, longest {:.1}",
                f64::from(self.presents) / secs,
                self.shown as f64 / secs,
                self.longest_ms,
                self.over_50,
                self.over_100,
                self.untagged,
                self.pauses,
                self.sleep_ms / f64::from(self.presents.max(1)),
                self.sleep_longest_ms,
            );
            let last = self.last;
            *self = Meter::new();
            self.last = last;
        }
    }
}

// SAFETY: used under the presenter's lock, one thread at a time.
unsafe impl Send for Running {}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shiraz 3.9: memory for generation at this size ([`crate::intelmem`]); `init`: what its swap chain is to be made
/// with, null for the one that is there.
fn room_for(api: &Api, device: &ID3D12Device, fg: Handle, init: *const InitParams, [width, height]: [u32; 2], format: i32) -> Option<crate::intelmem::Room> {
    let (asks, _) = api.memory?;
    let mut needs = Properties::default();
    // SAFETY: a made context, a description alive for the call or none, and room for the answer.
    if unsafe { asks(fg, init, width, height, format, &mut needs) } != SUCCESS {
        return None;
    }
    crate::intelmem::Room::of(device, "frame generation", [needs.temp_buffer_heap_size, needs.temp_texture_heap_size])
}

/// Before the swap chain's buffers take another size: memory for that, where Intel's runtime works in Shiraz's. It
/// takes it during `ResizeBuffers`; the old goes after that, with what this returns ([`Resizing`]).
pub(crate) fn before_resize(device: &ID3D12Device, width: u32, height: u32, format: i32) -> Resizing {
    let mut g = held();
    let (Some(r), Some(api)) = (g.as_mut(), api()) else { return Resizing(None) };
    if let Some(beside) = &mut r.beside {
        beside.settle();
    }
    if r.room.is_none() {
        return Resizing(None);
    }
    let Some((_, new)) = api.memory else { return Resizing(None) };
    let room = room_for(api, device, r.fg, null(), [width, height], format);
    // (None: it makes its own for the new size.)
    let [buffers, textures] = room.as_ref().map_or([null_mut(); 2], crate::intelmem::Room::raw);
    // SAFETY: a made context and live heaps, held in `room` until the next resize is over.
    let code = unsafe { new(r.fg, buffers, 0, textures, 0) };
    if code != SUCCESS {
        tracing::warn!(code, "XeSS frame generation: memory for another window size was not taken");
        // (It goes on with what it has.)
        return Resizing(room);
    }
    Resizing(std::mem::replace(&mut r.room, room))
}

/// The memory frame generation leaves behind with a resize: dropped once `ResizeBuffers` has returned.
pub(crate) struct Resizing(#[expect(dead_code, reason = "held until it is dropped")] Option<crate::intelmem::Room>);

/// Shiraz 4.1: a queue for computing for the pictures Intel's library makes, so that the next frame is drawn meanwhile
/// ([`shiraz_fixes::xess_queue`]), and the fence it waits at for each frame.
struct Beside {
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    value: u64,
}

impl Beside {
    fn new(api: &Api, device: &ID3D12Device) -> Option<Beside> {
        if !shiraz_fixes::xess_queue::wanted() {
            return None;
        }
        // SAFETY: plain creations, and the places of three functions in the live device's own table.
        unsafe {
            let queue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_COMPUTE,
                    Priority: D3D12_COMMAND_QUEUE_PRIORITY_HIGH.0,
                    ..Default::default()
                })
                .ok()?;
            let fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?;
            let newer: ID3D12Device4 = device.cast().ok()?;
            let slots = [
                (&raw const device.vtable().CreateCommandAllocator).cast_mut().cast::<usize>(),
                (&raw const device.vtable().CreateCommandList).cast_mut().cast(),
                (&raw const newer.vtable().CreateCommandList1).cast_mut().cast(),
            ];
            shiraz_fixes::xess_queue::begin(api.library, slots).then_some(Beside { queue, fence, value: 0 })
        }
    }

    /// Until it is through with all it was given; two seconds at the most.
    fn settle(&mut self) {
        self.value += 1;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        // SAFETY: a live queue and its fence.
        unsafe {
            if self.queue.Signal(&self.fence, self.value).is_ok() {
                while self.fence.GetCompletedValue() < self.value && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
            }
        }
    }

    /// Behind all that was sent to `graphics` so far: the frame and what is told of it.
    fn behind(&mut self, graphics: &ID3D12CommandQueue) {
        self.value += 1;
        // SAFETY: live queues and a fence of one device.
        let done = unsafe { graphics.Signal(&self.fence, self.value).and_then(|()| self.queue.Wait(&self.fence, self.value)) };
        if let Err(error) = done {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(%error, "XeSS frame generation: its queue could not be put behind the frame (said once)");
            }
        }
    }
}

/// Intel's proxy swap chain for `hwnd` in place of a plain one, when XeSS FG is asked for; `None` (asked for or
/// not) leaves the plain one to the caller. Depth inverted, motion vectors at render size without jitter: the
/// title's; a frame of another kind is presented without generation.
pub(crate) fn swap_chain(
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
) -> Option<IDXGISwapChain3> {
    if !on() {
        return None;
    }
    let api = api()?;
    if let Some(own) = Beside::new(api, device) {
        if let Some(chain) = made_on(api, factory, device, &own.queue.clone(), hwnd, desc, Some(own)) {
            tracing::info!("XeSS frame generation: its pictures are made on a queue of their own, beside the next frame (SHIRAZ_XESS_FG_QUEUE=0: not)");
            return Some(chain);
        }
        shiraz_fixes::xess_queue::end();
        tracing::warn!("XeSS frame generation: not made on a queue of its own; on the one that draws");
    }
    made_on(api, factory, device, queue, hwnd, desc, None)
}

/// `beside`: `queue` is one for computing alone.
fn made_on(
    api: &'static Api,
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
    beside: Option<Beside>,
) -> Option<IDXGISwapChain3> {
    let mut xell = null_mut();
    // SAFETY: the host device and room for the handle.
    if unsafe { (api.xell_create)(device.as_raw(), &mut xell) } != SUCCESS || xell.is_null() {
        tracing::warn!("XeSS frame generation: XeLL could not be made; presenting without it");
        return None;
    }
    // SAFETY: a made XeLL context. Latency reduction on (`bLowLatencyMode`, bit 0): Intel's swap chain generates
    // nothing while it is off ("Frame generation will be disabled if XeLL is not initialized and enabled",
    // xess_fg_developer_guide); each frame id is first given to `xellSleep` ([`sleep`]).
    unsafe { (api.xell_sleep_mode)(xell, &SleepParams { minimum_interval_us: 0, bits: 1 }) };
    let mut fg = null_mut();
    // SAFETY: as above.
    if unsafe { (api.create)(device.as_raw(), &mut fg) } != SUCCESS || fg.is_null() {
        tracing::warn!("XeSS frame generation: not supported on this device; presenting without it");
        return None;
    }
    let flags = INIT_INVERTED_DEPTH;
    let params = |[buffers, textures]: [*mut c_void; 2]| InitParams {
        application_swap_chain: null_mut(),
        init_flags: flags,
        // The most the card offers (a fixed number past it is refused: "invalid argument" off Intel cards, which
        // offer one); the multiplier asked is set below within it.
        max_interpolated_frames: u32::MAX,
        creation_node_mask: 0,
        visible_node_mask: 0,
        temp_buffer_heap: buffers,
        buffer_heap_offset: 0,
        temp_texture_heap: textures,
        texture_heap_offset: 0,
        pipeline_library: null_mut(),
        ui_mode: UI_MODE_BACKBUFFER_HUDLESS,
    };
    let mut chain = null_mut();
    let before = crate::hostmem::card_in_use();
    let nothing = [null_mut(); 2];
    let mut room = room_for(api, device, fg, &params(nothing), [desc.Width, desc.Height], desc.Format.0);
    // SAFETY: live handles; the description, factory and queue outlive the call.
    let code = unsafe {
        (api.set_logging)(fg, LOG_WARNING, log, null_mut());
        (api.set_latency)(fg, xell);
        let init = |heaps| (api.init_from_desc)(fg, hwnd, desc, null(), queue.as_raw(), factory.as_raw(), &params(heaps));
        let mut code = init(room.as_ref().map_or(nothing, crate::intelmem::Room::raw));
        if code != SUCCESS && room.take().is_some() {
            tracing::warn!(code, "XeSS frame generation: not begun in Shiraz's memory; it makes its own");
            code = init(nothing);
        }
        if code == SUCCESS { (api.swap_chain_ptr)(fg, &IDXGISwapChain4::IID, &mut chain) } else { code }
    };
    if code != SUCCESS || chain.is_null() {
        tracing::warn!(code, "XeSS frame generation: its swap chain could not be made; presenting without it");
        return None;
    }
    crate::hostmem::runtime_start(crate::hostmem::Runtime::XeSSFrameGeneration, before);
    let mut props = Properties::default();
    // SAFETY: a made context and room for the answer.
    unsafe { (api.properties)(fg, &mut props) };
    // Off at the start (Shiraz 2.9, [`live`]): made for 2x, generating once F10 turns it on. The number of
    // generated frames is set here only: on NVIDIA and AMD Intel's swap chain makes one at most anyway.
    let wanted = asked().max(2);
    let interpolated = (wanted - 1).min(props.max_supported_interpolations.max(1));
    let most = props.max_supported_interpolations.saturating_add(1);
    let actual = interpolated.saturating_add(1);
    if wanted > most {
        CAPPED_TO.store(actual, Relaxed);
        tracing::warn!(
            asked = wanted,
            most,
            "XeSS frame generation: requested {}x, but Intel libxess_fg caps non-Intel GPUs at {}x (3x/4x require Intel Arc); running at {}x",
            wanted,
            most,
            actual,
        );
    } else {
        CAPPED_TO.store(0, Relaxed);
    }
    // SAFETY: as above.
    unsafe { (api.set_interpolated)(fg, interpolated) };
    // SAFETY: the SDK hands out an IDXGISwapChain4 with a reference for us.
    let swap_chain: IDXGISwapChain3 = match unsafe { IDXGISwapChain4::from_raw(chain) }.cast() {
        Ok(sc) => sc,
        Err(e) => {
            tracing::warn!(error = %e, "XeSS frame generation: swap chain did not cast to IDXGISwapChain3; presenting without it");
            return None;
        }
    };
    tracing::info!(
        version = VERSION.get().map_or("?", String::as_str),
        asked = asked(),
        most = props.max_supported_interpolations.saturating_add(1),
        multiplier = interpolated.saturating_add(1),
        live = live() && env_asked().is_none(),
        "XeSS frame generation: its swap chain presents (Shiraz 2.9: F10 turns generation on and off during play; \
         SHIRAZ_XEFG_LIVE=0 fixes it at the start)"
    );
    *held() = Some(Running { fg, xell, id: 0, flags, enabled: false, tagged: false, slept: None, meter: Meter::new(), room, beside });
    SHOWN_EACH.store(0, Relaxed);
    PRESENTS.store(true, Release);
    Some(swap_chain)
}

fn flat(m: [[f32; 4]; 4]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for (i, row) in m.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(row);
    }
    out
}

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Tags the frame about to be presented, on `list` (the one that copies it into the back buffer): its depth and
/// motion vectors, `hudless` (the picture before the interface planes, in `hudless_state`, `size`) and constants.
/// Without inputs (no dispatch of the layer's upscaler this frame) generation pauses.
///
/// Returns the depth and motion vector copies tagged: the caller holds them on the list until it has run. Intel's
/// swap chain records its reads of them into `list` (valid only now), and the copies' other holders (the layer's
/// slot, the title's list that wrote them) may let go of them before this list runs: a new pair is made when the
/// title's textures change size, and the title's list is reset once it has landed, while this one may still wait
/// on the card. Without this hold the card could read freed memory.
#[must_use]
pub(crate) fn tag(
    list: &ID3D12GraphicsCommandList,
    hudless: &ID3D12Resource,
    hudless_state: D3D12_RESOURCE_STATES,
    size: [u32; 2],
) -> Option<[ID3D12Resource; 2]> {
    let mut running = held();
    let r = running.as_mut()?;
    let api = api()?;
    let id = r.id;
    sleep(api, r);
    // SAFETY: a live XeLL context; markers of the frame's id.
    unsafe {
        for marker in [XELL_SIMULATION_START, XELL_SIMULATION_END, XELL_RENDERSUBMIT_START] {
            (api.xell_marker)(r.xell, id, marker);
        }
    }
    r.tagged = false;
    // Shiraz 2.9: generation switched off in F10 (or off at the start): presented as in a menu, with no inputs.
    if asked() == 0 {
        // Inputs a frame gathered before the switch are let go of here.
        drop(crate::dlssfg::take_for_xefg());
        r.meter.untagged += 1;
        set_enabled(api, r, false);
        return None;
    }
    let Some(input) = crate::dlssfg::take_for_xefg() else {
        r.meter.untagged += 1;
        set_enabled(api, r, false);
        return None;
    };
    let want = (if input.depth_inverted { INIT_INVERTED_DEPTH } else { 0 })
        | (if input.vectors_jittered { INIT_JITTERED_MV } else { 0 })
        | (if input.vectors_at_output { INIT_HIGH_RES_MV } else { 0 });
    if want != r.flags {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(made = r.flags, frame = want, "XeSS frame generation: the frame's motion vectors or depth are of another kind; presented as they are (said once)");
        }
        set_enabled(api, r, false);
        return None;
    }
    let tag = |kind: u32, res: &ID3D12Resource, size: [u32; 2], state: D3D12_RESOURCE_STATES| ResourceData {
        kind,
        validity: RV_ONLY_NOW,
        base: [0, 0],
        size,
        resource: res.as_raw(),
        incoming_state: state.0,
    };
    let rest = crate::dlssfg::XEFG_INPUT_STATE;
    let (view, projection) = input.camera.map_or((IDENTITY, IDENTITY), |(v, p)| (flat(v), flat(p)));
    let constants = FrameConstants {
        view,
        projection,
        jitter: input.jitter,
        motion_scale: input.vectors_scale,
        reset_history: u32::from(input.reset || !r.enabled),
        frame_render_time: 0.0,
    };
    let raw = list.as_raw();
    // SAFETY: a live context and an open list; the resources live until the list has run (the frame's copies are
    // kept by the next frame's dispatch only after this present).
    let code = unsafe {
        let mut code = (api.tag_resource)(r.fg, raw, id, &tag(RES_DEPTH, &input.depth, input.vectors_size, rest));
        if code == SUCCESS {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_MOTION_VECTOR, &input.vectors, input.vectors_size, rest));
        }
        if code == SUCCESS {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_HUDLESS_COLOR, hudless, size, hudless_state));
        }
        if code == SUCCESS {
            code = (api.tag_constants)(r.fg, id, &constants);
        }
        code
    };
    if code != SUCCESS {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(code, "XeSS frame generation: a frame could not be tagged; presented as it is (said once)");
        }
        set_enabled(api, r, false);
        // Some may have been tagged (recorded into the list) before the failure.
        return Some([input.depth, input.vectors]);
    }
    r.tagged = true;
    set_enabled(api, r, true);
    Some([input.depth, input.vectors])
}

/// XeLL's wait before the frame of `r.id`, once per id: the first XeLL call with a new id while latency reduction is on.
fn sleep(api: &Api, r: &mut Running) {
    if r.slept != Some(r.id) {
        let started = std::time::Instant::now();
        // SAFETY: a live XeLL context.
        unsafe { (api.xell_sleep)(r.xell, r.id) };
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        r.meter.sleep_ms += f64::from(ms);
        r.meter.sleep_longest_ms = r.meter.sleep_longest_ms.max(ms);
        r.slept = Some(r.id);
    }
}

fn set_enabled(api: &Api, r: &mut Running, on: bool) {
    if r.enabled != on {
        // SAFETY: a live context.
        unsafe { (api.set_enabled)(r.fg, u32::from(on)) };
        r.enabled = on;
        if !on {
            r.meter.pauses += 1;
            SHOWN_EACH.store(0, Relaxed);
        }
    }
}

/// Right before the present call: the frame's id handed to the swap chain. `graphics`: the queue the frame went to.
pub(crate) fn before_present(graphics: &ID3D12CommandQueue) {
    let mut running = held();
    // Not running: nothing to load (the loader's "not loaded" line is for a run that asked).
    let Some(r) = running.as_mut() else { return };
    if let Some(beside) = &mut r.beside {
        beside.behind(graphics);
    }
    let Some(api) = api() else { return };
    // SAFETY: live contexts.
    unsafe {
        (api.xell_marker)(r.xell, r.id, XELL_RENDERSUBMIT_END);
        (api.set_present_id)(r.fg, r.id);
        (api.xell_marker)(r.xell, r.id, XELL_PRESENT_START);
    }
}

/// Right after the present call: what the present showed.
pub(crate) fn after_present() {
    let mut running = held();
    let Some(r) = running.as_mut() else { return };
    let Some(api) = api() else { return };
    let mut status = PresentStatus::default();
    // SAFETY: live contexts and room for the answer.
    unsafe {
        (api.xell_marker)(r.xell, r.id, XELL_PRESENT_END);
        (api.last_status)(r.fg, &mut status);
    }
    r.id = r.id.wrapping_add(1);
    r.meter.presented(status.frames_presented);
    crate::dlssfg::xess_showed(status.frames_presented);
    // The next frame starts here on the presenting thread: XeLL's wait for it.
    sleep(api, r);
    if r.enabled && status.frame_gen_result < 0 {
        // Said for the first few: generation is enabled again at the next tagged frame, so a lasting failure would
        // otherwise say it every other frame.
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 20 {
            tracing::warn!(result = status.frame_gen_result, "XeSS frame generation: generating failed; paused for this frame");
        }
        set_enabled(api, r, false);
        return;
    }
    if status.frames_presented > 1 {
        if GENERATED.fetch_add(u64::from(status.frames_presented - 1), Relaxed) == 0 {
            tracing::info!(shown = status.frames_presented, "XeSS frame generation: generating");
        }
        SHOWN_EACH.store(status.frames_presented, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With Intel's files at hand (`LARP_XESS_PATH`, `LARP_XESS_FG=2`, `SHIRAZ_TEST_XESS=1`: CI's own step): generation's
    /// swap chain is made in memory of Shiraz's and takes other memory with another size. On Windows' software card.
    #[test]
    fn intels_frame_generation_works_in_our_memory() {
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
        };
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW};
        if std::env::var("SHIRAZ_TEST_XESS").as_deref() != Ok("1") {
            return;
        }
        let Some((device, queue)) = crate::zeroheap::tests::warp() else { return };
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: 1280,
            Height: 720,
            Format: DXGI_FORMAT_R10G10B10A2_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        // SAFETY: a window of a class of Windows' own, and a plain factory.
        let (window, factory) = unsafe {
            let style = (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW);
            let class = windows::core::w!("STATIC");
            (
                CreateWindowExW(style.0, class, class, style.1, 0, 0, 1280, 720, None, None, None, None).expect("a window"),
                CreateDXGIFactory1::<IDXGIFactory2>().expect("a factory"),
            )
        };
        let Some(chain) = swap_chain(&factory, &device, &queue, window, &desc) else {
            println!("xefg: no swap chain of Intel's on this card");
            return;
        };
        assert!(held().as_ref().is_some_and(|r| r.room.is_some()), "made, and in our memory");
        let before = before_resize(&device, 1920, 1080, desc.Format.0);
        // SAFETY: nobody has a buffer of it.
        unsafe { chain.ResizeBuffers(3, 1920, 1080, desc.Format, DXGI_SWAP_CHAIN_FLAG(0)) }.expect("another size");
        drop(before);
        assert!(held().as_ref().is_some_and(|r| r.room.is_some()), "in our memory still");
        println!("xefg: made in our memory, and in another size");
        // Shiraz 4.1: a dozen frames of a grey picture that does not move, its pictures between them made on a queue of their own.
        assert!(held().as_ref().is_some_and(|r| r.beside.is_some()), "this build of the library is the known one, and has its own queue");
        let (made, last) = frames(&device, &queue, &chain, [1920, 1080], 12);
        println!("xefg: beside the drawing, 12 frames: {made} pictures made between them, the last answer {last}");
        // SAFETY: a live device.
        unsafe { device.GetDeviceRemovedReason() }.expect("the card is there after pictures on a queue for computing");
    }

    /// Presents `n` frames with all that generation wants; how many pictures there were between them, and its last answer.
    fn frames(device: &ID3D12Device, queue: &ID3D12CommandQueue, chain: &IDXGISwapChain3, [width, height]: [u32; 2], n: u32) -> (u32, i32) {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
        const REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COMMON;
        let texture = |format, flags| {
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width.into(),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: a plain creation.
            unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, REST, None, &mut made) }.expect("a texture");
            made.expect("a texture")
        };
        let depth = texture(DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_NONE);
        let vectors = texture(DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_NONE);
        let picture = texture(DXGI_FORMAT_R10G10B10A2_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET);
        let api = api().expect("loaded");
        // SAFETY (to the end): objects of the test's own, each used once the card is through with it.
        unsafe {
            let memory: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &memory, None).unwrap();
            list.Close().unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let (mut made, mut last) = (0, 0);
            for k in 0..n {
                memory.Reset().unwrap();
                list.Reset(&memory, None).unwrap();
                let back: ID3D12Resource = chain.GetBuffer(chain.GetCurrentBackBufferIndex()).unwrap();
                let turn = |to_copy: bool| {
                    let (a, b) = if to_copy { (REST, D3D12_RESOURCE_STATE_COPY_DEST) } else { (D3D12_RESOURCE_STATE_COPY_DEST, REST) };
                    let barrier = D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                                pResource: std::mem::transmute_copy(&back),
                                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                                StateBefore: a,
                                StateAfter: b,
                            }),
                        },
                        ..Default::default()
                    };
                    list.ResourceBarrier(&[barrier]);
                };
                turn(true);
                list.CopyResource(&back, &picture);
                turn(false);
                {
                    let mut running = held();
                    let r = running.as_mut().expect("it runs");
                    sleep(api, r);
                    for marker in [XELL_SIMULATION_START, XELL_SIMULATION_END, XELL_RENDERSUBMIT_START] {
                        (api.xell_marker)(r.xell, r.id, marker);
                    }
                    let size = [width, height];
                    for (kind, of) in [(RES_DEPTH, &depth), (RES_MOTION_VECTOR, &vectors), (RES_HUDLESS_COLOR, &picture)] {
                        let data = ResourceData { kind, validity: RV_ONLY_NOW, base: [0, 0], size, resource: of.as_raw(), incoming_state: REST.0 };
                        assert_eq!((api.tag_resource)(r.fg, list.as_raw(), r.id, &data), SUCCESS, "input {kind}");
                    }
                    let constants = FrameConstants {
                        view: IDENTITY,
                        projection: IDENTITY,
                        jitter: [0.0; 2],
                        motion_scale: [1.0; 2],
                        reset_history: u32::from(k == 0),
                        frame_render_time: 0.0,
                    };
                    assert_eq!((api.tag_constants)(r.fg, r.id, &constants), SUCCESS);
                    r.tagged = true;
                    set_enabled(api, r, true);
                }
                list.Close().unwrap();
                queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
                before_present(queue);
                chain.Present(0, DXGI_PRESENT(0)).ok().expect("a present");
                after_present();
                let mut status = PresentStatus::default();
                (api.last_status)(held().as_ref().expect("it runs").fg, &mut status);
                made += status.frames_presented.saturating_sub(1);
                last = status.frame_gen_result;
                queue.Signal(&fence, u64::from(k) + 1).unwrap();
                fence.SetEventOnCompletion(u64::from(k) + 1, windows::Win32::Foundation::HANDLE::default()).unwrap();
            }
            (made, last)
        }
    }
}
