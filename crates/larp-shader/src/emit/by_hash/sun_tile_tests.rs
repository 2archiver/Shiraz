//! Sun tile edits adapted from @frizzynero (nerofrizzy/Whiskey v0.1.1).
//! Exercise both settings without mutating the environment of other tests.
use super::{
    Feed, apply_code_rules, code_rules_for, code_rules_with, feed_code, feed_replacements,
    lds_rule, replace_code, sun_tile_requested,
};

const LEN: usize = 7424;
const FNV: u64 = 0x7c6d_ae8c_1b0c_607b;
const EDITS: [(usize, u32); 2] = [(0x1330, 0x8709_8F14), (0x1354, 0x98AE_0809)];

#[test]
fn only_an_explicit_zero_disables_the_matching_program() {
    assert!(!sun_tile_requested(Some("0")));
    for value in [
        None,
        Some(""),
        Some("1"),
        Some("true"),
        Some("on"),
        Some(" 1 "),
    ] {
        assert!(sun_tile_requested(value));
    }
    for (len, fnv, enabled) in [
        (LEN, FNV, false),
        (LEN + 4, FNV, true),
        (LEN, FNV ^ 1, true),
        (LEN, 0x2f03_a2df_1050_3cef, true), // container ID, not stored-code FNV
    ] {
        let rules = code_rules_with(len, fnv, || enabled);
        let mut f = Feed(blake3::Hasher::new());
        assert!(!feed_replacements(&mut f, rules));
        assert_eq!(f.0.finalize(), blake3::hash(&[]));
    }
    let mut unrelated = vec![0x5a; LEN];
    replace_code(&mut unrelated);
    assert_eq!(unrelated, vec![0x5a; LEN]);
}

#[test]
fn both_edits_are_keyed_in_order_without_lds_or_unrelated_changes() {
    let mut expected = blake3::Hasher::new();
    for (at, word) in EDITS {
        // Code tag, stored key, byte range, word list and every_host.
        for n in [
            1,
            LEN as u64,
            FNV,
            at as u64,
            (at + 4) as u64,
            1,
            u64::from(word),
            1,
        ] {
            expected.update(&n.to_le_bytes());
        }
    }
    let mut f = Feed(blake3::Hasher::new());
    assert!(feed_replacements(
        &mut f,
        code_rules_with(LEN, FNV, || true)
    ));
    assert_eq!(f.0.finalize(), expected.finalize());
    assert_eq!(lds_rule(LEN, FNV), None);

    // Check the actual process setting used by both postfx and the shader cache.
    let enabled = std::env::var("LARP_SUN_TILE_PACK").ok().as_deref() != Some("0");
    assert_eq!(
        code_rules_for(LEN, FNV).count(),
        if enabled { 2 } else { 0 }
    );
    let mut active = Feed(blake3::Hasher::new());
    assert_eq!(feed_code(&mut active, LEN, FNV, false), enabled);
    let want = if enabled {
        expected.finalize()
    } else {
        blake3::hash(&[])
    };
    assert_eq!(active.0.finalize(), want);

    // The existing water program has rules of its own, in either setting.
    let water = |on| {
        let mut f = Feed(blake3::Hasher::new());
        let rules = code_rules_with(78528, 0x50dd_1599_dd20_8467, || on);
        assert!(feed_replacements(&mut f, rules));
        f.0.finalize()
    };
    assert_eq!(water(true), water(false));
}

#[test]
fn only_the_shift_and_or_are_replaced() {
    // Re-encode the two original scalar instructions in a synthetic sentinel buffer.
    let mut code = vec![0xa5; LEN];
    code[0x1330..0x1334].copy_from_slice(&0x8F09_8414u32.to_le_bytes());
    code[0x1354..0x1358].copy_from_slice(&0x882E_0908u32.to_le_bytes());
    let mut expected = code.clone();
    apply_code_rules(&mut code, code_rules_with(LEN, FNV, || false));
    assert_eq!(code, expected);
    for (at, word) in EDITS {
        expected[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    apply_code_rules(&mut code, code_rules_with(LEN, FNV, || true));
    assert_eq!(code, expected);
    for ((at, _), text) in EDITS
        .into_iter()
        .zip(["s_and_b32 s9, s20, 15", "s_lshl4_add_u32 s46, s9, s8"])
    {
        let mut bytes = code[at..at + 4].to_vec();
        bytes.extend(0xBF81_0000u32.to_le_bytes()); // s_endpgm
        let insts = crate::gfx10::decode(&bytes).unwrap();
        assert_eq!(insts.len(), 2);
        for wave64 in [false, true] {
            assert_eq!(insts[0].text(wave64), text);
        }
    }
}

#[test]
fn packed_byte_preserves_both_nibbles_before_any_store_conversion() {
    let pack = |s20: u32, s8: u32| ((s20 & 15) << 4) + s8;
    for s20 in (0..=255u32).chain([0x8000_0000, 0xffff_fff0, u32::MAX]) {
        for s8 in 0..=15 {
            let packed = pack(s20, s8);
            assert_eq!(packed, ((s20 << 4) | s8) & 255);
            assert_eq!(packed >> 4, s20 & 15);
            assert_eq!(packed & 15, s8);
        }
    }
    // A saturating byte conversion would set bit 1. Truncation already preserves it.
    let original = (0x21u32 << 4) | 1;
    assert_eq!(original.min(255), 0xff);
    assert_eq!(pack(0x21, 1), 0x11);
    // The captured low-field bound matters. With overlapping bits, addition carries.
    let (s20, s8) = (1, 16);
    assert_eq!(pack(s20, s8), 32);
    assert_ne!(pack(s20, s8), (s20 << 4) | s8);
}

// (Here, not in `by_hash.rs`: that file is a part of what every kept translation is known by.)
/// CS_Slod_BatchCull and its siblings: the halves of a group meet before its first lane takes
/// the group off the batch's count, and again before that count is read, on hosts of 32-lane
/// waves only.
#[test]
fn slod_batches_wait_for_both_halves_of_a_group() {
    const BARRIER: u32 = 0xbf8a_0000;
    // The length and the key of the code, the patch before the branch, the wait after the count.
    const PROGRAMS: [(usize, u64, usize, usize); 6] = [
        (21376, 0x0d55_91d8_3a5a_8bcb, 0x4ee8, 0x4f30),
        (11136, 0x0454_e1ad_b35e_9aac, 0x26c8, 0x2710),
        (8832, 0x3038_4946_b5c4_c819, 0x1e74, 0x1eb0),
        (8832, 0x9b23_a084_7bc3_2624, 0x1e74, 0x1eb0),
        (19584, 0x3f88_2082_9385_7e16, 0x4808, 0x4850),
        (19584, 0xf37f_3f88_02d6_64ce, 0x4800, 0x4848),
    ];
    for (len, fnv, before, after) in PROGRAMS {
        let rules: Vec<&super::Code> = super::CODE.iter().filter(|r| r.len == len && r.fnv == fnv).collect();
        let [count, read] = rules[..] else {
            panic!("{fnv:#018x}: {} rules", rules.len());
        };
        assert_eq!((count.from, read.from, read.to), (before, after, after + 4), "{fnv:#018x}");
        // The code moves by the room of a dropped wait: it fills its stretch exactly.
        assert_eq!(count.to, before + 4 * count.words.len(), "{fnv:#018x}");
        assert!(count.to <= read.from && read.to <= len, "{fnv:#018x}");
        // Every lane waits: the barrier stands before exec is cut down to the first lane.
        assert_eq!(count.words[0], BARRIER, "{fnv:#018x}");
        assert_eq!(count.words[1] & 0xff80_ff00, 0xbe80_2400, "{fnv:#018x}: s_and_saveexec_b64");
        assert_eq!(read.words, [BARRIER], "{fnv:#018x}");
        // The other lanes' branch still passes the count, and not the second wait.
        assert_eq!(count.words[2] >> 16, 0xbf88, "{fnv:#018x}: s_cbranch_execz");
        let target = before + 12 + 4 * (count.words[2] & 0xffff) as usize;
        assert!((count.to..=read.from).contains(&target), "{fnv:#018x}: to {target:#x}");
        // A host with the console's waves keeps the title's code.
        assert!(!count.every_host && !read.every_host, "{fnv:#018x}");
    }
}

/// The light grid's program takes the view's size while it still has the buffer that size is in, and makes a tile's four edges of it.
#[test]
fn a_tile_of_the_light_grid_has_its_edges_by_the_views_size() {
    let rule = super::CODE.iter().find(|r| r.len == 47232 && r.fnv == 0xe7e7_54db_dba2_9163).unwrap();
    // (With an end behind it: the program goes on there.)
    const S_ENDPGM: u32 = 0xBF81_0000;
    let code: Vec<u8> = rule.words.iter().chain([&S_ENDPGM]).flat_map(|w| w.to_le_bytes()).collect();
    let text: Vec<String> = crate::gfx10::decode(&code).unwrap().iter().map(|i| i.text(true)).collect();
    let at = |what: &str| text.iter().position(|t| t == what).unwrap_or_else(|| panic!("no {what} in {text:#?}"));
    assert!(at("s_buffer_load_dwordx2 s[44:45], s[16:19], 0x000044") < at("s_buffer_load_dwordx4 s[16:19], s[16:19], 0x00001c"));
    let loaded = text.iter().rposition(|t| t == "s_waitcnt lgkmcnt(0)").unwrap();
    for (size, over, edges) in [
        ("v_rcp_iflag_f32 v7, s44", "v_mul_legacy_f32 v7, lit(0x42000000), v7", ["v_mul_legacy_f32 v44, v6, v7", "v_mul_legacy_f32 v42, v5, v7 clamp"]),
        ("v_rcp_iflag_f32 v2, s45", "v_mul_legacy_f32 v2, lit(0x42000000), v2", ["v_mul_legacy_f32 v43, v4, v2", "v_mul_legacy_f32 v41, v11, v2 clamp"]),
    ] {
        assert!(loaded < at(size) && at(size) < at(over));
        assert!(edges.iter().all(|edge| at(over) < at(edge)));
    }
    // To the last byte of the stretch: nothing of the title's code is left standing half.
    assert_eq!(rule.words.len() * 4, rule.to - rule.from);
    assert_eq!(text.last().unwrap(), "s_endpgm");
}
