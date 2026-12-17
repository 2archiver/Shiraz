//! Reads the title's achievement updates on their way to its HTTP library.
//!
//! The title hands the update's JSON to `libHttpClient.GDK.dll` (a DLL it
//! ships) through `HCHttpCallRequestSetRequestBodyBytes` or
//! `...BodyString`. [`ReadUpdates`] binds those two imports to wrappers that
//! read the body, keep what it says, and pass the call on unchanged.
//!
//! Ported from Darner v2026.12.16.03 (`darner_hle::achievements::capture`,
//! GPL-3.0; the idea is Meritline's, MIT).

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

use larp_loader::{ImportResolver, Provenance, Resolution};
use larp_pe::ImportSymbol;

use super::parse::{MAX_BODY, parse_update};

const LIBRARY: &str = "libhttpclient.gdk.dll";
const BODY_BYTES: &str = "HCHttpCallRequestSetRequestBodyBytes";
const BODY_STRING: &str = "HCHttpCallRequestSetRequestBodyString";

type BodyBytes = unsafe extern "system" fn(*mut c_void, *const u8, u32) -> i32;
type BodyString = unsafe extern "system" fn(*mut c_void, *const c_char) -> i32;

static ORIGINAL_BYTES: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_STRING: AtomicUsize = AtomicUsize::new(0);

fn read_body(body: &[u8]) {
    if body.len() > MAX_BODY || !body.windows(14).any(|w| w == b"progressUpdate") {
        return;
    }
    let Ok(text) = std::str::from_utf8(body) else {
        return;
    };
    super::record(&parse_update(text, super::COUNT));
}

unsafe extern "system" fn body_bytes(call: *mut c_void, body: *const u8, size: u32) -> i32 {
    if !body.is_null() && (size as usize) <= MAX_BODY {
        // SAFETY: the title hands `size` readable bytes at `body`.
        read_body(unsafe { std::slice::from_raw_parts(body, size as usize) });
    }
    let original = ORIGINAL_BYTES.load(Ordering::Acquire);
    // SAFETY: set from the title DLL's export of this very function before
    // this wrapper was bound.
    let original: BodyBytes = unsafe { std::mem::transmute::<usize, BodyBytes>(original) };
    unsafe { original(call, body, size) }
}

unsafe extern "system" fn body_string(call: *mut c_void, body: *const c_char) -> i32 {
    if !body.is_null() {
        // SAFETY: the title hands a NUL-terminated string.
        read_body(unsafe { CStr::from_ptr(body) }.to_bytes());
    }
    let original = ORIGINAL_STRING.load(Ordering::Acquire);
    // SAFETY: as in `body_bytes`.
    let original: BodyString = unsafe { std::mem::transmute::<usize, BodyString>(original) };
    unsafe { original(call, body) }
}

/// Keeps `address` as the original behind `slot`; true when the wrapper may
/// stand in for it (the first address, or the same one again).
fn keep(slot: &AtomicUsize, address: usize) -> bool {
    match slot.compare_exchange(0, address, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => true,
        Err(kept) => kept == address,
    }
}

/// Resolves through `inner`, binding the title's two body imports from its
/// own HTTP library to the wrappers above.
pub struct ReadUpdates<'a> {
    pub inner: &'a dyn ImportResolver,
}

impl ImportResolver for ReadUpdates<'_> {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        let found = self.inner.resolve(dll, symbol);
        let (Resolution::Found { address, provenance: Provenance::Title }, ImportSymbol::Name { name, .. }) =
            (found, symbol)
        else {
            return found;
        };
        if !dll.eq_ignore_ascii_case(LIBRARY) {
            return found;
        }
        let (slot, wrapper) = match name.as_str() {
            BODY_BYTES => (&ORIGINAL_BYTES, body_bytes as BodyBytes as usize),
            BODY_STRING => (&ORIGINAL_STRING, body_string as BodyString as usize),
            _ => return found,
        };
        if !keep(slot, address) {
            return found;
        }
        tracing::info!(import = name.as_str(), "achievements: reading the title's updates");
        Resolution::Found { address: wrapper, provenance: Provenance::Title }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Resolution);

    impl ImportResolver for Fixed {
        fn resolve(&self, _: &str, _: &ImportSymbol) -> Resolution {
            self.0
        }
    }

    fn name(text: &str) -> ImportSymbol {
        ImportSymbol::Name { hint: 0, name: text.into() }
    }

    #[test]
    fn wraps_only_the_title_library_bodies() {
        let title = Fixed(Resolution::Found { address: 0x1000, provenance: Provenance::Title });
        let host = Fixed(Resolution::Found { address: 0x2000, provenance: Provenance::Host });
        let read = ReadUpdates { inner: &title };
        let Resolution::Found { address, .. } = read.resolve("libHttpClient.GDK.dll", &name(BODY_STRING)) else {
            panic!("found");
        };
        assert_eq!(address, body_string as BodyString as usize);
        // The same address again is still wrapped; another is left alone.
        assert_eq!(read.resolve("libHttpClient.GDK.dll", &name(BODY_STRING)), Resolution::Found {
            address: body_string as BodyString as usize,
            provenance: Provenance::Title
        });
        let other = Fixed(Resolution::Found { address: 0x3000, provenance: Provenance::Title });
        assert_eq!(
            ReadUpdates { inner: &other }.resolve("libHttpClient.GDK.dll", &name(BODY_STRING)),
            other.0
        );
        assert_eq!(read.resolve("libHttpClient.GDK.dll", &name("HCHttpCallCreate")), title.0);
        assert_eq!(read.resolve("other.dll", &name(BODY_STRING)), title.0);
        assert_eq!(ReadUpdates { inner: &host }.resolve("libHttpClient.GDK.dll", &name(BODY_BYTES)), host.0);
        assert_eq!(read.resolve("libHttpClient.GDK.dll", &ImportSymbol::Ordinal(3)), title.0);
    }
}
