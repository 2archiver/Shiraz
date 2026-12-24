# Shiraz upstream sources

Shiraz is a fork of VODKA. These are the projects Shiraz checks for fixes and
features before each release, as the Shiraz author asked. All of them are
GPL-3.0 (most say "or later"), like Shiraz. When code is brought in, the commit
and the CHANGELOG name the project, its author, the upstream commit and the
licence, and the upstream notices stay with the code.

| Project | Where | Licence | What it is | Last looked at |
|---|---|---|---|---|
| VODKA | https://git.gtahub.st/skuza/vodka (from the Shiraz author 2026-12-23; github.com/skuza-oss/vodka now answers 451 "Repository access blocked"; git.vodka.build is the other address, not reachable from the build machine) | GPL-3.0 | Shiraz's base (Rust). Releases are tagged `vX.Y.Z`; Shiraz merges each one by its tag diff. | v0.7.4 (18b1fcf3) ported in Shiraz 1.7.0, without DLSS 5 and Frame Warp settings; v0.7.5 (926b76cb, 2026-12-15) is an RTX Frame Warp installer only, skipped. v0.7.6 (0f331e08, 2026-12-16): 19c68e65a, b3fd72215, db5079b1e, bf7b00e3f, a40d8cf88 and 3f1f5ef0b ported in Shiraz 1.8.2; DLSS/RR, Frame Warp, launcher, F10 split, HDR sliders, Perf Alerts and the split-lighting change (6fe66cacc) left out; v0.7.7 (2026-12-17): card heaps for small cards (7132b81e6, #3521) ported in Shiraz 1.9.5 without its geometry unmap and texture compaction, and the per-stage root budget fallback (b487da39f, PR #2810, fixes #2674 pale ped skin) ported in Shiraz 1.9.5, pipeline part only; 41441a017 (2026-12-16) read: its pager refusal back-off does not fire on the GTX 1650 logs (refused=0), its copy-slab fixes are for slabs Shiraz never took, its AMD tiled alias and BLAS work left out; v0.8.0 (7fc1ea06, 2026-12-19), for Shiraz 2.4: twelve fixes cherry-picked whole (#4020, #4007, #4160, #4270, the Tequila and larp-more-better streaming reads, barrier flush, swap chain window, map keys, offline pipeline workers, tablefill inline), the distant streetlamp cube arrays and sun tile default from 599d6c41e, 2 MiB geometry chunks on tight cards (a9d7e41c8) and the texture layout cache (a389ba2b7); its launcher, overlays, DLSS/RT/AMD work, the placed texture unmap, XeSS FG status, indirect pins and texevents filter (#4088) left out; v0.8.1 (da4549a7, 2026-12-19): the launcher DLL search fix (1b5866876, b6eba2c46) ported, its Ultrawide size fix is for its own launcher; RDNA sharding, CPU-side DirectStorage grouping, RT/AliasPool, AMD RT, copy slabs, big wave, the 8 GiB disk store and launcher changes left out; checked 2026-12-21 for Shiraz 2.5 (`main` da4549a7, nothing newer): #4224 oversized trail and scattering dispatches (9eaebdc8d, its three hashes and test) and per-slice streamed mip masks (a39824e19, after #2764) ported whole; the pager slot hold during storage writes (c21b51c3b, #4232) left out, built on earlier pager range tracking Shiraz does not have; v0.9.0-rc.4 (2c1038161, 2026-12-21; 0.8.2 has a changelog section but no tag), read for Shiraz 2.7: road headlight speckles (643a8c3c9, #1566), NVIDIA promoted CBV rows and DXIL derivatives (b66448fd9 #3894, 1b022a53a #3920), linear samplers beyond the title heap (b3f0dd079, #1272), hair colour tables read at recording (31c12b6f7 and 2d2073bad, #4932) and the rain fix's rainy atmosphere and precipitation tags (3f8b7d785, #4407) ported; secondary sampler bias (a08bdd9a2, #3853) already Shiraz's default; FedTableSrvCache slot leak (560f2bdf6, #3999) not in Shiraz's unbounded cache; shadow flicker (a3d61e3d8, #3666) needs the split-lighting order (6fe66cacc) kept out since 1.8.2; NVIDIA DXCache probe (e3beab5e8, e55a8b271, 0a38d9b1b, #4708, #4984) needs three earlier startup commits Shiraz lacks and only acts on caches under 1 GB (the Shiraz author's is one 16 GB file); Stop's WM_CLOSE (cc6777b97, #4409) is covered by Shiraz's own Stop that saves first (1.6.3); per-address texture read deferral (949b7592b, #2796) is off by default upstream and built on a texture reader 2,000 lines newer; DLSS/RR/FG, RT, AMD, 5120x2160 tiles, launcher themes and benchmark, frame pacing and specular F0 (#4684) left out; v0.9.1 (b97d1a94d, 2026-12-23, 227 commits after v0.9.0), read for Shiraz 3.0: the texture arena recheck (f68af5a0, gtahub PR #36 by Ibn_batutta), drained storage wait samples (3336f7ce, PR #40 by Ibn_batutta), SDL polled every 16 ms with no pad open (6c92d6c0, PR #22 by HabibX34) and idle mip read buffers trimmed under RAM pressure (2dbcfc52) taken whole; retired alias pool heaps back at NORMAL residency priority (7ace602e) ported by hand (Shiraz has no `residency::heap_priority`); its prelude snapshot work (#5258: 025ee74b, f1a1b73f, f1f32ecc), expired standalone target views (0858d61b, 8dec792b), alias heap holders (bcc4a77a), reset drain back-off (23ab581b, 40c18e01), stale shadow entries (4f04a5e6) and its low RAM steps build on 0.9.0 code Shiraz does not have, so left out; geometry without an initial upload (322b6ac7) conflicts with Shiraz's geometry code, left out; shadow tile (2d978926) and road ring (1951ae2f, 31f7b409) shader changes left out (lighting kept as it is); FIFO storage drain (e06be485, about 3.5% slower on the highway upstream) and the streaming shield default (39914895) left out; raw reflections, RR, DLSS, RDNA, launcher and overlay work left out; v0.9.2 (`main` 330ec304), checked 2026-12-24 for Shiraz 3.1: low memory first (090fd416), read-back copies behind shader writes (c73e2333) and the warm pipeline list (d00d4e7b) ported; limiter and Present pacing, device removal reports, DualSense and launcher work left out (see the 2026-12-24 check) |
| Darner | git.gtahub.st/TrustNo1/Darner (TrustNo1, the original); GitHub copy https://github.com/tyr0nsur/darner | GPL-3.0 (the copy's LICENSE; the original has a LICENSE on its `main` branch) | VODKA-family build. Its 2026 builds dropped GTX 1650 support, so only check ideas and small fixes. Its offline store marks paid DLC as owned: never port that. | `main` 14db8b50, 2026-12-15 (copy): Xbox impulse trigger rumble ported (`impulse.rs`, `scripthook.rs`); `main` 4bd8354d (git.gtahub.st), 2026-12-16: title files read through the host file cache (#928, 98636a8, `files.rs`, `LARP_FILE_BUFFERED`); tag v2026.12.16.01 (be1f4ab, 2026-12-16): empty record pool guard (PR #1132, `heap_events.rs`), Water W1 safeguards (9c89f8e, `6871d6e4b3ac9a10.compute.hlsl`) and D3D background threads at idle (`bgidle.rs`, `LARP_D3D_BG_IDLE`) ported in Shiraz 1.9.3; DLSS 5 HDR10, RT on 8 GB, F1 rows and buffer/heap/texture work-ahead left out; tag v2026.12.16.03 (cbc2566, 2026-12-17): read, nothing ported (achievements need its pause-menu and full-screen page, which patch the title's menus in memory); its startup profile screen, Xbox/PlayStation themes, pause-menu achievements entries, Export/Import controls and F4 frame counter left out; 2026-12-17: has the same sun shadow tile fix (84381a948); nothing for rain rendering (only trainer weather); tag v2026.12.17.01 (2026-12-18, for Shiraz 2.1): only its release notes read, the source could not be reached (git.gtahub.st refused from the build machine, the GitHub copy asks for a sign-in), so nothing taken; its audio heap lock in `main` 14db8b50 (`DARNER_AUDIO_LOCK`, off by default) not taken (no crackle reported on the GTX 1650); v2026.12.20.01 (73905b8, 2026-12-20, for Shiraz 2.6): its release page read in a browser (git still refused from the build machine): anisotropic filtering row (Shiraz has `LARP_ANISOTROPY` since 2.0), frame polling that no longer gives up the thread on zero-wait checks, faster texture decoding, shader translation loop work, larger record pool, lighting estimate fixes (lighting, left out), DLSS and Frame Warp items (left out); source not read, so nothing taken yet; 2026-12-21, for Shiraz 2.7: git now reaches git.gtahub.st, `main` b1194b95 read: zero-timeout frame polls (bb4df5551) already never sleep in Shiraz; the 40,000-record pool (91f07f8f5) not taken (no record pool shortage in any Shiraz log); its shader loop passes (#926, #927) and BCPack decoder (#933) are for its own translator and loader; no fix for hands on the steering wheel in any upstream |
| Bandaid | https://github.com/dasidk/bandaid | GPL-3.0-or-later (its LICENSE) | Added 2026-12-21 at the Shiraz author's request (a tester found it faster than Shiraz). Made from the larp-more-better tree, not VODKA, by its CREDITS.md; pulls in many forks, some with no licence stated, and code from Kelvaroq (its host memory floor), which Shiraz never takes. Its speed is in patches to the game's own code: LarpCeption's engine levers (`apps/larp/src/rage_opt.rs`, GPL-3.0: a pipeline state lookup cache, lock-free counters, a divide patch, a queue scan) and `larp-recomp` (hot game functions rewritten in Rust, no source named), plus a long list of defaults that assume DLSS and ray tracing. | `main` c42c70b (Bandaid 0.0.3, 2026-12-18), read for Shiraz 2.6: two of LarpCeption's levers ported as they are, on in every run as upstream has them: the 44 counter loops made locked adds (`LARP_CAS_TO_LOCK_ADD`) and the AVX2 slot scan (`LARP_FAST_SCAN_4DA9EC0`), in `apps/larp/src/rage_opt.rs`. Left out: the pipeline state cache (keeps pointers between frames), the divide patch (its checks do not show the value fits in 32 bits), the `tanf` swap (not bit-identical), the ray tracing levers, and `larp-recomp` (tied to larp-more-better's graphics code, no source named) |
| LarpCity | https://git.larpcity.xyz/larpcity/larp (official, from the Shiraz author 2026-12-21; the GitHub copy is older) | GPL-3.0-or-later | VIctory fork (Rust), VODKA's own upstream. Tags `v1.x-rc.N`. | `main` 89090d5f, `v1.4-rc.1`, 2026-12-14; 2026-12-16: GitHub gave no access from the build machine; `v1.4-rc.2` (2026-12-17, read on git.larpcity.xyz): distant-window cull barrier (#142, e06dad522) ported in Shiraz 1.9.5; #141, #162, #132, #6576 and #139 already in Shiraz; DLSS/RR/FG/FSR/RT, #123, #163 and #186 left out; 2026-12-17: sun shadow tile count fix (eab552ed5, #6164) ported in Shiraz 1.9.6 through PascalVODKA 0668df24e; 2026-12-21, for Shiraz 2.7: the official site opens in a browser only (git and fetches are refused from the build machine); no release since `v1.4-rc.2`; 235 commits on `main` since, mostly NVIDIA Streamline, a native compute queue (opt-in), ownedslab and warm-manifest work Shiraz does not have; nothing ported |
| LarpCity Neo | https://git.larpcity.xyz/larpcity/larpcity-neo (official, from the Shiraz author 2026-12-21) | GPL-3.0 | A separate C++ layer, not the Rust code base: read it for ideas and fixes, port by hand. Tagged `neo-tN`. | `main` c052a8b7, `neo-t12`, 2026-12-14; 2026-12-16: GitHub gave no access from the build machine; 2026-12-21, for Shiraz 2.7: LICENSE is GPL-3.0; Test 13 (launcher cache, audio and memory options, recording and descriptor reuse, diagnostics) is C++, so nothing ports as is; nothing taken |
| Suspect | https://github.com/DKSus17/Suspect | GPL-3.0 (its LICENSE) | An NVIDIA build of the VODKA family by DKSuspect, sent by the Shiraz author 2026-12-24 for its rain fix. | `main` d0ef59b (2.1.0), 2026-12-24: its rain fix (rain.rs) is the same community fix as Shiraz's and sets only the first half of the rain pair, so nothing taken for rain; the CS_Visibility guard (369cbe906ea72764, five patches in `by_hash/code.rs`, from its 2.0.0 c223a94) ported unchanged for Shiraz 3.2. |
| clancy-larp | https://github.com/ka1qux/clancy-larp | GPL-3.0 | VODKA-family build (HDR clamp came from here). | `main` 98b12a5e, 2026-12-14; `main` 89d5b3a4 (1.9.2), 2026-12-16: the idea of more DirectStorage workers on small processors with plenty of memory (a62a0092b) taken for hard disks in Shiraz 1.9.0, own code; its streaming-pressure dwell (e9d38e5f3) not indicated by the 1.9.5 logs; whole-buffer zlib inflate (73a4017ae) already in Shiraz (libdeflate); its alias-pool slack (f669d65ec) not needed (Shiraz already shares the members); `main` checked 2026-12-17 for rain and shadows: has the same sun shadow tile fix (0e0952d5c, taken from PascalVODKA instead); shadow pipeline wait (88df44808) left out; 2026-12-17 (Shiraz 1.9.8): the 30 shadow programs' R32_UINT tile lists and the tiled cascades' view read as integers (8fa21c22f, after VIne-xmem 0eb13b2 by Tim-van-Oudheusden) and the four tiled distant-shadow replacements reading them through RWBuffer<uint> (52291206c) ported on every card; its 191ecaed66eea3b1 uint change (e565a7119) was already in Shiraz; local shadow tiles over both host waves (153770604) left out (ray-traced local shadows, not run on the GTX 1650); `main` d8451fe98 (its 1.9.7), checked for Shiraz 1.9.9: RX 6000 fixes, launcher and picture defaults (vignette, sharpening), nothing for the GTX 1650; for Shiraz 2.0: the anisotropy floor (305adda7f, after VIctory Bogdy v2.4.0) ported whole as `LARP_ANISOTROPY`; smaller card heaps (72488345a) left out, built on heap code Shiraz does not have; `main` 90b62a5fd (its 1.9.9), checked 2026-12-18: frame generation's reset frame (553853386) and the phone photo readers' row pitch (a9637821e) ported whole; DirectStorage normal priority on 12 threads (9b2a620ef), the distant windows' culling barrier (af36e1977) and DRED off by default (ffbf0bb2c) were already in Shiraz; full-pool calm (6697b7ddc) left out (only acts with the card under its target, which a 4 GB card never is in the city); upscaler pause reset (e942f829e) left out (Shiraz runs the game's own upscaler); it now refuses GeForce GTX cards (977ff3c17), not taken |
| funk-larp | https://github.com/funkyraptorzz/funk-larp | GPL-3.0 | VODKA-family build. Added at the Shiraz author's request, 2026-12-16. | `feat/v1.5-dev` 75c6f28b and `main` 8f6dc7ed, checked 2026-12-16: nothing ported for 1.8. Its alias-pool overlap limit (b4695fe9) is already in Shiraz's placed layout; its DirectStorage buffer reuse (c38d6bb5) does not apply to Shiraz's reworked loader; its shader-list key by source (d84cc6ed) is a candidate for later; 2026-12-17: rain fix on by default (00014f8ce) already so in Shiraz; shadow pipeline wait (ae014fd99) left out; 2026-12-18, for 1.9.9: hair tile shadows (495dc1036, a port of larp-frontier's hair.rs by CuddlyBlanket, GPL-3.0-or-later) ported whole as `apps/larp/src/hair.rs`, on by default; for Shiraz 2.0: the weather handoff guard (76ff15e4a) ported; the launcher now turns the rain fix on by default too; the title file cache open (8ed98f6d5) was already in Shiraz from Darner #928; 2026-12-18, for Shiraz 2.2: the wait before the exposure histograms' sums (deb34860f, cause found by emil-011) ported into Shiraz's barrier code, on every card instead of Intel only; for Shiraz 2.3: the weather watchdog backing off when a running script forces the same weather again (d5f31518a) ported whole; its AMD scalar-descriptor fix (be6e26991) left out (AMD only) |
| Revive | https://github.com/VictoryX-dev/Revive | GPL-3.0 | VictoryX build that ports LarpCity v1.4-rc.1 and Ravana work. Added at the Shiraz author's request, 2026-12-16. | `main` 2a93ebc7, 2026-12-15: read, nothing ported for 1.9 (its v5 stack is DLSS/RT/XeSS heavy); 2026-12-17: nothing for rain or shadows |
| vodka-rdna | https://github.com/VGLALALA/vodka-rdna | GPL-3.0 | AMD-focused VODKA fork. Added at the Shiraz author's request, 2026-12-16. | `main` 706416a8, 2026-12-16: weapon-draw stutter fix (c5764df12, heap-pass helper threads) read; Shiraz's heap pass differs (striped view locks already on), candidate for later with a gunfight log. Pipeline preload cap (f48ed0690) not needed at Shiraz's ~56% start-up card use; 2026-12-17: shadow pipeline wait (35afbfb3a, LARP_SHADOW_WAIT) left out (no pipelines made while driving in the 1.9.5 log); later 2026-12-17: residency priorities from jaxe (bdfbcd7a9) ported in Shiraz 1.9.7 without its AMD copy packing, pager or RAM parts; BCPack strips (bd9c39f99) do not fit Shiraz's BCPack layout; `main` a87b524b5 (1.4.2-pre.3), checked 2026-12-18: texture heap growth counting admitted copies (#249), duplicate warmups (#247) and descriptor stripe parking (#204) were already in Shiraz; early mip recording (#257, off by default), smaller idle upload heaps (#254, PC memory) and idle list buffer trim (#260, at most about 96 MB of card memory, built on a spare list Shiraz keeps differently) left out; `main` cf65df92d, checked 2026-12-18 for Shiraz 2.1: neural rendering on AMD (vodka_nr over DLSSNR-AMD, RX 7900 XTX) left out |
| mothercore | https://github.com/motherforge/mothercore (from the Shiraz author 2026-12-24; earlier only a build on activity.wtf) | GPL-3.0-only since its e9d93e6 (2026-12-21); its NOTICE names GPL-3.0-or-later sources | VODKA-family fork, every name changed (crates `mothercore-*`, `MOTHERCORE_*` switches), by ERROR890. Does not launch on the Shiraz author's PC, so take only small fixes whose code Shiraz shares as it was before them. | `main` 40ca958 (v0.4.0-rc.7), checked 2026-12-24 for Shiraz 3.1: ported 9b385c7 (a list given back keeps no host copies), 4b6d143 (pixel helper lanes in wave min/max, a GPU hang) and 20b9ee3 (short tail waves on NVIDIA); left out its spare alias heaps work (21a335b, 956c701, b20e6c1: Shiraz has no spare heaps), 6a585cf (no change on a 32-lane card), the big bundles (2ed3694, ac9a44b), launcher, DLSS, Wine and AMD work |
| kaixabank | https://github.com/kaix777/kaixabank (from the Shiraz author 2026-12-24) | GPL-3.0-or-later (its LICENSE and NOTICE) | VODKA-family build for AMD RX 7800 XT, by kaix777, with VODKA, Victory and Gimzzy ports. | `main` aa55a4e (v2.3.2, 2026-12-20), checked 2026-12-24: nothing taken. Its NVIDIA gate for ten replacement shaders (9abfc6f) is already in Shiraz as retired shaders; its lossless shader replacements are already in Shiraz; the rest is AMD tuning, launcher work and unmeasured CPU bundles |
| Kelvaroq | https://github.com/fablinoo/kelvaroq | GPL-3.0-or-later (its LICENSE and engine/NOTICE; NOTICE adds GPL section 7(e) terms for the Kelvaroq name, logo and look, so never take those) | Mega-fork of VIctory, larp, Darner, VODKA and many others, with its own crate names (`kelvaroq-*`). A portwatch admin called it the best build they had seen. Added at the Shiraz author's request, 2026-12-16. | `main` eae2fc6 (0.3.1-test.46), 2026-12-16: one squashed import with no history. Streamed-texture band drop already in Shiraz (`cardmem.rs`, LarpCity PR #5691); CAS sharpening and anisotropic filtering already in Shiraz; VRAM trim (`memory/card_budget/trim.rs`, frees idle texture copies on a full card) ported in 1.9.4, title textures only (`crates/larp-gpu/src/vramtrim.rs`, `SHIRAZ_VRAM_TRIM`); taken out again in 1.9.5 (a 1.9.4 log showed it freed nothing in a whole session); 2026-12-17: nothing for rain or shadows |
| Tequila | https://github.com/recompdev/tequila | GPL-3.0 (its LICENSE) | VODKA-based build tuned for RTX cards with 12 GB or more. Added at the Shiraz author's request, 2026-12-18. | `main` 49973e7f (v0.3.0), 2026-12-18, for 1.9.9: VODKA PR #1850 hair shadow-mask fix (7d92bfe38) and restart-only tree tessellation (from ae01ee13f) ported. Its barrier, rain and sun-tile fixes are already in Shiraz through VODKA and LarpCity. Its 150% draw distance, pipelines kept in RAM, DLSS 5 and Frame Warp are for big RTX cards, so left out.; `main` 5ec53af6 (0.5.0), checked 2026-12-21: its LMB #67/#88 adaptation (57a9b9cdd) held as for larp-more-better; thin early priority and largest-first (d45889e50) already on in Shiraz; distant building light streaming (1ba536947) turns off switches Shiraz never had; launcher, PS5 Pro preset and languages not taken; 0.5.1 (b24b3df8), checked 2026-12-21: its gunfight stutter work (parallel heap pass 6edf4e942 and follow-ups, HLE wait changes 45bd135e6) builds on larp-more-better heap pass and audio pacer code Shiraz does not have, and nearly every commit conflicts; its shader replacement speedups were taken back out of its own 0.5.1 release (5a68a9dcb); not taken |
| larp-more-better | https://git.gtahub.st/larp-more-better/larp-more-better (official, from the Shiraz author 2026-12-21); GitHub mirror https://github.com/larp-more-better/larp-more-better has the same commits | GPL-3.0-or-later (its LICENSE) | Build on larp-frontier (CuddlyBlanket), its own engine line, not VODKA's. Publishes squashed source snapshots, so port by reading files. Added at the Shiraz author's request, 2026-12-18. | `main` af6892cd (v0.6.3), 2026-12-18: its backlit hair fix was already ported in 1.9.9 (through funk-larp and clancy) and its sun-shadow point-sample fix in 1.9.6. Tree tessellation restart rule taken through Tequila. Its v0.6.3 sky-bar fix is for RT programs.; checked 2026-12-21 for Shiraz 2.5: the #67/#88 NVIDIA 32-lane rules (whole.rs particle, visibility and shadow entries) need its EXECZ widening pass in the translator, which applies to every compute program, so it cannot be taken without changing the shadow programs; dropped at the Shiraz author's call (2026-12-21), do not port it; v0.8.0 (b72e757d) and v0.8.1 (82a3657a, 2026-12-21) read for Shiraz 2.7: mostly DLSS, Ray Reconstruction, frame generation and presets; streamed texture detail (#4020) already in Shiraz since 2.4; D16_S8 depth bias for headlight shadow ripples not taken (changes shadows; the Shiraz author asked to keep the lighting); particle fix stays out (the Shiraz author, 2026-12-21) |
| SHADDER | https://github.com/shadder6/SHADDER | GPL-3.0-or-later (its LICENSE and CREDITS.md) | Build on the larpcity 1.2.4 / dilih line (not VODKA), tuned for RTX cards with DLSS; publishes squashed source snapshots. Added at the Shiraz author's request, 2026-12-19. | `main` e138276c (v10.0), 2026-12-19: nothing ported for 2.3. Its longest-first recording order (`subrender_order.rs`) covers what Shiraz's subrender.rs already does with the LPT scheduler from larp-more-better, and both hook the same calls; its fp16 clamp in sharpening is looser than Shiraz's neighbourhood ceiling; its BMI2 BC7 decoder (from LarpCeption, off by default there) fits a different decoder layout; its edge fringe scrub is for DLSS outlines; its DLC unlock and trainer menu are not taken. |
| Dagorhir | https://github.com/dagorhir-larpiest/dagorhir | AGPL-3.0-or-later for its own changes (LICENSE-AGPL-3.0); GPL-3.0-or-later for the upstream files it carries | VIctory-line build for NVIDIA. Added at the Shiraz author's request, 2026-12-18. | `main` 0c936088, 2026-12-18: no code taken. 03af73832 pointed out that an alias pool texture taken into use waits for nothing; Shiraz's alias wait (`SHIRAZ_ALIAS_SYNC`) is its own code for one side of that, written after the finding. Its own changes are AGPL, so porting them would put Shiraz's combined work under AGPL-3.0. Ask the Shiraz author before taking any. |
| DarlingLucia | https://github.com/Praisser/DarlingLucia | GPL-3.0-or-later | VODKA-family build. Thin-thread setting ported in Shiraz 1.6 (bcbb4b0). Added as a regular upstream at the Shiraz author's request, 2026-12-18. | `main` afe7199e (v2.4.19), 2026-12-18: nothing taken for 1.9.9. Since bcbb4b0 it adds XeSS 3, Frame Warp, PGO, launcher work and RTX fast paths. Its RT-off indoor specular clamp (4e99d9a8b) changes indoor lighting, which the Shiraz author asked to keep as in 1.6.1, so it was left out.; checked 2026-12-21 for Shiraz 2.5: its mesh_prune threshold and null-PS shadow/depth mesh pruning (159b996f5) builds on a mesh_prune pass Shiraz does not have and changes shadow programs, not taken |
| VODKA pull requests | https://git.gtahub.st/skuza/vodka/pulls (the GitHub list is blocked since 2026-12-23) | GPL-3.0 | Not yet merged VODKA changes the Shiraz author points to. | #3337 (QuickWick1, f5b3b6aa2, "Wicked-DynamicHUD") ported in Shiraz 1.9.0 as F10 HUD placement, off by default |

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

## Git remotes

```
git remote add vodka https://github.com/skuza-oss/vodka
git remote add darner https://github.com/tyr0nsur/darner
git remote add larpcity https://github.com/larpcity/larp
git remote add larpcity-neo https://github.com/larpcity/larpcity-neo
git remote add clancy https://github.com/ka1qux/clancy-larp
git remote add funk https://github.com/funkyraptorzz/funk-larp
git remote add kelvaroq https://github.com/fablinoo/kelvaroq
```
