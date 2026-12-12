# Shiraz

Shiraz runs the Xbox Series version of GTA VI on a Windows PC, and it is tuned for one kind of machine: a laptop with a **GTX 1650 4 GB** (Turing, no hardware ray tracing, no DLSS), an i7-10750H and 32 GB of RAM. Its defaults, fixes and frame generators are chosen for a card that the usual builds leave behind.

Shiraz started from VODKA v0.5.5 by skuza, now carries everything up to VODKA v0.6.3, and keeps VODKA's engine (see "Where Shiraz comes from" below). What it adds is aimed at three problems on cards without ray tracing: scenes that render wrong when ray tracing is off, frame rates too low to enjoy, and frame generation that needs an RTX card or a separate download.

> **Status:** nothing in Shiraz has been tested in game yet. The Rust code type-checks for Windows; the shaders are compiled and checked by the release workflow. Report what you see, good or bad.

**This repository and its release zip contain no game files, game code, game assets, saves or caches.** Supply your own copy of the title. Shiraz is independent of the game's developer and publisher.

## What Shiraz does

### Rendering without ray tracing

The GTX 1650 has no DXR. On any card below DXR tier 1.1, Shiraz turns these on by itself:

- **Ray-traced programs still run.** Instead of being dropped, they run with every ray missing, so the passes that read their results get sane values (from AURA and Larp-Fall). This is aimed at the black or white phone screen, dark interiors and "galaxy" eyes that come from those passes reading nothing.
- **Indoor light estimate.** An ambient stand-in (`LARP_RDNA1_AMBIENT=0.85`) replaces the indirect light that ray tracing would have added, so interiors are not near black.
- **Reflection cap** for rays that miss, so shiny surfaces don't pick up garbage.

`SHIRAZ_NO_RT_DEFAULTS=0` turns all of these defaults off. Any of the variables you set yourself wins over Shiraz's default.

### Four frame generators, all in the box

| `frame_generator` | Launcher name | Runs on a GTX 1650 | Needs |
| --- | --- | --- | --- |
| `neural` | Neural (Open-Frame-Gen) | Yes | Nothing. Its 88K-weight model is inside `vodka.exe`. |
| `flow` | Optical flow | Yes | Nothing. Works from the pictures alone. |
| `fsr` | FSR | Yes | FSR 3.1, which ships in the zip. |
| `dlss` | DLSS | No (RTX only) | Not for this card. |

- **Neural** is the Open-Frame-Gen NanoModel v17 that Veshiru uses: a small network (about 88,000 FP16 weights) estimates motion and an occlusion mask from the last two frames at up to 640x360, then warps them into the in-between frame. Only used when you pick it.
- **Optical flow** is Veshiru's built-in generator: an optical flow pass estimates motion at up to 640x360 and an interpolation pass warps both frames toward the middle, with an occlusion check and an anti-flicker blend. No network. It is cheaper and rougher on fast motion and thin moving things. It is the automatic choice when neither DLSS nor FSR can run.
- **FSR 3.1** frame generation uses the game's motion vectors and needs the FSR upscaler on.

Neural and optical flow need no runtime, no upscaler, no motion vectors and no ray tracing, so they run on any D3D12 card.

Set the count with `frame_generation = 2x`, `3x` or `4x` (`off` to disable). Neural, optical flow and FSR share one guard (from Veshiru's frame pacer): no frame is generated across a hitch over 100 ms or a loading stall of 400 ms or more, and below `LARP_FG_MIN_FPS` real frames a second generation steps aside. On cards below DXR 1.1 that floor defaults to 25, because generating from fewer real frames than that looks worse than not generating.

### FSR 3.1 and XeSS in the zip

AMD FidelityFX 2.4.0 (FSR 3.1 upscaling and frame generation, MIT) and Intel XeSS 3.0.2 (Intel's redistribution licence) come inside `shiraz-win64.zip`, with their licence files. They are downloaded from their publishers when the release is built and checked against pinned hashes and signatures. You don't download them separately.

### Its own releases and updates

Shiraz is released at [2archiver/Shiraz](https://github.com/2archiver/Shiraz/releases) as `shiraz-win64.zip` with a `SHA256SUMS.txt`. The launcher checks only Shiraz's releases for updates, verifies the hash, and never pulls a VODKA build. The program files are still named `vodka.exe` and `vodka-launcher.exe`.

## Suggested settings for a GTX 1650 laptop

These are starting points, not measured results. In `settings.ini` beside `vodka.exe`, or on the launcher's Play and Graphics pages:

```ini
upscaler = fsr
upscaler_mode = performance
frame_generator = neural
frame_generation = 2x
```

- `frame_generator` can be `neural`, `flow` or `fsr` on this card. If generated frames smear in fast scenes, try another one before turning it off: they fail in different ways.
- Leave ray tracing and DLSS options alone: this card can't run them, and Shiraz's no-RT path takes their place.
- On a laptop with two GPUs, make sure `vodka.exe` runs on the GTX 1650 and not the Intel UHD. The launcher's **PC Setup** page checks this.

## Getting started

1. Download `shiraz-win64.zip` and `SHA256SUMS.txt` from the same [release](https://github.com/2archiver/Shiraz/releases). Check the hash with `Get-FileHash -Algorithm SHA256 .\shiraz-win64.zip`.
2. Extract the zip to a writable folder outside your game folder.
3. Open `vodka-launcher.exe` (keep it beside `vodka.exe`). Point it at your game folder, let it install the Direct3D 12 Agility SDK and SDL3, run **PC Setup** once, then press **Play**.

The launcher needs Microsoft Edge WebView2. Settings save to `settings.ini`.

### Command line

```powershell
.\scripts\get-runtimes.ps1 -Components D3D12,SDL3
$env:LARP_FSR_PATH = Join-Path $PWD.Path 'fsr'
$env:LARP_RESOLUTION = '1600x900'
.\vodka.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-s
```

`.\vodka.exe config` shows the data and cache folders (by default `%LOCALAPPDATA%\Shiraz\data` and `%LOCALAPPDATA%\Shiraz\cache`, apart from larp's and vodka's `%LOCALAPPDATA%\larp`; `SHIRAZ_DATA_DIR` and `SHIRAZ_CACHE_DIR` move them, as `LARP_DATA_DIR` and `LARP_CACHE_DIR` still do; Shiraz starts with its own saves, and `SHIRAZ_IMPORT_LARP_SAVES=1` copies larp's saves in once, leaving larp's as they are). `.\vodka.exe prepare-shaders 'F:\Games\Xbox Series Title' --pipelines` translates shaders ahead of the first launch.

## Requirements

- Windows 10 or 11 x64 and an x86-64-v3 CPU (AVX2).
- A Direct3D 12 GPU and driver with Shader Model 6.6, Resource Binding Tier 3 and 32-lane waves. Shiraz targets the GTX 1650; other cards may work but aren't what it's tuned for.
- The Direct3D 12 Agility SDK 1.620.2 beside the executable (the launcher installs it).

## Switches added by Shiraz

| Setting or variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_NO_RT_DEFAULTS` | on below DXR 1.1 | `0` turns off all of Shiraz's no-RT defaults. |
| `LARP_SOFT_RT`, `LARP_SOFT_RT_MISS` | `1` below DXR 1.1 | Run ray-traced programs with every ray missing. |
| `LARP_RDNA1_AMBIENT` | `0.85` below DXR 1.1 | Strength of the indoor light estimate. |
| `LARP_FG_MIN_FPS` | `25` below DXR 1.1 | Real frame rate under which frame generation steps aside. |
| `SHIRAZ_CONSOLE_BVH` | off | **Experimental, untested.** `1` lets the console's own builder make the ray-tracing structures and walks rays over them in software, instead of every ray missing. Likely slow; see below. |
| `frame_generator` | auto | Adds `neural` and `flow` to `fsr`, `xess` and `dlss`. |

Everything else (`settings.ini` keys, the `F9` HUD, `F10` menu, keyboard and mouse controls, mods folder, ultrawide and 16:10, screen-effect toggles) works as it does in VODKA 0.6.3. See [CHANGELOG.md](CHANGELOG.md) for the details.

### Experimental: software ray tracing (`SHIRAZ_CONSOLE_BVH=1`)

By default the no-RT path makes every ray miss, which keeps the passes alive but gives no ray-traced light, shadows or reflections. `SHIRAZ_CONSOLE_BVH=1` tries the real thing without an RTX card: the game's own console structure builder is left to run as ordinary compute work, and Shiraz's software ray walker traces against those structures. The forced misses and the indoor light estimate are left off in this mode.

This has never been run. It may crash, show garbage or be far too slow on a GTX 1650, because every ray is walked in plain shader code. The structures live in the game's own memory, so whatever doesn't fit in the card's 4 GB is kept in system RAM, which is where the 32 GB helps. Remove the variable to go back to the default.

## Build from source

Install Rust (rustup; the toolchain is pinned in `rust-toolchain.toml`), Visual Studio Build Tools with the C++ x64 workload and Windows SDK, and an x64 DirectX Shader Compiler (found through `DXC`, the Windows Kits, the Vulkan SDK or PATH). Then:

```powershell
.\scripts\build-release.ps1
```

This writes `dist\shiraz-win64`, `dist\shiraz-win64.zip` and `dist\SHA256SUMS.txt`, with FSR and XeSS fetched and verified into the zip. For the launcher, install Node.js, pnpm and WebView2, then run `pnpm install` and `pnpm tauri build` in `launcher\`. Releases are built by the **Release** workflow on GitHub Actions.

### With Americas Launcher

[Americas Launcher](https://github.com/isaac-btw/AmericasLauncher) (checked against v3.0.6) can build Shiraz from source as a custom runner:

1. In Americas Launcher, open **Settings > Custom Runners** and paste `https://github.com/2archiver/Shiraz`.
2. Pick that custom runner on **Launch** and press **Install / Update**. It installs Git, the C++ Build Tools and rustup if missing, then runs `cargo build --release --workspace` with the stable toolchain. The program it finds is `target\release\vodka.exe`, and Shiraz reads its replacement shaders from `target\shader-replace` beside it.
3. Custom runners have no **Runtime** page, so fetch the runtime files once into the program's folder. In the runner's source folder (Americas Launcher's `sources\custom`), run:

```powershell
.\scripts\get-runtimes.ps1 -Destination target\release -Components D3D12,SDL3,FSR,XeSS
```

The build needs a DirectX Shader Compiler that accepts `-HV 2021`. If the Windows Kits one is older, install a current dxc and set `DXC` to it before building. Shiraz's own `.cargo/config.toml` builds for `x86-64-v3` (AVX2, which the i7-10750H has), the same as the release zip.

## Where Shiraz comes from

Shiraz is a fork of [VODKA](https://github.com/skuza-oss/vodka) by **skuza**, branched at v0.5.5 (`8c65543`) and brought up to v0.6.3 (`b419376`). VODKA does the heavy lifting: the Xbox Series compatibility layer, shader translation, pipeline caching, memory management, controls, launcher and most of the performance work. Shiraz keeps all of that and changes the parts listed above.

Shiraz also borrows from:

- **Veshiru** (2archiver): the frame pacer behind the frame generation guard, the optical flow generator, and the Open-Frame-Gen integration that Shiraz's neural generator follows.
- **Open-Frame-Gen** (Deadly-pro, MIT): the NanoModel v17 weights and network. Licence in `third-party/open-frame-gen/LICENSE.txt`, and in the zip as `licenses/Open-Frame-gen-LICENSE.txt`.
- **AURA** and **Larp-Fall**: the ideas behind the miss-everything ray path, the ambient estimate and the reflection cap.
- **AMD** (FidelityFX / FSR 3.1, MIT) and **Intel** (XeSS 3.0.2), shipped with their licences.

Through VODKA, Shiraz also carries code and work from **VIctory** (Marvisak and contributors, the original layer), **XCL** (ivall), **Darner** (TrustNo1), **larp (CNF build)**, **Community Enhanced larp** (gamingwithhomie), **VI-Ultrawide** (outcome), **Universal MFG-Unlocker** (dashdogy), **OceanDrive** (SpaYco), **larpcity/larp**, **GIMZZY**, **DropItLikeItsHot** (RicerBoy), **MiniXS** (Androtim) and **Boxon** (CaullenOmdahl). Their own notices stay with their code.

## Licence

Shiraz is licensed under **GPL-3.0-or-later**, like VODKA. See [LICENSE](LICENSE). Every binary release is published alongside its complete source on this repository, including build scripts, shader sources and launcher sources, as [GPLv3 section 6](https://www.gnu.org/licenses/gpl-3.0.html#section6) asks. Third-party code keeps its upstream licence.
