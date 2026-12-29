//! Whether the game's files are on a hard disk (Shiraz 1.8.4), for both renderers.

/// The drive letter of a path Windows gives for a handle
/// (`\\?\E:\Games\...`); `None` for a network or volume-GUID path.
fn drive_letter(final_path: &str) -> Option<char> {
    let rest = final_path.strip_prefix(r"\\?\").unwrap_or(final_path);
    let mut chars = rest.chars();
    let letter = chars.next()?;
    (letter.is_ascii_alphabetic() && chars.next() == Some(':')).then_some(letter.to_ascii_uppercase())
}

/// The same for a folder.
pub fn of_folder(folder: &std::path::Path) -> Option<bool> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let folder = std::fs::OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(folder).ok()?;
    seek_penalty(&folder)
}

/// Where an open file is, as Windows has it.
pub fn path(file: &std::fs::File) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::AsRawHandle as _;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(file: *mut std::ffi::c_void, path: *mut u16, len: u32, flags: u32) -> u32;
    }
    let mut path = [0u16; 1024];
    // SAFETY: an open handle and a buffer of the length given (flags 0: normalized, with a drive letter).
    let len = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), path.len() as u32, 0) } as usize;
    (1..path.len()).contains(&len).then(|| std::ffi::OsString::from_wide(&path[..len]).into())
}

/// Whether the drive that `file` is on has an arm to move: Windows says so. None: it does not say.
pub fn seek_penalty(file: &std::fs::File) -> Option<bool> {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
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

    let letter = drive_letter(&path(file)?.to_string_lossy())?;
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

#[cfg(test)]
#[test]
fn drive_letters_come_from_final_paths() {
    assert_eq!(drive_letter(r"\\?\E:\Games\Grand Theft Auto VI\game\a.rpf"), Some('E'));
    assert_eq!(drive_letter(r"c:\x"), Some('C'));
    assert_eq!(drive_letter(r"\\?\UNC\server\share\a.rpf"), None);
    assert_eq!(drive_letter(r"\\?\Volume{0000}\a.rpf"), None);
    assert_eq!(drive_letter(""), None);
}
