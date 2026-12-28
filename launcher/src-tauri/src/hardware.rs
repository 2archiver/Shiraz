use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub vendor_id: Option<u32>,
    pub vram_bytes: Option<usize>,
    logical_cores: usize,
    os: String,
    /// Shiraz 1.7.1: the card's D3D12 ray-tracing tier as D3D12 numbers it (11 is DXR 1.1;
    /// 0 without DXR), for the Hardware ray tracing and Benchmark mode rows. None when no
    /// device could be made to ask.
    pub rt_tier: Option<i32>,
    /// Shiraz 1.8.0: the monitors on the desktop, for the Monitor setting, in display order.
    pub monitors: Vec<Monitor>,
}

/// A monitor on the desktop, as the Monitor setting lists it.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// The Windows display device (`\\.\DISPLAY2`): what the setting saves.
    pub device: String,
    /// Its number in the device name (2), for the label.
    pub number: u32,
    pub width: i32,
    pub height: i32,
    /// The main monitor: the desktop's top left corner is on it.
    pub primary: bool,
}

/// The number at the end of a display device name (`\\.\DISPLAY2` is 2).
fn display_number(device: &str) -> Option<u32> {
    let digits = device.trim_end_matches(|c: char| !c.is_ascii_digit());
    let start = digits.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    digits[start..].parse().ok()
}

/// Turns DXGI outputs (device name, desktop left, top, right, bottom) into the list,
/// once per device and in display order.
fn monitors_from(outputs: impl IntoIterator<Item = (String, [i32; 4])>) -> Vec<Monitor> {
    let mut monitors: Vec<Monitor> = Vec::new();
    for (device, [left, top, right, bottom]) in outputs {
        let device = device.trim_end_matches('\0').to_owned();
        if device.is_empty() || monitors.iter().any(|m| m.device.eq_ignore_ascii_case(&device)) {
            continue;
        }
        monitors.push(Monitor {
            number: display_number(&device).unwrap_or(0),
            device,
            width: right - left,
            height: bottom - top,
            primary: left == 0 && top == 0,
        });
    }
    monitors.sort_by_key(|m| (m.number, m.device.clone()));
    monitors
}

#[cfg(windows)]
pub fn detect() -> Hardware {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::{
            Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIFactory1, IDXGIFactory6,
            },
            System::SystemInformation::OSVERSIONINFOW,
        },
        core::Interface,
    };

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // DXGI fills the adapter descriptor and ntdll fills the sized version structure.
    let adapter = unsafe {
        CreateDXGIFactory1::<IDXGIFactory1>()
            .ok()
            .and_then(|factory| {
                let preferred = factory.cast::<IDXGIFactory6>().ok();
                (0..)
                    .map_while(|index| {
                        preferred
                            .as_ref()
                            .map_or_else(
                                || factory.EnumAdapters1(index),
                                |factory| {
                                    factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                                        index,
                                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                                    )
                                },
                            )
                            .ok()
                    })
                    .filter_map(|adapter| adapter.GetDesc1().ok().map(|desc| (adapter, desc)))
                    .find(|(_, desc)| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0
                        && (desc.DedicatedVideoMemory > 0 || matches!(desc.VendorId, 0x10de | 0x1002 | 0x8086)))
            })
    };
    let rt_tier = adapter.as_ref().and_then(|(adapter, _)| rt_tier(adapter));
    let monitors = monitors();
    let adapter = adapter.map(|(_, desc)| desc);
    let os = if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        let name = if version.dwBuildNumber >= 22000 {
            "Windows 11"
        } else {
            "Windows"
        };
        format!(
            "{name} · {}.{}.{}",
            version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber
        )
    } else {
        "Windows".into()
    };
    Hardware {
        gpu: adapter.as_ref().map(|desc| {
            String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_owned()
        }),
        vendor_id: adapter.as_ref().map(|desc| desc.VendorId),
        vram_bytes: adapter.map(|desc| desc.DedicatedVideoMemory),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        rt_tier,
        monitors,
    }
}

/// The monitors on the desktop, from every adapter's outputs (a laptop's
/// screen and an HDMI port can hang off different GPUs).
#[cfg(windows)]
fn monitors() -> Vec<Monitor> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    // SAFETY: plain DXGI queries; everything is let go of before this returns.
    let outputs = unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return Vec::new();
        };
        let mut outputs = Vec::new();
        for adapter in (0..).map_while(|index| factory.EnumAdapters1(index).ok()) {
            for output in (0..).map_while(|index| adapter.EnumOutputs(index).ok()) {
                let Ok(desc) = output.GetDesc() else { continue };
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                let r = desc.DesktopCoordinates;
                outputs.push((String::from_utf16_lossy(&desc.DeviceName), [r.left, r.top, r.right, r.bottom]));
            }
        }
        outputs
    };
    monitors_from(outputs)
}

/// The adapter's D3D12 ray-tracing tier (11 is DXR 1.1, 0 none): a device is made on it at
/// feature level 11.0, asked, and let go of.
#[cfg(windows)]
fn rt_tier(adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter1) -> Option<i32> {
    use windows::Win32::Graphics::{
        Direct3D::D3D_FEATURE_LEVEL_11_0,
        Direct3D12::{
            D3D12CreateDevice, D3D12_FEATURE_D3D12_OPTIONS5, D3D12_FEATURE_DATA_D3D12_OPTIONS5,
            ID3D12Device,
        },
    };
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain D3D12 calls on a live adapter; the device is let go of before this returns.
    unsafe {
        D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
        let device = device?;
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let asked = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS5,
            (&raw mut options).cast(),
            std::mem::size_of_val(&options) as u32,
        );
        Some(if asked.is_ok() { options.RaytracingTier.0 } else { 0 })
    }
}

#[cfg(not(windows))]
pub fn detect() -> Hardware {
    Hardware {
        gpu: None,
        vendor_id: None,
        vram_bytes: None,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.to_owned(),
        rt_tier: None,
        monitors: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Monitor, display_number, monitors_from};

    #[test]
    fn monitors_are_listed_once_each_in_display_order() {
        assert_eq!(display_number(r"\\.\DISPLAY2"), Some(2));
        assert_eq!(display_number(r"\\.\DISPLAY12"), Some(12));
        assert_eq!(display_number("screen"), None);
        let listed = monitors_from([
            (r"\\.\DISPLAY2".to_owned() + "\0\0", [1920, 0, 4480, 1440]),
            (r"\\.\DISPLAY1".to_owned(), [0, 0, 1920, 1080]),
            (r"\\.\display2".to_owned(), [1920, 0, 4480, 1440]),
            (String::new(), [0, 0, 1, 1]),
        ]);
        assert_eq!(
            listed,
            [
                Monitor { device: r"\\.\DISPLAY1".into(), number: 1, width: 1920, height: 1080, primary: true },
                Monitor { device: r"\\.\DISPLAY2".into(), number: 2, width: 2560, height: 1440, primary: false },
            ]
        );
    }
}
