//! Reading the game's memory where it may not be there: Windows looks, and a short read is none.

#[link(name = "kernel32")]
unsafe extern "system" {
    fn ReadProcessMemory(process: isize, from: usize, to: *mut u8, len: usize, copied: *mut usize) -> i32;
}

/// This process, for a call that takes one.
const THIS: isize = -1;

/// Fills `bytes` with what is at `address`; whether all of it could be read.
pub fn read(address: usize, bytes: &mut [u8]) -> bool {
    if address == 0 || address.checked_add(bytes.len()).is_none() {
        return false;
    }
    let mut copied = 0;
    // SAFETY: `bytes` is writable for its length; Windows checks the other side.
    let done = unsafe { ReadProcessMemory(THIS, address, bytes.as_mut_ptr(), bytes.len(), &mut copied) };
    done != 0 && copied == bytes.len()
}

#[cfg(test)]
#[test]
fn what_is_not_there_is_not_read() {
    let (from, mut to) = ([1u8, 2, 3], [0u8; 3]);
    assert!(read(from.as_ptr() as usize, &mut to) && to == from);
    assert!(!read(0, &mut to) && !read(8, &mut to) && !read(usize::MAX, &mut to));
}
