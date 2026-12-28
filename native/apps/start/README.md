# shiraz-native-start

Shiraz's own start of its native mode. The Shiraz launcher runs it as
`native\shiraz-native-start.exe <the game's folder or its exe>` when Native is chosen.

What it does, in order, all inside Shiraz's install folder `native\` and Shiraz's own data folders
(`%LOCALAPPDATA%\Shiraz\native\data` and `...\cache`). It reads the game's files and writes nothing
into the game's folder. It never reads or writes an installed Darner, its `native` folder, its saves
or its settings.

1. Checks that the game's exe is the build the native program is for (game 1.0.2.1).
2. Asks the graphics card what it can do, in a process of its own so a driver crash ends only that
   process. A card without shader model 6.6, binding tier 3, tiled resources tier 2, mesh shaders or
   enhanced barriers is refused with what it lacks. A GTX 16 card runs it with ray tracing off.
3. Puts Microsoft's `D3D12Core.dll` 1.620 into `native\D3D12\` from Shiraz's own `D3D12\`, and the
   C++ runtime beside the program where Windows lacks it (from the game's folder).
4. Makes `render.pack`, every shader of the game as a program for this kind of card, once, and again
   only for another card kind. An interrupted start goes on where it stopped. Programs that cannot be
   made are listed in `render.pack.missing.txt`.
5. Makes `shiraz-game.exe`, the game's own exe as a PC program, with `shiraz-native.exe pc-program`.
6. Starts it in `native\` with `SHIRAZ_NATIVE_GAME_DIR` set, waits for it to end and returns its
   exit code. Pipelines are compiled by the game program itself, before play, with its own window.

Each step prints one line that starts with `shiraz-native ` for the launcher, and the pack step prints
`shiraz-native pack <done> <of>` as it goes.

It follows Darner's starter (`native/darner/apps/darner/src/native.rs` and `native/*.rs`,
GPL-3.0-or-later, by TrustNo1 and Darner's contributors; the native program's first form is Hustler by
CoinTosser, GPL-3.0-or-later), written again for Shiraz without Darner's settings, menus, mods and
Darner's own folders. The card questions in `src/card.rs` are Darner's, cut down.
