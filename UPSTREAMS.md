# Shiraz upstream sources

Shiraz is a fork of VODKA. These are the projects Shiraz checks for fixes and
features before each release, as the Shiraz author asked. All of them are
GPL-3.0 (most say "or later"), like Shiraz, except ReXS (see its row). When code is brought in, the commit
and the CHANGELOG name the project, its author, the upstream commit and the
licence, and the upstream notices stay with the code.

| Project | Where | Licence | What it is | Last looked at |
|---|---|---|---|---|
| VODKA | https://github.com/skuza-oss/vodka | GPL-3.0 | Shiraz's base (Rust). Releases are tagged `vX.Y.Z`; Shiraz merges each one by its tag diff. | v0.7.4 (18b1fcf3) ported in Shiraz 1.7.0, without DLSS 5 and Frame Warp settings; v0.7.5 (926b76cb, 2026-12-15) is an RTX Frame Warp installer only, skipped. v0.7.6 (0f331e08, 2026-12-16): 19c68e65a, b3fd72215, db5079b1e, bf7b00e3f, a40d8cf88 and 3f1f5ef0b ported in Shiraz 1.8.2; DLSS/RR, Frame Warp, launcher, F10 split, HDR sliders, Perf Alerts and the split-lighting change (6fe66cacc) left out |
| Darner | git.gtahub.st/TrustNo1/Darner (TrustNo1, the original); GitHub copy https://github.com/tyr0nsur/darner | GPL-3.0 (the copy's LICENSE; the original has a LICENSE on its `main` branch) | VODKA-family build. Its 2026 builds dropped GTX 1650 support, so only check ideas and small fixes. Its offline store marks paid DLC as owned: never port that. | `main` 14db8b50, 2026-12-15 (copy): Xbox impulse trigger rumble ported (`impulse.rs`, `scripthook.rs`); `main` 4bd8354d (git.gtahub.st), 2026-12-16: title files read through the host file cache (#928, 98636a8, `files.rs`, `LARP_FILE_BUFFERED`) |
| ReXS (was MiniXS) | https://github.com/Androtim/ReXS (old repo https://github.com/Androtim/minixs) | ReXS/XBuild Source-Available Personal-Use License 1.0: **not open source**. It forbids publishing or distributing any copy or modified copy, so no ReXS code may go into Shiraz. The old MiniXS repo's GPL-3.0 code stays usable | MiniXS restarted from scratch as ReXS (working name XBuild), a new Windows and Linux layer, not VODKA-based. Read it for ideas and findings only, and write any Shiraz change from scratch. Added at the Shiraz author's request, 2026-12-16. | ReXS `main` 5bcc93c, 2026-12-16: licence read, nothing ported. MiniXS `main` 4265fff9, 2026-12-14 |
| LarpCity | https://github.com/larpcity/larp | GPL-3.0-or-later | VIctory fork (Rust), VODKA's own upstream. Tags `v1.x-rc.N`. | `main` 89090d5f, `v1.4-rc.1`, 2026-12-14 |
| LarpCity Neo | https://github.com/larpcity/larpcity-neo | GPL-3.0 | A separate C++ layer, not the Rust code base: read it for ideas and fixes, port by hand. Tagged `neo-tN`. | `main` c052a8b7, `neo-t12`, 2026-12-14 |
| clancy-larp | https://github.com/ka1qux/clancy-larp | GPL-3.0 | VODKA-family build (HDR clamp came from here). | `main` 98b12a5e, 2026-12-14; `main` 89d5b3a4 (1.9.2), 2026-12-16: the idea of more DirectStorage workers on small processors with plenty of memory (a62a0092b) taken for hard disks in Shiraz 1.8.4, own code; its alias-pool slack (f669d65ec) not needed (Shiraz already shares the members) |
| funk-larp | https://github.com/funkyraptorzz/funk-larp | GPL-3.0 | VODKA-family build. Added at the Shiraz author's request, 2026-12-16. | `feat/v1.5-dev` 75c6f28b and `main` 8f6dc7ed, checked 2026-12-16: nothing ported for 1.8. Its alias-pool overlap limit (b4695fe9) is already in Shiraz's placed layout; its DirectStorage buffer reuse (c38d6bb5) does not apply to Shiraz's reworked loader; its shader-list key by source (d84cc6ed) is a candidate for later |

Also looked at once (GTX 10/16 forks of VODKA, GPL-3.0): gleb4456/LARP-no-rtx-fix,
CheatoOfficial/pascalvodka, Viztay/vodka-Copia, null-pointer-it/vodka-gtx10.
Not used: mothercore (does not launch on the author's PC; take nothing from it
without testing). New forks show up on activity.wtf and portwatch-vi.xyz.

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
git remote add minixs https://github.com/Androtim/minixs
git remote add rexs https://github.com/Androtim/ReXS   # read only: its licence forbids reuse
git remote add larpcity https://github.com/larpcity/larp
git remote add larpcity-neo https://github.com/larpcity/larpcity-neo
git remote add clancy https://github.com/ka1qux/clancy-larp
git remote add funk https://github.com/funkyraptorzz/funk-larp
```
