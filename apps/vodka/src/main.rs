//! Shiraz 3.7: `vodka.exe` only opens the launcher beside it. The game runs in the native renderer, which the launcher starts.
//!
//! The file stays, under its old name, for two reasons: Shiraz 3.5's updater takes a release only with a `vodka.exe` in it, and a shortcut or a
//! game setting may still point at it. The older renderer it was is in Shiraz 3.5 and earlier. Started where no launcher is beside it (a plain
//! `cargo build --release` in the repository's top folder), it says how to get a Shiraz that plays and starts nothing.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::Command;

/// The build's identity, kept in the executable as `VODKA-BUILD-ID:<id>;` for the release script to check.
#[used]
static BUILD_ID: &str = concat!("VODKA-BUILD-ID:", env!("VODKA_BUILD_ID"), ";");

const LAUNCHER: &str = "vodka-launcher.exe";
const NO_LAUNCHER: &str = "Shiraz plays through vodka-launcher.exe, which isn't in this folder.\n\n\
Download a Shiraz release, or build one from the source with scripts\\build-release.ps1 and extract the whole zip into one folder.";

fn main() {
    std::hint::black_box(BUILD_ID);
    let launcher = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(LAUNCHER)))
        .filter(|path| path.is_file());
    let Some(launcher) = launcher else {
        tell(NO_LAUNCHER);
        std::process::exit(1);
    };
    if let Err(error) = Command::new(&launcher).spawn() {
        tell(&format!("Shiraz couldn't start {LAUNCHER}: {error}"));
        std::process::exit(2);
    }
}

#[cfg(windows)]
fn tell(text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, caption) = (wide(text), wide("Shiraz"));
    // MB_OK | MB_ICONINFORMATION.
    unsafe { MessageBoxW(core::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x40) };
}

#[cfg(not(windows))]
fn tell(text: &str) {
    eprintln!("{text}");
}
