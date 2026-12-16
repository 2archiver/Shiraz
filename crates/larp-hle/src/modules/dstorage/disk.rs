//! Shiraz 1.8.4: whether the game's archives are on a hard disk.
//!
//! The console streams from an SSD. On a hard disk every read the title
//! queues costs a seek, and with two workers (four when reads pile up) only
//! that many are in flight, so the disk's own queue (NCQ) has little to
//! reorder: a 1.8.3 session on a laptop hard disk had 1,300 to 4,000 reads
//! waiting at once and single reads waiting 4 to 24 s for a worker. When
//! Windows says the volume of the first archive the title opens incurs a
//! seek penalty, the extra helper workers ([`super::scheduler`]) may run too
//! while reads are waiting, so more reads are in flight at once. They run
//! below normal priority, as the other helpers do. `LARP_HARD_DISK_READS=0`
//! keeps them parked; `LARP_DSTORAGE_WORKERS` replaces all of this.

use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ON_HARD_DISK: AtomicBool = AtomicBool::new(false);

/// Whether the extra helper workers may take reads.
pub(super) fn on_hard_disk() -> bool {
    ON_HARD_DISK.load(Relaxed)
}

/// Looks once, at the first archive the title opens.
pub(super) fn note(file: &std::fs::File) {
    static LOOKED: Once = Once::new();
    LOOKED.call_once(|| {
        let asked_off = std::env::var("LARP_HARD_DISK_READS").is_ok_and(|v| v.trim() == "0");
        let seeks = seek_penalty(file);
        let on = seeks == Some(true) && !asked_off;
        ON_HARD_DISK.store(on, Relaxed);
        tracing::info!(
            seek_penalty = ?seeks,
            more_reads_at_once = on,
            "dstorage: the drive of the game's archives (a seek penalty means a hard disk; LARP_HARD_DISK_READS=0 turns the extra reads off)"
        );
    });
}

/// The drive letter of a path Windows gives for a handle
/// (`\\?\E:\Games\...`); `None` for a network or volume-GUID path.
#[cfg_attr(not(windows), allow(dead_code))]
fn drive_letter(final_path: &str) -> Option<char> {
    let rest = final_path.strip_prefix(r"\\?\").unwrap_or(final_path);
    let mut chars = rest.chars();
    let letter = chars.next()?;
    (letter.is_ascii_alphabetic() && chars.next() == Some(':')).then_some(letter.to_ascii_uppercase())
}

#[cfg(windows)]
fn seek_penalty(file: &std::fs::File) -> Option<bool> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(file: *mut c_void, path: *mut u16, len: u32, flags: u32) -> u32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const c_void,
            disposition: u32,
            flags: u32,
            template: *mut c_void,
        ) -> *mut c_void;
        fn DeviceIoControl(
            device: *mut c_void,
            code: u32,
            input: *const c_void,
            input_len: u32,
            output: *mut c_void,
            output_len: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: i32 = 7;
    const PROPERTY_STANDARD_QUERY: i32 = 0;
    const FILE_SHARE_READ_WRITE: u32 = 3;
    const OPEN_EXISTING: u32 = 3;

    #[repr(C)]
    #[allow(dead_code)]
    struct Query {
        property_id: i32,
        query_type: i32,
        additional: [u8; 1],
    }
    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct SeekPenalty {
        version: u32,
        size: u32,
        incurs_seek_penalty: u8,
    }

    let mut path = [0u16; 1024];
    // SAFETY: an open handle and a buffer of the length given (flags 0:
    // normalized, with a drive letter).
    let len = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), path.len() as u32, 0) };
    if len == 0 || len as usize >= path.len() {
        return None;
    }
    let letter = drive_letter(&String::from_utf16_lossy(&path[..len as usize]))?;
    let device: Vec<u16> = format!(r"\\.\{letter}:").encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name; no access is asked, only the query.
    let handle = unsafe {
        CreateFileW(device.as_ptr(), 0, FILE_SHARE_READ_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
    };
    if handle.is_null() || handle as isize == -1 {
        return None;
    }
    let query = Query {
        property_id: STORAGE_DEVICE_SEEK_PENALTY_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional: [0],
    };
    let mut out = SeekPenalty::default();
    let mut returned = 0u32;
    // SAFETY: the buffers are ours and sized as given; the handle is the
    // volume we just opened, closed right after.
    let ok = unsafe {
        let ok = DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of::<Query>() as u32,
            (&raw mut out).cast(),
            size_of::<SeekPenalty>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        );
        CloseHandle(handle);
        ok
    };
    (ok != 0 && returned as usize > std::mem::offset_of!(SeekPenalty, incurs_seek_penalty)).then_some(out.incurs_seek_penalty != 0)
}

#[cfg(not(windows))]
fn seek_penalty(_: &std::fs::File) -> Option<bool> {
    None
}

#[test]
fn drive_letters_come_from_final_paths() {
    assert_eq!(drive_letter(r"\\?\E:\Games\Grand Theft Auto VI\game\a.rpf"), Some('E'));
    assert_eq!(drive_letter(r"c:\x"), Some('C'));
    assert_eq!(drive_letter(r"\\?\UNC\server\share\a.rpf"), None);
    assert_eq!(drive_letter(r"\\?\Volume{0000}\a.rpf"), None);
    assert_eq!(drive_letter(""), None);
}
