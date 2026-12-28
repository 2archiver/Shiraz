//! The game's code named without its bytes: by its length and its FNV-1a (64-bit). What a fix changes is compared first, so that another build is
//! left alone and not broken. From Mandy's `title_code.rs` (GPL-3.0-or-later), the parts the fixes use.

/// FNV-1a, 64-bit.
const fn fnv1a(bytes: &[u8]) -> u64 {
    let (mut hash, mut i) = (0xcbf2_9ce4_8422_2325_u64, 0);
    while i < bytes.len() {
        hash = (hash ^ bytes[i] as u64).wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// Code of the game known by its length and its [`fnv1a`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    len: usize,
    fnv: u64,
}

impl Code {
    pub const fn new(len: usize, fnv: u64) -> Self {
        Self { len, fnv }
    }

    /// The code `bytes` is.
    #[allow(dead_code, reason = "the tests' own code")]
    pub const fn of(bytes: &[u8]) -> Self {
        Self { len: bytes.len(), fnv: fnv1a(bytes) }
    }

    /// How many bytes it is.
    pub const fn length(&self) -> usize {
        self.len
    }

    /// Whether `found` is it.
    pub fn is(&self, found: &[u8]) -> bool {
        found.len() == self.len && fnv1a(found) == self.fnv
    }

    /// The bytes at `at`, if they are this code.
    ///
    /// # Safety
    /// [`Code::length`] bytes can be read at `at`.
    pub unsafe fn read(&self, at: usize) -> Option<Vec<u8>> {
        // SAFETY: this function's contract.
        unsafe { Expected::read(self, at) }
    }
}

/// What a fix expects where it is placed: bytes of ours, or [`Code`] of the game's.
pub trait Expected {
    /// How many bytes it is.
    fn length(&self) -> usize;

    /// Whether `found`, as many bytes, is it.
    fn is(&self, found: &[u8]) -> bool;

    /// The bytes at `at`, if they are the ones expected.
    ///
    /// # Safety
    /// [`Expected::length`] bytes can be read at `at`.
    unsafe fn read(&self, at: usize) -> Option<Vec<u8>> {
        // SAFETY: this function's contract.
        let found = unsafe { std::slice::from_raw_parts(at as *const u8, self.length()) };
        self.is(found).then(|| found.to_vec())
    }
}

impl Expected for Code {
    fn length(&self) -> usize {
        self.len
    }

    fn is(&self, found: &[u8]) -> bool {
        Code::is(self, found)
    }
}

impl Expected for [u8] {
    fn length(&self) -> usize {
        self.len()
    }

    fn is(&self, found: &[u8]) -> bool {
        found == self
    }
}

impl<const N: usize> Expected for [u8; N] {
    fn length(&self) -> usize {
        N
    }

    fn is(&self, found: &[u8]) -> bool {
        found == self
    }
}

#[cfg(test)]
#[test]
fn code_is_known_by_its_length_and_sum() {
    // (FNV-1a's own test values.)
    assert_eq!((fnv1a(b""), fnv1a(b"foobar")), (0xcbf2_9ce4_8422_2325, 0x8594_4171_f739_67e8));
    let (bytes, code) = ([1u8, 2, 3], Code::of(&[1, 2, 3]));
    assert!(code.is(&bytes) && !code.is(&bytes[..2]) && !code.is(&[1, 2, 4]));
    // SAFETY: an array of three.
    assert_eq!(unsafe { code.read(bytes.as_ptr() as usize) }, Some(vec![1, 2, 3]));
}
