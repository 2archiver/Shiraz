//! Whether a card of this PC can draw what the native program asks of it, asked in a process of its own (`shiraz-native-start card`), so that a
//! driver that fails here ends nobody else.
//!
//! From Darner's `apps/darner/src/native/card.rs` (GPL-3.0-or-later, TrustNo1 and Darner's contributors), cut down for Shiraz: the same questions, in
//! the same order as the native program asks them (`native/crates/darner-pc/src/render/card.rs`), without NVIDIA's own query for memory the processor
//! writes.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

const CAN: &str = "card: ";
const CANNOT: &str = "no card: ";
/// What the answer ends with: the kind of card its programs are made for (`darner_pack::Card`).
const KIND: &str = ", programs for ";
/// It takes a second at most, but on a busy PC, or while a virus scanner looks at a new exe, it has taken more than 30 (Darner's finding).
const PATIENCE: Duration = Duration::from_secs(120);

/// The card the native program would take, with its driver's version and the kind of card its programs are for. Asked once more where the first
/// question failed without an answer: a driver's first answer after an update has failed where the second came.
pub fn ask() -> Result<String> {
    match once() {
        Ok(said) => said,
        Err(why) => {
            println!("shiraz-native the card did not answer ({why:#}); it is asked once more");
            once()?
        }
    }
}

fn once() -> Result<Result<String>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut other = Command::new(std::env::current_exe()?);
    other
        .arg("card")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    let mut other = other.spawn().context("asking the graphics card")?;
    let began = Instant::now();
    let ended = loop {
        if let Some(ended) = other.try_wait()? {
            break ended;
        }
        if began.elapsed() > PATIENCE {
            let _ = other.kill();
            let _ = other.wait();
            bail!(
                "the graphics card did not say what it can do within {} s",
                PATIENCE.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut said = String::new();
    other
        .stdout
        .take()
        .context("what the card said")?
        .read_to_string(&mut said)?;
    read(&said).with_context(|| format!("the graphics card could not be asked ({ended})"))
}

fn read(said: &str) -> Option<Result<String>> {
    said.lines().find_map(|line| {
        let can = line
            .strip_prefix(CAN)
            .map(|card| Ok(card.trim().to_owned()));
        can.or_else(|| {
            line.strip_prefix(CANNOT)
                .map(|why| Err(anyhow::anyhow!("{}", why.trim())))
        })
    })
}

/// The kind of card in what [`ask`] says, as `darner_pack::Card` reads it.
pub fn kind(card: &str) -> &str {
    card.rsplit_once(KIND).map_or("", |c| c.1)
}

/// The answer, as the line [`ask`] reads: what `shiraz-native-start card` prints.
pub fn look() -> String {
    match find() {
        Ok(card) => format!("{CAN}{card}"),
        Err(why) => format!("{CANNOT}{why}"),
    }
}

#[derive(Clone, Copy, Default)]
struct Can {
    model: i32,
    binding: i32,
    tiles: i32,
    mesh: i32,
    rays: i32,
    barriers: bool,
}

impl Can {
    fn of(device: &ID3D12Device) -> Can {
        /// Noughts where the device does not know the group.
        ///
        /// # Safety
        /// `T` is the structure for `group`.
        unsafe fn asked<T: Default>(device: &ID3D12Device, group: D3D12_FEATURE, mut said: T) -> T {
            // SAFETY: the caller's: a structure of the size the query writes.
            let known = unsafe {
                device.CheckFeatureSupport(group, (&raw mut said).cast(), size_of::<T>() as u32)
            }
            .is_ok();
            if known { said } else { T::default() }
        }
        // SAFETY: plain queries, each with the structure it is for.
        unsafe {
            let model = D3D12_FEATURE_DATA_SHADER_MODEL {
                HighestShaderModel: D3D_SHADER_MODEL_6_6,
            };
            let plain = asked(
                device,
                D3D12_FEATURE_D3D12_OPTIONS,
                D3D12_FEATURE_DATA_D3D12_OPTIONS::default(),
            );
            Can {
                model: asked(device, D3D12_FEATURE_SHADER_MODEL, model)
                    .HighestShaderModel
                    .0,
                binding: plain.ResourceBindingTier.0,
                tiles: plain.TiledResourcesTier.0,
                mesh: asked(
                    device,
                    D3D12_FEATURE_D3D12_OPTIONS7,
                    D3D12_FEATURE_DATA_D3D12_OPTIONS7::default(),
                )
                .MeshShaderTier
                .0,
                rays: asked(
                    device,
                    D3D12_FEATURE_D3D12_OPTIONS5,
                    D3D12_FEATURE_DATA_D3D12_OPTIONS5::default(),
                )
                .RaytracingTier
                .0,
                barriers: asked(
                    device,
                    D3D12_FEATURE_D3D12_OPTIONS12,
                    D3D12_FEATURE_DATA_D3D12_OPTIONS12::default(),
                )
                .EnhancedBarriersSupported
                .as_bool(),
            }
        }
    }

    /// It traces rays out of ordinary programs (DXR 1.1). Else the native program runs with ray tracing off, as on a GTX 16.
    fn traces(self) -> bool {
        self.rays >= D3D12_RAYTRACING_TIER_1_1.0
    }

    fn lacks(self) -> Vec<&'static str> {
        [
            (self.model >= D3D_SHADER_MODEL_6_6.0, "shader model 6.6"),
            (
                self.binding >= D3D12_RESOURCE_BINDING_TIER_3.0,
                "resource binding tier 3",
            ),
            (
                self.tiles >= D3D12_TILED_RESOURCES_TIER_2.0,
                "tiled resources tier 2",
            ),
            (self.mesh >= D3D12_MESH_SHADER_TIER_1.0, "mesh shaders"),
            (self.barriers, "enhanced barriers"),
        ]
        .into_iter()
        .filter_map(|(can, what)| (!can).then_some(what))
        .collect()
    }
}

/// The kind of a card, by its maker's number and its own and the most lanes of a wave it runs, as the converter is told it.
fn kind_of(maker: u32, number: u32, device: &ID3D12Device, rays: bool) -> darner_pack::Card {
    let mut waves = D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
    // SAFETY: a structure of the size the query writes. Where the device does not know it, it stays at nought.
    let known = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS1,
            (&raw mut waves).cast(),
            size_of_val(&waves) as u32,
        )
    }
    .is_ok();
    let amd = maker == 0x1002;
    darner_pack::Card {
        nvidia: maker == 0x10de,
        amd,
        rdna2: amd && darner_pack::is_rdna2(number),
        lanes: if known { waves.WaveLaneCountMax } else { 32 },
        rays,
    }
}

/// The first card that can do all of it, in the order the native program looks at them.
fn find() -> Result<String, String> {
    let mut refused = Vec::new();
    // SAFETY: plain creations and queries.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
            .map_err(|e| format!("Windows lists no graphics cards: {e}"))?;
        let all = (0..).map_while(|i| {
            factory
                .EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                    i,
                    DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                )
                .ok()
        });
        for card in all {
            let Ok(said) = card.GetDesc1() else { continue };
            if said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let name = String::from_utf16_lossy(&said.Description)
                .trim_end_matches('\0')
                .trim()
                .to_owned();
            let mut device: Option<ID3D12Device> = None;
            let made = D3D12CreateDevice(&card, D3D_FEATURE_LEVEL_12_0, &mut device);
            let Some(device) = made.ok().and(device) else {
                refused.push(format!("{name} makes no Direct3D 12 device"));
                continue;
            };
            let can = Can::of(&device);
            let lacks = can.lacks();
            if lacks.is_empty() {
                let driver = card.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0) as u64;
                let version: Vec<_> = (0..4)
                    .rev()
                    .map(|i| (driver >> (16 * i) & 0xffff).to_string())
                    .collect();
                return Ok(format!(
                    "{name}, driver {}{KIND}{}",
                    version.join("."),
                    kind_of(said.VendorId, said.DeviceId, &device, can.traces())
                ));
            }
            refused.push(format!("{name} lacks {}", lacks.join(", ")));
        }
    }
    Err(if refused.is_empty() {
        "this PC has no graphics card".into()
    } else {
        refused.join("; ")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_told_all_it_lacks() {
        assert_eq!(Can::default().lacks().len(), 5);
        let enough = Can {
            model: 0x66,
            binding: 3,
            tiles: 2,
            mesh: 10,
            rays: 11,
            barriers: true,
        };
        assert!(enough.lacks().is_empty() && enough.traces());
        // A GTX 16: everything but rays out of ordinary programs.
        let gtx16 = Can { rays: 0, ..enough };
        assert!(gtx16.lacks().is_empty() && !gtx16.traces());
        assert_eq!(Can { mesh: 0, ..enough }.lacks(), ["mesh shaders"]);
    }

    #[test]
    fn the_answer_comes_through_among_other_lines() {
        assert_eq!(
            read("D3D12 runtime: x\ncard: Card 1, driver 32.0\r\n")
                .unwrap()
                .unwrap(),
            "Card 1, driver 32.0"
        );
        assert_eq!(
            read("no card: Card 1 lacks mesh shaders\n")
                .unwrap()
                .unwrap_err()
                .to_string(),
            "Card 1 lacks mesh shaders"
        );
        assert!(read("").is_none());
        assert_eq!(
            kind("GTX 1650, driver 32.0, programs for nvidia-32-without-rays"),
            "nvidia-32-without-rays"
        );
        assert_eq!(kind("Card 1"), "");
        // (Whatever this PC has: an answer, not a crash.)
        assert!(read(&look()).is_some());
    }
}
