//! What rays meet when the title's lists are translated in another order than they are sent in ([`super::first_level`]),
//! on Windows' software card: real structures, a real ray. In a process of its own, since the host is the process's.
//!
//! The cases are those of Bedrock's test (sanzaru-js, 0.9.1, `rt/order_tests.rs`, GPL-3.0-or-later).

use std::cell::RefCell;
use std::path::PathBuf;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32G32B32_FLOAT, DXGI_FORMAT_UNKNOWN};

use super::first_level::OUT_OF_THE_WAY;
use super::{Job, Placement, Ready, block, buffer, placed, prebuild, record_jobs, size_job, structure};
use crate::host::{Host, HostList, transition};
use crate::hostmem::Pool;

/// How the ray ended, and the instance it met.
type Found = [u32; 2];
const NOTHING: Found = [0, 0];
const FIRST_INSTANCE: Found = [1, 1];

/// The Windows SDK's shader compiler, the newest there is.
fn dxc() -> Option<PathBuf> {
    let kits = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from)?.join("Windows Kits\\10\\bin");
    let mut found: Vec<PathBuf> =
        (std::fs::read_dir(kits).ok()?.flatten()).map(|d| d.path().join("x64\\dxc.exe")).filter(|p| p.is_file()).collect();
    found.sort();
    found.pop()
}

/// The ray's program, or `None`, said, on a machine without the compiler.
fn ray() -> Option<Vec<u32>> {
    let Some(dxc) = dxc() else {
        eprintln!("no dxc.exe of the Windows SDK here: what rays meet is not checked");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("shiraz-ray-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (source, code) = (dir.join("ray.hlsl"), dir.join("ray.dxil"));
    std::fs::write(&source, include_str!("ray_order.hlsl")).unwrap();
    let ran = std::process::Command::new(dxc)
        .args(["-T", "cs_6_5", "-E", "main", "-O3", "-Fo"])
        .arg(&code)
        .arg(&source)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let bytes = std::fs::read(&code).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Some(bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect())
}

fn uploaded(host: &Host, words: &[u32], kept: &mut Vec<ID3D12Resource>) -> u64 {
    let bytes = size_of_val(words);
    let (buffer, at) = host.upload_buffer(Pool::Bind, bytes as u64).unwrap();
    // SAFETY: the mapping of a live buffer of that many bytes.
    let gpu = unsafe {
        std::ptr::copy_nonoverlapping(words.as_ptr().cast::<u8>(), at, bytes);
        buffer.GetGPUVirtualAddress()
    };
    kept.push(buffer);
    gpu
}

/// A triangle that the ray meets where `aside` is 0.
fn corners(aside: f32) -> [u32; 9] {
    [aside, 0.0, 0.0, aside + 1.0, 0.0, 0.0, aside, 1.0, 0.0].map(f32::to_bits)
}

fn triangle(at: u64) -> D3D12_RAYTRACING_GEOMETRY_DESC {
    D3D12_RAYTRACING_GEOMETRY_DESC {
        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
        Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                IndexFormat: DXGI_FORMAT_UNKNOWN,
                VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                VertexCount: 3,
                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: at, StrideInBytes: 12 },
                ..Default::default()
            },
        },
    }
}

/// The words of an instance of the bottom level at `level`, its ID 1.
fn instance(level: u64) -> Vec<u32> {
    let rows = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(f32::to_bits);
    rows.into_iter().chain([0xFF00_0001, 0, level as u32, (level >> 32) as u32]).collect()
}

/// What this card's empty top levels are made of ([`OUT_OF_THE_WAY`]): one triangle far from the ray. Built before
/// anything of the layer's. `None`, said, on a card that builds none.
fn out_of_the_way(host: &Host, kept: &mut Vec<ID3D12Resource>) -> Option<()> {
    let Ok(device) = windows::core::Interface::cast::<ID3D12Device5>(&host.device) else {
        eprintln!("Windows' software card builds no structures: what rays meet is not checked");
        return None;
    };
    let geometry = [triangle(uploaded(host, &corners(500.0), kept))];
    let inputs = super::host_inputs(false, 0, 1, &geometry, 0);
    let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
    // SAFETY: inputs whose description lives through the call.
    unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
    let built = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
    let level = buffer(info.ResultDataMaxSizeInBytes, built, "a test's structure").unwrap();
    let scratch = buffer(info.ScratchDataSizeInBytes, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, "a test's scratch").unwrap();
    let list = host.new_list().unwrap();
    list.note_gpu_work();
    // SAFETY: an open list, and buffers that live as long as the card.
    let at = unsafe {
        let at = level.GetGPUVirtualAddress();
        let build = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            DestAccelerationStructureData: at,
            Inputs: inputs,
            SourceAccelerationStructureData: 0,
            ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
        };
        let list: ID3D12GraphicsCommandList4 = windows::core::Interface::cast(&list.list).unwrap();
        list.BuildRaytracingAccelerationStructure(&build, None);
        at
    };
    list.close();
    host.execute(&[&list]);
    kept.extend([level, scratch]);
    let one = uploaded(host, &instance(at), kept);
    OUT_OF_THE_WAY.store(one, std::sync::atomic::Ordering::Relaxed);
    Some(())
}

struct Card {
    host: &'static Host,
    ready: &'static Ready,
    root: ID3D12RootSignature,
    program: ID3D12PipelineState,
    kept: RefCell<Vec<ID3D12Resource>>,
}

/// A list that sends the ray, and where what it met is read.
struct Traced {
    list: HostList,
    back: ID3D12Resource,
}

impl Traced {
    /// Once the list has run.
    fn found(&self) -> Found {
        let mut data = std::ptr::null_mut();
        // SAFETY: a read-back buffer of more bytes than are read, which nothing writes now.
        unsafe {
            self.back.Map(0, None, Some(&mut data)).unwrap();
            let found = data.cast::<Found>().read_unaligned();
            self.back.Unmap(0, None);
            found
        }
    }
}

impl Card {
    fn new() -> Option<Card> {
        let code = ray()?;
        let host = crate::host::software_host_for_test()?;
        crate::bvh::hooked_for_test();
        let mut kept = Vec::new();
        out_of_the_way(host, &mut kept)?;
        let Some(ready) = super::ready() else {
            eprintln!("Windows' software card has no ray queries: what rays meet is not checked");
            return None;
        };
        let params = [
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        ];
        let root = crate::host::root_signature_from_params(&host.device, &params).unwrap();
        // SAFETY: the code and the root signature live through the call, which keeps what it needs.
        let program = unsafe {
            host.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() * 4 },
                ..Default::default()
            })
        }
        .unwrap();
        eprintln!("the software card and the ray's program are made");
        Some(Card { host, ready, root, program, kept: RefCell::new(kept) })
    }

    /// The address of `words` in memory the card reads.
    fn upload(&self, words: &[u32]) -> u64 {
        uploaded(self.host, words, &mut self.kept.borrow_mut())
    }

    /// The block of a top level, as the title makes it: of the size it is told for so many instances.
    fn title(&self) -> u64 {
        // (a top level, no flags, its instances, given as an array, at an address)
        let inputs = [0u32, 0, 64, 0, 0x1000, 0];
        let [size, ..] = prebuild(inputs.as_ptr() as u64, 0).unwrap();
        block(size, |_| panic!("no buffer for a block"))
    }

    fn job(&self, dest: u64, top: bool) -> Job {
        Job {
            dest,
            top,
            flags: 0,
            count: 1,
            geometries: Vec::new(),
            decodes: Vec::new(),
            positions: Vec::new(),
            transforms: Vec::new(),
            instances: None,
            array: None,
            info: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default(),
            geom_sig: 0,
            placement: Placement::Slab,
            scratch: None,
            posts: Vec::new(),
            #[cfg(feature = "diagnostics")]
            described: Vec::new(),
            #[cfg(feature = "diagnostics")]
            sources: Vec::new(),
        }
    }

    /// A bottom level the title names `name`: a triangle in the way of the ray.
    fn bottom(&self, name: u64) -> Job {
        let mut job = self.job(name, false);
        job.geometries.push(triangle(self.upload(&corners(0.0))));
        size_job(self.ready, &mut job);
        job
    }

    /// A top level at `title` with one instance, of the bottom level `name`, its ID 1.
    fn top(&self, title: u64, name: u64) -> Job {
        let mut job = self.job(title, true);
        job.instances = Some((self.upload(&instance(name)), 0));
        size_job(self.ready, &mut job);
        job.placement = placed(title, job.info.ResultDataMaxSizeInBytes, true, "a test's build").expect("a place");
        job
    }

    /// The list of a call that builds `job`, translated now.
    fn builds(&self, job: Job) -> HostList {
        let list = self.host.new_list().unwrap();
        list.note_gpu_work();
        let of_the_scene = !job.top;
        record_jobs(self.ready, &list, vec![job], of_the_scene);
        list.close();
        list
    }

    /// A list that sends the ray into the top level at `title`, translated now.
    fn traces(&self, title: u64) -> Traced {
        const BYTES: u64 = 256;
        let list = self.host.new_list().unwrap();
        let out = buffer(BYTES, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, "a test's result").unwrap();
        let back = self.host.read_back_buffer(Pool::ReadBack, BYTES).unwrap();
        list.note_gpu_work();
        let (scene, _) = structure(&list, Some(title), "a test's", 0).expect("a top level");
        assert_eq!(scene, title, "the address the title names, whatever is known of it");
        // SAFETY: an open list; the results live as long as the card and the answer.
        unsafe {
            list.list.SetComputeRootSignature(&self.root);
            list.list.SetPipelineState(&self.program);
            list.list.SetComputeRootShaderResourceView(0, scene);
            list.list.SetComputeRootUnorderedAccessView(1, out.GetGPUVirtualAddress());
            list.list.Dispatch(1, 1, 1);
            let (written, read) = (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
            list.list.ResourceBarrier(&[transition(&out, written, read)]);
            list.list.CopyBufferRegion(&back, 0, &out, 0, BYTES);
        }
        list.close();
        self.kept.borrow_mut().push(out);
        Traced { list, back }
    }

    /// Sends `lists` in that order, and waits.
    fn runs(&self, lists: &[&HostList]) {
        self.host.execute(lists);
        assert_eq!(self.host.log_messages(), None);
        // SAFETY: a plain query.
        unsafe { self.host.device.GetDeviceRemovedReason() }.expect("the device");
    }
}

/// A fault inside Windows' own card ends the process with its number alone: this says where it was.
fn say_where_it_stops() {
    #[repr(C)]
    struct Told {
        record: *const u32,
        context: *const std::ffi::c_void,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AddVectoredExceptionHandler(first: u32, handler: unsafe extern "system" fn(*const Told) -> i32) -> *mut std::ffi::c_void;
    }
    unsafe extern "system" fn told(told: *const Told) -> i32 {
        // SAFETY: what Windows gives a handler; the code is the record's first word.
        let code = unsafe { *(*told).record };
        // (a division by nothing; reads of memory that isn't there are the layer's own business)
        if code == 0xC000_0094 {
            eprintln!("stopped by {code:#x} at:\n{}", std::backtrace::Backtrace::force_capture());
        }
        0
    }
    // SAFETY: a handler that lives as long as the process.
    unsafe { AddVectoredExceptionHandler(1, told) };
}

#[test]
fn rays_meet_what_the_card_built_ahead_of_them() {
    const CHILD: &str = "SHIRAZ_TEST_RAY_ORDER";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "rt::ray_order_tests::rays_meet_what_the_card_built_ahead_of_them", "--nocapture"])
            .env(CHILD, "1")
            .env_remove("SHIRAZ_RAYS_IN_ORDER")
            .env_remove("LARP_RT")
            .env_remove("LARP_DROP_UNBUILT_RT")
            .status()
            .unwrap();
        assert!(status.success(), "{status}");
        return;
    }
    say_where_it_stops();
    let Some(card) = Card::new() else { return };
    // Where the title's own bottom level lies, in streamed memory.
    let scene = 0x7A5E_F000_0000u64;
    card.runs(&[&card.builds(card.bottom(scene))]);
    eprintln!("the scene's bottom level is built");

    // Translated ahead of the list that builds what it traces, sent behind it.
    let title = card.title();
    let traced = card.traces(title);
    let built = card.builds(card.top(title, scene));
    card.runs(&[&built, &traced.list]);
    assert_eq!(traced.found(), FIRST_INSTANCE, "the build is ahead in the card's order");
    eprintln!("a ray met what was built ahead of it, though its list was made first");

    // The title itself sends rays ahead of its first build: they meet nothing, and those behind it what it built.
    let title = card.title();
    let [ahead, behind] = [(); 2].map(|()| card.traces(title));
    let built = card.builds(card.top(title, scene));
    card.runs(&[&ahead.list, &built, &behind.list]);
    assert_eq!([ahead.found(), behind.found()], [NOTHING, FIRST_INSTANCE]);

    // In a submission of its own, before the build is even translated.
    let title = card.title();
    let ahead = card.traces(title);
    card.runs(&[&ahead.list]);
    let behind = card.traces(title);
    let built = card.builds(card.top(title, scene));
    card.runs(&[&built, &behind.list]);
    assert_eq!([ahead.found(), behind.found()], [NOTHING, FIRST_INSTANCE]);

    assert_eq!(super::first_level::built(), 3, "one for each block");
    eprintln!("what rays meet: checked with real rays on Windows' software card");
}
