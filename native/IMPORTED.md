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
  Shiraz adds six from its other renderer: LarpCity v1.4-rc.4's five exact compute programs (68029c67,
  8bbcbda6, c7feccae, df11dcd0, e535cfd7, with its `fast_math.hlsli`, the precise math; GPL-3.0-or-later) and VODKA's
  a25ed0e3 (GPL-3.0). df11dcd0 and e535cfd7 are left to the translation on a card with 64-lane compute.
  After 3.9 8bbcbda6 and c7feccae are Shiraz's own form of them, with 776d835d beside them and `air_march.hlsli` (written on LarpCity's); fd465200 is
  Tequila's (recompdev, b2c6155, GPL-3.0-or-later) with its views opened by the title's tables.
- `native/darner/apps/darner/src/`: the part of `darner.exe` that makes and starts the native
  program, kept as the source Shiraz's own starter is written from; it is not built as it is.
- `native/darner/NOTICE.md`, `CREDITS.md`, `THIRD-PARTY-NOTICES.md` and `LICENSE`: Darner's, for
  everyone whose work this is.

## A test of Darner's that is left out

`darner-formats`' `bcpack::parity::cache_identity_matches_the_reference` compares an FNV-1a hash of
`bcpack/bcpack.rs` and its tables with fixed numbers. Darner's own file at 152ae6a2a does not give
those numbers (checked byte for byte, with LF and with CRLF line ends), so the test fails in Darner's
tree as imported, before any change of Shiraz's. The native checks skip it. It guards only against
one of the two BCPack decoders being edited without the other; what it hashes names the cache of
unpacked textures, so a mismatch only makes that cache be filled again.
