//! Shiraz: the loop report. The pack's translated loops stop at a limit (128 passes in a pixel program, 256 in a vertex or mesh one, 4,096 in a
//! compute one), because some of the game's programs loop over data that isn't there yet and, without a limit, the card was reset. Benchmark
//! mode's G4 fails on the limit itself. To learn which loops really reach it, every program but the pixel ones (`darner_pack::set_card`)
//! stores, in the lanes the limit stops, which program and which loop into one buffer of ours at slot [`LOOP_REPORT`] of the views. The buffer
//! lies in the processor's memory, so it is read with no list of the card's; a thread reads it every [`EVERY`] and the log names each loop
//! once. Nothing in the picture changes: the limit is as it was, and a lane stores only when the limit stops it.
//!
//! Entries are those of Darner's converter (`darner-shader` `loop_report_entry`): the program's hash in two halves, the loop's place in the
//! console's code, and the three exclusive-ored with a mark, by which a whole entry is told from one two programs wrote at once.
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::d3d::err;

/// The views' slot of the report: past the ring of the draws' views, before the last slot, which stays empty (`darner_pack::REPORT_VIEW`).
pub(crate) const LOOP_REPORT: u32 = super::views::SLOTS - 2;
// (Past the ring of the draws' views, and not the last slot, which stays empty.)
const _: () = assert!(LOOP_REPORT >= super::views::ring_end() && LOOP_REPORT < super::views::SLOTS - 1);
/// Entries of the buffer (`darner-shader` `LOOP_REPORT_ENTRIES`), four words each.
const ENTRIES: usize = 1 << 16;
const MARK: u32 = 0x4c4f_4f50;
/// How often the buffer is read.
const EVERY: Duration = Duration::from_secs(15);
/// Loops named in the log at one reading, at most; the count has them all.
const NAMED: usize = 16;

/// The buffer, mapped for good.
struct Report {
    _resource: ID3D12Resource,
    cpu: usize,
}

// SAFETY: the resource is free-threaded, the rest a number.
unsafe impl Send for Report {}
// SAFETY: as above.
unsafe impl Sync for Report {}

static REPORT: OnceLock<Report> = OnceLock::new();
/// Loops the limit stopped at least once so far, each once.
static STOPPED: AtomicU64 = AtomicU64::new(0);

/// Loops the limit stopped at least once so far, each counted once (Benchmark mode's G4).
pub(crate) fn stopped() -> u64 {
    STOPPED.load(Relaxed)
}

/// Makes the buffer and its writable view at [`LOOP_REPORT`] in the views' heaps (`at` gives a slot's place in each), and starts its reader.
/// Where it can't, the slot keeps its view of nothing, and the stores do nothing.
pub(crate) fn begin(device: &ID3D12Device, at: [D3D12_CPU_DESCRIPTOR_HANDLE; 2]) {
    match make(device, at) {
        Ok(()) => tracing::info!("loop report: kept in slot {LOOP_REPORT}, read every {} s", EVERY.as_secs()),
        Err(why) => tracing::warn!("loop report: none: {why}"),
    }
}

fn make(device: &ID3D12Device, at: [D3D12_CPU_DESCRIPTOR_HANDLE; 2]) -> Result<(), String> {
    let bytes = (ENTRIES * 16) as u64;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    // The processor's own memory, which the card writes and the processor reads as ordinary memory.
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    };
    let mut r: Option<ID3D12Resource> = None;
    // SAFETY: plain creations; the mapping lives as long as the buffer, which is kept for good.
    unsafe {
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r)
            .map_err(err("the loop report's buffer"))?;
        let resource = r.ok_or("no buffer")?;
        let mut cpu = std::ptr::null_mut();
        resource.Map(0, None, Some(&mut cpu)).map_err(err("its mapping"))?;
        std::ptr::write_bytes(cpu.cast::<u8>(), 0, bytes as usize);
        let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    FirstElement: 0,
                    NumElements: (bytes / 4) as u32,
                    StructureByteStride: 0,
                    CounterOffsetInBytes: 0,
                    Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                },
            },
        };
        for place in at {
            device.CreateUnorderedAccessView(&resource, None, Some(&view), place);
        }
        let report = REPORT.get_or_init(|| Report { _resource: resource, cpu: cpu as usize });
        let cpu = report.cpu;
        std::thread::Builder::new()
            .name("pc-loop-report".into())
            .spawn(move || read_on(cpu))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn read_on(cpu: usize) {
    let seen = Mutex::new(BTreeSet::new());
    loop {
        std::thread::sleep(EVERY);
        // SAFETY: the mapping, kept for good; the card may write it meanwhile, and a torn entry fails its mark.
        let words = unsafe { std::slice::from_raw_parts(cpu as *const u32, ENTRIES * 4) };
        let found = read(words);
        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        let new: Vec<_> = found.into_iter().filter(|loop_| seen.insert(*loop_)).collect();
        if new.is_empty() {
            continue;
        }
        STOPPED.store(seen.len() as u64, Relaxed);
        let named: Vec<String> = new.iter().take(NAMED).map(|(hash, offset)| format!("{hash:016x} at {offset:#x}")).collect();
        let more = new.len().saturating_sub(NAMED);
        tracing::info!(
            "loop report: {} loop(s) the limit stopped, {} new: {}{}",
            seen.len(),
            new.len(),
            named.join(", "),
            if more > 0 { format!(" and {more} more") } else { String::new() }
        );
    }
}

/// The whole entries of the buffer's words: each loop as (program, its place in the console's code).
fn read(words: &[u32]) -> BTreeSet<(u64, u32)> {
    words
        .chunks_exact(4)
        // (An entry nobody wrote is all nought, which fails its mark.)
        .filter(|d| d[3] == d[0] ^ d[1] ^ d[2] ^ MARK)
        .map(|d| (u64::from(d[0]) << 32 | u64::from(d[1]), d[2]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_entries_are_read_and_torn_or_empty_ones_are_not() {
        let mut words = vec![0u32; 16];
        let (hash, offset) = (0x1234_5678_9abc_def0_u64, 0x40);
        let (hi, lo) = ((hash >> 32) as u32, hash as u32);
        words[4..8].copy_from_slice(&[hi, lo, offset, hi ^ lo ^ offset ^ MARK]);
        // Half of one program's entry and half of another's.
        words[8..12].copy_from_slice(&[hi, 7, offset, hi ^ lo ^ offset ^ MARK]);
        assert_eq!(read(&words).into_iter().collect::<Vec<_>>(), vec![(hash, offset)]);
    }
}
