# Shiraz 3.7: what is Shiraz's own, and what is ported

Shiraz 3.7 plays with one renderer, a native one. Its base is Darner's native program (Darner v2026.12.26.01, `152ae6a2a`,
https://git.gtahub.st/TrustNo1/Darner, GPL-3.0-or-later), with its keyboard and mouse layer TrueKeys by FiveNine (GPL-3.0-only). This list says, part
by part, what Shiraz wrote, what it took and changed, and what it took as it was. It is kept as the work goes, and checked before a release.

**Share of the code.** Of about 476,600 lines of Rust under `native/`, about 5,400 (about 1.1%) are Shiraz's own, written since the import. Most of
the renderer is still Darner's code as it was. What makes Shiraz different is in the parts below, not in the size of the change.

How it is counted: `git blame` of every Rust file under `native/` changed since the import (`4fa7cd620`), counting the lines whose last change is a
Shiraz commit after it. Commits that brought in other projects' code as it was are left out: the import of Darner's outside files (`3a868f114`),
Darner 12.27's ports (`4f113aedd`, `85f6e9f59`, `4617faeb1`) and Tequila's XeSS and exposure fix (`e707caa33`, `5d97aec2b`). That leaves out a few
lines of Shiraz's own fitting in those commits, so the share is a little low rather than high. The total is every line of Rust under `native/`.
Locales, docs and tests of the language files are not counted. (An earlier figure, 1.4%, counted Darner's later imports as Shiraz's by mistake.)
The older renderer, taken out in 3.7, was never part of this count.

## The Default renderer

Shiraz 3.7's Default renderer is 3.5's (`vodka.exe`, built on VODKA by skuza), with five pieces made for it in 3.6: faster exact compute shaders from LarpCity v1.4-rc.4 and Coroq 1.5.1, the fed graphics heap at high residency priority, emptier card buffer heaps left to empty, a released view heap waiting for running work (LarpCity #1376), and the title's ray scene resting while nothing reads it. 3.7 adds one from Suspect 3.0.1 (after Larp More Better v0.9.0): a refused texture growth asks again from the level shown. Its own and ported parts are listed in 3.5's docs and CHANGELOG. The rest of this page is about the Native renderer.

## Shiraz's own

| Part | What it is | Where |
| --- | --- | --- |
| F10 menu | Shiraz 3.5's settings menu, rebuilt on native: 3.5's order, words and wine-red look, Picture and Controls pages, Reset to defaults. Darner's menu and logo are never painted. | `panels/f1/shiraz_menu.rs`, `panels/shiraz/` |
| F9 | Shiraz 3.5's performance panel, fed by native's numbers. | `panels/shiraz/perf_look.rs`, `panels/overlay/mod.rs` |
| Prepare Shaders | One button: the shader pack, then every pipeline compiled before Play; an update remakes only the shaders that changed and reuses the rest; a stopped run goes on from where it was; 3.5's list of pipelines is used once. Darner's pack maker does the converting; Shiraz gives it a memory store per thread and the largest programs first. | `apps/start/src/main.rs`, `render/prepare.rs` |
| Start of the native mode | `shiraz-native-start`: Shiraz's own folders and names, the card check, the game's log, the exit code. | `apps/start/` |
| 3.5 import | 3.5's saves and in-game settings copied in once; the console profile carried over. | `apps/start/src/import.rs` |
| Benchmark mode | Shiraz's receipt with the testers' gates G0 to G6, the launcher's locked Series S and X presets, a draw waiting for its pipeline as long as it takes. | `render/receipt.rs`, `render/receipt/`, launcher `process/native.rs` |
| Trigger feel | 3.5's LT and RT sensitivity curves and trigger deadzone. | `darner-input/src/feel.rs` |
| Accurate Xbox Vibration | 3.5's trigger rumble: its curve, rise and fall, and strength, on native's impulse triggers. | `darner-input/src/impulse/mod.rs` |
| Button prompts | 3.5's: the game's own Xbox buttons for a pad and Shiraz's key caps for the keys, with Shiraz's own controls as the usual ones. TrueKeys only when picked. | `darner-input/src/truekeys.rs` |
| Pause menu | The game's own, with nothing added. | (Darner's two entries removed) |
| Names | No Darner name, logo or colours on screen or in the log; a test fails the build if any comes back. | `darner-core/tests/shown_text.rs` |
| Vice City and Ultimate Edition | Loaded by Shiraz's launcher switches only, as in 3.5. | `f3369a541` |
| Fresh card memory | A buffer's new memory on the card begins with the game's own bytes at its addresses, as the console's chip would read there, not with what the tile held for another buffer. Aimed at shader loops that read a count before it is copied (the cause behind native's loop cut). `SHIRAZ_FRESH_AS_TITLE=0` turns it off. | `render/space.rs` |
| Buffer memory packing | New card memory for buffers comes from the fullest heap that has room, so emptier heaps run empty and go back to the card; a heap with nothing in it is the first Windows puts away when the card is full. `SHIRAZ_TILES_FIRST=1` and `SHIRAZ_IDLE_HEAPS_FIRST=0` turn them off. (An earlier note here said a third of the buffer heaps in Darner 12.27's log held nothing: that figure counted heaps that are not dealt out in pieces, so it was wrong.) | `render/space.rs` |
| Renderer choice | The launcher's Renderer row picks Default or Native (experimental); Play and Prepare Shaders run only the one picked, with no fallback, and each keeps its own shaders and data. | launcher `process.rs`, `process/compat.rs`, `process/native_run.rs` |
| Loop report | Every program but the pixel ones says which of its loops the limit stopped, into a buffer of Shiraz's in the processor's memory at a view slot of its own; the log names each loop once, and Benchmark mode's G4 counts them. Darner's converter had the store, behind a switch and at a slot native uses for something else. | `render/loops.rs`, `darner-pack` `set_card`, `darner-shader` `set_loop_report` |
| Launcher only | Prepare Shaders, then Play: how far the shaders and pipelines are shows in the launcher, in play too; no window, start-up advice or other notice of Darner's before or during the game, and no achievements of Darner's (its list, file, notices, page and words are out). | `render/prepare.rs`, `start.rs`, `panels/mod.rs` |
| Logging | Each thread's processor time, what lies between the card's lists, how long kept pipelines took to read, disk reads counted. | `render/busy.rs`, `render/clock.rs`, `system/reads.rs`, `system/ahead.rs` |

## Ported and changed

| Part | From | What Shiraz changed |
| --- | --- | --- |
| XeSS upscaling | Tequila's native renderer (recompdev/tequila) | Fitted to Darner's upscaler slots and Shiraz's settings; no DLSS note or step on cards without DLSS. |
| DittoSR frame generation | Shiraz 3.5's DittoSR library and `dittosr.ini`, on native's FSR frame generation path | Kept as a frame generator only, as in 3.5; 3.5's saved upscaler and generator carried over. |
| Six compute programs | LarpCity v1.4-rc.4 (five) and VODKA (one), as Shiraz 3.5 used them | Made into native's pack in place of the converted ones. |
| Helper lanes in wave reads | LarpRTX `74936197` (GPL-3.0-or-later), its find for loops near fires that hung NVIDIA cards | Written into Darner's converter (wave reductions and lane reads in pixel programs), and Prepare Shaders remakes only the pixel programs that read across lanes, once, instead of the whole pack. |
| Buffer heaps of 1 MiB, 48 MiB kept empty | Darner 12.27 `a9f6cb1a` (tikD1337), `f88c1c33`, `ee2db096` | As in Darner; Shiraz's packing above sits on top. |
| Textures back on the card | Darner 12.27 `dadeba34` | As in Darner: what Windows moved into ordinary memory comes back once there is room, and the log says how much lies outside. |
| Objects, scripts, car shadows, speed | Darner 12.27 `b20897c7`, `387409fd`, `bc59b57d`, `07804768`, `305be3cc`, `7fa130f9`, `c2eeaa63`, `d352e16c` | Taken as they were: twice the room for the world's objects and 60,000 named things, a script reading a missing object's field goes on, no second car shadow with FSR frame generation, faster recorder tables, what is drawn for the first time is there at once. |
| Exposure fix | Tequila `f8be5fa3` | The sums wait until their histogram is empty. |
| Texture residency | Darner | Textures that are surely done with go to the bottom of what stays on the card. |
| Disk reads | Darner | Reads the engine stands still for go first. |
| Upscaler and frame generator choices | Darner | 3.5's saved upscaler and generator kept; no DLSS choices on cards without it; the menu's choices match the settings'. |
| Darner's own texts and folders | Darner | Every shown name, file and folder is Shiraz's, so an installed Darner is never read or written. |

## Ported as it was

Everything else under `native/` is Darner's (or TrueKeys') code as imported: the renderer, the shader converter and pack maker, the engine hooks, the
lighting (Darner's night and car lighting, which the user asked to keep), sound, pads and saves. The credits and licences of Darner, TrueKeys and
VODKA stay in the release.
