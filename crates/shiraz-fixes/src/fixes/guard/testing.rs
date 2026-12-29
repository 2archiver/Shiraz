//! Memory laid out as the title's, with only what a test writes in it.

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
};

/// Past every place the guards touch in the title's code and data.
const SPAN: usize = 0x1000_0000;

pub(in super::super) struct Image {
    base: usize,
    /// A placed guard needs room near its image, and an image spans so much that a few of them
    /// leave none: one test has images at a time (a second image of the same test comes free).
    _alone: Option<std::sync::MutexGuard<'static, ()>>,
}

static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
thread_local! {
    static HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Image {
    pub(in super::super) fn new() -> Self {
        let alone = (!HERE.replace(true)).then(|| ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        // SAFETY: addresses only, no memory yet.
        let base = unsafe { VirtualAlloc(std::ptr::null(), SPAN, MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        assert_ne!(base, 0);
        Self { base, _alone: alone }
    }

    pub(in super::super) fn base(&self) -> usize {
        self.base
    }

    /// Commits the pages it takes, zeroed, unless they are there.
    pub(in super::super) fn write(&self, at: usize, bytes: &[u8]) {
        assert!(at + bytes.len() <= SPAN);
        // SAFETY: inside the span; committing a page again changes nothing in it.
        unsafe {
            assert!(!VirtualAlloc((self.base + at) as _, bytes.len(), MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.base + at) as *mut u8, bytes.len());
        }
    }

    /// Bytes on pages a test has written to.
    pub(in super::super) fn read(&self, at: usize, len: usize) -> Vec<u8> {
        // SAFETY: committed, by contract.
        unsafe { std::slice::from_raw_parts((self.base + at) as *const u8, len) }.to_vec()
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        if self._alone.is_some() {
            HERE.set(false);
        }
        // SAFETY: reserved by `new`, given back once, and no test runs code in it any more.
        unsafe { VirtualFree(self.base as _, 0, MEM_RELEASE) };
    }
}
