//! A heap filled with zeros (Shiraz 3.9): an old heap of the title's shared picture memory is handed to
//! the layout after it (`crate::poolheap` `Spare`) as empty as Windows gives a new one.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

/// Fills the first `bytes` of `heap`, which may hold any kind of resource and which nothing on the card uses, with
/// zeros, and waits until that is done `false`: it was not.
pub(crate) fn fill(device: &ID3D12Device, queue: &ID3D12CommandQueue, heap: &ID3D12Heap, bytes: u64) -> bool {
    const PART: u64 = 16 << 20;
    let of = |bytes: u64| D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    // SAFETY: plain creations on the live device, a list of our own on a queue that any thread may send to; what it
    // names lives until it has run, or for good where that is not known.
    let sent = unsafe {
        (|| -> windows::core::Result<_> {
            let properties = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let (mut zeros, mut whole): (Option<ID3D12Resource>, Option<ID3D12Resource>) = (None, None);
            // (Windows hands new memory out as zeros.)
            let common = D3D12_RESOURCE_STATE_COMMON;
            device.CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, &of(PART), common, None, &mut zeros)?;
            device.CreatePlacedResource(heap, 0, &of(bytes), common, None, &mut whole)?;
            let none = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
            let (zeros, whole) = (zeros.ok_or_else(none)?, whole.ok_or_else(none)?);
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            let mut takes = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING, ..Default::default() };
            takes.Anonymous.Aliasing = std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                pResourceBefore: std::mem::ManuallyDrop::new(None),
                pResourceAfter: std::mem::transmute_copy(&whole),
            });
            list.ResourceBarrier(&[takes]);
            for at in (0..bytes).step_by(PART as usize) {
                list.CopyBufferRegion(&whole, at, &zeros, 0, PART.min(bytes - at));
            }
            list.Close()?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            queue.ExecuteCommandLists(&[Some(list.cast()?)]);
            let signalled = queue.Signal(&fence, 1);
            Ok(((zeros, whole, allocator, list, heap.clone()), fence, signalled.is_ok()))
        })()
    };
    let (held, fence, signalled) = match sent {
        Ok(sent) => sent,
        Err(e) => {
            tracing::warn!(error = %e, bytes, "a heap could not be filled with zeros");
            return false;
        }
    };
    let since = std::time::Instant::now();
    while signalled && since.elapsed() < std::time::Duration::from_secs(2) {
        // SAFETY: a plain query (`u64::MAX` once the device is lost).
        match unsafe { fence.GetCompletedValue() } {
            0 => std::thread::sleep(std::time::Duration::from_micros(500)),
            value => return value == 1,
        }
    }
    std::mem::forget(held);
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};

    /// Windows' software card; `None` where the PC has none.
    pub(crate) fn warp() -> Option<(ID3D12Device, ID3D12CommandQueue)> {
        // SAFETY: plain creations.
        unsafe {
            let adapter: IDXGIAdapter = CreateDXGIFactory1::<IDXGIFactory4>().ok()?.EnumWarpAdapter().ok()?;
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
            let device = device?;
            let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() };
            let queue = device.CreateCommandQueue(&desc).ok()?;
            Some((device, queue))
        }
    }

    pub(crate) fn run(device: &ID3D12Device, queue: &ID3D12CommandQueue, record: impl FnOnce(&ID3D12GraphicsCommandList)) {
        // SAFETY: plain creations and a list that has run before anything of it goes.
        unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            record(&list);
            list.Close().unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
            queue.Signal(&fence, 1).unwrap();
            while fence.GetCompletedValue() < 1 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }

    fn mapped(device: &ID3D12Device, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES, bytes: u64) -> ID3D12Resource {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        let properties = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        // SAFETY: a plain creation.
        unsafe { device.CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.unwrap();
        made.unwrap()
    }

    /// What lay in the heap, to its last byte, is gone, while a resource made in it before still lives.
    #[test]
    fn an_old_heap_is_as_empty_as_a_new_one() {
        let Some((device, queue)) = warp() else { return };
        // (Not a whole number of the parts it is filled in.)
        const BYTES: u64 = (17 << 20) + (64 << 10);
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: BYTES,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_NONE,
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: a plain creation.
        if unsafe { device.CreateHeap(&heap_desc, &mut heap) }.is_err() {
            return;
        }
        let heap = heap.unwrap();
        let ones = mapped(&device, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, BYTES);
        let back = mapped(&device, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, BYTES);
        let ends = |resource: &ID3D12Resource| {
            let mut at = std::ptr::null_mut();
            // SAFETY: a mapped buffer of `BYTES`.
            unsafe {
                resource.Map(0, None, Some(&mut at)).unwrap();
                let all = std::slice::from_raw_parts(at.cast::<u8>(), BYTES as usize);
                let said = (all.iter().all(|&b| b == 0), all.iter().all(|&b| b == 0xA5));
                resource.Unmap(0, None);
                said
            }
        };
        // SAFETY: mapped memory of `BYTES`; resources that live until the lists have run.
        unsafe {
            let mut at = std::ptr::null_mut();
            ones.Map(0, None, Some(&mut at)).unwrap();
            std::ptr::write_bytes(at.cast::<u8>(), 0xA5, BYTES as usize);
            ones.Unmap(0, None);
            let mut old: Option<ID3D12Resource> = None;
            device.CreatePlacedResource(&heap, 0, &ones.GetDesc(), D3D12_RESOURCE_STATE_COMMON, None, &mut old).unwrap();
            let old = old.unwrap();
            run(&device, &queue, |list| list.CopyResource(&old, &ones));
            run(&device, &queue, |list| list.CopyResource(&back, &old));
            assert_eq!(ends(&back), (false, true), "it was full");
            assert!(fill(&device, &queue, &heap, BYTES));
            let mut next: Option<ID3D12Resource> = None;
            device.CreatePlacedResource(&heap, 0, &ones.GetDesc(), D3D12_RESOURCE_STATE_COMMON, None, &mut next).unwrap();
            run(&device, &queue, |list| list.CopyResource(&back, next.as_ref().unwrap()));
            assert_eq!(ends(&back), (true, false), "and is empty");
        }
    }

    /// Memory for XeSS that a context gave back is the next one's, if it is enough (`crate::intelmem`).
    #[test]
    fn given_back_memory_is_the_next_contexts() {
        use crate::intelmem::{Room, give_back};
        let Some((device, _)) = warp() else { return };
        let one = Room::of(&device, "a test", [100_000, 1 << 20]).expect("memory");
        let was = one.raw();
        assert!(was.iter().all(|heap| !heap.is_null()));
        give_back(&device, one);
        let next = Room::of(&device, "a test", [65_536, 900_000]).expect("memory");
        assert_eq!(next.raw(), was);
        give_back(&device, next);
        assert_ne!(Room::of(&device, "a test", [0, 2 << 20]).expect("memory").raw()[1], was[1], "too small for that");
        assert!(Room::of(&device, "a test", [0, 0]).is_none());
    }
}
