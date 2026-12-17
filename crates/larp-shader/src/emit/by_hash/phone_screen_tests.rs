//! The phone screen cap ported from PascalVODKA (hofnim, PR #36): the three edits to
//! 909d7b7af414d9e0 fill their byte ranges exactly and load the 1/64 cap.
use super::{apply_code_rules, code_rules_for};

const LEN: usize = 7040;
const FNV: u64 = 0x9d88_3fda_e7bb_eed0;

#[test]
fn the_phone_screen_edits_fill_their_ranges_and_cap_at_one_sixty_fourth() {
    let rules: Vec<_> = code_rules_for(LEN, FNV).collect();
    let ranges: Vec<_> = rules.iter().map(|r| (r.from, r.to, r.words.len())).collect();
    assert_eq!(
        ranges,
        [(0x1638, 0x166c, 13), (0x172c, 0x1734, 2), (0x176c, 0x1798, 11)]
    );
    for r in &rules {
        assert!(r.every_host);
        assert_eq!(r.to, r.from + 4 * r.words.len());
    }
    // 0x3C800000 is 1/64 as an f32; both ways to the emissive carry it.
    assert_eq!(f32::from_bits(0x3C80_0000), 1.0 / 64.0);
    let caps = rules
        .iter()
        .filter(|r| r.words.contains(&0x3C80_0000))
        .count();
    assert_eq!(caps, 2);

    let mut code = vec![0u8; LEN];
    apply_code_rules(&mut code, rules.iter().copied());
    let word = |at: usize| u32::from_le_bytes(code[at..at + 4].try_into().unwrap());
    assert_eq!(word(0x1638), 0xF424_019C);
    assert_eq!(word(0x1668), 0x0E24_2C06);
    assert_eq!(word(0x172c), 0xF424_019C);
    assert_eq!(word(0x1794), 0x0E40_3B1B);
    // Outside the three ranges nothing changes.
    assert!(code[..0x1638].iter().all(|&b| b == 0));
    assert!(code[0x1798..].iter().all(|&b| b == 0));
}
