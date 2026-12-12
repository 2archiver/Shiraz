//! Microsoft's Agility SDK runtime for the host device.
//!
//! The D3D12 loader reads two data exports of the program,
//! `D3D12SDKVersion` and `D3D12SDKPath`, and loads that version's
//! `D3D12Core.dll` (and `d3d12SDKLayers.dll`, the debug layer of the same
//! version) from the path, relative to the program, in place of the
//! system's. `build.rs` exports them. The layer needs it for buffer views
//! by byte offset (`larp_gpu` `byteviews`): the system's runtime of
//! Windows 11 24H2 has no `ID3D12Device15`.
//!
//! With the exports and no such folder the loader makes no device, so the
//! two files (the package `Microsoft.Direct3D.D3D12` on nuget.org, its
//! `build/native/bin/x64`; both redistributable) go into `D3D12\` beside
//! `larp.exe`. vkd3d-proton reads neither export.
//!
//! Shiraz: a build that has not fetched the runtimes (Americas Launcher's
//! custom runners only run `cargo build`) has no such folder, and asking for
//! 620 there made no device at all (0x887E0003): the title then crashed at
//! its first root signature. [`choose`] asks for Windows' own runtime's
//! version instead, before anything loads D3D12; the layer goes on without
//! byte-offset buffer views where that runtime lacks them, as it says.

use std::sync::atomic::{AtomicU32, Ordering};

/// The version of the runtime in `D3D12\` (`D3D12_SDK_VERSION` of package
/// 1.620.2).
const SHIPPED: u32 = 620;

/// What the loader reads: [`SHIPPED`], or Windows' own runtime's version
/// where `D3D12\D3D12Core.dll` is not beside the program ([`choose`]).
/// Writable (an atomic has `u32`'s layout), so it is set before the loader
/// first reads it.
#[unsafe(no_mangle)]
#[used]
pub static D3D12SDKVersion: AtomicU32 = AtomicU32::new(SHIPPED);

/// A pointer to a constant string, as the export is declared in C
/// (`const char*`).
#[repr(transparent)]
pub struct Path(*const u8);
// SAFETY: it points to a constant.
unsafe impl Sync for Path {}

#[unsafe(no_mangle)]
#[used]
pub static D3D12SDKPath: Path = Path(c".\\D3D12\\".as_ptr().cast());

/// Keeps [`SHIPPED`] when `D3D12\D3D12Core.dll` is beside the program, and
/// otherwise asks for the version of Windows' own `D3D12Core.dll`, so the
/// loader uses the system's runtime. Returns a line to log. Call before
/// anything loads `d3d12.dll` (the loader reads the export once).
pub fn choose() -> String {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("D3D12").join("D3D12Core.dll")));
    if beside.as_deref().is_some_and(std::path::Path::is_file) {
        return format!("D3D12 runtime: Agility SDK {SHIPPED} from D3D12\\ beside the program");
    }
    match system_version() {
        Some(version) => {
            D3D12SDKVersion.store(version, Ordering::Relaxed);
            format!(
                "D3D12 runtime: no D3D12\\D3D12Core.dll beside the program; using Windows' own runtime (SDK \
                 version {version}). scripts\\get-runtimes.ps1 fetches Agility SDK {SHIPPED}"
            )
        }
        None => {
            // An old runtime: any version at or below it is served by it.
            D3D12SDKVersion.store(FLOOR, Ordering::Relaxed);
            format!(
                "D3D12 runtime: no D3D12\\D3D12Core.dll beside the program and Windows' own version not read; \
                 asking for {FLOOR} so the system's runtime is used"
            )
        }
    }
}

/// The first Agility SDK version (1.4): every runtime that reads the
/// exports serves it from the system.
const FLOOR: u32 = 4;

/// The `D3D12SDKVersion` that Windows' own `D3D12Core.dll` exports, read
/// without running it.
#[cfg(windows)]
fn system_version() -> Option<u32> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }
    const DONT_RESOLVE_DLL_REFERENCES: u32 = 0x1;
    let mut dir = [0u16; 512];
    // SAFETY: the buffer and its length.
    let len = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) } as usize;
    if len == 0 || len >= dir.len() {
        return None;
    }
    let mut path: Vec<u16> = dir[..len].to_vec();
    path.extend(std::ffi::OsStr::new("\\D3D12Core.dll").encode_wide());
    path.push(0);
    // SAFETY: a NUL-terminated path; mapped without its entry point or
    // imports, read, and let go of before anything loads D3D12.
    unsafe {
        let module = LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), DONT_RESOLVE_DLL_REFERENCES);
        if module.is_null() {
            return None;
        }
        let export = GetProcAddress(module, c"D3D12SDKVersion".as_ptr().cast());
        let version = (!export.is_null()).then(|| export.cast::<u32>().read_unaligned());
        FreeLibrary(module);
        version.filter(|&v| v >= FLOOR)
    }
}
#[cfg(not(windows))]
fn system_version() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn reads_windows_own_runtime_version() {
        let version = super::system_version();
        assert!(version.is_some_and(|v| v >= 600), "Windows' D3D12Core.dll gave {version:?}");
    }
}
