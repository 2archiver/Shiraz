# Shiraz's switches

These are Shiraz's own settings for testing and fine-tuning. **You don't need any of them to play.** The defaults are what Shiraz is tested with.

Most people should use the launcher or the in-game **F10** menu instead. Where a switch has a launcher or F10 setting, the tables say so.

**On this page:** [How to set one](#how-to-set-one) · [Set in the launcher](#set-in-the-launcher) · [Lighting and picture](#lighting-and-picture) · [Phone](#phone) · [Rain](#rain) · [Upscaling and frame generation](#upscaling-and-frame-generation) · [Loading and hard disk](#loading-and-hard-disk) · [Video memory](#video-memory) · [Crash guards and waits](#crash-guards-and-waits) · [Log lines](#log-lines) · [Folders and saves](#folders-and-saves) · [No longer used](#no-longer-used)

## How to set one

Each switch is an environment variable, read once when the game starts. Open PowerShell in your Shiraz folder, set the switch, then start the launcher from the same window:

```powershell
$env:SHIRAZ_PHONE_SCREEN = '0'
.\vodka-launcher.exe
```

It lasts until you close that window. To go back to the default, open the launcher the normal way.

- "On" means on unless you set the switch to `0`.
- Changing a switch that starts with `LARP_` can make Shiraz rebuild its shaders once.
- [CHANGELOG.md](../CHANGELOG.md) lists each version's switches, including a few that aren't here.

## Set in the launcher

The launcher sets these itself on every start and replaces any value of yours, so change them in the launcher. The variable is for starting `vodka.exe` directly, or from another launcher.

| Launcher setting | Variable | Default | What it does |
| --- | --- | --- | --- |
| Advanced → Reverse ReBAR | `SHIRAZ_RRB` | off | When video memory is nearly full, puts textures, copies and then geometry in the PC's memory (from Darner). |
| Advanced → Quick Start | `SHIRAZ_QUICK_START` | off | The loading screen waits for all shaders and says about how long that takes. On, it waits 30 seconds, or as many as you put here, from `5` to `3600`. |
| Advanced → Hardware ray tracing | `SHIRAZ_FORCE_NO_RT` | off | `1` uses Shiraz's lighting without ray tracing even on a DXR 1.1 card. In the launcher, that is Hardware ray tracing turned off. |
| Advanced → Benchmark mode | `SHIRAZ_BENCHMARK` | off | For testers on DXR 1.1 cards who send runs to activity.wtf. While it is on, no other switch here that changes the picture, the workload or the waits does anything. See [Benchmark mode](BENCHMARK.md). |
| Advanced → Clear discarded textures | `SHIRAZ_ZERO_DISCARDED` | on | Gives reused textures a clean start, as the console does (from LarpCity). |
| Game & Paths → Rain Fix | `LARP_RAIN_FIX` | on | VODKA's fix for missing rain in free roam. Without the launcher it is off unless you set `1`. |
| Always on, no setting | `LARP_CLAMP_HDR` | on | The fix for "galaxy" eyes and glass (from clancy-larp). Without the launcher it is off unless you set `1`. |

## Lighting and picture

The first seven rows only matter when Shiraz's lighting without ray tracing is running, which is automatic below DXR 1.1.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_NO_RT_DEFAULTS` | on below DXR 1.1 | `0` turns off Shiraz's automatic settings for cards without ray tracing: the next two rows and `LARP_FG_MIN_FPS`. |
| `LARP_SOFT_RT`, `LARP_SOFT_RT_MISS` | `1` below DXR 1.1 | Runs ray-traced programs with every ray missing, so what reads them gets sane values. |
| `LARP_RDNA1_AMBIENT` | `0.85` below DXR 1.1 | Strength of the indoor light estimate. |
| `SHIRAZ_INDOOR_LIGHT` | `1.08` | Multiplies that strength, from `0.5` to `1.5`. `1` is the 2.1 look. |
| `SHIRAZ_GI_BOUND` | `2.5` | How far the game's own probe light may go over the estimate, from `1` to `16`. `4` is the 2.1 limit. |
| `SHIRAZ_AMBIENT_DETAIL` | `1` | A little more shape in the indoor light, from `0` to `1`. `0` is the 2.1 look. |
| `SHIRAZ_CUTSCENE_DETAIL` | on | Cutscenes use the game's own draw distance and vehicle detail, whatever you chose. `0` keeps your choice. |
| `LARP_ANISOTROPY` | `16` | Least anisotropic filtering, from `2` to `16`, for sharper ground at a distance. `title` keeps the game's own. |
| `LARP_HAIR_TILE_SHADOWS` | on | `off` lets backlit hair glow, as the game draws it at its low ray tracing setting. |
| `LARP_LOCAL_WAVE_BODY` | on | `0` runs the hair shadow checks as before 2.0. |
| `LARP_SHADOW_UINT` | on | `0` reads the shadow tile lists as before 1.9.8. |
| `LARP_SUN_TILE_PACK` | on | `0` leaves sun shadow tile packing as before 2.4. |
| `LARP_CUBE_ARRAYS` | on | `0` reads distant streetlamp light as before 2.4. |
| `LARP_EXPOSURE_WAIT` | on | Waits before the game adds up its exposure, to stop a white picture. |

## Phone

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_PHONE_SCREEN` | on | `0` leaves the phone screen as 1.9.7 had it. |
| `SHIRAZ_PHONE_SCREEN_REACH` | `3` | How soon after the phone's body a screen must be drawn to count as the phone's, from `1` to `8`. `1` is the rule before 2.9. |
| `SHIRAZ_PHOTO_LAYOUT` | on | Reads phone camera photos at their real row spacing (from clancy-larp). |

## Rain

The main one, [Rain Fix](#set-in-the-launcher), is in the launcher.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_RAIN_IN_MISSIONS` | on | `0` leaves falling rain to the game in missions and cutscenes, as in 2.3. |

## Upscaling and frame generation

Choose these in the launcher or F10. The switches only adjust how they behave.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_XESS_SHARPEN` | on | Sharpens XeSS's picture as much as FSR's. `0` leaves it unsharpened, as in 2.2. |
| `SHIRAZ_FG_RESET_KEPT` | on | Shows the game's own picture at a camera cut, so a generated one can't hold the old shot. |
| `LARP_FG_MIN_FPS` | `25` below DXR 1.1 | Frame generation steps aside under this many real frames a second. Off on other cards unless you set it. |

## Loading and hard disk

| Variable | Default | What it does |
| --- | --- | --- |
| `LARP_HARD_DISK_READS` | on | Uses extra read workers when the game is on a hard disk. |
| `SHIRAZ_DISK_ORDER` | on | On a hard disk, takes reads in the order they sit on the disk (since 3.9 in Native too). One that waited 1.5 seconds goes first, with those that lie near it. |
| `SHIRAZ_READ_MERGE` | on | On a hard disk, reads waiting parts of a file that sit close together in one go. `0` reads each alone. |
| `SHIRAZ_QUICK_READS` | on | Reads that need no disk skip the queue. `0` queues them, as before 2.0. |
| `LARP_DSTORAGE_BARRIER_PRIO` | on | Streaming reads go oldest first, and a read the game is waiting on goes ahead (VODKA 0.9.1). |
| `LARP_TEXEVENTS_DEFER_BLOCKED` | on | A texture whose data isn't ready holds up only reads of its own address (VODKA #2796). |
| `SHIRAZ_DRIVER_CACHE_WARM` | on | On NVIDIA with Spare RAM on, has the driver read its shader cache file while the game loads, not at the first new shader in play (after VIcious Cycle). `0` leaves it to the first new shader. |
| `SHIRAZ_LATE_PIPELINE_WAIT_MS` | `250` | How long, in milliseconds, something in the world waits for a new shader before it is skipped for that frame. `0` waits as long as it takes. |

## Video memory

| Variable | Default | What it does |
| --- | --- | --- |
| `LARP_GEOMETRY_CHUNK_MB` | `0.25` on small cards, else `4` | Size in MB of each streamed geometry chunk: `0.25`, `0.5`, `1`, `2` or `4`. `1` is 3.0's size on small cards. |
| `SHIRAZ_GEOMETRY_HEAP_MB` | `2` | Size in MB of the memory blocks that hold geometry chunks under 1 MB: `1`, `2` or `4`. A block goes back only once it is empty, so smaller ones go back more often. `4` is 3.4's. |
| `LARP_ALLOCATOR_RESETS` | `1800` | After how many uses a block of the driver's command memory is let go and made again, so it shrinks back to what a frame needs. `0` keeps them for the whole run, as 3.4 did on Windows. |
| `SHIRAZ_GEOMETRY_COMPACT` | in menus | Moves geometry out of half-empty blocks of video memory so they can be given back, while the game is paused and only a menu is drawn. `1`: in play too, as 3.3 did. `0`: never, as 3.4 to 3.9. |
| `SHIRAZ_DARNER_RANKS` | off | `1` uses 3.3's order for what Windows moves off the card first when it runs out (from Darner). 3.4 uses 3.2's again. |
| `SHIRAZ_FED_HEAP_HIGH` | on (3.6) | Keeps the card's copy of the game's graphics heap (about 174 MB, read by every frame) at high priority, so Windows moves other memory off a full card before it (from Vodka Continued, after Darner). `0` leaves it one step lower, as 3.5 did. |
| `SHIRAZ_RAY_SCENE_REST` | on (3.6) | On a card without ray queries (like the GTX 1650), where every ray misses, the game stops preparing its scene for the rays each frame, as it does in its menus, since nothing reads it (from Coroq). Only on game build 1.0.2.1 with its code exactly as expected. `0` has the game prepare it every frame, as 3.5 did. |
| `SHIRAZ_UPSCALER_HEAPS` | off (3.6) | Older renderer only. `1`: XeSS and XeSS frame generation take their memory for a frame's own work from heaps Shiraz makes, one step above the normal priority. They go back to normal by themselves if Windows starts moving high priority memory or frames stay very slow. Off by default, as the raised heaps can go past a 4 GB card's budget. |
| `SHIRAZ_BUFFER_HEAP_DRAIN` | on (3.6) | When the layer's card heaps for the frame's buffers hold more than two heaps' worth free for 20 seconds, the emptiest one takes no new buffers and is released once its last buffer goes. `0` keeps them as 3.5 did. |
| `SHIRAZ_COMPACT_BACKOFF` | on | `0` moves textures between memory blocks as 1.8.1 did, even when it frees nothing. |
| `SHIRAZ_UPLOAD_CHANGED` | on | Sends only the parts of a buffer that changed. `0` sends it whole. |
| `SHIRAZ_ALIAS_SYNC` | on | A texture that takes over shared memory waits for the work before it, a likely cause of shadow flicker. |
| `SHIRAZ_ALIAS_LATE_VIEWS` | on | `0` stops clearing old views of textures let go after a mode change, as in 2.1. |
| `SHIRAZ_RRB_MARGIN_MB` | a tenth of the budget, at least `512` | With Reverse ReBAR on, how much video memory to keep free. |
| `SHIRAZ_RRB_KEEP_MB` | `2048` | With Reverse ReBAR on, how much of the PC's own memory to keep free. |

## Long session fixes

New in 3.4, aimed at the slowdown late in long sessions and the start on top of your car. They have no setting. Only the first world wait is on: the others change how video memory is used, and 3.4 goes back to 3.2's handling after 3.3 could drop to 3 fps, so they wait for logs of their own. None of them works while Benchmark mode is on, and the log says at launch which ones are on.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_FAR_TEXTURES` | off | `1` puts the game's most distant texture detail in its own memory blocks, which Windows moves off the card first when it runs out. |
| `SHIRAZ_LAZY_TWINS` | on (3.5) | Makes the spare copy of a depth texture only when the game first needs it, not straight away (from SHADDER 12, after AMER). `0` makes them straight away, as 3.4 did. |
| `SHIRAZ_FIRST_WORLD_WAIT` | on | On the first load after starting, holds the game for at most 15 seconds until the disk has nearly caught up: at the first world frames and where the first load's camera starts and hands you control, at most four times and 30 seconds in all, and never once you are in play (3.6). `0` turns it off. |
| `SHIRAZ_REFUSE_SMALL_TEXTURE_PAGES` | off | `1` turns down the game's asks for a whole 2 MB page for a texture under 64 KB (from OceanDrive). Off until a run shows the game copes; the log counts them either way. |
| `SHIRAZ_BUFFER_AHEAD` | off | `1` copies buffers the game has just written in the background, so a draw finds its copy ready (Shiraz's own version, after Vertex). Off: it isn't aimed at the slowdown. |

## Crash guards and waits

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_SCRIPT_NULL` | on | Answers a mission script's call on something that is gone, instead of crashing (from Darner). |
| `SHIRAZ_POOL_RACE_FIX` | on | Waits for the game's memory pools to be set up, which could stop the game at launch (from Darner). |
| `SHIRAZ_QUEUE_PUT_YIELD` | off | `1` has threads waiting for a turn in the game's queues give up their CPU core (from clancy-larp). On in 3.3, off again in 3.4. |

### Fixes in the game's own code (3.8, both renderers)

From Mandy. All are on, and `0` turns one off. Each changes the game's code only where it is exactly what it was made for (1.0.2.1).

| Variable | What it does |
| --- | --- |
| `SHIRAZ_POOL_FULL_NULL` | A pool with nothing left answers "nothing" and the game goes on, where it stopped itself. |
| `SHIRAZ_CHILD_GUARD` | A part of an object that is gone is left out instead of being called. |
| `SHIRAZ_LATE_UNSUBSCRIBE` | Leaving a list that is just being taken down is safe. |
| `SHIRAZ_SLOT_POOLS` | Two small pools hand out each slot once, and more when all are out. |
| `SHIRAZ_LIST_SEARCH` | A search for something no longer drawn ends, where it went on for good. |
| `SHIRAZ_DETAIL_POINTS` | A vehicle's detail points stay as many as there is room for. |
| `SHIRAZ_SPARE_JOBS` | More jobs than the game's own pool has. |
| `SHIRAZ_LATE_MARK` | An entry counts as there once it is made, not before. |
| `SHIRAZ_TEXTURE_ROOM` | Room for more than 40,000 texture records. |
| `SHIRAZ_RESET_PASS` | A pass is made again only where what it is made from is there. |
| `SHIRAZ_BROKEN_HALVES` | Things fixed to an object that breaks in two go over only by bones the other half has. |
| `SHIRAZ_MISSING_PART` | A deadly hit on somebody without the part that remembers it is left out. |
| `SHIRAZ_SCRIPT_END` | A session's scripts are cleared until none is left. |
| `SHIRAZ_DRAW_RECORDS` | Default only: room for more draw records. |
| `SHIRAZ_CONSTANT_ROOM` | Default only: more room for materials' constants. |
| `SHIRAZ_RECORD_SET_GUARD` | Default only: record sets don't grow past what their sizes hold. |

`SHIRAZ_JOBPOOL_SCALE=<n>` gives the frame's job pool n times its room (off). `SHIRAZ_JOBPOOL_LOG=1` and `SHIRAZ_CONSTANT_ROOM_LOG=1` log how full two of them get.

`SHIRAZ_FULL_AHEAD_OF_COPIES=0` (Default) lets a pass run without waiting for the copies it reads from, as 3.7 did.

`SHIRAZ_LAND_EACH=0` (Default) has the game wait for all the work the card has finished to be taken in, as 3.7 did, not only for the part it asked about (from LarpCity).

## Log lines

These only change what the log says.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_GAME_SPEED_LOG` | on | Game time against real time, every 30 seconds. |
| `SHIRAZ_CPU_THREADS` | on | The busiest threads, every 30 seconds. |
| `SHIRAZ_HOT_THREAD` | on | When one thread uses 40% of a core or more, where its time goes (the game's code, Shiraz's or the driver's), every 30 seconds. |
| `SHIRAZ_HEAT` | on | Graphics card temperature and clocks, and CPU speed, every 30 seconds. |
| `SHIRAZ_NOPOOL_LINE` | on | What holds video memory outside Shiraz's own pools (from Tequila). |
| `SHIRAZ_RAIN_DRAWS` | on | What is drawn only while it rains. |
| `LARP_THIN_TRACE_MS` | `200` | Writes a timeline when the command-list threads are waited on for this many milliseconds. `0` turns it off. |

## Folders and saves

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_DATA_DIR` | in `%LOCALAPPDATA%\Shiraz` | Moves settings and saves. In the launcher, use **Settings → Game & Paths**. |
| `SHIRAZ_CACHE_DIR` | in `%LOCALAPPDATA%\Shiraz` | Moves the shader cache. In the launcher, use **Settings → Game & Paths**. |
| `SHIRAZ_IMPORT_LARP_SAVES` | off | `1` copies larp or VODKA saves in once, if Shiraz has none yet. The originals aren't changed. |
| `SHIRAZ_NATIVE_DATA_DIR` | `%LOCALAPPDATA%\Shiraz\native\data` | Moves the native renderer's saves and settings. (3.6) |
| `SHIRAZ_NATIVE_CACHE_DIR` | `%LOCALAPPDATA%\Shiraz\native\cache` | Moves the native renderer's pipeline cache. (3.6) |
| `SHIRAZ_NATIVE_STALE_AWAY` | on | Native renderer: textures surely no longer part of the picture get Windows' lowest priority to stay on the card. `0` leaves them. (3.6) |
| `SHIRAZ_NATIVE_XESS_PATH` | Shiraz's `xess` folder | Native renderer: the folder with `libxess.dll` for XeSS upscaling. (3.6) |
| `SHIRAZ_EXPOSURE_WAIT` | on | Native renderer: the exposure's sum waits for its emptied histogram, against a white flash when turning into the sun. (3.6, from Tequila) |

## No longer used

| Variable | What happened |
| --- | --- |
| `SHIRAZ_RAIN_STRENGTH` | Does nothing since 2.6, when Rain strength was taken out of F10. It made no visible difference on a GTX 1650. |

## Native renderer

The launcher sets `SHIRAZ_PREPARE_ONLY`, `SHIRAZ_IMPULSE` and `SHIRAZ_BENCHMARK` itself on every start, from its own settings.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_PREPARE_ONLY` | unset | Set by Prepare Shaders to a progress file: the game compiles the pipelines play waits for, writes its progress there and ends, with no window. |
| `SHIRAZ_IMPULSE` | from Accurate Xbox Vibration | `1` or `0`: 3.5's trigger rumble on or off. `SHIRAZ_IMPULSE_STRENGTH` (percent), `SHIRAZ_IMPULSE_CAR=0` (none in cars) and `SHIRAZ_IMPULSE_OFF` come from the launcher's other vibration settings. |
| `SHIRAZ_BENCHMARK` | off | Benchmark mode: the receipt in the log, and a draw waits for its pipeline as long as it takes, the game's mesh programs draw its shapes, and no light job is left out. See [Benchmark mode](BENCHMARK.md). |
| `SHIRAZ_FRESH_AS_TITLE` | on | New memory on the card for a buffer begins with the game's own bytes there, not another buffer's. `0` turns it off. |
| `SHIRAZ_TILES_FIRST` | off | `1`: a buffer's new card memory comes from the first heap with room, as Darner does, not the fullest. |
| `SHIRAZ_IDLE_HEAPS_FIRST` | on | `0`: buffer heaps with nothing in them keep the usual place in what stays on the card. |
| `DARNER_PC_CONTROLS` | Shiraz | `truekeys` uses TrueKeys (by FiveNine) for the keyboard and mouse, with its own pictures in the button prompts. Unset: Shiraz's own controls and 3.5's prompts. |
| `SHIRAZ_NATIVE_DATA_DIR` | `%LOCALAPPDATA%\Shiraz\native\data` | Moves the native renderer's saves and settings. (3.6) |
| `SHIRAZ_NATIVE_CACHE_DIR` | `%LOCALAPPDATA%\Shiraz\native\cache` | Moves the native renderer's pipeline cache. (3.6) |
| `SHIRAZ_NATIVE_STALE_AWAY` | on | Textures surely no longer part of the picture get Windows' lowest priority to stay on the card. `0` leaves them. (3.6) |
| `SHIRAZ_NATIVE_XESS_PATH` | Shiraz's `xess` folder | The folder with `libxess.dll` for XeSS upscaling. (3.6) |
| `SHIRAZ_EXPOSURE_WAIT` | on | The exposure's sum waits for its emptied histogram, against a white flash when turning into the sun. (3.6, from Tequila) |

### New in 3.8

Most are from Mandy, so they keep their `DARNER_` names. All of this is on by itself. The full list is in [PC_RENDER.md](../native/docs/PC_RENDER.md).

| Variable | What it turns off |
| --- | --- |
| `DARNER_PC_RENDER_FRAMES_ON_CARD=0`, `DARNER_PC_RENDER_PAGES_ON_CARD=0` | What every frame reads lying on a card without Resizable BAR. |
| `DARNER_HOST_CACHE=0` | Textures that leave a full card waiting in the PC's memory for 30 seconds. |
| `DARNER_PIPELINES_SOON=0` | Compiling a pipeline when the game makes it, not at its first draw. |
| `DARNER_PIPELINES_KIN=0` | Compiling, before play, the forms the game only makes while playing. |
| `DARNER_RAY_SCENE_REST=0` | Leaving out the scene for the rays with ray tracing off. |
| `DARNER_ROOM_IN_HEAPS=0`, `DARNER_FILES_AGAIN=0` | Counting free room in the textures' heaps as room; using a texture that was let go for the next one of its shape. |
| `DARNER_STREAM_RAISE_EARLY=1`, `DARNER_OTHERS_MB=0` | Streaming budgets that follow what a small card really has free. |
| `DARNER_FG_SIGNS=0` | Waypoints and other signs of the world moving in every picture with FSR's or DittoSR's frame generation. |
| `DARNER_PARTICLES_BOUND=0` | The most particles a card is given at once. |

### New in 3.9

The first four are for the Default renderer (`SHIRAZ_XESS_OWN_MEMORY` for both), the others for Native unless the row says so, from Darner v2026.12.28.01 but for those that begin with `SHIRAZ_`.

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_XESS_OWN_MEMORY` | on | XeSS and its frame generation work in memory of Shiraz's that Windows keeps on the card with the picture's own. `0`: in memory they make themselves. |
| `SHIRAZ_ALIAS_REUSE_HEAP` | on | After a change of the upscaler or its mode the game's shared picture memory goes into the block that is there. `0`: a second block is made beside it, as up to 3.8. |
| `SHIRAZ_ZERO_DISCARDED` | on | Now empties only what the console empties. `all`: also textures that only shaders write, as up to 3.8. `0`: none. |
| `LARP_RESIDENCY_ALIAS_POOL` | on | A shared block that was replaced is now the first to leave a full card. `0`: Windows decides, as before. |
| `SHIRAZ_NATIVE_SUN_PROGRAM` | on | `0`: the sun's shadow where casters let coloured light through is worked out by the game's own program, not the faster one for NVIDIA cards. |
| `DARNER_FETCH_BACK` | off | `1`: textures move into new memory by themselves after Windows took some of the card's, as in 3.7 and 3.8. |
| `DARNER_MAKE_ROOM` | on | `0`: textures nobody shows don't leave more of the card free while Windows has some of it outside. |
| `SHIRAZ_PREPARE_ALL` | off | Native: `1` has Prepare Shaders and Play wait for every pipeline the game has (115,000), as 3.8 did, and not only for those play uses. |
| `SHIRAZ_PREPARE_REST` | on | Native: the pipelines play has not used yet are made by a process of its own while the game loads and shows its menus, and never in play. `0` turns that off. |
| `SHIRAZ_NATIVE_DRIVER_THREADS` | on | Native: while you play, the graphics driver's own compiling keeps to two processor threads, and gets all of them when a draw waits for it. `0`: it may use all of them always, as before. |
| `SHIRAZ_CARS_IN_VIEW` | on | Both renderers: a car the game wants to clear stays while you can see it. `0`: the game's own rule. |
| `SHIRAZ_BESIDE` | the card is asked | Both renderers, on processors with up to 12 threads: the game does part of its computing beside its drawing, as on the consoles, with its own five recording threads. While you play, all of it, a part of it and none take turns, and what made frames shorter stays (kept for the next start, and looked at again until the same has come out three times in a row; a PC that was never asked begins with none). `1`: all of it, always. `early`: the part of it. `0`: none, and as many recording threads as before 4.1. A number of recording threads that somebody asked for comes first. |
| `SHIRAZ_XESS_FG_QUEUE` | on | Both renderers: XeSS frame generation makes its pictures on a queue of its own, beside the next frame. Only with the library of XeSS SDK 3.0.2, which Shiraz brings. `0`: on the queue that draws, as before 4.1. |
| `SHIRAZ_EMPTY_JOBS` | on | Both renderers, on cards without ray tracing: the small jobs that shade what rays hit are left out where the card itself has said, over seconds, that they have nothing to do. One that has something to do brings all of them back. The log has a line on it every three minutes. `0`: all of them run. |
| `SHIRAZ_DENSER` | on | Native, on a full card: what lies in the emptiest pieces of buffer memory moves into the holes of the others, and those pieces go back to the card. Mostly in menus; in play at least 128 MB have to come back for it, at most every three minutes. The log says how much each time. `0`: nothing moves. |
| `SHIRAZ_BUFFERS_ON_CARD` | on | Default: up to 320 MB (512 on cards over 4 GB) of the game's buffers that the card reads all through a frame are kept on the card, also where its memory is full. `0`: they go to the PC's memory there, as from 1.7.2 to 4.0. Off with Reverse ReBAR. |
| `SHIRAZ_RESTING` | on | Default, on a nearly full card: pictures that nothing has used for 20 seconds of play lose their rank, so Windows moves them off the card before what each frame needs. The first use gives the rank back. Off in Benchmark mode. The card memory line says how many rest (`at_rest`). `0`: they keep it. |
| `SHIRAZ_ALIAS_PIECES` | on | Default: the memory the game's drawing targets share is in pieces of about 16 MB, and on a nearly full card those that nothing has used for 20 seconds of play lose their rank. `0`: one block, as in 4.0. Off in Benchmark mode. |
| `SHIRAZ_SHAPES` | measured | Both renderers, NVIDIA: the game's mesh programs are drawn with the vertex programs in them. Unset, the two ways take turns in play and the faster one stays; it's remembered beside the shader cache (`shapes-default.txt`, `shapes-native.txt`; delete it to measure again). `1`: always the vertex programs, on any card. `0`: the mesh programs. |
| `SHIRAZ_NATIVE_FAMILIES` | on | Native: when two parts of one effect wait for their shaders in a short time, the effect's other shaders are compiled side by side with them. `0`: one after the other, as each is drawn. |
| `SHIRAZ_NATIVE_LATE_SHAPES` | on | Native: in play, a shape in the world whose shader is still being compiled is left out after a quarter of a second at most (all in a frame together) until it's there. `0`: the game stands still for up to five seconds each time. |
| `SHIRAZ_EARLY_COPIES` | measured | Default, NVIDIA: what the game writes for a frame is copied to the card on a queue of its own while the card still draws, not at the start of the frame. Unset, the two ways take turns in play and the faster one stays; it's remembered beside the shader cache (`early-copies.txt`; delete it to measure again). `1`: always early. `0`: always with the frame. |
| `SHIRAZ_GONE_THINGS` | on | Both renderers: what's gone when the game asks for it (a model, a person, a vehicle, a part, a body that was hit) counts as gone, where the game ended. `0`: the game's code. (VIcious Cycle) |
| `SHIRAZ_FULL_LISTS` | on | Both renderers: a search of a full table ends, and a list with no room turns away what comes, where the game stood still or ended. `0`: the game's code. (VIcious Cycle) |
| `SHIRAZ_GIVEN_BACK` | on | Both renderers: one thread at a time goes over what the game gives back, so that nothing is freed twice. `0`: the game's code. (VIcious Cycle) |
| `SHIRAZ_SCRIPT_READS` | on | Both renderers: a script of the game that reads, copies or writes through nothing goes on, with 0 for what it read. `0`: the game ends, as it would. (Coroq, Mandy, LarpCity, Darner) |
| `SHIRAZ_NOBODY_THERE` | on | Both renderers: a wheel whose ground is gone stands on still ground, and a hit for somebody who can't react is thrown away. `0`: the game's code. (larp-more-better, Darner) |
| `SHIRAZ_MENU_PAGES` | on | Both renderers: a menu page that moved to another screen forgets the animation it had on the last one. `0`: the game's code. (PengVIn) |
| `SHIRAZ_GIVE_BACK_ROOM` | on | Both renderers: 262,144 places instead of 40,000 for what one frame gives back; the game never looks whether there is room. `0`: the game's lists. (Coroq) |
| `SHIRAZ_MORE_ROOM` | on | Both renderers: more places for what stands in the world, for objects near you and for things by name; the game stops itself where one is full. `0`: the game's numbers (Native keeps its own for the last two). (Mandy, Darner) |
| `SHIRAZ_VEHICLE_BUFFERS` | on | Both renderers: no vehicle is twice in the lists of the vehicles' memory, and a search in them always ends. `0`: the game's code. (larp-more-better) |
| `SHIRAZ_SAVE_WAIT` | on | Both renderers: above 30 fps a save waits as long for its memory as at 30. `0`: 100 frames at any speed. (larp-more-better's find) |
| `SHIRAZ_NATIVE_BACK_FIRST` | on | Native, on a full card: a picture that comes back to it, like the map's, gets its place before others do. `0`: Windows puts it where there is room, which may be outside the card. |
| `SHIRAZ_NATIVE_TURNS` | on | Native, on a full card: pictures the game lays over one another leave the card ten seconds after their turn is over. `0`: only by the older rules, minutes later. |
| `SHIRAZ_COMPUTE_PAGES`, `SHIRAZ_TEXTURE_OVERLAPS`, `SHIRAZ_ALIAS_REPACK` | on | Default: three changes after LarpCity 1.4.2: values for lighting work beside the drawing are sent with it, a change reaches a long texture behind a short one, and the drawing targets of the game's own upscaler are packed in the smaller of two orders. `0` leaves one out. |
| `SHIRAZ_TEXTURES_BY_USE` | on | Native, on a full card: textures the picture reads a lot lie together and stay, the others leave first. `0`: Windows chooses, as in 4.0. |
| `SHIRAZ_CAREFUL` | on | Both renderers: after two crashes or card hangs in a row the next five starts go without what is new in this version. `0`: never. A switch of a new part set to `1` keeps that part. |
| `SHIRAZ_WHEEL_CONTACTS` | on | Both renderers: what a vehicle's wheels touch is let go of once, also when two threads do it at the same time. `0`: the game's code. (Mandy) |
| `SHIRAZ_DRAWN_BESIDE` | on | Native: a thing drawn beside its own place, as on a shop's shelf, doesn't count as moving, so the light around it doesn't flicker. `0`: the game's code. (Mandy) |
| `SHIRAZ_PROBE_LIGHT` | on | Native without ray tracing: the game's light probes get the light last seen where they look, not the sky's. `0`: the light of 4.1. |
| `SHIRAZ_BEAT` | on | Both renderers: long frames that come at even distances get a line in the log, with what took longer in them. `0`: no such line. |
| `SHIRAZ_STUCK_START` | on | Native: a start that shows nothing and has stopped moving says so after 90 seconds and offers to start again; the log says where it stands. `0`: neither. |
| `SHIRAZ_FAULT_GUARD` | on | Both renderers: 43 known places where the game's own code reads what is gone are stepped over. `0`: they end the game. `SHIRAZ_FAULT_GUARD_SKIP` with places (hexadecimal, commas) leaves single ones out. |
| `SHIRAZ_SAVE_LET_END` | on | Both renderers: a save the game is making as you close it is waited for, 4 seconds at most. `0`: it isn't. |
| `SHIRAZ_JOB_ROOM` | on | Both renderers: four times the room for jobs the game waits for (Darner). `0`: as the game has it. |
| `SHIRAZ_BATCH_FILL`, `SHIRAZ_SOUND_FLAGS`, `SHIRAZ_FILE_BLOCKS`, `SHIRAZ_SLEEP_MARK`, `SHIRAZ_ASSET_STOP` | on | Both renderers: five small fixes in the game's code from Mandy. `0` leaves one out. |
| `SHIRAZ_NATIVE_FIXES` | on | Default: three fixes in the game's code that only Native had. `0` leaves them out. |
| `SHIRAZ_MENU_BUTTON` | on | Both renderers: a press of the menu button counts once, also while the menu is still on its way. `0`: every press goes to the game. |
| `SHIRAZ_PAD_TAPS` | on | Both renderers: a pad's button pressed and let go within one frame is there in the next (Default: from LarpCity). `0`: only what is down when the game looks. |
| `SHIRAZ_LATE_PASS` | on | Both renderers: the thread that asks for sharper textures gets a processor in short bursts when it is late (the find is qfv's). `0`: never. |
| `SHIRAZ_WORLD_CLEAR`, `SHIRAZ_LIGHT_CACHE_CLEAR` | on | Both renderers: the two fixes in the game's code from Mandy. `0` leaves one out. |
| `SHIRAZ_ALIAS_STRICT_TILES` | off | Default: `1` lays the shared picture memory out in the smaller way of 2.8 to 3.8 with the game's own upscaler too. Saves about 260 MB, and focus can look blocky. |
| `SHIRAZ_SAVES_DIR` | set by the launcher | Native: the folder both renderers keep their saves in. Without it Native has its own. |
| `SHIRAZ_MENU_RATE` | `60` | Both renderers: the most frames a second while the start menu, the pause menu, its map, saves or settings are up, where you chose no frame rate. 30 to 120; After 20 s without a touch the game's own is back until the next one. `0`: the game's own, as before. |

`SHIRAZ_NATIVE_STALE_AWAY=0` now also keeps pictures the frame no longer uses from moving to the PC's memory on a full card.

### New in 4.0

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_WARM_FILES` | on | Both renderers, on a hard disk: the parts of the game's files your last sessions read come back into Windows' file cache while the game wants nothing of the drive. It needs about 9 GB of free memory to begin. Off in Benchmark mode. `0`: off. |
| `SHIRAZ_HELD_READS` | on | Both renderers: a read of the game's files that Windows hasn't answered for 5 seconds is named in the log, and asked for again after 12 and 30 seconds. After 10 seconds Native says on the screen that it waits for the drive. `0`: off. |
| `SHIRAZ_SETTINGS_PAGES` | on | Both renderers: while the game is paused, stands still and draws the city behind its settings or save pages all the same, only what its pause menu's frames have is drawn. Everything as soon as the camera moves or the pause ends. If a run ends while something is left out, the next one draws everything. Off in Benchmark mode. `0`: off. |
| `SHIRAZ_LOADING` | on | Both renderers: the thread that loads the game doesn't wait for the loading screen's next picture. `0`: it does, as the game has it. |
| `SHIRAZ_MANY_DOORS` | on | Both renderers: more than 255 doors and windows in sight are counted right, where the game's loop had no end. `0`: the game's code. |
| `SHIRAZ_NEAREST_VEHICLE` | on | Both renderers: a vehicle whose model is just gone is left out of the search for the nearest one, where the game ended. `0`: the game's code. (After Darner and DarlingLucia) |
| `SHIRAZ_NO_MODEL` | on | Both renderers: asked whether no model is loaded, the game answers no and doesn't end. `0`: the game's code. |
| `SHIRAZ_SOUND_EFFECTS` | on | Both renderers: an effect a sound bus keeps isn't freed, and a freed one isn't put back. `0`: the game's code. |
| `SHIRAZ_STEP_LOCKS` | on | Both renderers: a step of a character's movement that is dropped halfway gives its lock back, and a lock nobody gives back for 15 seconds is given on. `0`: the game's code, which can freeze there. (Bedrock, after Tequila) |
| `SHIRAZ_TASK_END` | on | Both renderers: no task is deleted while another thread works on tasks. `0`: the game's code. (Bedrock, after PengVIn) |
| `SHIRAZ_NO_TYPE` | on | Both renderers: something no table of the game's knows has no type, and doesn't end the game. `0`: the game's code. (Bedrock, after Suspect and QFV) |
| `SHIRAZ_LOW_THREADS` | on | Default: the game's threads of the two lowest priorities (finding the way for people and cars, loading the world) run just below normal. `0`: as low as the game asks. Native's is `DARNER_TITLE_PRIORITIES`. |
| `SHIRAZ_RAYS_IN_ORDER` | on | Default, on ray tracing cards: rays look at the game's own address for a scene Shiraz doesn't know to be built yet. `0`: they find nothing for that frame, as up to 3.9. |
| `SHIRAZ_MESH_ROOM` | on | Both renderers, NVIDIA cards: a mesh program hands on only what its pixel program reads. `0`: every program stays as it is. `all`: also pairs where little is saved. |

### New in 4.1

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_NATIVE_DRIVER_LEARNS` | off | Native: `1` lets the graphics driver compile shaders again beside the game, as in 4.0. Windows grants the request to stop that only with Developer Mode on; Default has made it since 2.7 (`LARP_D3D12_BG_MODE`). |
| `SHIRAZ_CARD_LOOK` | on | Default: every three minutes of play the log has a line that says what the card spent eight frames on. `0`: it has none. (`LARP_CARD_TIMES=1` sums all the time, and costs fps.) |

### New after 4.2

| Variable | Default | What it does |
| --- | --- | --- |
| `SHIRAZ_TEXTURE_SPREAD` | on | Default: when many streamed textures arrive at once, they go to the card over a few frames, not all in one. `0`: all in one, as up to 4.2. |
| `SHIRAZ_SHORTER` | on | Native, NVIDIA cards: 79 of the game's own light, shadow and glass programs run in a shorter form that draws the same picture. `0`: the game's own, as up to 4.2. One or more program numbers with commas between: all but those. |
| `SHIRAZ_EARLY_LISTS` | on | Native: eight or more finished lists of a frame go to the card when the next one isn't done yet, so the card doesn't wait for 32. `0`: 32, as the game has it. |
| `SHIRAZ_WATER_CLOCK` | on | Both: small water at the shore and in pools moves by the time a frame took, a thirtieth of a second at the most. `0`: a thirtieth in every frame, as the game has it, so twice as fast at 60 fps. |
| `SHIRAZ_SKIP_WRITE_BACK` | on | Default: the game's loop that pushes what a frame writes out of the processor's caches, line by line, is left out. A PC's card sees it without. `0`: as the game has it. |
| `SHIRAZ_WORKERS` | measured | Both, on processors with up to 12 threads: at most 7 of the game's 8 workers and 2 of its other 5 awake at once (4 and 2 with up to 8 threads). While you play, that and the game's own way take turns once, and it stays only if frames got shorter. Jobs that wait too long wake all of them. `0`: never; `7+2`: always, and so many. |
| `SHIRAZ_CARD_STEADY` | on | Native: when Windows takes back some of the card's memory for another program (a video, a window, an overlay), the textures go by the lower limit for two minutes, so the next time doesn't stop the picture. `0`: they follow the limit at once. |
| `SHIRAZ_RAIN` | on | Both renderers: falling drops are at least a pixel wide and three long, where the game's own are thinner than a pixel at low resolutions and can't be seen. `0`: as the game draws them. (After LarpCity's finding) |
