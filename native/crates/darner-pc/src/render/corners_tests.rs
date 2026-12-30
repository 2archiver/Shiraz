//! The arguments of draws on the card. (A draw with a vertex program against one with a mesh program: `recorder_tests.rs`.)
use super::super::testgpu::{Gpu, committed};
use super::*;

/// The arguments as they were drawn with, and where they stood: noughts, two buffers, the ring's end.
#[test]
fn arguments_are_made_for_many_draws_at_once() {
    let Some(gpu) = Gpu::get() else { return };
    let corners = Corners::new(&gpu.device).expect("corners");
    let upload = |bytes| committed(&gpu.device, D3D12_HEAP_TYPE_UPLOAD, bytes, D3D12_RESOURCE_FLAG_NONE);
    let map = |b: &ID3D12Resource| {
        let mut p = std::ptr::null_mut();
        // SAFETY: a buffer the processor writes.
        unsafe { b.Map(0, None, Some(&mut p)) }.expect("mapped");
        p.cast::<u32>()
    };
    // The engine's arguments: two buffers, and draws with nothing to draw.
    let (first, second, pairs) = (upload(4096), upload(4096), upload(4096));
    let groups: [[u32; 3]; 4] = [[5, 1, 1], [0, 1, 1], [3, 0, 1], [3, 1, 0]];
    // SAFETY: mapped buffers this long.
    unsafe {
        map(&first).cast::<[[u32; 3]; 4]>().write(groups);
        map(&second).add(25).cast::<[u32; 3]>().write([2, 1, 1]);
    }
    // 100 draws of the second buffer's, to have more than one group of threads; and the counter just in front of the ring's end.
    let va = |b: &ID3D12Resource| unsafe { b.GetGPUVirtualAddress() };
    let mut places: Vec<(u64, u32, u32)> = (0..4).map(|n| (va(&first), 12 * n, n)).collect();
    places.extend((4..104).map(|n| (va(&second), 100, n)));
    let begins = 3 * ROOM - 400;
    gpu.write_buffer(&corners.pool, COUNTER, &begins.to_le_bytes());
    let pairs_at = (va(&pairs), map(&pairs));
    let dispatch = |bytes| {
        assert_eq!(bytes, 8 * 104);
        pairs_at
    };
    // Two of a mesh program in quarters: the first draw's arguments, and one with nothing to draw.
    let in_quarters = [(va(&first), 0, 104 | IN_QUARTERS), (va(&first), 24, 105 | IN_QUARTERS)];
    let pairs_of_two = |_| (pairs_at.0 + 2048, pairs_at.1.wrapping_add(512));
    // SAFETY: an open list; live buffers.
    gpu.run(|list| unsafe {
        corners.record_arguments(list, &mut places.clone(), dispatch);
        corners.record_arguments(list, &mut in_quarters.clone(), pairs_of_two);
    });
    let quarters = gpu.read_buffer(&corners.pool, 32 * 104, 64);
    let words = |at: usize| -> [u32; 4] { std::array::from_fn(|i| u32::from_le_bytes(quarters[at + 4 * i..][..4].try_into().unwrap())) };
    assert_eq!([words(0), words(32)], [[4, 5, 1, 0], [4, 0, 1, 0]]);
    let read: Vec<[u32; 8]> = gpu
        .read_buffer(&corners.pool, 0, 32 * 104)
        .chunks(32)
        .map(|s| std::array::from_fn(|i| u32::from_le_bytes(s[4 * i..4 * i + 4].try_into().unwrap())))
        .collect();
    let mut taken = Vec::new();
    for (n, slot) in read.iter().enumerate() {
        let want = match n {
            0 => 5,
            1..4 => 0,
            _ => 2,
        };
        let [count, instances, start, base, of_instance, x, y, z] = *slot;
        assert_eq!([count, instances, base, of_instance, x, y, z], [384 * want, 1, 0, 0, want, 1, 1], "slot {n}: {slot:?}");
        if want != 0 {
            assert!(start + count <= ROOM, "slot {n} lies over the ring's end: {start}");
            // (None of them fits the 400 numbers in front of the end.)
            assert!(start < 1 << 20, "{start}");
            taken.push((start, start + count));
        }
    }
    taken.sort_unstable();
    assert_eq!(taken.len(), 101);
    assert!(taken.windows(2).all(|w| w[0].1 <= w[1].0), "two draws with the same numbers: {taken:?}");

    // The counter, read some frames late: what a frame took of the ring.
    let again = |frames: u32| {
        for _ in 0..frames {
            corners.frame();
            // SAFETY: as above.
            gpu.run(|list| unsafe { corners.record_arguments(list, &mut places.clone(), dispatch) });
        }
    };
    again(8);
    let (numbers, frames) = (corners.counts.numbers.load(Relaxed), corners.counts.frames.load(Relaxed));
    assert!(frames >= 3 && numbers == frames * 384 * (5 + 100 * 2), "{numbers} in {frames}");
    assert!(corners.line().contains("205 groups a frame"), "{}", corners.line());
    let said = gpu.complaints();
    assert!(said.is_empty(), "{}", said.join(" | "));
}

/// Frames that take more than the ring go on as they are, as long as each of their lists has room; lists that take too much of it are cut.
#[test]
fn only_a_list_that_is_too_large_for_the_ring_counts() {
    let Some(gpu) = Gpu::get() else { return };
    let corners = Corners::new(&gpu.device).expect("corners");
    let upload = |bytes| committed(&gpu.device, D3D12_HEAP_TYPE_UPLOAD, bytes, D3D12_RESOURCE_FLAG_NONE);
    let (arguments, pairs) = (upload(4096), upload(65536));
    let mapped = |b: &ID3D12Resource| {
        let mut p = std::ptr::null_mut();
        // SAFETY: a buffer the processor writes.
        unsafe { b.Map(0, None, Some(&mut p)) }.expect("mapped");
        p.cast::<u32>()
    };
    let (groups, to) = (mapped(&arguments), mapped(&pairs));
    // SAFETY: live buffers.
    let (from, pairs) = unsafe { (arguments.GetGPUVirtualAddress(), pairs.GetGPUVirtualAddress()) };
    // A frame of so many lists, each of so many draws of so many groups.
    let frames = |count: u32, lists: u32, draws: u32, of: u32| {
        // SAFETY: the card is through with the frame before (`run` waits); a mapped buffer.
        unsafe { groups.cast::<[u32; 3]>().write([of, 1, 1]) };
        for _ in 0..count {
            corners.frame();
            (0..lists).for_each(|_| {
                let mut places: Vec<(u64, u32, u32)> = (0..draws).map(|n| (from, 0, n)).collect();
                // SAFETY: an open list; live buffers, with room for the draws.
                gpu.run(|list| unsafe { corners.record_arguments(list, &mut places, |_| (pairs, to)) });
            });
        }
    };
    let now = || (corners.off(), corners.limit.load(Relaxed), corners.counts.cut.load(Relaxed));
    let full = |draws: usize| corners.full(&Front { draws: vec![(0, Draw { base: 0, at: 0, program: std::ptr::null(), words: [0; WORDS], views: [0; VIEWS], addrs: [0; ADDRS] }); draws], ..Default::default() });
    let all = DRAWS as u32;

    // Four lists with 0.43 of the ring each, together 1.7 of it.
    frames(12, 4, 100, 187);
    assert!(corners.counts.most.load(Relaxed) > u64::from(ROOM) * 3 / 2, "{}", corners.line());
    // (A draw whose piece would lie over the ring's end takes another one.)
    let most = corners.counts.most_of_list.load(Relaxed) / (187 * 384);
    assert!((100..104).contains(&most), "{}", corners.line());
    assert_eq!(now(), (false, all, 0), "{}", corners.line());

    // One list with 0.6 of it, 400 draws: from then on they end after 165. When there is none for a while, they get longer again.
    frames(1, 1, 400, 66);
    frames(LATE as u32 + 1, 1, 10, 5);
    assert_eq!(now(), (false, 165, 1), "{}", corners.line());
    assert_eq!([164, 165].map(full), [false, true]);
    frames(CALM + 1, 1, 10, 5);
    assert_eq!(now(), (false, 330, 1), "{}", corners.line());

    // Three draws that alone take more than the ring cannot be helped.
    frames(1, 1, 3, 21845);
    frames(LATE as u32 + 1, 1, 10, 5);
    assert!(corners.off(), "{}", corners.line());
    let said = gpu.complaints();
    assert!(said.is_empty(), "{}", said.join(" | "));
}

#[test]
fn a_list_is_cut_by_what_its_draws_took() {
    let all = DRAWS as u32;
    assert_eq!(cut(all, 4000, ROOM / 2, ROOM), Some(all));
    assert_eq!(cut(all, 1000, ROOM, ROOM), Some(250));
    assert_eq!(cut(100, 1000, ROOM, ROOM), Some(100));
    assert_eq!(cut(all, 70, ROOM, ROOM), Some(LEAST));
    assert_eq!([cut(all, LEAST, ROOM, ROOM), cut(all, LEAST, ROOM + 1, ROOM)], [Some(LEAST), None]);
    // (More than the ring, with draws enough to divide.)
    assert_eq!(cut(all, 1000, 2 * ROOM, ROOM), Some(125));
}

#[test]
fn ring_size_defaults_to_64mb_and_respects_override() {
    assert_eq!(ring_words_for(None, Some(7890 << 20)), ROOM);
    assert_eq!(ring_words_for(None, Some(8192 << 20)), ROOM);
    assert_eq!(ring_words_for(None, Some(10053 << 20)), ROOM);
    assert_eq!(ring_words_for(None, Some(16384 << 20)), ROOM);
    assert_eq!(ring_words_for(None, None), ROOM);
    assert_eq!(ring_words_for(Some("64"), Some(7890 << 20)), ROOM);
    assert_eq!(ring_words_for(Some("32"), Some(16384 << 20)), ROOM_COMPACT);
    assert_eq!(max_groups_for(ROOM), 21845);
    assert_eq!(max_groups_for(ROOM_COMPACT), 10922);
}

#[test]
fn the_switch_says_which_mesh_programs_are_drawn_as_vertex_programs() {
    assert_eq!(
        [Vertices::of_for("", || true), Vertices::of_for("", || false), Vertices::of_for("0", || true), Vertices::of_for("1", || false), Vertices::of_for(r"D:\programs", || true)],
        [Vertices::Packed(HashSet::new()), Vertices::Off, Vertices::Off, Vertices::Packed(HashSet::new()), Vertices::Folder(r"D:\programs".into())]
    );
    let file = std::env::temp_dir().join(format!("shiraz_left_out_{}.txt", std::process::id()));
    let name = file.to_string_lossy().into_owned();
    // (Without the list of those to leave out, all are.)
    assert_eq!(Vertices::of_for(&name, || true), Vertices::Off);
    std::fs::write(&file, "00000000000000ff\r\n\r\n  1a  \r\nnot a hash\r\n").unwrap();
    assert_eq!(Vertices::of_for(&name, || true), Vertices::Packed([0xff, 0x1a].into()));
    let _ = std::fs::remove_file(&file);
}
