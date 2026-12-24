# Shiraz

**Shiraz is a PC runner for the Xbox Series version of the game, built for the laptops the other builds leave behind:** a GTX 1650 with 4 GB and no ray tracing, a game kept on a hard disk, and 32 GB of RAM.

Every default, fix and port in Shiraz is chosen for that kind of machine. Shiraz began as a fork of [VODKA](https://github.com/skuza-oss/vodka) and still runs on VODKA's engine. Since then it has grown its own lighting path for cards without ray tracing, its own streaming and memory work for hard disks and 4 GB cards, its own phone screen fix, its own folders and update channel, and fixes ported whole from more than a dozen other builds, each weighed against real GTX 1650 logs before it goes in.

> **Status:** Shiraz is played and tested on one machine, a GTX 1650 4 GB laptop with an i7-10750H, 32 GB of RAM and the game on a hard disk. The [changelog](CHANGELOG.md) says for each change whether it has been seen working in the game or only built and tested on GitHub's Windows runner. AMD, Intel and RTX cards are untested with Shiraz. Report what you see, good or bad.

**Discord:** the [Shiraz Discord](https://discord.gg/NAdKw7r7Dm) is the place for questions, logs and reports.

**This repository and its release zip contain no game files, game code, game assets, saves or caches.** Supply your own copy of the game. Shiraz is independent of the game's developer and publisher.

## What Shiraz does differently

### Lighting for cards without ray tracing

The GTX 1650 has no DXR. Below DXR tier 1.1, Shiraz turns on its own lighting path by itself, and the lighting has stayed the same since Shiraz 1.6:

- **Ray-traced programs still run**, with every ray missing, so the passes that read them get sane values instead of black or white screens, dark rooms and "galaxy" eyes (ideas and code from AURA and Larp-Fall).
- **An indoor light estimate** (`LARP_RDNA1_AMBIENT`, 0.85, times `SHIRAZ_INDOOR_LIGHT`, 1.08) stands in for the light ray tracing would have added, so interiors aren't near black.
- **A reflection cap** for missed rays, so shiny surfaces don't pick up garbage.
- **The galaxy clamp** (`LARP_CLAMP_HDR`, from clancy-larp) for eyes and glass, always on (no launcher toggle since 3.2).
- **Discarded textures start as zeros**, as on the console (`SHIRAZ_ZERO_DISCARDED`, from LarpCity).
- **A brightness slider** in F10 → Picture, off by default, for rooms that look too dark.
- **Pad trigger feel** in F10 → Controls: LT sensitivity, RT sensitivity and a trigger deadzone, for pads whose triggers go to full with a light touch. 100% and 0% are the pad as it reads.

`SHIRAZ_NO_RT_DEFAULTS=0` turns the automatic ones off, and any variable you set yourself wins.

### The phone screen

The game draws the phone, TVs and shop screens with one program that follows the scene's exposure, so the phone was hard to read in daylight. Shiraz gives the phone its own brightness: brighter in daylight (PascalVODKA's screen cap, 1.9.7) and brighter in lit rooms, shops and at night (Shiraz's own, 1.9.8 and 2.0). Since 2.0 the phone's own screen is ready from the first open, not built while you wait. TVs and shop screens keep their own look. `SHIRAZ_PHONE_SCREEN=0` turns Shiraz's part off.

### Made for a hard disk and a 4 GB card

- **Hard disk streaming** (1.9): Shiraz checks whether the game's drive is a hard disk and, if so, adds up to four more read workers so more reads are in flight. On an SSD they stay parked.
- **Reads that need no disk skip the queue** (2.0): a texture already held in memory or in Shiraz's cache no longer waits behind hard disk reads.
- **More streaming room on 4 GB cards**: half the card's budget goes to the game's streaming instead of a third, and the map, phone and menus keep their full streaming memory (from Darner).
- **No pointless texture moves** (1.8.2): Shiraz stops shuffling textures between card heaps when it frees nothing.
- **Card memory priorities** (1.9.7) tell Windows which of Shiraz's memory to keep on the card.
- **No long freezes for a new pipeline** in the world (1.8.1): a draw waits at most a second, then catches up a moment later.
- **Quick start**, on by default: the loading screen waits up to 30 seconds for shaders, then you're in the world while the rest build in the background.

### Fixes for what testers saw

- **Focus slow-motion blocks** (1.8.1), always fixed (the launcher toggle from 1.9 is gone since 3.2).
- **Shadow flicker**: the sun shadow tile fix from LarpCity (1.9.6), and shadow tile lists read as integers from clancy-larp (1.9.8). Since 1.9.8 the flicker hasn't been seen on the test laptop.
- **Character faces** (1.9.5, VODKA PR #2810).
- **Hair that changes colour as the light moves** (2.0): backlit hair goes to the sun's raster hair shadows instead of glowing through (from funk-larp and larp-frontier), and hair shadow masks run per wave on NVIDIA (VODKA PR #1850 via Tequila).
- **Roads and ground at a distance** (2.0): the game's anisotropic filtering is raised to at least 16x (from clancy-larp, after VIctory Bogdy).
- **Rain** (2.0): VODKA's free-roam rain fix is on by default, and in story missions and cutscenes rainy weather now rains too instead of only wetting the roads.
- **HUD placement** beside the F9 counter (1.9.0, QuickWick1's VODKA PR #3337), off by default.
- **The Shiraz version at the top of every log** (1.9.7), so any log can be matched to its build.

### Frame generation without an RTX card

Shiraz has **no DLSS at all**, and never shows DLSS prompts on cards that can't run it. Its frame generators all run without an RTX card:

| `frame_generator` | What it is | Needs |
| --- | --- | --- |
| `flow` | Optical flow, from Veshiru. Works from the pictures alone. | Nothing |
| `fsr` | AMD FSR 3.1 frame generation | Ships in the zip |
| `ditto` | DittoSR (Vancete, MIT). Experimental; 2x has run without a crash on a 1650. | Ships in the zip |
| `xess` | Intel XeSS 3.0.2 | Ships in the zip; untested on a 1650 |

Set `frame_generation` to `2x`, `3x` or `4x`. One guard, from Veshiru's frame pacer, keeps generated frames out across hitches and below `LARP_FG_MIN_FPS` real frames (25 on cards without DXR 1.1).

### Its own home

- **Separate folders.** Shiraz keeps its settings, saves and caches in `%LOCALAPPDATA%\Shiraz`, apart from VODKA's and larp's, and leaves theirs alone. `SHIRAZ_IMPORT_LARP_SAVES=1` copies larp saves in once.
- **Its own updates.** The launcher checks only [2archiver/Shiraz releases](https://github.com/2archiver/Shiraz/releases), verifies each zip's hash and never pulls a VODKA build. **Settings → Game & Paths → Previous versions** goes back to an older Shiraz release and keeps your saves and caches.
- **Checked against many builds.** Before each release Shiraz looks through VODKA, Darner, LarpCity, clancy-larp, funk-larp, Tequila, larp-more-better, DarlingLucia and others for fixes worth porting whole. The list, and what was taken from each, is in [UPSTREAMS.md](UPSTREAMS.md).

The program files are still named `vodka.exe` and `vodka-launcher.exe`.

## Getting started

1. Download `shiraz-win64.zip` and `SHA256SUMS.txt` from the latest [release](https://github.com/2archiver/Shiraz/releases). Check the hash with `Get-FileHash -Algorithm SHA256 .\shiraz-win64.zip`.
2. Extract the zip to a writable folder outside your game folder.
3. Open `vodka-launcher.exe` (keep it beside `vodka.exe`). Point it at your game folder, install the Direct3D 12 Agility SDK and SDL3 under **Runtimes**, run **PC Setup** once, then press **Play**.

The launcher needs Microsoft Edge WebView2. The `vodka.exe` command line works without it.

### Suggested settings for a GTX 1650 laptop

Starting points, not measured results:

- Leave hardware ray tracing off. Shiraz's own lighting takes its place.
- Pick `flow`, `fsr` or `ditto` as the frame generator. If one smears in fast scenes, try another before turning it off.
- On a laptop with two GPUs, make sure `vodka.exe` runs on the GTX 1650, not the integrated graphics. **PC Setup** checks this.

### Command line

```powershell
.\scripts\get-runtimes.ps1 -Components D3D12,SDL3
.\vodka.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-s
```

`.\vodka.exe config` shows the data and cache folders (`SHIRAZ_DATA_DIR` and `SHIRAZ_CACHE_DIR` move them). `.\vodka.exe prepare-shaders 'F:\Games\Xbox Series Title' --pipelines` translates shaders before the first launch; **Settings → Advanced → Shader preparation** does the same from the launcher.

## Requirements

- Windows 10 or 11 x64 and an x86-64-v3 CPU (AVX2).
- A Direct3D 12 GPU and driver with Shader Model 6.6, Resource Binding Tier 3 and 32-lane waves. Shiraz is tuned for the GTX 1650; other cards may work.
- The Direct3D 12 Agility SDK 1.620.2 beside `vodka.exe` (the launcher installs it).

## Shiraz's own switches

| Setting or variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_NO_RT_DEFAULTS` | on below DXR 1.1 | `0` turns off Shiraz's lighting defaults for cards without ray tracing. |
| `LARP_SOFT_RT`, `LARP_SOFT_RT_MISS` | `1` below DXR 1.1 | Run ray-traced programs with every ray missing. |
| `LARP_RDNA1_AMBIENT` | `0.85` below DXR 1.1 | Strength of the indoor light estimate. |
| `SHIRAZ_INDOOR_LIGHT` | 1.08 | Multiplies that strength (a little more light indoors); `1` is the 2.1 look. |
| `SHIRAZ_GI_BOUND` | 2.5 | How far the game's own probe light may go over the indoor light estimate; `4` is the 2.1 bound. |
| `SHIRAZ_AMBIENT_DETAIL` | 1 | A little more shape in the indoor light estimate; `0` is the 2.1 look. |
| `SHIRAZ_ALIAS_LATE_VIEWS` | on | `0` stops clearing the views of render targets let go of after a mode change (2.1 behaviour). |
| `SHIRAZ_XESS_SHARPEN` | on | `0` leaves XeSS's picture unsharpened (2.2); on, it gets the same RCAS strength FSR uses. |
| `SHIRAZ_GAME_SPEED_LOG` | on | `0` drops the log's 30-second "game speed" line (game time against real time; read only). |
| `SHIRAZ_RAIN_STRENGTH` (F10 → Untested → Rain strength) | 100% | `150`, `200`, `300` or `500`: times the weather's own rain amount when the rain fix makes rain fall, capped at full rain. |
| `SHIRAZ_RAIN_IN_MISSIONS` | on | `0` leaves falling rain to the game in missions and cutscenes (2.3). |
| `LARP_CLAMP_HDR` | always on | The galaxy clamp for eyes and glass (no launcher toggle since 3.2). |
| `SHIRAZ_PHONE_SCREEN` | on | `0` leaves the phone screen as 1.9.7 had it. |
| `LARP_SHADOW_UINT` | on | `0` reads the shadow tile lists as before 1.9.8. |
| `LARP_HARD_DISK_READS` | on | `0` turns off the extra read workers on a hard disk. |
| `SHIRAZ_QUICK_READS` | on | `0` sends reads that need no disk through the normal queue, as before 2.0. |
| `SHIRAZ_CPU_THREADS` | on | Every 30 s the log names the busiest threads; `0` leaves the line out. |
| `SHIRAZ_ALIAS_SYNC` | on | A texture the game takes into use from the shared alias pool waits for the work before it (a likely cause of shadow flicker); `0` turns it off. |
| `SHIRAZ_FG_RESET_KEPT` | on | At a camera cut, frame generation shows the game's own picture instead of an in-between one that may still hold the old shot; `0` turns it off. |
| `SHIRAZ_PHOTO_LAYOUT` | on | Phone camera photos are read at the copy's real row spacing (from clancy-larp); `0` turns it off. |
| `LARP_THIN_TRACE_MS` | 200 | A wait this long (ms) for the command-list threads writes its timeline to the log; `0` turns it off. |
| `SHIRAZ_DISK_ORDER` | on | On a hard drive, reads are taken in the order they sit on the disk (oldest never waits past 1.5 s); `0` turns it off. |
| `SHIRAZ_READ_MERGE` | on | On a hard drive, waiting reads close together in one file are read from the disk in one go; `0` reads each alone. |
| `LARP_EXPOSURE_WAIT` | on | A wait before the game's exposure sums, against a white picture; `0` turns it off. |
| `LARP_HAIR_TILE_SHADOWS` | on | `off` lets backlit hair glow as the game draws it at RT Low. |
| `LARP_GEOMETRY_CHUNK_MB` | 0.25 on cards with little memory (from 3.1; 1 in 2.7 to 3.0), else 4 | `0.25`, `0.5`, `1`, `2` or `4`: the MB of each streamed geometry chunk (`1` is 3.0, `4` is as before 2.4). |
| `LARP_CUBE_ARRAYS` | on | `0` reads distant streetlamp light profiles as 2D arrays again, as before 2.4. |
| `LARP_SUN_TILE_PACK` | on | `0` leaves the sun shadow tile packing as before 2.4. |
| `LARP_LOCAL_WAVE_BODY` | on | `0` runs the hair shadow masks' checks across both waves, as before 2.0. |
| `LARP_ANISOTROPY` | `16` | Least anisotropic filtering for the game's samplers (`2` to `16`); `title` keeps the game's own. |
| Rain Fix (launcher) | on | VODKA's free-roam rain fix; on by default since 2.0. |
| `SHIRAZ_COMPACT_BACKOFF` | on | `0` moves textures between card heaps as 1.8.1 did. |
| `SHIRAZ_QUICK_START` (Advanced → Quick Start) | 30 s | How long the loading screen waits for shaders (`5` to `3600`). |
| `SHIRAZ_LATE_PIPELINE_WAIT_MS` | 1000 | How long a draw in the world waits for a new pipeline (`0` waits however long). |
| `SHIRAZ_FORCE_NO_RT` (Advanced → Hardware ray tracing) | off | Use Shiraz's no-RT lighting even on a DXR 1.1 card. |
| `LARP_FG_MIN_FPS` | `25` below DXR 1.1 | Real frame rate under which frame generation steps aside. |
| `SHIRAZ_CUTSCENE_DETAIL` | on | In cutscenes the game's own draw distance and vehicle detail, whatever the draw distance or Max FPS asks. `0` keeps the chosen ones. |
| `SHIRAZ_NOPOOL_LINE` | on | A log line beside the card memory summary naming what the card holds outside the pools: XeSS runtimes (measured at their start), descriptor and query heaps, pipelines, and what is left unnamed (from Tequila). `0` turns it off. |
| `LARP_DSTORAGE_BARRIER_PRIO` | on | Streaming reads drain oldest first, a polled synchronous read goes first (VODKA 0.9.1). `0` restores the old order. |
| `LARP_TEXEVENTS_DEFER_BLOCKED` | on | A texture whose data is not in place yet holds only reads of its own address (VODKA #2796). `0` keeps the old reader. |
| `SHIRAZ_MAX_FPS` (Advanced → Max FPS) | off | The game's own lower settings for draw distance, people, cars, render size, shadows, fog and particles; cutscenes keep the game's own draw distance. Changes the picture; lighting, focus fix and phone stay. Took the place of 2.9's Keep 10 fps. |
| `SHIRAZ_RRB` (Advanced → Reverse ReBAR) | off | Near the card's budget, textures, copies and then geometry go in the PC's memory (from Darner). |
| `SHIRAZ_UPLOAD_CHANGED` | on | Buffers send only the pages that changed; `0` sends them whole. |
| `SHIRAZ_BENCHMARK` (Advanced → Benchmark mode) | off | For testers on DXR cards who send runs to activity.wtf. See [Benchmarking](#benchmarking). |

The rest (`settings.ini` keys, the F9 counter, the F10 menu, keyboard and mouse controls, mods, ultrawide and 16:10, screen-effect toggles) works as in VODKA. [CHANGELOG.md](CHANGELOG.md) lists each version's switches.

## Build from source

Install Rust via rustup (the toolchain is pinned in `rust-toolchain.toml`), Visual Studio Build Tools with the C++ x64 workload and Windows SDK, and an x64 DirectX Shader Compiler that accepts `-HV 2021` (set `DXC` to choose one). The launcher also needs Node.js 24, pnpm 11 and WebView2.

```powershell
.\scripts\check.ps1                   # Runtime and launcher checks
.\scripts\build-release.ps1           # dist\shiraz-win64.zip and SHA256SUMS.txt
```

The release script fetches FSR and XeSS and checks them against pinned hashes. Keep `shader-replace` beside `vodka.exe` when moving a build. Releases are built by the **Release** workflow on GitHub Actions, with the full source published alongside.

### With Americas Launcher

[Americas Launcher](https://github.com/isaac-btw/AmericasLauncher) (checked against v3.0.6) can build Shiraz as a custom runner: paste `https://github.com/2archiver/Shiraz` under **Settings > Custom Runners**, pick it on **Launch** and press **Install / Update**. Custom runners have no Runtime page, so fetch the runtime files once in the runner's source folder:

```powershell
.\scripts\get-runtimes.ps1 -Destination target\release -Components D3D12,SDL3,FSR,XeSS
```

### Benchmarking

Benchmark mode is for testers with DXR cards. Set `SHIRAZ_BENCHMARK=1` before the game starts (Shiraz's own launcher sets it from **Advanced → Benchmark mode**). It waits for every shader, keeps hardware ray tracing on, turns frame generation off and writes a "Shiraz benchmark receipt" with PASS or FAIL per gate to the log every 15 seconds. A card below DXR 1.1, such as the GTX 1650, fails the ray tracing gate and the receipt says why. No receipt from a DXR 1.1 card has come back yet.

## Credits

Shiraz is built on **[VODKA](https://github.com/skuza-oss/vodka) by skuza**: branched at v0.5.5, carrying VODKA up to v0.7.4 in full, plus chosen fixes from v0.7.6 and v0.7.7. VODKA does the heavy lifting: the Xbox Series compatibility layer, shader translation, pipeline caching, memory management, controls and the launcher.

Code ported into Shiraz, each named with its commit in the changelog:

- **Darner** (TrustNo1, Khaled Abbas): long-play and water fixes, streaming memory for the map, phone and menus on 4 GB cards, Xbox trigger rumble.
- **LarpCity larp**: the sun shadow tile fix, zeroed discarded textures.
- **clancy-larp** (ka1qux): the galaxy clamp, shadow tile lists as integers, the anisotropy floor (after **VIctory Bogdy** by ByBogdy).
- **PascalVODKA** (CheatoOfficial; hofnim, Ausbloke): the phone screen cap.
- **funk-larp** (funkyraptorzz): the hair shadow tile fix, from **larp-frontier** (CuddlyBlanket), and the weather fix guard.
- **Tequila** (recompdev; nerofrizzy), **larp-more-better** and **VODKA PR #1850** (motixo): hair shadow masks, tree tessellation.
- **VODKA PR #3337** (QuickWick1): HUD placement.
- **AURA** and **Larp-Fall**: the ideas behind the no-RT lighting path.
- **Veshiru** (2archiver): the optical flow frame generator and frame pacer.
- **DittoSR** (Vancete, MIT), **AMD FidelityFX / FSR 3.1** (MIT) and **Intel XeSS 3.0.2**, shipped with their licences.

Through VODKA, Shiraz also carries work from **VIctory** (Marvisak and contributors), **XCL** (ivall), **larp (CNF)**, **Community Enhanced larp** (gamingwithhomie), **VI-Ultrawide** (outcome), **Universal MFG-Unlocker** (dashdogy), **OceanDrive** (SpaYco), **GIMZZY**, **DropItLikeItsHot** (RicerBoy), **MiniXS** (Androtim) and **Boxon** (CaullenOmdahl). Their notices stay with their code.

## Licence

Shiraz is licensed under **GPL-3.0-or-later**, like VODKA. See [LICENSE](LICENSE). Every release is published with its complete source in this repository, including build scripts, shader sources and launcher sources, as [GPLv3 section 6](https://www.gnu.org/licenses/gpl-3.0.html#section6) asks. Third-party code keeps its own licence and notices.
