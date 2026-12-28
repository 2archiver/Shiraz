//! Shiraz 3.2: the card's heat, clocks, power and throttle reasons, and the CPU's speed, every
//! 30 s, so a log shows whether a laptop slows down over a session without other tools. In the
//! 3.1 logs fps fell from about 14 to 7.5 over two hours at like draws while the card's time per
//! frame and the time the title's submissions took both rose; heat slowing the card or the CPU
//! would do that, and nothing in the log could say.
//!
//! The card's figures come from NVIDIA's own `nvml.dll` (the NVIDIA Management Library that
//! `nvidia-smi` reads), loaded only from Windows' system folder, where the driver puts it, and
//! only if it is there: on other cards, or without it, the line gives the CPU alone. The CPU's
//! speed is Windows' `% Processor Performance` counter (the speed against the CPU's base speed,
//! over 100 while it boosts), the figure Task Manager's "Speed" comes from. `SHIRAZ_HEAT=0`
//! turns the line off.
//!
//! Shiraz 3.4: the PCIe link as it runs now against its most (generation and lanes), what the card
//! reads and sends over it (NVML's throughput, KB/s), the raw reason bits, and whether the laptop
//! runs on mains power. In both 3.3 logs fps halved at once and stayed down, at the same clock,
//! with the card's power falling while its 3D engine stayed busy: a card waiting on memory read
//! over PCIe, or a link that dropped to a slower generation, would do that, and the line could
//! tell neither.

use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCollectQueryData,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};

const EVERY: Duration = Duration::from_secs(30);

type Device = *mut core::ffi::c_void;

/// The NVML calls used, as `nvml.h` declares them (return 0 for success).
struct Nvml {
    temperature: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
    clock: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
    power: unsafe extern "C" fn(Device, *mut u32) -> i32,
    reasons: Option<unsafe extern "C" fn(Device, *mut u64) -> i32>,
    pstate: unsafe extern "C" fn(Device, *mut u32) -> i32,
    /// Shiraz 3.4: the PCIe link: generation and lanes now and at most, and throughput.
    link_gen: Option<unsafe extern "C" fn(Device, *mut u32) -> i32>,
    link_width: Option<unsafe extern "C" fn(Device, *mut u32) -> i32>,
    max_gen: Option<unsafe extern "C" fn(Device, *mut u32) -> i32>,
    max_width: Option<unsafe extern "C" fn(Device, *mut u32) -> i32>,
    throughput: Option<unsafe extern "C" fn(Device, u32, *mut u32) -> i32>,
    device: Device,
}

// SAFETY: NVML's handles may be used from any thread; only the heat thread uses them.
unsafe impl Send for Nvml {}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn nvml() -> Option<Nvml> {
    let name = wide("nvml.dll");
    // SAFETY: a NUL-ended name; only Windows' system folder is searched.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return None;
    }
    macro_rules! export {
        ($name:literal) => {
            // SAFETY: a NUL-ended name and a module that stays loaded; the export has the
            // signature `nvml.h` gives it, which the place it goes to declares.
            unsafe { GetProcAddress(module, concat!($name, "\0").as_ptr()) }.map(|f| unsafe { std::mem::transmute(f) })
        };
    }
    let init: unsafe extern "C" fn() -> i32 = export!("nvmlInit_v2")?;
    let by_index: unsafe extern "C" fn(u32, *mut Device) -> i32 = export!("nvmlDeviceGetHandleByIndex_v2")?;
    // SAFETY: NVML's own start, then the first NVIDIA card (a laptop has one).
    let mut device: Device = std::ptr::null_mut();
    if unsafe { init() } != 0 || unsafe { by_index(0, &mut device) } != 0 || device.is_null() {
        return None;
    }
    Some(Nvml {
        temperature: export!("nvmlDeviceGetTemperature")?,
        clock: export!("nvmlDeviceGetClockInfo")?,
        power: export!("nvmlDeviceGetPowerUsage")?,
        reasons: export!("nvmlDeviceGetCurrentClocksEventReasons").or(export!("nvmlDeviceGetCurrentClocksThrottleReasons")),
        pstate: export!("nvmlDeviceGetPerformanceState")?,
        link_gen: export!("nvmlDeviceGetCurrPcieLinkGeneration"),
        link_width: export!("nvmlDeviceGetCurrPcieLinkWidth"),
        max_gen: export!("nvmlDeviceGetMaxPcieLinkGeneration"),
        max_width: export!("nvmlDeviceGetMaxPcieLinkWidth"),
        throughput: export!("nvmlDeviceGetPcieThroughput"),
        device,
    })
}

/// The names of NVML's clock event (throttle) reasons set in `bits`, the ones that slow the
/// card first; "none" when nothing holds the clock down but the card having little to do.
pub(crate) fn reason_names(bits: u64) -> String {
    const NAMES: [(u64, &str); 8] = [
        (0x40, "hardware heat"),
        (0x20, "driver heat"),
        (0x80, "power brake"),
        (0x8, "hardware slowdown"),
        (0x4, "power limit"),
        (0x2, "application clocks"),
        (0x100, "display clock"),
        (0x10, "sync boost"),
    ];
    let set: Vec<&str> = NAMES.iter().filter(|(b, _)| bits & b != 0).map(|(_, n)| *n).collect();
    if set.is_empty() {
        if bits & 0x1 != 0 { "none (the card had little to do)".to_owned() } else { "none".to_owned() }
    } else {
        set.join(", ")
    }
}

/// Starts the thread once (the first card memory summary calls it).
pub(crate) fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        if std::env::var("SHIRAZ_HEAT").is_ok_and(|v| v.trim() == "0") {
            tracing::info!("heat and clocks: off (SHIRAZ_HEAT=0)");
            return;
        }
        let _ = std::thread::Builder::new().name("shiraz-heat".into()).spawn(run);
    });
}

fn cpu_counter() -> Option<(PDH_HQUERY, PDH_HCOUNTER)> {
    let mut query: PDH_HQUERY = std::ptr::null_mut();
    let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
    let path = wide(r"\Processor Information(_Total)\% Processor Performance");
    // SAFETY: plain calls; the path is NUL-ended and alive for the call.
    unsafe {
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
            return None;
        }
        if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
            return None;
        }
        PdhCollectQueryData(query);
    }
    Some((query, counter))
}

fn run() {
    let card = nvml();
    let cpu = cpu_counter();
    if card.is_none() && cpu.is_none() {
        tracing::info!("heat and clocks: not available on this PC");
        return;
    }
    tracing::info!(card = card.is_some(), cpu = cpu.is_some(), "heat and clocks: every 30 s (SHIRAZ_HEAT=0 turns it off)");
    loop {
        std::thread::sleep(EVERY);
        let cpu_pct = cpu.and_then(|(query, counter)| {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            // SAFETY: the query and counter made above; a value to fill.
            let ok = unsafe {
                PdhCollectQueryData(query) == 0
                    && PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut value) == 0
            };
            // SAFETY: asked as PDH_FMT_DOUBLE.
            (ok && value.CStatus == 0).then(|| unsafe { value.Anonymous.doubleValue })
        });
        let cpu = cpu_pct.map_or_else(|| "-".to_owned(), |v| format!("{v:.0}"));
        let Some(n) = card.as_ref() else {
            tracing::info!(cpu_speed_pct = %cpu, "heat and clocks: the CPU's speed against its base (no NVIDIA figures)");
            continue;
        };
        let read = |f: unsafe extern "C" fn(Device, u32, *mut u32) -> i32, what: u32| {
            let mut v = 0u32;
            // SAFETY: the card's handle and a value to fill.
            (unsafe { f(n.device, what, &mut v) } == 0).then_some(v)
        };
        let one = |f: unsafe extern "C" fn(Device, *mut u32) -> i32| {
            let mut v = 0u32;
            // SAFETY: as above.
            (unsafe { f(n.device, &mut v) } == 0).then_some(v)
        };
        let show = |v: Option<u32>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
        let reasons = n.reasons.and_then(|f| {
            let mut bits = 0u64;
            // SAFETY: as above.
            (unsafe { f(n.device, &mut bits) } == 0).then_some(bits)
        });
        let opt = |f: Option<unsafe extern "C" fn(Device, *mut u32) -> i32>| f.and_then(one);
        let link = format!(
            "gen {} of {}, x{} of x{}",
            show(opt(n.link_gen)),
            show(opt(n.max_gen)),
            show(opt(n.link_width)),
            show(opt(n.max_width))
        );
        // NVML_PCIE_UTIL_TX_BYTES 0 (card to PC), NVML_PCIE_UTIL_RX_BYTES 1 (PC to card), KB/s.
        let flow = |counter: u32| n.throughput.and_then(|f| read(f, counter));
        tracing::info!(
            card_c = %show(read(n.temperature, 0)),
            core_mhz = %show(read(n.clock, 0)),
            memory_mhz = %show(read(n.clock, 2)),
            power_w = %one(n.power).map_or_else(|| "-".to_owned(), |mw| format!("{:.1}", mw as f32 / 1000.0)),
            pstate = %show(one(n.pstate)),
            held_by = %reasons.map_or_else(|| "-".to_owned(), reason_names),
            reason_bits = %reasons.map_or_else(|| "-".to_owned(), |b| format!("{b:#x}")),
            pcie = %link,
            pcie_to_card_mb_s = %flow(1).map_or_else(|| "-".to_owned(), |kb| format!("{:.0}", kb as f64 / 1024.0)),
            pcie_from_card_mb_s = %flow(0).map_or_else(|| "-".to_owned(), |kb| format!("{:.0}", kb as f64 / 1024.0)),
            mains_power = %mains_power(),
            cpu_speed_pct = %cpu,
            "heat and clocks: the card's temperature, clocks, power and what holds its clock down (NVIDIA's own figures), and the CPU's speed against its base"
        );
    }
}

/// Shiraz 3.4: whether the PC runs on mains power: "yes", "no (battery)" or "-" (unknown).
fn mains_power() -> &'static str {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: a status to fill.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return "-";
    }
    match status.ACLineStatus {
        1 => "yes",
        0 => "no (battery)",
        _ => "-",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_reasons_are_named_heat_first() {
        assert_eq!(reason_names(0), "none");
        assert_eq!(reason_names(0x1), "none (the card had little to do)");
        assert_eq!(reason_names(0x4 | 0x40), "hardware heat, power limit");
        assert_eq!(reason_names(0x20 | 0x1), "driver heat");
    }
}
