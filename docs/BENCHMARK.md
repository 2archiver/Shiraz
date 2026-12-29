# Benchmark mode

Benchmark mode is for testers who send runs to activity.wtf, whose reviewers check a build against seven gates, G0 to G6 (gate rubric v3). It is off by default, and with it off nothing on this page applies.

**No run of Shiraz passes the rubric for now.** Rubric v3 fails a build that runs replacement shaders in place of the translated ones (G1b), and both renderers do, in Benchmark mode too. The table [below](#where-shiraz-stands) says how each gate stands.

Normal play would not pass those gates either, and it isn't meant to: it is **non-parity**. It follows your settings and its fixes for the game stay on. On cards under 6 GB, or with Quick Start on, it also starts before every shader is ready and limits some waits, because that plays better there. Since 3.8 cards with 6 GB or more wait for each draw's shader, all of a mesh draw is drawn, and a frame waits up to 5 seconds for the work it shows. Loops still have a limit in normal play, as a guard against a card that hangs.

Shiraz has two renderers, and Play starts the one picked under **Settings → Game & Paths → Renderer**: Default (`vodka.exe`) or Native, experimental (`shiraz-game.exe`). Both write a receipt, but they don't count the same things: see [The native renderer](#the-native-renderer) below.

## Where Shiraz stands

From reading the code against rubric v3, for Benchmark mode as the entry point. PASS-C is the rubric's word for a pass by code alone, with no run on a DXR 1.1 card behind it yet.

| Gate | Default (`vodka.exe`) | Native (`shiraz-game.exe`) |
| --- | --- | --- |
| G0 provenance | HOLD: someone has to compare the hashes | HOLD: the same |
| G1a pipeline waits | PASS-C: no limit on any wait | PASS-C since 3.8: no limit on any wait |
| G1b replacement shaders | **FAIL**: up to 123 rewrites (fewer on cards that can't use some) | **FAIL**: 99 rewrites |
| G2 ray tracing | HOLD: rays look at the game's own address for a structure not known to be built yet, so the card's order decides as on the console (`rt/ray_order_tests.rs` sends real rays on Windows' software card); anything that still gets an empty one is counted, and a run has to show 0. N/A-CARD below DXR 1.1 | HOLD: rays over a structure not built yet find nothing, and are counted. N/A-CARD below DXR 1.1 |
| G3 present sync | PASS-C | HOLD: its receipt can't show every wait |
| G4 loops and mesh | PASS-C: no loop limit; HOLD if a dispatch passes Direct3D's own limit | **FAIL**: its loops have a limit |
| G5 frame counts | PASS-C. With XeSS frame generation on, which Benchmark mode never has, frames Intel's library drops by itself aren't reported | PASS-C, with the same note for XeSS and DLSS frame generation |
| G6 preset | PASS-C | PASS-C, with the game's own display options not locked |

Why G1b can't simply be switched off: 64 of the rewrites are the game's ray-traced programs. Their translation walks the console's own ray tracing structures, which nothing builds on a PC, so without the rewrites those rays find nothing and G2 would fail instead. Passing G1b needs the translator itself to turn those walks into Direct3D ray queries for each of these programs.

In normal play the Default renderer doesn't write a receipt, but its log has one line a minute that begins with `waits kept:`. It counts the pictures that went out by forcing work that still waited (G3) and what rays went without (G2), from the start of the run.

## The two presets

Benchmark mode locks the run to the preset of the console you pick (**Settings → Console** in the launcher, or `--console series-s` / `--console series-x`).

| | Series S | Series X |
| --- | --- | --- |
| Output | 1920x1080 | 3840x2160 |
| Upscaler | AMD FSR from 1280x720 | The game's own |
| Frame generation, sharpening, HDR | off | off |
| Everything else | The game's own | The game's own |

On a Series S the game upscales with a console version of FSR that can't run on a PC. AMD's PC version takes its place, at the same sizes.

In the Default renderer (`vodka.exe`) nothing else can change the run:

- Every `LARP_`, `SHIRAZ_` and `VODKA_` variable is taken out at the start, apart from harmless ones (folders, logs, controllers, sound, the monitor, thread counts). The log names each one it took out.
- `settings.ini` and the F10 menu keep only the window mode and the panel's size. Your file isn't changed.
- Stream and card memory budgets, mods and ultrawide are off.
- Shiraz's own picture changes are off too: the phone's brightness, sharper ground textures, the hair shadow fix, the rain fix and bounce light.

Leave any display options in the game's own menu at their defaults, since Shiraz can't lock those.

## The receipt (vodka.exe)

The log gets a "Shiraz benchmark receipt" at the first frame and every 15 seconds. Every number counts from the start of the run, and any number above 0 before the brackets fails its gate.

| Gate | What it shows |
| --- | --- |
| G0 | Shiraz's version, the commit, the SHA-256 of the running `vodka.exe`, and whether the `shader-replace` folder is the one the build made. A log can't prove its own origin, so this line stays HOLD until someone compares the hash. |
| G1a | Draws or dispatches that didn't run, and draws that used another pipeline than their own. |
| G1b | How many of the game's programs have a rewrite in the `shader-replace` folder that runs in place of their translation. Their sources are in `shaders/replace`. They run all the time, not while something else compiles. |
| G2 | Ray tracing work skipped, structures refused, lost or traced empty, and rays run in software. N/A-CARD below DXR 1.1. |
| G3 | Waits a present passed without them being met. Presents wait as long as they need, and no switch limits it. |
| G4 | A loop limit, and indirect mesh dispatches not run. Dispatches that ask for more than Direct3D's own 65,535 groups in a dimension are counted beside them, and hold the gate instead of failing it. |
| G5 | The game's frames, the frames Windows took, generated frames and dropped generated frames, each counted apart. A generated frame counts only when its generator says it was shown. |
| G6 | Whether the sizes and the upscaler match the preset, and whether textures were made coarser. |

The last line is the result: REJECT with the failed gates, HOLD with the open ones, or no violation counted. It never says full pass, because one log can't show that.

## The native renderer

With Benchmark mode on, the launcher starts `shiraz-game.exe` with `SHIRAZ_BENCHMARK=1`, `SHIRAZ_VERSION` and the preset as `DARNER_` variables: the output size, the upscaler (FSR at `quality` for Series S, `off` for Series X), frame generation, sharpening, HDR and Ray Reconstruction off, hardware ray tracing, no light pass left out, textures as the game asks (no LOD bias, full detail, `DARNER_ANISO=0`), no shadow lift and exposure 0. These count over your own settings, and the F10 menu shows those rows as fixed. Every other `DARNER_`, `SHIRAZ_`, `LARP_` and `VODKA_` switch left in your environment is taken out, except the ones that say where files are.

The receipt is a "Shiraz benchmark receipt (native renderer)" at the end of the first frame and every 15 seconds. It counts, and one thing changes: a draw waits for its pipeline as long as the driver takes, instead of 5 seconds, so a cold run leaves nothing out to save time. While one waits for long, the log says so every half minute.

| Gate | What it counts | What it can't count |
| --- | --- | --- |
| G0 | Shiraz's version and the SHA-256 of `shiraz_native.dll`, `shiraz-game.exe` and `render.pack`, taken on a thread of their own. Always HOLD. | `shiraz-game.exe` and `render.pack` are made on your PC from the game's own files, so only `shiraz_native.dll` is in the release's `SHA256SUMS.txt`. The others can be compared between runs of the same release, game and kind of card. |
| G1a | Draws and dispatches left out: no pipeline of the engine's yet, a quad mask that leaves no pixel, a light pass left out, a pipeline the driver refused. Also work with no list to record it in, indirect work whose arguments lie outside the game's memory, and lists that never ran. | |
| G1b | The rewrites `render.pack` is made with (`native/darner/shaders/replace`), which run in place of the game's programs: 99. | Which of them a card or a scene uses. |
| G2 | N/A-CARD below DXR 1.1. FAIL if rays are off on a card that traces them. Otherwise: ray passes left out, misses recorded as "nothing found", structures without memory, and structures traced before they were built. | How the card's own builder builds a structure next to the console's. |
| G3 | Waits between the queues that no queue was given (no fence for the word). | The queue, fence and present waits are made without a limit, but that comes from reading the code, so the gate is HOLD at best. |
| G4 | The loop limit of `render.pack`; how many loops of vertex, mesh and compute programs the limit stopped at least once (`loops_stopped`, each named once in the log's `loop report` lines, in every run, not only in Benchmark mode); and dispatches and mesh draws above Direct3D's 65,535 groups in a dimension (passed as given, never cut or split; they hold the gate, not fail it). | Indirect dispatches' group counts are on the card. The pack's translated loops stop after 128 passes in a pixel program, 256 in a vertex or mesh one and 4,096 in a compute one unless they count to a constant. The limits are low on purpose: some of the game's programs loop over data that isn't loaded yet, and with higher limits the card was reset in the opening cutscene. Nothing switches them off at run time, so **G4 fails on every native run for now**. Pixel programs don't report their loops, since a program that writes a view can lose the card's early depth test. |
| G5 | Frames the game ended, frames the window showed, presents Windows took or refused, pictures given to the window (the game's and generated ones), generated pictures and whole frames dropped by Shiraz's own frame pacing, and frames that reached no picture. | What NVIDIA's Streamline or Intel's XeSS frame generation drops by itself. |
| G6 | The declared console (`DARNER_CONSOLE`) against the picture size, the upscaler and its sizes, failed upscales, LOD bias, coarser or sharper textures, forced anisotropic filtering, sharpening and HDR. | The game's own display options, and the size the game's own upscaler draws from (shown, not checked). |

The last line works as in the other renderer: REJECT with the failed gates, HOLD with the open ones, or no violation counted. It never says pass. Since G1b and G4 always fail, a native run ends in REJECT (G1b, G4) at best for now, and a run of the Default renderer in REJECT (G1b).

## Which runs to send

A full pass needs an RTX card or another with DXR 1.1, and four runs of the same release:

1. Series S, cold
2. Series S, warm
3. Series X, cold
4. Series X, warm

**Cold** means no shaders kept from before: clear **Shader cache** under **Storage** in the launcher's settings, and clear DirectX Shader Cache in Windows' Disk Cleanup. The receipt's shaders line says how many came from the cache. **Warm** is the next run with the same settings.

For each run, send:

- the whole log, with its receipts
- a [PresentMon](https://github.com/GameTechDev/PresentMon) capture of `shiraz-game.exe` (or `vodka.exe` for the other renderer) over the same stretch of play
- which release it was, with its `SHA256SUMS.txt`, and the card and driver version

Play the same route each time, for at least ten minutes in the open world.
