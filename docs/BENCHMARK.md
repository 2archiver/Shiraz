# Benchmark mode

Benchmark mode is for testers who send runs to activity.wtf, whose reviewers check a build against five checks over the gates G0 to G6 (gate rubric v4, December 31, 2026). It is off by default, and with it off nothing on this page applies.

**Shiraz runs in the rubric's `native-enhanced` track.** That is the track for builds with a renderer of their own or rewritten shaders, and Shiraz has both: its Native renderer, and rewrites of some of the game's programs in either renderer. The same five checks count there. Before v4, those rewrites alone failed every run.

**For a run to send, pick the Default renderer.** By code it has no failed gate left. The Native renderer still fails check 3, because its loops have a limit ([why](#the-native-renderer)).

Normal play would not pass these checks either, and it isn't meant to: it is **non-parity**. It follows your settings and its fixes for the game stay on. Where a shader is missing it waits for a short time only and leaves that one thing out until the shader is there, because that plays better. Loops have a limit, as a guard against a card that hangs. On cards below DXR 1.1 it leaves out light jobs that the card itself says are empty, and it may draw the game's shapes with vertex programs in place of mesh programs.

Shiraz has two renderers, and Play starts the one picked as **Renderer** on the Play page: Default (`vodka.exe`) or Native (`shiraz-game.exe`). Both write a receipt, but they don't count the same things: see [The native renderer](#the-native-renderer) below.

## Where Shiraz stands

From reading the code against rubric v4, for Benchmark mode as the entry point. PASS-C (NATIVE) is the rubric's word for a pass by code alone in this track, with no receipt from a DXR 1.1 card behind it yet.

| Check | Default (`vodka.exe`) | Native (`shiraz-game.exe`) |
| --- | --- | --- |
| 1. Provenance (G0) | HOLD: someone has to compare the hashes | HOLD: the same |
| 2. Whole world (G1) | PASS-C (NATIVE): no wait for a pipeline has a limit, nothing is on a skip list | PASS-C (NATIVE): the same |
| 2. Ray tracing (G2) | HOLD: rays look at the game's own address for a structure not known to be built yet, so the card's order decides as on the console (`rt/ray_order_tests.rs` sends real rays on Windows' software card); anything that still gets an empty one is counted, and a run has to show 0. N/A-CARD below DXR 1.1 | HOLD: rays over a structure not built yet find nothing, and are counted. N/A-CARD below DXR 1.1 |
| 3. Loops and mesh (G4) | PASS-C (NATIVE): no loop limit, the game's mesh programs draw its shapes; HOLD if a dispatch passes Direct3D's own limit | **FAIL**: its loops have a limit |
| 4. Present sync (G3) | PASS-C (NATIVE) | HOLD: its receipt can't show every wait |
| 4. Honest frames (G5) | PASS-C (NATIVE): frame generation is off; the game's frames, those Windows took and generated ones are counted apart | PASS-C (NATIVE), the same way |
| 5. Fair defaults (G6) | PASS-C (NATIVE) | PASS-C (NATIVE), with the game's own display options not locked |

So by code Default ends in HOLD and Native in REJECT. What would lift Default's HOLD is a run on an RTX card, or another with DXR 1.1, that shows 0 on the ray tracing line.

Which rewrites there are: up to 123 in Default (fewer on cards that can't use some), 101 in Native. 64 of them are the game's ray-traced programs. Their translation walks the console's own ray tracing structures, which nothing builds on a PC, so without the rewrites those rays would find nothing.

### Switches that relax a check

Each of these is **non-parity**: a run with it is no run to score. All are off in both presets, and Benchmark mode takes them out of the game's environment if they are set.

| Switch | What it relaxes |
| --- | --- |
| `LARP_SHADER_LOOP_LIMIT` | loops (check 3) |
| `SHIRAZ_QUICK_START`, `LARP_WAIT_PIPELINES`, `LARP_LAZY_PIPELINES`, `SHIRAZ_LATE_PIPELINE_WAIT_MS`, `DARNER_PC_RENDER_WAIT` | the whole world (check 2): how long draws wait for their shader |
| `LARP_DROP_UNBUILT_RT`, `LARP_GUARD_RT_DISPATCH`, `SHIRAZ_RAYS_IN_ORDER` | ray tracing (check 2) |
| `SHIRAZ_EMPTY_JOBS` | the whole world (check 2): jobs the card finds empty |
| `SHIRAZ_SHAPES` | mesh programs (check 3) |
| any frame generation, sharpening or upscaler setting | frames and defaults (checks 4 and 5) |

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
- Shiraz's own picture changes are off too: the phone's brightness, sharper ground textures, the hair shadow fix and the rain fix. (One stays, in both renderers: phone, TV and shop screens are up to four times brighter at noon than the game makes them. It's part of the shaders.)

Leave any display options in the game's own menu at their defaults, since Shiraz can't lock those.

## The receipt (vodka.exe)

The log gets a "Shiraz benchmark receipt" at the first frame and every 15 seconds. Every number counts from the start of the run, and any number above 0 before the brackets fails its gate.

| Gate | What it shows |
| --- | --- |
| G0 | Shiraz's version, the commit, the SHA-256 of the running `vodka.exe`, and whether the `shader-replace` folder is the one the build made. A log can't prove its own origin, so this line stays HOLD until someone compares the hash. |
| track | Why the run is in the native-enhanced track: how many of the game's programs have a rewrite in the `shader-replace` folder that runs in place of their translation. Their sources are in `shaders/replace`. They run all the time, not while something else compiles. |
| G1 | Draws or dispatches that didn't run, and draws that used another pipeline than their own. |
| G2 | Ray tracing work skipped, structures refused, lost or traced empty, and rays run in software. N/A-CARD below DXR 1.1. |
| G3 | Waits a present passed without them being met. Presents wait as long as they need, and no switch limits it. |
| G4 | A loop limit, and indirect mesh dispatches not run. Dispatches that ask for more than Direct3D's own 65,535 groups in a dimension are counted beside them, and hold the gate instead of failing it. |
| G5 | The game's frames, the frames Windows took, generated frames and dropped generated frames, each counted apart. A generated frame counts only when its generator says it was shown. |
| G6 | Whether the sizes and the upscaler match the preset, and whether textures were made coarser. |

The last line is the result: REJECT with the failed gates, HOLD with the open ones, or no violation counted. It never says full pass, because one log can't show that.

## The native renderer

With Benchmark mode on, the launcher starts `shiraz-game.exe` with `SHIRAZ_BENCHMARK=1`, `SHIRAZ_VERSION` and the preset as `DARNER_` variables: the output size, the upscaler (FSR at `quality` for Series S, `off` for Series X), frame generation, sharpening, HDR and Ray Reconstruction off, hardware ray tracing, no light pass left out, textures as the game asks (no LOD bias, full detail, `DARNER_ANISO=0`), no shadow lift and exposure 0. These count over your own settings, and the F10 menu shows those rows as fixed. Every other `DARNER_`, `SHIRAZ_`, `LARP_` and `VODKA_` switch left in your environment is taken out, except the ones that say where files are.

The receipt is a "Shiraz benchmark receipt (native renderer)" at the end of the first frame and every 15 seconds. It counts, and three things change: the game's shapes are drawn with its mesh programs, light jobs run also where the card finds them empty, and a draw waits for its pipeline as long as the driver takes, instead of 5 seconds, so a cold run leaves nothing out to save time. While one waits for long, the log says so every half minute.

| Gate | What it counts | What it can't count |
| --- | --- | --- |
| G0 | Shiraz's version and the SHA-256 of `shiraz_native.dll`, `shiraz-game.exe` and `render.pack`, taken on a thread of their own. Always HOLD. | `shiraz-game.exe` and `render.pack` are made on your PC from the game's own files, so only `shiraz_native.dll` is in the release's `SHA256SUMS.txt`. The others can be compared between runs of the same release, game and kind of card. |
| G1 | Draws and dispatches left out: no pipeline of the engine's yet, a quad mask that leaves no pixel, a light pass left out, a pipeline the driver refused. Also work with no list to record it in, indirect work whose arguments lie outside the game's memory, and lists that never ran. | |
| track | The rewrites `render.pack` is made with (`native/darner/shaders/replace`), which run in place of the game's programs: 101. | Which of them a card or a scene uses. |
| G2 | N/A-CARD below DXR 1.1. FAIL if rays are off on a card that traces them. Otherwise: ray passes left out, misses recorded as "nothing found", structures without memory, and structures traced before they were built. | How the card's own builder builds a structure next to the console's. |
| G3 | Waits between the queues that no queue was given (no fence for the word). | The queue, fence and present waits are made without a limit, but that comes from reading the code, so the gate is HOLD at best. |
| G4 | The loop limit of `render.pack`; how many loops of vertex, mesh and compute programs the limit stopped at least once (`loops_stopped`, each named once in the log's `loop report` lines, in every run, not only in Benchmark mode); and dispatches and mesh draws above Direct3D's 65,535 groups in a dimension (passed as given, never cut or split; they hold the gate, not fail it). | Indirect dispatches' group counts are on the card. The pack's translated loops stop after 128 passes in a pixel program, 256 in a vertex or mesh one and 4,096 in a compute one unless they count to a constant. The limits are low on purpose: some of the game's programs loop over data that isn't loaded yet, and with higher limits the card was reset in the opening cutscene. Nothing switches them off at run time, so **check 3 fails on every native run for now**. Pixel programs don't report their loops, since a program that writes a view can lose the card's early depth test. |
| G5 | Frames the game ended, frames the window showed, presents Windows took or refused, pictures given to the window (the game's and generated ones), generated pictures and whole frames dropped by Shiraz's own frame pacing, and frames that reached no picture. | What NVIDIA's Streamline or Intel's XeSS frame generation drops by itself. |
| G6 | The declared console (`DARNER_CONSOLE`) against the picture size, the upscaler and its sizes, failed upscales, LOD bias, coarser or sharper textures, forced anisotropic filtering, sharpening and HDR. | The game's own display options, and the size the game's own upscaler draws from (shown, not checked). |

The last line works as in the other renderer: REJECT with the failed gates, HOLD with the open ones, or no violation counted. It never says pass. Since G4 always fails, a native run ends in REJECT (G4) at best for now.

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
