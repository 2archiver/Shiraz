//! AMD's FidelityFX runtime on the host: the loader
//! `amd_fidelityfx_loader_dx12.dll` and the effect libraries beside it
//! (`amd_fidelityfx_upscaler_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll`),
//! from the folder `LARP_FSR_PATH` names. FSR upscaling ([`crate::dlss`])
//! and FSR frame generation ([`crate::dlssfg`]) call it through [`api`].
//!
//! The runtime is loaded and called by function pointer, not linked:
//! nothing of AMD's is part of this program. Its API is the public one of
//! the SDK's headers (`ffx_api.h`, `dx12/ffx_api_dx12.h`, `ffx_upscale.h`,
//! `ffx_framegeneration.h`): five calls taking chains of descriptions, each
//! headed by its type and the next in the chain. The loader picks, for each
//! effect, the newest version the device has (FSR 4 on the AMD cards that
//! have it, else FSR 3.1); [`prepare`] says which versions it offers.
//!
//! Shiraz: a second runtime of the same API is DittoSR ([`Library::Ditto`],
//! Vancete/DittoSR, MIT; as larpcity/larp loads it, GPL-3.0): one DLL,
//! `amd_fidelityfx_dx12.dll` of its build, from the folder
//! `LARP_DITTOSR_PATH` names, else `dittosr\` beside the program. With
//! `frame_gen=1` in the `dittosr.ini` beside it, it makes a frame generation
//! context of its own, which [`crate::fsrfg`] drives as it drives AMD's.
//! It is loaded only once DittoSR's generator is asked for
//! ([`prepare_ditto`]). Where no `dittosr.ini` is there one is written with
//! its menu and keys off (`menu_key=0`: no hook of the swap chain or the
//! queues; `reload_key=0`, `toggle_key=0`: F7, F9 and F10 stay Shiraz's).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::core::Interface;

/// `ffxReturnCode_t` values (`FfxApiReturnCodes`).
pub const OK: u32 = 0;
pub const ERROR: u32 = 1;
pub const UNKNOWN_DESCTYPE: u32 = 2;
pub const PARAMETER: u32 = 6;

/// Description types (`ffx_api.h`, `ffx_api_dx12.h`, `ffx_upscale.h`,
/// `ffx_framegeneration.h`).
pub const QUERY_GET_VERSIONS: u64 = 4;
pub const QUERY_GET_PROVIDER_VERSION: u64 = 6;
pub const CREATE_BACKEND_DX12: u64 = 0x0000_0002;
pub const CREATE_UPSCALE: u64 = 0x0001_0000;
pub const DISPATCH_UPSCALE: u64 = 0x0001_0001;
pub const QUERY_UPSCALE_JITTER_PHASE_COUNT: u64 = 0x0001_0004;
pub const QUERY_UPSCALE_JITTER_OFFSET: u64 = 0x0001_0005;
pub const QUERY_UPSCALE_GPU_MEMORY: u64 = 0x0001_0008;
pub const CREATE_UPSCALE_VERSION: u64 = 0x0001_000B;
pub const CREATE_FRAMEGENERATION: u64 = 0x0002_0001;
pub const CONFIGURE_FRAMEGENERATION: u64 = 0x0002_0002;
pub const DISPATCH_FRAMEGENERATION: u64 = 0x0002_0003;
pub const DISPATCH_FRAMEGENERATION_PREPARE: u64 = 0x0002_0004;
pub const DISPATCH_FRAMEGENERATION_PREPARE_CAMERAINFO: u64 = 0x0002_000A;
pub const QUERY_FRAMEGENERATION_GPU_MEMORY_USAGE: u64 = 0x0002_0007;
pub const DISPATCH_FRAMEGENERATION_PREPARE_V2: u64 = 0x0002_000C;
pub const CREATE_FRAMEGENERATION_VERSION: u64 = 0x0002_000E;

/// `FfxApiResourceState`: the state a resource named in a description is
/// in, and is left in, around the call that records with it.
pub const STATE_UNORDERED_ACCESS: u32 = 1 << 1;
pub const STATE_COMPUTE_READ: u32 = 1 << 2;
pub const STATE_PIXEL_COMPUTE_READ: u32 = (1 << 3) | (1 << 2);

/// `FfxApiResourceState` bits as the legacy D3D12 states the runtime's
/// barriers give them (`ffxGetDX12StateFromResourceState`). FSR historically
/// uses the known bits. Optional inputs need a checked source layout.
pub(crate) fn legacy_state(state: u32) -> u32 {
    const MAP: [(u32, u32); 9] = [
        (STATE_UNORDERED_ACCESS, 0x8),
        (STATE_COMPUTE_READ, 0x40),
        (1 << 3, 0x80),   // pixel read
        (1 << 4, 0x800),  // copy source
        (1 << 5, 0x400),  // copy destination
        (1 << 6, 0x200),  // indirect argument
        (1 << 8, 0x4),    // render target
        (1 << 9, 0x10),   // depth attachment
        (1 << 0, 0),      // common
    ];
    MAP.iter().filter(|(bit, _)| state & bit != 0).fold(0, |s, (_, legacy)| s | legacy)
}

/// A texture may combine read states, but a write layout stands alone.
/// Neither an unsupported bit nor an empty state means COMMON (bit 0).
pub(crate) fn texture_legacy_state(state: u32) -> Option<u32> {
    const READS: u32 = STATE_PIXEL_COMPUTE_READ | (1 << 4);
    const SINGLE: u32 = (1 << 0) | STATE_UNORDERED_ACCESS | (1 << 5) | (1 << 8) | (1 << 9);
    let readable = state != 0 && state & !READS == 0;
    (readable || (state.is_power_of_two() && state & SINGLE != 0)).then(|| legacy_state(state))
}

/// `FfxApiResourceDescription`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ResourceDescription {
    pub kind: u32,
    pub format: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_count: u32,
    pub flags: u32,
    pub usage: u32,
}

/// `FfxApiResource`: a resource named in a description.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Resource {
    pub resource: *mut c_void,
    pub description: ResourceDescription,
    pub state: u32,
}

impl Resource {
    /// None named.
    pub const NONE: Resource = Resource {
        resource: std::ptr::null_mut(),
        description: ResourceDescription { kind: 0, format: 0, width: 0, height: 0, depth: 0, mip_count: 0, flags: 0, usage: 0 },
        state: 0,
    };
}

/// `ffxApiGetSurfaceFormatDX12`: a DXGI format as the runtime names it
/// (0, unknown, for the ones it has none for).
pub fn surface_format(format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT) -> u32 {
    use windows::Win32::Graphics::Dxgi::Common::*;
    match format {
        DXGI_FORMAT_R32G32B32A32_TYPELESS => 1,
        DXGI_FORMAT_R32G32B32A32_UINT => 2,
        DXGI_FORMAT_R32G32B32A32_FLOAT => 3,
        DXGI_FORMAT_R16G16B16A16_FLOAT => 4,
        DXGI_FORMAT_R32G32_FLOAT => 6,
        DXGI_FORMAT_X32_TYPELESS_G8X24_UINT | DXGI_FORMAT_X24_TYPELESS_G8_UINT | DXGI_FORMAT_R8_UINT => 7,
        DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_R24_UNORM_X8_TYPELESS | DXGI_FORMAT_R32_UINT => 8,
        DXGI_FORMAT_R8G8B8A8_TYPELESS => 9,
        DXGI_FORMAT_R8G8B8A8_UNORM => 10,
        DXGI_FORMAT_R8G8B8A8_SNORM => 11,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => 12,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => 13,
        DXGI_FORMAT_B8G8R8A8_UNORM => 14,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => 15,
        DXGI_FORMAT_R11G11B10_FLOAT => 16,
        DXGI_FORMAT_R10G10B10A2_UNORM => 17,
        DXGI_FORMAT_R16G16_FLOAT => 18,
        DXGI_FORMAT_R16G16_UINT => 19,
        DXGI_FORMAT_R16_FLOAT => 21,
        DXGI_FORMAT_R16_UINT => 22,
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_UNORM => 23,
        DXGI_FORMAT_R16_SNORM => 24,
        DXGI_FORMAT_R8_UNORM | DXGI_FORMAT_A8_UNORM => 25,
        DXGI_FORMAT_R8G8_UNORM => 26,
        DXGI_FORMAT_R8G8_UINT => 27,
        DXGI_FORMAT_R32G8X24_TYPELESS
        | DXGI_FORMAT_D32_FLOAT_S8X24_UINT
        | DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS
        | DXGI_FORMAT_D32_FLOAT
        | DXGI_FORMAT_R32_FLOAT => 28,
        DXGI_FORMAT_R9G9B9E5_SHAREDEXP => 29,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => 30,
        DXGI_FORMAT_R32G32_TYPELESS => 31,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => 32,
        DXGI_FORMAT_R16G16_TYPELESS => 33,
        DXGI_FORMAT_R16_TYPELESS => 34,
        DXGI_FORMAT_R8_TYPELESS => 35,
        DXGI_FORMAT_R8G8_TYPELESS => 36,
        DXGI_FORMAT_R32_TYPELESS => 37,
        DXGI_FORMAT_R8_SNORM => 39,
        _ => 0,
    }
}

/// `ffxApiGetResourceDX12`: a texture of the host device in `state`, as a
/// description names it.
pub fn resource(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource, state: u32) -> Resource {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE1D, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_DIMENSION_TEXTURE3D,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    };
    use windows::Win32::Graphics::Dxgi::Common::*;
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    /// `FfxApiResourceUsage`.
    const DEPTH_TARGET: u32 = 1 << 2;
    const STENCIL_TARGET: u32 = 1 << 5;
    const UAV: u32 = 1 << 1;
    let mut usage = match desc.Format {
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_D32_FLOAT => DEPTH_TARGET,
        DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_D32_FLOAT_S8X24_UINT => DEPTH_TARGET | STENCIL_TARGET,
        _ => 0,
    };
    if desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) {
        usage |= UAV;
    }
    // `FfxApiResourceType` (`ffxApiGetResourceDX12`): buffer 0, 1D 1, 2D 2,
    // cube 3 (a 2D texture of six layers), 3D 4.
    let kind = match (desc.Dimension, desc.DepthOrArraySize) {
        (D3D12_RESOURCE_DIMENSION_TEXTURE1D, _) => 1,
        (D3D12_RESOURCE_DIMENSION_TEXTURE2D, 6) => 3,
        (D3D12_RESOURCE_DIMENSION_TEXTURE2D, _) => 2,
        (D3D12_RESOURCE_DIMENSION_TEXTURE3D, _) => 4,
        _ => 0,
    };
    Resource {
        resource: texture.as_raw(),
        description: ResourceDescription {
            kind,
            format: surface_format(desc.Format),
            width: desc.Width as u32,
            height: desc.Height,
            depth: u32::from(desc.DepthOrArraySize),
            mip_count: u32::from(desc.MipLevels),
            flags: 0,
            usage,
        },
        state,
    }
}

/// `ffxApiHeader`: every description starts with one.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Header {
    pub kind: u64,
    pub next: *mut Header,
}

impl Header {
    pub const fn new(kind: u64) -> Self {
        Self { kind, next: std::ptr::null_mut() }
    }
}

/// `ffxCreateBackendDX12Desc`: chained to an effect's creation, the device
/// it runs on.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BackendDx12 {
    pub header: Header,
    pub device: *mut c_void,
}

/// `ffxQueryDescGetVersions`.
#[repr(C)]
struct GetVersions {
    header: Header,
    create_desc_type: u64,
    device: *mut c_void,
    count: *mut u64,
    ids: *mut u64,
    names: *mut *const u8,
}

/// `ffxQueryGetProviderVersion`.
#[repr(C)]
pub struct ProviderVersion {
    pub header: Header,
    pub id: u64,
    pub name: *const u8,
}

pub type Context = *mut c_void;
type Create = unsafe extern "C" fn(*mut Context, *mut Header, *const c_void) -> u32;
type Destroy = unsafe extern "C" fn(*mut Context, *const c_void) -> u32;
type Configure = unsafe extern "C" fn(*mut Context, *const Header) -> u32;
type Query = unsafe extern "C" fn(*mut Context, *mut Header) -> u32;
type Dispatch = unsafe extern "C" fn(*mut Context, *const Header) -> u32;

/// The runtime's five calls. A context is not thread-safe
/// (`frame-interpolation-api.md`, "Thread safety"): each is used under a
/// lock of its own.
pub struct Api {
    pub create: Create,
    pub destroy: Destroy,
    pub configure: Configure,
    pub query: Query,
    pub dispatch: Dispatch,
}

/// The FidelityFX runtimes the layer can load: AMD's, and DittoSR's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Library {
    Amd,
    Ditto,
}

impl Library {
    fn index(self) -> usize {
        self as usize
    }
}

static API: [OnceLock<Api>; 2] = [OnceLock::new(), OnceLock::new()];

/// AMD's runtime, once [`prepare`] loaded it.
pub fn api() -> Option<&'static Api> {
    api_of(Library::Amd)
}

/// `library`'s runtime, once [`prepare`] or [`prepare_ditto`] loaded it.
pub fn api_of(library: Library) -> Option<&'static Api> {
    API[library.index()].get()
}

/// Whether the host device is removed. The runtime is then not called: its
/// frame generation makes objects of the device, which a removed device
/// does not make, and calls them through the null it was given (an access
/// violation reading 0 in `amd_fidelityfx_framegeneration_dx12.dll`, with
/// `this` null, while the title's work had removed the device).
pub fn device_removed() -> bool {
    crate::descriptor::host::device_removed().is_some()
}

/// A [`BackendDx12`] for the host device; `None` before the device is made.
pub fn backend() -> Option<BackendDx12> {
    let host = crate::host::host()?;
    Some(BackendDx12 { header: Header::new(CREATE_BACKEND_DX12), device: host.device.as_raw() })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn export(module: usize, name: &std::ffi::CStr) -> Result<usize, String> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    // SAFETY: a loaded module and a terminated name.
    match unsafe { GetProcAddress(module as _, name.as_ptr().cast()) } {
        Some(f) => Ok(f as usize),
        None => Err(format!("the FidelityFX loader has no {}", name.to_string_lossy())),
    }
}

/// The versions the runtime offers on the host device for an effect,
/// newest first as the runtime lists them: (id, name).
pub fn versions(create_desc_type: u64) -> Vec<(u64, String)> {
    let (Some(api), Some(host)) = (api(), crate::host::host()) else { return Vec::new() };
    // Discovery enters the provider twice. Device loss can occur between queries.
    if device_removed() { return Vec::new() }
    let mut count = 0u64;
    let mut q = GetVersions {
        header: Header::new(QUERY_GET_VERSIONS),
        create_desc_type,
        device: host.device.as_raw(),
        count: &mut count,
        ids: std::ptr::null_mut(),
        names: std::ptr::null_mut(),
    };
    // SAFETY: the runtime's query with no context; it writes the count.
    if unsafe { (api.query)(std::ptr::null_mut(), &mut q.header) } != OK || count == 0 || device_removed() {
        return Vec::new();
    }
    let mut ids = vec![0u64; count as usize];
    let mut names = vec![std::ptr::null::<u8>(); count as usize];
    q.ids = ids.as_mut_ptr();
    q.names = names.as_mut_ptr();
    // SAFETY: arrays of `count` entries, as the first call said.
    if unsafe { (api.query)(std::ptr::null_mut(), &mut q.header) } != OK {
        return Vec::new();
    }
    ids.iter()
        .zip(&names)
        .take(count as usize)
        .map(|(&id, &name)| {
            let text = if name.is_null() {
                String::from("?")
            } else {
                // SAFETY: a terminated string the runtime keeps.
                unsafe { std::ffi::CStr::from_ptr(name.cast()) }.to_string_lossy().into_owned()
            };
            (id, text)
        })
        .collect()
}

/// The version a made context of AMD's runtime runs, as the runtime names it.
pub fn provider(context: &mut Context) -> Option<String> {
    provider_of(Library::Amd, context)
}

/// The version a made context of `library`'s runtime runs, as it names it.
pub fn provider_of(library: Library, context: &mut Context) -> Option<String> {
    let api = api_of(library)?;
    let mut q = ProviderVersion { header: Header::new(QUERY_GET_PROVIDER_VERSION), id: 0, name: std::ptr::null() };
    // SAFETY: a context the runtime made; it writes the name's pointer.
    if unsafe { (api.query)(context, &mut q.header) } != OK || q.name.is_null() {
        return None;
    }
    // SAFETY: a terminated string the runtime keeps.
    Some(unsafe { std::ffi::CStr::from_ptr(q.name.cast()) }.to_string_lossy().into_owned())
}

/// Loads the runtime once the host device is made: from the folder
/// `LARP_FSR_PATH` names, else (Shiraz, as larpcity/larp does) from `fsr\`
/// beside the program, where the build and a run fetch it. Ok: the line to
/// print, with the versions offered on this device; Err: why FSR is not
/// there. Calling again returns the first answer.
pub fn prepare() -> Result<String, String> {
    static ANSWER: OnceLock<Result<String, String>> = OnceLock::new();
    ANSWER.get_or_init(load).clone()
}

/// The loader to load: in `LARP_FSR_PATH`, else in `fsr\` beside the program.
fn loader_path() -> Result<String, String> {
    let folder = match std::env::var("LARP_FSR_PATH").ok().filter(|p| !p.trim().is_empty()) {
        Some(folder) => folder.trim().trim_matches('"').to_owned(),
        None => {
            let exe = std::env::current_exe().map_err(|e| format!("the program's folder is not known ({e})"))?;
            let folder = exe.parent().map(|d| d.join("fsr")).ok_or("the program has no folder")?;
            folder.display().to_string()
        }
    };
    Ok(format!(r"{}\amd_fidelityfx_loader_dx12.dll", folder.trim_end_matches(['\\', '/'])))
}

/// The effect libraries AMD's loader asks for by name alone.
const EFFECTS: [&str; 2] = [
    "amd_fidelityfx_upscaler_dx12.dll",
    "amd_fidelityfx_framegeneration_dx12.dll",
];

/// The effect libraries ([`EFFECTS`]) that sit in the folder of the loader at
/// `loader`.
fn effects_beside(loader: &str) -> Vec<std::path::PathBuf> {
    let Some(folder) = std::path::Path::new(loader).parent() else {
        return Vec::new();
    };
    EFFECTS
        .iter()
        .map(|name| folder.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// Loads the effect libraries that sit beside the loader at `loader`, so the
/// loader finds them already loaded. It asks for them by name alone, and a
/// bare name is looked for beside `larp.exe`, not beside the loader: from any
/// other folder the runtime offered no upscaler and no frame generation.
///
/// Windows answers a request by name alone with the module of that name that
/// is already loaded, wherever it came from. So loading these copies first
/// also fixes their version for the run, even when another folder holds a
/// newer one. That is intended, because the copies beside the loader are the
/// ones that go with it. This holds only when the process had no library of
/// that name before. When it already has one from another folder, the loader
/// gets that copy, so the preload leaves the name alone and logs where the
/// loaded copy came from. A second module of the same name would leave it
/// unclear which one the loader gets.
///
/// The preload logs each library it loads with the file of the module that
/// the system gave back, so a user's log shows that this ran and which copy
/// the loader gets. It logs a library that does not load with the system's
/// error code, and it logs a folder that has none of them, so the log
/// answers for both outcomes.
fn load_effects_beside(loader: &str) {
    let found = effects_beside(loader);
    if found.is_empty() {
        tracing::info!(
            "FidelityFX: no effect library beside {loader}, so the loader looks for them by name alone"
        );
        return;
    }
    for path in found {
        if let Some(earlier) = loaded_elsewhere(&path) {
            tracing::warn!(
                "FidelityFX: {earlier} was already loaded, so the loader gets that copy and {} is not loaded",
                path.display()
            );
            continue;
        }
        match load_library(&path.display().to_string()) {
            Ok(module) => tracing::info!(
                "FidelityFX: {} loaded before the loader asks for it",
                module_path(module).unwrap_or_else(|| path.display().to_string())
            ),
            Err(code) => tracing::warn!(
                "FidelityFX: {} could not be loaded (system error {code})",
                path.display()
            ),
        }
    }
}

/// Gives the file of a module that the process already has under the name of
/// the library at `path`, when that module came from another file. It gives
/// none when no module of that name is loaded, or when the loaded one is
/// `path` itself.
fn loaded_elsewhere(path: &std::path::Path) -> Option<String> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let name = wide(path.file_name()?.to_str()?);
    // SAFETY: a terminated name. The handle is only read, and no reference
    // to the module is taken.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let earlier = module_path(module as usize)?;
    (!same_file(std::path::Path::new(&earlier), path)).then_some(earlier)
}

/// The file that the loaded `module` came from.
fn module_path(module: usize) -> Option<String> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut path = [0u16; 1024];
    // SAFETY: a loaded module, and a buffer of the length given.
    let length =
        unsafe { GetModuleFileNameW(module as _, path.as_mut_ptr(), path.len() as u32) } as usize;
    (length > 0 && length < path.len()).then(|| String::from_utf16_lossy(&path[..length]))
}

/// Tells whether `a` and `b` name the same file. When both exist, it resolves
/// them and compares the results. Otherwise it compares them as text, without
/// case and with either slash.
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        return a == b;
    }
    let text = |p: &std::path::Path| p.display().to_string().replace('/', "\\").to_lowercase();
    text(a) == text(b)
}

/// Loads the library at `path`, with the altered search that finds the
/// libraries it links to in its own folder. The module stays loaded for the
/// run. On failure, the system's error code.
fn load_library(path: &str) -> Result<usize, u32> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
    };
    let w = wide(path);
    // SAFETY: a terminated path.
    let module = unsafe {
        LoadLibraryExW(
            w.as_ptr(),
            std::ptr::null_mut(),
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )
    };
    if module.is_null() {
        // SAFETY: read on the thread of the failed call, before any other call.
        return Err(unsafe { GetLastError() });
    }
    Ok(module as usize)
}

fn load() -> Result<String, String> {
    crate::host::host().ok_or("no host D3D12 device")?;
    let path = loader_path()?;
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("no FidelityFX loader at {path} (LARP_FSR_PATH unset and no fsr\\ beside the program)"));
    }
    // The loader asks for the effect libraries by name alone, which Windows
    // looks for beside the program, not beside the loader.
    load_effects_beside(&path);
    let module = load_library(&path).map_err(|code| format!("{path} could not be loaded (system error {code})"))?;
    let _ = API[Library::Amd.index()].set(exports(module)?);
    let names = |kind| {
        let v: Vec<String> = versions(kind).into_iter().map(|(_, name)| name).collect();
        if v.is_empty() { "none".to_owned() } else { v.join(", ") }
    };
    let upscaler = names(CREATE_UPSCALE);
    let framegeneration = names(CREATE_FRAMEGENERATION);
    Ok(format!("FidelityFX loader {path}; upscaler versions {upscaler}; frame generation versions {framegeneration}"))
}

/// The five calls a FidelityFX runtime exports.
fn exports(module: usize) -> Result<Api, String> {
    let (create, destroy, configure, query, dispatch) = (
        export(module, c"ffxCreateContext")?,
        export(module, c"ffxDestroyContext")?,
        export(module, c"ffxConfigure")?,
        export(module, c"ffxQuery")?,
        export(module, c"ffxDispatch")?,
    );
    // SAFETY: the loader's exports, of these signatures (`ffx_api.h`).
    let api = unsafe {
        Api {
            create: std::mem::transmute::<usize, Create>(create),
            destroy: std::mem::transmute::<usize, Destroy>(destroy),
            configure: std::mem::transmute::<usize, Configure>(configure),
            query: std::mem::transmute::<usize, Query>(query),
            dispatch: std::mem::transmute::<usize, Dispatch>(dispatch),
        }
    };
    Ok(api)
}

/// Loads DittoSR's runtime once the host device is made (first call only;
/// calling again returns the first answer): Ok, the line to print; Err, why
/// it is not there.
pub fn prepare_ditto() -> Result<String, String> {
    static ANSWER: OnceLock<Result<String, String>> = OnceLock::new();
    ANSWER.get_or_init(load_ditto).clone()
}

/// DittoSR's DLL: in `LARP_DITTOSR_PATH`, else in `dittosr\` beside the program.
fn ditto_path() -> Result<std::path::PathBuf, String> {
    let folder = match std::env::var("LARP_DITTOSR_PATH").ok().filter(|p| !p.trim().is_empty()) {
        Some(folder) => std::path::PathBuf::from(folder.trim().trim_matches('"')),
        None => {
            let exe = std::env::current_exe().map_err(|e| format!("the program's folder is not known ({e})"))?;
            exe.parent().map(|d| d.join("dittosr")).ok_or("the program has no folder")?
        }
    };
    Ok(folder.join("amd_fidelityfx_dx12.dll"))
}

/// The `dittosr.ini` written beside DittoSR's DLL where there is none: its
/// own frame generation on, its menu and keys off.
const DITTO_INI: &str = "; Shiraz's settings for DittoSR 0.7.1 (Vancete/DittoSR, MIT), next to its DLL.\r\n\
[dittosr]\r\n\
version=0.7.1\r\n\
enabled=1\r\n\
sharpness=0.6\r\n\
frame_weight=2.0\r\n\
; Shiraz drives DittoSR's own frame generation (frame_generator = ditto).\r\n\
frame_gen=1\r\n\
; No menu or keys of DittoSR's own: F7, F9 and F10 stay Shiraz's.\r\n\
menu_key=0\r\n\
reload_key=0\r\n\
toggle_key=0\r\n\
\r\n\
[debug]\r\n\
enabled=0\r\n\
indicator=0\r\n";

/// Whether `ini` turns DittoSR's frame generation on (`frame_gen=1`).
fn ditto_frame_gen_on(ini: &str) -> bool {
    ini.lines().any(|line| {
        let line = line.trim();
        line.split_once('=').is_some_and(|(key, value)| key.trim() == "frame_gen" && value.trim().starts_with('1'))
    })
}

fn load_ditto() -> Result<String, String> {
    crate::host::host().ok_or("no host D3D12 device")?;
    let dll = ditto_path()?;
    if !dll.is_file() {
        return Err(format!("no {} (LARP_DITTOSR_PATH unset and no dittosr\\ beside the program)", dll.display()));
    }
    let ini = dll.with_file_name("dittosr.ini");
    let mut said = String::new();
    if !ini.is_file() {
        match std::fs::write(&ini, DITTO_INI) {
            Ok(()) => said.push_str("; wrote its dittosr.ini (frame_gen=1, menu and keys off)"),
            Err(e) => said.push_str(&format!("; its dittosr.ini could not be written ({e})")),
        }
    } else if !std::fs::read_to_string(&ini).is_ok_and(|text| ditto_frame_gen_on(&text)) {
        said.push_str("; its dittosr.ini has no frame_gen=1, so DittoSR may make no frame generation context");
    }
    let path = dll.display().to_string();
    let module = load_library(&path).map_err(|code| format!("{path} could not be loaded (system error {code})"))?;
    let _ = API[Library::Ditto.index()].set(exports(module)?);
    Ok(format!("DittoSR {path}{said}"))
}

#[cfg(test)]
mod ditto_tests {
    use super::{DITTO_INI, ditto_frame_gen_on};

    #[test]
    fn the_written_ini_turns_frame_generation_on_and_its_keys_off() {
        assert!(ditto_frame_gen_on(DITTO_INI));
        for key in ["menu_key=0", "reload_key=0", "toggle_key=0"] {
            assert!(DITTO_INI.lines().any(|l| l.trim() == key), "{key}");
        }
        assert!(!ditto_frame_gen_on("[dittosr]\nenabled=1\n"));
        assert!(!ditto_frame_gen_on("frame_gen=0"));
        assert!(ditto_frame_gen_on(" frame_gen = 1 "));
        assert!(!ditto_frame_gen_on("frame_gen_amd=1"));
    }
}
