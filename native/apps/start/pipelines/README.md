# The list of the game's pipelines

`render.pipelines.deflate` is the list of 99,323 graphics and compute pipelines (of 19,143 programs) the game is known to
create, deflated; `render.pipelines.blake3` is the sum of the list itself (60,896,329 bytes, tag `VICPSOS1`).
`shiraz-native-start` writes it as `render.pipelines` beside `render.pack`, and the renderer compiles what it names before
play (`native/docs/PC_RENDER.md`, "Pipelines before play"). It names programs by their sums and says how the game sets a
pipeline up. It holds no code or data of the game.

It is made from `pipeline-recipes.bin` of Mandy (<https://git.gtahub.st/Mandy/Mandy>, GPL-3.0-or-later, commit
`7e1d36f8c`, SHA-256 `98bcc3353d443aa8bf1622d84e0d84855060b0ccccc959b908ce2820fc7ff960`), collected by Mandy's testers,
with Mandy's `native/crates/leonida-native-recipes` (commit `92a229f06`), the tag of the list changed to `VICPSOS1`.
