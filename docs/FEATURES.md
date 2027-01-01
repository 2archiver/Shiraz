# How Shiraz works

This page explains what Shiraz does differently and why. You don't need it to play. The [README](../README.md) covers setup, and [SWITCHES.md](SWITCHES.md) lists every setting named here.

**On this page:** [Lighting](#lighting-without-ray-tracing) · [Phone](#the-phone-screen) · [Hard disk and 4 GB cards](#hard-disks-and-4-gb-cards) · [Picture fixes](#picture-fixes) · [Controller](#controller) · [Frame generation](#frame-generation-without-an-rtx-card) · [Folders and updates](#folders-and-updates) · [Command line](#command-line)

The [changelog](../CHANGELOG.md) says, for each change, whether it has been seen working in the game or only built and tested on GitHub.

## Lighting without ray tracing

The GTX 1650 has no DXR, Windows' ray tracing. On any card below DXR 1.1, Shiraz turns on its own lighting by itself:

- **Ray-traced programs still run**, with every ray missing. What reads them gets sane values instead of black or white screens, dark rooms and "galaxy" eyes. The ideas and code come from AURA and Larp-Fall.
- **An indoor light estimate** stands in for the light ray tracing would have added.
- **A reflection cap** keeps shiny surfaces from picking up garbage.
- **The galaxy fix**, from clancy-larp, keeps eyes and glass right. It is always on.
- **Reused textures start clean**, as on the console. This comes from LarpCity.

Two more settings are off by default, both in **F10 → Picture**:

- **Brightness (EV)** makes the scene lighter or darker, for rooms that look too dark.

`SHIRAZ_NO_RT_DEFAULTS=0` turns the automatic light estimate and missing rays off.

## The phone screen

The game draws the phone, TVs and shop screens with one program that follows the scene's exposure, so the phone was hard to read in daylight. Shiraz gives the phone its own brightness, in daylight (from PascalVODKA) and in lit rooms, shops and at night (its own). The phone's screen is also ready from the first open, instead of being built while you wait. TVs and shop screens keep their own look.

## Hard disks and 4 GB cards

- **More reads at once.** If the game is on a hard disk, Shiraz adds up to four more read workers. On an SSD they stay parked.
- **Reads that need no disk skip the queue.** A texture already in memory doesn't wait behind hard disk reads.
- **More room for streaming.** Half of a 4 GB card's budget goes to the game's streaming instead of a third. The map, phone and menus keep their full streaming memory (from Darner).
- **No pointless moves.** Shiraz stops shuffling textures around video memory when it frees nothing.
- **Memory priorities** tell Windows which memory to keep on the card.
- **No long freezes for a new shader.** Something in the world waits a quarter of a second at most, then catches up a moment later.
- **Quick Start, off unless you want it.** The loading screen waits for every shader, and shows how many are left and for about how long. With Quick Start it waits 30 seconds at most, and the rest build in the background.

## Picture fixes

- **Focus slow motion:** the blocks that showed up in it are fixed. The fix is always on.
- **Shadow flicker:** fixes from LarpCity and clancy-larp. It hasn't been seen on the test laptop since 1.9.8.
- **Character faces:** a fix from VODKA PR #2810.
- **Hair that changes colour as the light moves:** fixes from funk-larp, larp-frontier, and VODKA PR #1850 through Tequila.
- **Roads and ground at a distance:** anisotropic filtering is raised to at least 16x (from clancy-larp, after VIctory Bogdy).
- **Rain:** VODKA's free-roam rain fix is on by default, and Shiraz carries falling rain into missions and cutscenes too. Falling drops are still hard to see on a GTX 1650.
- **HUD placement:** an option to move the game's top-left stats clear of the F9 counter (QuickWick1's VODKA PR #3337). Off by default.

## Controller

**F10 → Controls** has LT sensitivity, RT sensitivity and a trigger deadzone, for pads whose triggers go to full with a light touch. 100% and 0% leave the pad as it is.

## Frame generation without an RTX card

Shiraz has **no DLSS at all**, and never shows DLSS prompts. None of its frame generators needs an RTX card, and all of them ship in the zip.

| Name | `frame_generator` | How much | Needs FSR or XeSS upscaling |
| --- | --- | --- | --- |
| Optical flow, from Veshiru | `flow` | 2x to 4x | No |
| AMD FSR 3.1 | `fsr` | 2x | Yes |
| DittoSR (experimental) | `ditto` | 2x | Yes |
| Intel XeSS 3.0.2 | `xess` | 2x, or up to 4x on Intel Arc | Yes |

You can turn frame generation on and off while you play. Changing to or from XeSS needs a restart.

A guard from Veshiru's frame pacer leaves generated frames out during hitches. On cards without DXR 1.1 it also steps aside below 25 real frames a second.

## Folders and updates

- **Its own folders.** Settings, saves and caches are in `%LOCALAPPDATA%\Shiraz`, apart from VODKA's and larp's. `SHIRAZ_IMPORT_LARP_SAVES=1` copies larp saves in once.
- **Its own updates.** The launcher checks only [Shiraz's releases](https://github.com/2archiver/Shiraz/releases) and verifies each download.
- **Its version in every log**, at the top, so a log can be matched to its build.

The rest works as it did in VODKA: `settings.ini`, the F9 counter, the F10 menu, keyboard and mouse controls, mods, ultrawide and 16:10, and the screen effect settings.

## Command line

`vodka.exe` also works without the launcher, and without WebView2:

```powershell
.\scripts\get-runtimes.ps1 -Components D3D12,SDL3
.\vodka.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-s
```

- `.\vodka.exe config` shows the data and cache folders. `SHIRAZ_DATA_DIR` and `SHIRAZ_CACHE_DIR` move them.
- `.\vodka.exe prepare-shaders 'F:\Games\Xbox Series Title' --pipelines` prepares shaders before the first start. **Settings → Advanced → Shader preparation** sets how much the launcher prepares.
