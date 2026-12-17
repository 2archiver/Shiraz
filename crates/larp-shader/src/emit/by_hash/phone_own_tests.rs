//! Shiraz 1.9.8's own phone screen code ([`super::phone`]): it takes the 1.9.7 cap's place
//! only in a phone screen container, fills the same ranges, and its factor keeps the screen at
//! about the evening's brightness in any light, never below the game's own 1/L.
use super::phone::{self, D, FNV, LEN, PART, RULES};
use super::{apply_code_rules, code_rules_for, code_rules_for_phone};
use crate::dxbc::{Container, FourCC};

#[test]
fn the_phone_code_fills_the_caps_ranges_and_only_in_a_phone_container() {
    let ranges = |rules: &[&super::Code]| -> Vec<_> {
        rules.iter().map(|r| (r.from, r.to, r.words.len())).collect()
    };
    let cap: Vec<_> = code_rules_for_phone(LEN, FNV, false).collect();
    let own: Vec<_> = code_rules_for_phone(LEN, FNV, true).collect();
    assert_eq!(ranges(&cap), ranges(&own));
    for r in &own {
        assert!(r.every_host);
        assert_eq!(r.to, r.from + 4 * r.words.len());
        assert!(RULES.iter().any(|p| std::ptr::eq(p, *r)));
    }
    // The TVs' and shop screens' programs keep hofnim's 1/64 cap.
    assert!(cap.iter().any(|r| r.words.contains(&0x3C80_0000)));
    assert!(!own.iter().any(|r| r.words.contains(&0x3C80_0000)));
    // Outside a phone container, the lookup is the 1.9.7 one.
    let plain: Vec<_> = code_rules_for(LEN, FNV).collect();
    assert_eq!(plain.len(), cap.len());
    assert!(plain.iter().zip(&cap).all(|(a, b)| std::ptr::eq(*a, *b)));
    assert!(phone::with(|| code_rules_for(LEN, FNV).zip(&own).all(|(a, b)| std::ptr::eq(a, *b))));
    // Another program is not touched in a phone container.
    assert!(phone::with(|| code_rules_for(LEN, FNV ^ 1).next().is_none()));

    let mut code = vec![0u8; LEN];
    apply_code_rules(&mut code, own.iter().copied());
    let word = |at: usize| u32::from_le_bytes(code[at..at + 4].try_into().unwrap());
    assert_eq!(word(0x1638), 0xF424_019C);
    assert_eq!(word(0x1668), 0x0E24_2C06);
    assert_eq!(word(0x172c), 0xF424_019C);
    assert_eq!(word(0x1794), 0x0E40_3B1B);
    assert!(code[..0x1638].iter().all(|&b| b == 0));
    assert!(code[0x1798..].iter().all(|&b| b == 0));
}

/// SOP2's fields: opcode, destination, the two sources.
fn sop2(w: u32) -> (u32, u32, u32, u32) {
    assert_eq!(w >> 30, 0b10);
    ((w >> 23) & 0x7f, (w >> 16) & 0x7f, (w >> 8) & 0xff, w & 0xff)
}

#[test]
fn the_new_words_are_the_scalar_operations_they_say() {
    // GFX10 SOP2: s_lshr_b32 32, s_mul_i32 38 (the table's s_lshl_b32 30 and s_mul_i32 38
    // agree), s6 = 6, inline constants 2 = 0x82 and 5 = 0x85.
    assert_eq!(sop2(0x9006_8206), (32, 6, 0x82, 6));
    assert_eq!(sop2(0x9306_8506), (38, 6, 0x85, 6));
    assert_eq!(sop2(0x8F59_8160).0, 30);
    assert_eq!(sop2(0x9302_594A).0, 38);
    assert_eq!(sop2(0x8086_FF06), (1, 6, 0xff, 6));
}

/// The factor the code leaves in s6 for a lux level `l`.
fn factor(l: f32) -> f32 {
    let b = l.to_bits();
    let (v, borrow) = ((b >> 2).wrapping_mul(5)).overflowing_sub(D);
    let s6 = if borrow { 0 } else { v };
    f32::from_bits(s6.max((1.0 / l).to_bits()))
}

#[test]
fn the_screen_keeps_the_evenings_brightness_and_never_drops_below_the_games() {
    let k = 2f32.powf(31.75 - D as f32 / (1u32 << 23) as f32);
    // The evening (L 10.7) and anything darker: the game's own 1/L.
    for l in [0.001f32, 0.5, 1.0, 4.0, 8.0, 10.7] {
        assert_eq!(factor(l), 1.0 / l, "L {l}");
    }
    let mut l = 0.01f32;
    while l <= 256.0 {
        let f = factor(l);
        assert!(f >= 1.0 / l, "L {l}");
        // Within 8% of k L^1.25 wherever that is above 1/L.
        let want = k * l.powf(1.25);
        if want > 1.1 / l {
            assert!((f / want - 1.0).abs() < 0.08, "L {l}: {f} for {want}");
        }
        l *= 1.03;
    }
    // At noon (L 256) 4.125: the evening's brightness on screen, half the pack's 8.
    assert_eq!(factor(256.0), 4.125);
    // On screen (factor x L x exposure, exposure about 37.8 L^-2.2): about the evening's 0.2
    // from L 12 to L 256.
    let shown = |l: f32| factor(l) * l * 37.8 * l.powf(-2.2);
    for l in [16.0f32, 32.0, 64.0, 128.0, 256.0] {
        assert!((0.15..0.3).contains(&shown(l)), "L {l}: {}", shown(l));
    }
}

/// A container of two parts, as the title's.
fn two_parts() -> Vec<u8> {
    let parts: [(&[u8; 4], &[u8]); 2] = [(b"DXIL", &[1, 2, 3, 4, 5, 6, 7, 8]), (b"STAT", &[9, 10, 11, 12])];
    let mut out = b"DXBC".to_vec();
    out.extend_from_slice(&[0xAB; 16]);
    out.extend_from_slice(&[1, 0, 0, 0]);
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&2u32.to_le_bytes());
    let mut at = 0x20 + 8;
    let mut bodies = Vec::new();
    for (cc, data) in parts {
        out.extend_from_slice(&(at as u32).to_le_bytes());
        bodies.extend_from_slice(cc);
        bodies.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bodies.extend_from_slice(data);
        at += 8 + data.len();
    }
    out.extend_from_slice(&bodies);
    let size = out.len() as u32;
    out[0x18..0x1c].copy_from_slice(&size.to_le_bytes());
    out
}

#[test]
fn the_phone_part_is_added_after_the_parts_left_as_they_were() {
    let raw = two_parts();
    let c = Container::parse(&raw).unwrap();
    let out = phone::add_part(&c).unwrap();
    let d = Container::parse(&out).unwrap();
    assert_eq!(d.parts.len(), 3);
    assert_eq!(d.digest, c.digest);
    assert_eq!(d.version, c.version);
    assert_eq!(d.size, out.len());
    for (a, b) in c.parts.iter().zip(&d.parts) {
        assert_eq!(a.fourcc, b.fourcc);
        assert_eq!(a.data, b.data);
    }
    assert_eq!(d.part(PART).unwrap().data, &1u32.to_le_bytes());
    assert!(phone::has_part(&out));
    assert!(!phone::has_part(&raw));
    assert_eq!(d.part(FourCC::DXIL).unwrap().data, c.part(FourCC::DXIL).unwrap().data);
    // Not the screen program's: no phone container.
    assert!(phone::container(&raw).is_none());
    assert!(phone::container(&out).is_none());
}
