# Shiraz 4.2: what is Shiraz's own, and what is ported

Shiraz has two renderers: Default, built on VODKA, and Native. This list is about Native. Its base is Darner's native program (Darner v2026.12.26.01, `152ae6a2a`,
https://git.gtahub.st/TrustNo1/Darner, GPL-3.0-or-later), with its keyboard and mouse layer TrueKeys by FiveNine (GPL-3.0-only). This list says, part
by part, what Shiraz wrote, what it took and changed, and what it took as it was. It is kept as the work goes, and checked before a release.

**Share of the code.** In 3.9, of about 490,100 lines of Rust under `native/`, about 7,300 (1.49%) were Shiraz's own, written since the import. Most of
the renderer is still Darner's code as it was. What makes Shiraz different is in the parts below, not in the size of the change. 3.8 brought in about 8,400 lines ported from
Mandy and Vodka Continued, and 3.9 about 3,000 from Darner, Beer and Visix. None of these are counted as Shiraz's. **In 4.0** the count is about 8,300 of 491,700 lines (1.69%). The three rewritten programs for clouds and fog, about 2,000 lines of shader code, are not in it, because only Rust is counted. In 4.1 it is about 9,500 of 493,800 lines (1.9%), with what came from Darner, Mandy, Tequila, clancy-larp and Vodka Continued left out. In 4.2 it is about 11,900 of 499,200 lines (2.4%), without the taking apart of mesh programs, which is SlopFactory's and Visix's, and without the light for probes, which is Darner's. The fixes both
renderers share (`crates/shiraz-fixes`) are not under `native/` either: about 2,100 lines of 3.9's there are Shiraz's own, and are not in the share.

How it is counted: `git blame` of every Rust file under `native/` changed since the import (`4fa7cd620`), counting the lines whose last change is a
Shiraz commit after it. Commits that brought in other projects' code as it was are left out: the import of Darner's outside files (`3a868f114`),
Darner 12.27's ports (`4f113aedd`, `85f6e9f59`, `4617faeb1`) and Tequila's XeSS and exposure fix (`e707caa33`, `5d97aec2b`), and 3.8's ports (every
commit of 3.8 that names Mandy or Vodka Continued as its source), and 3.9's ports (`5db9a2d9c`, `156a919a1`, `3febda831`). That leaves out a few
lines of Shiraz's own fitting in those commits, so the share is a little low rather than high. The total is every line of Rust under `native/`.
Locales, docs and tests of the language files are not counted. (An earlier figure, 1.4%, counted Darner's later imports as Shiraz's by mistake.)
The Default renderer is not part of this count.

## The Default renderer

Shiraz's Default renderer is 3.5's (`vodka.exe`, built on VODKA by skuza), with five pieces made for it in 3.6: faster exact compute shaders from LarpCity v1.4-rc.4 and Coroq 1.5.1, the fed graphics heap at high residency priority, emptier card buffer heaps left to empty, a released view heap waiting for running work (LarpCity #1376), and the title's ray scene resting while nothing reads it. Its own and ported parts are listed in 3.5's docs and CHANGELOG. 3.8 adds 17 fixes in the game's own code from Mandy (`crates/shiraz-fixes`, 14 of them in Native too), LarpCity's wait for copies (#1501), qfv's Windows 10 root signatures, and Shiraz's own work on waits, mesh draws and the defaults of bigger cards. The rest of this page is about the Native renderer.

3.9: memory for Intel's XeSS and its frame generation that stays on the card and is used again after a change of mode (`crates/larp-gpu/src/intelmem.rs`, `native/crates/darner-pc/src/render/intels.rs`) is Shiraz's own, for both renderers. The shared picture memory taken over after such a change is after Beer 0.15.6, with a wait for the card and the memory emptied first; which discarded textures are emptied is after Beer 0.15.0 and Visix; written views that end earlier are after Visix and Darner.

More of 3.9, in both renderers. Shiraz's own: the health bar that makes room for F9, cars that stay while they are in view (after places in the game's memory that Menyoo DX12's co-op part names, `darner-coop`, joeplenty, MIT), the order of reads from a hard disk, near textures that keep their detail on a full card (Default), the menu button, menus' frame rate, one shared set of saves, settings that go both ways between the launcher and Native, the line about slow motion in the log, and late streaming passes helped along (that a late pass is what holds the world up was found by qfv; the code is Shiraz's). Ported: the world cleared after a frame's people are placed and not meanwhile, and the light cache cleared after a change of settings (Mandy `55f211f5`, `567dce2e`), pictures larger than the frame (Mandy `d8a2f3bd`, `72a4db75`), a stop in slow frames stepped over (Mandy `e46191b8`, Native), and a pad's short presses, sound handed back and calmer card memory (LarpCity `e6e33d99`, `3d150012`, `3f16b50a`, Default).

## Shiraz's own

| Part | What it is | Where |
| --- | --- | --- |
| 4.2: which way shapes are drawn | The game's mesh programs or the vertex programs inside them, measured in play on each PC, and the faster way stays; nothing is compiled in play for it. How the numbers of the corners get to the draws is written for each renderer. In both. (Taking the programs apart is under "Ported and changed".) | `crates/shiraz-fixes/src/shapes.rs`, `trial.rs`, `larp-gpu/src/corners.rs`, `render/corners.rs` |
| 4.2: a frame's data ahead of it | Default: what the game writes is taken as it writes, and a second queue copies it while the card still draws; which copy is the newest is kept for every 256 bytes, so nothing old overwrites anything new. Measured in play, and the faster way stays. | `larp-gpu/src/heapfeed/early.rs`, `crates/shiraz-fixes/src/early.rs` |
| 4.2: a stutter with a beat | Long frames that come at even distances are found while you play, and the log says what took longer in them than in the frames between. In both renderers. | `crates/shiraz-fixes/src/beat.rs` |
| 4.2: a start without a picture | Native sees that a start has stopped moving, writes down where every thread stands, tells the player and starts again if they want. | `render/stuck.rs` |
| 4.2: an update keeps the translations | Default: what a new version adds to the shader translator without changing any translation is marked, and left out of what the kept translations go by. A test holds it to 4.1's. | `larp-gpu/src/shader_cache/apart.rs` |
| 4.1: work beside the drawing | The game's own asynchronous compute is on again on PCs with up to 12 processor threads, and is measured in play: all of it, a part of it and none take turns, and what is faster stays. In both renderers. The word that says which work may go there is known from Hustler V1 and Tequila; the measuring and the choice are Shiraz's. | `crates/shiraz-fixes/src/beside.rs` |
| 4.1: empty jobs | Without ray tracing, the jobs that shade what rays hit are left out where the card itself has said they have nothing to do. In both renderers. | `crates/shiraz-fixes/src/empty_jobs.rs` |
| 4.1: buffers on the card | Default: what the card reads all through a frame stays on it, also when its memory is full. | `larp-gpu/src/cardmem.rs`, `ownedslab.rs` |
| 4.1: pictures at rest | Default: pictures the game made and nothing uses any more no longer stand on a full card before what each frame needs. | `larp-gpu/src/resting.rs` |
| 4.1: the shared picture memory in pieces | Default: the one block the game's drawing targets share is cut into pieces of about 16 MB, and those nothing uses give way on a full card. | `larp-gpu/src/poolpieces.rs`, `poolheap.rs` |
| 4.1: textures by use | Native: on a full card the textures the picture reads a lot lie in memory of their own and stay. What counts as a lot is clancy-larp's rule; where the line lies, the sorting and the ranks are Shiraz's. | `render/files_heat.rs`, `render/files_card.rs` |
| 4.1: no names in logs | Names, the way to Shiraz's and the game's folder, and addresses are left out of every log, crash report and the zip of them. In both renderers and the launcher. It takes the place of Darner's two ways of doing it. | `crates/larp-core/src/private.rs` |
| 4.1: new parts that stand back | After two bad ends in a row the next starts go without what is new, and it comes back if it wasn't to blame. In both renderers. | `crates/shiraz-fixes/src/careful.rs` |
| F10 menu | Shiraz 3.5's settings menu, rebuilt on native: 3.5's order, words and wine-red look, Picture and Controls pages, Reset to defaults. Darner's menu and logo are never painted. | `panels/f1/shiraz_menu.rs`, `panels/shiraz/` |
| F9 | Shiraz 3.5's performance panel, fed by native's numbers. | `panels/shiraz/perf_look.rs`, `panels/overlay/mod.rs` |
| Prepare Shaders | One button: the shader pack, then the pipelines play uses (after 3.8; all 115,000 before): what Native drew with, what Default drew with on this PC, and what a first run asks for. The rest is made while the game loads, never in play; an update remakes only the shaders that changed and reuses the rest; a stopped run goes on from where it was; 3.5's list of pipelines is used once. Darner's pack maker does the converting; Shiraz gives it a memory store per thread and the largest programs first. | `apps/start/src/main.rs`, `render/used.rs`, `render/prepare.rs`; Default notes what it uses in `larp-gpu/src/pipeline/created.rs` |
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
| Renderer choice | The launcher's Renderer row, on the Play page since 4.2, picks Default or Native; Play and Prepare Shaders run only the one picked, with no fallback, and each keeps its own shaders and data. | launcher `process.rs`, `process/compat.rs`, `process/native_run.rs` |
| Loop report | Every program but the pixel ones says which of its loops the limit stopped, into a buffer of Shiraz's in the processor's memory at a view slot of its own; the log names each loop once, and Benchmark mode's G4 counts them. Darner's converter had the store, behind a switch and at a slot native uses for something else. | `render/loops.rs`, `darner-pack` `set_card`, `darner-shader` `set_loop_report` |
| Frame rate in menus | 60 frames a second in the start menu, the pause menu, its map, saves and settings, on both renderers, through the game's own frame limit so that its clock follows; the game's own limit in play. | `crates/shiraz-fixes/src/menus.rs` |
| Stop | The launcher's Stop asks the game to close, waits for its saves, then ends everything the run started and says "Game stopped" only when no process of it is left. | launcher `process/closing.rs`, `system/ending.rs` |
| Logs that stay small | No log file passes 24 MB: older runs go first, then the middle of the run. Lines that repeat come less often. | `crates/larp-core/src/small_log.rs` |
| Shaders loaded in play | Windows' shader file is kept in the PC's memory, the driver's own compiling keeps to two threads while somebody plays, and what fades is drawn whole until its own pipeline is there. | `render/driver.rs`, `render/programs.rs` |
| Cars in view | (4.2: 40 places in place of 24, and a much nearer car takes the farthest one's.) A car of the traffic that the player can see is marked as one to stay, by the game's own function, and goes back to the game's own rule as soon as it is out of view. | `fixes/cars_in_view.rs` |
| Settings pages without the city | The pause menu's own frames say which stretches of a frame a menu has. While the game stands still behind its settings pages, the others are not recorded. The numbers' names are Darner's. | `settings_pages.rs` |
| Files read ahead | What the last sessions read of the game's files comes back into Windows' file cache while the drive has nothing to do. | `warm.rs` |
| Reads without an answer | A read that Windows doesn't answer for 5 seconds is named in the log and asked for once more; if reads wait for a reason of our own, the log says where and all readers are woken. | `held_reads.rs` |
| Hard disk reads | Reads start in the order they lie on the drive, one that has waited too long first and then those near it, so that all get through sooner; the log says how long they wait. What a read is for cannot be told from it. | `crates/shiraz-fixes/src/reads.rs` |
| Menu button | One press opens the menu and it stays open; a failed opening is tried again and noted in the log. | `crates/shiraz-fixes/src/menu_button.rs` |
| Clouds and fog | The three programs that march through clouds and fog, which took up to 23 ms of a frame on a GTX 1650: every number a step needs is read once and together, constants come from root registers, and what a ray no longer needs is not asked for. The picture is the same to the last bit on Windows' software card, which a test looks at. Written on LarpCity's exact forms. In both renderers. | `shaders/replace/air_march.hlsli`, `8bbcbda6`, `c7feccae`, `776d835d`, `render/renewed/marches.rs` |
| Room in mesh programs | A mesh program hands on only what its pixel program reads. One module for both renderers, which pairs take part, and what is remembered of them. The reading and writing of the containers in it is Tequila's. | `crates/shiraz-fixes/src/mesh_room.rs` |
| Card times by kind of work | The log's card times sorted by kind of work, layout changes apart. | `render/clock.rs` |
| Short presses | A pad's press that is over before the next frame still reaches the game. | `darner-input/src/short_press.rs` |
| Saves and settings of both renderers | One set of saves with backups, and the launcher's settings in Native's file and back. | launcher `shared_saves.rs`, `shared_settings.rs` |
| Slow motion in the log | A line when it begins and ends, with the upscaler, the frame generator and how textures that share memory are laid out. | `crates/shiraz-fixes/src/slow_motion.rs` |
| Launcher only | Prepare Shaders, then Play: how far the shaders and pipelines are shows in the launcher, in play too; no window, start-up advice or other notice of Darner's before or during the game, and no achievements of Darner's (its list, file, notices, page and words are out). | `render/prepare.rs`, `start.rs`, `panels/mod.rs` |
| Logging | Each thread's processor time, what lies between the card's lists, how long kept pipelines took to read, disk reads counted. | `render/busy.rs`, `render/clock.rs`, `system/reads.rs`, `system/ahead.rs` |

## Ported and changed

| Part | From | What Shiraz changed |
| --- | --- | --- |
| 4.2: mesh programs taken apart into the vertex programs they were (both) | SlopFactory 0.1.x (`mesh2vertex.py`), read in Visix 1.0.7 (both GPL-3.0-or-later) | The taking apart is close to theirs, inside each renderer's own converter. More programs that stay as they are when something in them isn't understood. |
| 4.2: no line through bright clouds with sharpening (both) | Darner `965dd4ff` | Taken as it is in Native. Default's own sharpening keeps its curve and its limits, with each colour by itself. |
| 4.2: pictures whose turn is over (Native) | Tequila, read in Visix | The find is theirs; it is joined to Shiraz's own rule for pictures that lie over one another. |
| 4.2: two more crash places (Default), a fence signalled once more (Default), half a pixel of shake for XeSS and a pad's presses (both), a second helper for a sound that runs dry (Native) | Mandy `05a824376`, `d84b64cc7`, `98e94cbd7`, `cb1b7d8d8`, `133ef09b4`, `30b4d72ed` | Close to the source, fitted to Shiraz's code. |
| 4.2: textures into the fullest block, a start with low addresses in many pieces (Native) | Vodka Continued `ab9a2d7e`, `436d603c` | The ideas; written for Shiraz's own code. |
| 4.2: light for the game's probes without ray tracing (Native) | Darner `2ecab05c`, `6abf3f3a`, `ee044498`, `7628c111`, `4bb7a86e` | Taken as it is, without a row in the settings. Joined with 3.8's guard against light that is no number, and every program of the light estimate made anew from the source here. |
| 4.2: 28 guards for things that are gone and lists that are full, no black specks beside bright lights (both) | VIcious Cycle 4.0 (`titleguards.cpp`, `by_hash_tables.cpp`, 40a846e, 20bfe76) | The places and the instructions are theirs, and a test holds the pieces to theirs byte for byte; how they are put there, switched and counted is Shiraz's. |
| 4.2: screens in daylight, bounded counts for particles, no squares on burning objects (Native) | PascalVODKA (hofnim), Suspect 2.1.0, Yotikz | As Default has had them (since 1.9.7, 3.2 and 4.0). |
| 4.2: twelve more crash places and a vehicle's wheels (both), light around shelves (Native) | Mandy 2.2.7 `8aa5ec8e3`, `56024e93f`, `d12057681`, `29c90f52c`, `ac613d16b` | Close to the source. The one about light is in Native alone, because Default's lighting stays as it is. |
| XeSS upscaling | Tequila's native renderer (recompdev/tequila) | Fitted to Darner's upscaler slots and Shiraz's settings; no DLSS note or step on cards without DLSS. |
| DittoSR frame generation | Shiraz 3.5's DittoSR library and `dittosr.ini`, on native's FSR frame generation path | Kept as a frame generator only, as in 3.5; 3.5's saved upscaler and generator carried over. |
| The game's list of pipelines | Mandy's `pipeline-recipes.bin` | Turned into native's own list, carried in the start program and written beside the pack, for Prepare Shaders and for play without it. |
| 14 fixes in the game's code | Mandy's classic renderer | Made into one crate both of Shiraz's renderers use, each fix with its own switch and none with a setting. |
| 4.1: XeSS frame generation beside the drawing | LarpCity `f68eda88` (JonasGMorsch, a branch LarpCity never merged) | The places in Intel's library are theirs. Written anew for both renderers, with a test that makes real frames on Windows' software card, and a way back if the card is lost. |
| 4.1: frame generation waits for the picture (Default) | Vodka Continued `a41228f0` (after xicvz) | Taken as it is. |
| 4.0: doors in sight, no model, sound effects, the loading screen's wait, textures near the camera | Mandy `0632053ef` (after Coroq), `8c0ff4c3e` (after PengVIn), `6a884d4ff` | Five changes in the crate both renderers use. The rule for textures goes together with Shiraz's own thinning by distance. |
| 4.0: a lock that is never given back, a task deleted at work, a thing without a type | Bedrock 0.9.1 `420813b` (after Tequila, PengVIn, Suspect and QFV) | Three more in that crate, close to the source. Default alone: rays that look at the game's own address, the rule for its lowest threads (Darner's), two shaders for decals (Yotikz's), all written into Shiraz's code. |
| 4.0: what is drawn once and kept is waited for (Default) | clancy-larp `45a05db`, `e4d137db` | Asked once for each shader, when it first comes. |
| 4.0: far trees that go missing for a picture (Default) | Mandy `528d15432` | Taken as it is; Native had it from Darner. |
| 4.0: less copied without Resizable BAR | Mandy `6ef00b432`, `86ae13541`, `9f87631c2` | Close to the source, under Shiraz's names. |
| 4.0: reads put into a stream at a bad moment, saves without a thread | Vodka Continued `a8a92705`, `147ba0ee` | Written into Shiraz's own reads and its end of the game. |
| 4.0: 24 marches through fog and clouds (Default), the local exposure (both) | Tequila `337da2c`, `b2c6155` | As they are in Default; Native's exposure opens its views by the title's tables. |
| 4.1: three of the sun's shadow programs in Default (`ab5455fc`, `be6ce5d8`, `922e1d0e`) | Tequila (0.7.2, and the two of every second pixel from before its `ba9b1267`) | The title's own edge, not Tequila's averaged one. The words of the mask are read as integers. |
| Pictures the frame no longer uses | Mandy `475b59b8d` | In place of Shiraz's first version; `SHIRAZ_NATIVE_STALE_AWAY` still turns it off. |
| Buffer heaps of 4 MiB, less in reserve | Mandy `27f063eba`, `9546fef0c` | With Shiraz's order, the fullest heap first. What no hole takes goes beside the card only on cards of 5 to 8 GB. |
| 4.1: buffer memory packed together on a full card | Tequila (Ememas07 `df9a9679`, `547263fb`), read in Visix `3991679`, `13b6207` (GPL-3.0-or-later) | The copying of tiles is theirs. When it is worth it, how much at once, menus before play and the wait for a quiet card are Shiraz's, with tests of their own. |
| 4.1: 29 places of the game's that end it are stepped over (both) | Mandy | The places and what to do at each are Mandy's; the handler is Shiraz's. |
| 4.1: values for work beside the drawing, changes behind short textures, a second packing order, saves past a leftover file (Default) | LarpCity 1.4.2 `92cafd9d8` (after Suspect 2.2.1), `1fb4a3534`, `c2a2d2e3b` (after Mandy), `4ba40b1ec` | The first two close to the source, the other two written for Shiraz's own code. |
| 4.1: a save is let end when the game is closed (both) | Mandy `c8bfdef05` | The find and the function that answers are Mandy's; the asking and the waiting are written anew. |
| 4.1: five small fixes in the game's code (both), and three of Native's in Default too | Mandy, `648b9a4a5` for the idea of the latter | Close to the source. |
| 4.1: more room for jobs that are waited for (both) | Darner `284e2daf` | Only one of its two pools: Shiraz has its own for the other. |
| 4.1: squares on the ground, save slots, memory for streaming, the RAM copies of textures, menus with a low limit, standstills (Native) | Darner `f474a841`, `e3934468`, `9d348036`, `bdacf9c0`, `8f64136b`, `cb407e52`, `35ce526b` | The waits only in the frames after such work are Shiraz's; the rest is close to the source. |
| 4.1: the shader maker ends with the game, and views looked through in batches (Native) | Mandy `834af9090`, `47714461c` (after Tequila `11402730`) | As they are. |
| 4.1: no memory for pictures that are only wiped | Vodka Continued `5cb024cd` (GPL-3.0-or-later) | Close to the source, with a count in the log. |
| 4.1: reflections without rays gather no light that they don't read | Tequila `079c7f9d` | As it is. |
| Memory, processor work, crash and picture fixes of 3.8 | Mandy, about 45 changes, named in the commits | Fitted to Shiraz's own handling of finished textures and heaps. A changed pack is remade once, only the programs that changed. |
| Pipelines the game makes only while playing; a heap is emptied only where all of it fits | Vodka Continued `23176d0`, #631 | Joined to Shiraz's own list of what fades; the check counts only textures somebody still has. |
| Six compute programs | LarpCity v1.4-rc.4 (five) and VODKA (one), as Shiraz 3.5 used them | Made into native's pack in place of the converted ones. |
| Helper lanes in wave reads | LarpRTX `74936197` (GPL-3.0-or-later), its find for loops near fires that hung NVIDIA cards | Written into Darner's converter (wave reductions and lane reads in pixel programs), and Prepare Shaders remakes only the pixel programs that read across lanes, once, instead of the whole pack. |
| Textures back on the card | Darner 12.27 `dadeba34`, 12.28 `439db16b` | The log says how much Windows has moved into ordinary memory. Since the version after 3.8 textures no longer move back by themselves (`DARNER_FETCH_BACK=1`), as in Darner. |
| Objects, scripts, car shadows, speed | Darner 12.27 `b20897c7`, `387409fd`, `bc59b57d`, `07804768`, `305be3cc`, `7fa130f9`, `c2eeaa63`, `d352e16c` | Taken as they were: twice the room for the world's objects and 60,000 named things, a script reading a missing object's field goes on, no second car shadow with FSR frame generation, faster recorder tables, what is drawn for the first time is there at once. |
| Unused pictures beside a full card | Darner 12.28 `0eae68c0` | Only pictures that are surely no part of the frame any more go, not all that nobody wrote for two minutes: some of those are read in every frame. |
| Texture heaps made in the background, one empty heap kept on a full card | Darner 12.28 `529881de`, `738fa445` | Written into Shiraz's own books of finished textures and heaps. |
| Memory given back on its own thread, shader fixes, faster sun shadow on NVIDIA, pipelines asked for together | Darner 12.28 `241408ad`, `e2781bed`, `52dcea8b`, `7d588130`, `2c56d6fb`, `ae9378c5`, `4155e0a7`, `2a0fab53`, `312967f6`, `8f43f8d4`, `201ff37a`, `878edf25`, `53b956af` | Taken as they were where they fit; a switch for the sun shadow. |
| Exposure fix | Tequila `f8be5fa3` | The sums wait until their histogram is empty. |
| Disk reads | Darner | Reads the engine stands still for go first. |
| Upscaler and frame generator choices | Darner | 3.5's saved upscaler and generator kept; no DLSS choices on cards without it; the menu's choices match the settings'. |
| Darner's own texts and folders | Darner | Every shown name, file and folder is Shiraz's, so an installed Darner is never read or written. |

## Ported as it was

Everything else under `native/` is Darner's (or TrueKeys') code as imported: the renderer, the shader converter and pack maker, the engine hooks, the
lighting (Darner's night and car lighting, which the user asked to keep), sound, pads and saves. The credits and licences of Darner, TrueKeys and
VODKA stay in the release.
