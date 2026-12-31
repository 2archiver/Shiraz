//! The whole way of a mesh draw through this renderer, on Windows' software card: with the mesh program and with the vertex program in it
//! (`crate::corners`) it makes the same picture.
use super::*;
use crate::host::{Host, HostList};
use windows::Win32::Graphics::Dxgi::Common::*;

const SIDE: u32 = 64;

struct Depth {
    texture: ID3D12Resource,
    _heap: ID3D12DescriptorHeap,
    view: D3D12_CPU_DESCRIPTOR_HANDLE,
}

impl Depth {
    fn new(host: &Host) -> Depth {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(SIDE),
            Height: SIDE,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let card = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: descriptions that live for the calls; the view is of the texture just made.
        unsafe {
            host.device
                .CreateCommittedResource(&card, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_DEPTH_WRITE, None, &mut texture)
                .expect("a depth texture");
            let texture = texture.unwrap();
            let heap: ID3D12DescriptorHeap = host
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV, NumDescriptors: 1, ..Default::default() })
                .expect("a heap");
            let view = heap.GetCPUDescriptorHandleForHeapStart();
            host.device.CreateDepthStencilView(&texture, None, view);
            Depth { texture, _heap: heap, view }
        }
    }

    /// Every pixel's depth.
    fn read(&self, host: &Host) -> Vec<f32> {
        const ROW: u32 = 256;
        assert_eq!(ROW, SIDE * 4);
        let list = host.new_list().unwrap();
        // (A list that nothing is known to be in is not sent.)
        list.note_gpu_work();
        let to = host.read_back_buffer(crate::hostmem::Pool::Bind, u64::from(ROW * SIDE)).unwrap();
        // SAFETY: an open list, and resources that live until it has run.
        unsafe {
            let mut from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(self.texture.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let footprint = D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R32_TYPELESS, Width: SIDE, Height: SIDE, Depth: 1, RowPitch: ROW };
            let mut into = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(to.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: footprint } },
            };
            self.goes(&list, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_COPY_SOURCE);
            list.list.CopyTextureRegion(&into, 0, 0, 0, &from, None);
            self.goes(&list, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
            std::mem::ManuallyDrop::drop(&mut from.pResource);
            std::mem::ManuallyDrop::drop(&mut into.pResource);
        }
        list.close();
        stands(host, "the end of the list that reads");
        host.execute(&[&list]);
        ran(host, "reading the picture");
        let mut p = std::ptr::null_mut();
        // SAFETY: a buffer of so many bytes that the card is through with.
        let read = unsafe {
            to.Map(0, None, Some(&mut p)).unwrap();
            let read = std::slice::from_raw_parts(p.cast::<f32>(), (SIDE * SIDE) as usize).to_vec();
            to.Unmap(0, None);
            read
        };
        list.release();
        read
    }

    fn goes(&self, list: &HostList, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) {
        let mut barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(Some(self.texture.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: from,
                    StateAfter: to,
                }),
            },
        };
        // SAFETY: an open list, a live texture; its count is given back behind the call.
        unsafe {
            list.list.ResourceBarrier(std::slice::from_ref(&barrier));
            std::mem::ManuallyDrop::drop(&mut (*barrier.Anonymous.Transition).pResource);
        }
    }
}

/// The device is there behind `what`; else everything that is known of why it went.
fn stands(host: &Host, what: &str) {
    host.log_messages();
    // SAFETY: a plain query.
    if let Err(e) = unsafe { host.device.GetDeviceRemovedReason() } {
        crate::host::fail(format_args!("the device went at {what} ({e})"));
    }
}

/// The card has run all that was sent to it, and is still there.
fn ran(host: &Host, what: &str) {
    let behind = host.new_list().unwrap();
    behind.close();
    // SAFETY: our device; with no event the call comes back when the fence is there (at once if the device goes).
    unsafe {
        let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
        host.run_own(&behind.list, &fence, 1).expect("a signal");
        let _ = fence.SetEventOnCompletion(1, Default::default());
        // (A device that goes ends every fence at once, and says why a moment later.)
        if fence.GetCompletedValue() != 1 {
            println!("lost: {what}");
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    stands(host, what);
    println!("ran: {what}");
    behind.release();
}

/// One list with the draws `(right, triangles, groups)`, behind a dispatch or a copy if it `wrote`: what is in the depth texture then.
fn picture(host: &Host, pipeline: This, draws: &[(f32, u32, u32)], wrote: bool) -> Vec<f32> {
    let depth = Depth::new(host);
    let list = host.new_list().unwrap();
    list.note_gpu_work();
    let mut state = Box::<State>::default();
    state.reset(pipeline);
    // (The title sets its heaps before it draws anything.)
    static HEAPS: std::sync::OnceLock<[usize; 2]> = std::sync::OnceLock::new();
    let heaps = HEAPS.get_or_init(|| crate::descriptor::heaps_of_a_title().map(|heap| heap as usize));
    state.set_heaps(&heaps.map(|heap| heap as This));
    if wrote {
        list.bump_indirect_epoch();
    }
    // SAFETY: an open list and a live view.
    unsafe {
        list.list.ClearDepthStencilView(depth.view, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, None);
        list.list.OMSetRenderTargets(0, None, false, Some(&depth.view));
    }
    state.set_topology(&list, 4);
    let side = SIDE as f32;
    state.set_viewports(&list, &[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: side, Height: side, MinDepth: 0.0, MaxDepth: 1.0 }]);
    state.set_scissors(&list, &[RECT { left: 0, top: 0, right: SIDE as i32, bottom: SIDE as i32 }]);
    for &(right, triangles, groups) in draws {
        state.set_constants(false, 0, &[right.to_bits(), triangles, 0, 0], 0);
        state.dispatch_mesh(&list, [groups, 1, 1]);
    }
    stands(host, "the draws in the list");
    list.close();
    stands(host, "the end of the list with the draws");
    host.execute(&[&list]);
    ran(host, "the draws on the card");
    let read = depth.read(host);
    list.release();
    read
}

/// What the strip's draws cover, by hand: `Some` for a pixel whose centre is not just on the edge of one.
fn by_hand(draws: &[(f32, u32, u32)]) -> Vec<Option<bool>> {
    let side = SIDE as f64;
    let mut all = Vec::new();
    for row in 0..SIDE {
        // How far down the row is; corner `n` is at the target's lower edge if `n` is even, else at the upper one, a 64th of its width behind the last.
        let down = (f64::from(row) + 0.5) / side;
        let edge = |n: u32, right: f32| {
            let x = |n: u32| (f64::from(n) / 64.0 + f64::from(right)) * side / 2.0;
            let (lower, upper) = if n % 2 == 0 { (n, n + 1) } else { (n + 1, n) };
            x(upper) + (x(lower) - x(upper)) * down
        };
        for column in 0..SIDE {
            let at = f64::from(column) + 0.5;
            let mut pixel = Some(false);
            for &(right, triangles, _) in draws.iter().filter(|d| d.1 > 0) {
                let (left, end) = (edge(0, right), edge(triangles, right));
                if left < at && at < end {
                    pixel = Some(true);
                    break;
                }
                if at == left || at == end {
                    pixel = None;
                }
            }
            all.push(pixel);
        }
    }
    all
}

fn as_by_hand(picture: &[f32], draws: &[(f32, u32, u32)]) {
    let wrong = picture.iter().zip(by_hand(draws)).filter(|&(&z, want)| want.is_some_and(|want| want != (z == 0.0))).count();
    let covered = picture.iter().filter(|&&z| z == 0.0).count();
    println!("{} draws cover {covered} of {} pixels, {wrong} of them wrong", draws.len(), picture.len());
    assert_eq!(wrong, 0);
}

/// Run alone, with `SHIRAZ_TEST_HOST=warp` and `SHIRAZ_SHAPES=1`: the vertex program draws what the title's mesh program says, reckoned by hand.
#[test]
#[ignore = "requires a process of its own and Windows' software card"]
fn a_vertex_program_draws_what_the_mesh_program_says() {
    let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).with_ansi(false).with_writer(std::io::stdout).try_init();
    let host = crate::host::host().expect("a device");
    let [_, vertices] = crate::pipeline::strip::pipelines();
    assert!(crate::corners::on());
    let drawn = || crate::corners::get().expect("what the lists share").drawn();
    let whole = vec![(0.0, 62, 1)];
    let two = vec![(0.0, 20, 2), (1.0, 31, 1)];
    let many: Vec<_> = (0..200).map(|n| (n as f32 / 100.0, n % 62, 1 + n % 3)).collect();
    for (draws, after) in [(whole, [1, 1]), (two, [3, 2]), (many, [203, 3])] {
        as_by_hand(&picture(host, vertices, &draws, false), &draws);
        assert_eq!(drawn(), after);
    }
}

/// Run alone, with `SHIRAZ_TEST_HOST=warp` and `SHIRAZ_SHAPES=1`.
#[test]
#[ignore = "requires a process of its own and Windows' software card"]
fn a_mesh_program_and_its_vertex_program_draw_the_same() {
    // What the renderer says of it, for the log of the checks.
    let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).with_ansi(false).with_writer(std::io::stdout).try_init();
    let host = crate::host::host().expect("a device");
    stands(host, "its beginning");
    assert!(host.mesh_shaders(), "no mesh programs");
    let [meshes, vertices] = crate::pipeline::strip::pipelines();
    stands(host, "making the pipelines");
    assert!(crate::corners::on());
    let drawn = || crate::corners::get().expect("what the lists share").drawn();
    let covered = |p: &[f32]| p.iter().filter(|&&z| z == 0.0).count();

    // (Nothing drawn: what stands behind the draws works by itself.)
    assert_eq!(covered(&picture(host, meshes, &[], false)), 0);
    let whole = [(0.0, 62, 1)];
    let want = picture(host, meshes, &whole, false);
    assert_eq!(drawn(), [0, 0]);
    as_by_hand(&want, &whole);
    // (The left half but for a last strip: 62 of 64 columns' worth.)
    println!("{} of {} pixels", covered(&want), want.len());
    assert!((want.len() / 3..want.len() * 2 / 3).contains(&covered(&want)), "{}", covered(&want));
    assert!(want == picture(host, vertices, &whole, false), "another picture");
    assert_eq!(drawn(), [1, 1]);

    // Two draws with other constants, the first of two groups; more of them than a stretch of slots has.
    let two = [(0.0, 20, 2), (1.0, 31, 1)];
    let want = picture(host, meshes, &two, false);
    assert!(want == picture(host, vertices, &two, false), "another picture of two draws");
    assert_eq!(drawn(), [3, 2]);
    let many: Vec<_> = (0..200).map(|n| (n as f32 / 100.0, n % 62, 1 + n % 3)).collect();
    let want = picture(host, meshes, &many, false);
    assert!(want == picture(host, vertices, &many, false), "another picture of many draws");
    assert_eq!(drawn(), [203, 3]);

    // A list that wrote a buffer keeps the mesh program: what ran in front of it would not see that.
    let want = picture(host, meshes, &whole, true);
    assert!(want == picture(host, vertices, &whole, true), "another picture behind a write");
    assert_eq!(drawn(), [203, 3]);
}
