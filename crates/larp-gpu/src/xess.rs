//! Intel XeSS super resolution in place of the title's FidelityFX upscaler:
//! the third answer of [`crate::dlss`], whose entry points pass a context
//! made for XeSS here. XeSS takes what DLSS takes (colour, depth, motion
//! vectors at the render size, the jitter in pixels, a reset), so a
//! dispatch is the title's FidelityFX description read as the DLSS path
//! reads it and recorded by Intel's runtime into the title's host list
//! where the dispatch stands.
//!
//! The runtime is Intel's `libxess.dll` (XeSS SDK, `xess.h`,
//! `xess_d3d12.h`), loaded by path from `xess\` beside `vodka.exe`,
//! `vodka.exe`'s own folder, or the folder `LARP_XESS_PATH` names. It runs
//! on any D3D12 card with shader model 6.4 (the DP4a path off Intel cards).
//!
//! What the SDK's guide (`xess_sr_developer_guide_english.md`) asks, and
//! how the title's description gives it:
//! - inputs in `NON_PIXEL_SHADER_RESOURCE`, the output in
//!   `UNORDERED_ACCESS`: the states the DLSS path puts them in
//!   ([`crate::dlss::input_resource`], [`crate::dlss::output_resource`]);
//!   the runtime records no barriers of its own on them.
//! - the jitter in pixels, in `[-0.5, 0.5]`, as applied to the projection
//!   (`[2][0] += Jx * 2 / W`, `[2][1] -= Jy * 2 / H`): FidelityFX's
//!   convention, passed as the title states it (`LARP_XESS_JITTER=negate`
//!   flips it, to look for a sign slip).
//! - motion vectors from the current frame to the last in pixels at the
//!   render size, scaled by `xessSetVelocityScale`: the description's
//!   motion vector scale.
//! - pre-exposed colour: the inverse of the pre-exposure as the exposure
//!   multiplier.
//! - the input size within the quality preset's range: the preset is
//!   picked from the title's largest render size against its output size
//!   ([`preset`]), and each dispatch passes its render size.
//!
//! The context is initialised at the first dispatch, when it is known
//! whether the title hands an exposure texture; its pipelines are built
//! (blocking) when the title makes its context, at its start or reset.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::Interface;

use crate::object::This;

/// `xess_context_handle_t`.
type Handle = *mut c_void;

/// `xess_version_t`.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

/// `xess_d3d12_init_params_t` (packed to 8, as `repr(C)` lays it out).
#[repr(C)]
struct InitParams {
    output: [u32; 2],
    quality: i32,
    flags: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
}

/// `xess_properties_t`: how much memory a context of an output size works in.
#[repr(C)]
#[derive(Default)]
struct Properties {
    descriptors: u32,
    temp_buffer_heap_size: u64,
    temp_texture_heap_size: u64,
}

/// `xess_d3d12_execute_params_t`.
#[repr(C)]
struct ExecuteParams {
    color: *mut c_void,
    velocity: *mut c_void,
    depth: *mut c_void,
    exposure_scale: *mut c_void,
    responsive_mask: *mut c_void,
    output: *mut c_void,
    jitter: [f32; 2],
    exposure: f32,
    reset_history: u32,
    input: [u32; 2],
    color_base: [u32; 2],
    velocity_base: [u32; 2],
    depth_base: [u32; 2],
    responsive_mask_base: [u32; 2],
    reserved0: [u32; 2],
    output_base: [u32; 2],
    descriptor_heap: *mut c_void,
    descriptor_heap_offset: u32,
}

const _: () = {
    assert!(std::mem::size_of::<InitParams>() == 64);
    assert!(std::mem::offset_of!(InitParams, temp_buffer_heap) == 24);
    assert!(std::mem::size_of::<Properties>() == 24);
    assert!(std::mem::offset_of!(ExecuteParams, jitter) == 48);
    assert!(std::mem::offset_of!(ExecuteParams, input) == 64);
    assert!(std::mem::offset_of!(ExecuteParams, descriptor_heap) == 120);
    assert!(std::mem::size_of::<ExecuteParams>() == 136);
};

/// `xess_result_t`: success, and the warnings (above 0) that are not
/// failures.
const SUCCESS: i32 = 0;

/// `xess_init_flags_t`.
const HIGH_RES_MV: u32 = 1 << 0;
const INVERTED_DEPTH: u32 = 1 << 1;
const EXPOSURE_SCALE_TEXTURE: u32 = 1 << 2;
const LDR_INPUT_COLOR: u32 = 1 << 6;
const JITTERED_MV: u32 = 1 << 7;
const ENABLE_AUTOEXPOSURE: u32 = 1 << 8;

/// `FFX_UPSCALE_ENABLE_*` create flags of the title's description.
const FFX_HDR: u32 = 1 << 0;
const FFX_DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const FFX_MV_JITTERED: u32 = 1 << 2;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

/// `ffxReturnCode_t` values the title is answered with.
const FFX_OK: u32 = 0;
const FFX_ERROR: u32 = 1;

type GetVersion = unsafe extern "C" fn(*mut Version) -> i32;
type CreateContext = unsafe extern "C" fn(device: *mut c_void, context: *mut Handle) -> i32;
type BuildPipelines = unsafe extern "C" fn(Handle, library: *mut c_void, blocking: bool, flags: u32) -> i32;
type Init = unsafe extern "C" fn(Handle, *const InitParams) -> i32;
type Execute = unsafe extern "C" fn(Handle, list: *mut c_void, *const ExecuteParams) -> i32;
type DestroyContext = unsafe extern "C" fn(Handle) -> i32;
type SetPair = unsafe extern "C" fn(Handle, f32, f32) -> i32;
type SetOne = unsafe extern "C" fn(Handle, f32) -> i32;
/// `xess_2d_t`, then `xess_properties_t`.
type GetProperties = unsafe extern "C" fn(Handle, output: *const [u32; 2], *mut Properties) -> i32;
type LogCallback = unsafe extern "C" fn(message: *const std::ffi::c_char, level: i32);
type SetLogging = unsafe extern "C" fn(Handle, level: i32, Option<LogCallback>) -> i32;

/// The runtime's exports.
struct Api {
    create: CreateContext,
    build: BuildPipelines,
    init: Init,
    execute: Execute,
    destroy: DestroyContext,
    velocity_scale: SetPair,
    exposure_multiplier: SetOne,
    logging: SetLogging,
    /// Not there: the runtime makes its own memory.
    properties: Option<GetProperties>,
}

static API: OnceLock<Api> = OnceLock::new();

/// The runtime's version, as `xessGetVersion` names it.
static VERSION: OnceLock<String> = OnceLock::new();

/// The version of the runtime [`prepare`] loaded, where it is ready.
pub fn version() -> Option<String> {
    if ready() { VERSION.get().cloned() } else { None }
}

/// Since the start: contexts made, refused, released; since the last
/// report: executions, failed ones, ones with nothing recorded.
static CREATED: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
static DESTROYED: AtomicU64 = AtomicU64::new(0);
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);

/// The library's file name.
const LIBRARY: &str = "libxess.dll";

/// The library to load: in the folder `LARP_XESS_PATH` names; without it,
/// the first of `xess\` beside `vodka.exe` and `vodka.exe`'s own folder that
/// holds one.
fn library_path() -> Result<String, String> {
    if let Some(folder) = std::env::var("LARP_XESS_PATH").ok().filter(|p| !p.trim().is_empty()) {
        return Ok(format!(r"{}\{LIBRARY}", folder.trim_end_matches(['\\', '/'])));
    }
    let program = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    [program.as_ref().map(|p| p.join("xess")), program]
        .into_iter()
        .flatten()
        .map(|folder| folder.join(LIBRARY))
        .find(|file| file.is_file())
        .map(|file| file.display().to_string())
        .ok_or_else(|| format!("Could not find {LIBRARY} beside vodka.exe or in its xess subfolder. Set LARP_XESS_PATH to the folder containing {LIBRARY}."))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn export(module: usize, name: &std::ffi::CStr) -> Result<usize, String> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    // SAFETY: a loaded module and a terminated name.
    match unsafe { GetProcAddress(module as _, name.as_ptr().cast()) } {
        Some(f) => Ok(f as usize),
        None => Err(format!("{LIBRARY} has no {}", name.to_string_lossy())),
    }
}

/// Loads the runtime once the host device is made and makes a context on
/// it to see that the card takes XeSS. Ok: the line to print; Err: why
/// XeSS is not used. Calling again returns the first answer.
pub fn prepare() -> Result<String, String> {
    static ANSWER: OnceLock<Result<String, String>> = OnceLock::new();
    // (asked before the host device is made: not answered for good, as
    // the next ask may come once it is)
    if ANSWER.get().is_none() && crate::host::host().is_none() {
        return Err("no host D3D12 device yet".to_owned());
    }
    ANSWER.get_or_init(load).clone()
}

/// XeSS can answer: [`prepare`] found the runtime and the card takes it.
/// The first call loads it (larp loads XeSS only once it is asked for, so
/// a run that never picks it never touches Intel's runtime).
pub fn ready() -> bool {
    prepare().is_ok()
}

/// The runtime is loaded (a [`prepare`] went well); never loads it.
pub fn loaded() -> bool {
    API.get().is_some()
}

fn load() -> Result<String, String> {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let host = crate::host::host().ok_or("no host D3D12 device")?;
    let path = library_path()?;
    let w = wide(&path);
    // SAFETY: a terminated path.
    let module = unsafe { LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return Err(format!("{LIBRARY} at {path} did not load"));
    }
    let module = module as usize;
    let get_version = export(module, c"xessGetVersion")?;
    // SAFETY: the library's exports, of these signatures (`xess.h`,
    // `xess_d3d12.h`).
    let api = unsafe {
        Api {
            create: std::mem::transmute::<usize, CreateContext>(export(module, c"xessD3D12CreateContext")?),
            build: std::mem::transmute::<usize, BuildPipelines>(export(module, c"xessD3D12BuildPipelines")?),
            init: std::mem::transmute::<usize, Init>(export(module, c"xessD3D12Init")?),
            execute: std::mem::transmute::<usize, Execute>(export(module, c"xessD3D12Execute")?),
            destroy: std::mem::transmute::<usize, DestroyContext>(export(module, c"xessDestroyContext")?),
            velocity_scale: std::mem::transmute::<usize, SetPair>(export(module, c"xessSetVelocityScale")?),
            exposure_multiplier: std::mem::transmute::<usize, SetOne>(export(module, c"xessSetExposureMultiplier")?),
            logging: std::mem::transmute::<usize, SetLogging>(export(module, c"xessSetLoggingCallback")?),
            properties: export(module, c"xessGetProperties").ok().map(|f| std::mem::transmute::<usize, GetProperties>(f)),
        }
    };
    let mut version = Version::default();
    // SAFETY: the export, of this signature; it writes the version.
    let result = unsafe { std::mem::transmute::<usize, GetVersion>(get_version)(&mut version) };
    let version = if result == SUCCESS {
        format!("{}.{}.{}", version.major, version.minor, version.patch)
    } else {
        "?".to_owned()
    };
    // A context made and dropped: the runtime says here whether the card
    // takes XeSS (an unsupported device or driver is refused at once).
    let mut probe: Handle = std::ptr::null_mut();
    // SAFETY: the host device and an out pointer.
    let result = unsafe { (api.create)(host.device.as_raw(), &mut probe) };
    if result < SUCCESS || probe.is_null() {
        return Err(format!("XeSS {version} at {path} takes no context on this card ({})", result_name(result)));
    }
    // SAFETY: the context just made.
    unsafe { (api.destroy)(probe) };
    let _ = API.set(api);
    let _ = VERSION.set(version.clone());
    Ok(format!("XeSS {version} at {path}"))
}

fn result_name(result: i32) -> String {
    let name = match result {
        1 => "warning: nonexisting folder",
        2 => "warning: old driver",
        0 => "success",
        -1 => "unsupported device",
        -2 => "unsupported driver",
        -3 => "uninitialized",
        -4 => "invalid argument",
        -5 => "device out of memory",
        -6 => "device error",
        -7 => "not implemented",
        -8 => "invalid context",
        -9 => "operation in progress",
        -10 => "unsupported",
        -11 => "cannot load library",
        -12 => "wrong call order",
        _ => "unknown",
    };
    format!("{result}, {name}")
}

/// The runtime's messages, warnings and errors, into the log.
unsafe extern "C" fn log(message: *const std::ffi::c_char, level: i32) {
    if message.is_null() {
        return;
    }
    // SAFETY: a terminated string the runtime passes for the call.
    let text = unsafe { std::ffi::CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::error!("XeSS: {text}");
    } else {
        tracing::warn!("XeSS: {text}");
    }
}

/// `xess_quality_settings_t` for a ratio of output to render size: the
/// preset (named as Intel names them: its "balanced" is 2 to 1, what the
/// title and F10 call performance) whose range of input sizes (`xess_sr_developer_guide`, "Dynamic
/// Input Resolution", XeSS 1.3 and later) holds it, the tightest first.
fn preset(ratio: f32) -> (i32, &'static str) {
    match ratio {
        r if r <= 1.01 => (106, "native anti-aliasing"),
        r if r <= 1.51 => (104, "ultra quality"),
        r if r <= 1.71 => (103, "quality"),
        r if r <= 2.01 => (102, "balanced"),
        r if r <= 2.31 => (101, "performance"),
        _ => (100, "ultra performance"),
    }
}

/// A context of the runtime's, destroyed when the last list that recorded
/// with it has run (each holds a share).
struct Runtime {
    handle: Handle,
    /// What the context runs with, once initialised: its init flags, and
    /// the last velocity scale and exposure multiplier set.
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    initialised: Option<u32>,
    velocity_scale: [f32; 2],
    exposure_multiplier: f32,
    /// A dispatch since the context was initialised: the first resets the
    /// history.
    evaluated: bool,
    /// Shiraz 3.9: the memory it works in, where that is Shiraz's.
    room: Option<crate::intelmem::Room>,
}

// SAFETY: the runtime's context is used under `state`'s lock alone.
unsafe impl Send for Runtime {}
unsafe impl Sync for Runtime {}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(api) = API.get() {
            // SAFETY: a context the runtime made; no list that recorded
            // with it is still to run (each held a share).
            unsafe { (api.destroy)(self.handle) };
            DESTROYED.fetch_add(1, Relaxed);
            crate::hostmem::runtime_gone(crate::hostmem::Runtime::XeSS);
            let room = self.state.get_mut().unwrap_or_else(|e| e.into_inner()).room.take();
            if let (Some(room), Some(host)) = (room, crate::host::host()) {
                crate::intelmem::give_back(&host.device, room);
            }
        }
    }
}

/// The XeSS side of a context the title made: none where the runtime
/// refused it.
pub(crate) struct Context {
    runtime: Option<Arc<Runtime>>,
    /// The title's create flags, largest render size and output size.
    flags: u32,
    max_render: [u32; 2],
    output: [u32; 2],
    quality: i32,
}

/// The init flags for the title's create flags, with or without the
/// title's exposure texture.
fn init_flags(ffx_flags: u32, exposure_texture: bool) -> u32 {
    let mut flags = 0;
    if ffx_flags & FFX_HDR == 0 {
        flags |= LDR_INPUT_COLOR;
    }
    if ffx_flags & FFX_DISPLAY_RESOLUTION_MV != 0 {
        flags |= HIGH_RES_MV;
    }
    if ffx_flags & FFX_MV_JITTERED != 0 {
        flags |= JITTERED_MV;
    }
    if ffx_flags & FFX_DEPTH_INVERTED != 0 {
        flags |= INVERTED_DEPTH;
    }
    if exposure_texture && ffx_flags & FFX_AUTO_EXPOSURE == 0 {
        flags |= EXPOSURE_SCALE_TEXTURE;
    } else {
        flags |= ENABLE_AUTOEXPOSURE;
    }
    flags
}

/// `ffxCreateContext` for XeSS: a runtime context for the title's flags and
/// sizes (`ffxCreateContextDescUpscale`: flags at 0x10, the largest render
/// size at 0x14, the output size at 0x1C), its pipelines built now.
pub(crate) fn create(desc: *const u8) -> (Context, u32) {
    let read = |offset: usize| -> u32 {
        // SAFETY: a field of the title's description.
        unsafe { desc.add(offset).cast::<u32>().read_unaligned() }
    };
    let flags = read(0x10);
    let max_render = [read(0x14), read(0x18)];
    let output = [read(0x1C), read(0x20)];
    let ratio = (output[0] as f32 / max_render[0].max(1) as f32).max(output[1] as f32 / max_render[1].max(1) as f32);
    let (quality, quality_name) = preset(ratio);
    let mut ctx = Context { runtime: None, flags, max_render, output, quality };
    let refused = |why: String| {
        REFUSED.fetch_add(1, Relaxed);
        tracing::error!("XeSS: the title's upscaler context was not made: {why}; its dispatches record nothing");
    };
    let (Some(api), Some(host)) = (API.get(), crate::host::host()) else {
        refused("no XeSS runtime or host device".to_owned());
        return (ctx, FFX_ERROR);
    };
    let mut handle: Handle = std::ptr::null_mut();
    // SAFETY: the host device and an out pointer.
    let result = unsafe { (api.create)(host.device.as_raw(), &mut handle) };
    if result < SUCCESS || handle.is_null() {
        refused(format!("the runtime refused it ({})", result_name(result)));
        return (ctx, FFX_ERROR);
    }
    // SAFETY: the context just made; a callback that lives for the program.
    unsafe { (api.logging)(handle, 2, Some(log)) };
    let runtime = Arc::new(Runtime { handle, state: Mutex::new(State::default()) });
    CREATED.fetch_add(1, Relaxed);
    // The pipelines for the flags the first dispatch most likely asks (no
    // exposure texture where the title asks for auto exposure), built
    // before the title's first frame needs them.
    let predicted = init_flags(flags, flags & FFX_AUTO_EXPOSURE == 0);
    let started = std::time::Instant::now();
    // SAFETY: a context the runtime made, no pipeline library.
    let built = unsafe { (api.build)(handle, std::ptr::null_mut(), true, predicted) };
    tracing::info!(
        flags = format_args!("{flags:#x}"),
        max_render = format_args!("{}x{}", max_render[0], max_render[1]),
        output = format_args!("{}x{}", output[0], output[1]),
        intels_preset = quality_name,
        pipelines = %result_name(built),
        build_ms = started.elapsed().as_millis() as u64,
        "XeSS: the title's upscaler context made"
    );
    ctx.runtime = Some(runtime);
    (ctx, FFX_OK)
}

/// Shiraz 3.9: memory for a context of this output size ([`crate::intelmem`]).
fn own_memory(api: &Api, handle: Handle, output: [u32; 2]) -> Option<crate::intelmem::Room> {
    let mut asks = Properties::default();
    // SAFETY: a context the runtime made, and room for the answer.
    let said = unsafe { (api.properties?)(handle, &output, &mut asks) };
    if said < SUCCESS {
        return None;
    }
    let host = crate::host::host()?;
    crate::intelmem::Room::of(&host.device, "upscaler", [asks.temp_buffer_heap_size, asks.temp_texture_heap_size])
}

fn once_failed(what: &str, result: i32) {
    FAILED.fetch_add(1, Relaxed);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::error!(
            what,
            result = %result_name(result),
            "XeSS: a call failed; the title's upscaled picture is not written (said once; counted)"
        );
    }
}

/// What a dispatch hands XeSS, read from the title's description by
/// [`crate::dlss::dispatch`].
pub(crate) struct Dispatch {
    pub color: This,
    pub depth: This,
    pub vectors: This,
    pub exposure: This,
    pub output: This,
    pub jitter: [f32; 2],
    pub vectors_scale: [f32; 2],
    pub render: [u32; 2],
    pub upscale: [u32; 2],
    pub pre_exposure: f32,
    pub reset: bool,
}

/// The jitter as the library takes it: half a pixel to either side at most, its
/// sign kept, and none where it is no number. (After Mandy `cb1b7d8d8`,
/// GPL-3.0-or-later.)
fn bounded(jitter: [f32; 2]) -> [f32; 2] {
    jitter.map(|j| if j.is_finite() { j.clamp(-0.5, 0.5) } else { 0.0 })
}

#[cfg(test)]
#[test]
fn the_jitter_stays_within_half_a_pixel_and_keeps_its_sign() {
    assert_eq!(bounded([-0.25, 0.375]), [-0.25, 0.375]);
    assert_eq!(bounded([0.5, -0.5]), [0.5, -0.5]);
    assert_eq!(bounded([-0.75, 30.0]), [-0.5, 0.5]);
    assert_eq!(bounded([f32::NAN, f32::INFINITY]), [0.0; 2]);
}

/// The jitter as passed: the title's, or flipped (`LARP_XESS_JITTER=negate`).
fn negate_jitter() -> bool {
    static NEGATE: OnceLock<bool> = OnceLock::new();
    *NEGATE.get_or_init(|| std::env::var("LARP_XESS_JITTER").as_deref() == Ok("negate"))
}

/// Records XeSS into the title's host list where its dispatch stands. Ok:
/// recorded (the list then holds the context's share); the caller does the
/// rest a recorded upscale is followed by.
pub(crate) fn dispatch(
    ctx: &Context,
    list: &crate::host::HostList,
    state: &mut crate::draw::State,
    d: &Dispatch,
) -> Result<(), ()> {
    let _zone = larp_tracy::zone!("upscaler: XeSS execute");
    let (Some(api), Some(runtime)) = (API.get(), ctx.runtime.as_ref()) else {
        SKIPPED.fetch_add(1, Relaxed);
        return Err(());
    };
    if d.upscale != ctx.output || d.render[0] > ctx.max_render[0] || d.render[1] > ctx.max_render[1] {
        SKIPPED.fetch_add(1, Relaxed);
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                render = format_args!("{}x{}", d.render[0], d.render[1]),
                upscale = format_args!("{}x{}", d.upscale[0], d.upscale[1]),
                made_for = format_args!(
                    "{}x{} to {}x{}",
                    ctx.max_render[0], ctx.max_render[1], ctx.output[0], ctx.output[1]
                ),
                "XeSS: a dispatch asks sizes the context was not made for; nothing recorded (said once; counted)"
            );
        }
        return Err(());
    }
    let found = (
        crate::dlss::input_resource(list, d.color),
        crate::dlss::input_resource(list, d.depth),
        crate::dlss::input_resource(list, d.vectors),
        crate::dlss::output_resource(list, d.output),
    );
    let (Some(color), Some(depth), Some(vectors), Some(output)) = found else {
        SKIPPED.fetch_add(1, Relaxed);
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                colour = found.0.is_some(),
                depth = found.1.is_some(),
                motion_vectors = found.2.is_some(),
                output = found.3.is_some(),
                "XeSS: a dispatch recorded nothing; a resource the title named has no host copy (false), and the \
                 output keeps what it had (said once; counted)"
            );
        }
        return Err(());
    };
    let exposure = crate::dlss::input_resource(list, d.exposure);
    let mut s = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
    let flags = match s.initialised {
        Some(flags) => flags,
        None => {
            let flags = init_flags(ctx.flags, exposure.is_some());
            let before = crate::hostmem::card_in_use();
            let room = own_memory(api, runtime.handle, ctx.output);
            let params = |[buffers, textures]: [*mut c_void; 2]| InitParams {
                output: ctx.output,
                quality: ctx.quality,
                flags,
                creation_node_mask: 1,
                visible_node_mask: 1,
                temp_buffer_heap: buffers,
                buffer_heap_offset: 0,
                temp_texture_heap: textures,
                texture_heap_offset: 0,
                pipeline_library: std::ptr::null_mut(),
            };
            let memory = |when| {
                if let Some(host) = crate::host::host() {
                    host.log_video_memory(when);
                }
            };
            memory("right before the XeSS context is initialised");
            let init = |heaps| {
                // SAFETY: a context the runtime made, parameters alive for the call, and heaps
                // that stay until the context is destroyed (`State::room`).
                unsafe { (api.init)(runtime.handle, &params(heaps)) }
            };
            let nothing = [std::ptr::null_mut(); 2];
            let mut result = init(room.as_ref().map_or(nothing, crate::intelmem::Room::raw));
            let refused = room.is_some() && result < SUCCESS;
            // (Kept whether taken or not: a refused call may have looked at it.)
            s.room = room;
            if refused {
                tracing::warn!(result = %result_name(result), "XeSS: not begun in Shiraz's memory; it makes its own");
                result = init(nothing);
            }
            memory("right after the XeSS context is initialised");
            crate::hostmem::runtime_start(crate::hostmem::Runtime::XeSS, before);
            if result < SUCCESS {
                once_failed("initialising", result);
                return Err(());
            }
            tracing::info!(
                init_flags = format_args!("{flags:#x}"),
                exposure_texture = flags & EXPOSURE_SCALE_TEXTURE != 0,
                auto_exposure = flags & ENABLE_AUTOEXPOSURE != 0,
                result = %result_name(result),
                "XeSS: context initialised"
            );
            s.initialised = Some(flags);
            flags
        }
    };
    let scale = [
        if d.vectors_scale[0] == 0.0 { 1.0 } else { d.vectors_scale[0] },
        if d.vectors_scale[1] == 0.0 { 1.0 } else { d.vectors_scale[1] },
    ];
    if s.velocity_scale != scale {
        // SAFETY: an initialised context.
        unsafe { (api.velocity_scale)(runtime.handle, scale[0], scale[1]) };
        s.velocity_scale = scale;
    }
    let multiplier =
        if d.pre_exposure.is_finite() && d.pre_exposure > 0.0 { 1.0 / d.pre_exposure } else { 1.0 };
    if s.exposure_multiplier != multiplier {
        // SAFETY: an initialised context.
        unsafe { (api.exposure_multiplier)(runtime.handle, multiplier) };
        s.exposure_multiplier = multiplier;
    }
    let jitter = bounded(if negate_jitter() { [-d.jitter[0], -d.jitter[1]] } else { d.jitter });
    let exposure_texture = if flags & EXPOSURE_SCALE_TEXTURE != 0 {
        match exposure {
            Some(e) => e.as_raw(),
            None => {
                SKIPPED.fetch_add(1, Relaxed);
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Relaxed) {
                    tracing::warn!(
                        "XeSS: a dispatch without the exposure texture the context was initialised for recorded \
                         nothing (said once; counted)"
                    );
                }
                return Err(());
            }
        }
    } else {
        std::ptr::null_mut()
    };
    // FSR sharpens its own picture (RCAS at the layer's strength); XeSS has
    // no sharpening, so its picture goes through the same pass DLSS's does,
    // at the same strength, written into our scratch first
    // (`SHIRAZ_XESS_SHARPEN=0`: the 2.2 picture, unsharpened).
    let hdr = ctx.flags & FFX_HDR != 0;
    let sharpen_src =
        if sharpen_on() { crate::sharpen::prepare_dlss_target(output.as_raw(), hdr) } else { None };
    let target = sharpen_src.as_ref().map_or(output.as_raw(), |(r, _, _)| {
        list.keep(r);
        r.as_raw()
    });
    let params = ExecuteParams {
        color: color.as_raw(),
        velocity: vectors.as_raw(),
        depth: depth.as_raw(),
        exposure_scale: exposure_texture,
        responsive_mask: std::ptr::null_mut(),
        output: target,
        jitter,
        exposure: 1.0,
        reset_history: u32::from(d.reset || !s.evaluated),
        input: d.render,
        color_base: [0, 0],
        velocity_base: [0, 0],
        depth_base: [0, 0],
        responsive_mask_base: [0, 0],
        reserved0: [0, 0],
        output_base: [0, 0],
        descriptor_heap: std::ptr::null_mut(),
        descriptor_heap_offset: 0,
    };
    crate::cardzones::own(list, "layer: upscaler (XeSS)");
    // SAFETY: an initialised context, an open host list and live host
    // resources in the states the runtime asks.
    let result = unsafe { (api.execute)(runtime.handle, list.list.as_raw(), &params) };
    drop(s);
    // The runtime set its own heaps, root signature and pipeline.
    state.after_foreign(list);
    // The list's run needs the context: destroyed only after it.
    list.hold(Box::new(runtime.clone()));
    if result < SUCCESS {
        once_failed("executing", result);
        return Err(());
    }
    runtime.state.lock().unwrap_or_else(|e| e.into_inner()).evaluated = true;
    EVALUATED.fetch_add(1, Relaxed);
    if let Some((src, strength, mode)) = sharpen_src {
        crate::sharpen::record_from(list, state, &src, output.as_raw(), hdr, strength, mode);
    }
    Ok(())
}

/// Whether XeSS's picture is sharpened like FSR's (`SHIRAZ_XESS_SHARPEN`,
/// on unless `0` or `off`).
fn sharpen_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| sharpen_flag(std::env::var("SHIRAZ_XESS_SHARPEN").ok().as_deref()))
}

fn sharpen_flag(value: Option<&str>) -> bool {
    !value.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

/// The XeSS part of the upscaler's report line (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) -> String {
    let per = |v: &AtomicU64| v.swap(0, Relaxed) as f64 / frames;
    format!(
        "XeSS {:.2} executed, {:.2} failed, {:.2} with nothing recorded; since the start {} contexts made, {} \
         destroyed, {} refused",
        per(&EVALUATED),
        per(&FAILED),
        per(&SKIPPED),
        CREATED.load(Relaxed),
        DESTROYED.load(Relaxed),
        REFUSED.load(Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With Intel's file at hand (`LARP_XESS_PATH`, `SHIRAZ_TEST_XESS=1`: CI's own step): a context begins in memory of
    /// Shiraz's, and the next one, of another mode, in the same. On Windows' software card.
    #[test]
    fn intels_upscaler_works_in_our_memory() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows_sys::Win32::System::LibraryLoader::{LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
        if std::env::var("SHIRAZ_TEST_XESS").as_deref() != Ok("1") {
            return;
        }
        let Some((device, queue)) = crate::zeroheap::tests::warp() else { return };
        let path = wide(&library_path().expect("Intel's file"));
        // SAFETY: a terminated path, and the library's exports of these signatures (`xess.h`, `xess_d3d12.h`).
        let (create, asks, begin, execute, destroy) = unsafe {
            let module = LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) as usize;
            assert_ne!(module, 0);
            (
                std::mem::transmute::<usize, CreateContext>(export(module, c"xessD3D12CreateContext").unwrap()),
                std::mem::transmute::<usize, GetProperties>(export(module, c"xessGetProperties").unwrap()),
                std::mem::transmute::<usize, Init>(export(module, c"xessD3D12Init").unwrap()),
                std::mem::transmute::<usize, Execute>(export(module, c"xessD3D12Execute").unwrap()),
                std::mem::transmute::<usize, DestroyContext>(export(module, c"xessDestroyContext").unwrap()),
            )
        };
        let texture = |[width, height]: [u32; 2], format: i32, flags| {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width.into(),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(format),
                SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: a plain creation.
            unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }.unwrap();
            made.unwrap()
        };
        let mut last = None;
        for (render, ratio) in [([1120, 624], 1.7308), ([960, 540], 2.0)] {
            let output = [1920, 1080];
            let mut handle: Handle = std::ptr::null_mut();
            // SAFETY: the calls as the runtime's headers have them; everything named lives until the list has run.
            unsafe {
                let said = create(device.as_raw(), &mut handle);
                if said < SUCCESS {
                    println!("xess: not on this card ({})", result_name(said));
                    return;
                }
                let mut needs = Properties::default();
                assert_eq!(asks(handle, &output, &mut needs), SUCCESS);
                let needs = [needs.temp_buffer_heap_size, needs.temp_texture_heap_size];
                println!("xess: asks for {} KiB of buffers and {} KiB of textures", needs[0] >> 10, needs[1] >> 10);
                let room = crate::intelmem::Room::of(&device, "a test", needs).expect("memory");
                let heaps = room.raw();
                assert!(last.is_none_or(|last| last == heaps), "the next one's memory is the last one's");
                last = Some(heaps);
                let params = InitParams {
                    output,
                    quality: preset(ratio).0,
                    flags: init_flags(0x29, false),
                    creation_node_mask: 1,
                    visible_node_mask: 1,
                    temp_buffer_heap: heaps[0],
                    buffer_heap_offset: 0,
                    temp_texture_heap: heaps[1],
                    texture_heap_offset: 0,
                    pipeline_library: std::ptr::null_mut(),
                };
                let said = begin(handle, &params);
                assert!(said >= SUCCESS, "it begins in our memory: {}", result_name(said));
                let (color, depth) = (texture(render, 10, D3D12_RESOURCE_FLAG_NONE), texture(render, 41, D3D12_RESOURCE_FLAG_NONE));
                let (vectors, out) = (texture(render, 34, D3D12_RESOURCE_FLAG_NONE), texture(output, 10, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS));
                let picture = ExecuteParams {
                    color: color.as_raw(),
                    velocity: vectors.as_raw(),
                    depth: depth.as_raw(),
                    exposure_scale: std::ptr::null_mut(),
                    responsive_mask: std::ptr::null_mut(),
                    output: out.as_raw(),
                    jitter: [0.0; 2],
                    exposure: 1.0,
                    reset_history: 1,
                    input: render,
                    color_base: [0; 2],
                    velocity_base: [0; 2],
                    depth_base: [0; 2],
                    responsive_mask_base: [0; 2],
                    reserved0: [0; 2],
                    output_base: [0; 2],
                    descriptor_heap: std::ptr::null_mut(),
                    descriptor_heap_offset: 0,
                };
                crate::zeroheap::tests::run(&device, &queue, |list| {
                    let said = execute(handle, list.as_raw(), &picture);
                    assert!(said >= SUCCESS, "it makes a picture there: {}", result_name(said));
                });
                assert!(device.GetDeviceRemovedReason().is_ok(), "the card runs it");
                destroy(handle);
                crate::intelmem::give_back(&device, room);
            }
        }
        println!("xess: two contexts worked in the same memory of ours");
    }

    #[test]
    fn presets_hold_the_title_ratios() {
        assert_eq!(preset(1.0).0, 106);
        assert_eq!(preset(1.5).0, 104); // quality, 2/3
        assert_eq!(preset(1.0 / 0.58).0, 102); // balanced
        assert_eq!(preset(2.0).0, 102); // performance, 1/2
        assert_eq!(preset(3.0).0, 100); // ultra performance, 1/3
    }

    #[test]
    fn xess_is_sharpened_unless_switched_off() {
        assert!(sharpen_flag(None));
        assert!(sharpen_flag(Some("1")));
        assert!(sharpen_flag(Some("")));
        assert!(!sharpen_flag(Some("0")));
        assert!(!sharpen_flag(Some(" off ")));
        assert!(!sharpen_flag(Some("OFF")));
    }

    #[test]
    fn flags_follow_the_title() {
        // The title's 0x29: HDR, inverted depth, auto exposure.
        assert_eq!(init_flags(0x29, false), INVERTED_DEPTH | ENABLE_AUTOEXPOSURE);
        assert_eq!(init_flags(0x29, true), INVERTED_DEPTH | ENABLE_AUTOEXPOSURE);
        assert_eq!(init_flags(FFX_DEPTH_INVERTED, true), LDR_INPUT_COLOR | INVERTED_DEPTH | EXPOSURE_SCALE_TEXTURE);
    }
}