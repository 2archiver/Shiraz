# Benchmark mode

Benchmark mode is for testers who send runs to activity.wtf, whose reviewers check a build against seven gates, G0 to G6. It is off by default, and with it off nothing on this page applies.

Normal play would not pass those gates, and it isn't meant to. It starts before every shader is ready, limits some waits and follows your settings, because that plays better on a small card.

## The two presets

Benchmark mode locks the run to the preset of the console you pick (**Settings → Console** in the launcher, or `--console series-s` / `--console series-x`).

| | Series S | Series X |
| --- | --- | --- |
| Output | 1920x1080 | 3840x2160 |
| Upscaler | AMD FSR from 1280x720 | The game's own |
| Frame generation, sharpening, HDR | off | off |
| Everything else | The game's own | The game's own |

On a Series S the game upscales with a console version of FSR that can't run on a PC. AMD's PC version takes its place, at the same sizes.

Nothing else can change the run:

- Every `LARP_`, `SHIRAZ_` and `VODKA_` variable is taken out at the start, apart from harmless ones (folders, logs, controllers, sound, the monitor, thread counts). The log names each one it took out.
- `settings.ini` and the F10 menu keep only the window mode and the panel's size. Your file isn't changed.
- Stream and card memory budgets, mods and ultrawide are off.
- Shiraz's own picture changes are off too: the phone's brightness, sharper ground textures, the hair shadow fix, the rain fix and bounce light.

Leave any display options in the game's own menu at their defaults, since Shiraz can't lock those.

## The receipt

The log gets a "Shiraz benchmark receipt" at the first frame and every 15 seconds. Every number counts from the start of the run, and any number above 0 before the brackets fails its gate.

| Gate | What it shows |
| --- | --- |
| G0 | Shiraz's version, the commit, the SHA-256 of the running `vodka.exe`, and whether the `shader-replace` folder is the one the build made. A log can't prove its own origin, so this line stays HOLD until someone compares the hash. |
| G1 | Draws or dispatches that didn't run, and draws that used another pipeline than their own. |
| G2 | Ray tracing work skipped, structures refused, lost or traced empty, and rays run in software. N/A-CARD below DXR 1.1. |
| G3 | Waits a present passed without them being met. Presents wait as long as they need, and no switch limits it. |
| G4 | A loop limit, and compute or mesh dispatches cut short. |
| G5 | The game's frames, the frames Windows took, generated frames and dropped generated frames, each counted apart. |
| G6 | Whether the sizes and the upscaler match the preset, and whether textures were made coarser. |

The last line is the result: REJECT with the failed gates, HOLD with the open ones, or no violation counted. It never says full pass, because one log can't show that.

Two things for reviewers to know:

- Some of the game's shaders run as full rewrites from the `shader-replace` folder. Their sources are in `shaders/replace`. They run all the time, not while something else compiles, and the G1 line gives their number.
- A dispatch larger than Direct3D can run is still cut, and counted under G4 as a failure.

## Which runs to send

A full pass needs an RTX card or another with DXR 1.1, and four runs of the same release:

1. Series S, cold
2. Series S, warm
3. Series X, cold
4. Series X, warm

**Cold** means no shaders kept from before: clear **Shader cache** under **Storage** in the launcher's settings, and clear DirectX Shader Cache in Windows' Disk Cleanup. The receipt's shaders line says how many came from the cache. **Warm** is the next run with the same settings.

For each run, send:

- the whole log, with its receipts
- a [PresentMon](https://github.com/GameTechDev/PresentMon) capture of `vodka.exe` over the same stretch of play
- which release it was, with its `SHA256SUMS.txt`, and the card and driver version

Play the same route each time, for at least ten minutes in the open world.
