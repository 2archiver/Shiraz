//! Shiraz 1.9.8: the phone's own screen brightness, Shiraz's own code.
//!
//! 909d7b7af414d9e0 (PS_DeferredTextured) draws the phone's screen and the other emissive
//! screens (TVs, shop screens). It writes the screen's emissive as its colour times 1/L, the
//! lux buffer's second dword; L (ComputeLuxCompressionInfoSmooth, up to 256) rises with the
//! scene's brightness and the lighting multiplies the emissive back by L, so on screen the
//! phone is its colour times the exposure alone. The exposure falls about as L^-2.2
//! (PascalVODKA's measures: L 10.7 with exposure 0.205 in the evening, L 256 with 1.97e-4 at
//! noon), so the phone gets darker the brighter the place it is in, indoors by a window too.
//! The 1.9.7 cap ([`super::CODE`], hofnim's) only acts above L = 64 and stays for the TVs and
//! shop screens.
//!
//! The phone's pipeline is a pipeline of its own (`larp-gpu`, the screen drawn right after the
//! phone's body): its pixel container carries one more part, [`PART`], and a container with it
//! is translated with [`RULES`] in place of the 1.9.7 cap ([`with`]).
//!
//! The 1.9.7 cap's factor is max(1/L, 1/64): the game's own 1/L up to L = 64, then up to 4
//! times that at L = 256. In direct sunlight that looks right (the user's screenshot of 1.9.7),
//! but between L = 16 and 64 (a lit room) the phone gets nothing more than 1/L and looks dark.
//! The phone's factor is max(1/L, 1/64, L^-1/2 / 4): the same as 1.9.7 up to L = 16 and from
//! L = 256 on (sunlight), and between them it rises smoothly to meet it, so a lit room gets the
//! phone up to twice as bright as in 1.9.7 (at L = 64: 2 times 1/L, where 1.9.7 has 1 time).
//! L^-1/2 / 4 is taken on the bits: [`C`] less half the bits of L (exact at powers of four,
//! within 9% between them). The lux values are positive, so the unsigned maximum of their bits
//! is that of the numbers. The same registers and ranges as the 1.9.7 cap: no register more is
//! used.

use super::Code;
use crate::dxbc::{Container, FourCC};
use crate::native::HwStage;

/// The part a phone screen container carries: its data, one dword, the version of [`RULES`].
pub const PART: FourCC = FourCC(*b"SHPH");
const VERSION: u32 = 1;

/// The screen program's code as stored ([`super::code_key`]).
pub(super) const LEN: usize = 7040;
pub(super) const FNV: u64 = 0x9d88_3fda_e7bb_eed0;

/// L^-1/2 / 4 in bits is this less half the bits of L: 2^23 (127 - 2 + 127 / 2).
pub(super) const C: u32 = 0x5E40_0000;
/// 1/64, the 1.9.7 cap's floor, kept from L = 256 on.
pub(super) const FLOOR: u32 = 0x3C80_0000;

const S_LSHR_S6_1: u32 = 0x9006_8106; // s_lshr_b32 s6, s6, 1
const S_SUBREV_S6_LIT: u32 = 0x8086_06FF; // s_sub_u32 s6, lit, s6
const S_MAX_S6_LIT: u32 = 0x8486_FF06; // s_max_u32 s6, s6, lit
const S_MAX_S6_S7: u32 = 0x8486_0706; // s_max_u32 s6, s6, s7: never below 1/L
const S_WAITCNT: u32 = 0xBF8C_C07F; // s_waitcnt lgkmcnt(0)
const LOAD: [u32; 2] = [0xF424_019C, 0xFA00_0000]; // s_buffer_load_dwordx2 s[6:7], s[56:59], 0x0

/// The phone screen's code, in the 1.9.7 cap's three ranges.
pub(super) const RULES: &[Code] = &[
    Code {
        len: LEN,
        fnv: FNV,
        from: 0x1638,
        to: 0x166c,
        every_host: true,
        words: &[
            LOAD[0],
            LOAD[1],
            0x7E38_0284, // v_mov_b32 v28, 4 (the title's)
            S_WAITCNT,
            S_LSHR_S6_1,
            S_SUBREV_S6_LIT,
            C,
            S_MAX_S6_LIT,
            FLOOR,
            S_MAX_S6_S7,
            0x0E20_2606, // v_mul_legacy_f32 v16, s6, v19
            0x0E22_2806, // v_mul_legacy_f32 v17, s6, v20
            0x0E24_2C06, // v_mul_legacy_f32 v18, s6, v22
        ],
    },
    Code {
        len: LEN,
        fnv: FNV,
        from: 0x172c,
        to: 0x1734,
        every_host: true,
        words: &LOAD,
    },
    Code {
        len: LEN,
        fnv: FNV,
        from: 0x176c,
        to: 0x1798,
        every_host: true,
        words: &[
            S_WAITCNT,
            S_LSHR_S6_1,
            S_SUBREV_S6_LIT,
            C,
            S_MAX_S6_LIT,
            FLOOR,
            S_MAX_S6_S7,
            0x0E26_2606, // v_mul_legacy_f32 v19, s6, v19
            0x0E28_2806, // v_mul_legacy_f32 v20, s6, v20
            0x0E2C_2C06, // v_mul_legacy_f32 v22, s6, v22
            0x0E40_3B1B, // v_mul_legacy_f32 v32, v27, v29 (the title's)
        ],
    },
];

thread_local! {
    /// A phone screen container is being translated on this thread ([`with`]).
    static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with [`RULES`] in place of the screen program's 1.9.7 cap on this thread.
pub(crate) fn with<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            ON.set(self.0);
        }
    }
    let _restore = Restore(ON.replace(true));
    f()
}

/// Whether [`with`] holds on this thread.
pub(super) fn on() -> bool {
    ON.get()
}

/// Whether `container` is a phone screen container (it carries [`PART`]).
pub fn has_part(container: &[u8]) -> bool {
    Container::parse(container).is_ok_and(|c| c.part(PART).is_some())
}

/// `container` with [`PART`] added, if it is the screen program's pixel container (and does
/// not carry the part yet): the parts as they were, each 4 bytes further on for the longer
/// table, then the new part at the end. Nothing else changes.
pub fn container(container: &[u8]) -> Option<Vec<u8>> {
    let c = Container::parse(container).ok()?;
    if c.part(PART).is_some() {
        return None;
    }
    let p = super::super::translated_program(&c).ok()?;
    if p.stage != HwStage::Ps || p.code.len() != LEN || super::code_key(&p.code) != FNV {
        return None;
    }
    add_part(&c)
}

/// The container of `c` with [`PART`] added at the end ([`container`]).
pub(super) fn add_part(c: &Container) -> Option<Vec<u8>> {
    let raw = c.raw;
    let n = c.parts.len();
    let table_end = 0x20 + 4 * n;
    let size = raw.len() + 4 + 8 + 4;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&raw[..0x18]);
    out.extend_from_slice(&u32::try_from(size).ok()?.to_le_bytes());
    out.extend_from_slice(&u32::try_from(n + 1).ok()?.to_le_bytes());
    for part in &c.parts {
        out.extend_from_slice(&u32::try_from(part.offset + 4).ok()?.to_le_bytes());
    }
    out.extend_from_slice(&u32::try_from(raw.len() + 4).ok()?.to_le_bytes());
    out.extend_from_slice(&raw[table_end..]);
    out.extend_from_slice(&PART.0);
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&VERSION.to_le_bytes());
    debug_assert_eq!(out.len(), size);
    Some(out)
}
