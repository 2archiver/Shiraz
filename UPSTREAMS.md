# Shiraz upstream sources

Shiraz is a fork of VODKA. These are the projects Shiraz checks for fixes and
features before each release, as the Shiraz author asked.

VODKA itself (skuza) is discontinued, so from Shiraz 3.3 it is no longer checked
(the Shiraz author, 2026-12-25). Shiraz keeps VODKA's GPL-3.0 licence, its
copyright notices and the credit that Shiraz is built on it, and the notes below
on what came from each VODKA version stay as the record. All of them are
GPL-3.0 (most say "or later"), like Shiraz. When code is brought in, the commit
and the CHANGELOG name the project, its author, the upstream commit and the
licence, and the upstream notices stay with the code.

| Project | Where | Licence | What it is | Last looked at |
|---|---|---|---|---|
| Darner | https://git.gtahub.st/TrustNo1/Darner (TrustNo1, the original) | GPL-3.0 (LICENSE on its `main` branch) | VODKA-family build. Its 2026 builds dropped GTX 1650 support, so only check ideas and small fixes. Its offline store marks paid DLC as owned: never port that. | `main` 14db8b50, 2026-12-15 (copy): Xbox impulse trigger rumble ported (`impulse.rs`, `scripthook.rs`); `main` 4bd8354d (git.gtahub.st), 2026-12-16: title files read through the host file cache (#928, 98636a8, `files.rs`, `LARP_FILE_BUFFERED`); tag v2026.12.16.01 (be1f4ab, 2026-12-16): empty record pool guard (PR #1132, `heap_events.rs`), Water W1 safeguards (9c89f8e, `6871d6e4b3ac9a10.compute.hlsl`) and D3D background threads at idle (`bgidle.rs`, `LARP_D3D_BG_IDLE`) ported in Shiraz 1.9.3; DLSS 5 HDR10, RT on 8 GB, F1 rows and buffer/heap/texture work-ahead left out; tag v2026.12.16.03 (cbc2566, 2026-12-17): read, nothing ported (achievements need its pause-menu and full-screen page, which patch the title's menus in memory); its startup profile screen, Xbox/PlayStation themes, pause-menu achievements entries, Export/Import controls and F4 frame counter left out; 2026-12-17: has the same sun shadow tile fix (84381a948); nothing for rain rendering (only trainer weather); tag v2026.12.17.01 (2026-12-18, for Shiraz 2.1): only its release notes read, the source could not be reached (git.gtahub.st refused from the build machine, the GitHub copy asks for a sign-in), so nothing taken; its audio heap lock in `main` 14db8b50 (`DARNER_AUDIO_LOCK`, off by default) not taken (no crackle reported on the GTX 1650); v2026.12.20.01 (73905b8, 2026-12-20, for Shiraz 2.6): its release page read in a browser (git still refused from the build machine): anisotropic filtering row (Shiraz has `LARP_ANISOTROPY` since 2.0), frame polling that no longer gives up the thread on zero-wait checks, faster texture decoding, shader translation loop work, larger record pool, lighting estimate fixes (lighting, left out), DLSS and Frame Warp items (left out); source not read, so nothing taken yet; 2026-12-21, for Shiraz 2.7: git now reaches git.gtahub.st, `main` b1194b95 read: zero-timeout frame polls (bb4df5551) already never sleep in Shiraz; the 40,000-record pool (91f07f8f5) not taken (no record pool shortage in any Shiraz log); its shader loop passes (#926, #927) and BCPack decoder (#933) are for its own translator and loader; no fix for hands on the steering wheel in any upstream; v2026.12.25.01, read 2026-12-26 for Shiraz 3.6: rays that all miss on cards without inline ray queries (2c42589a) Shiraz has had since 1.x (`nort.rs`, `LARP_SOFT_RT_MISS`); its native engine's lighting estimates without rays (403459e7) noted only, as they would change Shiraz's lighting; its small heaps for reserved chunks (6cdb7427) are close to Shiraz 3.5's small geometry heap; 707fd8ea, 6decdd9d and PR 1206 are native engine only |
| LarpCity | https://git.larpcity.xyz/larpcity/larp (official, from the Shiraz author 2026-12-21) | GPL-3.0-or-later | VIctory fork (Rust), VODKA's own upstream. Tags `v1.x-rc.N`. | `main` 89090d5f, `v1.4-rc.1`, 2026-12-14; 2026-12-16: GitHub gave no access from the build machine; `v1.4-rc.2` (2026-12-17, read on git.larpcity.xyz): distant-window cull barrier (#142, e06dad522) ported in Shiraz 1.9.5; #141, #162, #132, #6576 and #139 already in Shiraz; DLSS/RR/FG/FSR/RT, #123, #163 and #186 left out; 2026-12-17: sun shadow tile count fix (eab552ed5, #6164) ported in Shiraz 1.9.6 through PascalVODKA 0668df24e; 2026-12-21, for Shiraz 2.7: the official site opens in a browser only (git and fetches are refused from the build machine); no release since `v1.4-rc.2`; 235 commits on `main` since, mostly NVIDIA Streamline, a native compute queue (opt-in), ownedslab and warm-manifest work Shiraz does not have; nothing ported; `v1.4-rc.4` (794fb715), read 2026-12-26 for Shiraz 3.6: five exact compute replacements (68029c67, 8bbcbda6, c7feccae, df11dcd0, e535cfd7), `fast_math.hlsli` and its wave32 and heap-first-lane gates ported; `LARP_FAST_REPLACE` (looser math, #728, #1061, #1062) and the pixel replacements 19acd330 and 4f4ec7b1 left out (picture risk; Shiraz retired its own pixel replacements over NVIDIA black objects); narrowed fed heap barriers (#1172), dirty bind fast path (#1176), lazy barriers (#1181, opt-in there), root buffer views (#971, a 3,700-line translator change), submit-ahead (#589, opt-in) and texture heap compaction (#969) not taken without a run on the GTX 1650; the 20 fast defaults (#1160) turn the looser shader math on, so not taken; keeping a texture the card refuses (#1230) not needed (no refusals in the long 3.4 log); the driver cache pre-read (#1052) is in Shiraz 3.5 already, from VIcious Cycle |
| LarpCity Neo | https://git.larpcity.xyz/larpcity/larpcity-neo (official, from the Shiraz author 2026-12-21) | GPL-3.0 | A separate C++ layer, not the Rust code base: read it for ideas and fixes, port by hand. Tagged `neo-tN`. | `main` c052a8b7, `neo-t12`, 2026-12-14; 2026-12-16: GitHub gave no access from the build machine; 2026-12-21, for Shiraz 2.7: LICENSE is GPL-3.0; Test 13 (launcher cache, audio and memory options, recording and descriptor reuse, diagnostics) is C++, so nothing ports as is; nothing taken |
| Suspect | https://github.com/DKSus17/Suspect | GPL-3.0 (its LICENSE) | An NVIDIA build of the VODKA family by DKSuspect, sent by the Shiraz author 2026-12-24 for its rain fix. | `main` d0ef59b (2.1.0), 2026-12-24: its rain fix (rain.rs) is the same community fix as Shiraz's and sets only the first half of the rain pair, so nothing taken for rain; the CS_Visibility guard (369cbe906ea72764, five patches in `by_hash/code.rs`, from its 2.0.0 c223a94) ported unchanged for Shiraz 3.2. |
| clancy-larp | https://github.com/ka1qux/clancy-larp | GPL-3.0 | VODKA-family build (HDR clamp came from here). | `main` 98b12a5e, 2026-12-14; `main` 89d5b3a4 (1.9.2), 2026-12-16: the idea of more DirectStorage workers on small processors with plenty of memory (a62a0092b) taken for hard disks in Shiraz 1.9.0, own code; its streaming-pressure dwell (e9d38e5f3) not indicated by the 1.9.5 logs; whole-buffer zlib inflate (73a4017ae) already in Shiraz (libdeflate); its alias-pool slack (f669d65ec) not needed (Shiraz already shares the members); `main` checked 2026-12-17 for rain and shadows: has the same sun shadow tile fix (0e0952d5c, taken from PascalVODKA instead); shadow pipeline wait (88df44808) left out; 2026-12-17 (Shiraz 1.9.8): the 30 shadow programs' R32_UINT tile lists and the tiled cascades' view read as integers (8fa21c22f, after VIne-xmem 0eb13b2 by Tim-van-Oudheusden) and the four tiled distant-shadow replacements reading them through RWBuffer<uint> (52291206c) ported on every card; its 191ecaed66eea3b1 uint change (e565a7119) was already in Shiraz; local shadow tiles over both host waves (153770604) left out (ray-traced local shadows, not run on the GTX 1650); `main` d8451fe98 (its 1.9.7), checked for Shiraz 1.9.9: RX 6000 fixes, launcher and picture defaults (vignette, sharpening), nothing for the GTX 1650; for Shiraz 2.0: the anisotropy floor (305adda7f, after VIctory Bogdy v2.4.0) ported whole as `LARP_ANISOTROPY`; smaller card heaps (72488345a) left out, built on heap code Shiraz does not have; `main` 90b62a5fd (its 1.9.9), checked 2026-12-18: frame generation's reset frame (553853386) and the phone photo readers' row pitch (a9637821e) ported whole; DirectStorage normal priority on 12 threads (9b2a620ef), the distant windows' culling barrier (af36e1977) and DRED off by default (ffbf0bb2c) were already in Shiraz; full-pool calm (6697b7ddc) left out (only acts with the card under its target, which a 4 GB card never is in the city); upscaler pause reset (e942f829e) left out (Shiraz runs the game's own upscaler); it now refuses GeForce GTX cards (977ff3c17), not taken |
| funk-larp | https://github.com/funkyraptorzz/funk-larp | GPL-3.0 | VODKA-family build. Added at the Shiraz author's request, 2026-12-16. | `feat/v1.5-dev` 75c6f28b and `main` 8f6dc7ed, checked 2026-12-16: nothing ported for 1.8. Its alias-pool overlap limit (b4695fe9) is already in Shiraz's placed layout; its DirectStorage buffer reuse (c38d6bb5) does not apply to Shiraz's reworked loader; its shader-list key by source (d84cc6ed) is a candidate for later; 2026-12-17: rain fix on by default (00014f8ce) already so in Shiraz; shadow pipeline wait (ae014fd99) left out; 2026-12-18, for 1.9.9: hair tile shadows (495dc1036, a port of larp-frontier's hair.rs by CuddlyBlanket, GPL-3.0-or-later) ported whole as `apps/larp/src/hair.rs`, on by default; for Shiraz 2.0: the weather handoff guard (76ff15e4a) ported; the launcher now turns the rain fix on by default too; the title file cache open (8ed98f6d5) was already in Shiraz from Darner #928; 2026-12-18, for Shiraz 2.2: the wait before the exposure histograms' sums (deb34860f, cause found by emil-011) ported into Shiraz's barrier code, on every card instead of Intel only; for Shiraz 2.3: the weather watchdog backing off when a running script forces the same weather again (d5f31518a) ported whole; its AMD scalar-descriptor fix (be6e26991) left out (AMD only) |
| Revive | https://github.com/VictoryX-dev/Revive | GPL-3.0 | VictoryX build that ports LarpCity v1.4-rc.1 and Ravana work. Added at the Shiraz author's request, 2026-12-16. | `main` 2a93ebc7, 2026-12-15: read, nothing ported for 1.9 (its v5 stack is DLSS/RT/XeSS heavy); 2026-12-17: nothing for rain or shadows |
| mothercore | https://github.com/motherforge/mothercore (from the Shiraz author 2026-12-24; earlier only a build on activity.wtf) | GPL-3.0-only since its e9d93e6 (2026-12-21); its NOTICE names GPL-3.0-or-later sources | VODKA-family fork, every name changed (crates `mothercore-*`, `MOTHERCORE_*` switches), by ERROR890. Does not launch on the Shiraz author's PC, so take only small fixes whose code Shiraz shares as it was before them. | `main` 40ca958 (v0.4.0-rc.7), checked 2026-12-24 for Shiraz 3.1: ported 9b385c7 (a list given back keeps no host copies), 4b6d143 (pixel helper lanes in wave min/max, a GPU hang) and 20b9ee3 (short tail waves on NVIDIA); left out its spare alias heaps work (21a335b, 956c701, b20e6c1: Shiraz has no spare heaps), 6a585cf (no change on a 32-lane card), the big bundles (2ed3694, ac9a44b), launcher, DLSS, Wine and AMD work |
| Tequila | https://github.com/recompdev/tequila | GPL-3.0 (its LICENSE) | VODKA-based build tuned for RTX cards with 12 GB or more. Added at the Shiraz author's request, 2026-12-18. | `main` 49973e7f (v0.3.0), 2026-12-18, for 1.9.9: VODKA PR #1850 hair shadow-mask fix (7d92bfe38) and restart-only tree tessellation (from ae01ee13f) ported. Its barrier, rain and sun-tile fixes are already in Shiraz through VODKA and LarpCity. Its 150% draw distance, pipelines kept in RAM, DLSS 5 and Frame Warp are for big RTX cards, so left out.; `main` 5ec53af6 (0.5.0), checked 2026-12-21: its LMB #67/#88 adaptation (57a9b9cdd) held as for larp-more-better; thin early priority and largest-first (d45889e50) already on in Shiraz; distant building light streaming (1ba536947) turns off switches Shiraz never had; launcher, PS5 Pro preset and languages not taken; 0.5.1 (b24b3df8), checked 2026-12-21: its gunfight stutter work (parallel heap pass 6edf4e942 and follow-ups, HLE wait changes 45bd135e6) builds on larp-more-better heap pass and audio pacer code Shiraz does not have, and nearly every commit conflicts; its shader replacement speedups were taken back out of its own 0.5.1 release (5a68a9dcb); not taken |
| larp-more-better | https://git.gtahub.st/larp-more-better/larp-more-better (official, from the Shiraz author 2026-12-21); GitHub mirror https://github.com/larp-more-better/larp-more-better has the same commits | GPL-3.0-or-later (its LICENSE) | Build on larp-frontier (CuddlyBlanket), its own engine line, not VODKA's. Publishes squashed source snapshots, so port by reading files. Added at the Shiraz author's request, 2026-12-18. | `main` af6892cd (v0.6.3), 2026-12-18: its backlit hair fix was already ported in 1.9.9 (through funk-larp and clancy) and its sun-shadow point-sample fix in 1.9.6. Tree tessellation restart rule taken through Tequila. Its v0.6.3 sky-bar fix is for RT programs.; checked 2026-12-21 for Shiraz 2.5: the #67/#88 NVIDIA 32-lane rules (whole.rs particle, visibility and shadow entries) need its EXECZ widening pass in the translator, which applies to every compute program, so it cannot be taken without changing the shadow programs; dropped at the Shiraz author's call (2026-12-21), do not port it; v0.8.0 (b72e757d) and v0.8.1 (82a3657a, 2026-12-21) read for Shiraz 2.7: mostly DLSS, Ray Reconstruction, frame generation and presets; streamed texture detail (#4020) already in Shiraz since 2.4; D16_S8 depth bias for headlight shadow ripples not taken (changes shadows; the Shiraz author asked to keep the lighting); particle fix stays out (the Shiraz author, 2026-12-21) |
| DarlingLucia | https://github.com/Praisser/DarlingLucia | GPL-3.0-or-later | VODKA-family build. Thin-thread setting ported in Shiraz 1.6 (bcbb4b0). Added as a regular upstream at the Shiraz author's request, 2026-12-18. | `main` afe7199e (v2.4.19), 2026-12-18: nothing taken for 1.9.9. Since bcbb4b0 it adds XeSS 3, Frame Warp, PGO, launcher work and RTX fast paths. Its RT-off indoor specular clamp (4e99d9a8b) changes indoor lighting, which the Shiraz author asked to keep as in 1.6.1, so it was left out.; checked 2026-12-21 for Shiraz 2.5: its mesh_prune threshold and null-PS shadow/depth mesh pruning (159b996f5) builds on a mesh_prune pass Shiraz does not have and changes shadow programs, not taken |
| Vertex | https://git.gtahub.st/proneon/Vertex (code on its `source` branch; `main` holds release files) | GPL-3.0-or-later | Build by proneon on an older larp/CNF/Gimzzy engine copy (`engine/`), one squashed commit per release. Names GTX 16 cards with ray tracing off as supported. Added at the Shiraz author's request, 2026-12-25. | 3.3.0 (2026-12-21), read through another session's notes on 2026-12-25 for Shiraz 3.4: nothing taken yet |
| LarpRTX | https://github.com/cixxwastaken/larp-rtx | GPL-3.0-or-later (its LICENSE) | LarpCity-based build by cixxwastaken (whysoparasocial), tuned for RTX, one small commit per fix, each with its source in FORK.md. Added at the Shiraz author's request, 2026-12-25. | `main` c5d6ac5, 2026-12-25, for Shiraz 3.4: its upload room wake (14e2c6b, after LarpCity #6855) ported into `pieces.rs`, adapted to Shiraz's `take()`; its loose window leak fix (9ad24cb) not needed (Shiraz's `loose` already refuses before making) |
| VIvidia | https://github.com/RedLightDOWN/VIvidia | GPL-3.0 (its LICENSE) | VIctory-line build by RedLightDOWN for NVIDIA (tuned on an RTX 4090), with Gimzzy v5 ports, for the same game build as Shiraz. Added at the Shiraz author's request, 2026-12-25. | `main` cc11220 (5.0.0), 2026-12-25, for Shiraz 3.4: nothing taken. Its vehicle buffer list freeze guard and lock (`vehfree.rs`, `vehlock.rs`, f3841ff) and full pool guard (`poolfull.rs`) guard against a 30 s freeze and an end of the game that no Shiraz log shows (the only crash in the logs is the 3.0.0 start-up race, already fixed); candidates if either shows up. Its join wake (`joinwake.rs`, 651 lines) wakes job threads while the main thread waits, a CPU-side gain where the GTX 1650 is the limit, left out; its card memory guard acts only on 7 to 17 GB cards |
| OceanDrive | https://oceanport.site/SpaYco/OceanDrive (opens in a browser; git from the build machine is refused) | GPL-3.0-or-later | VIctory-line build by SpaYco for RTX 50 cards, small one-change commits. Added at the Shiraz author's request, 2026-12-25. | b2366c6 (2026-12-20), read 2026-12-25 for Shiraz 3.4: its refusal of small textures' own 2 MiB page commits (`xmem.rs`) ported, off by default (`SHIRAZ_REFUSE_SMALL_TEXTURE_PAGES`); its XMA2 audio decoder speedup in the same commit left out for now (CPU time, where the card is the limit) |
| Mandy | https://git.getmandy.ch/Mandy/Mandy (copies at git.gtahub.st/Mandy/Mandy and https://github.com/MandyFR/mandy) | GPL-3.0 | NVIDIA build of the VODKA family by OreoFR. Added at the Shiraz author's request, 2026-12-25. | 2.2.0 (8e375330b, 2026-12-25), read for Shiraz 3.4: its query of what Windows moved off the card by priority (0c2705b37, `demoted.rs`) ported for the card memory line; the places of its rain fix (19f972918, bcc524994) read into a log line only, the fix itself not taken (not sure it brings drops); its copies placed in PC memory and moved to the card later (098fe72d4), video memory reservation (afe817003) and indirect light smoothing (a2d8e5d36, 9674cbe31; changes the lighting) left out |
| VIcious Cycle | https://github.com/BvtterFvcker/VIcious-Cycle | GPL-3.0 (its LICENSE) | C++ build of the VODKA family by BvtterFvcker, tuned on an RTX 5060 with ray tracing. Added at the Shiraz author's request, 2026-12-26. | v2.0 (f268224; `main` 000f0a2), read for Shiraz 3.5: its early read of the driver's shader cache (`cpp/gpu/pipeline/drivercache.cpp`) written again in Rust (`drivercache.rs` `warm_in_background`); its streaming budget that follows the card (`pager.cpp`) and spill detection with heap re-ranking (`cardreal.cpp`, `cardrank.cpp`) read, not taken yet; its rain height range guard (`rain_range.cpp`) is already in Shiraz (`rain_height_range`); achievements, controls and ray tracing work left out |
| Coroq | https://oak.radicle.garden/z4UZCHMaBaq3yLXwHoG1q5DXVQL5U.git (Radicle `rad:z4UZCHMaBaq3yLXwHoG1q5DXVQL5U`) | GPL-3.0-or-later (its LICENSE and engine/NOTICE; like Kelvaroq's, NOTICE keeps the Coroq name, logo and look to itself, so take code only) | Fork of Kelvaroq. Added at the Shiraz author's request, 2026-12-26. | 1.5.1 (`main` f0fef15), read for Shiraz 3.6: of its eleven hand-written compute shaders (`engine/shaders/by-hand`), the sky one (cf7a9d32) ported with its table views moved to Shiraz's space; five Shiraz already replaces with its own (191ecaed, 2dc364df, 34fb51b8, 940c2635, f0c91b4d), kept as they are so the lighting stays the same; the other five (the three piece sorts and two more) need list forms Shiraz's loader doesn't read (`heap` lines, raw and buffer UAVs) and took at most about 0.5 ms a frame together on the GTX 1650, so not taken yet; its memory work, read the same day: the changed-page sends of the kept 12.9 MB and of buffers refilled each frame (`COROQ_LASTING_CHANGED_PAGES`, `COROQ_TAKEN_CHANGED_PAGES`) not ported yet, as they need every other writer of that range marked (its `lasting/doubts.rs`) and the 3.4 log can't say how much of Shiraz's ~28 MB a frame of fed heap copies they are, so Shiraz 3.6 logs that per kind first; its RAM blocks for geometry made ahead (`COROQ_PC_TILES_AHEAD`) and the experimental `COROQ_TEXTURES_FIRST`, `COROQ_GEOMETRY_BY_USE` and `COROQ_TEXTURES_BY_USE` act on streamed geometry that Coroq places in RAM when the card is full, which Shiraz doesn't do (Windows moves it instead); its rest for the title's ray scene with ray tracing off (`COROQ_RT_ABSENT_SCENE`, `apps/coroq-engine/src/hooks/ray_scene.rs`) ported to `apps/larp/src/ray_scene.rs` (`SHIRAZ_RAY_SCENE_REST`), with Shiraz's own test of when nothing reads the scene (`nort::title_structures_unused`) |
| Vodka Continued | https://git.gtahub.st/ClemEsBot1/vodka-continued, also https://codefloe.com/ClemEsBot1/vodka-continued (newer work on its `next-release` branch) | GPL-3.0 (its LICENSE) | NVIDIA build that carries VODKA on from its last version, aimed at 12 GB cards, with many of VODKA's open pull requests. Added at the Shiraz author's request, 2026-12-26. | `main` b585238 and `next-release` c67fb05 (1.1.0-beta.2), read for Shiraz 3.6: its high residency priority for the card's copy of the graphics heap (d4c75ba, after Darner pull request 1180 by Baphomet) ported alone (`residency_priority.rs`); its fix for resting command lists keeping upload buffers (33d5d7ac, VODKA PR 63) is for thin back lists Shiraz doesn't have (Shiraz clears a list's state when it goes back); idle upload arenas given back sooner when the PC is short of memory (0e10bed0, VODKA PR 48) left out, as the long 3.4 log had 8 GB or more of RAM free |
| Visix | https://github.com/six6336/Visix | GPL-3.0-or-later (its LICENSE) | NVIDIA build on LarpCeption/larp, with a second program (`hustler/`) made from Darner. Played by its maker on an RTX 5070 Laptop 8 GB. Added at the Shiraz author's request, 2026-12-29. | 1.0.4 264fcd5, checked 2026-12-29 for the version after 3.8 (below). |
| Beer | https://git.gtahub.st/Beer-XOF/Beer (docs only; the source is a zip on each release page, from lucia.st) | GPL-3.0-or-later (its LICENSE) | From Larp More Better 0.8.1, crates named `beer-*`. NVIDIA first. Shiraz's rule stands: no particle fix from Larp More Better. Added at the Shiraz author's request, 2026-12-29. | v0.15.6, checked 2026-12-29 for the version after 3.8 (below). |
| qfv | https://github.com/lewisdoesstuff/qfv | GPL-3.0-or-later (its LICENSE) | A Vulkan renderer of its own for the same game build, by Lewis Wood, so only what it does to the game itself (`crates/victory-loader`) can be used. | `main` 87ef404f (2026-12-29), for Shiraz 3.9: its find of the streaming thread's late passes and of short bursts for it (`title_hooks/stream_late.rs`, 0.4.0 to e27bf155) used in `crates/shiraz-fixes` `late_pass.rs`, with code of Shiraz's own; its streaming budget that follows the card (`vram_budget.rs`) read, a lead for later. |

Also looked at once (GTX 10/16 forks of VODKA, GPL-3.0): gleb4456/LARP-no-rtx-fix,
CheatoOfficial/pascalvodka, Viztay/vodka-Copia, null-pointer-it/vodka-gtx10.
vodka-gtx10 on 2026-12-21 (for Shiraz 2.5): GRAPPA 1.1.0 (c58ca5ca2) is one squashed commit with its own
lighting engine (local diffuse, lamp cones and shadows, sun bounce), which would change the 2.4 lighting; not taken.
PascalVODKA again on 2026-12-17: its port of the LarpCity sun shadow tile fix (0668df24e,
Ausbloke) taken in Shiraz 1.9.6; its dimmer rt-miss local lights (9672a1371) left out (lighting).
PascalVODKA on 2026-12-17 (later): its phone screen cap (ab32ddd21, hofnim's PR #36, in its
0.9.0) ported in Shiraz 1.9.7; its issue #39 still shows a dim phone in daylight on 0.9.0.
PascalVODKA checked again for Shiraz 1.9.9 (a8431428b): its ambient resolve fix (4b45fe807) is
for its own ambient stand-in, not the one Shiraz uses; its FSR native size fix (da2d8a675) left out.
Checked again 2026-12-18 at d06bf9bde: its follow-up (689f0498c) is the same stand-in, and Shiraz's own
ambient pass logs no failed lookups in the 2.0 log.
New forks show up on activity.wtf and portwatch-vi.xyz.

Dropped at the Shiraz author's request, 2026-12-16 (the project looks abandoned): MiniXS
(Androtim/minixs) and its successor ReXS. Code Shiraz already took from MiniXS keeps its credit in the CHANGELOG.

VIctory Bogdy (ByBogdy) was dropped at the Shiraz author's request on 2026-12-19 and added back on 2026-12-21 at
its Radicle engine repository, rad:zAcnoYcDAjaT2pVwiEwrtdHZ2DRk on iris.radicle.network (GPL-3.0, its LICENSE and
NOTICE.md). It is an AMD Radeon build (`victory-amd.exe`) published as one squashed commit per engine version.
Engine V2.7.0 (2318db03), checked for Shiraz 2.5: its own changelog says NVIDIA and Intel are unchanged, and its
wave 4 robustness fixes (mip bias sanitising, swap chain resize give-up, resume watchdog, DirectStorage panic,
SDL idle back-off) and wave 5 defaults are switched on for Radeon cards only; its low-end hardware notes say the
NVIDIA path was not touched. Nothing taken. The anisotropy floor Shiraz took through clancy-larp keeps its credit
in the README and CHANGELOG.

## Rules when porting

- Read the code first and port the smallest change that fixes the thing.
- Keep Shiraz's own lighting (the 1.5 lighting) and its folders apart from
  VODKA's (`io.github.2archiver.shiraz`, its own settings and saves).
- No DLSS, DLSS frame generation or DLSS 5 rows, and no RTX-only features or
  pop-ups for cards without them.
- A port may rebuild the shader cache when it has to, as long as quick start
  still gets into the world quickly.
- Update the "Last looked at" column when a source is checked.

## 2026-12-25 check (for Shiraz 3.4)

Checked 2026-12-26 for Shiraz 3.4, which goes back to 3.2's video memory handling after 3.3 could fall to 3 fps: Darner `main` 49ed2156 (140 commits since b89a6766, nearly all its native build, DLSS 5 and TrueKeys): nothing taken. LarpCity `main` 794fb715 (253 commits since de284c54): its new speed work is opt-in and changes barriers, heaps and memory (deferred barrier coalescing #1181, root views #971, direct heap feed #863, texture heap compaction #969): none taken, as 3.4 adds no new memory handling without a run on the GTX 1650. Tequila 1ef00cb2: README only. Mandy: its row above.

New on the list at the Shiraz author's request: Vertex, LarpRTX and VIvidia (rows above). Another session read the
NVIDIA Windows builds listed on activity.wtf (38 builds, 35 for NVIDIA); its notes are in the project files
(`shiraz/upstreams/2026-12-25-activity-wtf-check.md`). Taken: LarpRTX 14e2c6b (upload room wake). Read, not taken:
qfv (lewisdoesstuff/qfv, GPL-3.0-or-later; Vulkan in place of D3D12, so nothing ports as is). Its notes in
`crates/victory-vk/src/mem/wddm.rs` agree with Shiraz 3.4's far textures: Windows moves the lowest priority card
memory to the PC's first, brings it back by itself within 6 to 20 s once there is room, and moving blocks back by
hand did not help there. Shiraz moves nothing back.

## 2026-12-24 third check (for Shiraz 3.2)

- Darner `main` 632723e: since 03af1b4 its work is a native renderer of its own (Hustler's
  converter, "the pack" of ready programs, a native start, NIS sharpening) and a temperature panel
  read from NVIDIA's own library (c6172f2a). None of it fits Shiraz's translator; Shiraz 3.2 reads
  the card's heat from the same library in its own code (`heat.rs`), nothing of Darner's taken.
- LarpCity `main` de284c5, since 27ca307: cold texture heaps demoted to WDDM LOW residency under
  pressure (b98f4e3d, #786, 953 lines across its D3D12MA fork, mips maintenance and texheap) and
  idle uploaded buffer copies shed under pressure (82f50d73, #756), both opt-in and unmeasured
  upstream, both on code that has moved apart from Shiraz's; on the list for 3.3, where Shiraz's
  card memory overflow is the first lead for the late slowdown. Barrier, launcher, input, Linux
  and test work left out.
- Tequila `main` 520ac57 (0.6.0 and after): its measurement for letting cold pipelines go (e9f7699:
  723 let go on an 8 GB card, no card memory given back, more stutters; its driver held 570 MB more
  after 20 minutes) matches the untracked card memory growth in Shiraz's 3.1 logs and says that
  letting pipelines go would not cut it, so nothing of that is taken. Lamp shadow blocks (2339fcd)
  change the shadow look and are left for a question. Presets, DLSS, Ray Reconstruction and
  launcher work left out.
- DarlingLucia, Kelvaroq, kaixabank, mothercore 40ca958, Suspect d0ef59b, VIctory Bogdy 2318db0,
  clancy-larp 9d0e073, funk-larp f31278f, Revive 629f4dd, larp-more-better 82a3657, SHADDER,
  Bandaid, VODKA 330ec304, AURA: no commits since the 3.1 checks, or none for a GTX 1650 with
  ray tracing off.
- Not reached: vodka-rdna (GitHub answers that the repository is not found), PengVIn on Radicle.

## 2026-12-24 second check (for Shiraz 3.1, four sources from the Shiraz author)

- mothercore (github.com/motherforge/mothercore, GPL-3.0-only): source found for the first time.
  Ported: 9b385c7, 4b6d143, 20b9ee3 (see its row). Its tests for the first two need test helpers
  Shiraz does not have (a mock host list, a pixel program builder), so they were not taken.
- kaixabank (github.com/kaix777/kaixabank, GPL-3.0-or-later): nothing taken (see its row).
- clancy-larp `main` 9d0e073 and funk-larp `main` f31278f: no commits since the first check today.

## 2026-12-24 check (for Shiraz 3.1)

- VODKA 0.9.2 (git.gtahub.st/skuza/vodka, tag v0.9.2, `main` 330ec304), 58 commits since 0.9.1
  b97d1a94d. Ported: low memory reserved first (090fd416, from PR #19 by @twinsticks; its launcher
  crash text left out, Shiraz's launcher is its own), read-back copies behind shader writes
  (c73e2333, PR #9 by @lighterme; with record_buffers_on and copy_buffer_barrier from earlier
  VODKA), warm pipeline list kept for SDK folder and pad switches (d00d4e7b, gtahub #136 by
  @hombagay). Left out: the two-stage frame limiter and Present pacing (2c42a212, 5080a450,
  322cbd94, cf1a1825; 25 conflicts in Shiraz's own present code, and it acts only when a frame
  cap is reached, which a GTX 1650 at about 10 fps never is); device removal reports (047b9202,
  8a722426, fad58950; diagnostics on host failure code that differs, and no device removal in
  the user's logs); frame generation hitch split (9f498e0b, DLSS and FSR generator paths only,
  Shiraz runs XeSS frame generation); numeric XeSS FG in `LARP_FRAME_GENERATOR` (c3945f6a; Shiraz
  numbers its generators differently and its launcher writes no number); raw reflections and
  NVIDIA + Wine residency (5cc07556, ray tracing and Wine); ultrawide lighting tile (c729a74c,
  ultrawide only, lighting); DLSS presets and DLSS-NR back-off (01a10509, 2fd4ae3d); DualSense,
  remapping, mod profiles, input, Linux, launcher and language work.
- clancy-larp `main` 9d0e073 (2.0.1): small card pipeline cap off again (534af71; Shiraz never
  took it), neural model file checks and launcher rows. Nothing taken.
- DarlingLucia `main` 6947b1f: Krighz's perf waves W10 to W20 (2026-12-23), each a bundle of
  lock-free and cache changes across draw, heapfeed, byteviews, shadow, dstorage and xmem on
  DarlingLucia's own code, unmeasured upstream; W17's CLZERO rewriter is for AMD processors only.
  Not taken.
- Darner 03af1b4, Tequila d2f9bf1, larp-more-better 82a3657, LarpCity 27ca307, LarpCity Neo
  6659b1c, Revive 629f4dd, funk-larp f31278f, Kelvaroq, SHADDER, Dagorhir, Bandaid: no commits
  since the 2026-12-23 check.
- Not reached: vodka-rdna (GitHub answers that the repository is not found or not open to this
  session), PengVIn on Radicle, mothercore (first pass; its GitHub source came later, see the
  second check below).
- VIctory Bogdy, reached later the same day at oak.radicle.garden (rad:zAcnoYcDAjaT2pVwiEwrtdHZ2DRk,
  GPL-3.0, LICENSE, NOTICE.md and THIRD_PARTY_NOTICES.txt read): still the one squashed commit
  Engine V2.7.0 (2318db0, 2026-12-19) checked for Shiraz 2.5, on a VODKA 0.7.3 base. Nothing
  taken: its memory work (kept hot textures, copy slab reuse, the 8 GB ladder) is for Radeon cards
  only, and the slab reuse is tied to its own unsolved GPU hang; its NVIDIA switches (pipeline lean
  mode, DRED, removal dumps, safe VRAM) are untried on any NVIDIA card by its own notes, and the
  pipelines it trims do not grow over a Shiraz session (23.8k all through the 3.0 log of Dec 24);
  nothing on streamed geometry or on falling rain.

## 2026-12-23 check (for Shiraz 3.0)

- VODKA 0.9.1 (git.gtahub.st/skuza/vodka, b97d1a94d): see its row. Also taken by hand: the
  object draw distance kept after the world LOD init (95f17e2f, gtahub issue #26). Its shadow
  tile fix (2d978926, PR #2460 by hodenbaer) changes five replacements that trace host ray
  tracing structures; with RT off those are not used on this laptop, so it changes nothing here.
  Its concrete road ring fix (1951ae2f, 31f7b409) needs VODKA 0.9's inline pipeline cache
  (`inline_v2`) and its texture_sharpness / manual_mip_bias settings, which Shiraz lacks; rings
  not reported in Shiraz, left out. Stall report and crash card work (1f8a69f5, ba00b67c,
  dc7162e2, e97062a5), binding edit guard (83a1de67) and frame generation input trim (340bb9d0,
  opt-in upstream) sit on code Shiraz does not have; left out.
- Darner `main` 03af1b4 (2026-12-22): since the 2.9 check only key-cap prompts at the wheel.
- LarpCity `main` 27ca307 (2026-12-23), 40 commits since 5b93652c7: the turn limit removal
  (98cf5b3) is already in Shiraz (on by default); the streaming pause room (e7b350e) is for
  LarpCity's pager, which Shiraz's (an arena of its own) does not share; the cable mesh change
  (da72b5c) is for one AMD generation; barrier batching and indexing (cdc256b, 1ca7252),
  submission lock split (37f309a), staging tails (5256100) and driver cache trims (cfb1298) are
  on LarpCity's own list and barrier code; RR, Linux, launcher and language work left out.
  Nothing taken.
- LarpCity Neo `main` 6659b1c: frame deadline spin, C++; nothing taken.
- clancy-larp `main` 56905c6 (2.0.0): its rain fix (bf3d968) is the same lineage as Shiraz's
  (VODKA's, Enlil, KetcappDev) and also sets the sky; it does not mention falling drops. Its 30
  fps default cap and neural rendering are not for Shiraz. Nothing taken.
- Revive `main` 629f4dd: water order, volume textures, RDNA 4 foliage and window barrier, each a
  port of older VODKA or LarpCity work (Shiraz has the window barrier from LarpCity #142); its
  own runtime differs. Nothing taken.
- funk-larp `main` f31278f, DarlingLucia `main` 7f58f97 (v2.5.0), Tequila d2f9bf1,
  larp-more-better 82a3657, Kelvaroq, SHADDER, Dagorhir, Bandaid: nothing new that fits a GTX 1650
  with RT off. vodka-rdna could not be fetched from the build machine this time.

## 2026-12-22 check (for Shiraz 2.8)

Every source fetched again and its commits since the last look read; nothing ported.

- VODKA `main` e71f45ab5 (0.9.0 final): its 0.9.0 defaults (descriptor coarse stripes, transient
  tables kept on streaming, staged descriptor prefetch, waitable frame timer, thin tail boost,
  per-address texture read deferral #2796, DirectStorage barrier priority and land protection)
  and its 0.8.0 copy slab reuse all sit on code Shiraz does not have; VODKA 0.9.0 itself asks for
  an RTX card with 8 GB. The night glass flicker fix (#5123, 7de8424a4) needs its shared-table
  gate, which Shiraz lacks. Its plain-zlib disk store was turned off by default (#4993) after
  players traced freezes of up to 6 s while driving to the store being rewritten once full;
  Shiraz's store holds only BCPack results and stops growing, so it is not affected.
- Darner `main` 813bcd47d: automatic texture drop (#964, off upstream) overlaps Shiraz's streaming
  pressure; the phone indoors change (#1160) not taken (Shiraz keeps its 1.9.7 phone); GPU upload
  heaps (#1169) not for this laptop's card.
- clancy-larp `main` d9efb9d6b: smaller card heaps and the budget follow need its heap code;
  1 or 2 MB geometry chunks match Shiraz 2.7's; HUD layout changes are for ultrawide screens.
- funk-larp `main` and `feat/v2.0.0`: VODKA 0.8.0 CPU ports and the IA set dedup (b115e4fde, from
  Tequila v0.3.0) conflict with Shiraz's `draw.rs`; small expected gain.
- vodka-rdna `main` 71b7ad8f3: alias pool heaps split at 512 MB (#441, c020da70c) unmeasured
  upstream; Shiraz keeps one 1,109 MB heap. Candidate, not taken.
- PascalVODKA 0.9.16: direct mip reads and uncached zlib retries already in Shiraz.
- Tequila 0.5.2, larp-more-better, LarpCity `main` 5b93652c7, LarpCity Neo `main` a2c6f0f5d,
  Revive, DarlingLucia (`main` and `perf/v2.4.20-online-singlepass`), Kelvaroq, Dagorhir,
  SHADDER, Bandaid: nothing new that fits a GTX 1650 with RT off. Tequila 0.5.1's stutter work
  still needs larp-more-better groundwork.
- VIctory Bogdy (Radicle): one squashed commit (Engine V2.7.0, 2318db0, 2026-12-19), no history
  to compare. PengVIn (Radicle, Vulkan): not read again. mothercore: still no source.
- Nothing upstream for falling rain with RT off, hand placement on the wheel or F9 text
  placement.

- 2026-12-25, for Shiraz 3.3: Darner v2026.12.24.01 (b89a6766): residency priorities (5cc16033,
  67f13888, f53993eb, f0a800f8), Reverse ReBAR written images (b2d84489) and the script crash
  guard (1ea24725, e9f9f360) taken; its Native mode needs DXR 1.1 and Resizable BAR, not on a 1650.
  clancy-larp 2.1 (1409975c): the queue put wait (`queue_put`, 2.0 and 032c9cd) taken whole.
  mothercore 0.4.0, Victory Bogdy 3.1.1 (AMD only), Suspect (docs): nothing taken. vodka-rdna
  could not be reached. The rest: nothing new.

## Git remotes

```
git remote add darner https://git.gtahub.st/TrustNo1/Darner.git
git remote add larpcity https://git.larpcity.xyz/larpcity/larp
git remote add larpcity-neo https://git.larpcity.xyz/larpcity/larpcity-neo
git remote add clancy https://github.com/ka1qux/clancy-larp
git remote add funk https://github.com/funkyraptorzz/funk-larp
```

Checked again 2026-12-26 afternoon for Shiraz 3.6 (newest commits since the morning's check). LarpCity `main` f3e2ea0c (32 commits since 3b739da7): the released view heap that waits for the running submissions (6084426c, #1376) ported for every card without its held-memory part; the freed reservations that kept answering for new ones (1b3be7d, #1437) were already in Shiraz since 3.4 (`regions.rs`); a new copy's view written into every heap before its number shows (2874455, #1438) not taken yet (a change to the address reads, needs a run on the GTX 1650); the rest is DLSS and FSR frame generation, ray-traced shadows and hair, AMD cards, the launcher and settings. Vodka Continued `main` aeb1a961 (1.1.1, 142 commits since b585238): first-bind turns for NVIDIA RTX 50 driver faults, crash reports, benchmark and ray tracing work: nothing taken. Tequila 2eb92b69 (0.7.0): its faster mesh programs (341218a, d3d07e7) are for its own native renderer, not the translated one Shiraz runs: nothing taken. Mandy 2bf309ba: Linux launcher, saves, vignettes (picture) and an indirect light smoothing (lighting): nothing taken. Victory Bogdy 9c754c5c and DarlingLucia 52cbb8a7: README and release chores. Coroq, vodka-rdna, Darner and the rest: no new commits.

Checked 2026-12-28 for Shiraz 3.7. Suspect `v3.0.1` (eb76851): its Native engine is Darner 2026.12.25.01, older than the 12.27 work Shiraz's Native has; from its Classic engine, the refused texture growth that asks again from the shown level (`mips.rs` `target_the_shown_base`, after Larp More Better v0.9.0) is not needed: Shiraz's next growth after a refusal already asks for every level it lacks (`mips/volume_tests.rs`), and the port broke that test. Its last spare buffer heap given back on a tight budget is already Shiraz's (VODKA #1541), and its heaps made without zeroing are left out (Shiraz keeps new memory clean). LarpCity `main` 8c5503e3: the newest memory and streaming work (#1459, #1478, #1530, #1501, #1340) is several hundred lines each and is left for a later version.

Checked 2026-12-29 for the version after 3.8. Darner v2026.12.28.01 (738fa445), 214 commits since v2026.12.27.01: 20 of them into Native, named in the commits and in `docs/OWN_AND_PORTED.md`. Left out: what changes the look and needs the user's word (sun shadows to 160 m d3d39780, room light in place of sky light with ray tracing off 2ecab05c, fog filter 24e20aed, hair in the sun's shadow 986d7e62, glass and car paint 6c096d55, 3310e0f6); the frames' data on cards without Resizable BAR, which Darner took back out (67f29cde; Shiraz's is Mandy's own way); buffer heaps of 1 MiB, which Darner keeps for NVIDIA cards (3014d7ab; Shiraz has 4 MiB, `DARNER_PC_RENDER_HEAP_MB=1` to compare); MEM_WRITE_WATCH (e9a8cb8f, Resizable BAR only); what it has on trial (f93d0f24, 65dac2ad); Windows' list of driver events in the log (68277bad); ray tracing, DLSS, AMD, Intel, Linux, TrueKeys, menus and achievements.

Checked 2026-12-28 for Shiraz 3.8. Mandy `main` 58ec84b23: 17 fixes in the game's code from its classic renderer into both renderers (`crates/shiraz-fixes`), and about 45 changes of its native renderer into Native; the commits name each one. Left out: shorter programs (96db6d0bc, 354c112d2), changes to the look (c6232ce27, 23575cb98), DLSS, multi frame generation, AMD and Intel work, and what is off by default there. Vodka Continued `main` 599c8d5: forms the engine makes only during play (23176d0) and the check before a heap is emptied (#631, 605b7df) ported; its list of what fades was already in Shiraz. LarpCity `main` 6808b818: the wait for copies (#1501, fe1e73a5) and landings that end at the first signal (#1642, da4210b8) ported; its joined disk reads (#1616) not needed, Shiraz's loader joins them already (`merge.rs`); 17c7c972 and e3cf84c7 are off by default there and left out; ray tracing over structures not built yet left out on AMD (#1450) not taken. qfv 0.4.2 (660c67e3; Vulkan, https://github.com/lewisdoesstuff/qfv, GPL-3.0-or-later): the root signatures Windows 10 refuses (Aspect12) ported; its phone photo fix was already in Shiraz; its rain, weather, PlayStation prompts, 4K pools and Vulkan work left out. Tequila 7a1051a (0.8.1) and Darner 7eff0099 (2026.12.27.01): nothing more taken.

Checked 2026-12-29 for the version after 3.8, for the Default renderer. Beer v0.15.6 (its source zip): the picture pool's old heap taken over by the layout after it (`poolheap.rs` `State::take_spare`, `short_spare`; written into Shiraz's strict tiles, with a wait for the card and the heap emptied first), and the rule which discarded textures are given zeros (0.15.0, `should_zero_on_discard`; also Visix 02c04ee). Its driver thread limit (`d3dbg.rs`) is not needed: Shiraz's request that the runtime does no background work is granted on the 1650. Left out: Beer reflections, path tracing, DLSS 5, Ray Reconstruction, Streamline and Frame Warp (RTX or a change of the look), light memory on trees and cars (look), menus, launcher and weather. Visix 264fcd5: typed views that shaders write reach 2048 bytes past their end, not 4096 (0bd77ff, found by Darner b11a3e68), and nothing else; its texture heap compaction, idle blocks given back and VRAM governor came from Larp More Better, DelusionFix and LarpCity, and Shiraz has its own of the first two; its governor is off by default and unmeasured there; the rest is ray tracing, DLSS, launcher and languages.

Checked 2026-12-29 for Shiraz 3.9, the whole active list. Taken: LarpCity `main` 3d150012: a pad's short presses kept for the next read (e6e33d99, #1619; Native has Shiraz's own, `darner-input` `short_press.rs`), texture detail back after a time instead of a number of frames (3f16b50a, #1653), an audio input filled again waits behind the one already there (3d150012, #1683). Mandy `main` 89e3b70a: the world is cleared after people are placed in it (55f211f5) and the light cache is cleared after a change of the settings (567dce2e), both in both renderers, Native steps over the game's own stop after slow frames (e46191b8), and the menus' large pictures leave a full card on Native (the rule of d8a2f3bd and 72a4db75; the way there was Darner's 0eae68c0 already). qfv: the late streaming passes (its row).
Read, not taken: LarpCity's archives through Windows' file cache (cc37c2cf; Shiraz reads all of the game's files that way since 1.9) and its second try for short reads (b9afd8d5; those answers come only to files opened past that cache), the exposure wait on every card (85495285; Shiraz has it since 2.2), written views without slack (0a62d021; touches the lamps and the fog, and Shiraz's shorter slack has shown neither fault), the write guard's notes (4329c77b), compiles by free memory (b43e0ab6), the driver store's record (2de537e4), placed textures without shared locks (dae59f4a) and the card's clock (e0ea2a2d), which save processor time where the card is the limit here. Vodka Continued `next-release` c0a1cb99: TAAU's render scale at a reset (d2734acb), which Native has; its heaps in a row (c7247a11) are for AMD; its heap packing (31c5ea3a), idle textures (4830d572), sweep lag (e50c847b) and texture blocks (d4151de8) sit where 3.3's trouble was and have no measurement on a small card. Mandy's phone screen by day (b8bd6ba5) mends a cut Shiraz's Native never had; two props' far levels (fcdaa76f) left for later. Tequila `main` dc9231d: the map past 30 fps (2a47aeae) Shiraz has its own way since this version; compaction under streaming (b08df174), the driver's cache (ea419880) and Faster Startup (13279621, 1,600 lines) are leads. clancy-larp a835f04 (3.1.3): calling memory back (147079f) stops the queues and needs room a full card has not; ab5d27f and d3c2def not needed. Vertex e154986 (3.3.2): qfv's budget and Larp More Better's overlap limits; Shiraz lays the pool out as it did when focus was clean. Suspect ba75978 and its `fix/native-focus-60` (3fc4d35): depth of field switched off by a mod only. Coroq f0fef15, DarlingLucia (its save recovery compared: Shiraz keeps and reads older versions itself), OceanDrive 4469d87a, larp-more-better, LarpRTX, LarpCity Neo, mothercore, Visix, Beer, VIcious Cycle, funk-larp, Revive, VIvidia: nothing for a GTX 1650 with ray tracing off.
Looked over once more the same evening: Mandy `feat/2.2.4` d4b09824: a copy into a texture that waits for who read it before (ae35f59a, no fault known from it) and long recording jobs taken from further on in the frame (e496923a, processor time) are leads for the version after; Vodka Continued and Tequila have nothing new in their code.

## Read once

larp-frontier (https://git.gtahub.st/cuddlyblanket/larp-frontier, GPL-3.0-or-later, by CuddlyBlanket): not a regular upstream. Its last commit is 2d1a388 (2026-12-16), its README names RTX 20 and newer, and larp-more-better, which is on the list, is built on it. One lead for later: `docs/shader-sites.md` and `crates/larp-shader/src/emit/sites.rs` with `sites/table/`, 64 checked entries by which the translator makes the ray tracing programs itself, with no replacement shaders shipped. Put off by the Shiraz author (2026-12-29); recorded only.

## Retired: do not check

Moved here 2026-12-29 with the Shiraz author's agreement: quiet, for AMD cards or for ray tracing cards only. Their rows and notes stay as the record, their credits in `docs/CREDITS.md` and the CHANGELOG stay as they are, and one can come back if it shows something for a GTX 1650.

| Project | Where | Licence | What it is | Last looked at |
|---|---|---|---|---|
| Dagorhir | https://github.com/dagorhir-larpiest/dagorhir | AGPL-3.0-or-later for its own changes (LICENSE-AGPL-3.0); GPL-3.0-or-later for the upstream files it carries | VIctory-line build for NVIDIA. Added at the Shiraz author's request, 2026-12-18. | `main` 0c936088, 2026-12-18: no code taken. 03af73832 pointed out that an alias pool texture taken into use waits for nothing; Shiraz's alias wait (`SHIRAZ_ALIAS_SYNC`) is its own code for one side of that, written after the finding. Its own changes are AGPL, so porting them would put Shiraz's combined work under AGPL-3.0. Ask the Shiraz author before taking any. |
| kaixabank | https://github.com/kaix777/kaixabank (from the Shiraz author 2026-12-24) | GPL-3.0-or-later (its LICENSE and NOTICE) | VODKA-family build for AMD RX 7800 XT, by kaix777, with VODKA, Victory and Gimzzy ports. | `main` aa55a4e (v2.3.2, 2026-12-20), checked 2026-12-24: nothing taken. Its NVIDIA gate for ten replacement shaders (9abfc6f) is already in Shiraz as retired shaders; its lossless shader replacements are already in Shiraz; the rest is AMD tuning, launcher work and unmeasured CPU bundles |
| vodka-rdna | https://git.gtahub.st/VGLALALA/vodka-rdna (moved from GitHub; new address from the Shiraz author, 2026-12-26) | GPL-3.0 | AMD-focused VODKA fork. Added at the Shiraz author's request, 2026-12-16. | `main` 706416a8, 2026-12-16: weapon-draw stutter fix (c5764df12, heap-pass helper threads) read; Shiraz's heap pass differs (striped view locks already on), candidate for later with a gunfight log. Pipeline preload cap (f48ed0690) not needed at Shiraz's ~56% start-up card use; 2026-12-17: shadow pipeline wait (35afbfb3a, LARP_SHADOW_WAIT) left out (no pipelines made while driving in the 1.9.5 log); later 2026-12-17: residency priorities from jaxe (bdfbcd7a9) ported in Shiraz 1.9.7 without its AMD copy packing, pager or RAM parts; BCPack strips (bd9c39f99) do not fit Shiraz's BCPack layout; `main` a87b524b5 (1.4.2-pre.3), checked 2026-12-18: texture heap growth counting admitted copies (#249), duplicate warmups (#247) and descriptor stripe parking (#204) were already in Shiraz; early mip recording (#257, off by default), smaller idle upload heaps (#254, PC memory) and idle list buffer trim (#260, at most about 96 MB of card memory, built on a spare list Shiraz keeps differently) left out; `main` cf65df92d, checked 2026-12-18 for Shiraz 2.1: neural rendering on AMD (vodka_nr over DLSSNR-AMD, RX 7900 XTX) left out; `main` 5564fcd (v1.5.0-pre.4.1), checked 2026-12-26 for Shiraz 3.6: its fed heap fixes (PRs 12 and 13) and small snapshot batching (PR 14) only act with `LARP_HEAP_DIRECT=1`, which Shiraz leaves off; its mip workers and wave-batched untiling (PRs 8 and 9), allocator reset pool and copy batching (PR 6), pool lock sharding (PR 7) and geometry tile mapping on the copy queue (PR 4) are CPU-side or change geometry memory, and the GTX 1650 is limited by the card, so not taken without a measured need; its AMD shaders don't apply |
| SHADDER | https://github.com/shadder6/SHADDER | GPL-3.0-or-later (its LICENSE and CREDITS.md) | Build on the larpcity 1.2.4 / dilih line (not VODKA), tuned for RTX cards with DLSS; publishes squashed source snapshots. Added at the Shiraz author's request, 2026-12-19. | `main` e138276c (v10.0), 2026-12-19: nothing ported for 2.3. Its longest-first recording order (`subrender_order.rs`) covers what Shiraz's subrender.rs already does with the LPT scheduler from larp-more-better, and both hook the same calls; its fp16 clamp in sharpening is looser than Shiraz's neighbourhood ceiling; its BMI2 BC7 decoder (from LarpCeption, off by default there) fits a different decoder layout; its edge fringe scrub is for DLSS outlines; its DLC unlock and trainer menu are not taken.; v12.0 (2026-12-24; its git still ends at v10.0, so read from SHADDER-v12.0-Source.rar on its releases page, sha256 9f66c8c4...): its No-RT mode for GTX 16 (`engine/nort/`) is built from Shiraz 2.8.0, so nothing to take back; candidates for later: Legend[FAC]'s page-skipping buffer uploads (`changed.rs`, GPL-3.0-or-later, by its notes 94% of uploaded pages unchanged) and AMER's lazy colour twins for depth textures written as unordered access (said to save 150 to 200 MiB); its Dagorhir shaders are AGPL, none taken |
| Kelvaroq | https://github.com/fablinoo/kelvaroq | GPL-3.0-or-later (its LICENSE and engine/NOTICE; NOTICE adds GPL section 7(e) terms for the Kelvaroq name, logo and look, so never take those) | Mega-fork of VIctory, larp, Darner, VODKA and many others, with its own crate names (`kelvaroq-*`). A portwatch admin called it the best build they had seen. Added at the Shiraz author's request, 2026-12-16. | `main` eae2fc6 (0.3.1-test.46), 2026-12-16: one squashed import with no history. Streamed-texture band drop already in Shiraz (`cardmem.rs`, LarpCity PR #5691); CAS sharpening and anisotropic filtering already in Shiraz; VRAM trim (`memory/card_budget/trim.rs`, frees idle texture copies on a full card) ported in 1.9.4, title textures only (`crates/larp-gpu/src/vramtrim.rs`, `SHIRAZ_VRAM_TRIM`); taken out again in 1.9.5 (a 1.9.4 log showed it freed nothing in a whole session); 2026-12-17: nothing for rain or shadows |
| Bandaid | https://github.com/dasidk/bandaid | GPL-3.0-or-later (its LICENSE) | Added 2026-12-21 at the Shiraz author's request (a tester found it faster than Shiraz). Made from the larp-more-better tree, not VODKA, by its CREDITS.md; pulls in many forks, some with no licence stated, and code from Kelvaroq (its host memory floor), which Shiraz never takes. Its speed is in patches to the game's own code: LarpCeption's engine levers (`apps/larp/src/rage_opt.rs`, GPL-3.0: a pipeline state lookup cache, lock-free counters, a divide patch, a queue scan) and `larp-recomp` (hot game functions rewritten in Rust, no source named), plus a long list of defaults that assume DLSS and ray tracing. | `main` c42c70b (Bandaid 0.0.3, 2026-12-18), read for Shiraz 2.6: two of LarpCeption's levers ported as they are, on in every run as upstream has them: the 44 counter loops made locked adds (`LARP_CAS_TO_LOCK_ADD`) and the AVX2 slot scan (`LARP_FAST_SCAN_4DA9EC0`), in `apps/larp/src/rage_opt.rs`. Left out: the pipeline state cache (keeps pointers between frames), the divide patch (its checks do not show the value fits in 32 bits), the `tanf` swap (not bit-identical), the ray tracing levers, and `larp-recomp` (tied to larp-more-better's graphics code, no source named) |

- Dagorhir: newest commit 2026-12-16. kaixabank: 2026-12-20, for AMD. vodka-rdna: alive (2026-12-25), for AMD only. SHADDER: its git ends 2026-12-13. Kelvaroq: 2026-12-16; Coroq, its fork, stays on the list. Bandaid: 2026-12-18.
- VIctory Bogdy (Radicle; its notes are above): for AMD Radeon.
- RAFx (NVIDIA): says itself that GTX 16 cards are not supported.
- ReVIve (gitgud.io): ray tracing always on.
- Not checked either, their notes above stay as history: VODKA (skuza), MiniXS and ReXS, PascalVODKA, vodka-Copia, vodka-gtx10, PengVIn, AURA.
