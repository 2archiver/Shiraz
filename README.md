# Shiraz

Shiraz runs the Xbox Series version of GTA VI on a Windows PC, and it is tuned for one kind of machine: a laptop with a **GTX 1650 4 GB** (Turing, no hardware ray tracing, no DLSS), an i7-10750H and 32 GB of RAM. Its defaults, fixes and frame generators are chosen for a card that the usual builds leave behind.

Shiraz started from VODKA v0.5.5 by skuza, now carries everything up to VODKA v0.7.4, and keeps VODKA's engine (see "Where Shiraz comes from" below). What it adds is aimed at three problems on cards without ray tracing: scenes that render wrong when ray tracing is off, frame rates too low to enjoy, and frame generation that needs an RTX card or a separate download.

> **Status:** Shiraz is played and tested on one machine only: a GTX 1650 4 GB laptop. On that machine, Shiraz 1.5 to 1.6.2 launched and reached the open world, indoor lighting has looked right since 1.6.1, and in 1.6.2 the lighting in the chapter 3 city looked close to perfect. 1.7.0 leaves Shiraz's lighting code as it was in 1.6.2 (it does take VODKA 0.7.3's shadow-tile fix). The neural frame generator hung the card at 2x and 3x, so it was removed in 1.7.0. Not confirmed yet on that machine: 1.7.0 itself, a full Prepare Shaders run with no in-game compiling, the intro's green tiles, cars and bikes vanishing while driving, and VRAM use staying under 4 GB. AMD and Intel cards and RTX cards are untested with Shiraz. Each build is compiled and its automated tests run on GitHub's Windows runner. Report what you see, good or bad.

**This repository and its release zip contain no game files, game code, game assets, saves or caches.** Supply your own copy of the title. Shiraz is independent of the game's developer and publisher.

## What Shiraz does

### Rendering without ray tracing

The GTX 1650 has no DXR. On any card below DXR tier 1.1, Shiraz turns these on by itself:

- Shiraz is tested on a **GTX 1650** only. It keeps VODKA's experimental support for **AMD Radeon RDNA 2 and newer**, which is untested with Shiraz: start with FSR. GPUs without mesh shaders may show missing objects. Intel graphics are unverified.
- Selected Radeon RX 7000 cards enable the car glass shader by default. RX 6000, RX 9000 and unrecognized Radeon devices skip it because some drivers hang or crash during compilation. Car windows may appear dark or flicker when it is skipped. Set `LARP_AMD_GLASS_PREPASS=0` before starting the launcher to disable the shader on other Radeon cards.
- Windows 10 or 11 x64 and an x86-64-v3 CPU with AVX2. For experimental Linux support, see the [Linux guide](linux/README.md).
- A Direct3D 12 GPU and driver with enhanced barriers, Shader Model 6.6, Resource Binding Tier 3 for direct descriptor indexing, and support for 32-lane waves. Hardware ray tracing requires DXR. VODKA's benchmark below used an RTX 3070 and the Series S preset; Shiraz has not been benchmarked. [Direct3D 12 descriptor indexing requirements](https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_DynamicResources.html#device-capability).
- On Windows, Microsoft Direct3D 12 Agility SDK 1.620.2 beside the executable. The launcher installs it, and SDL3 if you want it.

- **Ray-traced programs still run.** Instead of being dropped, they run with every ray missing, so the passes that read their results get sane values (from AURA and Larp-Fall). This is aimed at the black or white phone screen, dark interiors and "galaxy" eyes that come from those passes reading nothing.
- **Indoor light estimate.** An ambient stand-in (`LARP_RDNA1_AMBIENT=0.85`) replaces the indirect light that ray tracing would have added, so interiors are not near black.
- **Reflection cap** for rays that miss, so shiny surfaces don't pick up garbage.

`SHIRAZ_NO_RT_DEFAULTS=0` turns all of these defaults off. Any of the variables you set yourself wins over Shiraz's default.

### Frame generators that don't need an RTX card

| `frame_generator` | Launcher name | On a GTX 1650 | Needs |
| --- | --- | --- | --- |
| `flow` | Optical flow | Expected to run (not yet checked at length) | Nothing. Works from the pictures alone. |
| `fsr` | FSR | Expected to run | FSR 3.1, which ships in the zip. |
| `ditto` | DittoSR | 2x ran without a crash in one run | DittoSR (Vancete, MIT), which ships in the zip. Experimental. |
| `xess` | XeSS | Untested | Intel XeSS 3.0.2, which ships in the zip. |

Shiraz has no DLSS and no DLSS frame generation.

- **Neural** (Open-Frame-Gen) was removed in Shiraz 1.7.0: on a GTX 1650 it hung the GPU at 2x and 3x. A saved `frame_generator = neural` runs as optical flow.
- **Optical flow** is Veshiru's built-in generator: an optical flow pass estimates motion at up to 640x360 and an interpolation pass warps both frames toward the middle, with an occlusion check and an anti-flicker blend. No network. It is cheaper and rougher on fast motion and thin moving things. It is the automatic choice when neither DLSS nor FSR can run.
- **FSR 3.1** frame generation uses the game's motion vectors and needs the FSR upscaler on.

Optical flow needs no runtime, no upscaler, no motion vectors and no ray tracing, so it runs on any D3D12 card.

With multiple controllers connected, Auto checks for duplicate input from remapping software. This can delay PlayStation buttons and triggers by about 16 ms. Two simultaneous button presses on different controllers can look like a duplicate.

If a PlayStation controller does not respond, install **SDL3** under **Runtimes** and choose **SDL** under **Settings → Controls → DualSense Controller → PlayStation input**. Restart the game. **Native** gives the controller priority and pauses other controllers while it reports input. **Auto** respects your existing environment overrides. Switching input modes keeps your saved trigger and vibration preferences.

If the mouse pointer stays visible while you use a controller, try setting `LARP_HIDE_PAD_CURSOR=1`. You can also edit `bindings.ini` during play. The game reloads saved changes automatically.

Set the count with `frame_generation = 2x`, `3x` or `4x` (`off` to disable). Optical flow and FSR share one guard (from Veshiru's frame pacer): no frame is generated across a hitch over 100 ms or a loading stall of 400 ms or more, and below `LARP_FG_MIN_FPS` real frames a second generation steps aside. On cards below DXR 1.1 that floor defaults to 25, because generating from fewer real frames than that looks worse than not generating.

### FSR 3.1 and XeSS in the zip

AMD FidelityFX 2.4.0 (FSR 3.1 upscaling and frame generation, MIT) and Intel XeSS 3.0.2 (Intel's redistribution licence) come inside `shiraz-win64.zip`, with their licence files. They are downloaded from their publishers when the release is built and checked against pinned hashes and signatures. You don't download them separately.

### Its own releases and updates

Shiraz is released at [2archiver/Shiraz](https://github.com/2archiver/Shiraz/releases) as `shiraz-win64.zip` with a `SHA256SUMS.txt`. The launcher checks only Shiraz's releases for updates, verifies the hash, and never pulls a VODKA build. The program files are still named `vodka.exe` and `vodka-launcher.exe`.

## Suggested settings for a GTX 1650 laptop

These are starting points, not measured results. In `settings.ini` beside `vodka.exe`, or on the launcher's Play and Graphics pages:

```ini
upscaler = fsr
upscaler_mode = performance
frame_generator = flow
frame_generation = 2x
```

- `frame_generator` can be `flow`, `fsr` or `ditto` on this card. If generated frames smear in fast scenes, try another one before turning it off: they fail in different ways.
- Leave ray tracing and DLSS options alone: this card can't run them, and Shiraz's no-RT path takes their place.
- On a laptop with two GPUs, make sure `vodka.exe` runs on the GTX 1650 and not the Intel UHD. The launcher's **PC Setup** page checks this.

## Getting started

1. Download `shiraz-win64.zip` and `SHA256SUMS.txt` from the same [release](https://github.com/2archiver/Shiraz/releases). Check the hash with `Get-FileHash -Algorithm SHA256 .\shiraz-win64.zip`.
2. Extract the zip to a writable folder outside your game folder.
3. Open `vodka-launcher.exe` (keep it beside `vodka.exe`). Point it at your game folder, let it install the Direct3D 12 Agility SDK and SDL3, run **PC Setup** once, then press **Play**.

The launcher needs Microsoft Edge WebView2. Settings save to `settings.ini`.

Keep `vodka-launcher.exe` beside `vodka.exe`. Start on **Play**, choose your game folder and install the recommended files under **Runtimes**. Use **Repair** for files that fail verification. Set graphics options on **Play** and remap keys in **Settings → Controls**. Changes save automatically. If the launcher reports a missing Microsoft Edge WebView2 Runtime, install or repair the Evergreen Runtime and reopen the launcher. The `vodka.exe` command line works without WebView2.

To watch the opening videos, turn off **Settings → Game & Paths → Skip Intro Movies** before starting the game.

**Go back to an older version** in **Settings → Game & Paths → Previous versions**. Select an eligible stable Shiraz release from v0.1.0 onward, then confirm **Install and restart**. This changes the VODKA launcher and runtime together. Game files, saves and caches stay in place. Older launchers may ignore newer settings, so keep a copy of custom settings and shaders. Use **Check updates** to return to the latest release.

### First-person camera

First-person FOV requires the supported 1.0.2.1 game executable. Open **Settings → Graphics → First-person FOV** or use **F10 → Picture** in the game. Select **Default** to keep the original camera, or choose 70° to 120°. The number is the base horizontal angle on a 16:9 screen. Zoom and camera effects can change the visible angle. **F7** switches camera mode on supported builds.

### Linux launcher

For releases with `vodka-linux-x86_64.tar.gz`, extract the archive on a Linux filesystem and run `./vodka-launcher` from the extracted `vodka` directory. The desktop launcher uses Python 3.10+ and Tk. It can check your setup, prepare shaders and launch the Windows runtime through Proton with umu or an initialized Wine prefix. The Windows portable ZIP also includes the command-line helpers. See the [Linux guide](linux/README.md) for dependencies and known limitations. Linux support is experimental.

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
| `SHIRAZ_QUICK_START` (launcher: Advanced → Quick Start) | on (30 s) | Seconds the loading screen waits for shaders before the world starts anyway (`1`/`on` is 30, `5` to `3600`). The rest are built while you play, below the game's own threads; expect pop-in at first. |
| `SHIRAZ_FORCE_NO_RT` (launcher: Advanced → Hardware ray tracing, off) | off | Uses the no-RT lighting even on a DXR 1.1 card. Greyed out in the launcher on cards without DXR 1.1, which always use it. |
| `SHIRAZ_BENCHMARK` (launcher: Advanced → Benchmark mode; see [Benchmarking from source](#benchmarking-from-source)) | off | For testers who send runs to Activity.wtf: waits for every shader, keeps hardware ray tracing, no loop caps, frame generation off, and writes a "Shiraz benchmark receipt" with PASS/FAIL per gate to the log every 15 s. A card without DXR 1.1 fails the ray tracing gate, and the receipt says so. Slower; see the 1.7.1 notes in the changelog. |
| `SHIRAZ_CONSOLE_BVH` | off | **Experimental, untested.** `1` lets the console's own builder make the ray-tracing structures and walks rays over them in software, instead of every ray missing. Likely slow; see below. |
| `frame_generator` | auto | `fsr`, `xess`, `flow` and `ditto`. Shiraz has no DLSS. |

Everything else (`settings.ini` keys, the `F9` HUD, `F10` menu, keyboard and mouse controls, mods folder, ultrawide and 16:10, screen-effect toggles) works as it does in VODKA 0.7.4. See [CHANGELOG.md](CHANGELOG.md) for the details.

### Experimental: software ray tracing (`SHIRAZ_CONSOLE_BVH=1`)

By default the no-RT path makes every ray miss, which keeps the passes alive but gives no ray-traced light, shadows or reflections. `SHIRAZ_CONSOLE_BVH=1` tries the real thing without an RTX card: the game's own console structure builder is left to run as ordinary compute work, and Shiraz's software ray walker traces against those structures. The forced misses and the indoor light estimate are left off in this mode.

This has never been run. It may crash, show garbage or be far too slow on a GTX 1650, because every ray is walked in plain shader code. The structures live in the game's own memory, so whatever doesn't fit in the card's 4 GB is kept in system RAM, which is where the 32 GB helps. Remove the variable to go back to the default.

## Build from source

Install Rust (rustup; the toolchain is pinned in `rust-toolchain.toml`), Visual Studio Build Tools with the C++ x64 workload and Windows SDK, and an x64 DirectX Shader Compiler (found through `DXC`, the Windows Kits, the Vulkan SDK or PATH). Then:

Choose **Performance overlay size** in **Graphics** or **F10 → Picture** to resize the F9 panel from 75% to 200%. The panel shrinks to fit smaller windows. The default is 100%. An explicit `LARP_PANEL_SCALE` value such as `125%` overrides the saved size.

**XeSS frame generation** — Install **Intel XeSS** under **Runtimes**, set **Frame generation** to **2x**, then select **XeSS** as the **Frame generator** on NVIDIA or AMD. Restart the game. This selects Intel’s swap chain. It does not load a separate XeSS engine from an external SM86 pack.

FSR is also available for both upscaler and frame generator (`frame_generator = fsr`, `frame_generation = 2x`). The benchmark figures below count native rendered frames with frame generation disabled.

### PC Setup

The launcher's **PC Setup** page checks the usual causes of crashes and low frame rates: pagefile, NVIDIA shader cache profile, which GPU runs `vodka.exe` on PCs with two GPUs, hardware-accelerated GPU scheduling, driver version, game files, controller remappers, overlays, RAM and disk space, plus settings for your card's VRAM. **Apply all recommended** fixes them in one go (pagefile and GPU scheduling ask for administrator approval and a restart). Coming from LarpCity? The same page finds your LarpCity saves and imports them, backing up VODKA's own saves first.

### Mods

Open **Mods** in the launcher and select **Open folder**. Copy trusted `.dll` or `.asi` files directly into the `mods` folder beside `vodka.exe`. Return to the launcher to refresh the list. Mods can access your files and run code on your PC.

Close the game before switching mods on or off. The next launch uses the enabled files. Check **Console** for load errors. The optional extra folder is searched first. Duplicate names can be skipped, and ViceHook manages nearby ASI files.

**Native mods** and **VISE** are separate. Disabling native mods leaves VISE active. If VISE is installed, manage its loader, plugins and scripts in its own section. Luau scripts need `vise-luau.asi`. The launcher leaves conflicting files alone.

For command-line use, `LARP_MODS_DIR` adds a search folder and `LARP_NO_MODS=1` disables native mods. Native loading is based on LarpCity.

### Ultrawide (built-in VI-Ultrawide)

Turn on **Ultrawide** in the launcher's Graphics page (or set `LARP_ULTRAWIDE=1`) to play at your monitor's own resolution: 21:9, 32:9 or any other shape, with the HUD and menus laid out for it and the loading art fitted. It is [VI-Ultrawide](https://github.com/outcome/VI-Ultrawide) by **outcome**, built into `vodka.exe` (no `dxgi.dll` needed). Its options (a fixed `res_x`/`res_y` instead of the monitor's, `fov_scale`, `hud_scale`, `disable_upscaling`, ...) are in `ultrawide\uw-options.ini` beside `vodka.exe`, created on the first start with it on. Off by default; 16:9 players need nothing.

**Ultrawide and 16:10 monitors** — Choose **3440×1440** or a 16:10 size under **Resolution**, or set `LARP_RESOLUTION` to a preset such as `3440x1440`. These presets use VI-Ultrawide’s resolution, aspect ratio and UI fixes automatically, even with the Ultrawide toggle off. They ignore `uw-options.ini`. To return to a standard mode, turn off Ultrawide and choose Default or a 16:9 resolution.

### Native PC Keyboard & Mouse Controls

VODKA ships with native 1:1 raw mouse aiming, context-aware per-seat driving/boat/aircraft controls, surgical native RAGE actions (`H` headlights, `G` quick throw/detonate, `X` swap camera shoulder, `Ctrl` underwater dive, `RMB` drive-by aim without braking, scroll-wheel weapon switching, 0 ms minigame right-stick detection), PC keyboard key-cap / PlayStation button prompts, and a live in-game **`F10 → Controls`** editor (ported from `CNF-Mouse-Keyboard`, `Night6767/NativeKeyboardandMouse`, `Darner`, and `larpcity/larp`, GPL-3.0-or-later).

Keep your current controller scheme. With the default keyboard bindings, use **Shift** to run, **Space** to jump or use the handbrake, **Ctrl** to crouch or lean, **N** for the horn, and **Enter** to confirm menus. For automatic repeated taps, assign **Shift** to **Auto-Sprint Key** and choose **Tap A** under **Sprint Mode**. To mute controller feedback, set **Vibration & Haptics Strength** to **0** in the game's controller settings.

**Partial trigger pressure** — For a minigame that needs a steady trigger, hold **U** for LT or **O** for RT. Each starts at 50%. For a single-trigger prompt, a vehicle interaction, or a minigame that doesn't detect these keys, hold **Alt** as well (the default **RightStickMouse** modifier).

| Hold | Decrease | Increase |
| --- | --- | --- |
| **U** for LT | **7** | **8** |
| **O** for RT | **9** | **0** |

Use the top row of number keys. Release the number to keep that pressure, then release **U** or **O** to let go of the trigger. You can hold both triggers at different levels. For example, to steady engine RPM, hold **Alt + O**, tap **9** or **0** until the gauge is in range, then keep holding **Alt + O**. Existing key assignments take priority. In detected two-trigger minigames, the mouse buttons also raise pressure gradually while held and lower it on release.

**Aircraft** — With keyboard driving enabled, pilots use **W/S** for throttle, **Shift/Ctrl** for pitch, **Q/E** for yaw and **G** for landing gear. Throttle follows the forward and back bindings. Choose two non-conflicting pitch keys under **Vehicles & Aircraft** to keep those keys on throttle. If either direction has no usable key, forward and back control pitch instead.

- **Live hotkeys:** `F5` Force On-Foot toggle · `F6` cursor lock/unlock · `F7` First-Person View · `F8` cycle vehicle camera auto-center (`auto` 1.5 s / `off` / `on`) · `[` / `]` live AimSensitivity · `F9` performance HUD · `F3` hide or show the "Compiling pipelines" panel · `F10` settings & live Controls · `Alt+Enter` borderless fullscreen toggle.

### Post-Processing & Screen Effects

In **Settings → Graphics → Post-Processing & Screen Effects** (also in `settings.ini` and the in-game `F10` menu), you can toggle:

- **Motion Blur** (`motion_blur`) — camera and object motion blur.
- **Depth of Field** (`depth_of_field` / `LARP_DEPTH_OF_FIELD=0`) — *experimental*; disables depth-of-field blur so everything stays in focus.
- **Vignette** (`vignette` / `LARP_VIGNETTE=0`) — *experimental*; disables final-pass corner darkening (re-translates only the ~13 composite shaders on next launch).
- **Aim & Speed Vignette** (`aim_vignette` / `LARP_AIM_VIGNETTE=0`) — *experimental, build 1.0.2.1*; disables the extra dark vignette and exposure shift while aiming or driving fast.
- **Dark Screen Edges** (`dark_edges` / `LARP_DARK_EDGES=0`) — *experimental, partial*; disables the dark top/bottom/side screen gradients in both the composite and local-exposure grid.
- **Heat Haze** (`heat_haze` / `LARP_HEAT_HAZE=0`) — *experimental*; takes the built-in zero-heat-haze skip path in `PS_EarlyComposite_HeatHaze_*` and `CS_*ApplyDiffusionInScattering_HeatHaze`, removing heat shimmer distortion while keeping sky and atmospheric scattering intact.

All five shader/hook toggles default to **On** (leaving the title's look and full shader cache untouched until toggled off).

## Performance

These are **VODKA's** figures, kept from its README. Shiraz has not been benchmarked. Measured on an **RTX 3070 8 GB** + **Ryzen 5 7600 (6C/12T)**, Xbox Series S preset, **1920×1080**, **DLSS Quality (Preset K)**, **Hardware Ray Tracing ON**, **Native / Frame Generation OFF**, 8 subrender workers, warm caches:

### VODKA v0.4.0 vs LarpCity `v1.2.6-rc.2` (Back-to-Back Warm Runs, `-NoCardTimes`)

| Benchmark | **VODKA v0.4.0** | LarpCity `v1.2.6-rc.2` (`06c7b857`) | Gain |
| --- | ---: | ---: | ---: |
| **City — Median (120 s open world)** | **`30.4 fps`** (`33.0 ms`) | `25.4 fps` (`39.4 ms`) | **+19.7%** (`+5.0 fps` / `-6.4 ms`) |
| **City — Matched Draws (`8.4k–9.1k`)** | **`29.8 fps`** | `26.0 fps` | **+14.6%** (`+3.8 fps`) |
| **City — 1% Low (p99 frametime)** | **`23.4 fps`** (`42.8 ms`) | `20.4 fps` (`49.1 ms`) | **+14.7%** (`+3.0 fps`) |
| **City — CPU Frame Prep** | **`3.9 ms`** | `6.3 ms` | **-38.1%** (`-2.4 ms`) |
| **Prologue — Median (best of 2 `rc.2`)** | **`47.0 fps`** | `43.2 fps` | **+8.8%** (`+3.8 fps`) |
| **Prologue — 1% Low (p99 frametime)** | **`36.2 fps`** | `33.0 fps` | **+9.7%** (`+3.2 fps`) |
| **Prologue — Peak VRAM** | **`6,122 MB`** | `6,414 MB` | **-292 MB** |

### Deterministic Prologue Cutscene (Historical Progression, `-NoCardTimes`)

| Metric / Draw Band | Original `cnf` v2 (`ce75e9b`) | **VODKA v0.2.2** | **VODKA v0.3.0 (Fat LTO + PGO)** | Gain vs `cnf` v2 |
| --- | --- | --- | --- | --- |
| **Overall Median FPS** | `40.20 fps` (`25.60 ms`) | `49.70 fps` (`20.10 ms`) | **`49.70 fps`** (`20.10 ms`) | **+23.6%** (`-5.50 ms`) |
| **Overall Mean FPS** | `36.34 fps` | `45.59 fps` | **`47.11 fps`** | **+29.6%** |
| **500–2000 draws** (interior / close-ups) | `43.80 fps` (`23.90 ms`) | `52.50 fps` (`19.10 ms`) | **`55.20 fps`** (`18.10 ms`) | **+26.0%** (`-5.80 ms`) |
| **3000–4500 draws** (heavy outdoor / water) | `27.60 fps` (`36.20 ms`) | `35.90 fps` (`27.80 ms`) | **`38.60 fps`** | **+39.9%** |
| **4500–7000 draws** (peak complexity) | `31.50 fps` (`31.70 ms`) | `35.90 fps` (`27.80 ms`) | **`36.90 fps`** | **+17.1%** |
| **Time to World Entry** | `60.5 s` | `52.4 s` | **`42.4 s`** | **-29.9%** (`-18.1 s`) |
| **Peak VRAM** | `7511 MB` | `7428 MB` | **`6415 MB`** | **-1096 MB** |

### Apples-to-Apples Same-Path `v0.2.2` → `v0.3.0` Progression (`LARP_CARD_TIMES=1`, `-Fast`)

| Build (same binary path & warm cache) | Overall Median | Mean | 1% Low | CPU Prep Median | `500–2000` draws | `3000–4500` draws |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **VODKA v0.2.2** baseline | `38.70 fps` (`26.00 ms`) | `39.67 fps` | `25.40 fps` | `6.20 ms` | `49.50 fps` (`22.00 ms`) | `30.20 fps` |
| **VODKA v0.3.0 (Fat LTO + PGO)** | **`50.00 fps`** (`20.00 ms`) | **`47.14 fps`** | **`33.40 fps`** | **`3.00 ms`** | **`55.70 fps`** (`18.40 ms`) | **`37.60 fps`** |
| **Net `v0.3.0` Gain vs `v0.2.2`** | **+11.30 FPS (+29.2%)** | **+7.47 FPS** | **+8.00 FPS (+31.5%)** | **-3.20 ms (>2×)** | **+6.20 FPS (-3.60 ms)** | **+7.40 FPS (+24.5%)** |

### Open-World City Stress Test (`v0.3.0`, 15 s warmup + 120 s measurement, `-NoCardTimes`, 7000+ draws)

- **Overall:** **`33.00 fps` median** (`30.30 ms`), **`32.96 fps` mean**, **`48.4 s` world entry**, **`5867 MB` peak VRAM** (with NVIDIA DXCache trimmer reclaiming up to **~3.0 GB** of system RAM working set and `sendprep` gaining up to **1.29 ms/frame** of CPU/GPU overlap).
- **By draw band:** `3000–4500`: **`37.70 fps`** · `4500–7000`: **`33.10 fps`** · `7000+`: **`32.00 fps`** (`31.30 ms`).

In addition to Sprints 1–8 (which cut D3D12 command-list submissions from **152.5 to 78 lists/frame** and stripped >28,000 static DXIL instructions while keeping bit-exact unfused `SV_Position` invariance), `v0.3.0` adds Fat LTO + Prologue/City PGO (`x86-64-v3`), `RaytraceVBuffer` release-counter removal & `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` across 81 compute RT shaders, VRAM `LiveSlab` + `PREFER_FAST_TRACE` DXR acceleration, lock-free descriptor & region hot paths, 8 GB VRAM size-segregated heaps + `ownedslab` + `placeline`, split `sendprep` submissions, the complete **Gimzzy v3.0.0** audio-crackling and RAM/VRAM leak fix pack, and `larp-shader` exact mesh output counts & native f16/interp fixes. See the [changelog](CHANGELOG.md) for full details.

### Offline shader prewarming

To pre-translate shaders into the active `LARP_CACHE_DIR\shaders` cache before launching (also integrated into the GUI launcher):

```powershell
.\vodka.exe prepare-shaders 'F:\Games\Xbox Series Title' --pipelines
```

Choose **Settings → Advanced → Shader preparation**. **Full** is the launcher default. **Balanced** prepares compute shaders and graphics shaders used in previous draws. **Fast** translates shaders without preparing pipelines. On the command line, use `--prepare-mode full`, `--prepare-mode balanced` or `--prepare-mode fast`. The CLI defaults to Fast. The existing `--pipelines` flag selects Full and cannot be combined with `--prepare-mode`.

## Diagnosing long frames

For a repeatable GPU crash, enable **Settings → Advanced → GPU crash details** before launching again. This adds diagnostic overhead. Turn it off after collecting the log. Command-line users can set `LARP_D3D12_DRED=hw` for hardware breadcrumbs on supported devices.

Keep the shader cache when updating. The first launch can take longer while VODKA refreshes the pipeline manifest. It loads previously used pipelines and shadow casters while there is enough free RAM and Windows commit space.

The log reports frame intervals of 65 ms or more after startup. Search for `hitch: frame interval` and `DLSS frame generation: paused`. Times are in milliseconds. The preparation, wait and presentation counters can overlap, so adding them can overstate the delay.

Each hitch report shows the time and volume of data copied from the game's memory during preparation (`copies_ms`, `copies_mb`). `copyback_ms` measures time spent comparing and copying results back, and `copyback_mb` counts the data that changed. Both pairs measure activity between consecutive presents. Worker activity can cross frame boundaries, so compare several reports from the same view before attributing a slowdown to copying or streaming.

Optional environment variables for troubleshooting are listed below. Restart the game after changing one.

| Variable | Effect |
| --- | --- |
| `LARP_HITCH_MS=100` | Log frames of 100 ms or longer. Set to `0` to disable these reports. |
| `LARP_HOST_RAM_FLOOR_MB=768` | Skip new optional GPU copies when free system memory drops below 768 MiB. Off by default. Host copies may take more memory and run slower. |
| `LARP_THIN_PRIORITY=normal` | Restore the previous translator thread priority and Windows power policy. |
| `LARP_BG_ECORES=0` | Disable background efficiency-core placement on hybrid CPUs. |
| `LARP_IN_WORLD_PIPELINE_WORKERS=2` | Limit pipeline workers after startup to two, capped by the startup worker count. |
| `LARP_LAZY_PIPELINES=1` | Skip replay of the full pipeline list. Compute, bake, cull and previously used graphics pipelines still load at startup. Leave Lazy Pipeline Compilation off for the smoothest first visit to a scene. |
| `LARP_PIPELINE_BANNER=startup` | Show compilation progress only during startup. The launcher's hide option still takes precedence. |
| `LARP_KEEP_GRAPHICS_PIPELINES=base` | Keep extra base pipelines in RAM. `all` adds quad variants. Both can increase startup time and memory use. Extra retention stops below 4 GiB of physical or commit headroom. Leave unset for selective preloading. |
| `LARP_RR_PREWARM_SR=0` | Skip early creation of the fallback upscaler on high-memory GPUs. |
| `LARP_DLSS_KEEP_SR=0` | Release Super Resolution while Ray Reconstruction is active to conserve VRAM. A transition can take longer. |

Scheduling, pipeline retention and long-frame diagnostics incorporate work from [recompdev/Tequila v0.1.0](https://github.com/recompdev/tequila/tree/b1bafc74a939a183e36f98b175cb277c15a50b1f) under the GNU GPL.

## Build from source

Install Rust via rustup, Visual Studio Build Tools with the C++ x64 workload and Windows SDK, and an x64 DirectX Shader Compiler. This checkout specifies its Rust toolchain in `rust-toolchain.toml`. Set `DXC` to select a specific compiler. The launcher also needs Node.js 24, pnpm 11 and WebView2. Install NSIS for the Windows installer.

Run checks from the repository root in PowerShell. The launcher check installs the locked dependencies and builds the web UI before compiling the Tauri tests. These checks do not require game files.

```powershell
.\scripts\check.ps1                   # Runtime and launcher
.\scripts\check.ps1 -Scope Runtime    # Runtime only
.\scripts\check.ps1 -Scope Launcher   # Launcher only
.\scripts\tests\build-release.ps1     # Temporary packaging fixtures
```

Keep `shader-replace` beside `vodka.exe` when moving a build. If you use a custom Cargo target directory, build with that directory selected to stage the matching shaders. You can also point `LARP_SHADER_REPLACE` to an existing compiled shader folder.

Keep Cargo build outputs separate for each checkout. Sharing a target directory between checkouts can reuse stale binaries. Cargo's registry cache can still be shared. Replacement shaders compile with up to four DXC workers. Use `cargo build -j 1` to compile them serially.

To package a clean checkout, run the release script. For a local test build with uncommitted changes, pass `-AllowDirty`.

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

### Benchmarking from source

Benchmark mode is one environment variable read by the game itself (`vodka.exe`), so it works the same in a build from source, in the release zip and under any launcher: set `SHIRAZ_BENCHMARK=1` before the game starts. It needs nothing else: with it on, Quick start is off, hardware ray tracing stays on (any `SHIRAZ_FORCE_NO_RT` is ignored), translated loops have no cap and frame generation is off. Translated shaders change with it, so the first run with it rebuilds them once.

From a PowerShell window in the build's folder (a `play.ps1` can hold the same lines):

```powershell
$env:SHIRAZ_BENCHMARK = '1'
.\vodka.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-s
```

For a launcher that starts `vodka.exe` for you, such as Americas Launcher's custom runner, set it for your Windows user once, then close and reopen that launcher so it picks it up (`setx SHIRAZ_BENCHMARK 0` turns it off again):

```powershell
setx SHIRAZ_BENCHMARK 1
```

Shiraz's own launcher sets the variable itself from **Advanced → Benchmark mode**, so a `setx` value does not reach a game it starts.

What to look for in the log: a "Shiraz benchmark receipt" line at the first frame and every 15 seconds, with PASS or FAIL for G1 to G4 and frame generation, and the counters behind each. At a present the game waits for held GPU work by its own fences, with no time limit, and warns "G3 watchdog" in the log every 5 seconds while it waits; `SHIRAZ_BENCH_SETTLE_MS` sets a limit instead, and every present forced at it counts against G3. A card below DXR 1.1 (a GTX 1650, for one) fails G2, and the receipt says why. No receipt from a DXR 1.1 card has come back yet, so none of these gates has been seen passing on real hardware.

## Where the lighting comes from

Shiraz 1.6.0 merged VODKA 0.7.1 but kept Shiraz 1.5's lighting instead of VODKA 0.7.1's, and every version since keeps it. It is built from:

- **The no-RT path** (ideas and code from **AURA** and **Larp-Fall**, GPL-3.0): ray-traced programs run with every ray missing, an ambient estimate stands in for ray-traced indirect light indoors, and missed reflections are capped. Turned on by itself below DXR 1.1.
- **The galaxy HDR clamp** (`LARP_CLAMP_HDR`, from **clancy-larp** by **ka1qux**): stops eyes and glasses from showing a "galaxy" of bad values. On by default since 1.6.0 (launcher toggle).
- **Zeroed discarded textures** (`SHIRAZ_ZERO_DISCARDED`, from **LarpCity larp** `3f516a15`, GPL-3.0): textures the game throws away start as zeros, as on the console. On by default.
- **The brightness slider** (F10 → Picture → Brightness, the idea from **LarpCity larp**'s `LARP_EXPOSURE`; Shiraz's own shader): off (0 EV) by default, for rooms that look too dark.

## Where Shiraz comes from

Shiraz is a fork of [VODKA](https://github.com/skuza-oss/vodka) by **skuza**, branched at v0.5.5 (`8c65543`) and brought up to v0.7.4 (`18b1fcf`, in Shiraz 1.7.0). VODKA does the heavy lifting: the Xbox Series compatibility layer, shader translation, pipeline caching, memory management, controls, launcher and most of the performance work. Shiraz keeps all of that and changes the parts listed above.

Shiraz also borrows from:

- **Veshiru** (2archiver): the frame pacer behind the frame generation guard, and the optical flow generator.
- **AURA** and **Larp-Fall**: the ideas behind the miss-everything ray path, the ambient estimate and the reflection cap.
- **Darner** (TrustNo1, GPL-3.0): Xbox trigger rumble through Windows.Gaming.Input (launcher: **Controls → Xbox Controller → Accurate Xbox Vibration**, off by default since 1.7.2), ported directly in 1.7.0, and smaller streaming budgets on 4 GB cards.
- **DittoSR** (Vancete, MIT): an experimental frame generator.
- **AMD** (FidelityFX / FSR 3.1, MIT) and **Intel** (XeSS 3.0.2), shipped with their licences.

Through VODKA, Shiraz also carries code and work from **VIctory** (Marvisak and contributors, the original layer), **XCL** (ivall), **Darner** (TrustNo1), **larp (CNF build)**, **Community Enhanced larp** (gamingwithhomie), **VI-Ultrawide** (outcome), **Universal MFG-Unlocker** (dashdogy), **OceanDrive** (SpaYco), **larpcity/larp**, **GIMZZY**, **DropItLikeItsHot** (RicerBoy), **MiniXS** (Androtim) and **Boxon** (CaullenOmdahl). Their own notices stay with their code.

## Licence

Shiraz is licensed under **GPL-3.0-or-later**, like VODKA. See [LICENSE](LICENSE). Every binary release is published alongside its complete source on this repository, including build scripts, shader sources and launcher sources, as [GPLv3 section 6](https://www.gnu.org/licenses/gpl-3.0.html#section6) asks. Third-party code keeps its upstream licence.
