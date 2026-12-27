# Shiraz's switches

These are Shiraz's own settings for testing and fine-tuning. **You don't need any of them to play.** The defaults are what Shiraz is tested with.

Most people should use the launcher or the in-game **F10** menu instead.

Since 3.7 Shiraz has one renderer, the native one (`shiraz-game.exe`), and these are its switches. The older renderer's switches (most of them `LARP_`) went with it; they are in [Shiraz 3.5's copy of this page](https://github.com/2archiver/Shiraz/blob/v3.5/docs/SWITCHES.md).

**On this page:** [How to set one](#how-to-set-one) · [Switches](#switches) · [No longer used](#no-longer-used)

## How to set one

Each switch is an environment variable, read once when the game starts. Open PowerShell in your Shiraz folder, set the switch, then start the launcher from the same window:

```powershell
$env:SHIRAZ_FRESH_AS_TITLE = '0'
.\vodka-launcher.exe
```

It lasts until you close that window. To go back to the default, open the launcher the normal way.

"On" means on unless you set the switch to `0`.

## Switches

The launcher sets `SHIRAZ_PREPARE_ONLY`, `SHIRAZ_IMPULSE` and `SHIRAZ_BENCHMARK` itself on every start, from its own settings. Its **Max FPS** (Settings → Advanced, off by default) sets `DARNER_CROWD_DENSITY=10%`, `DARNER_TRAFFIC_DENSITY=10%` and `DARNER_UPSCALER_SCALE=ultra performance` where you haven't set them yourself; draw distance stays yours, so cutscenes keep their detail.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_PREPARE_ONLY` | unset | Set by Prepare Shaders to a progress file: the game compiles every pipeline, writes its progress there and ends, with no window. |
| `SHIRAZ_IMPULSE` | from Accurate Xbox Vibration | `1` or `0`: 3.5's trigger rumble on or off. `SHIRAZ_IMPULSE_STRENGTH` (percent), `SHIRAZ_IMPULSE_CAR=0` (none in cars) and `SHIRAZ_IMPULSE_OFF` come from the launcher's other vibration settings. |
| `SHIRAZ_BENCHMARK` | off | Benchmark mode: the receipt in the log, and a draw waits for its pipeline as long as it takes. See [Benchmark mode](BENCHMARK.md). |
| `SHIRAZ_FRESH_AS_TITLE` | on | New memory on the card for a buffer begins with the game's own bytes there, not another buffer's. `0` turns it off. |
| `SHIRAZ_TILES_FIRST` | off | `1`: a buffer's new card memory comes from the first heap with room, as Darner does, not the fullest. |
| `SHIRAZ_IDLE_HEAPS_FIRST` | on | `0`: buffer heaps with nothing in them keep the usual place in what stays on the card. |
| `DARNER_PC_CONTROLS` | Shiraz | `truekeys` uses TrueKeys (by FiveNine) for the keyboard and mouse, with its own pictures in the button prompts. Unset: Shiraz's own controls and 3.5's prompts. |
| `SHIRAZ_NATIVE_DATA_DIR` | `%LOCALAPPDATA%\Shiraz\native\data` | Moves the native renderer's saves and settings. (3.6) |
| `SHIRAZ_NATIVE_CACHE_DIR` | `%LOCALAPPDATA%\Shiraz\native\cache` | Moves the native renderer's pipeline cache. (3.6) |
| `SHIRAZ_NATIVE_STALE_AWAY` | on | Textures surely no longer part of the picture get Windows' lowest priority to stay on the card. `0` leaves them. (3.6) |
| `SHIRAZ_NATIVE_XESS_PATH` | Shiraz's `xess` folder | The folder with `libxess.dll` for XeSS upscaling. (3.6) |
| `SHIRAZ_EXPOSURE_WAIT` | on | The exposure's sum waits for its emptied histogram, against a white flash when turning into the sun. (3.6, from Tequila) |

## No longer used

| Variable | What happened |
| --- | --- |
| The older renderer's switches (`LARP_`, and `SHIRAZ_` ones not listed above) | Gone in 3.7 with the older renderer. Native doesn't read them. |
| `SHIRAZ_RAIN_STRENGTH` | Does nothing since 2.6, when Rain strength was taken out of F10. It made no visible difference on a GTX 1650. |
