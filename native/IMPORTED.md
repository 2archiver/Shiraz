# Where `native/` comes from

Everything under `native/` was copied unchanged from **Darner** v2026.12.26.01, commit
`152ae6a2a` (`git.gtahub.st/TrustNo1/Darner`, GPL-3.0-or-later), in the import commit that adds
this file. Shiraz's own changes come after it, each in its own commit.

- `native/` (but `native/darner/`): Darner's `native/`, the game as a Windows program of its own.
  Its first form is **Hustler** by CoinTosser (`git.gtahub.st/skodar/CoinTosser`,
  GPL-3.0-or-later), which Darner builds under its own names. TrueKeys by FiveNine is GPL-3.0-only
  (`native/truekeys/LICENSE`), so a program with it is under the GPL version 3.
- `native/darner/crates/`: Darner's `darner-shader` (the converter its pack is made with),
  `darner-archive`, `darner-pack`, and `darner-coop`, `darner-mp` and `darner-mp-relay`, which the native program
  links.
- `native/darner/shaders/replace`: Darner's own programs, compiled into the pack.
- `native/darner/apps/darner/src/`: the part of `darner.exe` that makes and starts the native
  program, kept as the source Shiraz's own starter is written from; it is not built as it is.
- `native/darner/NOTICE.md`, `CREDITS.md`, `THIRD-PARTY-NOTICES.md` and `LICENSE`: Darner's, for
  everyone whose work this is.
