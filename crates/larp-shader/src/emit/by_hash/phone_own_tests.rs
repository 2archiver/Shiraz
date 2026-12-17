//! Shiraz 1.9.8's own phone screen code ([`super::phone`]): it takes the 1.9.7 cap's place
//! only in a phone screen container, fills the same ranges, and its factor is the 1.9.7 cap's in
//! the dark and in sunlight and brighter in between, never below it.
use super::phone::{self, C, FLOOR, FNV, LEN, PART, RULES};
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
        assert!(RULES.iter().any(|p| p.from == r.from && p.words == r.words));
    }
    // The TVs' and shop screens' programs keep hofnim's code; the phone's is its own.
    assert!(cap.iter().any(|r| r.words.contains(&0x3C80_0000)));
    assert!(own.iter().any(|r| r.words.contains(&C)));
    assert!(!cap.iter().any(|r| r.words.contains(&C)));
    // Outside a phone container, the lookup is the 1.9.7 one.
    let plain: Vec<_> = code_rules_for(LEN, FNV).collect();
    assert_eq!(plain.len(), cap.len());
    assert!(plain.iter().zip(&cap).all(|(a, b)| a.from == b.from && a.words == b.words));
    assert!(phone::with(|| code_rules_for(LEN, FNV).zip(&own).all(|(a, b)| a.from == b.from && a.words == b.words)));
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
    // GFX10 SOP2: s_lshr_b32 32 (the table's s_lshl_b32 is 30), s_sub_u32 1, s_max_u32 9,
    // s6 = 6, s7 = 7, inline constant 1 = 0x81, a literal 0xff.
    assert_eq!(sop2(0x9006_8106), (32, 6, 0x81, 6));
    assert_eq!(sop2(0x8F59_8160).0, 30);
    assert_eq!(sop2(0x8086_06FF), (1, 6, 0x06, 0xff)); // s6 = lit - s6
    assert_eq!(sop2(0x8086_FF06), (1, 6, 0xff, 6)); // hofnim's: s6 = s6 - lit
    assert_eq!(sop2(0x8486_FF06), (9, 6, 0xff, 6));
    assert_eq!(sop2(0x8486_0706), (9, 6, 0x07, 6));
}

/// The factor the code leaves in s6 for a lux level `l`.
fn factor(l: f32) -> f32 {
    let s6 = C.wrapping_sub(l.to_bits() >> 1);
    f32::from_bits(s6.max(FLOOR).max((1.0 / l).to_bits()))
}

#[test]
fn the_screen_is_the_caps_in_the_dark_and_in_sunlight_and_brighter_between() {
    // The 1.9.7 cap: max(1/L, 1/64).
    let cap = |l: f32| (1.0 / l).max(1.0 / 64.0);
    // Dark places, evenings, nights (L up to 16) and sunlight (L 256 on): as in 1.9.7.
    for l in [0.001f32, 0.5, 1.0, 4.0, 8.0, 10.7, 16.0, 256.0, 300.0, 1000.0, 1e6] {
        assert_eq!(factor(l), cap(l), "L {l}");
    }
    let mut l = 0.01f32;
    let mut last = 0.0f32;
    while l <= 4096.0 {
        let f = factor(l);
        // Never below the 1.9.7 cap, and never more than twice it.
        assert!(f >= cap(l) && f <= 2.0 * cap(l), "L {l}: {f}");
        // Within 9% of L^-1/2 / 4 where that is above the cap.
        let want = 0.25 * l.powf(-0.5);
        if want > 1.01 * cap(l) {
            assert!((f / want - 1.0).abs() < 0.09, "L {l}: {f} for {want}");
        }
        // The screen (factor x L) never gets darker as the place gets brighter.
        assert!(f * l >= last * 0.999, "L {l}");
        last = f * l;
        l *= 1.03;
    }
    // A lit room (L 64): twice 1.9.7's.
    assert_eq!(factor(64.0) * 64.0, 2.0);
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
