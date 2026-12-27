# Shiraz

**Shiraz lets you play the Xbox Series version of the game on a Windows PC, and it's made for older laptops.** Every default is picked for a GTX 1650 with 4 GB of memory, no ray tracing, and a game kept on a hard disk.

[**Download**](https://github.com/2archiver/Shiraz/releases/latest) · [Discord](https://discord.gg/NAdKw7r7Dm) · [Changelog](https://github.com/2archiver/Shiraz/blob/main/CHANGELOG.md) · [All switches](https://github.com/2archiver/Shiraz/blob/main/docs/SWITCHES.md)

> **You need your own copy of the game.** Nothing here contains game files, game code, saves or caches. Shiraz is independent of the game's developer and publisher.

## What you need

- Windows 10 or 11, 64-bit.
- A processor with AVX2 (x86-64-v3).
- A Direct3D 12 graphics card with Shader Model 6.6, Resource Binding Tier 3, Tiled Resources Tier 2, mesh shaders and enhanced barriers, for the native renderer. The GTX 1650 has all of them. On a card without them the launcher says why and starts nothing; Shiraz 3.5 is the last version with the older renderer.
- Microsoft Edge WebView2, for the launcher. Most Windows PCs already have it.

Shiraz is tested on one PC: a GTX 1650 4 GB laptop with an i7-10750H and 32 GB of RAM. AMD, Intel and RTX cards may work but are untested.

## Get started

1. Download `shiraz-win64.zip` from the [latest release](https://github.com/2archiver/Shiraz/releases/latest).
2. Extract the whole zip to a new folder, outside your game folder.
3. Open `vodka-launcher.exe`. The program files keep their old VODKA names.
4. Choose your game folder.
5. Open **Runtimes** and install the Direct3D 12 Agility SDK and SDL3.
6. Open **PC Setup** once and follow what it suggests.
7. Press **Play**.

The first start takes the longest. Shiraz makes every shader of your game into programs for your card once, with its progress in the launcher, and then the game prepares its pipelines before play in a window of its own. Closing it partway is safe: the next start goes on where it stopped.

Shiraz copies your saves and in-game settings from 3.5 into the native renderer's folder on that first start. The originals stay as they are.

To check your download, run `Get-FileHash -Algorithm SHA256 .\shiraz-win64.zip` in PowerShell and compare the result with `SHA256SUMS.txt` from the release.

## Suggested settings for a GTX 1650

These are starting points, not measured results.

- **Console profile:** Series S. It uses less video memory.
- **Two graphics chips:** make sure Shiraz runs on the GTX 1650. **PC Setup** checks this.

Press **F10** or **F1** in the game to change picture and controller settings.

## What Shiraz does

- **Draws natively.** The game's own program is made into a Windows program on your PC and draws straight through Direct3D 12, with Shiraz's own build of Darner's native renderer.
- **Is set up for 4 GB of video memory** and a game kept on a hard disk.
- **Generates frames without an RTX card.**
- **Keeps to itself.** Settings, saves and caches live in `%LOCALAPPDATA%\Shiraz`, and updates come only from this page.

[What is Shiraz's own and what came from where](https://github.com/2archiver/Shiraz/blob/main/docs/OWN_AND_PORTED.md) has the details.

## Help and feedback

Ask on the [Shiraz Discord](https://discord.gg/NAdKw7r7Dm) or [open an issue](https://github.com/2archiver/Shiraz/issues/new/choose). Say which Shiraz version and graphics card you have, and attach the log from the same session.

If an update causes trouble, **Settings → Game & Paths → Previous versions** takes you back to an older one and keeps your saves.

On Shiraz 3.0 or older? Those launchers can't see 3.5 and later, so download 3.5 from the releases page by hand once; from 3.1 on, updates come in the launcher as usual.

## Benchmark mode

Benchmark mode is for testers with ray tracing (DXR 1.1) cards who send runs to activity.wtf. It is off for normal play, and it loads and plays slower.

**Turn it on:** use **Settings → Advanced → Testing & troubleshooting → Benchmark mode**. With another launcher or your own build, set `SHIRAZ_BENCHMARK=1` before the game starts.

**What it does:**

- locks the run to a Series S or Series X preset, whichever console you pick
- waits for every shader, and skips or cuts nothing to save time
- keeps hardware ray tracing on and frame generation off
- ignores your picture settings, memory budgets and mods until you turn it off
- writes a "Shiraz benchmark receipt" to the log every 15 seconds, with a line for each of the reviewers' gates, G0 to G6

A card below DXR 1.1, such as the GTX 1650, gets N/A-CARD on the ray tracing gate, which isn't a pass. No receipt from a DXR 1.1 card has come back yet. [Benchmark mode in full](https://github.com/2archiver/Shiraz/blob/main/docs/BENCHMARK.md) has the presets, what each gate counts and which runs to send.

## Shiraz's own switches

Shiraz has extra switches for testing and fine-tuning. Most people never need them. They're all in **[docs/SWITCHES.md](https://github.com/2archiver/Shiraz/blob/main/docs/SWITCHES.md)**, grouped by subject, with their defaults.

## Build from source

You need Rust, the Visual Studio Build Tools, the DirectX Shader Compiler, Node.js 24 and pnpm 11. Then run:

```powershell
.\scripts\check.ps1            # Check the runtime and launcher
.\scripts\build-release.ps1    # Make dist\shiraz-win64.zip
```

[Building Shiraz](https://github.com/2archiver/Shiraz/blob/main/docs/BUILDING.md) covers the setup in full, and using Shiraz with Americas Launcher.

## Credits and licence

Shiraz's native renderer is built on **Darner**'s (TrustNo1 and Darner's contributors), whose first form is **Hustler** by CoinTosser. Its launcher, and its older renderer up to 3.5, are built on **VODKA** by skuza: the Xbox compatibility layer, shader translation, controls and the launcher. It also carries work from LarpCity, clancy-larp, PascalVODKA, funk-larp, Tequila, Veshiru, AMD, Intel and many others. The [full credits](https://github.com/2archiver/Shiraz/blob/main/docs/CREDITS.md) name everyone, and [UPSTREAMS.md](https://github.com/2archiver/Shiraz/blob/main/UPSTREAMS.md) lists what came from where.

Shiraz is free software under **GPL-3.0-or-later**, like VODKA. See [LICENSE](LICENSE). The complete source of every release is in this repository, as [section 6 of the GPL](https://www.gnu.org/licenses/gpl-3.0.html#section6) asks. Third-party code keeps its own licence and notices.
