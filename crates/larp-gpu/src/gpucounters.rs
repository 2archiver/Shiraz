//! Shiraz 2.9: the card's memory as Windows' own counters see it, every
//! 30 s: the card's dedicated memory in use by every app, Shiraz's own part
//! and so the other apps' part, and Shiraz's memory in the PC's memory
//! (shared). DXGI's budget (the card memory summary's `budget_mb`) gives
//! Shiraz's own figures only, and in the 2.8 log4 it stayed at 3344 MB while
//! frames went from 16 to 3 fps after another app was opened, so the log
//! could not say whether other apps took card memory. These are the
//! "GPU Adapter Memory" and "GPU Process Memory" counters Task Manager reads.
//!
//! A thread of its own samples every 10 s (a sample walks every process's
//! counters, which may take tens of ms, so never on a frame's thread), says
//! the figures every 30 s, and at once when the other apps' part grows by
//! [`JUMP_MB`] or more between two samples. `SHIRAZ_GPU_COUNTERS=0` turns
//! it off.
//!
//! Shiraz 3.2: with them, how busy the card's engines were for Shiraz over the last sample
//! ("GPU Engine" `Utilization Percentage`, Task Manager's GPU graphs), summed by engine kind
//! (3D, Copy, ...). In the first 3.1 log fps fell by about a third after 45 minutes with the
//! same card memory made and moved off the card and like draws, and the frame waited longer
//! on the card; whether the 3D engine then works longer per frame or stands waiting while
//! Windows moves memory (the Copy engine busier) is what these show.

use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};

const SAMPLE: Duration = Duration::from_secs(10);
/// Samples between two lines.
const EVERY: u32 = 3;
/// A growth of the other apps' part that is said at once.
const JUMP_MB: i64 = 300;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Starts the thread once (the first card memory summary calls it).
pub(crate) fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let off = std::env::var("SHIRAZ_GPU_COUNTERS").is_ok_and(|v| v.trim() == "0");
        if off {
            tracing::info!("card memory by Windows' counters: off (SHIRAZ_GPU_COUNTERS=0)");
            return;
        }
        let _ = std::thread::Builder::new().name("shiraz-gpu-counters".into()).spawn(run);
    });
}

/// The counters' items: (instance name, value).
fn items(counter: PDH_HCOUNTER) -> Vec<(String, i64)> {
    let (mut size, mut count) = (0u32, 0u32);
    // SAFETY: a size query (null buffer).
    let first = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, std::ptr::null_mut()) };
    if first != PDH_MORE_DATA || size == 0 {
        return Vec::new();
    }
    // u64s, for the items' alignment; the names follow the items in it.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    // SAFETY: a buffer of `size` bytes at least.
    if unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, items) } != 0 {
        return Vec::new();
    }
    (0..count as usize)
        .filter_map(|i| {
            // SAFETY: `count` items written; each name a NUL-ended string in the buffer.
            let item = unsafe { &*items.add(i) };
            if item.FmtValue.CStatus != 0 || item.szName.is_null() {
                return None;
            }
            let name = unsafe {
                let mut n = 0;
                while *item.szName.add(n) != 0 {
                    n += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, n))
            };
            // SAFETY: asked as PDH_FMT_LARGE.
            Some((name, unsafe { item.FmtValue.Anonymous.largeValue }))
        })
        .collect()
}

/// The card's dedicated memory in use by all (the adapter with the most),
/// and of it Shiraz's, and Shiraz's shared memory, in bytes.
struct Sample {
    all: i64,
    ours: i64,
    ours_shared: i64,
}

fn run() {
    let mut query: PDH_HQUERY = std::ptr::null_mut();
    // SAFETY: plain calls; strings NUL-ended and alive for each call.
    unsafe {
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
            tracing::info!("card memory by Windows' counters: not available on this PC");
            return;
        }
    }
    let add = |path: &str| {
        let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
        let path = wide(path);
        // SAFETY: as above.
        (unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) } == 0).then_some(counter)
    };
    let (Some(adapter), Some(process), Some(shared)) = (
        add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
        add(r"\GPU Process Memory(*)\Dedicated Usage"),
        add(r"\GPU Process Memory(*)\Shared Usage"),
    ) else {
        tracing::info!("card memory by Windows' counters: not available on this PC");
        // SAFETY: the query opened above.
        unsafe { PdhCloseQuery(query) };
        return;
    };
    // Shiraz 3.2: optional; the memory line goes on without it.
    let engines = add(r"\GPU Engine(*)\Utilization Percentage");
    let ours_prefix = format!("pid_{}_", std::process::id());
    let mut last_others: Option<i64> = None;
    let mut n = 0u32;
    loop {
        // SAFETY: the query opened above.
        if unsafe { PdhCollectQueryData(query) } == 0 {
            let adapters = items(adapter);
            // The adapter with the most in use (the GTX 1650 beside the CPU's own graphics).
            let Some((luid, all)) = adapters.iter().max_by_key(|a| a.1).map(|(name, v)| (luid_of(name), *v)) else {
                std::thread::sleep(SAMPLE);
                continue;
            };
            let sum_ours = |list: Vec<(String, i64)>| {
                list.into_iter()
                    .filter(|(name, _)| name.starts_with(&ours_prefix) && luid.as_deref().is_none_or(|l| name.contains(l)))
                    .map(|(_, v)| v)
                    .sum::<i64>()
            };
            let s = Sample { all, ours: sum_ours(items(process)), ours_shared: sum_ours(items(shared)) };
            let others = (s.all - s.ours).max(0);
            let jump = last_others.is_some_and(|l| others - l >= JUMP_MB << 20);
            n += 1;
            if jump || n % EVERY == 1 {
                let mb = |v: i64| v >> 20;
                // Shiraz 3.0: what Shiraz made for the card's memory (the system's own count for
                // the process, DXGI's local segment) against what Windows keeps on the card: the
                // rest Windows has moved to the PC's memory, which the card then reads over the
                // bus or Windows moves back and forth, the cost this line is to show.
                let asked = crate::host::made_host().and_then(|h| h.video_memory()).map(|[_, used, ..]| used as i64);
                // Shiraz 3.4: what on the card Windows moves off first (NORMAL priority or lower:
                // the streamed textures' heaps and texture objects no shader writes). Moved past it:
                // some of what is drawn with every frame is in the PC's memory.
                let normal_mb = {
                    let [streamed, read_only] = crate::hostmem::normal_priority_card();
                    ((streamed + read_only) >> 20) as i64
                };
                // Shiraz 3.4 (after Mandy's demoted.rs): Windows' own count by priority.
                let demoted = crate::host::made_host().and_then(|h| {
                    // SAFETY: a plain query of the live device.
                    let luid = unsafe { h.device.GetAdapterLuid() };
                    crate::demoted::now(luid).map(|g| {
                        // Shiraz 3.6: the upscaler heaps go back to normal if Windows moves high
                        // priority memory (`crate::upscaler_heaps`).
                        crate::upscaler_heaps::check(Some((g.demoted[3] + g.demoted[4]) >> 20));
                        crate::demoted::line(&g)
                    })
                });
                let busy = engines.map(|e| busy_by_engine(&items(e), &ours_prefix, luid.as_deref())).unwrap_or_default();
                tracing::info!(
                    card_in_use_mb = mb(s.all),
                    shiraz_mb = mb(s.ours),
                    other_apps_mb = mb(others),
                    shiraz_in_pc_memory_mb = mb(s.ours_shared),
                    other_apps_grew_mb = last_others.map(|l| mb(others - l)),
                    shiraz_made_for_card_mb = asked.map(mb),
                    moved_off_the_card_by_windows_mb = asked.map(|a| mb((a - s.ours).max(0))),
                    engines_busy = %busy,
                    far_textures = crate::texheap::far_line().as_deref(),
                    normal_priority_mb = normal_mb,
                    moved_past_normal_mb = asked.map(|a| (mb((a - s.ours).max(0)) - normal_mb).max(0)),
                    windows_moved_by_priority = demoted.as_deref(),
                    "card memory by Windows' counters (every 30 s, and at once when other apps take {JUMP_MB} MB or more; \
                     SHIRAZ_GPU_COUNTERS=0 turns it off)"
                );
            }
            last_others = Some(others);
        }
        std::thread::sleep(SAMPLE);
    }
}

/// Shiraz 3.2: the percent each kind of engine was busy for Shiraz, the busiest first: the
/// "GPU Engine" items named `pid_<ours>_luid_..._phys_0_eng_<n>_engtype_<kind>` on the card's
/// adapter, summed by kind (several engines can be of one kind); kinds at 0 left out.
fn busy_by_engine(items: &[(String, i64)], ours_prefix: &str, luid: Option<&str>) -> String {
    let mut by: Vec<(String, i64)> = Vec::new();
    for (name, v) in items {
        if !name.starts_with(ours_prefix) || luid.is_some_and(|l| !name.contains(l)) {
            continue;
        }
        let Some(at) = name.find("engtype_") else { continue };
        let kind = &name[at + "engtype_".len()..];
        match by.iter_mut().find(|(k, _)| k == kind) {
            Some((_, sum)) => *sum += v,
            None => by.push((kind.to_owned(), *v)),
        }
    }
    by.retain(|(_, v)| *v > 0);
    by.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if by.is_empty() {
        return "none".to_owned();
    }
    by.iter().map(|(k, v)| format!("{k} {v}%")).collect::<Vec<_>>().join(", ")
}

/// The `luid_0x..._0x...` part of an instance name.
fn luid_of(name: &str) -> Option<String> {
    let at = name.find("luid_")?;
    let rest = &name[at..];
    let end = rest.find("_phys").unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::{busy_by_engine, luid_of};

    #[test]
    fn engines_are_summed_by_kind_for_our_process_on_the_card() {
        let l = "luid_0x00000000_0x0000D1A2";
        let items = vec![
            (format!("pid_42_{l}_phys_0_eng_0_engtype_3D"), 90),
            (format!("pid_42_{l}_phys_0_eng_1_engtype_Copy"), 7),
            (format!("pid_42_{l}_phys_0_eng_2_engtype_Copy"), 5),
            (format!("pid_42_{l}_phys_0_eng_3_engtype_VideoDecode"), 0),
            (format!("pid_7_{l}_phys_0_eng_0_engtype_3D"), 50),
            ("pid_42_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D".to_owned(), 30),
        ];
        assert_eq!(busy_by_engine(&items, "pid_42_", Some(l)), "3D 90%, Copy 12%");
        assert_eq!(busy_by_engine(&items, "pid_9_", Some(l)), "none");
    }

    #[test]
    fn luid_from_instance_names() {
        assert_eq!(luid_of("luid_0x00000000_0x0000D1A2_phys_0").as_deref(), Some("luid_0x00000000_0x0000D1A2"));
        assert_eq!(
            luid_of("pid_1234_luid_0x00000000_0x0000D1A2_phys_0").as_deref(),
            Some("luid_0x00000000_0x0000D1A2")
        );
        assert_eq!(luid_of("nothing"), None);
    }
}
