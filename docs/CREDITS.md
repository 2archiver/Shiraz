# Credits

Shiraz is built on **VODKA** by skuza (`skuza-oss/vodka` on GitHub, now discontinued). It branched at v0.5.5 and carries VODKA up to v0.7.4 in full, plus chosen fixes from later versions. VODKA does the heavy lifting: the Xbox Series compatibility layer, shader translation, pipeline caching, memory management, controls and the launcher.

## The native renderer

Shiraz's Native renderer (since 3.6; the Default renderer is the one built on VODKA) is the native program of **Darner** (TrustNo1, Khaled Abbas and Darner's contributors, GPL-3.0-or-later), imported at `native/` with its history, notices and credits (see `native/IMPORTED.md`, `native/darner/NOTICE.md` and `native/darner/CREDITS.md`). Its first form is **Hustler** by **CoinTosser** (GPL-3.0-or-later). It links **TrueKeys** by FiveNine (GPL-3.0-only) for keyboard and mouse, and Darner's co-op crates after **Menyoo DX12** (MIT). Shiraz's own changes to it are in commits of their own. Its exposure wait is from **Tequila** f8be5fa3 (recompdev, GPL-3.0), after larp-more-better.

## Code brought into Shiraz

The [changelog](../CHANGELOG.md) names each one with its commit, and [UPSTREAMS.md](../UPSTREAMS.md) keeps the full record.

- **Darner** (TrustNo1, Khaled Abbas): long-play and water fixes, streaming memory for the map, phone and menus on 4 GB cards, Xbox trigger rumble, Reverse ReBAR, memory priorities, script crash guard. 4.1: more room for jobs, and in Native the squares on the ground, save slots, steadier memory for streaming and for textures kept in RAM. 4.2: no thin lines through bright clouds with sharpening (both renderers), and in Native the light that the game's probes get without ray tracing (Avngr001 and others). 4.3: lamps on glass and the light of ground that has just come into view (Default, the latter by way of LarpCity), and in Native from v2027.01.01.01: more shaders ready with 16 GB, a street seen from a garage, a pause while textures load, FSR's light trail and bright edges, and waypoints in generated pictures (Avngr001 and others).
- **DarlingLucia** (Praisser) and **Beer** (Beer-XOF, GPL-3.0-or-later): which bit of the game's pause byte says that it waits for its files.
- **Beer** (Beer-XOF, GPL-3.0-or-later): the shared picture memory taken over after a change of the upscaler, and which discarded textures are cleared.
- **SlopFactory** (its authors publish without names, GPL-3.0-or-later): 4.2: that the game's mesh programs are vertex programs in a wrapping, that NVIDIA's cards are often faster without it, and how to take them apart (both renderers).
- **Visix** (six6336, GPL-3.0-or-later): views that shaders write ending where they should, and the same find about discarded textures. 4.2: SlopFactory's work was read there first, and so was Tequila's about pictures whose turn is over (Native).
- **darner-coop** (joeplenty, Menyoo DX12's co-op part, MIT; its licence is in `native/darner/crates/darner-coop/LICENSE-MIT`): where the game keeps its vehicles, camera and clock, for the cars that stay in view and the line about slow motion.
- **Mandy** (OreoFR, MoonEyes, Baphomet and contributors): 3.8's fixes in the game's code for both renderers, and most of 3.8's memory, speed, crash and picture work in Native, with the list of the game's pipelines. 3.9: the world cleared after people are placed in it, the light cache cleared after a change of settings, and the menus' large pictures off a full card. 4.0: a freeze and two crashes of the game's own (after Coroq 1.6.0), the loading screen that doesn't hold up the load (after PengVIn, by way of KittenSX), and textures near the camera that stay whole with fewer levels. Also: far trees that go missing for a picture (Default), and in Native only what the engine wrote of six large buffers copied, tables that go to the card again behind a list closed in the middle of a pass, and the frames' memory emptied first. 4.1, by OreoFR, MoonEyes and Tweek: 29 places where the game no longer ends, saves that are let end, five small fixes in the game's code, the shader maker that ends with the game, and views looked through in batches (after Tequila). 4.2, by OreoFR: two more places where the game no longer ends, a failed signal to the card sent once more, less shake for XeSS, a pad's presses that aren't taken for the keyboard, and a second helper for sounds that run dry (Native). Also in 4.2, from its 2.2.7: twelve more crash places, a vehicle's wheels let go of once, and no flicker around shop shelves (Native). 4.3, by OreoFR and contributors: most of the new crash places (both renderers), the pace of shore water (both), and in Native 79 shorter programs (most of them Tequila's by recompdev), less copied each frame, finished lists sooner, the card's lower limit kept after another program took memory, and the find about a queue that waits for itself.
- **Bedrock** (sanzaru-js, on VODKA 0.9.1): three guards for the game's own faults in both renderers (after Tequila by recompdev, PengVIn by joshdude, Suspect by DKSus17 with Polka by tomk134, and QFV by Lewis Wood), rays that look at the game's own address before their scene is known to be built, and by its way Yotikz's (yotikz_0) two shaders for decals and burning objects.
- **VIcious Cycle** (BvtterFvcker, GPL-3.0): the driver's shader cache read early (3.5). 4.2: 28 guards where the game fell over things that were gone and lists that were full, and the black specks beside bright lights (both renderers).
- **Vodka Continued** (akswfwq, awwab12): pipelines compiled before the game makes them, heaps emptied only where their textures fit, the graphics heap's priority. 4.0: reads put into a stream while the batch before is asked about stay there, and saves are written where no thread can be made for the end. 4.1: no memory for pictures that are only wiped (Native). 4.2, after Sinkleberg: textures packed tighter on a full card, and a start where the low addresses are in many pieces (Native).
- **qfv** (Aspect12, Lewis Wood): root signatures Windows 10 accepts, and the find that the game's streaming thread needs a processor in short bursts when it is late.
- **LarpCity larp**: work that waits for its copies and landings that end at the first signal (gamingwithhomie), the sun shadow tile fix, zeroed discarded textures, five faster compute shaders (v1.4-rc.4), XeSS frame generation on a queue of its own (JonasGMorsch), a pad's short presses, texture detail that comes back by time (after otormund's Vodka Rebirth) and audio inputs in their order. 4.1, from 1.4.2 (gamingwithhomie): values for lighting work beside the drawing, changes that reach a long texture behind a short one, a second packing order for drawing targets, and saves that go around a leftover file. 4.3: that falling rain is thinner than a pixel, that fewer of the game's workers can be faster on small processors, the write-back loop that a PC doesn't need (with the **Snap** contributors), and the light of ground that has just come into view (Default).
- **Coroq** (the Coroq contributors, a fork of Kelvaroq): the faster sky shader, the rest for the game's ray scene with ray tracing off. Code only: Coroq's NOTICE keeps its name, logo and look to itself. 4.3: several crash places (both renderers), and one of Native's shorter programs.
- **clancy-larp** (ka1qux): the galaxy clamp, shadow tile lists as integers, the anisotropy floor (after **VIctory Bogdy** by ByBogdy), phone photo layout, the queue wait fix. 4.0: what the game draws once and keeps is waited for (Default). 4.1: which textures count as read a lot (Native).
- **PascalVODKA** (CheatoOfficial; hofnim, Ausbloke): the phone screen cap.
- **funk-larp** (funkyraptorzz): the hair shadow tile fix, from **larp-frontier** (CuddlyBlanket), and the weather fix guard.
- **Tequila** (recompdev; nerofrizzy), **larp-more-better** and **VODKA PR #1850** (motixo): hair shadow masks, tree tessellation. 4.0, all by recompdev: 24 marches through fog and clouds (Default), the local exposure, and the reading and writing of mesh programs behind `mesh_room.rs` (both renderers). 4.1: three of the sun's shadow programs (Default). 4.1, by Ememas07: buffer memory packed together on a full card (Native), read in Visix. 4.2: pictures whose turn is over leave a full card (Native), read in Visix. 4.3: most of Native's 79 shorter programs, by way of Mandy, and with larp-more-better which textures of a burst may wait (Default).
- **NebulaLauncher** (nebulabeta, GPL-3.0-or-later): 4.3: the form of Mandy's guard for broken objects, and of its steadier limit on the card (Native).
- **Dagorhir** (dagorhir-larpiest and contributors): 4.3: **no code**, because its own changes are AGPL-3.0. What its source shows about even frames was read and written down in our own words (UPSTREAMS.md, 2027-01-02): make the rare pipelines ready before they are wanted, and hand work to the card while the rest is still being written. Shiraz's answers to that are its own or from the GPL projects named here.
- **Suspect** (DKSuspect): the particle emitter hang guard.
- **Mothercore** (ERROR890): shader and memory fixes in 3.1.
- **Bandaid** (dasidk) and **LarpCeption**: two speed-ups to the game's render code.
- **vodka-rdna** (VGLALALA) and jaxe: the first version of the memory priorities.
- **DarlingLucia** (Praisser): the command translation thread setting, and the search for the nearest car past one whose model is gone (the place is Darner's find).
- **VODKA PR #3337** (QuickWick1): HUD placement.
- **AURA** and **Larp-Fall**: the ideas behind the lighting without ray tracing.
- **Veshiru** (2archiver): the optical flow frame generator and frame pacer.
- **DittoSR** (Vancete, MIT), **AMD FidelityFX / FSR 3.1** (MIT) and **Intel XeSS 3.0.2**, shipped with their licences.

## Carried through VODKA

Through VODKA, Shiraz also carries work from:

- **VIctory** (Marvisak and contributors)
- **XCL** (ivall)
- **larp (CNF)**
- **Community Enhanced larp** (gamingwithhomie)
- **VI-Ultrawide** (outcome)
- **Universal MFG-Unlocker** (dashdogy)
- **OceanDrive** (SpaYco)
- **GIMZZY**
- **DropItLikeItsHot** (RicerBoy)
- **MiniXS** (Androtim)
- **Boxon** (CaullenOmdahl)

Their notices stay with their code.

## Licence

Shiraz is licensed under **GPL-3.0-or-later**, like VODKA. See [LICENSE](../LICENSE). Third-party code keeps its own licence and notices.
