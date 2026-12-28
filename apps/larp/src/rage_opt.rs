//! Shiraz 2.6: two of the engine levers in Bandaid's `rage_opt.rs`
//! (dasidk/bandaid c42c70b, GPL-3.0-or-later), which Bandaid credits to
//! LarpCeption (GPL-3.0). Ported as they are there, each byte-checked against
//! build 1.0.2.1 (blake3 b99f876b...) before a byte is changed.
//!
//! Both levers are on in every run, as upstream has them (the Shiraz author's
//! choice, 2.6: "make the bandaid patches just part of the launcher"); each
//! still skips itself if a byte differs. Setting its variable to 0 turns one
//! off, for a test.
//!
//! - `LARP_CAS_TO_LOCK_ADD=1`: the 44 byte-verified `[grcContext + 0x12198]`
//!   compare-and-swap retry loops become one `lock add` (12 sites whose
//!   outputs are dead), `lock xadd` with the same results and flags (31), or
//!   `lock xadd` without the trailing `cmp` at `0x325b229`, where
//!   `0x325b257` overwrites the flags before any use (1). All or none.
//! - `LARP_FAST_SCAN_4DA9EC0=1`: `0x4da9ec0`'s scan of 2,248 slots, which
//!   calls `0x4da9f50` for each one set and clears it, skips empty runs of
//!   16 slots with AVX2 (same order, same calls). Needs AVX2.
//!
//! Left out on purpose: the PSO lookup cache (both of Bandaid's versions;
//! it keeps pointers between frames), the divide-by-4 patch (`0x4d9f2f8`:
//! a 64-bit `div` becomes a 32-bit shift, and its checks do not show the
//! value fits in 32 bits or that `rdx` is unused after), the `tanf`
//! replacement (not bit-identical with the title's), and the ray tracing
//! collector and priority scan levers (off upstream too; the first is for
//! ray tracing).

use std::sync::atomic::{AtomicUsize, Ordering};

use iced_x86::{Decoder, DecoderOptions, FlowControl};

const TITLE_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);

/// On unless set to 0 (or false, off, no), as upstream's `env_default_on`.
fn env_default_on(name: &str) -> bool {
    !matches!(
        std::env::var(name).ok().as_deref().map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("0" | "false" | "off" | "no")
    )
}

// ---------------------------------------------------------------------------
// 44-site verified `[grcContext + 0x12198]` CAS -> LOCK ADD / LOCK XADD
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CasPatchKind {
    /// All four outputs (`eax`, `ecx`, `rN32`, `EFLAGS`) proven locally dead -> `lock add dword ptr [base], delta`.
    DirectAdd,
    /// Full observable-result & flags preservation:
    /// `mov eax, delta; lock xadd dword ptr [base], eax; mov ecx, eax; lea rN32, [rcx + delta]; cmp ecx, eax`.
    XaddFull,
    /// Site `0x325b229` only: leaves intervening `lea rdi, [rbx + 0x12a8]` untouched and omits
    /// trailing `cmp ecx, eax` (1 byte over span; `0x325b257` overwrites flags before any use).
    XaddNoCmp,
}

struct CasSite {
    lea_rva: usize,
    span_rva: usize,
    kind: CasPatchKind,
    #[cfg_attr(not(test), allow(dead_code))]
    delta: i32,
    expected: &'static [u8],
    patch: &'static [u8],
}

static CAS_SITES: [CasSite; 44] = [
    CasSite {
        lea_rva: 0x0056ABA,
        span_rva: 0x0056AB7,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x0056AE0,
        span_rva: 0x0056ADD,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x0093323,
        span_rva: 0x0093321,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x00943C7,
        span_rva: 0x00943C4,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x0F, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x07, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x07, 0x89, 0xC1, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x00943EB,
        span_rva: 0x00943E8,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x41, 0x0F, 0xC1, 0x07, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x00BFB42,
        span_rva: 0x00BFB40,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x03, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x00BFB66,
        span_rva: 0x00BFB64,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xF0, 0x81, 0x03, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x40, 0x00],
    },
    CasSite {
        lea_rva: 0x00BFC3F,
        span_rva: 0x00BFC3D,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x03, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x00BFC63,
        span_rva: 0x00BFC61,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xF0, 0x81, 0x03, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x40, 0x00],
    },
    CasSite {
        lea_rva: 0x00BFD16,
        span_rva: 0x00BFD14,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x03, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x00BFD3A,
        span_rva: 0x00BFD38,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xF0, 0x81, 0x03, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x40, 0x00],
    },
    CasSite {
        lea_rva: 0x0139B5B,
        span_rva: 0x0139B59,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x0F, 0xC1, 0x07, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x013E3A1,
        span_rva: 0x013E39D,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x04, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEB],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x013E3C7,
        span_rva: 0x013E3C3,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x01406B0,
        span_rva: 0x01406AE,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x0F, 0xC1, 0x07, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x02747E5,
        span_rva: 0x02747E2,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x027480B,
        span_rva: 0x0274808,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xF0, 0x81, 0x45, 0x00, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x248CB28,
        span_rva: 0x248CB24,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248CB50,
        span_rva: 0x248CB4C,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248CC78,
        span_rva: 0x248CC74,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248CCA0,
        span_rva: 0x248CC9C,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248CD77,
        span_rva: 0x248CD74,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x0E, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x06, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x248CD9B,
        span_rva: 0x248CD98,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x41, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x248CE95,
        span_rva: 0x248CE92,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x248CEBB,
        span_rva: 0x248CEB8,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xF0, 0x81, 0x45, 0x00, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x248D093,
        span_rva: 0x248D08F,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248D0BB,
        span_rva: 0x248D0B7,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xF0, 0x41, 0x81, 0x45, 0x00, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x248D23C,
        span_rva: 0x248D238,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248D264,
        span_rva: 0x248D260,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xF0, 0x41, 0x81, 0x04, 0x24, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x248D3E3,
        span_rva: 0x248D3DF,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248D40B,
        span_rva: 0x248D407,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xF0, 0x41, 0x81, 0x45, 0x00, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x248D58C,
        span_rva: 0x248D588,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x0F, 0x1F, 0x00],
    },
    CasSite {
        lea_rva: 0x248D5B4,
        span_rva: 0x248D5B0,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xF0, 0x41, 0x81, 0x04, 0x24, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x2490E46,
        span_rva: 0x2490E44,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x2490E9F,
        span_rva: 0x2490E9D,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x24921C9,
        span_rva: 0x24921C7,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x24921DF,
        span_rva: 0x24921DD,
        kind: CasPatchKind::XaddFull,
        delta: -67108864,
        expected: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0xFC, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x39, 0xC1, 0x90],
    },
    CasSite {
        lea_rva: 0x325B229,
        span_rva: 0x325B229,
        kind: CasPatchKind::XaddNoCmp,
        delta: 67108864,
        expected: &[0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x90],
    },
    CasSite {
        lea_rva: 0x4E33EA0,
        span_rva: 0x4E33E94,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x4E33ED0,
        span_rva: 0x4E33EC4,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x4D, 0x00, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xF0, 0x41, 0x81, 0x45, 0x00, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x555E6B0,
        span_rva: 0x555E6A4,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x90],
    },
    CasSite {
        lea_rva: 0x555E6E0,
        span_rva: 0x555E6D3,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0E, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED],
        patch: &[0xF0, 0x41, 0x81, 0x06, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x555E890,
        span_rva: 0x555E881,
        kind: CasPatchKind::XaddFull,
        delta: 67108864,
        expected: &[0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
    CasSite {
        lea_rva: 0x555E8C0,
        span_rva: 0x555E8B4,
        kind: CasPatchKind::DirectAdd,
        delta: -67108864,
        expected: &[0x41, 0x8B, 0x0C, 0x24, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC],
        patch: &[0xF0, 0x41, 0x81, 0x04, 0x24, 0x00, 0x00, 0x00, 0xFC, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    },
];

/// Checks whether any `.pdata` function boundary, chained unwind entry, or direct
/// branch/call target across `code_sections` lands strictly inside `(span_start, span_end)`
/// for any of the 44 CAS sites (excluding each site's own trailing `jne -> lea_rva` edge).
fn verify_cas_spans_no_interior_targets(
    code_sections: &[(u32, &[u8])],
    pdata_entries: &[(u32, u32, u32)],
    chained_entries: &[(u32, u32)],
    sites: &[CasSite],
) -> Result<(), String> {
    let mut spans: Vec<PatchSpan> = sites
        .iter()
        .map(|s| {
            let start = s.span_rva as u64;
            let end = (s.span_rva + s.expected.len()) as u64;
            let own_jne_ip = end.saturating_sub(2);
            (start, end, Some((own_jne_ip, s.lea_rva as u64)))
        })
        .collect();
    verify_spans_no_interior_targets(code_sections, pdata_entries, chained_entries, &mut spans)
}

type PatchSpan = (u64, u64, Option<(u64, u64)>);

fn verify_spans_no_interior_targets(
    code_sections: &[(u32, &[u8])],
    pdata_entries: &[(u32, u32, u32)],
    chained_entries: &[(u32, u32)],
    spans: &mut [PatchSpan],
) -> Result<(), String> {
    spans.sort_unstable_by_key(|s| s.0);

    let hits_interior = |target: u64, src_ip: Option<u64>| -> Option<(u64, u64)> {
        let idx = spans.partition_point(|s| s.1 <= target);
        if idx < spans.len() {
            let (s0, s1, own_edge) = spans[idx];
            if target > s0 && target < s1 {
                if src_ip.is_some_and(|source| own_edge == Some((source, target))) {
                    return None;
                }
                return Some((s0, s1));
            }
        }
        None
    };

    for &(b, e, _) in pdata_entries {
        if let Some((s0, s1)) = hits_interior(b as u64, None) {
            return Err(format!(".pdata begin {b:#x} lands inside patch span [{s0:#x}, {s1:#x})"));
        }
        if let Some((s0, s1)) = hits_interior(e as u64, None) {
            return Err(format!(".pdata end {e:#x} splits patch span [{s0:#x}, {s1:#x})"));
        }
    }
    for &(cb, ce) in chained_entries {
        if let Some((s0, s1)) = hits_interior(cb as u64, None) {
            return Err(format!("chained unwind begin {cb:#x} lands inside patch span [{s0:#x}, {s1:#x})"));
        }
        if let Some((s0, s1)) = hits_interior(ce as u64, None) {
            return Err(format!("chained unwind end {ce:#x} splits patch span [{s0:#x}, {s1:#x})"));
        }
    }

    for &(sec_rva, bytes) in code_sections {
        let sec_start = sec_rva as usize;
        let sec_end = sec_start + bytes.len();
        for &(fb, fe, _) in pdata_entries {
            let fb_u = fb as usize;
            let fe_u = fe as usize;
            if fb_u < sec_start || fe_u > sec_end || fe_u <= fb_u {
                continue;
            }
            let slice = &bytes[(fb_u - sec_start)..(fe_u - sec_start)];
            let mut dec = Decoder::with_ip(64, slice, fb as u64, DecoderOptions::NONE);
            while dec.can_decode() {
                let ins = dec.decode();
                if ins.is_invalid() {
                    break;
                }
                match ins.flow_control() {
                    FlowControl::UnconditionalBranch
                    | FlowControl::ConditionalBranch
                    | FlowControl::Call => {
                        let tgt = ins.near_branch_target();
                        if let Some((s0, s1)) = hits_interior(tgt, Some(ins.ip())) {
                            return Err(format!(
                                "branch at {:#x} targets {tgt:#x} inside patch span [{s0:#x}, {s1:#x})",
                                ins.ip()
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn verify_image_cas_targets(base: usize, info: &larp_pe::ImageInfo) -> Result<(), String> {
    verify_image_patch_targets(base, info, |code, pdata, chained| {
        verify_cas_spans_no_interior_targets(code, pdata, chained, &CAS_SITES)
    })
}

fn verify_image_patch_targets(
    base: usize,
    info: &larp_pe::ImageInfo,
    verify: impl FnOnce(&[(u32, &[u8])], &[(u32, u32, u32)], &[(u32, u32)]) -> Result<(), String>,
) -> Result<(), String> {
    const SCN_MEM_EXECUTE: u32 = 0x2000_0000;
    const UNW_FLAG_CHAININFO: u8 = 0x04;

    let mapped_end = info.sections.iter().map(|s| s.rva as usize + s.virtual_size as usize).max().unwrap_or(0);
    let mut pdata_entries: Vec<(u32, u32, u32)> = Vec::new();
    let mut chained_entries: Vec<(u32, u32)> = Vec::new();
    if let Some(psec) = info.sections.iter().find(|s| s.name == ".pdata") {
        let len = psec.virtual_size as usize;
        // SAFETY: `.pdata` is part of the mapped image before title threads start.
        let bytes = unsafe { std::slice::from_raw_parts((base + psec.rva as usize) as *const u8, len) };
        for chunk in bytes.chunks_exact(12) {
            let b = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
            let e = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
            let u = u32::from_le_bytes(chunk[8..12].try_into().unwrap());
            if b == 0 && e == 0 {
                break;
            }
            if e > b {
                pdata_entries.push((b, e, u));
                // Follow UNW_FLAG_CHAININFO if unwind info lies within the mapped image.
                if u != 0 && (u as usize) + 16 <= mapped_end {
                    // SAFETY: `u` lies inside mapped image bounds.
                    let hdr = unsafe { std::slice::from_raw_parts((base + u as usize) as *const u8, 4) };
                    let flags = hdr[0] >> 3;
                    if flags & UNW_FLAG_CHAININFO != 0 {
                        let code_count = hdr[2] as usize;
                        let aligned_codes = (code_count + 1) & !1;
                        let chain_off = (u as usize) + 4 + aligned_codes * 2;
                        if chain_off + 12 <= mapped_end {
                            let cbytes = unsafe {
                                std::slice::from_raw_parts((base + chain_off) as *const u8, 12)
                            };
                            let cb = u32::from_le_bytes(cbytes[0..4].try_into().unwrap());
                            let ce = u32::from_le_bytes(cbytes[4..8].try_into().unwrap());
                            if ce > cb {
                                chained_entries.push((cb, ce));
                            }
                        }
                    }
                }
            }
        }
    }

    let code_sections: Vec<(u32, &[u8])> = info
        .sections
        .iter()
        .filter(|s| s.characteristics & SCN_MEM_EXECUTE != 0)
        .map(|s| {
            // SAFETY: executable section mapped in the loaded title image before title threads start.
            let slice = unsafe {
                std::slice::from_raw_parts((base + s.rva as usize) as *const u8, s.virtual_size as usize)
            };
            (s.rva, slice)
        })
        .collect();

    verify(&code_sections, &pdata_entries, &chained_entries)
}

fn install_cas_to_lock_add(base: usize, info: &larp_pe::ImageInfo) {
    // Phase 0: Verify across the entire image's `.pdata` + unwind chains + executable sections
    // that zero direct branches or unwind entries land inside any of the 44 patched spans.
    if let Err(reason) = verify_image_cas_targets(base, info) {
        tracing::warn!(
            reason = %reason,
            "larp::rage_opt: CAS interior-branch/unwind check failed; aborting all 44 patches"
        );
        return;
    }

    // Phase 1: Transactionally verify EVERY SINGLE ONE of the 44 spans matches
    // exact retail bytes before mutating a single byte of title code.
    for site in &CAS_SITES {
        if site.expected.len() != site.patch.len() {
            tracing::warn!(
                lea_rva = format_args!("{:#x}", site.lea_rva),
                "larp::rage_opt: CAS site length mismatch; leaving LARP_CAS_TO_LOCK_ADD off"
            );
            return;
        }
        // SAFETY: mapped title code in the byte-verified retail image before title threads start.
        let current = unsafe {
            std::slice::from_raw_parts((base + site.span_rva) as *const u8, site.expected.len())
        };
        if current != site.expected {
            tracing::warn!(
                lea_rva = format_args!("{:#x}", site.lea_rva),
                span_rva = format_args!("{:#x}", site.span_rva),
                "larp::rage_opt: CAS site byte mismatch; aborting all 44 patches transactionally"
            );
            return;
        }
    }

    // Phase 2: Commit all 44 patches (rolling back on any VirtualProtect error).
    let mut applied: Vec<&CasSite> = Vec::with_capacity(CAS_SITES.len());
    let mut direct_add = 0usize;
    let mut xadd_full = 0usize;
    let mut xadd_nocmp = 0usize;
    for site in &CAS_SITES {
        // SAFETY: verified span bytes inside `.text` before title threads run.
        match unsafe { larp_loader::patch(base + site.span_rva, site.expected, site.patch) } {
            Ok(()) => {
                applied.push(site);
                match site.kind {
                    CasPatchKind::DirectAdd => direct_add += 1,
                    CasPatchKind::XaddFull => xadd_full += 1,
                    CasPatchKind::XaddNoCmp => xadd_nocmp += 1,
                }
            }
            Err(e) => {
                tracing::warn!(
                    lea_rva = format_args!("{:#x}", site.lea_rva),
                    "larp::rage_opt: CAS patch failed ({e}); rolling back {} sites",
                    applied.len()
                );
                for prev in applied.into_iter().rev() {
                    // SAFETY: restoring verified bytes just written above.
                    let _ = unsafe { larp_loader::patch(base + prev.span_rva, prev.patch, prev.expected) };
                }
                return;
            }
        }
    }

    tracing::info!(
        total = applied.len(),
        direct_add,
        xadd_full,
        xadd_nocmp,
        "larp::rage_opt: 44-site [grcContext+0x12198] CAS -> LOCK ADD/XADD active (LARP_CAS_TO_LOCK_ADD=1)"
    );
}


const SCAN_4DA9EC0_RVA: usize = 0x04da_9ec0;
const SCAN_4DA9EC0_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];
/// Exact full 129-byte body of retail `0x4da9ec0..0x4da9f41`: proves setup call (`0x4e8aa10`),
/// exact `[0xdb40..0xe800)` + `[0xe800..0x12180)` loops calling `0x4da9f50(gctx, val)` BEFORE
/// zeroing each slot, void return, and no trailing work.
const SCAN_4DA9EC0_FULL_BODY: [u8; 129] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0xE8, 0x42, 0x0B, 0x0E, 0x00, 0xBF, 0x40,
    0xDB, 0x00, 0x00, 0x66, 0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x48, 0x8B, 0x14, 0x3E, 0x48, 0x85, 0xD2, 0x75, 0x0F, 0x48, 0x83, 0xC7, 0x08, 0x48, 0x81, 0xFF,
    0x00, 0xE8, 0x00, 0x00, 0x75, 0xEA, 0xEB, 0x12, 0x48, 0x89, 0xF1, 0xE8, 0x50, 0x00, 0x00, 0x00,
    0x48, 0xC7, 0x04, 0x3E, 0x00, 0x00, 0x00, 0x00, 0xEB, 0xDF, 0xBF, 0x00, 0xE8, 0x00, 0x00, 0x90,
    0x48, 0x8B, 0x14, 0x3E, 0x48, 0x85, 0xD2, 0x75, 0x0F, 0x48, 0x83, 0xC7, 0x08, 0x48, 0x81, 0xFF,
    0x80, 0x21, 0x01, 0x00, 0x75, 0xEA, 0xEB, 0x12, 0x48, 0x89, 0xF1, 0xE8, 0x20, 0x00, 0x00, 0x00,
    0x48, 0xC7, 0x04, 0x3E, 0x00, 0x00, 0x00, 0x00, 0xEB, 0xDF, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E,
    0xC3,
];
const SCAN_4DA9EC0_SETUP_RVA: usize = 0x04e8_aa10;
const SCAN_4DA9EC0_CB_RVA: usize = 0x04da_9f50;
static ORIG_SCAN_4DA9EC0: AtomicUsize = AtomicUsize::new(0);

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn scan_sparse_qwords_avx2(
    gctx: *mut u8,
    cb: unsafe extern "system" fn(*mut u8, usize),
) {
    use std::arch::x86_64::*;
    // Exact byte range `[0xdb40 .. 0x12180)` = 17,984 bytes = 2,248 qwords.
    // 17,984 = 140 * 128 + 64 (140 full 128B chunks + 2 final 32B chunks).
    let mut ptr = unsafe { gctx.add(0xdb40) as *mut usize };
    let end128 = unsafe { gctx.add(0xdb40 + 140 * 128) as *mut usize };
    while ptr < end128 {
        let v0 = unsafe { _mm256_loadu_si256(ptr as *const __m256i) };
        let v1 = unsafe { _mm256_loadu_si256(ptr.add(4) as *const __m256i) };
        let v2 = unsafe { _mm256_loadu_si256(ptr.add(8) as *const __m256i) };
        let v3 = unsafe { _mm256_loadu_si256(ptr.add(12) as *const __m256i) };
        let any = _mm256_or_si256(_mm256_or_si256(v0, v1), _mm256_or_si256(v2, v3));
        if _mm256_testz_si256(any, any) == 0 {
            for k in 0..16usize {
                let slot = unsafe { ptr.add(k) };
                let val = unsafe { slot.read_unaligned() };
                if val != 0 {
                    unsafe {
                        cb(gctx, val);
                        slot.write_unaligned(0);
                    }
                }
            }
        }
        ptr = unsafe { ptr.add(16) };
    }
    let v0 = unsafe { _mm256_loadu_si256(ptr as *const __m256i) };
    let v1 = unsafe { _mm256_loadu_si256(ptr.add(4) as *const __m256i) };
    let any = _mm256_or_si256(v0, v1);
    if _mm256_testz_si256(any, any) == 0 {
        for k in 0..8usize {
            let slot = unsafe { ptr.add(k) };
            let val = unsafe { slot.read_unaligned() };
            if val != 0 {
                unsafe {
                    cb(gctx, val);
                    slot.write_unaligned(0);
                }
            }
        }
    }
}

unsafe extern "system" fn hook_scan_4da9ec0(gctx: *mut u8) {
    let base = TITLE_BASE.load(Ordering::Acquire);
    let setup: unsafe extern "system" fn(*mut u8) =
        unsafe { std::mem::transmute(base + SCAN_4DA9EC0_SETUP_RVA) };
    let cb: unsafe extern "system" fn(*mut u8, usize) =
        unsafe { std::mem::transmute(base + SCAN_4DA9EC0_CB_RVA) };
    unsafe {
        setup(gctx);
        #[cfg(target_arch = "x86_64")]
        scan_sparse_qwords_avx2(gctx, cb);
    }
}

fn install_fast_scan_4da9ec0(base: usize) {
    #[cfg(target_arch = "x86_64")]
    if !std::arch::is_x86_feature_detected!("avx2") {
        return;
    }
    let target = base + SCAN_4DA9EC0_RVA;
    // SAFETY: mapped retail title image before any title thread runs.
    let body = unsafe { std::slice::from_raw_parts(target as *const u8, SCAN_4DA9EC0_FULL_BODY.len()) };
    if body != SCAN_4DA9EC0_FULL_BODY {
        tracing::warn!("larp::rage_opt: 0x4da9ec0 AVX2 scan skipped (full 129-byte body mismatch)");
        return;
    }
    match unsafe {
        larp_loader::detour(
            target,
            &SCAN_4DA9EC0_PROLOGUE,
            &[],
            hook_scan_4da9ec0 as *const () as usize,
            &ORIG_SCAN_4DA9EC0,
        )
    } {
        Ok(()) => tracing::info!(
            target = format_args!("{SCAN_4DA9EC0_RVA:#x}"),
            "larp::rage_opt: AVX2 128B vptest sparse scan installed (LARP_FAST_SCAN_4DA9EC0=1)"
        ),
        Err(e) => tracing::warn!("larp::rage_opt: 0x4da9ec0 AVX2 scan skipped: {e}"),
    }
}


/// Installs the levers, on the byte-verified retail build, after every other
/// title patch and before any title thread runs. Each is on unless its
/// variable is 0.
pub fn install(blake3_hex: &str, base: usize, info: &larp_pe::ImageInfo) {
    let cas_on = env_default_on("LARP_CAS_TO_LOCK_ADD");
    let scan_on = env_default_on("LARP_FAST_SCAN_4DA9EC0");
    if !(cas_on || scan_on) {
        return;
    }
    tracing::info!(
        "larp::rage_opt: LARP_CAS_TO_LOCK_ADD={} LARP_FAST_SCAN_4DA9EC0={} (from Bandaid / LarpCeption)",
        u8::from(cas_on),
        u8::from(scan_on),
    );
    if blake3_hex != TITLE_BLAKE3 {
        tracing::warn!("larp::rage_opt: unknown title hash; skipping guest optimizations");
        return;
    }

    TITLE_BASE.store(base, Ordering::Release);

    if cas_on {
        install_cas_to_lock_add(base, info);
    }
    if scan_on {
        install_fast_scan_4da9ec0(base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_x86::{Decoder, DecoderOptions, Mnemonic, OpKind, Register};

    #[test]
    fn all_44_cas_sites_decode_cleanly_and_match_verified_templates() {
        assert_eq!(CAS_SITES.len(), 44);
        let (mut add_n, mut xadd_n, mut nocmp_n) = (0usize, 0usize, 0usize);
        for site in &CAS_SITES {
            assert_eq!(site.expected.len(), site.patch.len(), "len mismatch at {:#x}", site.lea_rva);
            assert!(site.delta == 0x0400_0000 || site.delta == -0x0400_0000);
            // Decode expected span and verify it contains lock cmpxchg + jne.
            let mut dec_exp = Decoder::with_ip(64, site.expected, site.span_rva as u64, DecoderOptions::NONE);
            let mut exp_insns = Vec::new();
            while dec_exp.can_decode() {
                let ins = dec_exp.decode();
                assert!(!ins.is_invalid(), "invalid expected insn at {:#x}", site.lea_rva);
                exp_insns.push(ins);
            }
            let exp_cmpxchg = exp_insns
                .iter()
                .find(|i| i.mnemonic() == Mnemonic::Cmpxchg && i.has_lock_prefix())
                .expect("expected lock cmpxchg");
            let exp_lea = exp_insns
                .iter()
                .find(|i| i.mnemonic() == Mnemonic::Lea && i.ip() == site.lea_rva as u64)
                .expect("expected lea at lea_rva");
            let exp_jne = exp_insns.last().unwrap();
            assert_eq!(exp_jne.mnemonic(), Mnemonic::Jne);
            assert_eq!(
                exp_jne.near_branch_target(),
                site.lea_rva as u64,
                "jne must jump back to lea_rva at {:#x}",
                site.lea_rva
            );

            // Decode synthesized patch and verify exact template + trailing NOPs only!
            let mut dec_pat = Decoder::with_ip(64, site.patch, site.span_rva as u64, DecoderOptions::NONE);
            let mut pat_insns = Vec::new();
            while dec_pat.can_decode() {
                let ins = dec_pat.decode();
                assert!(!ins.is_invalid(), "invalid patch insn at {:#x}", site.lea_rva);
                pat_insns.push(ins);
            }
            match site.kind {
                CasPatchKind::DirectAdd => {
                    add_n += 1;
                    assert_eq!(pat_insns[0].mnemonic(), Mnemonic::Add);
                    assert!(pat_insns[0].has_lock_prefix());
                    assert_eq!(pat_insns[0].op0_kind(), OpKind::Memory);
                    assert_eq!(pat_insns[0].immediate32to64() as i32, site.delta);
                    assert!(pat_insns[1..].iter().all(|i| i.mnemonic() == Mnemonic::Nop));
                }
                CasPatchKind::XaddFull => {
                    xadd_n += 1;
                    assert_eq!(pat_insns[0].mnemonic(), Mnemonic::Mov);
                    assert_eq!(pat_insns[0].op0_register(), Register::EAX);
                    assert_eq!(pat_insns[0].immediate32() as i32, site.delta);
                    assert_eq!(pat_insns[1].mnemonic(), Mnemonic::Xadd);
                    assert!(pat_insns[1].has_lock_prefix());
                    assert_eq!(pat_insns[1].op1_register(), Register::EAX);
                    assert_eq!(pat_insns[2].mnemonic(), Mnemonic::Mov);
                    assert_eq!(pat_insns[2].op0_register(), Register::ECX);
                    assert_eq!(pat_insns[2].op1_register(), Register::EAX);
                    assert_eq!(pat_insns[3].mnemonic(), Mnemonic::Lea);
                    assert_eq!(pat_insns[4].mnemonic(), Mnemonic::Cmp);
                    assert_eq!(pat_insns[4].op0_register(), Register::ECX);
                    assert_eq!(pat_insns[4].op1_register(), Register::EAX);
                    assert!(pat_insns[5..].iter().all(|i| i.mnemonic() == Mnemonic::Nop));
                }
                CasPatchKind::XaddNoCmp => {
                    nocmp_n += 1;
                    assert_eq!(site.lea_rva, 0x0325_B229);
                    assert_eq!(pat_insns[0].mnemonic(), Mnemonic::Mov);
                    assert_eq!(pat_insns[0].op0_register(), Register::EAX);
                    assert_eq!(pat_insns[1].mnemonic(), Mnemonic::Xadd);
                    assert!(pat_insns[1].has_lock_prefix());
                    assert_eq!(pat_insns[2].mnemonic(), Mnemonic::Mov);
                    assert_eq!(pat_insns[3].mnemonic(), Mnemonic::Lea);
                    assert!(pat_insns[4..].iter().all(|i| i.mnemonic() == Mnemonic::Nop));
                }
            }
            // Assert memory operand equality between original cmpxchg and patched add/xadd,
            // and lea register/displacement parity for XaddFull/XaddNoCmp.
            let pat_atomic = match site.kind {
                CasPatchKind::DirectAdd => &pat_insns[0],
                CasPatchKind::XaddFull | CasPatchKind::XaddNoCmp => &pat_insns[1],
            };
            assert_eq!(pat_atomic.memory_base(), exp_cmpxchg.memory_base(), "mem base mismatch at {:#x}", site.lea_rva);
            assert_eq!(pat_atomic.memory_index(), exp_cmpxchg.memory_index(), "mem index mismatch at {:#x}", site.lea_rva);
            assert_eq!(pat_atomic.memory_index_scale(), exp_cmpxchg.memory_index_scale(), "mem scale mismatch at {:#x}", site.lea_rva);
            assert_eq!(pat_atomic.memory_displacement64(), exp_cmpxchg.memory_displacement64(), "mem disp mismatch at {:#x}", site.lea_rva);
            if matches!(site.kind, CasPatchKind::XaddFull | CasPatchKind::XaddNoCmp) {
                let pat_lea = &pat_insns[3];
                assert_eq!(pat_lea.op0_register(), exp_lea.op0_register(), "lea dst reg mismatch at {:#x}", site.lea_rva);
                assert_eq!(pat_lea.memory_displacement64(), exp_lea.memory_displacement64(), "lea disp mismatch at {:#x}", site.lea_rva);
            }
        }
        assert_eq!((add_n, xadd_n, nocmp_n), (12, 31, 1));
    }



    // Shiraz: the AVX2 scan against the title loop it replaces (`SCAN_4DA9EC0_FULL_BODY`), as
    // that loop reads: each slot of `[0xdb40, 0x12180)` in order, the callback with its value,
    // then the slot cleared and read again. The callback here also fills a later slot in the
    // same 16-slot run and one in a later run, which both versions must still reach.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_scan_calls_the_same_slots_in_the_same_order_as_the_title_loop() {
        use std::cell::RefCell;
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        thread_local! {
            static SEEN: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
        }
        unsafe extern "system" fn cb(g: *mut u8, val: usize) {
            SEEN.with(|s| s.borrow_mut().push((g as usize, val)));
            // Value 7 fills the slot two on (same run); value 9 fills one 40 slots on.
            let at = |slot: usize| unsafe { (g.add(0xdb40) as *mut usize).add(slot) };
            if val == 7 {
                unsafe { at(5).write_unaligned(70) };
            }
            if val == 9 {
                unsafe { at(1000).write_unaligned(90) };
            }
        }
        let fill = |buf: &mut [u8]| {
            let slots = unsafe { buf.as_mut_ptr().add(0xdb40) as *mut usize };
            for (slot, val) in [(0usize, 1usize), (3, 7), (15, 2), (16, 9), (1999, 3), (2247, 4)] {
                unsafe { slots.add(slot).write_unaligned(val) };
            }
        };
        let title_loop = |g: *mut u8| {
            let mut off = 0xdb40;
            while off < 0x12180 {
                let slot = unsafe { g.add(off) as *mut usize };
                loop {
                    let val = unsafe { slot.read_unaligned() };
                    if val == 0 {
                        break;
                    }
                    unsafe {
                        cb(g, val);
                        slot.write_unaligned(0);
                    }
                }
                off += 8;
            }
        };
        let mut a = vec![0u8; 0x12180 + 64];
        let mut b = a.clone();
        fill(&mut a);
        fill(&mut b);
        title_loop(a.as_mut_ptr());
        let want = SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()));
        unsafe { scan_sparse_qwords_avx2(b.as_mut_ptr(), cb) };
        let got = SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()));
        let vals = |v: &[(usize, usize)]| v.iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(vals(&got), vals(&want));
        assert_eq!(vals(&want), [1, 7, 70, 2, 9, 90, 3, 4]);
        assert!(a.iter().all(|&x| x == 0) && b.iter().all(|&x| x == 0));
    }

    #[test]
    fn cas_interior_branch_checker_rejects_external_jump_into_span() {
        let site = &CAS_SITES[0];
        let sec_rva = site.span_rva as u32;
        // Build a tiny synthetic section: [site.expected] followed by [jmp -> site.span_rva + 3]
        let mut sec = site.expected.to_vec();
        let jmp_ip = site.span_rva + sec.len();
        let target = site.span_rva + 3; // interior byte!
        let rel32 = (target as isize - (jmp_ip as isize + 5)) as i32;
        sec.push(0xE9);
        sec.extend_from_slice(&rel32.to_le_bytes());

        // Without the second function, only the site's own `jne -> lea_rva` targets inside -> OK!
        let clean_end = sec_rva + site.expected.len() as u32;
        assert!(
            verify_cas_spans_no_interior_targets(
                &[(sec_rva, &sec)],
                &[(sec_rva, clean_end, 0)],
                &[],
                std::slice::from_ref(site),
            )
            .is_ok()
        );

        // Including the external jump into span_rva + 3 -> MUST REJECT!
        let full_end = sec_rva + sec.len() as u32;
        assert!(
            verify_cas_spans_no_interior_targets(
                &[(sec_rva, &sec)],
                &[(sec_rva, clean_end, 0), (clean_end, full_end, 0)],
                &[],
                std::slice::from_ref(site),
            )
            .is_err()
        );
    }


    #[cfg(windows)]
    #[test]
    fn all_44_cas_sites_execute_with_identical_memory_registers_and_flags() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };

        #[repr(C)]
        #[derive(Default, Debug, PartialEq, Eq)]
        struct ExecOut {
            eax: u32,
            ecx: u32,
            edx: u32,
            r8d: u32,
            eflags: u64,
        }

        fn gpr_code(reg: Register) -> u8 {
            match reg {
                Register::RAX => 0,
                Register::RCX => 1,
                Register::RDX => 2,
                Register::RBX => 3,
                Register::RBP => 5,
                Register::RSI => 6,
                Register::RDI => 7,
                Register::R8 => 8,
                Register::R9 => 9,
                Register::R10 => 10,
                Register::R11 => 11,
                Register::R12 => 12,
                Register::R13 => 13,
                Register::R14 => 14,
                Register::R15 => 15,
                other => panic!("unexpected base register {other:?}"),
            }
        }

        // Emits `mov r64, imm64`
        fn emit_mov_r64_imm64(buf: &mut Vec<u8>, code: u8, val: u64) {
            buf.push(0x48 | ((code >> 3) & 1));
            buf.push(0xB8 + (code & 7));
            buf.extend_from_slice(&val.to_le_bytes());
        }

        // Executes `snippet` with `base_reg = base_val`, `ecx = init_ecx`, returning (mem_after, ExecOut).
        fn run_snippet(
            rwx: *mut u8,
            snippet: &[u8],
            base_reg: Register,
            base_val: u64,
            init_ecx: u32,
        ) -> ExecOut {
            let mut code = Vec::with_capacity(128 + snippet.len());
            // Win64 ABI: RCX = out: *mut ExecOut
            // Save callee-saved regs (8 pushes) + push rcx (out ptr) => 9 pushes (stack 16B aligned).
            code.extend_from_slice(&[
                0x53, 0x55, 0x56, 0x57, // push rbx, rbp, rsi, rdi
                0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, // push r12..r15
                0x51, // push rcx (out)
            ]);
            // Seed sentinel values in eax, ecx, edx, r8d before setting base_reg
            emit_mov_r64_imm64(&mut code, 0, 0xDEAD_BEEF);
            emit_mov_r64_imm64(&mut code, 1, u64::from(init_ecx));
            emit_mov_r64_imm64(&mut code, 2, 0x3333_4444);
            emit_mov_r64_imm64(&mut code, 8, 0x5555_6666);
            // Set base_reg (never RAX/RCX/RDX/R8 for [grcContext+0x12198] sites, verified below)
            let bc = gpr_code(base_reg);
            assert!(
                !matches!(bc, 0 | 1 | 2 | 8),
                "base_reg {base_reg:?} collided with CAS scratch reg"
            );
            emit_mov_r64_imm64(&mut code, bc, base_val);

            // Inline the exact machine code bytes under test!
            code.extend_from_slice(snippet);

            // Capture EFLAGS immediately before any flag-modifying op, then store outputs.
            code.extend_from_slice(&[
                0x9C, // pushfq
                0x41, 0x5B, // pop r11 (eflags)
                0x41, 0x5A, // pop r10 (out)
                0x41, 0x89, 0x02, // mov [r10 + 0], eax
                0x41, 0x89, 0x4A, 0x04, // mov [r10 + 4], ecx
                0x41, 0x89, 0x52, 0x08, // mov [r10 + 8], edx
                0x45, 0x89, 0x42, 0x0C, // mov [r10 + 12], r8d
                0x4D, 0x89, 0x5A, 0x10, // mov [r10 + 16], r11
                0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, // pop r15..r12
                0x5F, 0x5E, 0x5D, 0x5B, // pop rdi, rsi, rbp, rbx
                0xC3, // ret
            ]);
            assert!(code.len() <= 4096);
            unsafe {
                std::ptr::copy_nonoverlapping(code.as_ptr(), rwx, code.len());
                let func: extern "C" fn(*mut ExecOut) = std::mem::transmute(rwx);
                let mut out = ExecOut::default();
                func(&mut out);
                out
            }
        }

        let rwx = unsafe {
            VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE)
        } as *mut u8;
        assert!(!rwx.is_null(), "VirtualAlloc RWX failed");

        // Backing buffer covering disp 0..0x20000 safely
        let mut backing = vec![0u8; 0x20000];
        const ARITH_FLAGS_MASK: u64 = 0x08D5; // CF(0) | PF(2) | AF(4) | ZF(6) | SF(7) | OF(11)
        let test_vals: [u32; 5] = [0x0000_0000, 0x1234_5678, 0xFC00_0000, 0x7FFF_FFFF, 0xFFFF_FFFF];

        for site in &CAS_SITES {
            let mut dec = Decoder::with_ip(64, site.expected, site.span_rva as u64, DecoderOptions::NONE);
            let mut insns = Vec::new();
            while dec.can_decode() {
                insns.push(dec.decode());
            }
            let cmpxchg = insns
                .iter()
                .find(|i| i.mnemonic() == Mnemonic::Cmpxchg && i.has_lock_prefix())
                .unwrap();
            let lea = insns
                .iter()
                .find(|i| i.mnemonic() == Mnemonic::Lea && i.ip() == site.lea_rva as u64)
                .unwrap();
            let base_reg = cmpxchg.memory_base();
            let disp = cmpxchg.memory_displacement64() as usize;
            assert!(disp + 4 <= backing.len(), "disp {disp:#x} too large for test buffer");
            let base_val = backing.as_ptr() as u64;

            for &init in &test_vals {
                // Run expected
                backing[disp..disp + 4].copy_from_slice(&init.to_le_bytes());
                let out_exp = run_snippet(rwx, site.expected, base_reg, base_val, init);
                let mem_exp = u32::from_le_bytes(backing[disp..disp + 4].try_into().unwrap());

                // Run patch
                backing[disp..disp + 4].copy_from_slice(&init.to_le_bytes());
                let out_pat = run_snippet(rwx, site.patch, base_reg, base_val, init);
                let mem_pat = u32::from_le_bytes(backing[disp..disp + 4].try_into().unwrap());

                let expected_mem = init.wrapping_add(site.delta as u32);
                assert_eq!(mem_exp, expected_mem, "exp mem wrong at {:#x} init={init:#x}", site.lea_rva);
                assert_eq!(mem_pat, expected_mem, "pat mem mismatch at {:#x} init={init:#x}", site.lea_rva);

                if matches!(site.kind, CasPatchKind::XaddFull | CasPatchKind::XaddNoCmp) {
                    assert_eq!(out_pat.eax, out_exp.eax, "EAX mismatch at {:#x} init={init:#x}", site.lea_rva);
                    assert_eq!(out_pat.ecx, out_exp.ecx, "ECX mismatch at {:#x} init={init:#x}", site.lea_rva);
                    match lea.op0_register() {
                        Register::EDX => assert_eq!(out_pat.edx, out_exp.edx, "EDX mismatch at {:#x}", site.lea_rva),
                        Register::R8D => assert_eq!(out_pat.r8d, out_exp.r8d, "R8D mismatch at {:#x}", site.lea_rva),
                        other => panic!("unexpected lea dst {other:?} at {:#x}", site.lea_rva),
                    }
                }
                if site.kind == CasPatchKind::XaddFull {
                    assert_eq!(
                        out_pat.eflags & ARITH_FLAGS_MASK,
                        out_exp.eflags & ARITH_FLAGS_MASK,
                        "EFLAGS mismatch at {:#x} init={init:#x}",
                        site.lea_rva
                    );
                }
            }
        }

        unsafe { VirtualFree(rwx.cast(), 0, MEM_RELEASE) };
    }
}
