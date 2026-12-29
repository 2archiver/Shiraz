//! Shiraz: the marches through air, haze and clouds (`shaders/replace/8bbcbda6008eaa37` and `c7feccae4e01e454`) against the programs they were made of
//! (`before/`), on WARP: made-up air, and every bit of what they write.
//!
//! What a program reads is taken from the source of the one before: each view it opens, by its table and its place in there.
use std::collections::BTreeMap;
use std::mem::ManuallyDrop;

use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::super::pipelines::tests::compiled;
use super::super::testgpu::{Gpu, committed};
use super::tiles::warp;

const RGBA: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
/// Tiles of 8 x 4 pixels, and pixels.
const GRID: [u32; 2] = [6, 8];
const SIZE: [u32; 2] = [GRID[0] * 8, GRID[1] * 4];
/// What the volumes written have, and the slices of a column.
const COLUMNS: [u32; 3] = [16, 16, 68];
/// The two tables' lists of views lie behind each other in one buffer.
const PASS: u32 = 128;

/// A view a program opens.
#[derive(Clone, Debug, PartialEq)]
struct View {
    name: String,
    kind: String,
    /// Its place in the lists.
    word: u32,
}

/// `scene(3232)` or `pass(64)`: the place in the lists.
fn place(text: &str) -> Option<u32> {
    let (table, rest) = if let Some(r) = text.strip_prefix("scene(") { (0, r) } else { (PASS, text.strip_prefix("pass(")?) };
    Some(table + rest.split(')').next()?.parse::<u32>().ok()? / 32)
}

fn views(source: &str) -> Vec<View> {
    let mut all: Vec<View> = Vec::new();
    for line in source.lines().map(str::trim) {
        let Some((head, tail)) = line.split_once(" = ") else { continue };
        let Some((kind, name)) = head.rsplit_once(' ') else { continue };
        let at = tail.strip_prefix("ResourceDescriptorHeap[slot(").or(tail.strip_prefix("raw(")).and_then(place);
        if let Some(word) = at
            && !all.iter().any(|v| v.word == word)
        {
            all.push(View { name: name.to_owned(), kind: kind.to_owned(), word });
        }
    }
    all
}

/// Numbers that look like chance and are the same each time.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn between(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * ((self.next() >> 8) as f32 / 16_777_216.0)
    }
    fn one_in(&mut self, n: u32) -> bool {
        (self.next() >> 5).is_multiple_of(n)
    }
}

/// Words of a buffer by the byte.
struct Rows(Vec<u32>);

impl Rows {
    fn new(dice: &mut Dice, bytes: usize) -> Rows {
        Rows((0..bytes.div_ceil(4)).map(|_| dice.between(0.05, 1.0).to_bits()).collect())
    }
    fn put(&mut self, at: usize, all: &[f32]) -> &mut Rows {
        all.iter().zip(at / 4..).for_each(|(v, i)| self.0[i] = v.to_bits());
        self
    }
    fn whole(&mut self, at: usize, all: &[u32]) -> &mut Rows {
        self.0[at / 4..][..all.len()].copy_from_slice(all);
        self
    }
}

/// The settings of a sky: a layer of clouds from 50 to 400 up, the eye in or under it, and haze on the ground.
fn buffer(name: &str, scene: u32, dice: &mut Dice) -> Vec<u32> {
    let mut r = Rows::new(dice, 3584);
    let [w, h] = SIZE.map(|s| s as f32);
    match name {
        "frame" => {
            r.put(432, &[0.5 / w, 0.5 / h]).put(480, &[0.01, 0.01, 0.01, 0.02]).put(496, &[0.001, 0.0]).whole(504, &[scene % 4]).put(508, &[0.4]);
            r.put(528, &[0.002, 0.002]).put(720, &[0.3, 0.5]).put(848, &[0.02, 0.03, 0.04]).put(912, &[0.004, 0.005, 0.006]).put(944, &[0.02, 0.025, 0.03]);
            r.put(816, &[0.01, 0.008, 0.006]).put(992, &[50.0, 400.0, 1.0 / 350.0]).put(1008, &[0.004]).put(1048, &[0.01, 800.0]);
            r.put(1168, &[0.48, 0.6, 0.64]).put(1184, &[-0.48, -0.6, 0.64]).put(1200, &[(scene % 5) as f32]);
            r.put(1968, &[0.1, 0.2, 0.3, 20.0]).put(2016, &[0.3, 0.2, 0.1, 9.0]).put(2048, &[0.0, 300.0, 700.0, 0.001]).put(2144, &[0.0, 0.0, 0.0, 0.002]);
            // Local haze: by height, by distance, and round a place.
            r.put(2192, &[0.0, if scene % 7 == 3 { 2.0 } else { 0.0 }, 0.002, 1.5]).put(2216, &[100.0]).put(2224, &[0.1, 0.2, 0.003, 0.003]);
            r.put(2240, &[0.002, 0.0, 0.2, if scene % 3 == 1 { 0.2 } else { 0.9 }]).put(2256, &[5.0, 5.0, if scene % 2 == 0 { -1.0 } else { 0.01 }, 0.3]);
            if scene % 4 == 2 {
                r.put(2248, &[0.0, 0.0]);
            }
            r.put(2320, &[0.0, 20.0, 6000.0, 0.0]).put(2384, &[0.1, 1.0, 0.5, 1.0]).put(2400, &[0.01, 0.03, 0.09]).whole(2412, &[(scene % 2) << 9]).whole(2416, &GRID);
            r.put(2448, &[30.0, 1.5, 0.7]).put(2464, &[0.01, 1.0, 0.01, 0.1]).whole(2480, &[16, 16, 16]).put(2492, &[0.0]).put(2560, &[0.3, 0.5, 500.0, 0.6]);
            r.put(2608, &[4.0, 5.0, 6.0, 7.0]).put(2624, &[0.004, 0.1, 0.01, 0.0]).put(2640, &[0.0, 0.0, 0.02]).put(2684, &[30.0]).put(2848, &[0.98, 6.0]).put(2864, &[40.0]);
            for channel in 0..4 {
                let at = 2976 + channel * 112;
                r.put(at + 32, &[4.0, 0.0, 0.3, 0.6]).put(at + 48, &[0.4, 0.3, 0.2, 0.3]).put(at + 64, &[0.2, 0.3, 0.4, 0.8]);
            }
        }
        "shadow" => {
            let size = 0.004;
            r.put(0, &[size, 0.0, 0.0]).put(16, &[0.0, size, 0.0]).put(32, &[0.0, 0.0, size]).whole(60, &[u32::from(scene % 4 != 1)]);
            for i in 0..4 {
                let scale = 0.35f32.powi(i as i32);
                r.put(144 + 16 * i, &[scale, scale, scale]).put(208 + 16 * i, &[0.0, 0.0, 0.3]);
            }
            r.put(376, &[0.01]).whole(452, &[scene % 2]);
            r.put(528, &[0.002, 0.0, 0.0, 0.5]).put(544, &[0.0, 0.002, 0.0, 0.5]).put(560, &[0.0, 0.0, 0.002, 0.5]);
        }
        "sky" => {
            r.put(32, &[6.0, 0.0, 0.0, 0.0]).put(80, &[6.1]).put(108, &[0.7]).put(176, &[0.0, 1.5, 0.4, 0.6]).put(192, &[0.4, 1.2]).put(224, &[0.002, 0.0001, 0.1]);
        }
        "origin" => {
            // (The place is the negative of what is there. In the clouds, over them, and by the ground.)
            let up = [60.0, 300.0, 2.0][scene as usize % 3];
            r.put(192, &[-10.0, -20.0, -up]);
            r.put(416, &[1.0, 0.0, 0.0, 0.0]).put(432, &[0.0, 0.0, 0.0, 1.0]).put(448, &[0.0, 1.0, 0.0, 0.0]).put(464, &[0.1, 0.1, 0.1, 1.0]);
        }
        "screen" => {
            r.put(0, &[w, h, w, h]);
        }
        "camera" => {
            r.put(8, &[0.1, 0.0]).put(16, &[0.7, 0.0, 0.0]).put(28, &[0.0, 0.1, 1.0]).put(40, &[0.0, 0.5, 0.1]).put(56, &[5.0]).put(68, &[w, h]);
        }
        "view" => {
            r.whole(900, &[64, 64]).put(1224, &[50.0]).whole(1324, &[if scene % 3 == 0 { 1.0f32.to_bits() } else { 0 }]);
            r.put(1756, &[if scene % 5 == 4 { -1000.0 } else { 120.0 }]).put(1760, &[0.01, 0.01]);
        }
        "volume" => {
            r.put(576, &[500.0]).put(592, &[0.5, 3.0, 0.0, 0.0]).whole(1012, &[32]).put(1024, &[0.15, 0.1]).put(1996, &[0.1, 0.2, 0.004]);
        }
        "sun" => {
            r.put(272, &[-0.48, -0.6, -0.64]);
        }
        _ => {}
    }
    r.0
}

/// The texels of a view: mostly between nought and one.
fn texels(name: &str, count: usize, dice: &mut Dice) -> Vec<[f32; 4]> {
    // (Clouds have places without any, and channels that are not used.)
    let used: [bool; 4] = std::array::from_fn(|_| !dice.one_in(3));
    (0..count)
        .map(|_| match name {
            "surfaceMap" => [dice.between(0.0, 3.99).floor(), dice.between(20.0, 1500.0), 0.0, 0.0],
            "cloudMap" if dice.one_in(3) => [0.0; 4],
            "cloudMap" => std::array::from_fn(|i| if used[i] { dice.between(-0.2, 1.0).max(0.0) } else { 0.0 }),
            "stepBounds" => [dice.between(1000.0, 5000.0); 4],
            "densityDepth" => [dice.between(10.0, 400.0); 4],
            "terrainMap" => [dice.between(-20.0, 60.0), dice.between(-20.0, 30.0), dice.between(0.0, 1.0), 0.0],
            "materialMap" => [dice.between(5.0, 300.0); 4],
            "airMap" | "extinctionMap" => std::array::from_fn(|_| dice.between(1.0, 40.0)),
            "shadowBounds" => {
                let near = dice.between(0.2, 0.6);
                [near, near + 0.2, 0.0, 0.0]
            }
            _ => std::array::from_fn(|_| dice.between(0.0, 1.0)),
        })
        .collect()
}

/// Width, height, depth or how many of them.
fn size_of(kind: &str, writes: bool) -> [u32; 3] {
    match kind {
        k if k.contains("Texture3D") => if writes { COLUMNS } else { [16, 16, 16] },
        k if k.contains("Array") => [64, 64, 2],
        k if k.contains("1D") => [64, 1, 1],
        _ => [64, 64, 1],
    }
}

fn texture(gpu: &Gpu, kind: &str, format: DXGI_FORMAT, writes: bool) -> ID3D12Resource {
    let [w, h, d] = size_of(kind, writes);
    let desc = D3D12_RESOURCE_DESC {
        Dimension: if kind.contains("3D") { D3D12_RESOURCE_DIMENSION_TEXTURE3D } else if kind.contains("1D") { D3D12_RESOURCE_DIMENSION_TEXTURE1D } else { D3D12_RESOURCE_DIMENSION_TEXTURE2D },
        Width: w.into(),
        Height: h,
        DepthOrArraySize: d as u16,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: if writes { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE },
        ..Default::default()
    };
    let at_home = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { gpu.device.CreateCommittedResource(&at_home, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }.unwrap();
    made.unwrap()
}

/// Copies between a texture and a buffer that has its rows one behind the other.
fn copy(gpu: &Gpu, t: &ID3D12Resource, b: &ID3D12Resource, kind: &str, format: DXGI_FORMAT, writes: bool, into: bool) {
    let [w, h, d] = size_of(kind, writes);
    let slices = if kind.contains("Array") { d } else { 1 };
    let deep = if kind.contains("3D") { d } else { 1 };
    gpu.run(|list| {
        for n in 0..slices {
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: u64::from(n * w * h * 16),
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: w, Height: h, Depth: deep, RowPitch: w * 16 },
            };
            let whole = |r: &ID3D12Resource, kind, what| D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer nobody releases.
                pResource: unsafe { std::mem::transmute_copy(r) },
                Type: kind,
                Anonymous: what,
            };
            let texture = whole(t, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: n });
            let rows = whole(b, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint });
            let (to, from) = if into { (&texture, &rows) } else { (&rows, &texture) };
            // SAFETY: the rows lie inside the buffer.
            unsafe { list.CopyTextureRegion(to, 0, 0, 0, from, None) };
        }
    });
}

/// A sky, on the card.
struct Sky {
    views: Vec<View>,
    /// By its place in the lists.
    there: BTreeMap<u32, ID3D12Resource>,
    lists: ID3D12Resource,
    shifts: ID3D12Resource,
    heap: ID3D12DescriptorHeap,
}

fn put(gpu: &Gpu, words: &[u32]) -> ID3D12Resource {
    let b = committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, (words.len() as u64 * 4).next_multiple_of(256), D3D12_RESOURCE_FLAG_NONE);
    gpu.write_buffer(&b, 0, &words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>());
    b
}

impl Sky {
    fn new(gpu: &Gpu, source: &str, scene: u32, class: u32) -> Sky {
        let views = views(source);
        let mut dice = Dice(0x9e37_79b9 ^ (scene + 1).wrapping_mul(0x0101_4527));
        // SAFETY: plain creations; the views name resources that live as long as the heap.
        unsafe {
            let desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: views.len() as u32, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
            let heap: ID3D12DescriptorHeap = gpu.device.CreateDescriptorHeap(&desc).unwrap();
            let step = gpu.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let (mut there, mut lists) = (BTreeMap::new(), vec![0u32; 2 * PASS as usize]);
            for (n, v) in views.iter().enumerate() {
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + n * step };
                lists[v.word as usize] = n as u32;
                let writes = v.kind.starts_with("RW");
                let srv = |format, count, flags| D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { NumElements: count, Flags: flags, ..Default::default() } },
                };
                let made = if v.kind == "ByteAddressBuffer" {
                    let words = buffer(&v.name, scene, &mut dice);
                    let b = put(gpu, &words);
                    gpu.device.CreateShaderResourceView(&b, Some(&srv(DXGI_FORMAT_R32_TYPELESS, words.len() as u32, D3D12_BUFFER_SRV_FLAG_RAW)), at);
                    b
                } else if v.kind.starts_with("Buffer") {
                    // The list of this class's tiles, all of them, behind the lists of the classes before it, in which there are none.
                    let all = GRID[0] * GRID[1];
                    let mut words = vec![0xffffu32; (class * all) as usize];
                    words.extend((0..all).map(|i| i % GRID[0] | (i / GRID[0]) << 8));
                    let b = put(gpu, &words);
                    gpu.device.CreateShaderResourceView(&b, Some(&srv(DXGI_FORMAT_R32_UINT, words.len() as u32, D3D12_BUFFER_SRV_FLAG_NONE)), at);
                    b
                } else {
                    let format = if v.kind.contains("uint") { DXGI_FORMAT_R32G32B32A32_UINT } else { RGBA };
                    // (What is compared with a depth has one channel.)
                    let format = if v.name == "shadowMap" { DXGI_FORMAT_R32_FLOAT } else { format };
                    let t = texture(gpu, &v.kind, format, writes);
                    if writes {
                        gpu.device.CreateUnorderedAccessView(&t, None, None, at);
                    } else {
                        let count = size_of(&v.kind, false).iter().product::<u32>() as usize;
                        let words: Vec<u32> = if v.kind.contains("uint") {
                            (0..count * 4).map(|_| dice.next()).collect()
                        } else {
                            texels(&v.name, count, &mut dice).iter().flatten().map(|f| f.to_bits()).collect()
                        };
                        // (Its rows are as far apart as the others', and only a quarter of each is taken.)
                        copy(gpu, &t, &put(gpu, &words), &v.kind, format, false, true);
                        gpu.device.CreateShaderResourceView(&t, None, at);
                    }
                    t
                };
                there.insert(v.word, made);
            }
            let (lists, shifts) = (put(gpu, &lists), put(gpu, &[0; 256]));
            Sky { views, there, lists, shifts, heap }
        }
    }

    /// Runs `code` over every tile, `times`; the milliseconds a run took, and all it wrote, by name.
    fn run(&self, gpu: &Gpu, code: &[u8], compares: u32, times: u32) -> (f32, BTreeMap<String, Vec<u32>>) {
        let parameter = |kind, register, space, words| D3D12_ROOT_PARAMETER {
            ParameterType: kind,
            Anonymous: if words != 0 {
                D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: register, RegisterSpace: space, Num32BitValues: words } }
            } else {
                D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: register, RegisterSpace: space } }
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let mut parameters = vec![parameter(D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, 0, 0, 8)];
        parameters.extend((128..133).map(|b| parameter(D3D12_ROOT_PARAMETER_TYPE_CBV, b, 1, 0)));
        parameters.extend([252, 253].map(|t| parameter(D3D12_ROOT_PARAMETER_TYPE_SRV, t, 1, 0)));
        let samplers: Vec<D3D12_STATIC_SAMPLER_DESC> = (0..=compares)
            .map(|n| {
                let address = if n < 2 || n + 1 >= compares { D3D12_TEXTURE_ADDRESS_MODE_CLAMP } else { D3D12_TEXTURE_ADDRESS_MODE_WRAP };
                D3D12_STATIC_SAMPLER_DESC {
                    Filter: if n == compares { D3D12_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT } else { D3D12_FILTER_MIN_MAG_MIP_LINEAR },
                    AddressU: address,
                    AddressV: address,
                    AddressW: address,
                    ComparisonFunc: if n == compares { D3D12_COMPARISON_FUNC_LESS_EQUAL } else { D3D12_COMPARISON_FUNC_NEVER },
                    MaxLOD: D3D12_FLOAT32_MAX,
                    ShaderRegister: n,
                    ..Default::default()
                }
            })
            .collect();
        // SAFETY: plain creations and a list that runs to its end before what it uses goes; the descriptions outlive the calls.
        let took = unsafe {
            let desc = D3D12_ROOT_SIGNATURE_DESC {
                NumParameters: parameters.len() as u32,
                pParameters: parameters.as_ptr(),
                NumStaticSamplers: samplers.len() as u32,
                pStaticSamplers: samplers.as_ptr(),
                Flags: D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED,
            };
            let mut blob = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).unwrap();
            let blob = blob.unwrap();
            let signature: ID3D12RootSignature =
                gpu.device.CreateRootSignature(0, std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())).unwrap();
            let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: ManuallyDrop::new(Some(signature.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let pipeline: ID3D12PipelineState = gpu.device.CreateComputePipelineState(&desc).unwrap();
            ManuallyDrop::drop(&mut desc.pRootSignature);
            // What it writes begins as nought each time.
            for v in self.views.iter().filter(|v| v.kind.starts_with("RW")) {
                let bytes = size_of(&v.kind, true).iter().product::<u32>() as usize * 4;
                copy(gpu, &self.there[&v.word], &put(gpu, &vec![0; bytes]), &v.kind, RGBA, true, true);
            }
            let once = |times: u32| {
                gpu.run(|l| {
                    l.SetDescriptorHeaps(&[Some(self.heap.clone())]);
                    l.SetComputeRootSignature(&signature);
                    l.SetPipelineState(&pipeline);
                    l.SetComputeRoot32BitConstants(0, 8, [0u32, 0, 0, 0, 0, PASS * 32, 0, 0].as_ptr().cast(), 0);
                    // (`.cbvs`, as the title's tables have them.)
                    for (n, word) in [101, PASS + 19, 99, PASS + 20, 100].into_iter().enumerate() {
                        l.SetComputeRootConstantBufferView(1 + n as u32, self.there[&word].GetGPUVirtualAddress());
                    }
                    l.SetComputeRootShaderResourceView(6, self.lists.GetGPUVirtualAddress());
                    l.SetComputeRootShaderResourceView(7, self.shifts.GetGPUVirtualAddress());
                    for _ in 0..times {
                        l.Dispatch(GRID[0] * GRID[1], 1, 1);
                        l.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() }]);
                    }
                });
            };
            // (WARP makes its own code of a program the first time.)
            once(1);
            let began = std::time::Instant::now();
            once(times);
            began.elapsed().as_secs_f32() * 1000.0 / times as f32
        };
        let written = self.views.iter().filter(|v| v.kind.starts_with("RW")).map(|v| {
            let bytes = u64::from(size_of(&v.kind, true).iter().product::<u32>()) * 16;
            let b = committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, bytes, D3D12_RESOURCE_FLAG_NONE);
            copy(gpu, &self.there[&v.word], &b, &v.kind, RGBA, true, false);
            (v.name.clone(), gpu.read_buffer(&b, 0, bytes).as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect::<Vec<u32>>())
        });
        (took, written.collect())
    }
}

/// A program of `shaders/replace` with its includes in it.
fn whole(source: &str) -> String {
    let mut out = source.to_owned();
    for (name, text) in [
        ("8bbcbda6008eaa37.compute.hlsl", include_str!("../../../../../darner/shaders/replace/8bbcbda6008eaa37.compute.hlsl")),
        ("air_march.hlsli", include_str!("../../../../../darner/shaders/replace/air_march.hlsli")),
        ("fast_math.hlsli", include_str!("../../../../../darner/shaders/replace/fast_math.hlsli")),
        ("view_heap_layout.hlsli", include_str!("../../../../../darner/shaders/replace/view_heap_layout.hlsli")),
    ] {
        out = out.replace(&format!("#include \"{name}\""), text);
    }
    out
}

/// Bits apart, but for which kind of no number it is.
fn differ(a: u32, b: u32) -> bool {
    a != b && !(f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan())
}

#[track_caller]
fn the_same(before: &str, now: &str, compares: u32, class: u32, scenes: std::ops::Range<u32>) {
    let (Some(old), Some(new)) = (compiled("cs_6_6", &whole(before)), compiled("cs_6_6", &whole(now))) else { return };
    let gpu = warp();
    let (mut thick, mut no_numbers, mut took) = (0usize, 0usize, [0.0f32; 2]);
    for scene in scenes {
        let sky = Sky::new(&gpu, before, scene, class);
        let (then, was) = sky.run(&gpu, &old, compares, 3);
        let (now, is) = sky.run(&gpu, &new, compares, 3);
        took = [took[0] + then, took[1] + now];
        for (name, was) in &was {
            let bad: Vec<usize> = was.iter().zip(&is[name]).enumerate().filter(|(_, (a, b))| differ(**a, **b)).map(|(i, _)| i).collect();
            let first = bad.first().map(|&i| (i, f32::from_bits(was[i]), f32::from_bits(is[name][i])));
            assert!(bad.is_empty(), "scene {scene}: {} of {} words of {name} differ, the first (word, before, now): {first:?}", bad.len(), was.len());
            no_numbers += was.iter().filter(|w| !f32::from_bits(**w).is_finite()).count();
        }
        let through = &was["fullThroughput"];
        let colour = &was["fullColor"];
        thick += (0..through.len() / 4).filter(|i| f32::from_bits(through[i * 4]) < 0.95 && f32::from_bits(colour[i * 4]) > 0.0).count();
    }
    eprintln!("{thick} pixels with something in the air, {no_numbers} words that are no finite number; on WARP {:.1} ms before and {:.1} now", took[0], took[1]);
    // (Or the comparison says nothing.)
    assert!(thick > 1000 && no_numbers * 100 < thick, "{thick} pixels with something in the air, {no_numbers} words that are no finite number");
}

const CLOUDS_BEFORE: &str = include_str!("before/8bbcbda6008eaa37.hlsl");
const AIR_BEFORE: &str = include_str!("before/c7feccae4e01e454.hlsl");

#[test]
fn what_a_program_opens_is_found_in_its_source() {
    let (clouds, air) = (views(CLOUDS_BEFORE), views(AIR_BEFORE));
    let of = |all: &[View], name: &str| all.iter().find(|v| v.name == name).map(|v| (v.kind.clone(), v.word));
    assert_eq!(of(&clouds, "frame"), Some(("ByteAddressBuffer".to_owned(), 101)));
    assert_eq!(of(&clouds, "cloudMap"), Some(("Texture3D<float4>".to_owned(), 26)));
    assert_eq!(of(&air, "shadow"), Some(("ByteAddressBuffer".to_owned(), PASS + 19)));
    assert_eq!((clouds.len(), air.len()), (52, 50), "{clouds:?}");
}

#[test]
fn a_march_through_clouds_writes_what_it_wrote() {
    the_same(CLOUDS_BEFORE, include_str!("../../../../../darner/shaders/replace/8bbcbda6008eaa37.compute.hlsl"), 7, 2, 0..12);
}

#[test]
fn the_same_march_goes_through_the_other_list() {
    let before = CLOUDS_BEFORE.replace("+ 2 * grid.x * grid.y", "+ 18 * grid.x * grid.y");
    assert_ne!(before, CLOUDS_BEFORE);
    the_same(&before, include_str!("../../../../../darner/shaders/replace/776d835da5ffa646.compute.hlsl"), 7, 18, 0..2);
}

#[test]
fn a_march_through_air_alone_writes_what_it_wrote() {
    the_same(AIR_BEFORE, include_str!("../../../../../darner/shaders/replace/c7feccae4e01e454.compute.hlsl"), 6, 0, 0..12);
}
