# Shiraz upstream sources

Shiraz is a fork of VODKA. These are the projects Shiraz checks for fixes and
features before each release, as the Shiraz author asked. All of them are
GPL-3.0 (most say "or later"), like Shiraz. When code is brought in, the commit
and the CHANGELOG name the project, its author, the upstream commit and the
licence, and the upstream notices stay with the code.

| Project | Where | Licence | What it is | Last looked at |
|---|---|---|---|---|
| VODKA | https://github.com/skuza-oss/vodka | GPL-3.0 | Shiraz's base (Rust). Releases are tagged `vX.Y.Z`; Shiraz merges each one by its tag diff. | v0.7.4 (18b1fcf3) ported in Shiraz 1.7.0, without DLSS 5 and Frame Warp settings; v0.7.5 (926b76cb, 2026-12-15) is an RTX Frame Warp installer only, skipped. v0.7.6 (0f331e08, 2026-12-16): 19c68e65a, b3fd72215, db5079b1e, bf7b00e3f, a40d8cf88 and 3f1f5ef0b ported in Shiraz 1.8.2; DLSS/RR, Frame Warp, launcher, F10 split, HDR sliders, Perf Alerts and the split-lighting change (6fe66cacc) left out; v0.7.7 (2026-12-17): card heaps for small cards (7132b81e6, #3521) ported in Shiraz 1.9.5 without its geometry unmap and texture compaction, and the per-stage root budget fallback (b487da39f, PR #2810, fixes #2674 pale ped skin) ported in Shiraz 1.9.5, pipeline part only; 41441a017 (2026-12-16) read: its pager refusal back-off does not fire on the GTX 1650 logs (refused=0), its copy-slab fixes are for slabs Shiraz never took, its AMD tiled alias and BLAS work left out; RDNA sharding, CPU-side DirectStorage grouping, RT/AliasPool, AMD RT, copy slabs, big wave, the 8 GiB disk store and launcher changes left out |
| Darner | git.gtahub.st/TrustNo1/Darner (TrustNo1, the original); GitHub copy https://github.com/tyr0nsur/darner | GPL-3.0 (the copy's LICENSE; the original has a LICENSE on its `main` branch) | VODKA-family build. Its 2026 builds dropped GTX 1650 support, so only check ideas and small fixes. Its offline store marks paid DLC as owned: never port that. | `main` 14db8b50, 2026-12-15 (copy): Xbox impulse trigger rumble ported (`impulse.rs`, `scripthook.rs`); `main` 4bd8354d (git.gtahub.st), 2026-12-16: title files read through the host file cache (#928, 98636a8, `files.rs`, `LARP_FILE_BUFFERED`); tag v2026.12.16.01 (be1f4ab, 2026-12-16): empty record pool guard (PR #1132, `heap_events.rs`), Water W1 safeguards (9c89f8e, `6871d6e4b3ac9a10.compute.hlsl`) and D3D background threads at idle (`bgidle.rs`, `LARP_D3D_BG_IDLE`) ported in Shiraz 1.9.3; DLSS 5 HDR10, RT on 8 GB, F1 rows and buffer/heap/texture work-ahead left out; tag v2026.12.16.03 (cbc2566, 2026-12-17): read, nothing ported (achievements need its pause-menu and full-screen page, which patch the title's menus in memory); its startup profile screen, Xbox/PlayStation themes, pause-menu achievements entries, Export/Import controls and F4 frame counter left out; 2026-12-17: has the same sun shadow tile fix (84381a948); nothing for rain rendering (only trainer weather) |
| LarpCity | https://github.com/larpcity/larp | GPL-3.0-or-later | VIctory fork (Rust), VODKA's own upstream. Tags `v1.x-rc.N`. | `main` 89090d5f, `v1.4-rc.1`, 2026-12-14; 2026-12-16: GitHub gave no access from the build machine; `v1.4-rc.2` (2026-12-17, read on git.larpcity.xyz): distant-window cull barrier (#142, e06dad522) ported in Shiraz 1.9.5; #141, #162, #132, #6576 and #139 already in Shiraz; DLSS/RR/FG/FSR/RT, #123, #163 and #186 left out; 2026-12-17: sun shadow tile count fix (eab552ed5, #6164) ported in Shiraz 1.9.6 through PascalVODKA 0668df24e |
| LarpCity Neo | https://github.com/larpcity/larpcity-neo | GPL-3.0 | A separate C++ layer, not the Rust code base: read it for ideas and fixes, port by hand. Tagged `neo-tN`. | `main` c052a8b7, `neo-t12`, 2026-12-14; 2026-12-16: GitHub gave no access from the build machine |
| clancy-larp | https://github.com/ka1qux/clancy-larp | GPL-3.0 | VODKA-family build (HDR clamp came from here). | `main` 98b12a5e, 2026-12-14; `main` 89d5b3a4 (1.9.2), 2026-12-16: the idea of more DirectStorage workers on small processors with plenty of memory (a62a0092b) taken for hard disks in Shiraz 1.9.0, own code; its streaming-pressure dwell (e9d38e5f3) not indicated by the 1.9.5 logs; whole-buffer zlib inflate (73a4017ae) already in Shiraz (libdeflate); its alias-pool slack (f669d65ec) not needed (Shiraz already shares the members); `main` checked 2026-12-17 for rain and shadows: has the same sun shadow tile fix (0e0952d5c, taken from PascalVODKA instead); shadow pipeline wait (88df44808) left out; 2026-12-17 (Shiraz 1.9.8): the 30 shadow programs' R32_UINT tile lists and the tiled cascades' view read as integers (8fa21c22f, after VIne-xmem 0eb13b2 by Tim-van-Oudheusden) and the four tiled distant-shadow replacements reading them through RWBuffer<uint> (52291206c) ported on every card; its 191ecaed66eea3b1 uint change (e565a7119) was already in Shiraz; local shadow tiles over both host waves (153770604) left out (ray-traced local shadows, not run on the GTX 1650); `main` d8451fe98 (its 1.9.7), checked for Shiraz 1.9.9: RX 6000 fixes, launcher and picture defaults (vignette, sharpening), nothing for the GTX 1650 |
| funk-larp | https://github.com/funkyraptorzz/funk-larp | GPL-3.0 | VODKA-family build. Added at the Shiraz author's request, 2026-12-16. | `feat/v1.5-dev` 75c6f28b and `main` 8f6dc7ed, checked 2026-12-16: nothing ported for 1.8. Its alias-pool overlap limit (b4695fe9) is already in Shiraz's placed layout; its DirectStorage buffer reuse (c38d6bb5) does not apply to Shiraz's reworked loader; its shader-list key by source (d84cc6ed) is a candidate for later; 2026-12-17: rain fix on by default (00014f8ce) already so in Shiraz; shadow pipeline wait (ae014fd99) left out; 2026-12-18, for 1.9.9: hair tile shadows (495dc1036, a port of larp-frontier's hair.rs by CuddlyBlanket, GPL-3.0-or-later) ported whole as `apps/larp/src/hair.rs`, on by default |
| VIctory Bogdy | https://git.gtahub.st/ByBogdy/victory-bogdy | GPL-3.0 (its LICENSE) | AMD-first VIctory build (engine V2.4.0), first on portwatch-vi.xyz in Dec 2026. Its history is one squashed import plus launcher commits, so port by reading files, not commits. Added at the Shiraz author's request, 2026-12-16. | `main` 0465f48, 2026-12-16: V2.4 notes read (fewer hitches on AMD by raising the draw-list translators' priority while the title waits and yielding the disk-read thread; AMD-only, not ported). Launcher 1.7.x downloads DLSS: skipped; 2026-12-17: moved to git.victorybogdy.com (old repository kept for its launcher 1.8.0); latest commits are launcher, docs and branding, nothing for rain or shadows |
| Revive | https://github.com/VictoryX-dev/Revive | GPL-3.0 | VictoryX build that ports LarpCity v1.4-rc.1 and Ravana work. Added at the Shiraz author's request, 2026-12-16. | `main` 2a93ebc7, 2026-12-15: read, nothing ported for 1.9 (its v5 stack is DLSS/RT/XeSS heavy); 2026-12-17: nothing for rain or shadows |
| vodka-rdna | https://github.com/VGLALALA/vodka-rdna | GPL-3.0 | AMD-focused VODKA fork. Added at the Shiraz author's request, 2026-12-16. | `main` 706416a8, 2026-12-16: weapon-draw stutter fix (c5764df12, heap-pass helper threads) read; Shiraz's heap pass differs (striped view locks already on), candidate for later with a gunfight log. Pipeline preload cap (f48ed0690) not needed at Shiraz's ~56% start-up card use; 2026-12-17: shadow pipeline wait (35afbfb3a, LARP_SHADOW_WAIT) left out (no pipelines made while driving in the 1.9.5 log); later 2026-12-17: residency priorities from jaxe (bdfbcd7a9) ported in Shiraz 1.9.7 without its AMD copy packing, pager or RAM parts; BCPack strips (bd9c39f99) do not fit Shiraz's BCPack layout |
| mothercore | https://activity.wtf/builds/mothercore | Unknown: no source repository or licence found on that page | Build listed on activity.wtf. Does not launch on the Shiraz author's PC; take nothing without source, a GPL-3.0-compatible licence and testing. Added at the Shiraz author's request, 2026-12-16. | 2026-12-16: no source found, nothing taken |
| Kelvaroq | https://github.com/fablinoo/kelvaroq | GPL-3.0-or-later (its LICENSE and engine/NOTICE; NOTICE adds GPL section 7(e) terms for the Kelvaroq name, logo and look, so never take those) | Mega-fork of VIctory, larp, Darner, VODKA and many others, with its own crate names (`kelvaroq-*`). A portwatch admin called it the best build they had seen. Added at the Shiraz author's request, 2026-12-16. | `main` eae2fc6 (0.3.1-test.46), 2026-12-16: one squashed import with no history. Streamed-texture band drop already in Shiraz (`cardmem.rs`, LarpCity PR #5691); CAS sharpening and anisotropic filtering already in Shiraz; VRAM trim (`memory/card_budget/trim.rs`, frees idle texture copies on a full card) ported in 1.9.4, title textures only (`crates/larp-gpu/src/vramtrim.rs`, `SHIRAZ_VRAM_TRIM`); taken out again in 1.9.5 (a 1.9.4 log showed it freed nothing in a whole session); 2026-12-17: nothing for rain or shadows |
| VODKA pull requests | https://github.com/skuza-oss/vodka/pulls | GPL-3.0 | Not yet merged VODKA changes the Shiraz author points to. | #3337 (QuickWick1, f5b3b6aa2, "Wicked-DynamicHUD") ported in Shiraz 1.9.0 as F10 HUD placement, off by default |

Also looked at once (GTX 10/16 forks of VODKA, GPL-3.0): gleb4456/LARP-no-rtx-fix,
CheatoOfficial/pascalvodka, Viztay/vodka-Copia, null-pointer-it/vodka-gtx10.
PascalVODKA again on 2026-12-17: its port of the LarpCity sun shadow tile fix (0668df24e,
Ausbloke) taken in Shiraz 1.9.6; its dimmer rt-miss local lights (9672a1371) left out (lighting).
PascalVODKA on 2026-12-17 (later): its phone screen cap (ab32ddd21, hofnim's PR #36, in its
0.9.0) ported in Shiraz 1.9.7; its issue #39 still shows a dim phone in daylight on 0.9.0.
PascalVODKA checked again for Shiraz 1.9.9 (a8431428b): its ambient resolve fix (4b45fe807) is
for its own ambient stand-in, not the one Shiraz uses; its FSR native size fix (da2d8a675) left out.
New forks show up on activity.wtf and portwatch-vi.xyz.

Dropped at the Shiraz author's request, 2026-12-16 (the project looks abandoned): MiniXS
(Androtim/minixs) and its successor ReXS. Code Shiraz already took from MiniXS keeps its credit in the CHANGELOG.

## Rules when porting

- Read the code first and port the smallest change that fixes the thing.
- Keep Shiraz's own lighting (the 1.5 lighting) and its folders apart from
  VODKA's (`io.github.2archiver.shiraz`, its own settings and saves).
- No DLSS, DLSS frame generation or DLSS 5 rows, and no RTX-only features or
  pop-ups for cards without them.
- A port may rebuild the shader cache when it has to, as long as quick start
  still gets into the world quickly.
- Update the "Last looked at" column when a source is checked.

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
