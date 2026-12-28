# Benchmark mode

Benchmark mode is for testers who send runs to activity.wtf, whose reviewers check a build against seven gates, G0 to G6. It is off by default, and with it off nothing on this page applies.

Normal play would not pass those gates, and it isn't meant to. It starts before every shader is ready, limits some waits and follows your settings, because that plays better on a small card.

Since 3.7 Shiraz has one renderer, the native one (`shiraz-game.exe`). `vodka.exe` only opens the launcher.

## The two presets

Benchmark mode locks the run to the preset of the console you pick (**Settings → Console** in the launcher, or `--console series-s` / `--console series-x`).

| | Series S | Series X |
| --- | --- | --- |
| Output | 1920x1080 | 3840x2160 |
| Upscaler | AMD FSR from 1280x720 | The game's own |
| Frame generation, sharpening, HDR | off | off |
| Everything else | The game's own | The game's own |

On a Series S the game upscales with a console version of FSR that can't run on a PC. AMD's PC version takes its place, at the same sizes.

Leave any display options in the game's own menu at their defaults, since Shiraz can't lock those.

## The receipt

With Benchmark mode on, the launcher starts `shiraz-game.exe` with `SHIRAZ_BENCHMARK=1`, `SHIRAZ_VERSION` and the preset as `DARNER_` variables: the output size, the upscaler (FSR at `quality` for Series S, `off` for Series X), frame generation, sharpening, HDR and Ray Reconstruction off, hardware ray tracing, no light pass left out, textures as the game asks (no LOD bias, full detail, `DARNER_ANISO=0`), no shadow lift and exposure 0. These count over your own settings, and F10 shows those rows as fixed by the environment. Nothing else is taken out or locked.

The receipt is a "Shiraz benchmark receipt (native renderer)" at the end of the first frame and every 15 seconds. It counts, and one thing changes: a draw waits up to 10 minutes for its pipeline instead of 5 seconds, so a cold run leaves nothing out to save time. A pipeline the driver is stuck on for more than half a minute is still left out, and counted.

| Gate | What it counts | What it can't count |
| --- | --- | --- |
| G0 | Shiraz's version and the SHA-256 of `shiraz_native.dll`, `shiraz-game.exe` and `render.pack`, taken on a thread of their own. Always HOLD. | `shiraz-game.exe` and `render.pack` are made on your PC from the game's own files, so only `shiraz_native.dll` is in the release's `SHA256SUMS.txt`. The others can be compared between runs of the same release, game and kind of card. |
| G1 | Draws and dispatches left out: no pipeline of the engine's yet, a quad mask that leaves no pixel, a light pass left out, a pipeline the driver is stuck on or refused. Also work with no list to record it in, indirect work whose arguments lie outside the game's memory, and lists that never ran. | The rewrites in `render.pack` (`native/darner/shaders/replace`) that run in place of some of the game's programs are not counted. |
| G2 | N/A-CARD below DXR 1.1. FAIL if rays are off on a card that traces them. Otherwise: ray passes left out, misses recorded as "nothing found", structures without memory, and structures traced before they were built. | How the card's own builder builds a structure next to the console's. |
| G3 | Waits between the queues that no queue was given (no fence for the word). | The queue, fence and present waits are made without a limit, but that comes from reading the code, so the gate is HOLD at best. |
| G4 | The loop limit of `render.pack`; how many loops of vertex, mesh and compute programs the limit stopped at least once (`loops_stopped`, each named once in the log's `loop report` lines, in every run, not only in Benchmark mode); and dispatches and mesh draws above Direct3D's 65,535 groups in a dimension (passed as given, never cut or split). | Indirect dispatches' group counts are on the card. The pack's translated loops stop after 128 passes in a pixel program, 256 in a vertex or mesh one and 4,096 in a compute one unless they count to a constant. The limits are low on purpose: some of the game's programs loop over data that isn't loaded yet, and with higher limits the card was reset in the opening cutscene. Nothing switches them off at run time, so **G4 fails on every native run for now**. Pixel programs don't report their loops, since a program that writes a view can lose the card's early depth test. |
| G5 | Frames the game ended, frames the window showed, presents Windows took or refused, pictures given to the window (the game's and generated ones), generated pictures and whole frames dropped by Shiraz's own frame pacing, and frames that reached no picture. | What NVIDIA's Streamline or Intel's XeSS frame generation drops by itself. |
| G6 | The declared console (`DARNER_CONSOLE`) against the picture size, the upscaler and its sizes, failed upscales, LOD bias, coarser or sharper textures, forced anisotropic filtering, sharpening and HDR. | The game's own display options, and the size the game's own upscaler draws from (shown, not checked). |

The last line is the result: REJECT with the failed gates, HOLD with the open ones, or no violation counted. It never says pass, because one log can't show that. Since G3 is always open and G4 always fails, a native run ends in REJECT (G4) at best for now.

## Which runs to send

A full pass needs an RTX card or another with DXR 1.1, and four runs of the same release:

1. Series S, cold
2. Series S, warm
3. Series X, cold
4. Series X, warm

**Cold** means no shaders kept from before: clear **Shader cache** under **Storage** in the launcher's settings, and clear DirectX Shader Cache in Windows' Disk Cleanup. The receipt's shaders line says how many came from the cache. **Warm** is the next run with the same settings.

For each run, send:

- the whole log, with its receipts
- a [PresentMon](https://github.com/GameTechDev/PresentMon) capture of `shiraz-game.exe` over the same stretch of play
- which release it was, with its `SHA256SUMS.txt`, and the card and driver version

Play the same route each time, for at least ten minutes in the open world.
