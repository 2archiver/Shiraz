# Changelog

## 4.3 — Shiraz 4.3: rain you can see, fewer crashes, steadier frames in both renderers

Nothing here needs a setting, and there's no new one. The GTX 1650 is still the card Shiraz is made for. What helps other cards is in here where it costs a 1650 nothing.

**Both renderers**

- **Falling rain can be seen.** The game always drew the drops that fall in front of the camera, but on a PC they came out about an eighth of a pixel wide, so hardly any of them ever hit a pixel. They now have a smallest size, a little over one pixel across. LarpCity found the cause. Everything else about rain is as it was. Two shaders are made again for it. `SHIRAZ_RAIN=0` turns it off.
- **Thirteen more causes of crashes and standstills are closed.** Ground that goes away under a car's wheel, parts of an object that has just broken, a hit that belongs to nobody, a menu page on another screen, scripts that read or copy through nothing, and lists and pools that were full. Most were found by Mandy, others by Coroq, LarpCity, Darner, PengVIn, Tequila and larp-more-better.
- **Fewer of the game's workers run at once on processors with 12 threads or fewer.** In a player's log they got in each other's way: a worker that was woken often started 45 to 94 millionths of a second late, thousands of times a frame. Shiraz times both ways once while you play and keeps the new one only if frames get shorter. If jobs have to wait, all workers are woken again. The idea is LarpCity's. `SHIRAZ_WORKERS=0` turns it off.
- **Water near the shore moves at the right speed.** It moved a thirtieth of a second in every frame, however long the frame took, so at 12 fps it was in slow motion. From Mandy.

**Default**

- **A burst of new textures no longer holds one frame up.** Logs show single frames of 0.2 to 1.1 seconds with no reason given. When many textures arrive together, the finer versions of textures you already see now go out over a few frames. Anything you couldn't see without still goes at once. The log names the step that took long in any long frame.
- **Lamps no longer go missing in triangles on glass.** It happened at picture heights like 608 or 368, which is what the upscalers use. Native had this already, from Darner.
- **No dark grain on ground a moving car uncovers.** That ground showed coarse, noisy light for up to 15 frames. Its light is now evened out until there's enough of it. Native had this already, from Darner; this form is after LarpCity's.
- **A loop in the game that only costs time on a PC is left out.** It wrote the processor's memory back for a console's card. From LarpCity.

**Native**

- **The longest freeze we've seen should be gone.** On a player's GTX 1660 Ti the game stood still for 41 seconds while 30 shaders of one effect were made one after the other. Two things stop that: Prepare Shaders now makes them before you play, with more than 500 others that players had to wait for, and if an effect is missing anyway, its shaders are made side by side. `SHIRAZ_NATIVE_FAMILIES=0` turns the second off.
- **Native can't stand still for good while two parts of the card wait for each other.** That was possible since 4.2. Found by Mandy.
- **79 of the game's light, shadow and glass shaders run in a shorter form on NVIDIA cards**, with the same picture. Most are Tequila's, by way of Mandy. On a GTX 1650 we expect 1 to 2 % of a frame, which is an estimate. `SHIRAZ_SHORTER=0` turns them off.
- **Less is copied to the card each frame, and finished work goes to it sooner**, so it stands idle less. From Mandy. `SHIRAZ_EARLY_LISTS=0` turns off the second.
- **The card isn't filled up again right after another program took some of its memory.** Windows moved textures off the card each time. Native now stays at the lower limit for two minutes. From Mandy. `SHIRAZ_CARD_STEADY=0` turns it off.
- **Old pictures leave a full card earlier**, when less than 768 MB is free instead of 256.
- **PCs with 16 GB keep twice as many shaders ready**, if they have the memory. From Darner.
- **Without ray tracing, a street seen from inside a garage keeps the light of the sky.** From Darner.
- **Frame generation with FSR leaves no light trail behind cars and no bright edges.** Waypoints move smoothly in the frames between, with FSR and with DittoSR. From Darner.
- **The log and the menu say what XeSS frame generation really makes on your card.** On anything that isn't an Intel card that's one frame between two, so 2x. Native said "up to 3".

**About 4.2:** its notes said that a missing shader holds the game up for a quarter of a second at most. In Native that's only true for solid shapes in the world. Light, shadows and effects still wait for theirs, because leaving them out would show. That's what the two changes above are for.

**Still open:** 4.3 passes the checks on Windows, but it hasn't been played on a real graphics card yet, so what it gives in fps and smoothness isn't measured. In Benchmark mode Native still fails one check, the one about loop limits. One of Native's renderer tests fails on the test PC's software graphics, as it has since 3.8.

Thanks to Mandy, Darner, LarpCity, Tequila, Coroq, NebulaLauncher and the others whose work is in here, to Dagorhir for showing what steady frames come from, and to the players who sent logs. docs/CREDITS.md and UPSTREAMS.md name the work, and docs/OWN_AND_PORTED.md says what is Shiraz's own.

## 4.2 — Shiraz 4.2: shorter shader freezes, more cars in view, better light in Native without ray tracing

**You pick the renderer on the Play page now**, Default or Native. Default is still the one you get. Nothing here needs a setting. One setting changes by itself: Quick Start is off now, see Default.

**Launcher**

- **Default and Native are on the Play page**, at the top of the quick settings. It's the same choice as in Settings, which keeps its row. If the one you pick hasn't been prepared for this version yet, the page says so before you start. While the game runs or shaders are being prepared, it can't be changed.
- **Native isn't called experimental any more.**

**Both renderers**

- **Shapes are drawn the way the game's makers wrote them, where your card is faster with it.** The console draws most of the world with "mesh" programs. Their makers wrote them as ordinary vertex programs, and a tool wrapped them for the console. A PC card has to hold room for everything such a program may put out, so NVIDIA's are often faster with what's inside the wrapping. SlopFactory found that and measured 7 to 12 % shorter frames on an RTX 5060 Ti, Visix 5 to 8 % more fps on an RTX 5070 Laptop. Nobody has measured a GTX 16 yet, so Shiraz measures yours: while you play, the two ways take turns for a few seconds each, and the faster one stays. The log says which ("shapes:"). It's the same picture. Only on NVIDIA cards. The first start after the update makes the new versions of the shaders you've used once. `SHIRAZ_SHAPES=0` turns it off.
- **More cars stay in view.** The first 4.1 log from a player shows that the fix works, and that its 24 places were all taken in busy streets: the cars that still went had come when there was no room, nearly all of them more than 120 metres away. It's 40 now, and a car much nearer to you takes the place of the farthest one. The number of cars in the street stays what you set.
- **Lighting beside the drawing starts off now, until your card says it helps.** 4.1 began with it on and measured it while you play. The first GTX 16 to answer, a player's 1660 Ti, was 1.5 % slower with it and went back. So a new PC now begins without it. Once a card has given the same answer three times, Shiraz stops asking, because asking costs a little too.
- **No thin bright line around sunlit clouds.** It came from sharpening, with XeSS: where red and blue in the sky were equally strong, the filter took that for an edge and made it up to 17 % brighter. A player's pictures show it on Series S and Series X alike. Sharpening is as strong as before. The find is Darner's, and both renderers have the fix.
- **Fourteen more places where the game used to end** are stepped over, 43 in all now. Most have to do with vehicles and with places you've just left. The same goes for a vehicle whose wheels were put away twice at once, which closed the game too. All are known from Mandy.
- **Twenty-eight more places where the game closed, stood still for good or freed something twice** are guarded before anything goes wrong: a model, a person, a vehicle or a part that's gone the moment the game asks for it, two searches of a full list that never ended, lists with no room left, and two threads that gave back the same thing. They only act where the game would have failed, and the log counts them ("gone things:"). Found by VIcious Cycle. `SHIRAZ_GONE_THINGS=0`, `SHIRAZ_FULL_LISTS=0` and `SHIRAZ_GIVEN_BACK=0` turn them off.
- **No black specks beside bright lights at night.** An upscaler can leave a pixel there a hair below black, and the game's last pass over the picture made it a black dot. Every other pixel comes out as before. Found by VIcious Cycle.
- **The log names a stutter that keeps time.** A player's picture showed one frame of about 160 ms in every ten, and no log could say what it was. When long frames come at even distances, the log now says how often, how long, and what took longer in them than in the others.
- **Benchmark mode follows activity.wtf's gate rubric v4.** Runs say that they belong to the native-enhanced track, and the two parts of Shiraz that alter how the card's work is given out rest while it's on. Nothing changes outside Benchmark mode.
- **XeSS never gets more than half a pixel of camera shake**, and what you press on a pad isn't taken for the keyboard.

**Default**

- **Shorter freezes when a shader is missing.** If something in the world needed a shader nobody had made yet, everything waited for it, a second at most. In a tester's log those were the freezes of 0.35 to 0.85 seconds. It's a quarter of a second now, and the thing is there a moment later. A new street brings new shaders in one frame after another, and on that PC nine frames in a row once took a second each. So after such a wait the next frames stop for a fiftieth of a second at most, until two seconds have gone by.
- **Quick Start is off now.** With it on, the world started after 30 seconds and the rest of the shaders were made while you played, with things missing or popping in until they were there. Now the loading screen waits for all of them first. On the first start after installing or updating that can take long, over 20 minutes on a laptop in the worst case we've seen; later starts are short. The bar on the screen says how many are left and about how many minutes that is, even if you've hidden it for play (F3 puts it away). The update turns Quick Start off once for everybody, because the settings file doesn't say who picked it and who just had it. If you want it, turn it on again in Advanced, and it stays on. Native never had it.
- **Cards with 6 GB or more don't stand still for a slow shader.** Since 3.8 they waited however long it took if Quick Start was off. Now it's a quarter of a second for every card, and only Benchmark mode waits for all.
- **What the game writes for a frame goes to the card early, beside the drawing.** Shiraz used to copy it, some 30 MB, at the start of each frame while the card drew nothing. On a player's GTX 1660 Ti that took 4 to 6 ms of each frame, about a tenth. It now goes over on a queue of its own while the frame before is still being drawn. Both ways take turns while you play, and the faster one stays; the log says which ("early copies:"). Only on NVIDIA cards. How much it gives isn't measured yet. `SHIRAZ_EARLY_COPIES=0` turns it off.
- **Bounce light is gone.** It never lit anything: every log says 0 %, on High too. The setting is out of the launcher and F10. The rest of the light without ray tracing is exactly 4.1's, compared picture against picture. An old settings file that still has it loads as before.
- **Shaders aren't made twice any more on NVIDIA cards.** When the driver had its hands full, a lighter shape was put off for a moment. Shiraz took that for a refusal and made the heavier one as well. One player's log has that 3,489 times.
- **Closing the game gives it two seconds to put itself away, not one.** A tester's PC needed longer than one. Saves were waited for already.
- **One failed signal to the card doesn't end the game.** It's sent once more if the card is still there. From Mandy.

**Native**

- **Rooms and metal get the light that's around them, not the sky's.** Without ray tracing the game's light probes found nothing and took the sky for it, indoors too. That made things too bright, and it's likely why a player saw metal poles in a gym turn white. They now get the light last seen in the direction they look. This changes how Native looks, and Default stays as it is. From Darner. `SHIRAZ_PROBE_LIGHT=0` is the light of 4.1.
- **Phones, TVs and shop screens can be read in daylight.** Default has made them up to four times brighter at noon since 1.9.7, and Native never had that. At night they stay as they are.
- **The card can't hang on particles with a broken count.** One program took its counts as they came, and a wrong one could keep the card busy until Windows reset it. Default has had that guard since 3.2, from Suspect.
- **No small squares on burning objects where two of them meet**, as in Default. Known from Yotikz.
- **A start that gets nowhere tells you.** On one player's PC Native sometimes started without ever showing a picture. We don't know the cause yet. If nothing has shown and nothing has moved for 90 seconds, Native now says so and can start the game again for you, and the log says where it stood. `SHIRAZ_STUCK_START=0` turns it off.
- **No flickering light around shop shelves.** Caps, bags and the like counted as moving in every frame, so the light near them began anew each time. Known from Mandy.
- **Much shorter freezes when a shader is missing.** Native waited up to five seconds for each new shader, and a street full of them stood one behind the other: 33 of them made one frame of 20 seconds on a player's GTX 1660 Ti, and others 26.7 seconds there and 11.7 on an RTX 2050. Shapes in the world now wait a quarter of a second at most, all of them together and not in each frame anew, and appear once their shader is there. Lighting, shadows and what the game draws only once still wait, because leaving those out would show. `SHIRAZ_NATIVE_LATE_SHAPES=0` turns it off.
- **Prepare Shaders makes the ones players had to wait for.** Every Native log so far says which shaders froze the game. 1,332 of those, 93 % of all that waiting, are now on the list. The first preparation after this update takes some minutes longer for it.
- **PCs with 16 GB make shaders ahead too.** While the game loads, Native makes shaders you haven't needed yet, but it wanted 6 GB of free memory for that, and a player's PC with 16 GB had less by then, both times. With 4 GB free it now does it on one thread, and stops when memory runs low.
- **The big pictures of a menu page get their place on a full card back.** Once nobody uses them they leave the card, and when they came back Windows could put them outside it. One page then ran at 13 fps on that RTX 2050, and at 49 to 60 when its pictures were new. They now count as the most important before they get their memory. `SHIRAZ_NATIVE_BACK_FIRST=0` turns it off.
- **A full card gets the memory of old pictures back after ten seconds, not six minutes.** The game lays some 640 of its pictures over one another. Shiraz now sees which of them are over and lets their memory leave a full card. How much that is on a GTX 1650 will be in the log. Tequila found it, by way of Visix. `SHIRAZ_NATIVE_TURNS=0` turns it off.
- **Textures are packed tighter on a full card**, so that emptier blocks run empty and go back.
- **A sound that's about to run dry gets a second helper**, so it stutters less when the processor is busy.
- **Native starts on PCs whose low memory addresses are in many pieces.**

**Still open:** 4.2 passes the checks on Windows, but it hasn't been played on a real graphics card yet, so what it gives in fps isn't measured. Why Native sometimes starts without a picture on one player's PC is still unknown. In Benchmark mode Native still fails one check, the one about loop limits. One of Native's renderer tests fails on the test PC's software graphics, as it has since 3.8.

Thanks to Mandy, Darner, VIcious Cycle, SlopFactory, Visix, Tequila and Vodka Continued, whose work is in here, and to the players who sent logs and pictures. docs/CREDITS.md and UPSTREAMS.md name the work, and docs/OWN_AND_PORTED.md says what is Shiraz's own.

## 4.1 — Shiraz 4.1: lighting beside the drawing, more of what each frame needs on the card, fewer long shader freezes

**Default is still the renderer you get**, and Native stays experimental. Nothing here needs a setting.

**Both renderers**

- **The game lights the scene while it draws, as on Series S.** The console's card does part of a frame's computing beside its drawing. Every PC version so far had that switched off without saying so, because they give the game more recording threads than it was made for, and then there's no room left for it. That goes for every Shiraz too, though the launcher has a switch called Async compute. On processors with up to 12 threads the game now keeps its own five threads and gets this back. Whether it pays depends on the card: Tequila measured about 5 % on an RTX 4080, and nobody has measured a GTX 16. So Shiraz measures it on yours. While you play, stretches of a few seconds with all of it, with a part of it and with none take turns, and what made frames shorter stays. The log says what came out. If the card is ever lost with it on, the next start goes without. The picture is the same.
- **XeSS frame generation doesn't hold up the next frame.** Intel makes its pictures on the queue that also draws, so the next frame waited for them: about 8 ms of each real frame on a GTX 1650. They now have a queue of their own beside the drawing. LarpCity measured the cost of 2x going from 3.7 to 2.0 ms on an RX 6800. On a GTX 1650 it hasn't been measured. It's the same pictures, and it goes back to the old way by itself if the card doesn't take it.
- **Freezes of up to five seconds while a shader was made.** 4.0 made shapes lighter for NVIDIA cards, and with that thousands of finished shaders counted as new. If one was needed that wasn't ready, the game stood still until the driver had compiled it: 3.6, 4.3 and 5.0 seconds in one 4.0 session on a GTX 1650. The finished one from before draws the same picture and is still on your disk, so that's used now and the lighter one is made before a later start.
- **An update keeps the shaders you already have.** 4.0 made some 16,900 of them again at its first start, though the finished ones drew the same picture: 24 minutes on an i7-10750H with a GTX 1650, where 3.9 was ready in one. They're taken as they are now. If you've been through that with 4.0, nothing of it is made again.
- **Cars that vanish in front of you: in 4.0 the fix never looked at a car.** It found the game's list of cars, held the size of an entry for wrong and left it alone. It now takes the size the game itself gives and checks every car by the number the game has for it. If it still can't read the list, the log says what it found there. Not proven in play yet.
- **Stop on a settings page doesn't undo the faster settings pages.** If the game ended while the city behind those pages was left out, the next start took that for a crash and drew it again, in either renderer. Stop in the launcher doesn't count any more, nor does anything that happens once a page has worked for five seconds.
- **Without ray tracing, the card skips jobs that have nothing in them.** The game colours what its rays hit with one small job for each material, hundreds a frame. On a card without ray tracing no ray hits anything, so these should all be empty, and the card still went through each of them, at every resolution alike. That may be a good part of why XeSS Ultra Performance was hardly faster than Performance. Shiraz doesn't take it for granted: it asks the card, a few hundred times a second, and leaves out only jobs that were empty every time. If one has something to do after all, all of them are back. The picture stays the same. What it gives in frames isn't measured yet; the log says how many were left out.
- **The game goes on in 29 places where it used to end.** At these places the game's own code reads something that isn't there any more, and that closed it. The places are known from Mandy. Shiraz now steps over them, and the log names the place each time. A crash anywhere else still ends the game and is written down as before.
- **Closing the game lets a save finish.** If you close the window or press Stop while the game is making a save, Shiraz waits for it, four seconds at most. That save used to be lost. From Mandy.
- **Fewer hitches and freezes of the game's own.** There's four times the room for the jobs the game waits for (from Darner), and five small faults in how it hands out jobs, fills lists for the card, opens files, plays sounds and drops assets are mended (from Mandy). Default also gets three fixes that only Native had.
- **What's new in 4.1 steps back by itself if it does harm.** If the game crashes, or the card hangs, twice in a row, the next five starts leave out what's new in how the card is used and most of the new fixes, and the log says so. If it still crashes without them, they weren't the cause and come back. Closing the game or pressing Stop never counts. `SHIRAZ_CAREFUL=0` turns this off.
- **Logs don't have your name in them any more.** Windows puts the name of your account into paths, and those are all over a log. They now say `C:\Users\<users>`. The way to Shiraz's folder and the game's, the PC's name, account numbers, and mail and network addresses go as well. In online play, so do player names, what they write, and room codes. That goes for the launcher's log and its Copy button, both renderers and crash reports, and the launcher takes the names out of older logs when it starts. The card, the driver, versions and paths inside Shiraz and the game stay.
- **The log says traffic and crowd beside the frame rate**, so two sessions can be compared for what they are.

**Launcher**

- **A new Shiraz in a new folder really starts the new Shiraz.** The launcher remembers which `vodka.exe` it starts. If you unzipped a new version into another folder and kept the old one, the new launcher went on starting the old game program: a tester played 3.5 with the launchers of 3.8, 3.9 and 4.0. A launcher with a newer Shiraz beside it now takes that one and tells you once. A `vodka.exe` you chose yourself stays if it's as new or newer, and so does VODKA's own.
- **"Incomplete bundled shader pack" said the wrong thing there.** If the launcher and the game program are different versions, PC Setup now says that, names both and says what to do.

**Default**

- **What the card reads all the time is on the card again.** Since 1.7.2 Shiraz has put copies of the game's buffers into the PC's memory once a card is past a share of its own. A GTX 1650 is past it from the first minute on, so all of them were there: some 220 MB that the card fetched over the bus again for every draw. In our 3.9 and 4.0 logs it pulled about 155 to 220 MB across in a frame, and only about 33 of those were uploads. That cost the same at every XeSS setting, which fits how little Ultra Performance gained. What changed in them also went over by a second queue that the card stopped for, 2 to 7 times a frame. Up to 320 MB of them now stay on the card, and textures nobody looks at make room. How many frames that gives hasn't been measured. Native never did this.
- **Pictures that nothing uses give their place to what each frame needs.** Whatever the game can draw into was held on the card before everything else: the map, a scope, effects from a place you left. So were 314 spare copies of its depth pictures, made while the world loads and hardly touched after that. All of them stood on a full 4 GB card while 0.6 to 1 GB of what each frame reads lay in the PC's memory. What nothing has used for 20 seconds of play now lets Windows take its place, and gets it back as soon as something uses it. The picture stays the same. How much memory it is will be in the log, and what it gives in fps hasn't been measured. `SHIRAZ_RESTING=0` turns it off.
- **The largest block on the card is in small pieces now.** The game's own drawing targets share one block of memory, 861 MB with XeSS on a GTX 1650, and Windows can only keep or move it as a whole. It's cut into pieces of about 16 MB with everything in the same order. Pieces nothing has used for 20 seconds of play can leave a full card, and come back with the first thing that needs them. How much that frees will be in the log, and what it gives in fps hasn't been measured. If a piece can't be made, it's one block as before. `SHIRAZ_ALIAS_PIECES=0` does that always.
- **Lighting work beside the drawing always gets its numbers.** Such work could start before the card had some of the values it reads, now that the game does part of its lighting while it draws. Those values are sent with it now. From LarpCity 1.4.2, after Suspect.
- **Textures that kept an old picture.** Where a short texture lay over a long one, a change behind the short one didn't reach the long one. It does now. From LarpCity 1.4.2.
- **The game's own upscaler may need less memory for its targets.** The order in which they're packed is tried in two ways, and the smaller one is taken. It can't get larger. How much it saves on a GTX 1650 will be in the log. After Mandy and LarpCity 1.4.2.
- **A save isn't lost to a leftover file.** If a virus scanner or a backup still held a file of an earlier, unfinished save, the next save failed. It now goes around it. From LarpCity 1.4.2.
- **The sun's shadow costs less for the same picture.** Three of the programs that draw it, the one for leaves and coloured glass and two that draw every second pixel, have faster versions from Tequila now. The first runs in Native since 3.9. In our GTX 1650 logs they took about 1 to 1.5 ms of a frame where they ran, up to 5. How much of that comes back hasn't been measured. For cards that work in groups of 32 (NVIDIA).
- **The log says where the card's time goes.** Every three minutes of play Shiraz looks at eight frames and writes one line: which shaders and draws took how long. Native does this already. Nothing on the screen, and nothing to set.

**Native**

- **Half-empty memory on the card is packed together.** A GTX 1650 session of 50 minutes had 220 to 390 MB of the card's memory in pieces that hardly held anything, while Windows kept more than 1 GB of what the card reads in the PC's memory, because the card was full. What's left in the emptiest pieces now moves into the holes of the others, and the pieces go back to the card. That happens mostly in menus; in play only when at least 128 MB come back at once, and no more than once in three minutes. What it gives in fps hasn't been measured. `SHIRAZ_DENSER=0` turns it off.
- **On a full card the textures you see most stay.** Windows moved 650 to 1,300 MB of the game's textures off a GTX 1650, whichever they were. Shiraz now looks every two seconds at which ones the picture reads a lot, keeps those together, and lets the others go first. The rule for what counts as a lot is after clancy-larp, the rest is Shiraz's. What it gives in fps hasn't been measured. `SHIRAZ_TEXTURES_BY_USE=0` turns it off.
- **Coloured squares on the ground and blocks in tattoos.** Steps in which the card builds such textures now wait for each other. From Darner; Shiraz waits only in the few frames after such work.
- **A broken save slot is left alone, and can be used again.** From Darner.
- **Steadier with memory.** The spare copies of textures in RAM shrink in small steps on a thread of their own, and what came back last goes last. From Darner.
- **Three small ones.** A menu isn't slow with a low frame limit and frame generation (Darner). The shader maker ends with the game (Mandy). Looking through the game's views takes less of the processor (Mandy, after Tequila).
- **Pictures that are only wiped need no memory.** The game wipes some pictures every time and never draws in them. They used to take up memory on the card for that. Now they get it when something is really drawn in them.
- **Indirect light: one step less for reflections.** Without ray tracing, the light of surfaces hidden beside others was worked out twice in a frame, and the second time nothing read it. The picture is exactly the same. From Tequila 1.0.
- **Nothing is compiled behind your back while you play.** 4.0 went through some 5,600 shaders that no longer counted as finished, one after the other, for a whole session of 45 minutes. That took about one processor thread non-stop and work of the driver's own on top, on a laptop whose processor and card share one cooler. It now happens while the game loads and in menus. What that gives back in fps hasn't been measured.
- **The driver doesn't compile again behind your back either.** For the first 22 to 35 minutes of every Native session the graphics driver's own threads went on compiling shaders that were already finished, on 1.2 to 1.6 processors. Default has told it not to since 2.7, and in our logs those threads stood still from that second on. Native tells it the same now, as soon as you play. Windows only allows that with Developer Mode on; without it nothing changes. What it gives back in fps hasn't been measured.
- **Things that fade in don't stop the game.** Fading needs a shader of its own. If that one has to be compiled and the plain one is on disk, the thing is drawn plain for a moment.
- **The log names the shaders behind plants, roads and cars.** They're about half of a frame, and the log only said which pictures they were drawn into. Every second look at the card's time now names the programs that colour them. It also says how the time of some 740 small compute programs is spread, which is up to a third of a frame.

**Still open:** 4.1 passes the checks on Windows, but it hasn't been played on a real graphics card yet, so none of what should make it faster is measured. The cars need a look in the game. One of Native's 1,202 renderer tests fails on the test PC's software graphics, as it has since 3.8.

Thanks to Mandy, Darner, LarpCity, Suspect, Tequila, Vodka Continued, clancy-larp and Visix, whose work is in here. docs/CREDITS.md and UPSTREAMS.md name them, and docs/OWN_AND_PORTED.md says what is Shiraz's own.

## 4.0 — Shiraz 4.0: less work for the card, menus without the city behind them, fewer freezes

**Default is still the renderer you get**, and Native stays experimental. Nothing here needs a setting.

**Both renderers**

- **The game waits for your hard drive less.** On a hard drive the game stops the world by itself until what's around you has loaded. Shiraz now remembers which parts of the game's files your last sessions used and reads them back into spare RAM, the newest first, while the drive has nothing else to do: at the start, in menus and while paused. No game file is copied, the memory stays free for everything else, and it's off on an SSD. How much it gains hasn't been measured yet.
- **When the drive stops answering, Shiraz says so.** One start of Native stood on a black screen for a minute with 28 reads waiting, and the log couldn't say why. A read without an answer for 5 seconds is now named in the log and asked for again, and Native tells you on the screen that it's waiting for the drive. If the reads are stuck for a reason of our own, the log says where and Shiraz wakes them.
- **Those waits aren't taken for the pause menu any more.** Some of the "menus that never open" in our logs were the game waiting for the drive. They now have a line of their own in the log.
- **A menu that doesn't come costs you one try, not half a minute.** With the drive busy, the game can sit blurred for ten seconds and give up on its menu. 3.9 then pressed Menu for you twice more and ignored your own presses, so one press could cost 30 seconds. It's tried once more now, and after 3 seconds your own press or B takes you back. In Native what the menu needs is also read in the drive's order, so it gets there sooner. Why the game gives up on it isn't found yet. The log says more about it now.
- **Menu closes the menu at once.** In 3.9 a second press soon after the menu opened did nothing.
- **The settings and save pages without the city behind them.** The pause menu draws about 100 things a frame. The settings pages and the page where you save drew the whole city again behind them: 2,600 to 13,000 things a frame, and 7 to 10 fps on a GTX 1650 in both renderers. The world stands still there, so Shiraz now leaves it as it is and draws only what a menu needs. If the camera moves while the game is paused, as in photo mode, everything is drawn as before. If something looks wrong behind one of those pages, it's this change (`SHIRAZ_SETTINGS_PAGES=0` turns it off). The log says how many milliseconds a frame takes with and without.
- **A menu nobody touches cools down.** After 20 seconds without a press a menu goes back to 30 fps. The first touch brings 60 back.
- **Cars that vanish in front of you: the fix has moved, and isn't proven yet.** 3.9's fix waited at a place in the game that never gave it a turn, so it never looked at a single car. It now runs where the pad's triggers already read your car, once a frame, in both renderers. The log has a line when it starts, each time it keeps a car and each time one goes anyway. Whether it's enough is for the next log to show.
- **Textures right in front of you stay sharp with Texture detail turned down.** One or two levels down took the finest levels off everything, the road under you and your own car included. Now a texture is asked for as if it stood farther away, so what's closest keeps all its detail and nothing gets blurrier than it was. The rule is Mandy's.
- **The loading screen doesn't hold up the load.** The thread that loads the game stood still for most of a frame at every picture of the loading screen. From Mandy. How much time it saves on a hard drive hasn't been measured.
- **A freeze and two crashes of the game's own.** With more than 255 doors and windows in sight the picture stood still for good, asking about a model that isn't one ended the game, and a sound effect could be freed while still in use. From Mandy.
- **Another freeze and two more crashes of the game's own.** A character's movement dropped halfway could keep a lock for good, and the picture stood still until the game ended itself. A task could be deleted while another thread worked on it, and a search that found nothing ended the game on its title screen. From Bedrock (after Tequila, PengVIn, Suspect and QFV).
- **Busy roads can't end the game through a car that's just gone.** The game's scripts look for the car nearest to you. If that car's model had just been unloaded, as when you leave heavy traffic at speed, the game read on where nothing was and ended. Such a car is now skipped, and the log says so when it happens. After Darner and DarlingLucia.
- **Clouds and fog cost less for the same picture.** The three programs that march through clouds and fog are Shiraz's own now: they read the numbers a step needs once, together, and skip what a ray no longer needs. One of them took up to 23 ms of a frame on a GTX 1650. Windows' own software card draws old and new the same to the last bit, over twelve skies made for the test. How much fps it gives back hasn't been measured on a real card.
- **Shapes without data nobody reads.** The game's mesh programs hand more to the card than the pixel program behind them uses, and an NVIDIA card keeps room for all of it, so groups wait for each other. Shiraz leaves out what isn't read. Plants, buildings and other shapes are about half of a frame on a GTX 1650. The gain there is unknown. The reading of the programs is from Tequila.
- **The pass that evens out bright and dark parts is lighter.** From Tequila, with the same values.
- **The log has its slow motion and road loading lines again.** They hung on the car fix and were silent with it.

**Default**

- **Traffic and loading aren't held back by a busy processor.** The game gives the threads that find the way for people and cars, and the one that loads the world around you, the lowest priority there is. On a PC with all processors busy they could stand ready for seconds and not run. They now run just below the rest. Native has always done this and Default never did. How much it does for cars and roads hasn't been measured. The rule is Darner's.
- **The final picture pass reads its numbers the fast way.** It was the dearest single step of a frame in our GTX 1650 log, about 3 ms of 85. An estimate, not a measurement: 0.5 to 1.5 ms less.
- **24 more fog and cloud programs** for the other kinds of sky, haze and smoke. From Tequila, for cards that work in groups of 32 (NVIDIA).
- **Far trees don't go missing for a frame.** On cards that work in groups of 32, up to 16 far trees or plants of a batch could be left out of one picture. Native had this already. From Mandy. Six shaders are prepared again for it.
- **Tattoos, badges, dirt and the lighting's own tables always arrive.** The game draws them once and keeps them. If the shader for one wasn't ready at that moment, it stayed missing for the whole session: a character without tattoos or with black skin, or a room that's too dark. Shiraz waited for four of these shaders and now waits for all of them. From clancy-larp. Native already waits.
- **Saves are written before the game ends by itself.** When the game stopped itself or the graphics card failed, a save it had just handed over was lost. It's written first now, as Native does it.
- **No small squares under bullet holes, blood and paint** where they touch two objects, and none on burning ones (NVIDIA and other cards that work in groups of 32). From Yotikz, by way of Bedrock. Two shaders are prepared again for it.
- **Ray tracing cards: rays see what the game has built.** Rays sent while Shiraz didn't know yet that their scene was built found nothing at all for that frame. They now look where the game told them to, as on the console. From Bedrock. The checks now send real rays on Windows' own software card, and they meet what was built ahead of them. No RTX or RX card has run it yet. It changes nothing on a GTX card. In testing for activity.wtf this is gate G2.
- **The log counts what was forced.** Once a minute it says how many pictures went out by forcing work that still waited, and what rays went without. All of it should be 0. For testers: that's gate G3.
- **Less video memory lost over a long session.** Pieces of the city sit in blocks of video memory, and a block can only go back once it's empty. After half an hour a GTX 1650 held 314 MB of them in 718 MB of blocks, on a card already 1 GB over. Shiraz now moves them together while you have the pause menu open, where a late frame doesn't matter. How much fps that brings back in long sessions is for the next log to show.

**Native**

- **Upscaler mode on Auto means Performance, as the launcher says.** With XeSS or FSR on Auto, Native drew at Quality: 1280x720 for a 1080p picture where the launcher showed 960x544, so 1.8 times the pixels. A mode you picked yourself always arrived. The log says which one it uses and whether it was picked.
- **No forgotten reads.** While a batch of reads was being looked at, reads the game was already adding for the next one could be dropped, and whatever waited for them waited for good. From Vodka Continued.
- **Less copied to the card in every frame.** Without Resizable BAR all the game writes for the card is copied over, about 16 MB a frame in our log. Six large buffers were copied whole though the game had filled only their beginning. Now only what was written goes. On Mandy's PC, where this is from, that halved the copies. On a GTX 1650 it's not measured yet.
- **Shapes no longer drawn from an old frame's list.** Without Resizable BAR, when the game closed a list in the middle of a pass, what the pass wrote behind that never reached the card. New card memory for the frame's data is emptied first, too. Both from Mandy.
- **The log's card times are sorted by kind of work**, with the changes of picture layout apart.
- **Opens on the monitor you picked.** The launcher's Monitor setting never reached Native, so it always came up on the main one. The game's window and the loading window before it both use it now.
- **The pause menu keeps its fps however long it's open.** On a full card Native moves pictures nobody has drawn into for a while out of the card's memory. It counted the time in a menu too, so after one or two minutes the pictures behind the menu went, while the menu still read them every frame: 60 fps became 38 on a GTX 1650, until you went back to the game. Time in a menu doesn't count now.
- **More room for cars and near roads on 4 GB cards.** Native gave the game a third of such a card for everything it loads, and Default gives it half since 1.6.3, because cars went missing at a third. Native has half now too, and the map, the phone and menus keep all of theirs. Not measured yet.

The first start after the update can take longer. On NVIDIA cards both renderers make their pipelines for shapes again, and a few dozen shaders with them, once.

**Still open:** 4.0 passes the checks on Windows, but nobody has played it on a real PC yet. What the lighter clouds, fog and shapes give in real fps isn't measured. The cars and the pages without the city behind them need a look in the game. One of Native's 1,184 renderer tests fails on the test PC's software graphics, as it did for 3.8 and 3.9.

Thanks to Mandy, Tequila, Bedrock, clancy-larp, Vodka Continued, DarlingLucia and Darner, whose fixes are in here. docs/CREDITS.md and UPSTREAMS.md name them, and docs/OWN_AND_PORTED.md says what is Shiraz's own.

## 3.9 — Shiraz 3.9: focus without blocks, sharper roads, one set of saves

**Default is still the renderer you get**, and Native stays experimental. Nothing here needs a setting.

**Both renderers**

- **One set of saves.** Default and Native now use the same saves folder, so what you save in one is there in the other. The first start copies both old folders whole into `saves-kept` and never deletes them. For each slot the newest save wins. Where that isn't clear, Default's stays and the other one is in the copy.
- **"Couldn't load save" gets more tries.** A save that Windows won't open is tried again for up to 5 seconds before the game hears of it. The two saves before the last one stay on the disk, and a damaged save falls back to the one before it. Every load and save has a line in the log.
- **Cars don't vanish while you look at them.** The game clears far traffic to save room, and did so in plain view. It now waits until the car is out of sight, far off, or the room is really needed.
- **The menu button opens the menu on the first press and stays there.** A second press while the menu was still loading sent you straight back to the game. It no longer counts.
- **Quick button presses count at low fps.** The game looks at the pad once a frame, so at 10 fps a short press could fall between two looks. It's kept for the next one now.
- **Roads get sharp sooner.** The game's thread that asks for sharper textures gets a processor when it falls behind. On a hard disk, reads that lie close together go together, also when thousands wait, so all of them get through sooner.
- **F9 is one design in both:** the short panel, the full one, off. When it's on, only the health bar's own pieces move out of its way. The map, the weapon wheel, its words and everything else stay where they are.
- **The frame generator you pick is the one that runs.** If it can't, the launcher, F10 and the log say why, and no other one takes its place. With the game's own upscaler (TAAU) only Optical flow can make frames, and only in Default: Native has none. DittoSR, FSR and XeSS need FSR or XeSS as the upscaler.
- **Stop works at once and closes the game for certain.** The launcher asks the game to close, gives its saves up to 8 seconds, ends every process it started, and only then says it stopped.
- **Menus at 60 fps.** The start menu, pause menu, map, saves and settings were held at the console's 30. The game's own limit is back as soon as you play. If you chose a frame-rate cap in F10, it counts in menus too.
- **Changing the XeSS mode while playing no longer ruins the fps.** XeSS and its frame generation work in memory Windows keeps on the card, and it is used again after a change.
- **Logs stay small.** No log file gets past 24 MB. The log also says when slow motion starts and ends, how many generated frames were shown, and how even the frames were.
- **Two more fixes in the game's own code:** the world is cleared after people are placed in it, not meanwhile, and leftover light is cleared after a change of the graphics settings.

**Default**

- **Focus and other slow motion without blocks when you use the game's own upscaler.** The shared picture memory is laid out as it was when that was clean (1.8 to 2.1). It takes about 260 MB more of the card, only with the game's own upscaler.
- **Near roads and walls stay sharp on a full card.** Once a 4 GB card was full, even the nearest textures were cut to a quarter of their size each way, for the rest of the session. Now only the middle distance and beyond is thinned, and it comes back after 7.5 calm seconds instead of 450 frames.
- **After a change of the upscaler or its mode**, the game's shared picture memory goes into the block that's already there. Before, a second one of about 800 MB was made beside it.
- **Less clearing.** Textures only shaders write keep what they hold when the game lets them go, as on the console.
- **Sound:** a piece of audio that waits its turn is played before one that came after it.

**Native**

- **The launcher's settings reach Native, and F10's changes reach the launcher.** 3.8 copied them only once, ever. That includes skipping the intro.
- **It starts with the game's own upscaler** if you never chose one. It was FSR before.
- **Far fewer freezes during play.** More of the shaders you use are loaded before you play, Windows' file of them is kept in the PC's memory, and the driver's own compiling keeps to two processor threads while you play. While its shader loads, something that would fade in or out can appear or go at once.
- **A much shorter first Prepare Shaders.** It makes the shaders play is known to use, not all 115,307. The rest is made while the game loads its menus.
- **Room on a full card:** pictures the frame is done with lie beside the card, the map's and menus' large ones too, and new texture memory is made in the background.
- **The game's own stop after slow frames** no longer ends it.
- **Picture fixes:** far plants no longer go missing for a frame on some cards, lamps no longer read light values before they are written, and the sun's shadow through coloured things runs a faster shader on NVIDIA cards.

**Launcher**

- The Play page says which renderer Play will start.
- The two video memory settings are gone, and so is the tip that recommended FSR Quality with 2x frames. Shiraz looks after the memory itself. Native's row for it in F10 is out too.
- The Console page keeps up with the game and keeps its last lines when you press Stop.

After the update Native remakes about 740 shaders, once.

**Still open:** these fixes pass the checks on Windows but haven't been played on a 4 GB card yet, so the focus fix, the roads, the cars and the freeze fixes need a run there. In Default the focus and road fixes can take a few hundred MB more of the card, and fps could drop where it's already full. One of Native's 1,161 renderer tests fails on the test PC's software graphics, as it does for 3.8. A few seconds of stalls when a save first loads are still there in Default.

Thanks to Darner v2026.12.28.01, Mandy, LarpCity, qfv, Beer and Visix, whose fixes are in here. docs/CREDITS.md and UPSTREAMS.md name them, and docs/OWN_AND_PORTED.md says what is Shiraz's own.

## 3.8 — Shiraz 3.8: Native plays, and both renderers hold up longer

**The Native renderer starts now.** In 3.7 the launcher looked for it in its own settings folder (`AppData\Roaming`) instead of the folder you extracted Shiraz to, so Play and Prepare Shaders only said it was missing. It is in the zip and in the update from 3.7, and every release is now checked by having its own launcher find and start both renderers.

**Default is still the renderer you get** unless you pick Native under **Settings → Game & Paths → Renderer**.

**Both renderers: 17 places where the game stops itself or stands still**

The game was made for one console and stops itself when one of its own lists is full or something it wants is gone. A slow disk, a full card or a long session gets there. Shiraz now gives those lists more room, or skips the one thing that's missing and plays on: jobs, texture records, vehicle detail, objects that break apart, scripts as a session ends, and more. 14 are in both renderers and 3 only in Default, where Native has its own. They change only the game code they were made for (1.0.2.1), and there is nothing to set.

**Default**

- **Work waits for the copies it reads from**, so a pass no longer runs before its data is there.
- **The game waits less for the card.** When it asks about one piece of finished work, it goes on as soon as that piece is in, not everything behind it.
- **A frame waits for the work it shows.** Only what hasn't come after 5 seconds is passed.
- **All of a mesh draw is drawn**, also when it asks for groups in more than one direction or leaves the count to the card.
- **Cards with 6 GB or more** wait for each shader and leave nothing out of the picture. Ray tracing cards with 8 GB or more start at the console's own picture where you haven't picked an upscaler or size. On a GTX 1650 the picture settings and Quick Start stay as they were.
- **Windows 10** starts where it refused some of the game's shader layouts.

**Native**

- **Room on small cards.** Textures that have to leave a full card wait in the PC's memory for 30 seconds and come back without being read from disk again. Pictures the frame no longer uses leave first, less is held in reserve, and memory blocks are only cleared out when what's in them fits elsewhere.
- **Without Resizable BAR** (GTX 1650) about 127 MB that every frame reads now lies on the card instead of in the PC's memory.
- **Less processor work for each draw.** With ray tracing off, the game also stops preparing its scene for the rays.
- **Fewer freezes on a first drive.** Shiraz brings the list of the game's 99,323 pipelines, so Prepare Shaders compiles them before you play, with the forms the game only makes while playing. Before, a PC with no list of its own compiled most of them during play.
- **What you see for the first time loads before finer detail**, and one reading thread stays free for urgent reads.
- **Crash fixes** for long play: textures read after they were gone, objects moved by two threads at once, particles that asked a card for too much.
- **Picture fixes:** no dark boxes where many lights meet at night, no black spots from broken light values, no thin ring on the ground behind a wheel, and sharpening leaves the sun as bright as it is.
- **5.1 sound** where Windows mixes it, and no "not responding" window while it loads.

After the update Native remakes the few shaders that changed, once.

**Launcher**

- **Prepare Shaders** says why Native couldn't finish, and that what it made is kept.
- **The first Prepare Shaders of Native** finds the Default renderer's list of pipelines when you moved the shader cache folder too.
- **PC Setup** sets the high performance GPU for the Native program where it really is.
- **Storage** counts and clears the Native renderer's logs with the launcher's.
- **Clearer messages** for a card Native can't run on and for a missing Direct3D 12 Agility SDK, which is under Runtimes.

**Frame counts and Benchmark mode**

- **F9's rate in brackets with XeSS frame generation** is what Intel's library says it showed, not the game's frames times two.
- Benchmark mode follows gate rubric v3. docs/BENCHMARK.md says where each gate stands. Replacement shaders (G1b) still fail it in both renderers.
- In Benchmark mode a draw in Native waits for its shader as long as the driver takes.

**Still open:** Native's speed and looks on a GTX 1650 need a longer run, and the ray tracing part of this version needs one on an RTX card. If Native gives you trouble, pick **Default**.

Much of the Native work is from Mandy, with more from Vodka Continued, LarpCity and qfv. docs/CREDITS.md and UPSTREAMS.md name it all, and docs/OWN_AND_PORTED.md says what is Shiraz's own.

## 3.7 — Shiraz 3.7: two renderers, Default and Native

**Shiraz 3.7 has two renderers, and you pick one in the launcher.** **Settings → Game & Paths → Renderer** has **Default**, the renderer Shiraz has always used, and **Native (experimental)**, Shiraz's own build of a native renderer. Default is picked for everyone, also when you update from 3.5 or 3.6. Play runs the one picked and nothing else, and each has its own Prepare Shaders.

**Default renderer**

- **3.5's renderer, with all of it kept:** lighting, the phone, the focus fix, Quick Start, Reverse ReBAR, Benchmark mode, XeSS, FSR and DittoSR.
- **Six faster compute shaders**, exact rewrites from LarpCity v1.4-rc.4 and Coroq 1.5.1.
- **Card memory on a 4 GB card:** the heap the game's draws read from gets high priority to stay on the card, and emptier buffer heaps are left to empty so Windows can take them back.
- **A fix from LarpCity #1376:** a released view heap waits for the work still using it.
- **The title's ray scene rests** while nothing reads it.
- **Max FPS is gone**, as asked.

**Native renderer (experimental)**

- **Shiraz's own F10 and F9 from 3.5**, the game's own pause menu, 3.5's button prompts, trigger feel and Accurate Xbox Vibration. No Darner name, logo or colours on screen.
- **Prepare Shaders, then Play, all in the launcher.** It makes the native renderer's shaders and pipelines and shows how far it is; a stopped run carries on where it was, and an update makes again only the shaders that changed. No windows, achievement pop-ups or start-up advice of Darner's before or during the game; Darner's achievements are gone.
- **Card memory on a 4 GB card:** new buffer memory comes from the fullest heap first, empty heaps are the first Windows moves off the card, new memory begins with the game's own bytes, and textures Windows moved off come back once there is room (from Darner 12.27).
- **Shader fixes:** helper lanes take their own value in wave reads (from LarpRTX), and every loop the safety limit stops is named in the log once, for Benchmark mode's G4.
- **Darner 12.27's fixes:** twice the room for the world's objects, a script reading a missing object goes on, no second car shadow with FSR frame generation.
- **Your saves and in-game settings come along** on its first start, into the native renderer's own folder. XeSS upscaling and frame generation, FSR, DittoSR, Benchmark mode, and the Ultimate Edition and Vice City Pack switches are there.

Building from the source with `scripts\build-release.ps1` gives both renderers.

Credits: VODKA (skuza), Darner (TrustNo1 and contributors) and its first form Hustler (CoinTosser), LarpCity, Coroq, Tequila (recompdev), LarpRTX (cixxwastaken) and TrueKeys (FiveNine), with the others in docs/CREDITS.md. What is Shiraz's own and what came from where is in docs/OWN_AND_PORTED.md.

3.7 hasn't been run on a real PC yet. The Native renderer is new and unproven; if it gives you trouble, pick Default again. Going back to 3.5 is in **Settings → Game & Paths → Previous versions**.

Updating from 3.5 in the launcher works as usual. If you changed 3.5's FSR, XeSS or DittoSR files, 3.5's updater can't take the full download (it is too big for it, as 3.6's was): download `shiraz-win64.zip` from this page once and extract it over your Shiraz folder.

## 3.6 — Shiraz 3.6: a native renderer

**Shiraz now draws with a native renderer.** The game's own program is made into a Windows program on your PC and draws straight through Direct3D 12. It is Darner's native renderer, whose first form is Hustler by CoinTosser, brought into Shiraz with its credits and under Shiraz's own names and folders. There is no setting for it: it is simply how Shiraz runs now. The native renderer is new in Shiraz.

- **The first start prepares the shaders, and it can take a while.** Shiraz makes every shader in your game files into programs for your card once, with its progress in the launcher, and then the game prepares its pipelines before play in a window of its own. Closing it partway is safe: the next start goes on where it stopped.
- **Your saves and in-game settings come along.** On its first start the native renderer copies the saves, the game's kept storage and `settings.ini` from 3.5 into its own folder, `%LOCALAPPDATA%\Shiraz\native\data`, before the game writes anything. The originals stay as they are, so going back to 3.5 still has them. What you save from now on stays in the native folder and doesn't go back to 3.5.
- **Shiraz's older renderer stays as a backup.** If the native renderer can't start on a PC (an older card without mesh shaders, another game build, a missing file), the launcher starts the older one by itself and says why.
- **Lighting, night and car lights, the phone and the menus are Darner's native ones.** Press F10 or F1 in the game for its menu.
- **Your console choice carries over** (Series S by default), and so do the launcher's **Ultimate Edition** and **Vice City Pack** switches: the native renderer tells the game it owns exactly those, as 3.5 did, and nothing with them off. Darner's own Find DLC row isn't in Shiraz.
- **Nothing of an installed Darner is read or written.** Saves, caches, screenshots and the log stay in Shiraz's own folders.
- **No DLSS on a card without it:** no DLSS 5 page, no DLSS note and no DLSS in the upscaler's list. The window says Shiraz.
- **XeSS upscaling in the native renderer**, ported from Tequila's native renderer (recompdev). Pick XeSS as the upscaler in F10. XeSS and FSR frame generation are there too, and so is **DittoSR's frame generation** (2x), driven as in 3.5.
- **Your 3.5 picture choices carry over as they were:** the upscaler and its quality (XeSS Performance draws at 960x540 for 1080p, as before), frame generation on or off, and the generator. 3.5's optical flow generator isn't in the native renderer, so FSR's 2x takes its place.
- **Reads for loading:** a read the game stands still for now goes before the streamed reads already waiting, and the next piece of a file is joined to a read from further down the line, so a hard disk seeks less.
- **Benchmark mode works with the native renderer.** The launcher's Benchmark mode locks the run to the Series S or Series X preset, waits for every pipeline, and writes a "Shiraz benchmark receipt" with gates G0 to G6 to the log every 15 seconds. For now every native run ends in REJECT on G4, because the shader pack's loops have a pass limit. Details in docs/BENCHMARK.md.
- **The log says where the processor's time and the card's idle time go.** Every 30 seconds a line gives each thread's share of the processor, and the card's time line now splits what lies between its lists: a new call, a wait for the card, a wait for the processor, or a picture going to the screen.
- **Loading is measured for a read-ahead.** The log now says how many of the game's reads a read-ahead would have had, how long they waited and what it would have read for nothing. Nothing is read ahead yet and nothing is copied to C:; the numbers decide whether 3.7 gets one.
- **Faster versions of six of the game's compute shaders in the native renderer**, from Shiraz's other renderer: LarpCity's five exact ones (the volumetric light gather, the temporal resolve and two smaller passes) and VODKA's volume step. The first start of 3.6 makes the shader pack with them. Their gain on the GTX 1650 isn't measured yet.
- **Card memory:** textures the game has surely finished with go to the bottom of what Windows keeps on the card, so they are moved off before anything a frame uses. Nothing is freed or changed.
- **Less of a white flash when turning into the sun**, from Tequila (recompdev).
- **Update takes one click.** The launcher no longer throws the click away while it is checking your PC, and the PC checks can't hang. Updating from 3.5 still uses 3.5's own launcher once: let it finish "Checks complete" before you press Update. On Shiraz 3.0 or older, download 3.6 by hand once. If 3.5's launcher refuses the update over a size limit, download 3.6 by hand once too; 3.6's launcher takes the larger download from now on.

**What's no longer there from 3.5's renderer:** Shiraz's own lighting for rooms without ray tracing, the phone screen fixes, the galaxy eyes clamp, optical flow frame generation, Max FPS, the bounce light, the first-load wait and the per-case Xbox vibration choices. The native renderer has its own versions of some of these, such as its own trigger rumble, FSR and XeSS frame generation and its own rain fix. Most of the launcher's Advanced settings only apply to the older renderer.

Credits: Hustler (CoinTosser), Darner (TrustNo1, Khaled Abbas and contributors), Tequila (recompdev), LarpCity, TrueKeys (FiveNine) and VODKA (skuza), with the others whose code is in Shiraz in docs/CREDITS.md.

The native renderer hasn't run inside Shiraz on a GTX 1650 yet, and no fps gain for 3.6 is measured. Focus mode is Darner's own.

## 3.6 details


- **Shiraz now draws with a native renderer.** The game's own program is made into a Windows
  program on your PC and draws straight through Direct3D 12, instead of through Shiraz's
  compatibility layer. This is Darner's native program (its first form is Hustler by
  CoinTosser), imported with its history and credits, under Shiraz's own names and folders. It is
  the only renderer you see: there is no setting for it. Lighting, the night and car lights, the
  phone and the menus are Darner's native ones.
- **Shiraz's older renderer is kept as a fall-back.** Where the native renderer can't start on a
  PC at all (a card without mesh shaders, enhanced barriers, tiled resources tier 2 or resource
  binding tier 3, another build of the game, or a missing part), the launcher starts the older
  renderer by itself, once, and says why. `SHIRAZ_RENDERER=current` starts it directly.
- **The first start makes the shader pack.** Shiraz reads every shader in your game files once and
  makes them into programs for your kind of card (`native\render.pack`), with its progress in the
  launcher; then the game compiles its pipelines before play with its own window. Closing it
  partway is safe: a pack is only used once it is whole and noted as made, and the next start
  goes on where the last one stopped. It is made again only for another kind of card.
- **Your saves and in-game settings come along.** On its first start the native renderer copies
  the older renderer's saves (the newest version of each), the game's kept storage and
  `settings.ini` into its own folder, `%LOCALAPPDATA%\Shiraz\native\data`, before the game writes
  anything. The originals are only read, so 3.5 and the older renderer keep playing from them,
  and nothing is copied over saves the native renderer already has. The copy is made once; if it
  fails, the native renderer doesn't start and the older one plays from the original saves.
  Progress made in the native renderer does not flow back to the older one.
- **The launcher's console choice carries over** (Series S by default), and so does the cap on
  unpacked textures kept on the disk.
- **Nothing of an installed Darner is read or written.** The native renderer keeps its saves,
  settings, caches, screenshots (`Pictures\Shiraz`) and log (`native\logs\native.log`) in
  Shiraz's own folders, and its NVIDIA profile is "Shiraz Native".
- **No DLSS 5 page on a card without DLSS.** The native menu's DLSS 5 page shows only where
  NVIDIA's library is there and the card traces rays, which every RTX card does and no GTX does.
- **The window says Shiraz.**
- **XeSS upscaling** (native). XeSS takes the engine's upscaler's place as FSR does, reading the
  engine's description as for DLSS, with Intel's `libxess.dll` from Shiraz's own `xess` folder.
  Ported from Tequila's native renderer, `native/crates/tequila-pc/src/render/xess.rs` at 4d7b4091
  (recompdev, GPL-3.0-or-later), with its wiring in `dlss.rs`. The upscaler setting gains `xess`, so
  a 3.5 `settings.ini` with XeSS chosen keeps it. On a card without DLSS the F1 upscaler row steps
  over DLSS and its note isn't shown; the drop-down list still has it, and picking it gives the
  game's own upscaler.
- **Reads the game waits on go first** (native). A read a thread of the engine stands still for
  went to the back of the urgent line, behind up to some 2,000 streamed reads on a hard disk; now it
  goes in front, in its order.
- **Joined reads look further** (native). The next piece of the same file is now looked for 32
  places down its line, not only right behind, and read with the one before (same 256 KiB and 4 KiB
  limits). Darner's own fresh-save prologue on the GTX 1650 laptop did 515,371 reads of about 30 KB
  in 8 minutes, 29% of them joined; every other one is a seek on a hard disk. Not measured.
- **Textures surely over with go to the bottom of what stays on the card** (native). Darner's log
  on the GTX 1650 had card memory at up to 1.9 times Windows' budget, with 564 MiB of drawn textures
  nobody wrote for two minutes, 147 MiB of them surely no part of the picture any more. Those now get
  Windows' lowest residency priority, so Windows moves them off the card first; one written again
  gets the usual priority back at the next log interval. Nothing is freed or changed, so one the game
  reads again is only brought back. Darner saw no frame time change from card memory over budget on
  its card, so the gain on a GTX 1650 needs a run. `SHIRAZ_NATIVE_STALE_AWAY=0` leaves them.
- **Less of a white flash when turning into the sun** (native): the exposure's sum waits for its
  emptied histogram, from Tequila f8be5fa3 (recompdev, GPL-3.0, after larp-more-better v0.6.1).
  `SHIRAZ_EXPOSURE_WAIT=0` turns it off.
- **Update takes one click.** In 3.5 a click on Update while the launcher's PC checks were still
  running was thrown away with "Checking your PC…", so it could take many clicks. Now the click
  always counts: the launcher stops its own running check (ending only the program that check
  started, such as `vodka.exe nvprofile`), starts no new one and installs. A click while a mod
  change, a runtime download or a PC fix is running waits for it with the update's progress
  shown, and an update that meets another operation that just started tries again by itself.
  The Update button is only greyed out while the game runs.
- **The PC checks can't hang any more.** Every program they start has a time limit (15 seconds
  for reg, tasklist and PowerShell, 30 for the NVIDIA profile check), they run once at start
  instead of again for every page that asks meanwhile, and launcher.log gets a line with each
  step's time, so a slow step shows up. Settings are kept, and a failed install unlocks the
  launcher as before.
- **Updating from 3.5 to 3.6 still uses 3.5's own launcher**, which has the old behaviour one last
  time. Waiting until the Setup page shows its results before clicking Update avoids it.
- **The downloads carry the native renderer.** The zip, the installer and the in-launcher update
  (also from 3.5) now put its three files in a `native` folder in Shiraz's folder:
  `shiraz-native-start.exe`, `shiraz-native.exe` and `shiraz_native.dll`. What it makes there
  itself (the shader pack, the game's PC program, its log) is kept by updates and by uninstalling.


### Shiraz's older renderer (now only the fall-back)

These changes went into the older renderer before native became Shiraz's renderer. They only take
effect where the native renderer can't start.

- **XeSS's and frame generation's working memory can stay on the card ahead of the game's
  textures (off by default).** Both libraries used to make the memory for a frame's own work themselves, at the
  same priority as the game's streamed textures, so Windows could move it off the card as a
  session went on. In the long 3.5 logs frames slowed as Windows moved memory other than the
  streamed textures off the card, and Darner Native and VODKA 0.9.1, with frame generation off,
  slowed far less over a session on the same PC. Shiraz now makes that memory itself, one step
  above normal: Windows moves the streamed textures first, and this before anything that was
  already high, so nothing high is pushed off sooner. If Windows starts moving more than 400 MB of
  high priority memory, or frames stay over 250 ms, it goes back to normal by itself for the rest
  of the run. Picture unchanged, frame generation's default unchanged. Whether it stops the
  slowdown needs a long run; the log says how big the heaps are. Off by default since native became the
  renderer: `SHIRAZ_UPSCALER_HEAPS=1` turns it on, as the raised heaps can go past a 4 GB card's
  budget.
- **The first load now also waits where the game hands you control.** On 3.5 you were still put
  inside your car on the first load. In that log the two waits came on the first, near-empty
  world frames, and then 3.5 took the game's own camera that comes next as the end of the first
  load: that camera started with 4,910 of the game's disk reads still waiting and gave you
  control 24 seconds later with 542 still waiting. Now the first load's camera waits where it
  starts and again where it hands you control. The first load counts as over only after that camera, or 3 minutes after the world first came up; in the 3.3, 3.4 and first 3.5 logs 3.5's rule would have ended it before that camera, unheld, every time. A wait ends
  early once the reads stop going down for 4 seconds, since a stuck read would otherwise keep it
  to its 15 second cap, and all of a run's waits together last at most 30 seconds. Later
  cutscenes and play never wait, as in 3.5. The log line now says how far the game's own clock
  moved during each wait, which shows whether the game really stands still while it waits. That
  the spawn comes from the disk being behind is still a guess.
- **The rain log says what fills the depth the rain is tested against.** In the second long 3.5
  log the rain's own draws (39 measured) reached the screen with triangles and ran no pixel at
  all. They test depth against a 960x544 depth texture that isn't the scene's main one. The log
  now says once each what clears it (and to what), what copies into it, which draws write depth
  into it and whether it is taken into use from shared memory without being cleared. Logging
  only; the rain isn't fixed.
- **Bounce light gets real depth.** In the long 3.5 log the bounce light read nothing but zeros
  as depth (mean depth 200 m, the largest value 0), so it never added light. The depth the game
  gives its upscaler turned out to be the very texture the ambient light reads, so 3.5's fix
  never took effect. Now the bounce light makes its own view of that texture's depth plane, and
  a test on a WARP device with a depth-stencil texture like the game's shows it reading the depth
  that was written. The RT-off ambient light keeps the game's own view, so its look is unchanged.
  The log names the format and plane of the game's own view once, to show whether that view was
  the cause (inferred, not proven: it may read the stencil plane, which as a float reads as 0).
  Not run on the 1650 yet. Where the game left only the stencil plane readable and the depth
  plane still in its depth-writing layout, the bounce light now makes the depth plane readable
  for its own pass and puts it back right after; on a compute queue, where that isn't allowed,
  it keeps the ambient light's depth as before. The log says once which layout it found.
- **Less of the card's memory held empty in buffer heaps.** In the long 3.5 log the layer's card
  heaps for the frame's buffers held 96 to 192 MB on the GTX 1650 with only 7 to 29 MB in use:
  a buffer that didn't fit in the fullest heap landed in an emptier one and kept it. Now, when
  they hold more than two heaps' worth (64 MB) free for 20 seconds, the emptiest one gets no new
  buffers while another has room, and is released once its last buffer goes, which is only after
  the card has finished with it. One heap at a time, and one that doesn't empty is given up after
  two minutes. `SHIRAZ_BUFFER_HEAP_DRAIN=0` turns it off. The geometry heaps are left as they
  are. The card memory summary counts the heaps released this way. Not run on the 1650 yet.
- **A log line for what Windows keeps off the card.** Every 30 seconds the card memory summary
  now sets the normal-priority memory Windows moved to the PC's memory against Shiraz's own
  normal-priority textures, and names the copies of the game's memory and what lies outside the
  pools (XeSS, frame generation, the driver), which every frame reads, with their sizes.
- **A released view heap waits for the card.** When the game let go of a shader view heap, the
  layer's copy of it went at once, though lists still on the card could read the textures and
  buffers its slots show. Now it goes once the running submissions have finished, from
  LarpCity 6084426c (#1376, gamingwithhomie, GPL-3.0-or-later). It guards against a rare wrong
  read or card fault and costs nothing a frame.
- **Not in 3.6: higher priority for the copies of the game's memory.** The 3.5 log says Windows
  moves 0.7 to 1.0 GB of normal-priority memory that isn't textures off the card. Raising the
  copies (about 500 MB) would have put up to 3,840 MB above normal in late play, past the
  3,344 MB budget before XeSS and frame generation, which is what 3.3's 3 fps collapse is
  suspected of. The new log line measures it first.
- **XeSS's and frame generation's memory, measured properly.** Their size was the card's
  growth while they started, and XeSS starts as the world loads, so in the long 3.5 log it was
  given 659 MB that was partly the world's own. Now what Shiraz made meanwhile is taken out, and
  both say once how much memory they take for a frame's own work, as Intel's libraries report
  it. Together with the new line on what Windows moves off the card, the next long log can say
  whether their memory is what goes to the PC's memory late in a session. Logging only.
- **The rain log measures every new draw in rain.** The card's counts were taken by whichever
  draw came first after each pause, so the instanced draw that is new in rain (up to 25,000
  copies a frame in the 3.5 log) was never measured. Now the draw measured least goes first.
  This is logging only; rain itself is unchanged.
- **Faster versions of six of the game's compute shaders.** These write the same picture as the
  game's own with less card work, and all of them run with ray tracing off:
  - The sky and air light (cf7a9d328289d2a8), from **Coroq 1.5.1** (f0fef15,
    `engine/shaders/by-hand`, GPL-3.0-or-later). Coroq says it gives the same picture to the bit.
    On the GTX 1650 the game's version took 0.07 to 0.77 ms a frame in the card time logs.
  - Two parts of the volumetric light gather (8bbcbda6008eaa37, c7feccae4e01e454), the temporal
    resolve (df11dcd012cd7382) and two smaller passes (68029c67dca01425, e535cfd7baac93b8), from
    **LarpCity v1.4-rc.4** (794fb715, GPL-3.0-or-later), with its exact math. The gather took
    about 1.9 ms a frame on the GTX 1650 in the 2.7 card time log. LarpCity's faster but looser
    math for them (`LARP_FAST_REPLACE`) is left out, because it can change the picture.
  - Two of them are written for 32-lane waves, so on a card that runs 64 (some AMD cards) the
    game's version is used instead, as in LarpCity. A GeForce always runs 32.
  - The gain on the GTX 1650 isn't measured yet.
- **The game's most used card memory stays on the card.** The card's copy of the game's graphics
  heap, which every frame reads, now has high priority, so when the card is full Windows moves
  textures to the PC's memory before it. In 3.5 it sat one step lower, probably in the same group as the
  textures (likely, as Windows groups priorities), and the long 3.4 log had 1.2 to 1.8 GB of that group moved off late in the session.
  Vodka Continued measured 47 instead of 61 fps with that heap moved off on an RTX 4070 SUPER.
  This is the one rank taken from Vodka Continued d4c75ba (ClemEsBot1, GPL-3.0, after Darner
  pull request 1180 by Baphomet), not 3.3's other ranks. The log says once what the heap was
  made with. Not measured on the GTX 1650 yet.
- **The log says what goes up of the game's graphics heap each frame, by kind.** The line was
  only in debug builds. It shows how much of the roughly 28 MB a frame is the game's kept data,
  which it sends whole at every cache write-back. Coroq 1.5.1 sends only the pages of it that
  changed, and the next log shows whether that is worth bringing in.
- **Less CPU work a frame with ray tracing off.** On a card without ray queries, like the GTX
  1650, every ray already misses and nothing builds or reads the game's ray tracing scene, but
  the game still prepared it every frame. Now that task rests, in the form the game uses in its
  menus. Coroq 1.5.1 (the Coroq contributors, GPL-3.0-or-later) measured 6 to 7 ms less CPU work
  a frame on 6 cores with the same picture. It acts only on game build 1.0.2.1 when every byte
  of the game's code there matches. The log says in how many frames it rested and how long the
  game's call took, and the hot thread line shows whether the busy game thread gets lighter.
  The GTX 1650 is mostly held back by its card, so the fps gain may be small. Not run on the
  GTX 1650 yet.
## 3.5 — Shiraz 3.5: no first-cutscene freeze from the driver's shader cache, more card memory in long sessions, a bounce light that can work, and the first-load wait fixed

- **No more long freeze at the first new shader in play.** With Spare RAM on, the NVIDIA driver
  read its whole 16 GB shader cache file at the first shader it didn't know, which in a 3.4 log
  froze the first cutscene for 24.8 s. The driver now reads it in the background while the game
  loads, and the PC's memory is given back as it goes (after VIcious Cycle).
- **The first-load wait only waits on the first load.** In 3.4 a second hold could come later in
  play after a short pause and freeze the picture for about 4 s. Now the holds end once you're in
  play.
- **More card memory for the game in long sessions.** The memory blocks that hold the world's
  geometry are half the size, so empty ones go back far more often (in a two-hour 3.4 session they
  held 50 to 470 MB empty). The spare copies of depth textures are made only when the game uses
  them. The driver's command memory is let go and made again every few minutes, so it shrinks back
  to what a frame needs. None of them changes the picture or which memory Windows moves off the
  card first: 3.2's order stays.
- **The bounce light can work now.** It read the same depth as the RT-off ambient light, which in
  the 3.4 logs was empty (every pixel 200 m away or more), so it never added anything. It now reads
  the scene depth the game gives its upscaler, so it needs XeSS or FSR upscaling on. The RT-off
  ambient light reads what it did, so it looks the same.
- **More in the log for the slowdown late in long sessions:** the game's streaming pool and
  category budgets every 30 s, and what may make up the card memory no pool accounts for (it
  grows in every version, about 30 to 500 MB over a session).
- **More in the log for the missing rain drops:** the program that only appears in rain is now
  counted (pixels shaded) and described once (depth test, blend, targets), and the ambient light
  says what depth it reads, for the bounce light.
- **Upstream:** VIcious Cycle added.
- **Updates:** from 3.5 releases are tagged in two parts (v3.5). Launchers on Shiraz 3.1 and newer
  update as usual. If you're on Shiraz 3.0 or older, your launcher can't see this release:
  download 3.5 by hand once from this page.

Not run on a GTX 1650 yet: the startup cache read, the memory changes, the bounce light's new
depth and the new log lines. How much of the late slowdown the memory changes take away isn't
measured; the missing rain drops aren't fixed, and the new lines are there to find their cause.

## 3.5 details

- **The bounce light's depth.** A shader view of the light's size that the title gives its
  upscaler as the scene depth, through the upscaler's own input path (alias copies and its state on
  the list), in a slot of its own (`t1`). Only the bounce light's part of the pass reads it: the
  point, its facing and its samples. The ambient light reads `t0` as before. A WARP test checks that
  with the bounce light off its depth changes nothing, bit for bit, and that with the ambient
  depth empty it adds light from its own. Without an upscaler, or where the upscaler's depth is the
  same texture or another size, it reads the ambient light's as before. A launch line says which
  textures the two are, and the bounce light's line gives the share of its depth at 0 and its
  largest value. `SHIRAZ_BOUNCE_DEPTH=0` keeps 3.4's.
- **Geometry heaps of 2 MB** for chunks under 1 MB (`SHIRAZ_GEOMETRY_HEAP_MB`, 4 was 3.4's). In the
  long 3.4 log the 4 MB heaps held 48 to 472 MB free beside 580 to 955 MB of chunks. Nothing moves:
  3.3's chunk move stays off. The summary's `heaps_free` gives what they hold empty. How much comes
  back isn't measured yet.
- **Depth twins made at their first use, by default** (`SHIRAZ_LAZY_TWINS=0` as 3.4). 316 were
  alive all through the long 3.4 log. SHADDER 12's notes put the saving at 150 to 200 MiB; not
  measured on a GTX 1650. The summary's `depth_twins` gives how many are alive and how many were
  made at first use.
- **Command allocators let go after 1,800 resets on Windows** (`LARP_ALLOCATOR_RESETS=0` as 3.4),
  one a frame at most and only once every list recorded from it has finished, as under Wine since
  2.x. How much memory the driver gives back isn't known; the untracked memory line gives
  `command_allocators` and `command_allocators_released`.
- **Where the busiest thread runs.** In the long 3.2 and 3.4 logs one of the title's threads ran
  at 55 to 87% of a core in the slow stretches. When a thread uses 40% of a core or more, its stack
  is read 50 times 10 ms apart every 30 s and one line gives its modules and commonest paths, so
  the next log says whose code that time is (`SHIRAZ_HOT_THREAD=0` off).
- **The first-load wait no longer comes back later in play.** In the long 3.4 log its second
  hold came 13 minutes in, after one of the game's own short pauses, and froze the picture for
  3.9 s. The first load now counts as over once the world has been up for 30 s without a break,
  or a cutscene has come after it, and no hold comes after that. The first hold in that log
  worked as meant: 4.7 s, 717 waiting reads down to 12.
- **The NVIDIA driver reads its shader cache while the game loads, not in play.** In the first
  3.4 log one draw in the first cutscene stood 24.8 s: the driver read its whole 16 GB shader
  cache file at the first shader it didn't know, and the PC's free RAM went from 16.6 GB to 1 GB
  meanwhile. The second 3.2 log has the same read, then 0.9 s (the file was in Windows' memory
  already). With Spare RAM on, Shiraz's own startup read of it never ran. Now, once the startup
  shaders are made, a background thread has the driver read it with one shader it can't know,
  and takes what has been read out of the game's working set every half second as it goes, so
  the PC's memory doesn't run out. It never holds the game. The idea is VIcious Cycle 2.0's
  (BvtterFvcker, GPL-3.0, `drivercache.cpp`), written again for Shiraz. `SHIRAZ_DRIVER_CACHE_WARM=0`
  leaves it as before. Not run on a GTX 1650 yet; its log line gives how long the read took.
- **The ambient light's log says what depth it reads:** once, the texture's format and flags, and
  on each bounce light line the share of pixels whose depth reads exactly 0 and the largest value
  read (`raw_depth_zero_pct`, `raw_depth_most`). In the first 3.4 log the bounce light found every
  pixel 200 m away or more.
- **A streaming budget line every 30 s:** the game's streaming pool, its use against its 3,977 MB
  budget and its peak, the category budgets Shiraz set (1,672 MB in all on a 4 GB card), and since
  the last line how often the game was refused for the budget or for room. Diagnostics builds also
  give how often one of its categories went over its budget, by how much, and what lowering texture
  detail saved. The game keeps each category's own use where Shiraz can't read it, so only their
  budgets are given. Log only.
- **What may make up the untracked card memory, every 30 s, beside the card memory line:**
  Windows' own count of what Shiraz was given on the card and what lies there, against what
  Shiraz names; and the command allocators alive, the pipelines and the objects waiting for the
  card to finish before they are dropped. In every long log from 3.2 to 3.4 the card memory no
  pool accounts for grew from about 30 MB to 400 to 525 MB, fastest in the first half hour.
- **The rain draws line counts direct draws too, and describes each program new in rain once.**
  The card's counts (pixels shaded) were taken for indirect executions only, so the one program
  that appeared only in rain in the long 3.4 log (vertex ea1100d0f8564245, pixel fef8be53b868d7db,
  3,000 to 9,900 instances a frame) was never counted. Now direct draws are, at most one a second,
  and each program new in rain says once its depth, stencil, cull and blend state, its targets and
  its depth target. The two programs that drew triangles but shaded no pixels in that log
  (db875f50a166bd91, 3ce73e45a9c34935) have no pixel stage: they draw depth only, most likely the
  depth map the game draws above the camera for where rain lands, so they aren't the drops.
- **Upstream list:** VIcious Cycle added.

## 3.4 — Shiraz 3.4: back to 3.2's video memory handling, the first load waits for the disk, and clearer logs

- **Back to 3.2's video memory handling.** In long sessions 3.3 could fall to about 3 fps and
  stay there for minutes, which no 3.2 log ever did (none went under 7). 3.4 puts back what 3.2
  did when the card runs out of memory: which memory Windows moves off it first, geometry that
  stays where it is, and the game's own queue wait. 3.3's versions of the three are still there
  to compare, off unless set by hand (`docs/SWITCHES.md`).
- **The first load after starting the game waits for the disk,** for up to 15 seconds, so you
  don't start on top of your own car (where the police arrest you). Later loads are untouched.
- **No testing settings.** The two "(testing)" rows are gone from the launcher. The new memory
  fixes in 3.4 stay off for now and wait for logs of their own.
- **Fewer stutters waiting for upload room** (from LarpRTX), and the list of the game's memory
  reservations no longer grows all session.
- **Benchmark mode follows the reviewers' v2 gates (G0 to G6),** locked to a Series S or Series X
  preset. Normal play is unchanged. See `docs/BENCHMARK.md`.
- **The log says more about slowdowns, rain and the bounce light:** what Windows moved off the
  card and of what priority (after Mandy), the PCIe link, throttle reasons and mains power, what
  the game makes of the rain asked for (Mandy's places), and why the bounce light adds nothing.
- **Upstream:** Mandy, Vertex, LarpRTX, VIvidia and OceanDrive added to the list; Darner,
  LarpCity and the rest checked.
- **Updates:** 3.4 is the last release tagged in three parts (v3.4.0). From 3.5 the tag is v3.5.
  Launchers on 3.1 and newer update to 3.5 as usual; if you're on Shiraz 3.0 or older, download
  3.5 by hand once.

Not run on a GTX 1650 yet, so whether the 3 fps drops are gone is for your next long session to
show. The bounce light still added nothing in the 3.3 logs; the cause isn't found yet, and the
new log line will say where it stops.

## 3.4 details

- **3.3's three video memory changes are off again** (both long 3.3 logs fell to 3 fps: 7 and 13
  fifteen-second lines in a row under 7 fps, at no more memory moved off the card than 3.2 logs
  that never went under 7; that these changes are the cause is inferred, not proven):
  Darner's residency ranks (5cc16033, 67f13888, f53993eb, f0a800f8) only with
  `SHIRAZ_DARNER_RANKS=1`, so committed targets, written textures and buffers, the depth twins
  and the title's graphics memory heaps get 3.2's priorities again and heaps no longer count their
  size; the geometry chunk move only with `SHIRAZ_GEOMETRY_COMPACT=1`; clancy's queue wait only
  with `SHIRAZ_QUEUE_PUT_YIELD=1`. Reverse ReBAR's written images stay on the card as in 3.3 (it
  only acts with Reverse ReBAR on). The launch line `memory fixes this run` says which are on.
- **The card memory line says what Windows moved off the card by priority** (from Mandy
  0c2705b37, OreoFR, GPL-3.0, `demoted.rs`: `D3DKMTQueryStatistics`): of render targets' and
  Shiraz's heaps' priority, of textures', and of what goes first (`windows_moved_by_priority`).
- **A rain line every 30 s while falling rain is driven:** the time cycle's rain, the two values
  that can stop it, whether it comes from the clouds, the amount at the camera and the camera's
  state, at the places Mandy's rain fix reads (19f972918, bcc524994). Log only.
- **The bounce light's log line says why it adds nothing:** the share of pixels it reached,
  the share of its samples kept and the mean depth looked at (`reached_pct`, `samples_kept_pct`,
  `mean_depth_m`). Both 3.3 logs: tally read, 32,640 pixels looked at, 0% added on every line.

- **No testing settings.** The launcher rows "Long session fixes (testing)" and "Wait for the
  world to load (testing)" are gone. The first world wait is on for everyone
  (`SHIRAZ_FIRST_WORLD_WAIT=0` turns it off). Far textures and depth twins at first use are off
  (`=1` on): they change how video memory is used, as 3.3's changes did. The small texture pages
  fix and buffer copies ahead stay off: the first hands the game a refusal it may not cope with,
  untried on a real PC, and the second isn't aimed at the slowdown. An unordered view of a depth texture now
  makes its twin itself, so a twin made at first use is never missed. None of them with
  Benchmark mode.
- **The heat line gives the PCIe link and mains power.** Both 3.3 logs end with fps halving at
  once and staying down at the same clock, while the card's power falls and its 3D engine stays
  busy. The line now has the link's generation and lanes against their most, what goes over it
  each way (MB/s), the raw throttle bits and whether the laptop is on mains power.
- **The card memory line says whether every-frame memory was moved off the card.** At the end of
  the 3.3 log fps fell from about 13 to 4.6 at the same total memory as earlier at 11 fps, with
  Windows keeping 400 MB less of it on the card. Render targets, depth buffers, written memory and
  Shiraz's own card heaps already have HIGH priority or more, so Windows moves streamed textures and
  the texture objects no shader writes first. The 30 s card memory line now gives how much of that
  there is (`normal_priority_mb`) and how much Windows moved off past it (`moved_past_normal_mb`):
  above 0, some of what is drawn with every frame is in the PC's memory.
- **The first entry into the world waits for the disk:** for starting on top of your own car on the
  first load after the game starts (the police then arrest you). In every log from 3.0 to 3.3 the
  first entry into the world came with 600 to 1,800 of the game's disk reads still waiting, where
  later ones often had none. The first two entries into the world in a run's first 20 minutes hold
  the game until at most 16 reads wait, up to 15 seconds, and the log says how long it waited and
  how many reads were left (`SHIRAZ_FIRST_WORLD_WAIT=0` turns it off). Not with Benchmark mode. Not
  tried on the GTX 1650 yet, and it helps only if the game places the car after that point.
- **Two-part tags from 3.5 on:** 3.4 is the last release tagged in three parts (`v3.4.0`); from 3.5
  the tag is the version as shown (`v3.5`, `v3.5.1`), and the release workflow refuses any other.
  Launchers from 3.1 on already take two-part tags for updates, the release page, the downloads,
  the small update zip, checksums, Previous versions and rolling back. Launchers on 3.0 or older
  don't see a two-part release, so they need 3.4 (or a manual install) first.
- **The phone's screen line says whether the phone was in view all along.** In the second 3.2 log
  some screens came 45 to 68 s after the phone came up, with nothing waiting to be read. The time
  runs from the phone's body first drawn after 3 s without it, so a phone held up with its screen
  off, or in a call, counts too; the line now also gives how often the body was drawn meanwhile
  and its longest gap (`body_sets`, `longest_body_gap_ms`).
- **`SHIRAZ_SHADER_SAVE_ONLY=<hash>,<hash>`** keeps `LARP_SHADER_SAVE` to the shaders named
  (prefixes of their hashes), so the few pipelines the rain draws line points at can be saved and
  read without saving every shader the game has.
- **Far textures leave the card first (`SHIRAZ_FAR_TEXTURES=1`, off by default).** With the card
  past its budget, Windows moves memory to the PC's, and every streamed texture sat in the same
  heaps at the same priority, near or far. With this on, a streamed texture that holds only the
  game's coarsest levels (its farthest band) is placed in heaps of its own at a priority under the
  default, so Windows moves those off first and keeps what is in front of the camera. No texture
  is made smaller or moved, so the picture is the same, and no heap is made that would not be made
  anyway (a far texture takes the other heaps' free space before a new heap). Textures the game
  loads whole, targets and buffers keep their place and priority. The 30 s card memory line by
  Windows' counters gives `far_textures` (MB below normal and at normal, in how many MB of heaps)
  beside `moved_off_the_card_by_windows_mb`. Shiraz's own; the idea of sorting cold textures to
  lower priority heaps is LarpCity's (#786, Logan1h and RussianSanta12), no code of it taken.
- **A streamed piece's copy that is given up wakes the threads waiting for upload room.** Before,
  they slept out a whole second (a stutter), and each submission set the count of upload bytes
  waiting to zero, losing those of copies still being read. From LarpRTX 14e2c6b (whysoparasocial,
  GPL-3.0-or-later, after LarpCity #6855), adapted to Shiraz. A wait that still gives up after 1 s
  is now said in the normal log (at the first and at each doubling).
- **The list of the game's memory reservations no longer only grows.** The game gives reservations
  back with Windows' own call, which Shiraz never sees, so the list kept every reservation of the
  session and each new one walked all of it. A reservation Windows hands out where an old one was
  now takes its place. The card memory summary gives `reservations` (told, held, given back).
- **`SHIRAZ_REFUSE_SMALL_TEXTURE_PAGES=1` (off by default):** the game's 2 MiB page commits for
  textures under 64 KiB, which OceanDrive (SpaYco, b2366c6, GPL-3.0-or-later) found it never gives
  back, are refused, so it takes those textures from its own graphics heap. Counted in
  `reservations` whether on or off, so a log shows whether they come on your PC.
- **`SHIRAZ_BUFFER_AHEAD=1` (off by default): buffers' copies made ahead of the draw.** The idea
  is Vertex's (proneon, `bufahead.rs`, GPL-3.0-or-later), written smaller for Shiraz: when the game
  writes a buffer view, a worker thread makes that buffer's copy then, so the draw that reads it
  later doesn't wait for it, at most 32 copies and 32 MB a frame, and only inside buffers the game
  registered. The card memory summary gives `buffer_copies`: how many constant views' copies took
  1 ms or more at the draw, on or off, and with it on how many of those had been handed ahead.
- **Depth textures' spare colour copies are made only when the game uses them
  (`SHIRAZ_LAZY_TWINS=1`, off by default).** The game marks most depth textures as writable by shaders, and Shiraz
  gave each one a colour twin at once; now a twin is made at the first view or barrier that needs
  it. From SHADDER v12.0 (shadder6, GPL-3.0-or-later), after AMER v6.0.1 (MorizBrasco) and RYUKI
  v2.0.0, whose notes put the saving at 150 to 200 MiB; not measured on a GTX 1650. The card memory
  summary gives `depth_twins`.
- **Which of the four above are on:** none by default (see the entry on testing settings above). The
  log says at launch which are on. None of the four works with Benchmark mode on.
- **Benchmark mode follows the reviewers' v2 gates (G0 to G6).** Off, nothing changes. On, the run
  is locked to a declared Series S or Series X preset: no launcher option, variable, `settings.ini`
  row, F10 row, memory budget or mod can loosen a gate. `SHIRAZ_BENCH_SETTLE_MS` is gone. The phone
  is drawn as the game draws it, no shader is left out on AMD cards, textures are not made coarser
  when the card is full, and indirect dispatches have no budget. Refused ray tracing structures,
  draws made with another pipeline and cut dispatches are counted now. The receipt has a line for
  each gate, says N/A-CARD below DXR 1.1 and never claims a full pass. Prepare Shaders prepares for
  it while it is on. Shiraz's own; not run on a DXR 1.1 card yet. See `docs/BENCHMARK.md`.
- **Upstream list:** Vertex, LarpRTX, VIvidia, OceanDrive and Mandy added; Darner, LarpCity and
  Tequila checked again, nothing taken (`UPSTREAMS.md`).

## 3.3 — Shiraz 3.3: geometry memory the card gets back, Darner's memory priorities and script crash guard, clancy's queue wait fix, and VODKA no longer followed

- **Which memory Windows moves off a full card first, as Darner has it now** (TrustNo1/Darner,
  GPL-3.0, by trustno1-coder: 5cc16033, 67f13888, f53993eb, f0a800f8). Windows by itself gives
  anything made as a render target, a depth buffer or for shaders to write its highest rank plus
  its size; Shiraz's priorities (from vodka-rdna and jaxe) set those lower, so on the 1650's
  overfull card the frame's own targets and written images could be moved to the PC's memory
  before colder textures. Those are now left at Windows' own rank; heaps count their size as
  Windows does (Shiraz's alias pool heap of the title's targets too); the heap of the title's
  graphics memory ranks with the targets, and the small copies of memory the card owns go last of
  all. `LARP_RESIDENCY_PRIORITY=0` still turns all of it off.
- **Reverse ReBAR keeps images that shaders write on the card** (Darner b2d84489). Only targets and
  depth stayed there, so after a graphics option was changed in play the title's written images
  could end up in the PC's memory for the rest of the run (a Darner player: 30 to 1.6 fps).
- **A script crash guard** (Darner `script_null.rs`, 1ea24725 and e9f9f360): a mission script's
  call on an object that is gone, or an entry read from a list that is not there, is answered 0
  instead of ending the game, at the two places in the game's script interpreter where Darner's
  players saw it. `SHIRAZ_SCRIPT_NULL=0` leaves the crash.

- **The bounce light's log line says what it looked at.** The first long 3.2 log showed 0% added
  and 0% brighter on every line, even on High, which is also what the line says when no tally
  came back; it now gives the pixels looked at (`looked`) and `tally_read`, so the next log tells a
  light that adds nothing from a count that is not read.

- **The rain draws line waits for rain heavy enough to see** (falling rain driven at 0.3 or more).
  In the first long 3.2 log its six windows were all spent as a shower began (driven at 0.0004),
  and none came when it rained at 0.8 six minutes later.
- **VODKA is no longer followed as an upstream** (it is discontinued). Gone: the launcher's
  unused VODKA release mirror and its network test (git.gtahub.st is no longer an allowed update
  host), the script that published to VODKA's mirror, the issue form's VODKA Fluxer and Linux
  links (the Linux one now opens Shiraz's own guide), and VODKA's rows and git remote in
  UPSTREAMS.md. Kept: VODKA's GPL-3.0 licence, copyright notices and the credit that Shiraz is
  built on VODKA, and the credits in the code for what came from it.

- **Geometry memory the card can give back.** In the first long 3.2 log the heaps of streamed
  geometry held 24 MB free at 02:32 and 327 MB in 251 heaps by 03:23, on a card over its budget:
  the geometry held had gone from 937 to about 650 MB, but each 4 MB heap kept a chunk or two still
  in use, so none could go. Now, while those heaps have 64 MB or more free, up to four live chunks a
  quarter second are moved out of heaps at least half empty into fuller ones (a copy on the card,
  then the chunk's tiles mapped to its new place; its addresses stay the same), so the emptied heaps
  go. The copy waits for the geometry copies already sent and for the compute work in flight, and
  the old memory goes back only after the frame that moved it has finished. No new heap is made for
  it. A log line every 30 s gives the chunks and MB moved and the heaps released.
  `SHIRAZ_GEOMETRY_COMPACT=0` turns it off.
- **A thread waiting for its turn in one of the game's queues gives up its core and is woken by the
  one ahead** (clancy-larp, ka1qux, GPL-3.0-or-later: its `queue_put` module, clancy 2.0 and 2.1
  032c9cd, ported whole). The game's own wait spins with no pause, so when the thread ahead loses
  its core the ones behind it spin on the cores it needs; clancy's players saw up to eight of the
  game's workers stuck there in frames of over 100 ms. `SHIRAZ_QUEUE_PUT_YIELD=0` leaves the game's
  own wait.
- **A test runs the bounce light's shader on Windows' software card** over a made-up corner of a
  room: it adds light where the floor meets the wall (0.50 to 0.82 at the corner, a quarter of the
  picture 5% brighter) and its tally counts it (16 pixels looked at, 4 added to). So the shader
  works; why the 3.2 log said 0% in play is still open, and the new `looked` and `tally_read`
  figures in the next log will say whether the count came back or the light found nothing to add.
- Not yet run on a GTX 1650: the geometry chunk move, clancy's queue wait and Darner's priorities.

## 3.2 — Shiraz 3.2: a bounce light you can see, the galaxy eyes and focus fixes always on, a card hang guard from Suspect, and heat and clocks in the log

- **The bounce light now shows** (F10 Picture, Bounce light; still off unless you pick it). In
  3.1 it reached only about 30 cm at 3 m, dropped most of a corner's other wall by depth, and the
  game's own light usually won over it, so High looked the same as off. It now reaches the full
  1.5 m at most distances, counts every surface within that reach that faces the point, is twice as
  strong, and can raise a corner by up to its own strength times the room's light (High: up to 2.5
  times). In a test model of a room corner beside a sunlit wall, High lifts the floor within half a
  metre of the wall by about 85% to 140% where the game's own light is near Shiraz's estimate (3.1:
  12% to 31%), and by about 20% where the game's own light is twice the estimate (3.1: 1%). With it
  off the picture is exactly 3.1's. It still raises the light toward its own figure and never adds
  on top of the game's light, so the game's result being used again next frame cannot make it build
  up.
- **The galaxy eyes fix and the focus slow-motion fix are always on**, and their two launcher
  toggles are gone from Advanced. A setting saved as off before 3.2 is no longer read. For anyone
  who had the galaxy eyes fix on (the default since 1.6) the shaders stay as they are; anyone who
  had turned it off gets one shader rebuild on the first start. The focus fix changes no shaders.
- **The game's window says Shiraz:** its title is the game's own name followed by "| Shiraz" and
  the fps figures (it said "| larp"), and the program carries "Shiraz" as its description and
  product name, which Task Manager shows. The file is still vodka.exe.
- **Fixed: a possible card hang from the particle emitters' counts** (from Suspect by DKSuspect,
  DKSus17/Suspect 2.1.0, GPL-3.0; its five patches of CS_Visibility, 369cbe906ea72764, taken
  unchanged). The program's two loops over emitters and views now end at 64 groups and 32 views,
  as the console's counts never exceed, so counts read from other data can no longer hold the card
  until Windows resets it; and an emitter's alive count below 0 (an emitter whose update did not
  run) is read as 0 rather than asking for millions of groups the next frame. No count the game
  makes changes. Only this program is translated again on the first start.
- **Heat and clocks in the log:** every 30 s a line gives the card's temperature, core and memory
  clocks, power, power state and what holds its clock down (heat, power limit and so on), from
  NVIDIA's own management library where the driver installed it, and the CPU's speed against its
  base speed (Task Manager's "Speed"). In the 3.1 logs fps fell from about 14 to 7.5 over two hours
  at like draws, and nothing in the log could say whether the laptop was slowing down from heat.
  `SHIRAZ_HEAT=0` turns the line off.
- **What grows over a session, in the card memory summary:** how many of the pipelines made have
  been used so far, and the free room in each kind of Shiraz's own card heaps. In the 3.1 logs the
  card memory no pool accounts for grew from about 20 to 460 MB and the free room in Shiraz's heaps
  from about 150 to 600 MB over two hours, with no figure saying where.
- **The card's engines in the log:** the "card memory by Windows' counters" line now also says
  how busy the card's 3D and copy engines were for Shiraz over the last 10 s (Task Manager's GPU
  graphs). In the first 3.1 log fps fell by about a third after 45 minutes with the same card
  memory overflow and like draws while the frame waited longer on the card; these figures tell
  whether the card then works longer per frame or stands waiting while Windows moves memory.
- **The ambient light's time in the log covers the whole pass** (3.1 timed one of its three
  programs), and with the bounce light on the log line also gives its own copy of the screen's
  light, the share of the picture it added light to, and the share it made more than 5% brighter.
- **Reverse ReBAR's "at its floor" warning gives the size asked for and the PC's free memory and
  commit room** at that moment. In the 3.1 run it refused texture objects in a cutscene at 7:03 PM
  while the memory summaries a minute either side showed about 9 GB free and 32 GB of commit room;
  the check reads the same two Windows figures as the summary, so this tells a short dip from
  something else.
- **The focus fix's memory, in the log:** the line on the alias pool's members that get tiles of
  their own now gives how much they take and at most how much of it could be shared again, as the
  ground for a smaller focus fix later. The focus fix itself is as it was.

Not measured on a GTX 1650 yet: the stronger bounce light's look and cost, the heat and clocks
line, the window title and Task Manager name, and the new log figures. The fps fall over a long
session is not fixed in 3.2; these figures are there to find its cause.

## 3.1 — Shiraz 3.1: bounce light, a tidier Advanced tab, the game's own trigger rumble on Xbox pads, and fixes from VODKA 0.9.2, Tequila and Mothercore

- **Version numbers in two parts from 3.1 on:** the launcher, its updater, the game's log and the
  release title say "3.1", not "3.1.0" (a patch is still shown when it is not 0, as in 3.1.2). The
  crate and launcher files keep three parts inside. The updater takes a two-part tag (`v3.1`) as the
  same release as `v3.1.0`. Launchers up to 3.0.0 take only three-part tags and read only the
  latest release, so every 3.x release stays tagged in three parts (`v3.1.0`), and the release
  workflow refuses a two-part tag before 4.0.
- **Fixed: Shiraz 3.0.0 stopped at launch once in a while** with the game's own breakpoint at
  +0x31f50. A render thread asked one of the game's frame memory pools for room before the game's
  set-up on another thread had made the pool, a race in the game's own start that VODKA has too.
  Shiraz now waits for the set-up and lets the game go on, as Darner does (TrustNo1/Darner,
  GPL-3.0). A pool that is set up and full still stops the game as before.
  `SHIRAZ_POOL_RACE_FIX=0` turns it off.
- **A log line for the card memory no pool names** (Tequila, GPL-3.0-or-later: recompdev's no-pool
  attribution aa28067ea, 8dc460009 and e62f0c219). Beside each card memory summary, "card memory: in
  no pool" splits what the card holds outside Shiraz's pools: the XeSS and XeSS frame generation
  runtimes (Shiraz: measured as the card's use before and after each one's start, an estimate),
  descriptor and query heaps, the pipelines made, and what is left unnamed. In the 2.9 log that part
  grew from 356 MB at the menu to 1.0 to 1.6 GB in play. `SHIRAZ_NOPOOL_LINE=0` turns it off.
- **Xbox pads: the game's own trigger rumble as the console sends it.** With Accurate Xbox
  Vibration on, the trigger motors got the game's own trigger levels bent by the soft curve and
  the ramps made in 1.7.1 for the car feedback, so a light trigger rumble the game asked for came
  out weaker and later than on an Xbox. Now the game's levels reach the motors as it sets them
  (GameInput's `GameInputRumbleParams` and Windows.Gaming.Input's `GamepadVibration` both take a
  plain 0 to 1 motor level), and the curve and ramps stay on the car feedback (Darner's, not a
  console effect) alone. The trigger strength setting still scales both. Checked against the
  rest of the pad path, which already matched GameInput: sticks and triggers are passed raw with
  no dead zone of Shiraz's own (the game applies its own, as on the console), in GameInput's
  ranges (sticks -1 to 1, triggers 0 to 1), the grip motors take the game's levels unchanged, and
  the buttons map one to one. PowerA's Advantage wired pad (XBGP0180-02) has impulse triggers by
  PowerA's own page, so on USB its trigger motors are driven when the setting is on.
  Accurate Xbox Vibration stays off by default, as since 1.7.2.
- **Launcher: a tidier Advanced tab.** Its rows are now grouped by what they are for: Speed &
  picture (Max FPS, Reverse ReBAR, the focus fix, the galaxy eyes fix, async compute, mip bias,
  TAA, scaling, sync interval and motion blur limits), Startup & shaders (Quick Start, shader
  preparation, lazy pipelines, waiting for world shaders, compiles at once, on-screen shaders
  first, spare CPU for shaders, the "Not responding" fix) and Memory & streaming (spare RAM,
  stream budget, video memory limit, texture cache, DirectStorage cache). The rows for testers
  and for finding faults (benchmark mode, GPU crash details, clearing discarded textures, submit
  ahead, the fine timer, the Intel wait fix, translation and rendering threads, hardware ray
  tracing, the two edition switches and the shader replacements folder) are folded under
  Testing & troubleshooting, with Experimental graphics below as before. No row was removed:
  every one still reads and writes the same saved value with the same default, and the filter
  box still finds all of them.
- **Rain: the card's own counts for the drops' programs.** The 3.0 log's "rain draws" lines name
  the pipelines that run only in rain (mesh programs drawn through indirect executions), but not
  what the card does with them, so they cannot tell drops that are never made from drops that
  are drawn and hidden. From the second rain window on, one indirect execution of one of those
  pipelines at a time (at most one a second) is wrapped in the card's pipeline statistics, and
  the next rain window's line says, for each, the mesh program's threads and triangles (where
  the card counts them), the triangles that reached the rasterizer, those left after clipping and
  the pixels shaded. Nothing is drawn differently. `SHIRAZ_RAIN_DRAWS=0` turns it off with the
  rest of the rain draws lines.
- **Less card memory held by streamed geometry on 4 GB cards.** In the 3.0 log of Dec 24 fps fell
  from about 12 to 7 over 45 minutes at like draws while the card's memory over its budget grew,
  and Windows moved 0.4 to 1.9 GB of it to the PC's memory. The streamed geometry's 1 MB chunks
  were the biggest part of that growth (450 to 965 MB), holding up to 470 MB more than the pieces
  in them use: each chunk stays as long as one piece in it lives, and the pieces average about
  9 KB. On a card with little memory the chunks are now 256 KB, from the same 4 MB heaps, so a
  long-lived small piece holds a quarter as much around it. How much this gives back on the GTX
  1650 is not measured yet: each card memory summary now says what chunks of 512 KB and of 1 MB
  (3.0's) would hold beside what is held. `LARP_GEOMETRY_CHUNK_MB=1` is 3.0; `0.5`, `2` and `4` also work.
- **Bounce light (F10 Picture, off by default):** with ray tracing off, nearby walls, floors and
  objects now can light each other in their own colour, up to 1.5 m apart, from the light seen on
  screen: off, low, medium or high, live in F10 (`SHIRAZ_BOUNCE_LIGHT` sets it at start). Written
  for Shiraz on top of its ray tracing off ambient light (AURA, Larp-Fall and Victory's lineage); no
  other fork has it. Off, the lighting is exactly as in 3.0. The ambient light's last pass is timed
  on the card every 16th frame: F10 shows it and the log says it every 30 s, so turning the bounce
  light on and off shows what it costs.
- **Constant view reads past their size, logged** (Tequila 24d0938 by recompdev,
  GPL-3.0-or-later): the log names, for the first 24, the programs that read a constant view at a
  fixed offset past its size. Tequila's fix, which gives such reads zeros as on the console, is in
  but off for 3.1 (`SHIRAZ_CBV_READ_BOUND=1` turns it on), so the lighting stays as it is.
- **From Mothercore** (motherforge/mothercore by ERROR890, GPL-3.0-only):
  - A command list given back now lets go of the host copies its last submission named (9b385c7).
    An idle list could hold one for minutes, and one copy in the alias pool holds the pool's whole
    heap, so old render targets could stay on the card after an upscaler change.
  - Fixed a possible GPU hang (DEVICE_HUNG): in pixel shaders, helper lanes now take their own value
    from a wave minimum or maximum, so a loop over the next lowest value always ends (4b6d143).
  - On NVIDIA, a short last wave in a group whose size is no multiple of 32 now gets the threads the
    console gives it (20b9ee3).
  - The translator changed, so the shader cache is translated again on the first start of 3.1.
- **From VODKA 0.9.2** (skuza/vodka, GPL-3.0):
  - The game's 185 MB graphics heap below 4 GB is reserved first of all, before the log thread, mods
    and drivers can take its addresses (VODKA 090fd416, from VODKA PR #19 by @twinsticks). The old
    reservation before the card is made stays as the second try. When something holds the
    addresses anyway, the log names what does (sizes, kinds and file names only). VODKA's launcher
    crash text for it is not taken.
  - Read-back copies wait for the shader writes they follow (VODKA c73e2333, VODKA PR #9 by
    @lighterme): the old barrier did not order a copy behind a shader's write, so a copy could read
    the buffer's old contents.
  - Changing an SDK folder or the pad mode no longer throws away the warm pipeline list (VODKA
    d00d4e7b, VODKA #136 by @hombagay).

Not measured on a GTX 1650 yet: how much card memory the 256 KB geometry chunks give back and
what that does for fps over a session, the bounce light's look and cost, and how the game's own
trigger rumble feels. There is no fix for falling rain in 3.1; its new log line is for the next
attempt.

## 3.0.0 — Shiraz 3.0: Max FPS, cutscenes that keep their detail, VODKA 0.9.1 streaming work, the Reverse ReBAR start fix and a rain fix

Builds on 2.9. The 2.4 lighting and shadows, the phone curve and the 1.9.7 phone look, the TV
screens, the focus fix and the High Contrast Shaders colours are as they were. The shader cache
does not rebuild. No DLSS, nothing RTX-only.

- **Streaming reads in order** (VODKA 0.9.0/0.9.1, GPL-3.0: 8c9925930 by skuzadev after nvdw1's
  #3791, and e06be485). The game streams textures through a ring of 16 realtime queues that it
  empties strictly oldest first; Shiraz served them in turns, so a newer slot could hold up the
  oldest one the game was waiting on. They now drain in the order they were sent, and a
  synchronous archive read the game is polling goes first, up to three times in a row. VODKA
  measured less late texture detail and fewer load stalls with it. On by default as in VODKA;
  `LARP_DSTORAGE_BARRIER_PRIO=0` restores the old order. The "streaming reads" line counts
  `sync_first`. VODKA's land protection from the same commit is left out (it builds on a read
  boost Shiraz does not have).
- **Texture reads no longer wait behind one blocked texture** (VODKA 949b7592 by skuzadev,
  adapting #2796 by lixonik and the wake gate by andrewpozdnakov7-jpg; on by default as in VODKA
  0.9.0). A texture whose data was not in place yet held every texture behind it on the same
  reader; now only the reads of that same address wait. `LARP_TEXEVENTS_DEFER_BLOCKED=0` keeps the
  old reader.
- **The texture shape cache is bounded** (Tequila 0.5.2, 0f20cf2 by recompdev, GPL-3.0-or-later):
  at most 4096 entries, so a long session no longer keeps every texture layout it ever saw.

- **Max FPS** (launcher, Advanced; off by default) takes the place of Keep 10 fps. It uses the
  game's own lower settings for draw distance, people and cars, render size, shadows, fog and
  particles, so things look plainer and softer while it is on. Lighting, the focus fix and the
  phone are not touched. A saved Keep 10 fps setting does not turn it on.
- **Cutscenes keep the game's own detail.** At a low draw distance people and props a few metres
  from the camera took their far, low-detail models in cutscenes. Now a cutscene gets the game's
  own draw distance and vehicle detail, whatever the draw distance or Max FPS asks, and the chosen
  ones come back once the gameplay camera has held for 3 seconds. `SHIRAZ_CUTSCENE_DETAIL=0` keeps
  the chosen ones in cutscenes too. The car's cinematic camera counts as a cutscene here.
- **New log lines** to compare against 2.9: one at each cutscene's end (its length, the game's own
  clock over it, frames, the longest frame, and how long its streaming reads waited, with the
  stretches over a second), what Windows moved from the card to the PC's memory, and what kind of
  data goes up in the submissions' own calls.

- **Fixed: Shiraz 2.9.0 stopped at launch with Reverse ReBAR on.** The game sat at 0% CPU after
  "host device: wave lanes" and never opened. Reverse ReBAR's start line read the card's memory
  figures while the card was still being set up, and that waited on itself. The line with the
  figures now comes once the card is ready, the log says early whether Reverse ReBAR is on, and
  anything that asks for the card from inside its own setup gets an error line instead of a hang.

- **Falling rain: the game's rain value is a pair, and the rain fix now sets both halves.** The
  game reads its falling rain override as one 16-byte load and rains the mean of the pair's two
  halves; the rain fix (since 2.0) set only the first, so a full rain came to half at most. This
  was found by davetheshrew for Darner's trainer (TrustNo1/Darner c4a14761, GPL-3.0-or-later);
  only the finding is used, no trainer code. The second half is taken over only from the game's
  own inactive value and given back when the rain stops. In the 2.8 rain log the fix drove the
  rain at 0.8, so the game rained about 0.4. Not certain this alone brings rain like the console:
  only a log in rain on this build shows it. `SHIRAZ_RAIN_PAIR=0` leaves the second half to the
  game.
- **A log line for what is drawn only in rain.** Which of the game's programs draw the falling
  drops is not known, and a cheap draw does not show among the card's heaviest work. Every 30 s
  Shiraz now counts what each pipeline is set, drawn and run indirectly; while the rain fix drives
  rain, a line names the pipelines that ran in that window and in neither of the last two dry
  windows, the most drawn first, at most six lines a rain. A new place brings pipelines of its
  own, so the ones that show in every rain line are the ones to look at. `SHIRAZ_RAIN_DRAWS=0`
  turns it off.

- **Draw distance stays where you set it after a load** (VODKA 0.9.1 95f17e2f, GPL-3.0; gtahub
  issue #26 by Lucaslenny22, the world scale found by ToLIManl/VIctory-Hydra). The game's own
  world start puts the object draw distance back to full after a load, so a lower draw distance
  only held until the first load. Shiraz now puts your draw distance back right after it. The log says what it found: "settings: LOD init world_lod=".

- **From VODKA 0.9.1** (now at git.gtahub.st/skuza/vodka, GPL-3.0): when TAA or another change lays
  the focus-fix memory pool out again, the old pool's heaps go back to normal priority with
  Windows (7ace602e, by hand): in a 2.8 log the old pool was still held beside the new one for up
  to two minutes, at high priority. Also taken whole: a texture no longer dropped when its upload
  memory ran out once (f68af5a0), storage wait samples no longer pile up when their log lines are
  off (3336f7ce), the pad library polled every 16 ms only while no pad is connected (6c92d6c0),
  and idle mip read buffers given back when RAM runs low (2dbcfc52). The rest of 0.9.1's memory
  work builds on 0.9.0 parts Shiraz does not have; its shadow and road shader changes are left out
  so the lighting stays as it is.

Not measured yet on a GTX 1650: the fps gain of this version, the rain pair fix in real rain, and
Reverse ReBAR on a 4 GB card (still off by default).

## 2.9.0 — Shiraz 2.9: less sent to the card each frame, XeSS frame generation live in F10, a brighter phone in dim rooms, and two new launcher options

Builds on 2.8. The 2.4 lighting and shadows, the phone curve and the 1.9.7 phone look in sunlight,
the TV screens, the focus fix and the High Contrast Shaders colours are as they were. The shader
cache does not rebuild. No DLSS, nothing RTX-only. Falling rain is not fixed in this version.

- **Buffers now send only what changed.** In 2.8 every write to a game buffer sent the whole buffer
  to the card again: about 25 MB a frame even in menus, and about 50 MB a frame in the city. Buffers
  of 256 KB or more now keep what they last sent and send only the 4 KB pages that changed. A
  buffer that changes most of itself four times in a row goes back to whole sends, and at most
  512 MB of the PC's memory is kept for this. A log line says how many MB went up of how many.
  `SHIRAZ_UPLOAD_CHANGED=0` sends them whole as before.
- **Bigger uploads go with the frame's own work on NVIDIA.** On NVIDIA the copy queue shares the
  graphics queue's hardware, so uploads under 32 MiB now go in the frame's own call instead of
  making the frame wait for the copy queue (after VODKA 0.9's bulk rule, 6b7af0d6b). Only big
  loads, like teleports, still use the copy queue. `SHIRAZ_PRELUDE_BULK=0` keeps 2.8's 2 MiB limit.
- **XeSS frame generation turns on and off in F10 during play.** When XeSS is the frame generator at
  the start, F10 now turns generation on and off with Intel's own switch, with no restart. In 2.8,
  turning it on during play did nothing. Changing the generator itself (to or from XeSS) still
  needs a restart. On the GTX 1650 XeSS makes 2x at most. `SHIRAZ_XEFG_LIVE=0` is 2.8's way.
- **The phone in dim rooms.** In a long 2.8 session the phone's screen was not drawn right after
  the phone itself, so it got the brightness cap meant for TVs and looked too dark. A screen drawn
  within 3 steps of the phone now gets the phone's own brightness. `SHIRAZ_PHONE_SCREEN_REACH=1`
  is the old rule. The log also names what is drawn in between, in case some phones still miss it.
- **"Keep 10 fps" in the launcher (Advanced > Shiraz), off by default.** When the game stays under
  10 fps for 3 seconds, the draw distance scale drops to 20% until it holds 15 fps for 30 seconds,
  then your own setting comes back. It changes the picture (distant objects and grass), so it is
  your choice. `SHIRAZ_FPS_FLOOR=10` is the same switch.
- **Reverse ReBAR in the launcher (Advanced > Shiraz), off by default**, ported from Darner
  (TrustNo1/Darner c517a0ae9, f34ae33ed, d27106884, 4c824de5b, 1e2244339, GPL-3.0-or-later). When
  the card nears its budget, streamed textures, other non-target textures, copies of game memory
  and then geometry go in the PC's memory instead of the card's, while the PC keeps 2 GB free.
  Render targets, depth and the focus pool stay on the card. Shiraz runs well over Windows' card
  budget on a 4 GB card, so this may keep the card under its limit, or cost fps where textures are
  read over the bus. `SHIRAZ_RRB=1` is the same switch.
- **The game's job threads at normal priority**, after Darner 0feb1b3e5 (davetheshrew, PR #1177).
  Ten of them ask for the highest priority and spin while they wait; on a 12-thread CPU 2.8 held
  them at above normal, and now they run at normal so Shiraz's own threads get more room. The
  audio thread keeps its priority. `LARP_TITLE_PRIORITY_MAX=1` is 2.8's.
- **Benchmark mode waits for every shader in full.** A tester's review found that in Benchmark
  mode a wait for a shader still stopped after 4 seconds (10 for lasting work), and later draws
  with it then waited only half a second and could be skipped. Neither happens in Benchmark mode
  now, and the "still waiting" lines go on saying a long wait. Normal play is unchanged. A card
  without DXR 1.1, like the GTX 1650, still cannot pass the ray tracing gate.
- **New log lines:** the card's memory as Windows' own counters see it (all apps, Shiraz, other
  apps, and Shiraz's memory spilled into the PC's), every 30 s and at once when other apps take
  300 MB or more (`SHIRAZ_GPU_COUNTERS=0` turns it off); what still holds an old focus-fix memory
  pool after a TAA change; and what the copy queue carries and why.

When Discord's new client was opened during a 2.8 session, frames fell from 16 to 3 fps and came
back when it closed. Windows never lowered Shiraz's card budget, and Shiraz was already at its
strongest memory saving, so nothing changes on its own there; Reverse ReBAR is the option aimed at
it, and the new memory line shows other apps' use next time.

Not measured on the GTX 1650 yet: the frame rate gain from sending only changed pages and from the
bigger uploads in the frame's own call, the thread priority change, and how Reverse ReBAR and Keep
10 fps feel in play.

## 2.8.0 — Shiraz 2.8: the card waits less for uploads, a smaller focus-fix memory pool, no more re-reading the hard disk, and a 9000-line console

Builds on 2.7. The 2.4 lighting and shadows, the phone and TV screens, the focus fix and the High
Contrast Shaders colours are as they were. The shader cache does not rebuild. No DLSS, nothing
RTX-only.

- **The card no longer stands idle waiting for the copy queue after each picture.** A 2.7 session
  with `LARP_CARD_TIMES` on the GTX 1650 had the graphics queue idle 7.5 to 10.9 ms a frame
  "behind a wait for the copy queue", nearly all of it right after the present's copy. VODKA 0.9
  measured that on NVIDIA the copy queue runs on the same hardware queue as the graphics work, so a
  submission that waits for its uploads waits for everything queued ahead of them. Small uploads
  (the fed heap's, buffer objects' and taken buffers', under 2 MB a drain) now go in a list at the
  front of the submission's own call on the graphics queue, as the readback objects' already did,
  reworked from VODKA 0.9's upload prelude (8dfa9ed24). Geometry pieces, big transfers and anything
  not in a plain buffer stay on the copy queue, which waits for the graphics queue before it writes
  a buffer the prelude wrote. `SHIRAZ_PRELUDE_COPIES=0` sends everything to the copy queue as
  before. Every 30 s the log says how many MB went each way.
  Expected, not measured yet: most of that 7.5 to 10.9 ms back, so frames of about 82 ms in that
  session would come to about 73 ms (about 12 fps to 13 or 14).
- **The focus fix holds less graphics memory where it can.** The focus fix's placed render-memory
  pool held 1109 MB in a 2.7 session where VODKA 0.9's tiled one held 555 MB. Shiraz now also works
  out a strict tiled layout, which lets two textures share memory only where they cover the same
  bytes of every console page they share (the focus blocks came from textures that shared a page
  but not all of it), and makes whichever of the two holds less. The log's "alias pool: strict
  tiles against placed heaps" line shows both sizes. `SHIRAZ_ALIAS_STRICT_TILES=0` keeps the 2.7
  layout. Expected, not measured yet: 0 to about 550 MB less graphics memory; the focus fix
  works by the same rule. Also ported: VODKA's fix that stops one bad pair of tiled HDR textures from pushing other
  textures out of shared memory (16437d323, skuza-oss/vodka#4803).
- **Merged hard disk reads no longer read the same bytes again and again.** In the first 2.7
  session the merged runs read 18,722 MB in the 12 minutes at the menu for 608 MB the game asked
  for, and 3 to 4 GB in single half minutes in the world: each read that lay inside a run just
  read started a run of its own over nearly the same bytes, copying up to 4 MB again and holding
  the rest of the run back once more (622,465 holds for 9,768 reads). 2.6 did the same at 1 MB.
  Now a read that starts inside one of the last 64 runs read only reads its own bytes, which are
  already in Windows' file cache, and the first read past the run starts the next one. The
  streaming line counts those reads as `merged_cached`.
- **The driver's shader cache leaves the game's working set once every pipeline is made.** In the
  same session the game held about 19.6 GB of RAM at the menu, most of it the 16 GB NVIDIA shader
  cache file, with every pipeline made; two minutes into the world the PC's free RAM was down to
  1.5 GB before the low RAM guard let it go, and then 14.6 GB were free. No pipeline was made in
  the world after that. Now that happens as the world starts, on an idle thread, with "Use spare
  RAM" on too: the pages stay in Windows' file cache and come back if the driver reads them.
  `SHIRAZ_SETTLE_DRIVER_CACHE=0` keeps them in.
- **No warnings for the old rain rows.** The F10 rain rows 2.6 took out (`rain_fix`,
  `rain_strength`) are ignored quietly when an older settings file still has them.
- **The console keeps 9000 lines** (8000 before), and the log says the same with about half the
  lines. A 92 minute 2.7 session wrote 6,340 lines, so 8000 held under two hours; with the cuts
  below the same session comes to about 3,000, so 9000 lines should hold about four hours.
  - The fps line comes every 15 s (5 s) and now covers every second since the line before, with
    the slowest second's fps, so a drop between two lines still shows (it gave only the last
    second before). The times between presents (shortest, median, 95th and 99th percentile,
    longest) cover the same 15 s. `SHIRAZ_LOG_EVERY=5` puts back the 5 s lines.
  - XeSS frame generation's line comes every 30 s (5 s); its longest gap and counts over 50 and
    100 ms cover the 30 s. The "send as prepared" line comes every 60 s (5 s).
  - Game saves: successful reads and listings, which the game polls, are logged the first 40
    times; writes, deletes and every failure still get the first 300 as in 2.6.
  - Controller context switches and pad layouts are logged the first 20 times each.
  - Startup lines, warnings, errors, hitches, screen changes, card memory, disk reads and the
    busiest threads are as they were.
  - `launcher.log` on disk still has every line. It only ever grew; past 64 MB at a start it now
    becomes `launcher.old.log` and a new one starts.
- **The log now says what the frame waits on.** In the 2.7 session's small rooms and lifts (19:36
  to 19:45) frames took 71 to 82 ms with the card busy 6 to 14 ms, Shiraz's own preparing 4 ms and
  no thread more than 28% busy: the frame waits on something, and nothing in the log said what.
  Every 30 s the log now has how long the game's calls into Shiraz take (submitting, fence
  signals and waits, the present, the waits for a frame event), how long after the game's fence
  signal the fence has its value, and the game's own `Sleep` loops by the place in the game that
  calls them. Two lines, a few counters a call; `SHIRAZ_FRAME_WAITS=0` turns them off. Also, the
  first 16 places where the game waits with the console's `mwaitx` (which "Intel wait fix" turns
  into a spin) are logged once each with what the wait asked for, which says whether a real
  sleep there would be safe.

What the 2.7 session showed of 2.7's own changes: the 1 MB geometry pieces fill their chunks 93 to
98% (28 to 78% in a 2.6 session), and with Developer Mode on the driver's background threads were
gone from the busiest threads (6.6 of 12 threads busy in the world, against 8 to 9 in 2.6).

What the 2.7 session showed about driving stutter, not fixed in 2.8: of 102 hitch lines, most
while driving were either the present and the wait for the card taking 45 to 105 ms each (the
card held 5.1 to 5.5 GB all session against the 3.3 GB Windows gives it, so Windows moves memory
in and out), or the game's submission waiting 110 to 330 ms for Shiraz's list threads (seven
waits of 210 to 320 ms in the world, the slowest step a buffer copy each time). Streamed textures were already at the
lowest level Shiraz allows. The hand on the steering wheel (first-person view, phone up) is the
game's own one-handed driving pose seen through the first-person camera Shiraz switches on, which
the game uses for the phone; nothing in Shiraz's drawing or timing was found that moves it, so
nothing changed there.

The no-RT lighting stand-in was measured in the same session: none of its 13 ray-walking programs
was among the 40 heaviest kinds of card work (each under 0.42 ms a frame), against 72 to 108 ms of
card work a frame, so it was left as it is.

Off switches for what changed (set before starting the launcher): `SHIRAZ_PRELUDE_COPIES=0`,
`SHIRAZ_ALIAS_STRICT_TILES=0`, `SHIRAZ_SETTLE_DRIVER_CACHE=0`, `SHIRAZ_FRAME_WAITS=0`,
`SHIRAZ_LOG_EVERY=5`.

Not measured on the GTX 1650 yet: how much faster places load with the merge fix, whether freeing
the RAM at the start of the world changes the frame rate, how much the uploads change and the
strict tiles save, and the new log lines themselves.

## 2.7.0 — Shiraz 2.7: faster loading on a hard disk, VODKA 0.9.0 fixes, less driver work in the world

Builds on 2.6. The 2.4 lighting and shadows, the phone and TV screens, the focus fix and the High
Contrast Shaders colours are as they were. Two VODKA fixes change the shader translator, so **the
shader cache rebuilds once** after updating. No DLSS, nothing RTX-only.

- **Bigger reads on the hard disk when places load.** While Drequan's club loaded in a 2.6 session,
  3,600 of the game's reads waited at once, the longest 23 seconds, and the disk gave about 11 MB/s
  in reads of 49 KB on average: each one a separate trip of the disk's head, which on a laptop disk
  costs as much time as reading about 1 MB more. Shiraz 2.2 already read close neighbours in one go,
  but only up to 128 KB apart, 1 MB in all, among the first 64 waiting. Now a run may skip up to
  512 KB between reads, reach 4 MB and take its reads from the first 256 waiting, so more of them
  come in one trip. What each read returns is the same; the extra bytes only go into Windows' file
  cache, which 32 GB of RAM has room for. `SHIRAZ_READ_MERGE=2.6` keeps the 2.6 sizes.
- **The driver's background shader work off once the pipelines are made.** In a 2.6 session the
  D3D12 runtime's six background threads, where the driver compiles shaders again on its own, used
  70 to 85% of a processor core each for about seven minutes in the world, after every pipeline
  had been made: 8 to 9 of the laptop's 12 threads busy while the game ran at about 8 fps. Shiraz
  now asks D3D12 to stop that background work once the title's pipelines are made, as VODKA 0.9.0
  can (`LARP_D3D12_BG_MODE`, from skuza-oss/vodka, GPL-3.0; Bandaid, funk-larp and larp-more-better
  turn it off too). Windows only takes the request with **Developer Mode** on (search Windows
  Settings for "For developers"); with it the log says "D3D12 background processing mode applied",
  without it nothing changes and the log says "D3D12 background processing mode unchanged". `LARP_D3D12_BG_MODE=default` leaves the driver's own.
- **Fixes from VODKA 0.9.0 (skuza-oss/vodka 0.9.0-rc.4, GPL-3.0).** Picked for a GTX 1650 with
  RT off; no DLSS, nothing RTX-only. Two of them change the shader translator, so **the shader
  cache rebuilds once** after updating.
  - **Road headlight speckles** (#1566): the road material's normals get gradients from where
    their coordinates join, so asphalt stops flashing single dark pixels under headlights
    (643a8c3c9).
  - **Clothing flicker on NVIDIA** (#3894, #3920): constant buffer rows the translator promoted
    stay dynamic on NVIDIA, and DXIL derivatives and quad mask rows stay per lane (b66448fd9,
    1b022a53a). The road headlight test is adapted to Shiraz's program hash.
  - **Linear samplers beyond the game's heap** (#1272, by @hajrs after @ZerefDragnee1l): the
    linear samplers set up past the end of the game's own sampler heap were wiped by the empty
    fill that came after them; they now stay (b3f0dd079).
  - **Grey hair flashes** (#4932, PR #1881 by @sanleesam, @pedrovl97-netizen, @fromthemoonx and
    @1tsethan): the two hair colour tables are copied when the game records them, so the game
    reusing their rows before the frame is sent can no longer pair one frame's characters with
    the next frame's colours (31c12b6f7, 2d2073bad).
  - **Rainy sky with the rain fix** (#4407 by @CUWF): a wet weather type keeps a clear, sunny sky
    setting of its own; while the rain fix makes it rain, it now gets the rainy sky too, and
    showers rain as hard as their own rain tag says (3f8b7d785). The log's "rain fix" lines name
    the sky and rain tags used.

- **Smaller geometry chunks on 4 GB cards (Shiraz's own).** In the first 2.6 session the card's
  geometry memory was held in 2 MB chunks that ended up 19 to 86% full late on: 1.0 to 1.2 GB
  held for 200 to 990 MB of geometry, because each small piece the game keeps holds its whole
  chunk. On a card with a tight budget the chunks are now 1 MB, so each of those pieces keeps
  half as much around it. `LARP_GEOMETRY_CHUNK_MB=2` is 2.6.
- **Pause menu in the screen times.** The game sets its system pause along with its pause menu,
  so the 2.6 log called every pause menu a system pause. It is now named the pause menu.
- **The decoded data store in the streaming line.** The 30-second "streaming reads" line now also
  says how many requests Shiraz's decoded data store on C: served (`store_served`), how many it did
  not hold and had to read from the game's disk (`store_missing`), and how many results it kept
  (`store_kept`). So a log of a slow interior, like Drequan's club, shows whether a second visit
  comes from the SSD or the hard disk again. Changes nothing else.
- **Descriptor slot shortages in the log (Shiraz's own).** At 22:42 in the first 2.6 session the
  card's dynamic descriptor slots ran out once right after a cutscene and a draw was dropped, but
  both warnings are said only once, so the log can't show whether it happened again or whether
  the slots came back. The frame report now adds a line whenever runs of slots were refused since
  the last one: how many, how many draws were dropped for it, and how many slots are in use now.
  Changes nothing else.

Not measured on the GTX 1650 yet: how much the bigger disk reads and the 1 MB geometry chunks
help (the "streaming reads" line's `merged_reads` and `longest_wait_ms`, and the `geometry=` part of
the card memory summary, will show it), and whether the driver's background work stops (needs
Developer Mode).

## 2.6.0 — Shiraz 2.6: Discord link, steadier save loading, Bandaid's game code patches, more in the log

Builds on 2.5. The 2.4 lighting and shadows, the phone and TV screens, the focus fix and the High
Contrast Shaders colours are as they were. The shader translator is the same as in 2.5, so **the
shader cache is kept** and nothing rebuilds. No DLSS, nothing RTX-only.

- **Discord in the launcher.** A "Join Discord" button for the Shiraz Discord sits above the Ko-fi
  one, in the same style and with the chat icon the launcher already had for VODKA's community
  link. Translated in all twelve languages.
- **Screen times in the log (Shiraz's own).** A line each time the screen changes between the
  world, a scripted camera (cutscenes, scripted shots, the car's cinematic view), the pause menu,
  the map, a system pause and loading: how long the screen before lasted, how many frames the game
  showed in it and the longest wait between two, and the streaming reads waiting on the disk at
  the change. A cutscene that cuts to the gameplay camera for a moment and back gets its own line
  with how long it cut away. In the 2.5 log the map, menus and cutscenes had no timings at all,
  so the next log can show what slows them. Reads the game's own globals 20 times a second and
  changes nothing; the map is told apart from the pause menu only with mouse aiming on. Waypoint
  routes still have no timing. `SHIRAZ_SCREEN_TIMES=0` turns it off.
- **Low RAM guard (Shiraz's own).** In the 2.5 log the PC's free RAM fell to 262 MB once, and for
  the next two minutes frames waited about 0.35 s on the graphics card every few seconds. When free
  RAM drops under 1.5 GB, Shiraz now gives back its own cache of unpacked game data (up to 1 GB),
  which it can unpack again from the disk, at most once every 30 seconds, with a line in the log.
  It is a small part of a jump like that one: most of it was the game's own memory.
  `SHIRAZ_LOW_RAM_GUARD=0` turns it off.
- **Low RAM guard also trims the driver's shader cache.** The jump at 06:02 in the 2.5 log was
  in memory the game maps but has not committed, and the biggest such mapping on an NVIDIA card is
  the driver's shader cache. "Use spare RAM" keeps it in the game's memory so pipelines build
  faster, and nothing took it out again however low free RAM got. Under 1.5 GB free it is now
  taken out once; it stays in Windows' file cache, so the driver reads it back from RAM, not the
  disk. A log line says how many MB it covered.
- **The decoded data store leaves C: room (Shiraz's own).** VODKA's store of unpacked game data
  sits in the cache folder (on C:) and could grow to 256 GB. It now stops growing for the run when
  its drive has under 50 GB free, and keeps serving what it has. `SHIRAZ_STORE_MIN_FREE_GB` sets
  the floor, 0 turns it off.
- **Save calls in the log (Shiraz's own).** A save that will not load until the fifth try left
  nothing in the 2.5 log: no save call failed with an error Shiraz reports. The game's save calls
  (open, list, read) and what each answered are now in the log, the first 300 of a run, with
  names only and no save data. `SHIRAZ_SAVE_LOG=0` turns it off.
- **Save files read again when busy (Shiraz's own).** A save file that another program holds
  for a moment (a virus scanner or the search indexer, which Windows answers with a sharing or
  lock violation) is read again up to four times over about 0.4 s before the call fails, and each
  retry is in the log. The log of the save that only loaded on the fifth try showed no failed save
  call, so this is a guard, not a proven fix.
- **Two game code patches from Bandaid, on in every run.** Ported as they are from
  dasidk/bandaid (GPL-3.0-or-later), which credits them to LarpCeption (GPL-3.0). Locked adds for
  render counters: 44 retry loops on a counter the render threads share become one locked add
  each, all or none, after a byte check of every spot and a check that no jump lands inside one.
  Faster render slot scan: one render loop checks 16 empty slots at a time with AVX2 (on CPUs that
  have it), in the same order. Each leaves the game as it was if a byte differs. Bandaid's tests
  that run the old and new bytes side by side came along, and pass; Shiraz adds one for the scan.
  `LARP_CAS_TO_LOCK_ADD=0` or `LARP_FAST_SCAN_4DA9EC0=0` turns one off. Left out: Bandaid's
  pipeline state cache, its divide patch, its `tanf` swap and its ray tracing levers.
- **Rain rows taken out of F10.** The Rain Fix override and Rain strength rows are gone, since
  neither changed what you see on a GTX 1650. The launcher's Rain Fix toggle still decides
  whether free roam rains, and a value either row saved in settings.ini is ignored.
- **Geometry pool in the log (Shiraz's own).** In the long 2.5 session the card's Geometry pool
  grew from about 360 MB to 1.4 GB while textures stayed level. The card memory summary now says
  how full that pool's memory really is (the pieces' bytes against the chunks held for them), so
  the next log shows whether it is more geometry alive or chunks kept by a few small pieces.

Not played on a GTX 1650 yet when published: the save retry, the low RAM guard's trims and the
two Bandaid patches. The 2.5 notes below are updated with what the 2.5 sessions showed.

## 2.5.0 — Shiraz 2.5: rain strength, two more VODKA 0.8.0 fixes

Builds on 2.4, which played well on a GTX 1650 with ray tracing off. The 2.4 lighting and shadows,
the phone and TV screens, the focus fix and the High Contrast Shaders colours are as they were.
The shader translator is the same as in 2.4, so **the shader cache is kept** and nothing rebuilds.
No DLSS, nothing RTX-only.

- **Rain strength in F10 → Untested and the launcher's Untested list (Shiraz's own).** In the 2.4 log the only rain
  was a shower, and the rain fix gave it the game's own shower amount, 0.2 of full rain, with no
  drops to see. The new row multiplies the amount the rain fix sets falling rain to: 100% (the
  default) is 2.4, 300% gives a shower 0.6, 500% full rain; heavier weather stops at full rain.
  It changes live and only acts where the rain fix drives the falling rain, so wet roads, the sky
  and a mission's own rain are as they were. `SHIRAZ_RAIN_STRENGTH=300` sets it from the
  environment. Tried in a shower on a GTX 1650 (2026-12-21): no drops showed in the air even at
  500%, so the falling rain itself is not drawn there, which the log cannot show. The row is gone
  in 2.6.
- **Rain fix log wording.** With rain driven in missions, a shower ending while a mission ran was
  logged as released for the mission. It now says the weather went dry, and names whether a
  mission was on.
- **Two more VODKA 0.8.0 fixes (skuza-oss/vodka, GPL-3.0), ported whole with their authors.** The
  trail map pass asks for 65,536 thread groups at any size, one over the D3D12 limit, and the two
  diffusion in-scattering passes can pass it at high render resolutions: all three now run in
  parts like VODKA's other oversized passes (#4224 by Vukolak, CoverRat and mirjomi). Streamed
  textures track finished mip levels with a small per-slice mask (fantastic-candy's #2764), less
  bookkeeping while driving. Neither changes a shader, so the shader cache is kept.
- **Not taken: larp-more-better's #67/#88 particle fix (GPL-3.0-or-later, also in Tequila
  57a9b9cdd).** Dropped at the Shiraz author's call. Its particle rules come with a translator
  pass that reshapes every compute program, sun and local shadow programs included.

## 2.4.0 — Shiraz 2.4: falling rain in missions, distant streetlamps, VODKA 0.8.0 and 0.8.1 fixes, steadier card memory on 4 GB cards

**Played on a GTX 1650 laptop with ray tracing off (2026-12-21).** Largely playable and good: into
the world in under 3 minutes, an office interior loaded almost instantly, and the lighting with
ray tracing off looked fantastic. The 2.4 log has no errors or crashes, and 56 short hitches over
about 2 hours 15 minutes. Falling rain still does not show as drops in the air: rain showed on the
phone screen and on wet roads only (see the rain entry below).

Batches the asks after the 2.3 logs. Each change can be turned off with the switch named under it. The 1.6.x lighting, the phone and TV screens, the
focus fix, the 1.9.8 shadow and phone changes, the 2.2 and 2.3 changes and the High Contrast
Shaders colours are as they were. **Shaders rebuild once** on the first start (quick start stays
on). No DLSS, nothing RTX-only.

- **Twelve fixes from VODKA 0.8.0 (skuza-oss/vodka, GPL-3.0), each ported whole as VODKA made it,
  with its original author and message kept in the history.** Streaming: a texture whose read
  ends complete is repaired if it was left incomplete (#4020), a failed zlib read is retried
  past the Windows file cache (from Tequila), plain files read straight into the mip buffers
  and mip zero detiled once per slice (both from larp-more-better). Correctness: unused
  descriptor ranges kept across bundle refills (#4007), comparison samplers told apart for the
  mip bias (#4160), barriers flushed before indirect clamps, the swap chain made on the game's
  own window, map navigation back to the keyboard on a key press. Processor time: table fill
  checks inlined, refresh scratch lists reused and shadow ranges hashed without SipHash
  (#4270), and the offline pipeline workers recover when the PC's memory is tight.
  Left out: VODKA's new launcher, themes and F9/F10 overlays (Shiraz keeps its own), anything
  for RTX, DLSS, ray tracing or AMD, and three fixes that need other 0.8.0 code Shiraz does not
  have (placed texture eviction on long drives, the F10 frame generation status, two indirect
  argument pins). The big 0.8.0 processor and streaming passes do not fit Shiraz's own changes
  to the same code.
- **Steadier card memory on 4 GB cards (VODKA 0.8.0, skuza-oss/vodka a9d7e41, GPL-3.0).** On a
  card with under 10 GB of budget, a GTX 1650 included, streamed geometry now maps its memory in
  2 MB chunks from 8 MB heaps of its own instead of 4 MB chunks inside the frame's 64 MB buffer
  heaps, where a few chunks held for a while kept those heaps from ever emptying. Taken whole;
  VODKA's 0.5 s unmap from the same work stays out, as before. `LARP_GEOMETRY_CHUNK_MB=4` is the
  old size. Played in the 2.4 session above; not measured on its own.
- **Less processor time on texture layouts (VODKA 0.8.0, skuza-oss/vodka a389ba2, adapted there
  from joshdude/PengVIn, GPL-3.0-or-later).** The layout of each texture shape is worked out once
  and kept in a small bounded cache instead of again for every streamed texture.
- **The launcher ignores mod DLLs beside it (VODKA 0.8.1, skuza-oss/vodka 1b58668 and b6eba2c,
  GPL-3.0).** A `winmm.dll`, `dxgi.dll`, `d3d12.dll` or `version.dll` left in the Shiraz folder
  by a language patch, mod host or unlocker was loaded into the launcher and could crash it.
  The launcher now loads Windows DLLs from System32 only. The game itself keeps the normal
  search, so its mods still load.
- **Light from distant streetlamps (VODKA 0.8.0, skuza-oss/vodka 599d6c41e, GPL-3.0, found by
  PandaChanMan).** Six point and capsule light programs (on surfaces, in mist and under water)
  read each lamp's light profile from a cube array, which the console names like a 2D array. The
  translator took it as a 2D array, the PC driver gave those programs an empty view, and lamps
  far off lost their light at night. Those six samples now read the cube array. The sun tile
  default below comes from the same commit; its underwater volume change is left out.
  **Shaders rebuild once** on the first start after the update, as with any translator change;
  quick start stays on, so you get into the world while it runs. Played in the 2.4 session above;
  distant lamps were not checked on their own. `LARP_CUBE_ARRAYS=0` turns it off.
- **Black squares in sunlight (VODKA 0.8.0, from nerofrizzy/Whiskey v0.1.1 by @frizzynero,
  GPL-3.0).** The sun tile packing fix in the sun shadow's depth program was opt-in in Shiraz, as
  in VODKA before 0.8.0. VODKA 0.8.0 turned it on for everyone, and so does Shiraz now. It is
  separate from the 1.9.8 shadow tile change, which stays as it was. Part of the same one-time
  shader rebuild. Played in the 2.4 session above; not checked on its own. `LARP_SUN_TILE_PACK=0`
  turns it off.
- **Falling rain in missions and cutscenes (Shiraz's own).** The rain fix gave missions their
  rainy presets from 2.0 on but left the falling rain to the game there, expecting the game to
  pick it up from those presets. It did not: in the 2.3 logs nearly every rainy stretch was in a
  mission, and the roads got wet under a grey sky with no rain falling. Falling rain is now set
  from the rainy presets in missions too. The fix only takes over the game's own "no falling
  rain" value, so a mission that sets its own rain keeps it. In the 2.4 log the fix did
  set falling rain in a mission, but only a light shower (the game's own 0.2) came up, and no drops
  showed in the air: rain showed on the phone screen and wet roads only. Not fixed yet. `SHIRAZ_RAIN_IN_MISSIONS=0` is 2.3.
- **A "weather now" line in the log (Shiraz's own, read only).** Each time the weather changes,
  the log names the weather type the game is on, its kind, how much rain its preset carries,
  whether a mission owns it and what the falling rain is set to. A log from a grey, wet sky with
  no rain falling then shows what the game was told. A second line says when the weather is rainy
  but the game holds the falling rain at a value of its own (the fix never overrides one), the one
  case the fix leaves alone on purpose.

## 2.3.0 — Shiraz 2.3: LT and RT sensitivity in F10, XeSS sharpened like FSR, a game speed line in the log, the weather fix stops fighting missions

Batches the asks after the 2.2 log. Nothing here has been played on a GTX 1650 yet; each change can
be turned off with the switch named under it. The 1.6.x lighting, the phone and TV screens, the
focus fix, the 1.9.8 shadow and phone changes and the 2.2 changes are as they were. No DLSS,
nothing RTX-only.

- **LT and RT sensitivity and a trigger deadzone in F10 → Controls (Shiraz's own).** In the
  chapter 3 vault training the triggers felt blown out on a PowerA Xbox pad. Shiraz passed each
  trigger to the game exactly as the pad read it, with no way to soften it. Three new rows: LT
  sensitivity and RT sensitivity (25% to 150%; under 100% a light press does less, 50% turns a
  half press into a quarter, a full press stays full) and Trigger deadzone (0% to 40%: the
  trigger reads as released until pressed that far, and the rest of the travel still reaches
  full). They apply right away and are kept in bindings.ini (`LTSensitivity`, `RTSensitivity`,
  `TriggerDeadzone`); Reset controls to defaults puts them back to 100%, 100% and 0%, which is
  exactly 2.2. They change controller triggers only, not mouse buttons bound to LT or RT.
- **XeSS's picture is sharpened like FSR's (Shiraz's own).** XeSS looked flatter than FSR with
  frame generation. Of everything that differs between the two paths in the code, the plain one
  is sharpening: FSR runs its own RCAS at the layer's sharpening strength (0.2 by default), while
  XeSS has no sharpening and its picture went to the screen as it came out. XeSS now writes into a
  scratch texture and the same HDR-safe RCAS pass that runs on DLSS's picture sharpens it into the
  game's output, at the same strength FSR gets; Sharpening 0 in the settings still turns it off.
  The inputs, exposure and frame generation are unchanged. `SHIRAZ_XESS_SHARPEN=0` is 2.2.
- **A "game speed" line in the log every 30 seconds (Shiraz's own, read only).** With XeSS the game
  felt about 5% slow. Nothing in Shiraz holds the game's clock back (XeLL waited about 0.1 ms a
  present in the 2.2 log), but the game steps its world by a frame step it caps: when a frame
  takes longer than that cap, the world falls behind real time, and the 2.2 log ran at about 7
  to 11 frames a second in the city. Shiraz now reads that step (the global the weather fix
  already reads for this build) once per present and logs how many seconds of game time passed
  in 30 real seconds, with the largest step seen. It changes nothing in the game.
  `SHIRAZ_GAME_SPEED_LOG=0` leaves it out.
- **The weather fix stops fighting a mission's own weather (funk-larp d5f31518a, GPL-3.0).** In free
  roam the weather fix lets go of weather a script forced and left behind. When a script that is
  still running sets the same weather again within a minute of that release, the fix now backs off
  instead of undoing it every 30 seconds, and a save's grace period is cleared once it has been
  used. Same switch as the weather fix (`LARP_WEATHER_FIX`).

## 2.2.0 — Shiraz 2.2: XeSS mode changes let go of the old memory, close hard drive reads read in one go, a wait before the exposure sums, a little more light and shape indoors

Batches the fixes asked for after the 2.1 log. Nothing here has been played on a GTX 1650 yet; each
game change can be turned off with the switch named under it. The 1.6.x lighting, the phone and TV
screens, the focus fix and the 1.9.8 shadow and phone changes are as they were, apart from the two
lighting changes below, which each have a step back. No DLSS, nothing RTX-only.

- **Changing the upscaler mode no longer piles up card memory (Shiraz's own).** In a 2.1 session
  with XeSS, each change of upscaler mode in game (balanced, performance, ultra performance, or
  back to TAAU) makes the game lay its render targets out again in a new block of card memory
  (825 MB to 1.1 GB). The old block should go once nothing uses it, but it often stayed: the
  layer's alias pool memory went from 1.0 GB to 4.1 GB over five changes, the card was asked for
  8.7 GB against 3.3 GB it has, and presents fell to 2 or 3 a second without coming back, which is
  also why the processor went idle (it waited on the card). The cause found in the log and code:
  textures the game let go of after the new layout was made were no longer matched to any layout,
  so their descriptor slots were never cleared, and one such slot keeps the whole old block alive.
  Those slots are now cleared three frames later, like the others after a frame reset. The
  `alias pool: cleared stale object views` line is now in the normal log, with `late` counting
  these. Not yet played: whether this is all that kept the memory is confirmed only by a log of
  mode changes on 2.2. `SHIRAZ_ALIAS_LATE_VIEWS=0` turns it off.
- **Close hard drive reads read in one go (Shiraz's own).** In the 2.1 log reads still waited 5 to
  22 s for about eight minutes after a save was loaded, with 1,000 to 4,000 waiting at once, and
  that is the likely reason a mission's people or props come up late (inferred: the log has no
  mission state). Disk order already starts reads in the order they sit on the disk, but each was
  still its own trip to the disk. Now, on a hard drive, when a read starts and other waiting reads
  of the same file begin close after it (gaps of at most 128 KB, at most 1 MB from its start), the
  whole stretch is read once into Windows' file cache first, and those reads then copy from memory.
  What each read returns is unchanged. The `streaming reads` line now says how many stretches were
  read (`merged_spans`), how many reads they covered (`merged_reads`) and how many MB
  (`merged_mb`). `SHIRAZ_READ_MERGE=0` reads each one alone. Shiraz can't see the game's mission
  state, so it can't put a stuck mission right by itself; this only makes the data arrive sooner.
- **A wait before the exposure sums (port).** The game clears its two exposure histograms and then
  adds the picture's brightness into them in a second pass, with nothing between the two saying
  the second must wait for the first. A card may run them side by side, the sums land in bins that
  are being cleared, and the exposure the game takes from them runs away: the picture goes white.
  emil-011 found the pair on an Intel Arc B580 (VODKA #1156: 429 of 969 frames white before, 0 of
  768 after); funkyraptorzz/funk-larp deb34860f (gamingwithhomie, GPL-3.0) records one compute wait ahead of the
  sums on Intel cards. Shiraz takes that code, adapted to its own barrier code, and records the
  wait on every card. Whether an NVIDIA card overlaps the two was not measured, so whether this is
  the half second of white when stepping into the sun is a guess. One small wait a frame. The log
  says `exposure: waiting for the histogram clear` once when it first runs. `LARP_EXPOSURE_WAIT=0`
  turns it off.
- **Less sky light on people and things by windows (Shiraz's own).** With no ray tracing every ray
  the game's light probes send off the screen misses and takes the sky's light, so a probe by a
  window can hold bright, bluish sky light indoors. The indoor light estimate let the game's own
  probe light go up to 4 times its own estimate; that bound is now 2.5. This is aimed at the
  glaring white M7 leader by the window (High Contrast Shaders was off), but it is not confirmed
  as the cause. Outdoor shade may come out a little darker with it. `SHIRAZ_GI_BOUND=4` is the
  2.1 bound; the `RDNA1 dynamic GI active` line now shows it (`bound`).
- **A little more light indoors.** The indoor light estimate's strength is multiplied by 1.08
  (0.85 becomes about 0.92), about 8% more of the light it adds. It mostly shows indoors and in
  shade, where the game's own light is missing without ray tracing; that includes faces in shade,
  like Lucia's. A brighter room also means the game's exposure lifts it less, so a window seen from
  inside may look less blown out (inferred). `SHIRAZ_INDOOR_LIGHT=1` is the 2.1 look; it is a
  separate switch so the pipeline cache is kept.
- **A little more shape in the RT-off light (Shiraz's own).** The indoor light estimate now keeps
  a little more of the direction its light comes from (1.15 to 1.3) and pulls a little less toward
  the average of the whole screen (0.22 to 0.16), so walls, corners and faces keep more of their
  own light and shade instead of all sitting at one level. The overall brightness stays about the
  same; no new pass, no extra card time. `SHIRAZ_AMBIENT_DETAIL=0` is the 2.1 look (values between
  0 and 1 blend); it is a root constant, so the pipeline cache is kept.
- **Stall trace names the slowest command.** The trace written for a wait of 200 ms or more for
  the list threads (on by default since 2.0.1) now also names the single command that took
  longest in that recording and how long (`slowest_call`, `slowest_call_us`). In the 2.1 log
  every stall was one chunk of about 80 commands keeping a core busy, with no disk or card wait,
  so this is what the next fix needs. Each command is timed with the processor's cycle counter,
  only in recordings that are traced.
- **Not in this update.** A lift for characters alone in shade: the light estimate has no way to
  tell a character from a wall, so the indoor step above is what lifts faces.

## 2.1.0 — Shiraz 2.1: hard drive reads in disk order, a Storage page, a wait that may stop shadow flicker

Rolls the 2.0.1 fixes into one bigger update. Lighting, the phone screen look, the focus fix and
the 2.0 changes are as they were. Nothing here has been played on a GTX 1650 yet; each game change
can be turned off with the switch named under it. Darner's v2026.12.17.01 was not looked at in code:
its source could not be reached from the build machine, so nothing from it is in this update.

- **Shadow flicker: alias pool textures wait their turn (Shiraz's own, found by Dagorhir).**
  The game reuses one block of card memory (the alias pool, 1.2 GB on a 4 GB card) for many
  textures that are never needed at the same time, and takes a texture into use with an entry
  that waits for nothing before it. Since 1.0 Shiraz has made those it fills with zeros (about
  88% of them in the 1.9.8 log) wait for all the work before them, but the rest (depth textures,
  which is what shadow maps are, and targets drawn or cleared right away: about 15,600 of the
  first 131,072 in the 1.9.8 log) still waited for nothing. One of them could be drawn into while
  a pass still read the texture whose memory it took, which can show as shadows that flicker.
  They now wait too. dagorhir-larpiest/dagorhir 03af73832 found the gap and widens both sides of
  the entry; Shiraz only makes the side that takes memory into use wait, in its own code, so no
  AGPL code is taken. Whether this is the flicker you see is not confirmed: the log can't show a
  race. It may cost a little card time per frame (about a dozen more waits a frame at 9 fps).
  `SHIRAZ_ALIAS_SYNC=0` turns it off.
- **Frame generation: no flash of the old picture at a camera cut (from clancy-larp).**
  At a cut (a cutscene's camera change, the first frame after a pause or a frame that wasn't
  generated) DittoSR and FSR frame generation are told to start over, but the in-between picture
  they leave can still be the one from before the cut, and it was shown, a one-frame flash of the
  old shot. Now the game's own picture is shown at that frame and generation goes on from the next.
  One generated frame fewer at each cut. Ported from ka1qux/clancy-larp 553853386 (GPL-3.0).
  `SHIRAZ_FG_RESET_KEPT=0` turns it off.
- **Phone camera photos read at the right row spacing (from clancy-larp).**
  The phone camera's photo readers (the image export and the full and cropped JPEGs the gallery
  keeps) read each row of the picture as if rows were packed tight, but the copy Shiraz makes has
  rows 256-byte aligned, so at most widths every row after the first was read from the wrong place
  (a skewed or garbled photo). The three calls now get the copy's real row spacing. Ported whole
  from ka1qux/clancy-larp a9637821e (GPL-3.0); same game build and the same copy-back code, so the
  addresses are its. Untested in game. `SHIRAZ_PHOTO_LAYOUT=0` turns it off.
- **Stutter: the log now says where a long wait for the command-list threads went.**
  In the 2.0 log about 140 of the 496 hitches were the game waiting 200 to 400 ms for Shiraz's
  command-list threads, and the log couldn't say why. Each such wait (200 ms or more) now writes
  the list's timeline: how long each piece took against how much the processor actually worked on
  it, which shows whether the threads were busy or held up (for example by the card swapping
  memory while it's over budget). Nothing about how lists are made changes. `LARP_THIN_TRACE_MS=0`
  turns the lines off; another number sets the threshold in ms.
- **Hard drive: reads are taken in the order they sit on the disk (Shiraz's own).**
  On a hard drive every jump of the read head costs several ms, and the 2.0 log had up to 1,188
  reads waiting at once, some for 33 s. Each of the title's queues was read strictly first in,
  first out, so the head jumped back and forth across the files. Now, on a hard drive only, the
  reader looks at the first 64 reads of a queue and takes the one that comes next on the disk
  after the last read (file, then place in the file), going round to the start when it reaches
  the end, the way a lift serves floors. A read from memory goes first (reads already in the
  cache on C: are still taken out of order by the quick reader, as in 1.9.9). The oldest read is never passed once it has waited 1.5 s, and the game's
  own priority classes and the order its results are reported in stay the same. The log's
  streaming line counts the reads taken out of order (`disk_ordered`). Whether it shortens the
  waits on your drive is untested in game. `SHIRAZ_DISK_ORDER=0` turns it off.
- **Settings: a Storage page (Shiraz's own).**
  Settings > Game now shows how much space Shiraz's own folders take: the shader cache, the
  disk read cache on C:, the logs and the backup folders an update leaves next to the game
  (old version files). Each has a Clear button, and every clear asks you to confirm first and
  says it can't be undone. Clearing the shader cache means the shaders build again on the next
  start. Nothing is cleared while the game runs, and a folder with VODKA in its path is never
  touched, so VODKA's own files stay separate.

## 2.0.0 — Shiraz 2.0: phone reads ahead of the disk queue, phone's own screen from the first open, brighter in dim places, steadier hair, sharper roads at a distance, rain on by default and in missions

Rolls 1.9.9 into one bigger update. Lighting (apart from backlit
hair), the focus fix (placed alias layout), the 1.9.2 gun preview change, the 1.9.5 face fix,
the 1.9.8 shadow tile lists and the 1.9.7 screen cap for TVs and shop screens are as they were.
No DLSS 5, nothing RTX-only. The shader translator changed (hair shadow masks below), so shaders
are translated again once on the first start after the update, as with any translator change.

- **Reads that need no disk skip the disk queue (Shiraz's own).** One more streaming worker,
  `dstorage quick`, takes only the game's reads that need no disk: those from memory, and those
  whose decoded result is already held (the zlib working set in RAM, or the store of decoded
  textures in Shiraz's cache folder). It takes the earliest such read of any queue ahead of the
  reads before it in its queue; status entries are still written only once every earlier read has
  finished. In the 1.9.8 log, 1,300 to 4,600 reads waited at once mid-session and the oldest
  waited 5 to 20 s, all behind hard-disk reads, so a texture already held (the phone's included,
  if it was read before) waited as long as one on the disk. The `streaming reads` line now says
  how many reads the quick worker took (`quick=`). `SHIRAZ_QUICK_READS=0` leaves it out. Whether
  it makes the phone itself faster depends on whether the phone's reads are among those held; the
  phone lines below show it.
- **Phone's own screen from the first open.** In 1.9.8 the phone's own screen pipeline was only
  started the first time the phone opened in a run, and until it was made the phone drew with the
  1.9.7 screen. In the 1.9.8 log it first drew 20 minutes into the run, so the dark phone in the
  petrol station was still the 1.9.7 screen. It is now started as soon as the game creates the
  screen pipeline, at load, so the phone's first open already uses it. The 1.9.8 log also shows
  that first make took 36 s in the driver with 0.9 GB of RAM free, on the phone's first open.
- **Phone brighter in dim places, sunlight unchanged (Shiraz's own).** The phone's factor is now
  max(L^-1/2 / 4, 2.83/L): about 2.83 times the game's own brightness (1.5 stops) at night, in
  rooms and in shops (lux level L up to 128), rising to 4 times at L 256 (direct sunlight), the
  same as 1.9.7 there. Same registers and code ranges as 1.9.8: the 1/64 floor is dropped (L
  never passes 256) and an add on the factor's bits takes its place. Only the phone; TVs and shop
  screens keep the 1.9.7 cap. `SHIRAZ_PHONE_SCREEN=0` turns it off. Not tested in game; night
  is the place to check that it is not too bright.
- **Phone timing in the log.** `phone: up` when the phone comes up (its body drawn after 3 s
  without it), `phone: screen drawn` when its screen is first drawn (and whether with the phone's
  own pipeline), and `phone: still up` 5 s and 15 s in, each with the game's streaming reads
  waiting and how long the oldest has waited. The phone's light level (L) is not logged: it lives
  only in a card buffer, and reading it back would need a new card-to-memory copy.
- **Backlit hair no longer glows (port).** At the game's own "Ray-traced local shadows" Low the
  title never puts a strand-hair box in the sun's tiled shadow list, so the hair's tiles go through
  the alpha program and hair lit from behind or beside glows through its whole volume, which reads
  as hair changing colour as the light moves. A 15-byte title patch, its 35 bytes checked first,
  sets the hair's bit so its tiles go to the four hair shadow programs, which are raster shadow
  programs the card already runs (no ray tracing). Port of funkyraptorzz/funk-larp 495dc1036
  (GPL-3.0), from larp-frontier's `hair.rs` by CuddlyBlanket (GPL-3.0-or-later), whole and
  unchanged. On by default; `LARP_HAIR_TILE_SHADOWS=off` leaves the title as it is. Not tested in
  game. Other lighting is unchanged.
- **Hair shadow masks faster on NVIDIA (port).** The three shadow-mask programs (hair only, the
  normal one and the ray-traced one) run as two 32-lane waves on NVIDIA. Their per-wave early-outs
  were exchanged across both waves, which made the translated program spill registers badly in hair
  close-ups (VODKA PR #1850 measured 65.9 ms down to about 1.1 ms on an RTX 3080 Ti). Inside the
  shadow-sampling body those checks now run per 32-lane wave; the tile reductions after it stay
  exact. Port of recompdev/tequila 7d92bfe38 (recompdev, GPL-3.0), itself a port of
  skuza-oss/vodka PR #1850 (motixo, 60fd1f4, not merged in VODKA, GPL-3.0), whole.
  `LARP_LOCAL_WAVE_BODY=0` turns it off. Neither Tequila nor VODKA measured whether the shadows
  look exactly the same; not tested on a GTX 1650.
- **Tree tessellation takes effect at the next start (port).** Changing it while playing can
  corrupt tree geometry, so F10 now applies it at the next start. Its default is still the
  game's own. Port of recompdev/tequila ae01ee13f (nerofrizzy, GPL-3.0), after larp-more-better
  (GPL-3.0-or-later).
- **Roads and ground sharper at a grazing angle (port).** The game makes its anisotropic samplers
  2x to 8x, so roads, pavements and walls seen at a low angle blur a short way off. A sampler the
  game made anisotropic that filters plainly (not a comparison, minimum or maximum one) now
  filters with at least 16x. `LARP_ANISOTROPY` sets the floor (2 to 16); `title` or `0` keeps the
  game's own. Shaders and pipelines are not changed. Port of ka1qux/clancy-larp 305adda7f
  (GPL-3.0), after VIctory Bogdy v2.4.0's anisotropy floor (ByBogdy). Not tested on a GTX 1650;
  on NVIDIA cards 16x usually costs little, but this card is short of memory, so `LARP_ANISOTROPY=8`
  is the step back if frame rate drops.
- **Weather fix guard (port).** With the weather fix on, its overtime hook no longer calls the
  game's handoff through a null pointer when that hook is missing. Port of
  funkyraptorzz/funk-larp 76ff15e4a (GPL-3.0). The weather fix stays off by default.
- **README.** Rewritten to describe Shiraz as its own build, with VODKA and every other source
  credited as before.
- **Rain fix on by default.** VODKA 0.7.4's rain fix (restores free-roam rain) is now on for
  new installs, and turned on once for settings saved by an older Shiraz. Turned off after that,
  it stays off. The fix itself is unchanged; no upstream has a better rain for a card with RT off.
  In every saved log where it drove rain, the rain it set was 0.2 on the game's 0 to 1 scale, a
  light shower, the game's own value for the rainy preset it borrows. The `rain fix: driving
  falling rain` line now also names each patched weather type, its kind and the base type whose
  rain it was given, so the next rainy log shows which kind of rain the game chose.
- **Rain in missions and cutscenes.** The rain fix used to stand aside whenever a story mission
  or cutscene owned the weather, so a rainy weather type there wetted the roads with no rain
  falling. That is the likely reason for wet roads with no rain in the 1.9.7 and 1.9.8 logs:
  the fix was on all session and never drove rain once (the logs don't record missions, so
  this is inferred). Missions and cutscenes now keep the rainy presets too, as KetcappDev's
  original Universal Rain Fix (MIT) does at all times, while the falling rain amount stays the
  game's own there (it reads the patched weather at the camera, as it does indoors). A new log
  line, `rain fix: rainy presets given, the game drives the falling rain`, shows when this
  happens. Turning the rain fix off undoes it as before.
- **Where the processor time goes, in the log.** In the 1.9.7 and 1.9.8 logs a frame in the
  world took about 105 ms: about 13 ms of it this layer preparing the frame and 30 to 40 ms the
  card. The other 50 to 60 ms is processor work the frame line does not name. Every 30 s a new
  `cpu:` line now names the busiest threads over those 30 s, each as a share of one processor
  core, and the same summed by thread name, so the next log shows whether one thread holds every
  frame up or all 12 are busy. It only reads the threads' times; nothing changes.
  `SHIRAZ_CPU_THREADS=0` leaves it out.
- **New upstreams checked.** Tequila, larp-more-better, Dagorhir and DarlingLucia (UPSTREAMS.md).
  Dagorhir's own changes are AGPL-3.0, so nothing was taken from it. DarlingLucia's RT-off indoor
  specular clamp changes indoor lighting, so it was left out.
- **Not in this version.** Late in the 1.9.8 session the card was 1.9 GB over its budget at 7 to
  8 fps, and 211 of 332 hitches were waits on the card; no upstream change found for 2.0 frees
  that memory on this card without undoing something kept on purpose. The focus fix's placed
  layout costs about 680 MB more than the tiled one and stays. VODKA's 0.5 s geometry unmap
  (7132b81e6) is still left out, as in 1.9.5 (more moving while driving). Clancy-larp's smaller
  heaps (72488345a) and Tequila's alias pool are built on heap and pool code Shiraz does not have.
- **Frame rate: what was looked at and left out.** 2.0 makes no frame rate claim; its only changes
  aimed at speed are the quick reads and the faster hair shadow masks above, neither measured. In the 1.9.7 and 1.9.8 logs a frame in the world took about 105 ms (median):
  about 13 ms the layer preparing it, 30 to 40 ms the card, and 50 to 60 ms processor work the log
  does not name; even with the card under budget early in 1.9.7 it ran at about 16 fps. Choosing
  what stays on the card by what each frame uses was looked at and left out: the streamed
  textures share heaps, Windows takes a priority only per heap or whole resource, and the layer
  already ranks render targets and buffers above textures. VODKA 0.7.7's and Tequila's processor
  work (17 commits checked) is built on code Shiraz does not have; none applies, and a rewrite
  untested on a 1650 risked more than it promised. The new `cpu:` line is the first step: it
  shows where those 50 to 60 ms go. Turning off "Sharper focus slow-motion" in the launcher frees
  about 680 MB of card memory, at the cost of the focus blocks the 1.8.1 fix removed.
- **Untested in game:** everything in 2.0. The Windows checks and the zip build pass.

## 1.9.8 — Shiraz 1.9.8: brighter phone indoors (Shiraz's own), shadow tile lists read as integers

Lighting, the focus fix (placed alias layout), the 1.9.2 gun preview change, the 1.9.5 face fix
and the 1.9.7 screen cap for TVs and shop screens are as they were. No DLSS 5, nothing
RTX-only. The 30 tiled shadow programs and the phone's screen are rebuilt once on the first
start after the update.

- **Phone screen indoors (Shiraz's own).** The 1.9.7 cap, max(1/L, 1/64), looks right in
  direct sunlight but does nothing below lux level 64, so in a lit room the phone gets only the
  game's own 1/L and looks dark. The phone now gets its own copy of the screen program
  (909d7b7af414d9e0) with max(1/L, 1/64, L^-1/2 / 4): the same as 1.9.7 at night and in dark
  places (L up to 16) and in sunlight (L 256 and up), and in between it rises smoothly to meet
  1.9.7, up to twice 1.9.7's brightness at L 64. Own code, written on the program's words;
  the GTX 10 pack and hofnim's cap showed which words to change. Only the phone: the copy is
  used when the screen is drawn right after the phone's body (pixel program 68cf7088c42fc83f);
  TVs and shop screens keep the 1.9.7 cap. The phone's copy is built in the background the
  first time the phone shows in a run, so for the first few seconds the phone looks as in
  1.9.7. `SHIRAZ_PHONE_SCREEN=0` turns it off. Risks: 68cf7088c42fc83f is a general material
  program, so a screen drawn right after another object of that program (perhaps a TV's frame)
  would take the phone's brightness too; if the game draws something else between the phone's
  body and its screen, the phone stays as in 1.9.7; and if the sunlight in the 1.9.7
  screenshot was below L 256, that spot gets up to about 1.3 times brighter. The log says
  `phone screen: ...` when it is on, when the copy is queued and the first time the phone is
  drawn with it. Not tested in game.
- **Shadow flicker.** 27 of the 30 programs that build and read the shadow tile lists (the
  tile and raster classifiers, the tiled cascades and misc shadows, the distant-shadow traces)
  read the packed tile list, an R32_UINT buffer, through float handles, so the words one pass
  writes were not the words the next read: the checkered, flickering shadows of VODKA #916,
  under cars too. Until 1.9.7 only the three classifiers read it as integers, and only on AMD
  cards. All 30 now read and write it as integers on every card, and the 18 tiled cascade and
  misc programs read their R32_UINT cascade view as integers too. The four tiled distant-shadow
  replacements read the list through `RWBuffer<uint>` (they are ray-traced, so not run on the
  GTX 1650). Port of ka1qux/clancy-larp 8fa21c22f and 52291206c (GPL-3.0), after VIne-xmem
  0eb13b2 by Tim-van-Oudheusden (after larp PR #669). Shader programs only: it changes no
  lighting setting and no shadow resolution. `LARP_SHADOW_UINT=0` goes back to 1.9.7 (the
  four replacement shaders stay on integers). The log says `shadow tiles: ...` at start. Not
  tested on a GTX 1650.

## 1.9.7 — Shiraz 1.9.7: brighter phone screen in daylight, card memory priorities, version in every log

Lighting, the focus fix (placed alias layout), the 1.9.2 gun preview change and the 1.9.5 face
fix are as they were. No DLSS 5, nothing RTX-only. One shader (the phone screen's) is rebuilt
once on the first start after the update.

- **Phone screen in daylight.** The program that draws the phone's screen (909d7b7af414d9e0,
  which also draws the game's other glowing screens, like TVs and shop screens) scales the
  screen by 1 over the scene's lux level, and the lighting scales it back, so on screen it
  follows the exposure alone: readable in the evening, far too dark at noon. The screen now
  takes max(1/L, min(L/4096, 1/64)) in place of 1/L: never darker than before, the same in the
  evening and at night, and up to four times brighter in full daylight. Port of PascalVODKA's
  fix as shipped in its 0.9.0 (CheatoOfficial/pascalvodka ab32ddd21, hofnim's PR #36, on
  Ausbloke's 29a22dc9e port of cicicitroen's GTX 10 pack v1.2; GPL-3.0), words unchanged, with
  a test that the three edits fill their ranges. It touches those screens' brightness in
  daylight only; the rest of the lighting is unchanged. Not tested on a GTX 1650, and one
  PascalVODKA tester on 0.9.0 still showed a dim phone in daylight, so it may help only partly.
  The pack's first version (L^1.5/512) made phones blown-out white, so it is not used.
- **Card memory priorities.** When the card's memory runs short (the GTX 1650 runs about 2 GB
  over its 3.3 GB budget), Windows decides what to move out to the PC's memory. Shiraz now tells
  it what matters: render targets, depth surfaces and the card heaps of placed buffers high,
  buffers shaders write a step above normal, streamed and read-only textures left at normal, and
  upload and read-back memory low, so cold textures go first and the frame's own surfaces stay.
  Ported from vodka-rdna (VGLALALA/vodka-rdna bdfbcd7a9, GPL-3.0), which took it from the jaxe
  fork (GPL-3.0-or-later); that commit's AMD-only copy packing and its pager and RAM changes are
  left out (Shiraz already keeps the small map and phone categories whole, from Darner).
  `LARP_RESIDENCY_PRIORITY=0` turns it off. Whether it cuts the driving pauses is not measured.
- **Version in every log.** The game's log now starts with the Shiraz version (`Shiraz 1.9.7`)
  before the build line, and the launcher's Play line names it too.
- **High Contrast Shaders.** Still not fixed: no upstream has a fix and neither 1.9.5 log shows
  what the game asks for when the setting is on, so there is nothing yet to port or change. A
  log and a screenshot taken with it on would help.
- **Left out:** vodka-rdna's BCPack strips (bd9c39f99) do not fit Shiraz's BCPack layout;
  clancy's whole-buffer inflate (73a4017ae) is already in Shiraz (libdeflate); clancy's streaming
  pressure dwell (e9d38e5f3) is not indicated by the 1.9.5 logs.

## 1.9.6 — Shiraz 1.9.6: sun shadow tile flicker fix from LarpCity

Lighting, the focus fix (placed alias layout), the 1.9.2 gun preview change and the 1.9.5 face
fix are as they were. No DLSS 5, nothing RTX-only. The two sun shadow tile shaders below are
rebuilt once on the first start after the update.

- **Sun shadow tiles.** The pass that counts the screen's 16x16 tiles for each sun shadow class
  counted them with wave operations, which could report far fewer tiles than were set (120
  against 1386 in one capture), so the next pass wrote the tile lists over each other and the sun
  showed in some tiles as flickering squares. The count now adds to group-shared counters, as the
  console does, and both passes read the tile list as the 32-bit unsigned view it is, not as four
  floats. Port of LarpCity's fix (larpcity/larp eab552ed5, #6164 for #4602, lysergia25 and
  Michael Caxias, GPL-3.0-or-later) through PascalVODKA (CheatoOfficial/pascalvodka 0668df24e,
  Ausbloke, GPL-3.0), with its `shadow_tile_count` test. It does not touch lighting. Whether it
  is also the flicker under cars is not known yet.
- **Rain.** The 1.9.5 log shows the rain fix working: the weather was a light rain preset at 20
  percent strength, so little rain falls. No upstream has a rain fix past what Shiraz already has
  (the rain fix and VODKA's falling rain particle fix); VODKA issue #3258 (rain barely visible) is
  still open there. Nothing changed.
- **Left out:** shadow draws that wait for their pipeline (vodka-rdna 35afbfb3a, clancy
  88df44808, funk ae014fd99): the 1.9.5 log shows no pipelines being made while driving, and the
  wait costs a hitch when one is. PascalVODKA's dimmer rt-miss local lights (9672a1371) change
  lighting. VODKA's local-shadow and RT shadow work (#3392, #2460, #1614) is RT-only or unmerged.

## 1.9.5 — Shiraz 1.9.5: character faces fixed, 1.9.4's VRAM trim taken out, card heaps from VODKA 0.7.7

Lighting, the focus fix (placed alias layout) and the 1.9.2 gun preview change are as they were.
No DLSS 5, nothing RTX-only.

- **Character faces and skin.** One of the title's character skin pipelines (vertex
  be95f8efecafdd27, pixel 90a13582d5123d22) needs 66 root-signature DWORDs with its promoted
  bindings, two past the 64 a pipeline may have. Shiraz then rebuilt both of its stages without
  promotions, and that is the path VODKA issue #2674 ties to pale, washed-out faces, necks and
  skin on peds. Now the pipeline gives up its stages' promotions one at a time (vertex first,
  then pixel, then both) and stops at the first layout that fits, so the face's pixel stage
  keeps its own bindings. Ported from VODKA 0.7.7 (skuza-oss/vodka b487da39f, PR #2810,
  GPL-3.0), the pipeline part only; the same commit's AMD, Wave32 and water work left out.
  Shiraz's NVIDIA-only sun-tile guard is unchanged.
- **The 1.9.4 VRAM trim is gone.** A 1.9.4 log showed it let go of no texture copies in a whole
  session while the card sat 1 to 49 percent over its budget, yet it walked every title texture
  under the texture table's lock up to four times a second and put a lock on every texture use.
  Textures are back on 1.9.3's lock-free path and `SHIRAZ_VRAM_TRIM` no longer does anything.
- **Card heaps for small cards.** Streamed geometry chunks get heaps of their own instead of
  holding the frame's buffer heaps, buffer heaps on cards under 10 GiB are 32 MiB, and the paged
  budget can shrink back past its target even while it refuses to grow. Ported from VODKA 0.7.7
  (skuza-oss/vodka 7132b81e6, #3521, GPL-3.0); its 0.5 s geometry unmap and texture compaction
  past budget were left out (more moving while driving).
- **Distant window lights.** After the distant-window light culling pass runs, the card now
  finishes its writes before later work reads its list of lit windows, so that list is never read
  half written. From LarpCity v1.4-rc.2 (larpcity/larp e06dad522, #142,
  GPL-3.0-or-later).
- **Nothing from Darner v2026.12.16.03.** Its achievements were left out: a full, accurate port
  needs its pause-menu entries and full-screen page, which patch the title's menus in memory. Its
  startup screen (it picks between Darner's save profiles, which Shiraz does not have), Xbox and
  PlayStation themes, Export/Import controls and F4 frame counter key were left out too.
- **Checked and already in Shiraz:** LarpCity #141 (texture creation waits), #162 (zero card
  budget), #132 (Wave32 split counters), #6576 (culling passes never skipped) and #139 (upload
  staging kept out of card memory). **Left out:** VODKA 0.7.7's RDNA work, CPU-side DirectStorage
  grouping, ray tracing and AMD changes, copy slabs, the 8 GiB disk store (more writes to the
  hard disk), launcher changes; LarpCity's DLSS, ray reconstruction, frame generation, FSR,
  sharpening and RT work, commit-pressure memory (#123), damaged shader replacement (#163) and
  the texture LOD bias (#186, changes the picture). VODKA 0.7.7's shader-pack hash warning does
  not apply: Shiraz's launcher checks shader packs by file name.

## 1.9.4 — Shiraz 1.9.4: frees card memory from textures nobody has looked at for a while

Lighting, the focus fix (placed alias layout) and the 1.9.2 gun preview change are as they were.
No DLSS 5, nothing RTX-only.

- **Less card memory held by textures out of view.** When the card's memory runs short, the copies
  on the card of title textures that no frame has used for a while are let go, oldest first, and
  made again from the game's own memory the next time something draws them. How long "a while"
  is depends on how full the card is: five minutes when there is room, down to two seconds (and
  60 frames) once the card is over its budget, as a GTX 1650 laptop is most of the time in the city.
  Only textures the game fills itself and that can be filled again whole are touched: render
  targets, depth, textures the PC side wrote, the alias pool (so the focus fix) and anything a
  list, a view slot or an upload still holds are never let go. A texture that comes back is kept
  for at least a minute, and the waits grow (up to eight times) when what is let go keeps coming
  back, so a camera turning back and forth does not churn. The log says "VRAM trim: tier ..."
  every 30 seconds while it works, with what it let go and what came back.
  `SHIRAZ_VRAM_TRIM=0` turns it off. Ported from the VRAM trim in Kelvaroq 0.3.1-test.46
  (https://github.com/fablinoo/kelvaroq, GPL-3.0-or-later, the Kelvaroq contributors); its buffer
  and mip heap parts rest on pieces Shiraz does not have and were left out.
- **Not taken from Kelvaroq:** DLSS frame generation x3/x4, Anti-Lag 2, XeLL and its 8 GB card
  presets (none useful on a 1650). Its band drop, CAS sharpening and anisotropic filtering were
  already in Shiraz.

## 1.9.3 — Shiraz 1.9.3: Darner v2026.12.16.01 fixes for long play and water

Ported from Darner v2026.12.16.01 (git.gtahub.st/TrustNo1/Darner, GPL-3.0-or-later). Lighting,
the focus fix and the 1.9.2 gun preview change are as they were. No DLSS 5, nothing RTX-only.

- **Crash after long play in busy scenes.** When the title's 48-byte graphics record pool runs
  out, its rebuild wrote the new record at address 0. Now the rebuild waits until a record is
  freed and tries again on a later call; the log says "graphics records: the title's 48-byte
  record pool is empty ..." when it happens. Darner PR #1132 by GCSC666, after a mitigation by
  LinkoArts and Jaxe (larp issue #6419). Always on.
- **Shore water tiles.** The water transmission shader (`6871d6e4b3ac9a10`) skips sums that are
  not numbers, keeps its slice writes inside the volume and lets only the lanes that march vote
  for the extremes, so a bad value can no longer spread over a tile at the shore. GCSC666's
  Water Test W1 in Darner, with safeguards by GIMZZY from funk-larp v1.5.2 (GPL-3.0-or-later).
  The one water shader is rebuilt; nothing else.
- **Less CPU taken from the game.** The D3D12 runtime's background compile threads ("D3D
  Background Thread") run at idle priority while you play, so they only use processors the game
  leaves free. Their work still gets done, a little later. The log's "LARP_D3D_BG_IDLE" lines say
  how many were found. `LARP_D3D_BG_IDLE=0` leaves them as before. Not during Prepare Shaders.
  From Darner's `bgidle`.
- **Checked and not needed:** the thick 3D texture slab layout, the sky blocks fix with Dark
  screen edges off, the faster watched-range lookups and safe ReBAR (used only where the card
  offers it) were already in Shiraz. Left out: DLSS 5 on HDR10, ray tracing on 8 GB cards, F1
  panel and text size, flight stick fixes, and the work-ahead worker threads (larger changes,
  kept for a later version).

## 1.9.2 — Shiraz 1.9.2: a first try at the blurred Ammu-Nation gun preview

- **Ammu-Nation gun preview (best guess, untested in game).** The gun shows as a dark, blurred
  shape inside the dimmed menu backdrop. On 1.6 it was only partly blurred, in hard-edged blocks;
  since 1.8.1 (placed alias-pool layout, the focus fix) it is blurred all over. The placed layout
  kept each overlap between two pooled textures within the bytes they share on the console, but
  put the overlap at the lowest free place, not where the console has it: a texture that sits in
  the middle of a larger one on the console was laid over the larger one's start, over what the
  title keeps there. The tiled layout of 1.6 kept each console page's place, which fits the
  partial blur back then. Now an overlap is allowed only where the two share their console bytes
  (scaled to the PC's sizes), and a texture is first tried where the console puts it beside its
  partner. The common-byte limit and the focus fix stay; lighting is unchanged. Graphics memory
  for the pool may grow a little where a texture can't be lined up and gets room of its own (the
  log's "alias pool: ... laid out" line shows it; 1.9.0 held 1194 MB). `SHIRAZ_ALIAS_CONSOLE_PLACE=0`
  gives the 1.9.1 layout back. With the launcher's "Sharper focus slow-motion" off (tiled layout)
  nothing changes. Runtime only, no shader rebuild.

## 1.9.1 — Shiraz 1.9.1: HUD placement moves only the stats

- **HUD placement no longer nudges other text.** With HUD placement on and the F9 counter showing,
  other HUD text could jump along with the top-left stats. Two causes in the VODKA PR #3337 code:
  the stats icon's learned place was keyed by screen corner only, so a text draw at the same spot
  in any other widget of that corner (the feed and help text near the radar) moved too; and the
  draws after the last stats row, up to the next widget, moved with it. The place is now keyed by
  the widget's position, and a draw whose own transform sits in the right or bottom half of the
  screen stays put. Runtime only, no shader rebuild.

## 1.9.0 — Shiraz 1.9: faster streaming from a hard disk, and a card-memory choice for focus

- **Sharper focus slow-motion (new launcher toggle, on by default).** The 1.8.1 focus fix keeps
  the alias heaps in the placed layout, which costs about 680 MB of graphics memory (1.8.1 log:
  1194 MB against 514 MB). On a 4 GB card that runs 1 to 2 GB over its budget while driving, those
  680 MB matter, so the choice is now yours: off sets `LARP_ALIAS_TILED=1` (fewer card-memory
  pauses, but the focus slow-motion can show blocks again). Runtime only, no shader rebuild. A
  `LARP_ALIAS_TILED` left by `setx` is now cleared; the launcher's toggle wins.

- **HUD placement (F10 > Picture, off by default).** With the F9 counter showing, the top-left
  stats (health, armour, stamina) can move below or beside it instead of being covered. Choices:
  off, dynamic screen edges down or right, or by F9 size (FPS 1 down/FPS 2 right, or the other way
  round). Ported from VODKA pull request #3337 by QuickWick1 ("Wicked-DynamicHUD", GPL-3.0),
  taken from the pull request's source; Shiraz adds the "off" choice and starts there. Off costs
  nothing; on, it looks at HUD draws only while the F9 panel shows.
- **The launcher no longer minimizes when the game starts.** "Minimize Launcher While Playing"
  (Game tab) is now off by default and starts off for everyone on 1.9, since the old setting was
  on by default; turn it on to get the old behaviour back.
- **Streaming on a hard disk.** In a 1.8.3 session with the game on a laptop hard disk, the
  title kept 1,300 to 4,000 streaming reads waiting at once, and single reads waited 4 to 24 s
  for a worker (the "streaming reads" line); only two to four reads were in flight, so the
  disk had little to order. Shiraz now asks Windows once, at the first archive the title opens,
  whether that drive has a seek penalty (a hard disk). If it does, up to four more helper workers
  take reads while reads are waiting, so up to eight are in flight. They run below normal
  priority like the other helpers, stay within the installed memory's worker cap (four more on a
  6-core/12-thread PC with 32 GB, two with 24 GB, none with 16 GB), and stay parked on an SSD.
  The log says what it found ("dstorage: the drive of the game's archives"). Idea from
  clancy-larp's six DirectStorage workers on small processors with 24 GB or more (a62a0092b,
  GPL-3.0); the code is Shiraz's own. Testers: `LARP_HARD_DISK_READS=0` turns it off,
  `LARP_DSTORAGE_WORKERS` still sets every count by hand. Builds and checks run on GitHub's
  Windows runner; not run on a hard disk or a GTX 1650 yet, so how much faster loading gets is
  not measured.

## 1.8.3 — Shiraz 1.8.3: the brightness slider no longer stops the game at start

- **The game stopped at its first frame with the brightness slider set** (any value but 0, e.g.
  +0.25 EV): "a host command list did not close (The parameter is incorrect)", then a GPU failure
  (0x887A0005). The slider's pass leaves the picture as a render target, and the present then
  asked for a change from render target to render target before drawing the interface over it,
  which D3D12 refuses. The present now asks for a state change only when the state differs. This
  bug was in the present since the slider came in (1.2.0); it showed whenever the slider was on
  and the interface was drawn. Builds and checks run on GitHub's Windows runner; not run on a
  GTX 1650 yet.

- **A log line for slow loading.** Every 30 seconds the log now says how many of the title's
  streaming reads finished, how many MB they brought in, the most that waited at once and the
  longest one waited for a worker ("streaming reads: ..."). The 1.8.1 and 1.8.2 logs had nothing
  that shows what an interior (Yasmani's office takes about a minute) or a fast drive waits on;
  with this line the next log can tell reads that fall behind from the card or the pipelines.
  Nothing else changes.

- **Loading reads the game's archives through Windows' file cache.** The game opens its archives
  with Windows' file cache turned off and, while loading, reads them in tens of thousands of small
  pieces, each of which then waits for the drive. Shiraz now opens read-only game files with the
  cache on, so Windows reads ahead and keeps recently read parts in RAM (useful with 32 GB). The
  bytes read are the same; files opened for writing keep their settings. Ported from Darner
  (TrustNo1, GPL-3.0, PR #928, originally by aidanthehorrible), whose author measured the time
  from start to the first world frame falling from 129–139 s to 47–48 s on a SATA SSD. Not
  measured on a GTX 1650 laptop yet. `LARP_FILE_BUFFERED=0` turns it off for testing; the log
  names the first file opened with each set of flags and sums up read bursts ("title ReadFile").

## 1.8.2 — Shiraz 1.8.2: textures stop going round on the card, VODKA 0.7.6's driving and pacing fixes

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 yet.

- **Textures moved on the card for nothing.** The full 1.8.0 log (80 minutes in the city) shows
  Shiraz moving textures from one card memory heap to another to free whole heaps: 9.1 GB moved,
  about 150 MB a minute, while those heaps stayed at about 200 MB in all and the card stayed 1.3
  to 1.7 GB over its 3.3 GB. Each move is a copy on the graphics card, and the minutes with the
  most moving had about 3.5 times the pauses of the quiet ones (2.5 a minute against 8.8; that
  is a correlation, driving into new streets also raises both). Now, after each 64 MB moved, the
  heaps must have shrunk by at least one heap; if not, moving rests 30 seconds, then 1, 2, 4 and
  at most 8 minutes while it keeps freeing nothing, and starts over once it frees one.
  `SHIRAZ_COMPACT_BACKOFF=0` moves as 1.8.1 did. Not tested on a GTX 1650.

- **VODKA 0.7.6** (skuza-oss/vodka, GPL-3.0). Taken from it:
  - Driving texture streaming stalls (19c68e65a): texture streaming no longer starved by the
    pipeline, translation and lighting threads; the thread making a pipeline a draw waits on
    runs above normal priority while it does (Shiraz's 1-second wait cap from 1.8.1 stays).
  - The NVIDIA driver's shader cache is mapped at startup (a40d8cf88), so the first new pipeline
    in the world no longer waits 4 to 12 seconds on it. No shader rebuild.
  - CPU preparation and frame pacing (3f1f5ef0b): logging written by a background thread, faster
    GPU texture detiling, uploads sent together, lighter descriptor and draw preparation.
  - Audio threads on the fastest cores and out of Windows' power saving (db5079b1e), which may
    help the cutscene audio drifting; not checked.
  - Descriptor fixes against a placeholder being kept as the real view (b3fd72215), and the thin
    stream yield off by default as VODKA measured it better off (bf7b00e3f).
  Left out: DLSS and Ray Reconstruction changes, Frame Warp, VODKA's launcher (fit bar, badges,
  installer), the F10 menu split, HDR sliders, Perf Alerts, Series S upscaler default, ultrawide,
  the sun-tile change for AMD and Intel (NVIDIA untouched), and the split-lighting change
  (6fe66cacc), kept out so lighting stays exactly as it is.

## 1.8.1 — Shiraz 1.8.1: no 18-second race freezes, focus slow-motion blocks (second try), updates work the first time

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 yet.

- **Race checkpoint freeze.** The 1.8.0 race log froze once for 18 seconds (02:46:47), more than a
  third of all its pause time: a draw waited for a pipeline no earlier run had made while the
  NVIDIA driver took 11 to 18 seconds over each of five new ones, and the PC's free memory fell
  from about 9.5 GB to 1.1 GB as it did. In the world, a draw now waits at most 1 second for a
  pipeline that is not carried from frame to frame, and all such waits in one frame share that
  second; after that the draw is left out until the pipeline is made (a missing effect for those
  seconds, not a frozen game), and later frames do not wait for it again. Loading screens, quick
  start's hold, work carried from frame to frame (hair, sky and light caches) and Benchmark mode
  still wait however long. `SHIRAZ_LATE_PIPELINE_WAIT_MS` sets the wait (50 to 60000; `0` waits
  however long, as in 1.8.0). Not tested on a GTX 1650. The race log's other pauses (about 25 of
  250 to 700 ms) are not fixed here: most are the graphics card waiting while its memory ran
  1.1 to 1.5 GB over its 3.3 GB, which Windows then keeps in shared system RAM, and list threads
  waiting on that. Cutscene audio drifting is most likely these pauses (the sound plays on while
  frames stop); not checked separately.

- **Focus slow-motion (L2+R2) blocks, second try.** 1.8.0's fix never came into play: its log line
  ("kept apart textures that share a console page but no bytes") is missing from the 1.8.0 focus
  log, so no texture pair matched it. The blocks in the 1.8.0 screenshots are 128 by 128 pixels,
  which is one 64 KB tile of a 4-byte texture: the size of a tile in VODKA's tiled layout of the
  shared render-target memory. That layout puts textures over one of the console's memory pages on
  the same tile, the whole tile, however few bytes they share there, so a texture loses the bytes
  the console keeps for it outside the shared ones (the class of bug LarpCity fixed in its own
  layout, larpcity/larp#1816, GPL-3.0). Shiraz now uses LarpCity's placed layout, which keeps that
  limit, on every card; it is the layout AMD cards already used. `LARP_ALIAS_TILED=1` brings the
  tiled layout back. This is the leading cause from the screenshots and the code, not a confirmed
  one: the next focus screenshot and log will tell. The card memory it takes is not measured yet
  (VODKA's notes put it about level with the tiled layout); the log line "alias pool: ... laid out
  on the host" shows it. No shader rebuild.

- **Updating could take several tries.** When an update replaces the running launcher, the old one
  is kept as `vodka-launcher.exe.old` until the new launcher starts and deletes it. The new launcher
  tried that once, straight away, while the old one was often still closing; the file stayed, and
  the next update stopped with "A launcher backup already exists". The new launcher now keeps
  trying for about 15 seconds in the background, and an update that still finds that file (and it
  is Shiraz's own launcher) removes it or moves it aside instead of stopping. Which failure the 1.8
  update actually hit is not known: there was no error text in the report. A dropped or stalled
  download is now tried again (3 tries in all, checksum checked each time).
- **No previous version left behind.** After an update lands, the copies of the old release's
  files are deleted straight away; any that a program still held open are deleted at a later
  start, along with backup folders older updates left in Shiraz's folder (`.vodka-restore-…`,
  `.vodka-undo-…`). Settings, saves, shader and pipeline caches, logs and mods are never touched.
  A folder an update kept because it could not put every file back is marked
  `KEEP-THIS-BACKUP.txt` and left alone. The update's own temporary folders are now named
  `.shiraz-…`.
- **Correction to 1.8.0's notes.** The 1.7.3 drive log's "12% of windows" covered only its first
  minutes. Over the whole session (about 100 minutes in the world) it was about 50%, close to
  1.7.1's 51%, and it got worse the longer the game ran.

## 1.8.0 — Shiraz 1.8: focus slow-motion blocks, streaming while driving, pick the monitor

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 or with
two monitors yet.

- **Focus slow-motion (L2+R2) blocks, from scratch.** The blocks of green and of other surfaces
  over the slowed picture look like two of the title's screen buffers sharing card memory that the
  title keeps apart. In the tiled alias pool (NVIDIA), buffers that sit side by side in one console
  page, with no byte in common, were put on the same host tile; each host copy fills its whole
  tile, so they wrote over each other. Such pairs now get tiles of their own (the log counts them:
  "kept apart textures that share a console page but no bytes"). This costs some card memory; how
  much is not measured yet. `SHIRAZ_ALIAS_DISJOINT=0` turns it off. Not confirmed on a 1650: the
  next focus log and screenshot will show whether the blocks are gone. No upstream (VODKA,
  LarpCity, Darner, MiniXS, clancy-larp, funk-larp) has a fix for this to port.
- **Streaming while driving.** The 1.7.3 drive log had far fewer long frames than 1.7 (a frame
  over 150 ms in 12% of 5-second windows, against 55%), and no card waits in them; the time went
  in the game's own threads, and the card stayed 0.7–1.0 GB over Windows's memory budget. On PCs
  with 12 logical CPUs or fewer, the title's threads and the render workers run at ABOVE_NORMAL
  while the texture streaming workers stayed at NORMAL, so streaming waited behind them. The
  streaming workers now run at ABOVE_NORMAL too, and are not slowed by Windows power throttling.
  `SHIRAZ_STREAM_PRIORITY=0` turns it off; PCs with more than 12 logical CPUs are unchanged.
  Untested on the 1650: it may cost some frame rate where streaming is busy. VODKA 0.7.6, which
  is said to fix the same starving, is not published yet (VODKA's newest is 0.7.5).
- **Map menu and first start after an update:** the shader list is tied to the exact
  `vodka.exe`, so every update starts with an empty list and the first start builds it again (the
  1.7.3 log: about 6 minutes to the world the first time, about 1 minute once the list was saved).
  Not changed in this version: keying the list by the shader sources instead (as LarpCity #5928
  and funk-larp d84cc6ed do) is a bigger change, left for a later version.
- **funk-larp** (funkyraptorzz/funk-larp, GPL-3.0) is now in UPSTREAMS.md. Nothing ported from it
  in this version (see there).

### Pick the monitor the game opens on

- **New launcher setting: Settings → Graphics → Monitor.** It lists the monitors Windows reports
  (for example "Display 2 · 2560×1440"). The game opens on the one you pick, and with Display mode
  on Borderless (the default) it fills that monitor. **Main monitor** (the default) opens where
  Windows puts new windows, as before. If the picked monitor is not connected, the game opens on
  the main monitor and the log says so.
- **Fullscreen by default:** the game already starts in borderless fullscreen unless Display mode
  is Windowed; Alt+Enter still switches. Exclusive fullscreen is not offered: the D3D12 path keeps
  the swap chain out of it on purpose.
- Resolution **Auto** still follows the main monitor's size. On a second monitor of another shape,
  pick that monitor's resolution, or the picture keeps black bars.
- Benchmark mode, the lighting and the shader cache are unchanged (the monitor is not part of the
  cache key, so nothing is rebuilt).

## 1.7.3 — Shiraz 1.7.3: more free RAM while driving

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 yet.

- **Use spare RAM keeps 1 GB each again, on every PC.** 1.6.1 to 1.7.2 kept 2 GB of streamed
  pages and 2 GB of decoded data on PCs with 30 GB of RAM or more. Since 1.7.0 Prepare Shaders
  holds every pipeline in memory, and a 1.7.1 log from a 32 GB laptop had only 0.3 to 0.9 GB of
  RAM free while driving in the chapter 3 city. These 2 GB go back to Windows. Untested: whether
  the hitches with no card wait behind them (about a quarter of that run's) get fewer.
- Not changed, and seen in that log too: five compute shaders still do not translate (the same
  ones in VODKA and the other forks), and one indirect draw signature is still dropped. Most
  long frames there waited on the card, which 1.7.2's memory change is aimed at.

## 1.7.2 — Shiraz 1.7.2: the old Xbox vibration by default, Accurate Xbox Vibration as a setting, Benchmark mode never forces a present

Builds and checks run on GitHub's Windows runner; none of it has been run on a pad yet.

- **Xbox vibration is back to how it was before 1.7.0 by default:** the game's own rumble in the
  two grip motors, through XInput. Darner's trigger rumble and car feedback are now a launcher
  setting, **Controls → Xbox Controller → Accurate Xbox Vibration**, off by default. 1.7.0's saved
  "Xbox Trigger Rumble: on" is not carried over. Running `vodka.exe` without the launcher also
  keeps it off unless `LARP_IMPULSE_TRIGGERS=1`.
- **Accurate Xbox Vibration no longer reads the game's Vibration strength** for the car feedback;
  1.7.1's softer curve, ramps and quieter braking and drift stay. The launcher's Trigger Rumble
  Strength still sets the trigger motors.
- Pads without trigger motors (some PowerA wired pads) feel only the grip motors either way.
- **Benchmark mode, G3:** a present now waits for held GPU work by its own fences and memory
  values with no time limit, and nothing is forced at a present (1.7.1 forced it after 1 second).
  While a present waits, a "G3 watchdog" warning goes to the log every 5 seconds.
  `SHIRAZ_BENCH_SETTLE_MS` still sets a limit for a run that would rather go on, and each present
  forced at it counts against G3. Untested: if the game's own frame pacing ever needs the forced
  release, a present can wait for good, and the watchdog lines are where that shows.
- **Driving stalls on 4 GB cards (first step):** in the 1.7 log from a GTX 1650 the game used
  about 5.6 GB of card memory against a 3.3 GB budget in the chapter 3 city, and most long frames
  were the game waiting for the card (a median of 170 ms) while Windows moved memory to and from
  the PC. Copies of the game's buffer objects, which the card only reads, were made on the card
  whatever its use and reached about 1.2 GB. They now go to the PC's memory once the card is past
  Shiraz's room for copies, the same rule other copies already followed. The card memory summary
  in the log now splits the Copies pool by kind, so the next log shows what is left. Untested on
  the 1650: reading those copies over the bus may cost some fps where the card had room before.
- **Benchmark mode stays apart from normal play:** tests now check that with `SHIRAZ_BENCHMARK`
  unset or `0`, loops keep their limit and a present runs as in 1.7.1 without the G3 wait.
- **Card memory figures:** the F9 panel's VRAM row now shows the use against the card's real
  size ("used 2.9 of 4 GB" on a GTX 1650, which Windows reports as about 3.9 GB), and two rows
  under it say what the lower figures are: **Windows budget** (about 3.3 GB on a 4 GB laptop
  card: the share of the card Windows gives the game while the desktop and other programs keep the
  rest; past it Windows moves memory to the PC's and frames stall) and **Shiraz target** (about
  3.1 GB, where Shiraz starts freeing memory). The launcher's GPU line says 4 GiB too. Only the
  figures shown changed; how much memory the game uses did not.
- README: **Benchmarking from source**, for testers who build Shiraz themselves or use another
  launcher (`SHIRAZ_BENCHMARK=1` on `vodka.exe`, a PowerShell example and the `setx` route).
- Darner: its newest rumble change on its GitHub mirror (tyr0nsur/darner) is already in Shiraz;
  the original host (git.gtahub.st) could not be reached from the build machine.

## 1.7.1 — Shiraz 1.7.1: Benchmark mode for testers, hardware ray tracing setting, gentler Xbox trigger rumble

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 or on a
DXR card yet. Normal play keeps 1.7.0's defaults and lighting.

- **Benchmark mode** (launcher, Advanced; off by default): for testers who send runs to
  Activity.wtf. It follows the four gates and the frame generation rule:
  - G1: every pipeline, async geometry program and quad variant is waited for; nothing is
    skipped while it builds, and Quick start is off.
  - G2: hardware ray tracing stays on and unbuilt acceleration structures are not dropped (AMD
    too). A card without DXR 1.1 cannot pass G2; the log says so at launch and in each receipt.
  - G3: present waits for held queue work to settle (a watchdog of 1 second per present,
    `SHIRAZ_BENCH_SETTLE_MS`), and every forced release is counted and logged.
  - G4: translated shader loops have no iteration cap, mesh dispatches keep y and z, and indirect
    mesh dispatches run through ExecuteIndirect instead of being dropped.
  - Frame generation is off, so frame counts are real frames.
  - The log gets a "Shiraz benchmark receipt" line at the first frame and every 15 seconds, with
    PASS or FAIL for each gate and the counters behind it.
  - Untested assumptions: mesh y and z run as one line of groups, and the indirect mesh record is
    three dwords. With no loop caps a shader can hang the card (the caps were added after a hang in
    the opening cutscene). G3 is a bounded wait before the old release, not a fully queued present.
  - Turning it on or off rebuilds the shaders once. Loads and plays slower.
  - Tester steps: cold boot, the opening cutscene and a short walk, then send the receipt lines
    from the log.
- **Hardware ray tracing** (launcher, Advanced; on by default): turning it off uses Shiraz's
  no-RT lighting on any card. On cards without DXR 1.1, like the GTX 1650, it is greyed out with
  the reason and the no-RT lighting is used as before. No pop-ups.
- **Xbox trigger rumble, gentler and smoother** (Shiraz's own tuning, untested on a pad):
  - levels follow a softer curve, so low and medium rumble is lighter and full rumble stays full;
  - motors ramp up fast and fade out slower instead of jumping every 12 ms, and the pad is only
    written when a level changes;
  - the in-game Vibration strength now scales the car feedback, not only the title's own rumble;
  - light braking no longer hums, the constant low buzz is lower, and ordinary fast corners no
    longer count as drifts.
  - Darner's newest rumble work (its mirror, checked today) is already in 1.7.0.

## 1.7.0 — Shiraz 1.7.0: everything from 1.6.3 and 1.6.4, Neural frame generation removed, VODKA 0.7.4

1.6.3 and 1.6.4 were never published on their own; 1.7.0 carries both.

### From 1.6.4

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 yet.
VODKA says 0.7.4 needs no shader rebuild coming from its 0.7.2 or 0.7.3, which is what 1.6.3 has.

- **Neural frame generation removed:** Open-Frame-Gen's neural generator hung a GTX 1650 at 2x
  and 3x. Its code, its 176 KB model and its licence file are gone from
  Shiraz. A saved `frame_generator = neural` is read as optical flow.
- **VODKA 0.7.5** only adds a one-click installer for Reflex 2 Frame Warp's runtime (RTX only), so
  nothing of it is ported.
- **VODKA 0.7.4's game-side changes** (skuza-oss/vodka v0.7.3..v0.7.4, GPL-3.0): faster draw and
  command recording, render-phase scheduling for 6- and 8-core CPUs, smoother streaming and audio
  (mixer timer fallback, 8-core crackle fix), scoped copy barriers, the descriptor spin yield, the
  falling-rain fix, map/View and gym-click input fixes, the View + Menu shortcut for F10, and
  Beer-by-Foxhound's hardening (readmet3xt-lab, GPL-3.0-or-later). `LARP_HEAP_DIRECT` stays off
  unless set by hand.
- **Rendering threads: Auto** (launcher, Settings): Auto lets the game pick from your CPU, 6 on a
  6-core/12-thread CPU like the i7-10750H instead of 8, so the recording threads don't crowd the
  cores. New installs start on Auto. A saved 5 to 8 stays as it is; pick Auto to try it.
- **Rain Fix (Experimental)** (launcher, Game; off by default): brings back falling rain in free
  roam on build 1.0.2.1. F10 has a live override that follows the launcher unless set.
- **Saving settings retries a locked file:** when something (often a virus scanner) holds
  settings.ini or bindings.ini for a moment, saving now tries again for about half a second
  instead of failing at once (from Beer-by-Foxhound 7cfbd14, GPL-3.0-or-later). This may be behind
  the "couldn't save" pop-ups; not confirmed.
- **Left out:** DLSS 5 neural rendering, Reflex 2 Frame Warp's settings (RTX only), the DLSS 5
  25% preset and workstation RTX support, VODKA's Japanese launcher text (Shiraz's launcher text
  differs, so it needs its own translation), and VODKA's launcher updater and Linux changes.

### From 1.6.3

Builds and checks run on GitHub's Windows runner; none of it has been run on a GTX 1650 yet.

- **Neural frame generation held back:** on a GTX 1650 the neural generator (Open-Frame-Gen)
  hung the GPU twice in a row (DXGI_ERROR_DEVICE_HUNG about 11 s after it started, at 2x and at
  3x); DittoSR 2x in between ran fine. The launcher no longer offers Neural, and a saved `neural`
  runs as optical flow (the log says so once). The cause is not known yet.
- **Xbox trigger rumble** (from Darner, TrustNo1, GPL-3.0; `impulse.rs` at 58987f79 with
  04f7b76b's drift fix): XInput has no trigger motors, so the trigger rumble the game asks for was
  dropped on Xbox One and Series pads. With exactly one Xbox pad connected (USB or the Xbox wireless
  adapter; Bluetooth may not expose the trigger motors), all four motors now go out through
  Windows.Gaming.Input: the game's own trigger rumble, plus car feedback read from the game once per
  script update (left trigger: braking hum and ABS pulses; right trigger: wheel spin, drifts above
  about 29 km/h, upshifts and a damaged engine; both: crashes and landings). Launcher, Controls >
  Xbox Controller: on/off, strength (100/75/50/25%), car feedback on/off and a switch for each case.
  The in-game vibration strength at 0 still mutes it. Untested on real hardware here; it changes
  nothing for keyboard, DualSense, or more than one pad.

- **Prepare Shaders builds the game's own pipelines:** Full checked one test pipeline per shader
  (26,184 in a 1.6.1 log), never the pipelines the game itself makes (about 97,000 in the same
  log), so the game still compiled almost all of them while you played. After translating, Prepare
  now builds every pipeline the game listed in earlier runs (Balanced: those it drew), one blob
  each. One already on disk is skipped before the driver sees it, and nothing is removed, so a
  second Prepare, or one stopped and started again, carries on where it was. On a first install
  the list is empty: play once, then Prepare again. The launcher shows its own count
  ("game pipelines").
- **Stop keeps what the game compiled:** Stop used to end the game at once, losing the pipelines
  compiled since the last save of the list and the blobs still waiting to be written. Stop now
  asks the game to save them (and lets game saves in progress finish), waits up to 10 s for it to
  say it is done, then ends it as before. A second Stop, or closing the launcher, still ends it at
  once. The list of the game's pipelines is also saved every 5 s instead of every 20 s, so a crash
  loses less.
- **Console levels:** each line in the launcher's console is labelled and coloured by its own
  level (INFO, WARN, ERR, DBG), not by the stream it came on; INFO lines no longer show as ERR.
  Copy log uses the same labels.
- **Quieter logs:** the "no hardware ray tracing" notes on cards without it (GTX 1650) are INFO
  instead of WARN; a draw waiting on a pipeline is said once per pipeline and frame; no thread
  stack dump while the game is only waiting for shaders to compile; the "shaders touched pages
  that had no copy" warning is said once at WARN and then at DEBUG (each is put right the frame it
  is said).
- **More streaming room on 4 GB cards:** with Stream Budget left on Default, a card with under
  6 GB of its own memory now gets half of its budget for the game's streaming categories instead of
  a third (about 1672 MB on a GTX 1650, up from 1114 MB; the largest category goes from 288 MB to
  about 433 MB of the console's 1029 MB). 1.6.1 runs on a GTX 1650 at the old default had cars
  vanishing while driving and a motorbike with no rider until it was stopped. The card's own
  budget is still kept by the streaming pressure, which thins far textures first. Untested on a
  GTX 1650; Stream Budget in the launcher still overrides it.
- **VODKA 0.7.3's game-side changes** (skuza-oss/vodka v0.7.3, GPL-3.0): the NVIDIA sun-tile
  guard (the two sun-tile compute shaders run without promoted bindings on NVIDIA cards, VODKA's fix
  for 0.7.2's dark 16x16 shadow tiles; those two compile once), 2x faster BCPack texture
  decompression (fast-bcpack 0.2.0, MIT OR Apache-2.0, same cache keys), the GPU detile scratch
  pool with VRAM-aware caps, extra DirectStorage overflow workers on 12-thread CPUs, background
  mip compaction, demand-driven list translator priority, 6 recording threads on 6-core/12-thread
  CPUs, XMA audio buffer and mixer fixes, descriptor and barrier fixes, and stricter checks on
  `shader-replace/` files. VODKA says the shader cache from 0.7.2 is kept. Left out: DLSS 5 Neural
  Rendering (no DLSS in Shiraz), VODKA's launcher, updater and Linux changes. Shiraz 1.6.2 keeps
  0.7.2's paired-lane shadow routes off by default; that stays as it is.

## 1.6.2 — Shiraz 1.6.2: vodka 0.7.2, on-screen shaders first, F3 hides the compiling panel

It builds and passes its checks on GitHub's Windows runner; none of it has been run on a GTX 1650
yet. The VODKA 0.7.2 part rebuilds the shader cache once; Prepare Shaders can rebuild it before you play.

- **On-screen shaders first, side by side:** 1.6.1's logs showed the world's first frame stuck for
  about 5 minutes on shaders built one after another: the game waited for one, and only asked for
  the next once that one was done, while most workers sat idle. Now, when the game binds a shader
  while it sets up a frame, Shiraz queues it straight away among the shaders the game is waiting
  for, in the order the frame uses them, so the rest of that frame's shaders build while the game
  waits for the first. While the game waits, every steady worker (not only 2 or 3) takes those
  shaders, if at least 4 GB of RAM is free. Shiraz cannot tell which shaders belong to the room you
  are in; it builds first what the frame being drawn uses. Like the shaders a draw already waits
  for, these skip the "Shader compiles at once" limit. Launcher: **Build on-screen shaders first**
  (Shiraz settings, on by default; `SHIRAZ_ASK_EARLY`).
- **"Settings for your VRAM" stays OK once applied:** at every launch PC Setup checked your
  settings before settings.ini was read, so it saw Texture Detail as Full and asked again for
  Series S and Texture Detail −2 levels, even when they were already set. It now checks
  again once settings.ini is read or Texture Detail changes.
- **Compiling pipelines panel:** the "YOU CAN PLAY NOW" lines no longer stay on screen once you
  are in the world (in 1.6.1 they stayed with quick start, as the count ran). **F3** now hides or
  shows the panel; shaders keep building either way. F3 is only taken while the panel is up (or
  hidden by F3 with shaders still queued), so an F3 you bound to a game action works again once
  building is done. The launcher's **Hide compilation progress** still hides it from the start.
- **UPSTREAMS.md:** the projects Shiraz checks before each release (VODKA, Darner, MiniXS,
  LarpCity, LarpCity Neo, clancy-larp), with their licences and what was last looked at.
- **VODKA 0.7.2's game-side changes** (skuza-oss/vodka, GPL-3.0): direct shader bindings with
  pooled buffers (less video memory for bindings), barrier and shader speedups, ray-tracing and
  memory fixes, and faster clean-up when video memory runs over. Shiraz keeps its galaxy fix,
  quick start, its 1.5 lighting, its own launcher and folders. DLSS 5 neural rendering is left out
  entirely, code and settings (RTX only). VODKA's redesigned launcher is not brought in. Shaders
  rebuild once.
- **0.7.2's paired-lane shadow routes are off:** VODKA's maintainer reported dark rectangular
  blocks in shadows on 0.7.2, with "RT Local Shadows Low" as a workaround and a fix due in 0.7.3.
  The 0.7.2 change to shadows is a set of new paired-lane routes (adapted from
  nerofrizzy/Whiskey v0.1.1) for the sun's tiled cascade shadows and the RT local shadow tile
  classifier, which runs at RT Local Shadows Medium and up. Shiraz leaves them off, so those
  shadow programs are built the way 1.6.1 built them, along with the register fallback and the
  cascade shadow tweak that came with them. Not yet confirmed as the cause on a real game;
  `LARP_PAIRED_SHADOWS=1` turns them back on for testing.

## 1.6.1 — Shiraz 1.6.1: small updates, quicker world load, faster Prepare Shaders

Shiraz 1.6.1 builds and passes its checks on GitHub's Windows runner. None of it has been run on a
GTX 1650 yet. Nothing in it changes the game's shader cache, so 1.6's shaders are kept, and the
lighting is 1.6's.

- **Quicker world load after quick start:** in 1.6.0 every shader worker (8 on a 6-core laptop)
  kept compiling at full speed until the whole startup queue was made, even after quick start had
  let the world load, so the loading screen fought them for the CPU. Now, once quick start lets
  the world load, background workers drop to the in-world limit (2 on a 6-core CPU, more while the
  CPU has room), and shaders the world draws still go first. A loading screen's own wait still
  uses every worker.
- **Faster Prepare Shaders:** game files are read up to three at a time instead of one (1.6.0's
  log showed 10 to 20 s per file with the shader workers idle). Prepare Shaders also keeps a list
  of what each game file held (`prepare-scan.txt` in the shader cache folder), and on later runs
  passes over files that have not changed and hold no shader it has not already found in that run.
  The first run after updating still reads every file.
- **Prepare Shaders now builds what the game uses:** since 1.6 turned the galaxy eyes fix on, the
  game's shaders are kept under a key that includes the fix, but Prepare Shaders ran without it,
  so everything it built was kept under another key and the game built it all again. Prepare
  Shaders now runs with the same setting as the game. Shaders Prepare Shaders made with 1.6 are
  still kept under the old key and are not used; the next Prepare Shaders run makes them again.
- **Clearer "press Start" message at the menu:** while quick start lets you play, the menu now
  says "YOU CAN PLAY NOW, NO NEED TO WAIT", then to start the game from its menu, and that shaders
  finish in the background.
- **Map, phone and menus get their streaming memory on 4 GB cards:** on cards under 10 GB the
  game's streaming budgets are scaled down to fit the card; the four small ones (menus, map, phone
  and scripts, about 41 MB in all) were cut to about a quarter with them. They now keep their full
  size while the rest is scaled. From Darner (tyr0nsur/darner `abc58a4a`, Khaled Abbas,
  GPL-3.0-or-later).
- **More of a 32 GB PC's RAM:** with Use spare RAM on (the default with 24 GB or more), a PC with
  30 GB or more now keeps up to 2 GB of returned streamed pages and 2 GB of decoded game data in
  memory instead of 1 GB each: up to 2 GB more in use. A 1.6 log from a 32 GB laptop still had
  about 9 GB free at the menu.

- **Small updates (about 19 MB):** each release now also has `shiraz-update-win64.zip`, the
  release without the FSR, XeSS and DittoSR files (about 130 MB of the full zip). The launcher's
  updater takes it when the FSR, XeSS and DittoSR files in your Shiraz folder already match the
  release's, byte for byte, and leaves them in place; otherwise it downloads the full zip as
  before. The same idea as vodka's releases (skuza-oss/vodka, GPL-3.0), whose zip leaves these
  files out. The updater that knows the small zip ships in this release, so updating to 1.6.1 is
  still the full download; updates after it are the small ones.

## 1.6.0 — Shiraz 1.6: vodka 0.7.1, quicker menu, steadier memory on 4 GB cards

Shiraz 1.6 builds and passes its checks on GitHub's Windows runner. None of it has been run on a
GTX 1650 yet.

**Updating from 1.5:** use Update in the launcher. It installs every file of the release and keeps
your saves and shader cache folder.

**Shader cache: rebuilds once.** vodka 0.7.1 changed the shader translator, so the first launch
translates shaders again. Quick start stays on, so you get into the world while it runs.

- **vodka 0.7.1 merged** (skuza-oss/vodka, GPL-3.0). Shiraz 1.5's lighting, exposure and HDR code
  is kept as it was; 0.7.1's lighting changes are not used.
- **Quick start at the menu:** with quick start on, shader workers run below normal priority while
  the game holds at the menu, so the title screen, intro video and audio get the CPU first.
- **4 GB cards:** on cards with under 4.5 GB, Shiraz now places at most 60% of the card memory
  budget as copies (was 80%), leaving more room for textures and fewer long loading stalls.
- **Galaxy eyes fix on by default:** the HDR clamp (from clancy-larp, GPL-3.0) is now on for
  everyone, including configs saved by 1.5. It adds no second rebuild, since 1.6 rebuilds anyway.
  You can turn it off under Galaxy eyes fix in the launcher (that rebuilds shaders once).
- **Cached shaders first:** when every driver compile slot is busy, a pipeline worker puts a
  fresh compile back once and goes on to pipelines already on disk (a few ms each), instead of
  sitting idle. In the 1.5 log workers waited 6,100 s in all for a slot while cached pipelines
  queued behind them.
- **Menu hint:** with quick start on, the shader banner at the menu says you can press Start;
  the rest builds while you play.
- **Hitch log:** frame hitch warnings are logged only for real spikes (twice the usual frame time)
  and not during startup, so the log stays readable.
- **Stop game:** the launcher logs Stop, and if the game is still running 4 seconds later it ends
  it again.
- **Not in 1.6:** Darner's offline store is not ported (Darner has no licence). The intro's green
  squares have no cause in the log yet.

## 1.5.0 — Shiraz 1.5: quick start on, asked-for shaders first, Intel wait fix, new icon

Shiraz 1.5 builds and passes its checks on GitHub's Windows runner. None of it has been run on a
GTX 1650 yet.

**Updating from 1.4:** use Update in the launcher. It installs every file of the release and keeps
your saves and shader cache folder.

**Shader cache: kept.** Nothing here touches the shader translator, so the cache 1.4 built is used
as it is.

- **Quick start is on by default, and starts sooner.** In the 1.4 log from a GTX 1650 the
  30 second quick start timer only began when Start was pressed, so the loading screen sat for
  30 s while about 2,200 shaders were still queued. The timer now counts from when shader building
  began, so by the time you press Start it has usually run out and the world loads after about
  5 s, with the rest of the shaders built while you play (objects can pop in at first). A config
  saved by 1.4 gets quick start turned on once; turned off after that, it stays off.
- **Shaders the game is waiting for skip the queue at the driver.** In the 1.3 log from a GTX 1650
  the world loaded about 0.9 new shaders a second while some 52,000 background ones were queued,
  and the loading screen stayed up after Start. Now a shader that a draw is waiting for starts its
  driver compile at once, past the "Shader compiles at once" cap that background shaders keep.
  The 30 s log line counts them as `asked_for_past_the_cap`. Untested: it may or may not shorten
  that loading screen.
- **Intel wait fix** (on; Settings > Advanced > Shiraz). On Intel CPUs the game's AMD-only wait
  loops (`monitorx`/`mwaitx`) used to stop at every turn to be emulated, tens of thousands of times
  a second. Each loop is now rewritten once, where it first stops, into the same wait the emulation
  did. From LarpCity (larpcity/larp, GPL-3.0, `LARP_PATCH_WAITS`, with its tests). Turning the
  switch off sets `LARP_PATCH_WAITS=0`. Does nothing on AMD CPUs.
- **Also on by default now:** Fine timer, and Use spare RAM on PCs with 24 GB of RAM or more. A config
  saved by Shiraz 1.4 gets these once; turned off after that, they stay off.
- **Wine and neon icon** for the launcher and, new, for vodka.exe, which had none (a blank icon in
  Explorer and the taskbar). Original art.
- Looked at and left out: the movie skip from LarpCity and other forks (DropItLikeItsHot removed it
  from player builds after green TV screens, and the launcher's Skip intro already goes straight
  to the menu), MiniXS's VRAM governor and LarpCity's ownerless views cap (vodka 0.7.0 already has
  its own of each), LarpCity's record-set guard (unverified even upstream) and DropItLikeItsHot's
  cutscene pipeline list (needs data that is not in its repository).

**Moved to 1.6:**

- Background shaders that wait for a driver compile slot may hold up fast loads from the cache
  (seen as `workers_waited_for_driver_slot_ms` up to 117 s per 30 s in the 1.4 log). Not changed yet.
- DropItLikeItsHot's "hold the largest first" memory order.
- Vice City: the move cutscene, roads, cars that disappear while driving, street lights up close,
  performance and lighting.
- A fresh look at galaxy eyes and galaxy glasses.

## 1.4.0 — Shiraz 1.4: every switch in the launcher, faster start, spare RAM

Shiraz 1.4 builds and passes its checks on GitHub's Windows runner. None of it has been run on a
GTX 1650 yet.

**Updating from 1.3:** use Update in the launcher. It installs every file of the release and keeps
your saves and shader cache folder.

**Shader cache: kept.** Nothing here changes the shader translator, so the cache 1.3 built is used
as it is. The one switch that would rebuild it is the galaxy-eyes fix, and only when you turn it on
or off. If you set it with `setx LARP_CLAMP_HDR 1` after 1.3, the launcher starts with the switch
on, so your cache is kept.

- **Every Shiraz switch is in the launcher** (Settings > Advanced > Shiraz), with no `setx`
  commands: shader compiles at once, spare CPU for shaders, command translation threads, spare RAM, wait for world shaders,
  galaxy eyes fix, clear discarded textures, hide "Not responding", submit ahead, fine timer. The
  launcher now owns these variables: a value an old `setx` left behind is replaced by the
  launcher's setting.
- **Faster start into testing: at most 4 new driver shader compiles at once** (Shader compiles at
  once: 2, 4, 8 or No limit; `SHIRAZ_DRIVER_COMPILES`). In the 1.2 and 1.3 logs from a GTX 1650 the
  driver finished pipelines at the same rate with 2 or 8 compiling, each one only taking longer
  (3 to 15 s each, 39 s at worst, with 8 at once). With a cap, each finishes sooner, so the shaders
  the scene is waiting for arrive sooner. Loads from the cache and the game's own urgent compiles
  never wait for the cap. Untested on the 1650: the 30 s log line now shows
  `workers_waited_for_driver_slot_ms`, and "No limit" puts back 1.3's behaviour.
- **Use spare RAM** (off by default, for 24 GB or more): keeps the NVIDIA driver's shader cache in
  memory (no trimming), keeps translated shaders after warmup instead of reloading them from disk,
  keeps 1 GB of returned streamed memory committed and gives decoded game data 1 GB. None of these
  touch either cache key.
- **From mothercore** (github.com/motherforge/mothercore, GPL-3.0, commit a59c696): only an opt-in
  0.5 ms timer (Fine timer, off by default). Mothercore does not launch on a GTX 1650 laptop, so
  nothing from it runs unless you turn that switch on. Not taken: its draw and descriptor changes
  and its default flips (Reflex off, MMCSS, submit ahead and high priority on by default). Submit
  ahead is Shiraz's own existing switch, offered off by default.
- **From DarlingLucia** (github.com/Praisser/DarlingLucia, GPL-3.0, commit bcbb4b0): a Command
  translation threads setting (Auto, 4, 6, 8; `LARP_THIN_THREADS`). Auto keeps Shiraz's count (6
  on a 6-core / 12-thread CPU); DarlingLucia measured 4 as faster on 6-core CPUs. Launcher only,
  no runtime code changed. Its other speedups sit on fast paths Shiraz's runtime doesn't have, and
  it targets RTX cards, so nothing else was taken.
- activity.wtf and portwatch-vi.xyz list builds and status but publish no code or changelogs to
  port from.
- Toggling "Wait for world shaders" no longer makes the next start skip the warm shortcut.

**Still open:** the Vice City issues seen in vodka 0.7.0 (slow and incomplete move cutscene, roads,
cars despawning, street lights turning off up close) need a Vice City drive log from Shiraz. Galaxy
eyes in vodka 0.7.0 are what the Galaxy eyes fix switch is for; it is untested in game.

## 1.3.0 — Shiraz 1.3: galaxy-eyes switch, no DLSS, shader timing

Shiraz 1.3 builds and passes its checks on GitHub's Windows runner. It has not been run on a GTX 1650
yet, so every in-game item below says what is known.

**Shader cache: the first launch of 1.3 rebuilds every shader once.** The galaxy-eyes fix changes
the shader translator, so the cache built by 1.2 is not used. Expect a loading screen as long as a
first install. This is a one-time exception to keeping the cache. If you want to try the galaxy-eyes
switch, set it before that first launch (see below) so you only rebuild once.

**Updating from 1.2:** use Update in the launcher. It installs every file of the release, launcher
included, and keeps your saves and shader cache folder.

- The 30 s "driver's share" log line now also counts
  `draws_not_drawn_no_pipeline`: draws left out because their shader
  pipeline wasn't built yet (world geometry doesn't wait for it). A high
  count during a cutscene or a drive means missing objects are shaders
  still building, not the game. This part does not touch the shader cache.
- **Galaxy eyes and glass: new opt-in fix, `LARP_CLAMP_HDR=1`.** Off by
  default. On, it replaces broken colour values (NaN) with 0 on float image
  writes and pixel colour outputs, and caps colour outputs at +/-60000 so
  `R11G11B10_FLOAT` targets never overflow. Ported from clancy-larp
  (`ka1qux/clancy-larp`, GPL-3.0, `CLANCY_CLAMP_HDR`). Untested on GTX 1650.
  Turning it on (or off later) is part of the shader cache key, so it means
  another full rebuild: set it before the first launch of this build to
  rebuild only once. To turn it on, run `setx LARP_CLAMP_HDR 1` in a
  command prompt, then fully close and reopen the launcher.
- **Shaders build on spare CPU again.** In menus, the intro and the world,
  only 2 of the 8 shader workers ran on a 6-core PC even with half the PC
  idle: the spare-CPU workers from 0.1.0 were lost in the move to VODKA 0.7.0.
  They are back: while a third of the PC idles and 4 GiB of RAM is free, more
  workers join (up to the full count), and they step back as the game needs
  the CPU. Still below normal priority. Off with `SHIRAZ_ADAPTIVE_WORKERS=0`.
  This part does not touch the shader cache.
- The "host ray tracing: off ... dispatches are dropped" warning no longer
  shows with `LARP_SOFT_RT` on, where nothing is dropped.
- Old DLSS-only lines in settings.ini (`upscaler_sharpener`,
  `ray_reconstruction`, `frame_warp`) no longer log a warning.
- **No "Not responding" ghost while a shader builds.** When a draw waits for
  a shader that is not built yet, the game still pauses, but Windows no longer
  greys the window out and offers to close it. `SHIRAZ_GHOST_WINDOW=1` brings
  the old behaviour back.
- **A log line that shows where shader time goes.** Every 30 s, beside the
  workers' line: fresh compiles and their average time in the driver, loads
  from the cache, the most compiles in the driver at once, and the slowest
  one with its shader. In the last log one compute shader took 45 s inside
  NVIDIA's compiler, and 2 or 8 workers made shaders at about the same rate,
  so this is measured before anything else changes. Logging only.
- **Launcher:** the Fluxer link is gone and the support button goes to
  ko-fi.com/2archiver. VODKA stays credited as the upstream (GPL-3.0).
- **No DLSS anywhere in the launcher.** No DLSS, Streamline or MFG runtimes,
  install offers, presets or settings rows, on any card; the Upscaling tab
  suggests FSR 2x for everyone; the PC check no longer mentions DLSS and
  leaves GPU scheduling out of "apply all". The game's log tags those lines
  `upscaler` instead of `dlss` and drops the "DLSS not there" line.

**Not tested on a GTX 1650 yet:** everything above, in particular whether `LARP_CLAMP_HDR` fixes the
galaxy eyes and glasses, and what it costs in performance.

**Still open (seen in VODKA 0.7.0, not fixed in 1.3):** the Vice City move cutscene loads slowly and
shows up incomplete; roads; cars vanishing while you drive; street lights that show from far away
but switch off up close; Vice City performance and lighting. The new `draws_not_drawn_no_pipeline`
count in the log is there to show whether those gaps are shaders still being built. A log from a
Vice City drive is the next step.

## 1.2.0 — Shiraz 1.2: lighting and a cleaner Stop

Shiraz 1.2 is a smaller round on top of 1.1, aimed at lighting and fidelity. It builds and passes its
checks on GitHub's Windows runner. It has not been run on a GTX 1650 yet, so every in-game item below
is marked by what is known.

**Shader cache:** nothing in 1.2 touches the shader translator, so your 1.1 cache is used as it is.
No new CPU rebuild.

- **Brightness slider, off by default:** F10 → Picture → Brightness (EV), and the launcher's Graphics
  tab. It brightens or darkens the game's scene from -2 to +2 EV for rooms that are too dark
  (Frankie's Delight). Menus, the HUD and the F9 panel keep their own brightness. At 0 nothing changes:
  the picture is copied to the screen exactly as before. Works with frame generation and HDR10. Idea
  from LarpCity larp's `LARP_EXPOSURE` (GPL-3.0); the wiring is Shiraz's own, a small runtime shader,
  not one of the game's. Also set by `LARP_EXPOSURE` (a number from -2 to 2, or `off`). Untested in
  game.
- **Garbage in discarded render targets:** ported from LarpCity larp `3f516a15` (#6271, GPL-3.0). On
  cards under 10 GB, render targets share one block of memory. When the game throws a target away and
  then reads it before drawing into it, the console reads zeros, but the PC read whatever another
  target last left there. Upstream saw this as green and yellow blocks. It is the leading suspect for
  the L3/R3 static and some of the phone screen, but that is a guess until tested. Shiraz now gives
  such targets zeros, as the console does: a clear for render targets, a copy for textures only
  compute shaders write (small textures like that are often what a game keeps its auto-exposure in,
  so this may touch the too bright / too dark flicker too, untested). Set `SHIRAZ_ZERO_DISCARDED=0`
  to turn it off. The log says once, about half a minute in, how many textures got zeros.
- **Stop game stops everything:** the launcher now runs the game in a Windows job object, so Stop
  game ends every process of the run, including a `vodka.exe` that the title's own restart started,
  and the log stops with the game. A restart no longer ends the run early in the launcher: the log
  and Stop carry on while the restarted game runs. Closing the launcher stops the game the same way.
  Untested on your PC.
- **Shiraz's launcher is fully apart from VODKA's:** up to 1.1, an installed (not portable) Shiraz
  launcher kept its settings in VODKA's own folder (`%APPDATA%\app.skuza.vodka`), shared with VODKA's
  launcher, so either one could change the other's settings and paths. 1.2 has its own folder,
  `%APPDATA%\io.github.2archiver.shiraz`, and never reads VODKA's on its own.
  On first start it sets up fresh: check your game folder in Settings. An installed launcher now
  keeps saves and the shader cache in the game's own folder, `%LOCALAPPDATA%\Shiraz`, the same one
  `vodka.exe` uses when Americas Launcher starts it, so the cache you built there is used from the
  launcher too. Settings, saves and any cache that the 1.1 launcher kept in VODKA's folder are left
  where they are; PC Setup → Import saves can copy saves over from `%APPDATA%\app.skuza.vodka\data`
  if you want them. A portable Shiraz (a `launcher-config.json`, `shiraz-portable.txt` or
  `vodka-portable.txt` beside the launcher) keeps everything beside the launcher, as before.
- **The updater only touches Shiraz's own folder:** an update or rollback now writes only the
  folder the Shiraz launcher is in. If Settings points at a `vodka.exe` anywhere else, such as a
  VODKA install, it refuses and says so instead of updating that folder.
- **Updates install the whole release, launcher included:** the updater used to install only the
  files on a fixed list, so a new file in a later release (a runtime, a licence, a shader) could be
  left behind. It now installs every file in the release except your own: saves (`data`), the
  shader cache (`cache`), the launcher's settings, the portable markers, logs and mods. It still
  checks the download's SHA-256, writes every new file beside the old one first, swaps them in,
  then reads every installed file back before the new launcher starts. If any step fails, every
  file is put back and the message says the current Shiraz still works. Each release is now
  checked on GitHub before it is published: the last release is installed, updated with the new
  zip by the updater's own code, and every file is compared.
- **Updating from 1.1:** the 1.1 launcher runs its own (older) updater, which writes to the folder
  of the `vodka.exe` set in its Settings, and 1.1 shared those settings with VODKA's launcher. So
  for this one hop, install 1.2 by hand: extract `shiraz-win64.zip` over your Shiraz folder (your
  saves and shader cache are not in the zip, so they stay). From 1.2 on, updates in the launcher
  are meant to be all you need.
- **Named Shiraz everywhere:** the launcher's title, messages and update screens say Shiraz, not
  VODKA. The links to VODKA's Fluxer and Ko-fi stay, credited to VODKA. The files keep their names
  (`vodka.exe`, `vodka-launcher.exe`) so Americas Launcher 3.0.6 still finds them.
- **Deep wine red launcher:** the Shiraz theme is now a darker wine red, with wine-tinted
  backgrounds.

### Where each goal stands
- Dark rooms (Frankie's Delight): **the brightness slider** is the fix to try. Untested in game.
- Lighting swinging between too bright and too dark (Afternoon Delight): **may be helped** by the
  discarded-target fix. Untested.
- L3/R3 static and the phone white or black: **may be helped** by the discarded-target fix. Untested.
- Frankie's Delight safe keypad outline: **not done**, needs a screenshot from Shiraz.
- Map and settings slow to open, NPC colours, dancing animations: **not done**.
- clancy-larp (ka1qux, GPL-3.0): looked through. It is a larp fork tuned on a 16 GB AMD card. Its
  NVIDIA shader-heap fix and its memory pool switch are already in Shiraz; nothing else was ported
  for 1.2.

## 1.1.0 — Shiraz on VODKA 0.7.0, with quick start

Shiraz 1.1 brings Shiraz up to VODKA 0.7.0 and adds an opt-in quick start. It builds and passes its
checks on GitHub's Windows runner. It has not been run on a GTX 1650 yet, so every in-game item below
is marked by what is known.

**Shader cache:** VODKA 0.7.0 changed its shader translator, so the CPU translations are made again
once on the first start. The driver pipelines you already compiled are kept and reused where the
pipeline did not change. The cache stays in `%LOCALAPPDATA%\Shiraz`.

- **VODKA 0.7.0** (skuza-oss/vodka `ad61e45`, GPL-3.0): the new pipeline worker scheduler, Full,
  Balanced or Fast shader preparation, background saves, first-person FOV, the Mods page, rollback to
  an earlier release, and VODKA's adapter choice. Everything in VODKA's 0.7.0 notes below is in.
- **Quick start, off by default** (Settings → Advanced → Quick Start, or `SHIRAZ_QUICK_START=30`): the
  loading screen that waits for the game's render setup lets the world start after 30 seconds and
  builds the rest of the shaders while you play, at a lower priority than the game's own threads.
  A draw that needs a shader not made yet gets it ahead of the queue; world objects and shadows show
  once theirs are made, so expect pop-in and some hitches at first. Written for Shiraz; nothing is
  taken from Darner. Untested on a GTX 1650.
- **No DLSS anywhere:** the launcher's best preset is FSR Quality with FSR frame generation on every
  card, the launcher never fetches DLSS, Streamline or MFG-Unlocker, and the Play page no longer offers
  to install them.
- **Kept from Shiraz 0.1.0:** the no-RT path for cards below DXR 1.1, FSR and XeSS beside `vodka.exe`,
  DittoSR, optical-flow and neural frame generation, the red launcher, folders that open directly,
  `SHIRAZ_DEFAULT_ADAPTER=1` and `LARP_ADAPTER`, the 30-second pipeline worker line in the log, and
  updates from 2archiver/Shiraz only (rollback goes back as far as v0.1.0).
- **Sun shadows on NVIDIA:** ported from LarpCity larp `659cc5b1` (GPL-3.0). NVIDIA cards read the
  sun shadow's min/max levels one texel off, which shades 16x16 squares of lit ground dark. Shiraz now
  reads them as the console does. It only changes that one shader, and is part of the same one-time
  CPU rebuild. Untested on a GTX 1650.
- **Dropped:** Shiraz 0.1.0's spare-CPU worker boost, in favour of VODKA 0.7.0's scheduler.

### Where each goal stands
- Galaxy eyes: **fixed in VODKA 0.7.0** (you checked it in VODKA); Shiraz carries the same shaders.
  Check in game.
- Phone white or black: **better in VODKA 0.7.0 in some lighting, still unstable.** Not fixed yet.
- Dark interiors (Frankie's Delight and elsewhere) and lighting that swings between too bright and too
  dark (Afternoon Delight): on the 1650 Shiraz runs the ray-traced passes with every ray missing
  instead of skipping them, and adds an indoor light estimate. **Untested in game.**
- Long shader loading and startup under 5 minutes: **quick start** is the answer to try. Untested.
- Map and settings slow to open, L3/R3 static, NPC colours: **not done**, need a report from in game.
- Frankie's Delight safe keypad (the selected number's outline can't be seen): **not done**, needs a
  screenshot from Shiraz.
- Frame generation on the 1650: unchanged from 0.1.0 (FSR, optical flow, neural, DittoSR). Untested.
- Ray tracing: off on the 1650, as the card has none; the experimental software path stays off.
- Fork imports: CheatoOfficial/pascalvodka's no-DXR lighting fixes are already covered by Shiraz's
  no-RT path; nothing else imported in this release.

## 0.1.0 — Shiraz: first release

Shiraz is a fork of VODKA 0.6.3 by skuza (GPL-3.0-or-later) for GTX 1650-class cards. It builds and
passes its checks on GitHub's Windows runner; most of what is below is untested in game. Report what
you see.

- **Brought up to VODKA 0.6.3** (from 0.5.5): everything in VODKA's 0.6.0 to 0.6.3 below, including
  the first-menu input fix during startup compilation, pipeline and shadow-caster loading ahead of
  gameplay, GPU texture detiling, the aiming-zoom hitch fix and the 13-language launcher.
- **No-RT path for cards below DXR tier 1.1** (GTX 1650 has no DXR): ray-tracing programs run with
  every ray missing instead of being dropped, plus an estimated indoor light and a cap on missed
  reflections (from AURA and Larp-Fall). On by default on such cards; `SHIRAZ_NO_RT_DEFAULTS=0` off.
- **DLSS and Streamline removed.** Upscalers: FSR 3.1, XeSS or the title's own.
- **Frame generation:** FSR 3.1 (2x), Intel XeSS, and two built in from Veshiru that need no upscaler
  or runtime: optical flow (`frame_generator = flow`) and neural (Open-Frame-Gen NanoModel, MIT,
  `frame_generator = neural`). The built-in ones now start without the layer's upscaler.
- **DittoSR frame generation, experimental** (DittoSR 0.7.1 by Vancete, MIT; driven as larpcity/larp
  does): `frame_generator = ditto`, 2x, needs FSR or XeSS upscaling on. Its runtime is loaded only when
  picked; a `dittosr.ini` with its frame generation on and its own keys off is written beside it.
- **FSR loads from `fsr\` beside `vodka.exe`** when `LARP_FSR_PATH` is unset (as larpcity/larp does), so
  FSR upscaling and frame generation work when the game is started outside the launcher (Americas
  Launcher).
- **Frame generation guard** (from Veshiru's pacer): no frame generated across a hitch or a loading
  stall; `LARP_FG_MIN_FPS` floor (default 25 on cards below DXR 1.1).
- **Shader loading:** idle CPU goes to pipeline compiles; the log has a line every 30 seconds with the
  pipeline workers' rate, memory and idle CPU. The shader cache is kept in `%LOCALAPPDATA%\Shiraz`.
- **Laptops with two GPUs:** the card with D3D12 enhanced barriers is picked first; `LARP_ADAPTER`
  names one. A source build fetches the D3D12 Agility SDK, FSR, SDL3 and DittoSR (pinned, SHA-256
  checked) on its first run.
- **Experimental software ray tracing, off by default** (`SHIRAZ_CONSOLE_BVH=1`, untested).
- **Launcher:** Shiraz's dark wine and red look, also on the in-game F9 and F10 menus; the saves and
  other folder buttons open the folder itself; the window no longer zooms the UI past 115 %.
- **In the zip:** AMD FidelityFX 2.4.0 (FSR 3.1), Intel XeSS 3.0.2 and DittoSR 0.7.1, each with its
  licences. Zip only, no installer.
- **Own updates:** the launcher checks `2archiver/Shiraz` releases for `shiraz-win64.zip`, never
  VODKA's, and has no mirror.

## 0.7.0 - Camera controls, background saves and experimental Radeon support

### Camera and launcher
- Resize the F9 performance overlay from Graphics or F10 → Picture to keep more of the HUD visible. Thanks to Christopher-Sundeby (#936).
- Accept both `vodka nv-profile` and `vodka nvprofile` so third-party launchers can use either spelling. Thanks to rinsrevenge (#906).
- Suggest verifying game files when repeated `packs.rpf` read failures immediately precede the matching crash (#927).
- Include the interface and tile padding when expanding Series X ultrawide back buffers. At 5440×1440 the output alone exceeded the old budget by 512 KiB (#940).
- Choose 3440×1440 directly in Resolution. VODKA applies the ultrawide fixes automatically. Thanks to pskocir (#933).
- F10 saves Reflection Quality changes for the next launch to avoid a live renderer reset reported before a crash (#931). Ultra remains available.
- Roll back to a previous stable VODKA release from Game & Paths. Verify the download and matching launcher and runtime before replacing files. If file replacement fails or Windows cannot start the new launcher process, the updater tries to restore the previous files.
- Choose Full, Balanced or Fast shader preparation. Show progress during discovery, explain incompatible processors, and offer optional GPU crash details.
- Adjust first-person FOV in Graphics or the F10 menu on the supported 1.0.2.1 game executable. Use Default for the original view. The slider uses horizontal degrees at 16:9.
- Manage native mods and detected VISE plugins and scripts from **Mods**. Check folder conflicts and disable native mods separately.
- Added shortcuts to repair Direct3D 12 or choose a supported game folder when startup fails. Opening the shader cache now waits for folder changes to save. Thanks to Altroo (#602, #634).
- Start on Play, review PC recommendations in the background, and find save imports and shader files directly from Game & Paths. Check required paths before preparing shaders.
- Use consistent switches, keyboard navigation and localized labels. Runtime recommendations follow graphics settings and flag files that need repair.
- Detect incomplete bundled shader packs, retain shader preparation results, and prevent multiple keys on single-key actions. Keep existing save locations and recognize more save folder layouts.
- Increased the default worker stack on Windows to prevent stack overflows during shader translation and gameplay. Thanks to rinsrevenge (#905).
- Scan large shader files in smaller chunks to limit memory use during preparation.
- Windows Setup now estimates its size from the packaged files, skipping scans of installed mods and caches. The updater writes all files before replacement and preserves files changed by another program during rollback.
- Release scripts check for NSIS early, handle bracketed checkout paths, restore unset build variables in PowerShell 7 and stop before pushing to the mirror if GitHub release lookup fails.

### Compatibility preview
- Added experimental Radeon support based on [VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna/tree/e096f26), with contributions from SousaTrashBin, ReVictory-RDNA3, shadow9owo and LarpCity. Shader preparation and play use the same adapter policy.
- Backported [reflection and ray tracing fixes](https://github.com/VGLALALA/vodka-rdna/pull/39) from [vodka-rdna v1.2.3](https://github.com/VGLALALA/vodka-rdna/tree/v1.2.3), including work by SousaTrashBin and frontier.
- Restored the [car glass shader](https://github.com/VGLALALA/vodka-rdna/pull/27) on selected RX 6000 and 7000 cards. It stays off by default on RX 9000 and unrecognized Radeon cards. Radeon texture remapping now waits for outstanding GPU copies.
- Added a [Radeon shader compiler safeguard](https://github.com/VGLALALA/vodka-rdna/commit/bbd26617eb06106b210224801d970312bcc14ff9) from iceboerg00 and vodka-rdna. On native Windows, certain read faults in `amdxc64.dll` during shader preparation or play now return a pipeline creation error. Affected effects may still be missing.
- Added experimental [Linux command-line support](linux/README.md) through Proton with umu or Wine with vkd3d-proton. A compute test passed on integrated Radeon graphics under Windows. Gameplay on Linux and Radeon still needs testing.
- CPU shader translations will rebuild once. Keep your existing cache so unaffected driver pipelines can be reused.

### Stability and controls
- Correct the allocation of local ray-traced shadow samples and the handling of shadow masks on GPUs that process 32 lanes at a time. These changes target grainy columns and square blocks in shadows.
- Prepare the Super Resolution fallback when Ray Reconstruction first succeeds and enough GPU memory is available. Discard old reflection inputs on a camera reset.
- Reduce repeated work when checking large NVIDIA shader-cache mappings, preparing graphics descriptors and waiting for command lists.
- Reuse GPU scratch buffers by size within the existing memory limit. Thanks to Altroo (#909).
- Release the audio mixer lock when no output is available. Thanks to SlyWater (#930) and larpcity/larp#211.
- Skip redundant Ray Reconstruction work and refresh its inputs when a complete set of render targets follows an incomplete one. Thanks to Altroo (#695).
- Limit how long upload requests wait for another thread to reserve memory. Thanks to otormund (#677).
- Control aircraft throttle with W/S and pitch with Shift/Ctrl. Press G for landing gear. Rebind these controls from the launcher or F10.
- Reuse command buffers and free pending uploads when a recording is discarded. Avoid reading a released resource when clearing a graphics descriptor (#910).
- Prevent delayed work from running on a newer request after the game reuses an asynchronous operation. Thanks to s3lverd (larpcity/larp#4913).
- Reduce repeated work when uploading data and looking up texture descriptors. Release excess temporary storage after large batches.
- Added an optional memory threshold for extra GPU copies. Thanks to dazacode (#919), larpcity/larp#1162 and Kelvaroq.
- Use smaller texture memory blocks when the GPU budget is tight. This reduces unused space without lowering texture detail.
- Identify crashes inside the AMD shader compiler during shader preparation when Windows reports the faulting module.
- Keep the original crash report when C++ exception details are missing or unreadable, or when the launcher closes its log pipe (#894).
- Include copy time and data volume in individual hitch reports to help investigate frame drops (#315).
- Prevent copied button prompts from reusing character IDs and handle cache folders with missing path components.
- Auto now accepts PlayStation input alongside idle controllers and sends vibration to one controller at a time. Thanks to rinsrevenge (#898).
- Hold and adjust LT and RT independently on the keyboard, including in single-trigger minigames. Use U for LT and O for RT. Add Alt outside detected trigger pairs. Thanks to joldibaev (#667) and fuloskop (larpcity/larp#1579) for the analog trigger work and ideas (#619, #650, #891).
- Driving and motorcycle prompts now account for handbrake, horn and lean bindings. On the standard layout, use **X** for controller X and **E + X** for Right + X. Space remains the handbrake (#920).
- When the launcher detects an existing TrueKeys installation, Play routes mouse input through the game window unless you chose a different route. Thanks to rinsrevenge (#400).
- Choose **Auto**, **Native** or **SDL** under **Controls → DualSense Controller → PlayStation input**. Try SDL if your controller stops responding (#862, #924). Thanks to Altroo (#635).
- Write saves on a separate worker so the game can keep rendering during disk writes. Save operations stay in order and report success only after the files are committed.
- Preserve old saves during migration, keep deleted slots from reappearing and rank imports by the newest readable save. F10 keeps unrelated settings and lets you retry failed saves.
- Limit background pipeline work when memory runs low, check memory separately for used and unseen pipelines, and wake workers that can run queued jobs. Count failed jobs so compilation can finish after a worker error.
- Shut down the game when its window closes or disappears to reduce crashes on exit.
- Apply mouse sensitivity shortcuts only after saving succeeds. Preserve edits made in the settings file.
- Log a warning when save storage or quota checks fail, without including file paths or player identifiers (#942).
- Check each listed save file before pruning an older version. Stop imports with unreadable save containers and show which ones need another backup (#886).
- Allow Shift to trigger repeated taps on foot when assigned to both Run and Auto-Sprint. Keep Enter available for menus.
- Follow the active controller layout for keyboard and mouse play. Keep menu confirmation separate and use N for the horn by default so leaning with Ctrl stays quiet.
- Respect zero Vibration & Haptics Strength and clear queued controller effects. Improve mouse input during long frames.
- Retry failed archive reads and recover short zlib trailers only when the full record and checksum verify. Thanks to ifaftertime for the report (#827).
- Fixed a cause of striped reflections when Global Illumination is set to Ultra. Thanks to MarkPorohnja (#902) and zeldapkmn (larpcity/larp#5225).
- Corrected ray start distances, shader rounding and texture detail queries for array textures. Thanks to Jaerin (#893).
- Extended the indirect lighting dispatch limit to cover native 4K. Thanks to jokinclown1 (#502), KleynArt (#601) and upstream LarpCity. Diagnostic builds flag oversized lighting requests when command lists are reused. Thanks to rinsrevenge (#904).
- Reduced memory use during pipeline preparation, removed redundant work, and fixed stale descriptor handling. Rewrote the tiled shadow shader to address runaway driver memory use on Blackwell. Older and unrecognized packs retain the workaround on Windows drivers 616.00 through 620.99. Thanks to ly05010419 (#939), jstBRA (larpcity/larp#5603) and KleynArt (#585).
- Improved save recovery, storage checks, audio fallback, Windows startup errors and ultrawide output handling. On the supported Series X 1.0.2.1 executable, enable the optional parachute recovery guard with `LARP_PARACHUTE_GUARD=1`.
- Improved driving input, short clicks, trigger minigames, and the accuracy of frame-time and frame-generation readouts.

### Contributors
- Shadow rendering, upscaler fallback and CPU optimizations adapted from Xmarc / recompdev's [Tequila v0.2.0](https://github.com/recompdev/tequila/tree/94e3ef884a2abf9ed48337ca2a23569587bf26ed). Thanks to Hoernchen (larpcity/larp#3958), megafist-dragon (#468), ZerefDragnee1l (larpcity/larp#3765) and vaststudios (#641, #669).
- Windows ultrawide tests — fromthemoonx (#564). Linux build testing — portastorta.
- Keyboard tap tests — mihalij (larpcity/larp#3596) and byburak3525 (larpcity/larp#3364). Camera research references — ChuangHoward902 and erfet.
- Keyboard flight controls — Altroo (#656) and rinsrevenge (#896).
- Deferred command recording and recycling — Altroo (#844, #889).
- Launcher translations and coverage tests (#842) and log attachment checks from #830 — kstaff123.
- Upload batching and descriptor lookups — Altroo (#758, #870) and parts of mpea3’s overlap handling (#435).
- Texture memory sizing — adapted from huesss (#793), with measurements informed by x0sman (#547) and the hospital report (#871).
- Paths, cache and decoder tests, prompt graphics and crash reporting — kstaff123 (#834, #835, #836, #837, #861).
- Installer, release scripts, updates and save recovery — kstaff123 (#828, #829, #858, #859) and SovietBearz0r (#848).
- Pipeline preparation and shutdown — kstaff123 (#857), Altroo (#743, #854), rinsrevenge (#385, #402) and vaststudios (worker scheduling from #670).
- Shader preparation, diagnostics and launcher fixes — v8816 (#805, #806), Altroo (#737, #804), MaybeMeibeMaybi (#819), rinsrevenge (#411) and kstaff123 (#838, #839, #840).
- Launcher, packaging and saves — Nickollasgarroio (#790), Yoshi-233 (#749, #752, #755, #776), Altroo (#600, #612, #613, #628, #634), druvrmenon (#788) and rinsrevenge (#399).
- Linux and graphics — XiRIseven (#204), freasy (#356), theolindqvistcode (#745, #746), justr4mzi (#527), KleynArt (#585, #591), Robilol (#598), Altroo and outcome (#651), adwen-007 (#729), rison1337 (#443), OmarAlaaeldein (#721), and vaststudios (#641).
- Pipelines and shaders — Altroo (#698, #701, #708, #716, #726, #765, #780, #783), Yoshi-233 (#754, #766, #767, #768, #771, #773, #774) and brunofgmag (#503).
- Input and stability — borxR (#802), LarpCity, aqu1nex (#528, #532), joldibaev (#667), Yoshi-233 (#769), Sans0001010 (#719) and bakdakonusuruz (#556). Some contributions were adapted or used for regression coverage.

## 0.6.3 - First menu input and reflections

- Fixed the first menu ignoring keyboard, mouse and controller input during startup compilation on supported builds. Thanks to the players who reported this in #756 and #781.
- Loading still waits for queued graphics work before gameplay. Unsupported builds retain the earlier startup check.
- Restored 16-pixel alignment for scaled DLSS to address lines on reflective surfaces (#807). At 3440×1440, Balanced now uses 2000×832 again. Native DLAA stays at the selected resolution.
- The shader pack is unchanged. Shader translation cache invalidation is 0%.

## 0.6.2 - Smoother aiming, Series S DLAA and Arabic support

### Smoother camera zoom
- Fixed a recurring hitch when zooming in to aim. The game now reuses recently decoded textures and avoids making rendering threads wait on unrelated texture updates.
- In our 11-zoom test on one PC, the median of the slowest frame per zoom fell from 62.8 ms to 45.1 ms. Over the full 44 seconds, frames slower than 60 ms fell from 14 to zero. We used the same 1080p DLSS Quality settings in both runs. Other causes of stutter can still occur.

### Easier setup
- The launcher follows your Windows display language on first use. Choose a different language in Settings → Game & Paths. Existing language choices stay in place.
- Added Arabic with a right-to-left layout. Translated more settings, PC checks, progress messages and buttons across all 13 launcher languages. Raw logs stay in their original language.
- Shortened setting descriptions. Moved detailed DLSS tuning and the sharpening filter to Advanced.
- Save imports check the new files before moving your saves and keep a backup. A blank `vodka-portable.txt` beside the launcher enables portable settings.
- PC Setup checks the game executable and counts pagefiles across drives. A declined administrator prompt is reported as a failure. The pagefile button changes only the pagefile.
- Crash notices preserve GPU error codes and distinguish internal errors from low video memory. The launcher can recover from a missing custom bindings file. It reloads settings if saving fails.

### Graphics and controls
- Texture streaming improvements include work by [s3lverd, LarpCity #4910](https://github.com/larpcity/larp/pull/4910), [qwe4559999, LarpCity #5400](https://github.com/larpcity/larp/pull/5400) and [MrHumanRebel, LarpCity #5698](https://github.com/larpcity/larp/pull/5698).
- Renamed Off to Game Default (TAAU). This keeps the built-in upscaler. Existing settings stay the same.
- Added experimental Series S DLAA through **2560×1440** with DLSS. If memory checks fail, the renderer uses Quality. Both profiles now use pixel-accurate DLSS sizes. The launcher previews each mode’s input resolution and F9 shows the actual input and output.
- Reduced memory use when saving pipelines and avoided unnecessary work when binding textures. The game can reclaim more video memory after switching DLSS modes. Frame generation now reports when it fails to restart.
- Addressed crashes involving texture data and simultaneous memory allocations. F9 now distinguishes video memory use, target and budget.
- Fixed vehicle radio and horn controls, controller prompts, duplicate controller input and mouse clicks when switching back to the game. Saved keyboard bindings reload during play.
- Keep your shader cache. This update invalidates 0% of translated shaders and leaves replacement shaders unchanged. The warm-start list refreshes for the new executable.

### Other fixes
- Shader preparation reports progress during discovery and skips unrelated files on the second pass ([Altroo, #690](https://github.com/skuza-oss/vodka/pull/690)). Existing shader and pipeline caches remain valid.
- The van door minigame now recognizes mouse movement without holding Alt ([joldibaev, #683](https://github.com/skuza-oss/vodka/pull/683)).
- PC Setup leaves shader removal to its own button. Cleanup and updates preserve notes, backups and unrelated files. The updater checks for missing or empty executables before writing files ([rinsrevenge, #398](https://github.com/skuza-oss/vodka/pull/398), [Altroo, #632](https://github.com/skuza-oss/vodka/pull/632) and [#637](https://github.com/skuza-oss/vodka/pull/637)).

### Development
- Added Windows checks for pull requests and local builds, parallelized replacement shader compilation and tightened release package checks. The launcher permits esbuild's install step with pnpm 11 ([rinsrevenge, #353](https://github.com/skuza-oss/vodka/pull/353)).

### Community contributions
Thanks to everyone who contributed fixes, translations and testing. This build adapts work from the following pull requests.

- Altroo — [#603](https://github.com/skuza-oss/vodka/pull/603), [#614](https://github.com/skuza-oss/vodka/pull/614), [#615](https://github.com/skuza-oss/vodka/pull/615), [#616](https://github.com/skuza-oss/vodka/pull/616), [#629](https://github.com/skuza-oss/vodka/pull/629), [#630](https://github.com/skuza-oss/vodka/pull/630), [#631](https://github.com/skuza-oss/vodka/pull/631), [#633](https://github.com/skuza-oss/vodka/pull/633), [#652](https://github.com/skuza-oss/vodka/pull/652), [#653](https://github.com/skuza-oss/vodka/pull/653), [#654](https://github.com/skuza-oss/vodka/pull/654), [#655](https://github.com/skuza-oss/vodka/pull/655), [#657](https://github.com/skuza-oss/vodka/pull/657), [#659](https://github.com/skuza-oss/vodka/pull/659), [#682](https://github.com/skuza-oss/vodka/pull/682), [#688](https://github.com/skuza-oss/vodka/pull/688)
- Anon0ne — [#664](https://github.com/skuza-oss/vodka/pull/664)
- aqu1nex — [#529](https://github.com/skuza-oss/vodka/pull/529)
- bangforyourbuck-sudo — [#467](https://github.com/skuza-oss/vodka/pull/467), [#472](https://github.com/skuza-oss/vodka/pull/472)
- Bauboy — [#558](https://github.com/skuza-oss/vodka/pull/558)
- cergo666 — [#313](https://github.com/skuza-oss/vodka/pull/313)
- ChildishKauai — [#692](https://github.com/skuza-oss/vodka/pull/692)
- Dark3581 — [#345](https://github.com/skuza-oss/vodka/pull/345)
- Excaliburcccc — [#276](https://github.com/skuza-oss/vodka/pull/276)
- Fentom — [#703](https://github.com/skuza-oss/vodka/pull/703)
- Kal0s-design — [#363](https://github.com/skuza-oss/vodka/pull/363), [#364](https://github.com/skuza-oss/vodka/pull/364)
- rinsrevenge — [#360](https://github.com/skuza-oss/vodka/pull/360), [#367](https://github.com/skuza-oss/vodka/pull/367), [#369](https://github.com/skuza-oss/vodka/pull/369), [#370](https://github.com/skuza-oss/vodka/pull/370), [#371](https://github.com/skuza-oss/vodka/pull/371), [#373](https://github.com/skuza-oss/vodka/pull/373), [#376](https://github.com/skuza-oss/vodka/pull/376), [#377](https://github.com/skuza-oss/vodka/pull/377), [#384](https://github.com/skuza-oss/vodka/pull/384), [#386](https://github.com/skuza-oss/vodka/pull/386), [#387](https://github.com/skuza-oss/vodka/pull/387), [#388](https://github.com/skuza-oss/vodka/pull/388), [#389](https://github.com/skuza-oss/vodka/pull/389), [#390](https://github.com/skuza-oss/vodka/pull/390), [#391](https://github.com/skuza-oss/vodka/pull/391), [#392](https://github.com/skuza-oss/vodka/pull/392), [#393](https://github.com/skuza-oss/vodka/pull/393), [#394](https://github.com/skuza-oss/vodka/pull/394), [#396](https://github.com/skuza-oss/vodka/pull/396), [#397](https://github.com/skuza-oss/vodka/pull/397)
- xiuyanawa — [#294](https://github.com/skuza-oss/vodka/pull/294)
- Zerohoon00 — [#281](https://github.com/skuza-oss/vodka/pull/281)

Additional thanks to megumiss for the original Simplified Chinese translation, SlickAmogus for alias-pool work, fromthemoonx for save import testing, and rtho782, deebsy and vMohammad24 for upstream texture and allocation fixes.

## 0.6.1 - Nightclub lighting and aiming stutter

- Fixed bright blocks in nightclub fog by restoring the original lighting shader. Updates also ignore the affected file left by 0.6.0 ([#663](https://github.com/skuza-oss/vodka/issues/663), [#675](https://github.com/skuza-oss/vodka/issues/675)).
- Reduced texture loading stalls that can cause frame drops when aiming or during gunfights ([#680](https://github.com/skuza-oss/vodka/issues/680)). Thanks to [iPixzl](https://github.com/iPixzl/larp/tree/ba78cbcbebeb9a236ac6ce1632a5e6ca3cdfb484) for the texture streaming work adapted for VODKA.
- Keep your shader cache. Only pipelines that used the affected shader need to rebuild.

## 0.6.0 - Frame pacing, streaming and cutscene transitions

### Rendering and memory
- VODKA keeps DLSS Super Resolution available while Ray Reconstruction runs. When the first upscale uses Ray Reconstruction and the GPU has enough spare memory, VODKA prepares the fallback early. This reduces the risk of a pause when a cutscene needs Super Resolution. The renderer still checks that lighting and surface data are current.
- Fixed a startup race that could discard previously used graphics pipelines. Lazy Pipeline Compilation now prepares compute pipelines and previously drawn graphics during loading to reduce the risk of the opening cutscene dropping into an unfinished world during a long stall.
- Previously drawn pipelines and shadow casters load ahead of gameplay while memory permits. The runtime checks free RAM and Windows commit headroom before retaining more. Some startup work may take longer in exchange for fewer pipeline builds during play.
- Added GPU texture detiling, sparse texture allocation on supported hardware and compaction under VRAM pressure. Released unused shader data after warmup and reduced redundant graphics barriers.
- Reduced heap creation during busy transitions by allocating textures in larger blocks when VRAM permits. Limited GPU detiling scratch space to 16 MiB. Bursts can fall back to CPU detiling. Optional texture compaction now checks memory pressure before inspecting heaps and skips busy streaming queues.
- Fixed copy-queue and texture mapping races, shoreline color fringes and invalid ray-tracing geometry. Updated the volumetric lighting shader.

### Scheduling and diagnostics
- Fixed a delay where waiting on a CPU fence could start graphics-device initialization before there was any GPU work to finish.
- Adjusted command-list translation priority and CPU power policy. On supported hybrid CPUs, background decompression and in-game pipeline workers can use a separate set of efficiency cores. Worker counts now account for the processors available to the frame threads.
- Added timing details for long frames and reasons for DLSS Frame Generation pauses. The timing fields can overlap across threads. See the README for tuning and troubleshooting.
- These changes target stalls. Results depend on scene, driver, available memory and cache state.

### Installation and cache
- Use **VODKA-Setup.exe** for a per-user Windows install or **vodka-win64.zip** for a portable install. Verify either download with **SHA256SUMS.txt**. Existing portable installations can continue using the launcher updater.
- **Keep your existing cache.** The shader translator is unchanged from 0.5.5. The new executable refreshes the warm pipeline manifest and changed shaders can rebuild affected pipelines. The first launch can take longer.

### Credits
Thanks to the upstream larp and LarpCity contributors, OceanDrive, DarlingLucia, rison1337 for the shoreline fix (#443), and Xmarc / [recompdev](https://github.com/recompdev/tequila) for Tequila's scheduling, pipeline retention and hitch diagnostics work. VODKA adapts those changes with its own memory limits and camera-data checks.

## 0.5.5 — Warm Pipeline Manifest, Red Smoke Compiler Fix, Ray Reconstruction Moiré Fix, 16:10, Languages & Launcher Polish

> **First launch after upgrading (~5–7 min one-time, >92% cache preserved):** Fixing the `narrow_guarded_selects` shader compiler bug triggers a one-time CPU DXIL re-translation and recompiles only the ~5% of pipelines (`~5,520` of `107,356`) whose DXIL actually changed — **over 92% of your existing D3D12 pipeline blobs remain cached on disk**. Every launch after that uses the new **Warm Pipeline Manifest** (`warm-manifest-v1.bin`) and completes startup in **~10 seconds**.

### Startup Speed & Pipeline Caching
- **Near-instant warm launches via `warm-manifest-v1.bin` (ported from `larpcity/larp`):**
  - Persists a validated mapping from title pipeline keys to on-disk blob hashes (`crates/larp-gpu/src/pipeline/manifest.rs`), skipping ~97% of already-cached graphics pipelines (`~104,665` of `107,356` in ~70 ms) without re-translating shaders or rebuilding host descriptions (`LARP_WARM_MANIFEST=0|1|verify`, default on).
- **Hide "Compiling pipelines" banner option (#223):**
  - Added **Hide Compiling Pipelines Banner** in **Settings → Graphics** (`LARP_HIDE_PIPELINE_BANNER=1`) to hide the top-of-screen banner while background compilation continues.

### Visual & Shader Fixes
- **Fixed red/orange smoke & explosions at night and indoors (#222 — huge credit to Heyguys34 for isolating `6a17862db2c70793` and the `FOLD` pass):**
  - Fixed a live-arm corruption bug in `narrow_guarded_selects()` (`crates/larp-shader/src/emit/bitcode/opt.rs`) where dead `select` instructions (`uses == 0`) mutated operands shared with live arms during the backward pass, stripping the `Texture3D` volumetric ambient Red channel on `ptfx_PS_alphathreshold_mv_uvdistort` and ~5,500 affected pipeline permutations.
- **Fixed bright screen-door moiré in DLSS Ray Reconstruction (PR #242 by @Jaerin):**
  - Preserved the signed normal-to-view dot product in `crates/larp-gpu/src/rr/convert.rs` and clamped `saturate(abs(NoV))` inside `EnvBRDFApprox2` so back-facing normals no longer collapse to grazing angles.
- **Cleaned retired shader overrides from the release package (#227):**
  - Excluded 13 retired `.dxil` files from `vodka-win64.zip` (now ships 163 active shaders instead of 176).

### Frame Generation & Display
- **Fixed `frame_generator = xess` in `settings.ini` silently falling back to DLSS FG (#265):**
  - `dlssfg::ask_generator()` now retains `3` (`xess`) and `xefg::asked()` falls back to `settings.ini` when `LARP_XESS_FG` is unset.
- **Cleaner DLSS-G re-arm & fewer sync-present mutex skips (#227):**
  - Split `dlssg_rearm()` into a clean two-frame `Off → On` transition to eliminate same-frame duplicate `slDLSSGSetOptions` calls.
- **16:10 resolutions & auto-ultrawide support (PR #233 by @SixEyedVixen):**
  - Added `3840×2400`, `2560×1600`, `1920×1200`, `1680×1050`, and `1280×800` presets with automatic `larp-ultrawide` scaling and proper UI plane backbuffer budgeting.
- **Dynamic Default resolution label (#227):**
  - Resolution dropdown now shows `Default (3840×2160 · Series X)` or `Default (1920×1080 · Series S)` dynamically based on the active console profile.

### Languages, Controls & Launcher Quality-of-Life
- **In-game Language selector + 12-language Launcher UI (#231, building on PR #137 by @megumiss):**
  - Added **Game Language** in **Settings → Game & Paths** (`LARP_GAME_LANGUAGE`, supporting all 13 title locales via `GetUserDefaultLocaleName` and `XPackageGetUserLocale`).
  - Added **Launcher Language** selector supporting 12 languages: English, Simplified Chinese, Traditional Chinese, Spanish, Portuguese (Brazil), French, German, Russian, Italian, Polish, Turkish, and Korean.
- **Auto-minimize launcher while playing:**
  - Automatically minimizes `vodka-launcher.exe` when the game starts and restores it on exit (default on; helps prevent WebView2 from interfering with NVIDIA Instant Replay / ShadowPlay).
- **Configurable Texture Retention Cache Budget in Launcher (#263):**
  - Exposed **Texture Retention Cache Budget (MiB)** (`LARP_KEPT_MIPS_MB`) under **Settings → Advanced** so 16–32 GB GPUs can keep more streamed texture mips resident in VRAM.
- **Right-stick minigame KBM prompts & control-enabled detection:**
  - Replaced `(R)` right-stick prompt glyphs in KBM mode with `Mouse` / directional mouse labels (`crates/larp-game/src/prompts.rs`) and upgraded `native_actions.rs` to check the title's per-control resolved enabled bit (`[control + 0x158] & 2`).

## 0.5.4 — 8 GB VRAM DLSS Frame Gen Hotfix, 32 GB Compile RAM Guard & PC Setup Pagefile Fix (No Shader Recompile)

Drop-in hotfix over `v0.5.3` with **zero shader or pipeline cache invalidation** (all `v0.5.3` compiled shaders and pipelines stay intact):

- **Fixed DLSS Frame Generation shutting itself off past ~7 GB VRAM on 8 GB GPUs:**
  - Accepted `sl::Result::eWarnOutOfVRAM` (`39`) in `slDLSSGGetState` alongside `slDLSSGSetOptions` (`dlssg_result_ok`). Previously, Streamline's non-fatal VRAM warning made `dlssg_state()` return `None`, causing the stuck-FG watchdog to shut off working DLSS Frame Generation every 90 frames.
- **Fixed physical RAM exhaustion / pagefile thrashing during startup pipeline compilation on 32 GB PCs (#239):**
  - `wait_for_commit_headroom` now monitors both virtual commit (`ullAvailPageFile`) and available physical RAM (`ullAvailPhys`), throttling extra bulk compile workers whenever either drops below 2 GiB until both recover above 3 GiB, and caps default 32 GB RAM worker concurrency at 8.
- **Fixed false PC Setup pagefile free-space warning when the pagefile is on a non-`C:` drive (#236):**
  - PC Setup now reads the actual configured drive(s) from Windows `PagingFiles` / `ExistingPageFiles` instead of always checking free space on `C:`.

## 0.5.3 — Stability, Mouse Smoothness, Visual Fixes, GPU Crash Prevention & Faster Startup Compiles

> **Partial pipeline rebuild on first launch:** The mirror makeup shader fix (`larpcity/larp` #3260 + #3261) triggers a quick one-time CPU DXIL re-translation and rebuilds ~6,000 affected pipelines through the GPU driver (~93% of existing pipeline blobs remain cached on disk). Startup worker scaling has also been upgraded to speed up that rebuild.

### Mouse & Camera Smoothness
- **Fixed mouse camera stepping/stutter at locked frame rates:**
  - Spawned a dedicated `HWND_MESSAGE` raw-input thread (`vodka-raw-mouse`, `RIDEV_INPUTSINK`) so raw mouse reports accumulate in real time instead of beating against the title's once-per-frame `PeekMessageA` pump (`LARP_MOUSE_RAW_THREAD=0` opt-out, automatic fallback).
  - Packed `(dx, dy)` into an indivisible lock-free `AtomicPair` and extended multi-camera latch sharing across the same engine tick (`ENGINE_TIME_MS`).
- **Fixed fast mouse-turn motion-vector breakup (#117 — ported from `larpcity/larp` PR #3362 / SASKOMANDO):**
  - Removed the title's ~330 deg/s camera turn-rate clamp (`0x87_52D4`, opt-out `LARP_TURN_LIMIT=1`) so DLSS/XeSS and Frame Generation get accurate motion vectors during quick flicks.

### Visual Fixes
- **Fixed mirror makeup turning faces dark and glossy (#199 — ported from `larpcity/larp` PRs #3260 + #3261 by @iPixzl):**
  - Routed compact pixel exports to the enabled `SV_Target` rows (`CB_SHADER_MASK`) and bounded the decoration blur's scalar table SRV reads so out-of-bounds reads return zero as on console.
- **Fixed blue/red/purple haloing & outlines around water and edges (#215 — ported from `larpcity/larp` #1816 by @hasmangreg & @ivorycrayon):**
  - Bounded host alias-pool overlaps to each pair's common console bytes scaled to host size (`LARP_ALIAS_OVERLAP_LIMIT`, default on).

### Stability, Crashes & GPU Device-Removed Prevention
- **Fixed GPU device-removed (`0x887A0005` / `0x887A0006`) & async-compute illegal state barriers (#206, #165, #220):**
  - Stopped `PreludeWork::Fills`, `card_constants_at`, and `own_use`/`own_back` from emitting graphics-only resource states (`GENERIC_READ`, `PIXEL_SHADER_RESOURCE`, etc.) on `D3D12_COMMAND_LIST_TYPE_COMPUTE` command lists, hardened compute enhanced-barrier sanitization, and added an **Async Compute Queue** toggle in **Settings → Advanced** (`LARP_ASYNC_COMPUTE=0` when off).
  - Ported 11 upstream stability fixes from `larp` / Clancy `v1.7.1`: cross-queue RT ordering (`rt_read`/`rt_write` in `Touch::meet`), `PERFORM_UPDATE` BLAS geometry/flag validation (`#5464`), owned `Shifts<B>` backing buffers + `VIEW_SLACK = 4096` for typed buffer views (`#5488`/`#5522`), post-refresh `HeapPass` stamp publication (`#5504`), relay-merge `write_mapped`/`take_stored` + off-lock shadow retirement (`#5122`/`#5470`), `wcheap` read-lock unlock guard (`#5466`), unaligned `Bytecode` reads in `create_stream` (`#5473`), `QueuedRequest` `IDStorageFile` lifetime pins (`#5461`), and `xasync` completion queue/routine retention (`#5490`).
- **Fixed pipeline compilation worker deadlock on low commit headroom (PR #209 adapted, thanks @Ioneelll):**
  - Moved `wait_for_commit_headroom` before popping work so workers `>= 2` never sleep while holding queued pipelines, exiting cleanly once bulk startup finishes (`COMMIT_LOW_BYTES = 2 GiB`, `RESUME_BYTES = 3 GiB`).
- **Faster & safer startup pipeline compilation (ported from `larpcity/larp`):**
  - Scales startup menu-hold workers up to 100% of logical cores capped by installed RAM (4 on 16 GB, 6 on 24 GB, 12 on 32 GB, 16 on 64 GB, 24 on >64 GB; extra burst threads exit once gameplay begins) and accepts `LARP_PRELOAD_THREADS` / `LARP_PRELOAD_CPU` alongside `LARP_PIPELINE_WORKERS`.
- **Fixed 8 GB VRAM FPS collapse after 15–20 minutes (#210 — PR #186 by @Pharex38):**
  - Restored `D3D12_RESIDENCY_PRIORITY_HIGH` on alias-pool heaps for `<10 GiB` GPUs (`LARP_RESIDENCY_ALIAS_POOL`, default on).
- **Fixed XeSS FG + NVIDIA Reflex sleeper contention (#224):**
  - Automatically pauses raw NVAPI Reflex while Intel XeSS Frame Generation runs its own XeLL pacer (`LARP_REFLEX_WITH_XEFG=1` opt-in override).
- **Fixed DLSS-G stuck recovery & out-of-VRAM error code (#205, thanks @ghosted111):**
  - Corrected `RESULT_WARN_OUT_OF_VRAM` from `24` (`eErrorExceptionHandler`) back to `39` (`eWarnOutOfVRAM`), fed persistent `dlssg_state() == None` failures into stuck-FG recovery, and logged `dlssg_rearm()` results.
- **Fixed MFG-Unlocker 3×/4× detection on RTX 20/30/40 (#198, thanks @ancodctrl):**
  - Detects loaded MFG-Unlocker DLLs so 3×/4× stays selectable on older RTX cards (`LARP_MFG_STREAMLINE_MOST=1` opt-out, while still honoring `stepped_down_max`).
- **Fixed live F10 frame-rate cap changes applying the previous value (#219, thanks @41437y):**
  - `apply_live_fps()` now applies the new interval immediately and guards against stale `SetFrameIntervalX` calls from the title during commit.
- **Fixed DirectStorage audio/streaming slowdown on busy CPUs (#185, thanks @zaafonin):**
  - Restored decompression worker priority to `THREAD_PRIORITY_NORMAL` (while keeping audio threads protected at `HIGHEST` / `TIME_CRITICAL`).
- **Slab backing for oversized ray-tracing BLAS (#158 — RT fix from PR #178 by @Jaerin):**
  - Added dedicated slab backing for oversized bottom-level RT acceleration structures while keeping `LARP_WAIT_PIPELINES` non-blocking by default.
- **Fixed 1 px-short borderless window when tearing is disabled (#207 — PR #196 by @endcerro):**
  - Stopped `LARP_NO_TEARING` and oversized swap chains from forcing the 1 px-short composed borderless mode (`LARP_BORDERLESS_COMPOSED=1` opt-in).
- **Cross-platform release zip entry paths (PR #179 by @endcerro):**
  - Release archives now use forward-slash `/` paths cleanly on Windows PowerShell 5.1.

## 0.5.2 — DLSS Frame Gen Pacing Fix, Explicit VSync, Deferred-List Crash Fix, RT Compaction, Weather Fix & Community PRs (No Full Shader Recompile)

Drop-in update over `v0.5.0`/`v0.5.1` with **zero shader-translator cache invalidation** (all `v0.5.0` compiled shaders stay intact; only the single particle light-atlas replacement shader `2561af9577c47289` recompiles):

- **Fixed DLSS Frame Generation pacing, camera jumpiness, random cut-outs & inflated FPS overlay (#156, #157, #161):**
  - Restored the proven Streamline 2-buffer swap-chain and tagging path (re-enabling RTX 50 hardware flip metering and eliminating the `v0.5.0` sync-present mutex sawtooth), with optional `LARP_SL_BUFFERS` (`2..=8`, default `2`).
  - Expanded the DLSS-G input copy ring (`COPY_SLOTS = 12`), persisted `slDLSSGSetOptions` step-down so Ada/Ampere cards never churn options per present, auto-promoted Reflex `Off -> On` while DLSS FG is active, disabled Streamline debug text, cleanly disabled DLSS-G during `ResizeBuffers`, and replaced fabricated generated-frame counts with a honest 5-present post-rearm grace window.
- **Explicit VSync toggle + Streamline DLSS-G VSync support (#145, thanks @thesedperson):**
  - Added a dedicated **VSync** toggle (`LARP_VSYNC=1`) beside **Allow Tearing** in **Settings → Graphics**.
  - Wired `is_vsync_support_available` from `slDLSSGGetState` and switched presents to `Present(1, 0)` when VSync is on and supported (including Streamline DLSS-G), logging `tearing`, `vsync`, and `sync_interval`.
- **Fixed background / minimized crash in `nvwgf2umx.dll` on deferred list threads (`0xC0000005`):**
  - Pinned every COM object pointer (`Pipeline`, `Resource`, `Heap`, `Signature`, query heaps, barriers, copy textures) recorded into deferred command lists (`thin.rs`) via `IUnknown::AddRef` until translation finishes or drops.
- **Fixed cars vanishing when shot/crashed & RT copy refusals (#158, #66, #164 — PR #154 by @NAJEMWEHBE):**
  - Preserved `Structure::compactable` across in-place RT acceleration-structure updates, kept custom user `LARP_*` environment overrides intact (#57), and added `pnpm` preflight checks to `build-release.ps1` (#128).
- **Fixed 32 GB RAM exhaustion during shader/pipeline compilation (#149, #129 — PR #153 by @NAJEMWEHBE):**
  - Bounded the pipeline blob writer queue (`min(256 MiB, commit_headroom / 8)`) with Condvar backpressure and shared a single D3D12 device across offline shader preparation.
- **Ray Reconstruction descriptor ring & tight-budget VRAM headroom (#114, #99 — PR #150 by @NAJEMWEHBE):**
  - Replaced per-frame `CreateDescriptorHeap` + destroy in RR G-buffer conversion with a persistent shader-visible descriptor heap ring, lazy optional guides, and reserved tight-budget VRAM headroom.
- **DLSS / CPU polish (#67, #88, #40 — PR #151 by @NAJEMWEHBE) & particle light-atlas `precise` restore (#106 — PR #152 by @NAJEMWEHBE):**
  - Monotonic `DLSS_MOST` (never transiently drops 4× on resume), non-finite/non-positive `pre_exposure` sanitization, direct `list7.OMSetDepthBounds` (no per-call `QueryInterface`), zero-alloc stack tag arrays in `streamline::tag()`, and restored 1,721 `precise` qualifiers on `2561af9577c47289.compute.hlsl`.
- **Automatic foreign `shader-replace` safety & PC Setup cleanup:**
  - Automatically falls back to the unreplaced translated shader if D3D12 refuses a root signature or PSO using a foreign/stale `shader-replace` override, and flags foreign shader packs in **PC Setup** with one-click **Remove foreign shaders**.
- **Experimental Dynamic Weather Fix (opt-in, off by default):**
  - Ported from `sov87/larp-weather-fix` & LarpCity PR #3715 (`@sov87`, `@maxdoorman`, GPL-3.0-or-later) with atomic 11-hook install and full rollback on partial failure. Enable under **Settings → Game → Dynamic Weather Fix (Experimental)** (`LARP_WEATHER_FIX=1`).
- **Launcher & XeSS UX polish:**
  - Clarified Intel's hardware 2× cap for XeSS Frame Generation on NVIDIA/AMD GPUs (3×/4× require Intel Arc), auto-clamped 3×/4× to 2× in the launcher for FSR and non-Intel XeSS, and removed the broken `Ray Tracing: Off` toggle (migrating legacy `rt: "off"` configs to hardware RT).

## 0.5.1 — Audio Crackling & Frame-Pacing Hotfix (No Shader Recompile)

Drop-in hotfix over `v0.5.0` with **zero shader-cache or PSO-cache invalidation** (all `v0.5.0` compiled shaders stay intact):

- **Fixed audio crackling regression on 6-core / busy CPUs:**
  - `placement::SetThreadPriority` now always preserves `THREAD_PRIORITY_TIME_CRITICAL` so the game's real-time audio mixer is never clamped down to `ABOVE_NORMAL` on `<=12T` CPUs.
  - Restored `THREAD_PRIORITY_HIGHEST` for `larp-apu` (Opus audio decode) and `larp-dsp` (FFT convolution reverb) on all CPUs so heavy render/translator threads never preempt audio.
- **Fixed frame pacing & micro-stutter across 30/40/60 FPS caps and 8C+ CPUs:**
  - Restored frame-cap `SPIN_MARGIN` from `250 µs` back to `1500 µs` (`1.5 ms`) to absorb Windows `sleep()` timer overshoot for smooth capped frame pacing.
  - Restored `larp-relay` (GPU submit) and `larp-land` (fence landing) worker priority to `ABOVE_NORMAL` on `<=12T` CPUs and full MMCSS `"Games"` on `>12T` CPUs instead of dropping them to `NORMAL`.
  - Ported LarpCity `#5602`: raised `fence_wait_detour` `WaitOnAddress` safety-net timeout from `1 ms` to `25 ms`, eliminating tens of thousands of spurious 1 ms OS timer wakeups per session.
  - Restored DirectStorage decompression workers to `BELOW_NORMAL` priority so streaming bursts never preempt frame submission or audio.

## 0.5.0 — Massive City CPU Speedup (+27%), Intel XeSS 3.0.2 (SR & FG), RTX 50 White Cutscenes Fix & NVIDIA Visual Overhaul

> **One-time shader recompile:** This release includes DXIL compiler optimizations and the RTX 50 auto-exposure fix, so your shader cache will rebuild once after updating (click **Prepare Shaders** before playing). All saves, settings, and runtimes stay intact.

### Major Performance (+27.1% CPU-bound City FPS)
Measured in symmetric alternating A/B runs vs `v0.4.15` on an RTX 3070 + 6C/12T CPU (Series S, RT Hardware):
- **City Spin (CPU-bound, 720p DLSS Ultra Perf):** `30.60 → 38.90 FPS` (**+27.1%**), 1% low `28.10 → 34.80 FPS` (**+23.8%**), median CPU frame prep `9.00 → 5.90 ms` (**−34.4%**).
- **City Spin (1080p DLSS Quality):** `28.70 → 31.20 FPS` (**+8.7%**), 1% low `26.00 → 28.70 FPS` (**+10.4%**), median CPU frame prep `9.60 → 5.10 ms` (**−46.9%**).
- **Prologue (GPU-bound, 1080p DLSS Quality):** `50.20 → 51.40 FPS` (**+2.4%**).
- **What's under the hood:**
  - Multi-threaded deferred command lists + true async compute queue enabled by default, batch-stealing `thin::submitted` with priority promotion, lock-free `HostHeap::make_from` / `resource::hosted` / `DONE_WAITERS`, and `WaitOnAddress` fence waits.
  - Zero-copy standing descriptor table fast path, `byte_views` SRV cache (~2,500 SRVs/frame), `HostList` MRU/dirty-mask tracking, minimal-span `SetRoot32BitConstants`, sharded barrier-aware heap-feed coalescing, O(1) wave-batched `mips_send`, and 128-byte unrolled AVX2 `safecopy`.
  - 6-core scheduler pack (bounded watch backoff, empirical 6-translator default, 4-class DirectStorage priority, ToolHelp32 D3D Background Thread throttling, `NtQuery` overlay telemetry) and 8 GB VRAM shield (cold-residency tuning + fixed `0x887A0001` illegal `SetResidencyPriority` on placed mips).
  - Shader compiler upgrades: OceanDrive `fold_simple_diamonds` + 4-lane descriptor loads, CFG simplification (`#3758`), parallel shader indexing, and cold-compile dedup (`#4434`).

### Intel XeSS 3.0.2 Super Resolution & Frame Generation (2×–4×)
- **Full Intel XeSS 3.0.2 support:** Works on **NVIDIA GPUs** as well as Intel/AMD. Includes **XeSS Super Resolution** and **XeSS Frame Generation (2×, 3×, 4×)** with **1-click Install XeSS** in the launcher (Play, Settings, and Runtimes, verified via pinned SHA-256).
- **Recommended Frame Generation:** In testing on NVIDIA GPUs, **XeSS Frame Generation** currently delivers the smoothest frame pacing and cleanest horizontal camera pans compared to DLSS FG and FSR FG.
- **Streamline DLSS-G overhaul:** Upgraded Streamline swap chains to 4 back buffers (`LARP_SL_BUFFERS`, default `4`), proxied direct command queue + DXGI factory, automatic NVIDIA Reflex On when DLSS FG is active, `use_markers_to_optimize = false`, `VALID_UNTIL_PRESENT` tagging, and validated camera/projection constants (`LARP_SLFG_NO_CAMERA=1` toggle) + Alt-Tab and map-screen auto re-arm (`#67`).

### Visual & Stability Fixes
- **RTX 50 white cutscenes / auto-exposure runaway fixed (PR #142 by @nuntax; fixes #39, #40, #54, #90, #115, #146):** Stops `narrow_raw_loads` from shifting leading components on wide `rawBufferLoad` calls, fixing solid-white 21:9 letterboxed cutscenes on Blackwell / 610.x drivers while keeping trailing-component trimming.
- **NVIDIA black objects, tree model swapping & flickering fixed (#109, #31, #63):** Retired 13 hand-written graphics-stage shader replacements that lacked the `#2811` `USER_ZERO` fix and added automatic stale-shader pruning during launcher updates (all 92 compute replacements remain active).
- **Unbounded commit charge during shader/pipeline compilation fixed (#129):** Throttles bulk pipeline compilation workers automatically whenever Windows available commit headroom runs low (plus `LARP_PIPELINE_WORKERS` override).
- **Ray-traced sunlight leaks indoors fixed (#66):** Applied `fast_trace_flags` only to TLAS ray queries instead of BLAS geometry.
- **Prevent display sleep & zombie headless window (#96, #121):** Keeps the display awake during gamepad play (`SetThreadExecutionState`) and exits cleanly if the game window handle is destroyed externally.
- **20-second stall stack dumps & clearer crash diagnostics (#122, #119, os error 1455):** Captures thread stacks at 20 s (before the title's 30 s watchdog kills the process), classifies `0xC0000005` watchdog exits and Windows pagefile OOM (`os error 1455`) accurately, and moves noisy `RT-HOST` messages off stderr (`#42`).

### New Launcher Controls & Polish
- **World & Performance sliders (applied live):** Draw Distance, Crowd Density, and Traffic Density under **Settings → Graphics** to cut CPU load in the city.
- **Allow Tearing toggle (#145):** Turn Off under **Settings → Graphics** (`LARP_NO_TEARING=1`) if you see horizontal tearing on non-VRR or hybrid laptop displays.
- **20 FPS cap option (#144):** Added `20` to FPS Cap choices (Play, Graphics, and F10 menu) for lower-end CPUs pairing a 20 FPS base with 2×/3× Frame Generation.
- **Subrender Workers clamped to 5–8 (#95):** Matches the runtime bitmask cap so selecting higher values never silently falls back to 5.
- **Launcher fixes:** Clear `Experimental` badges (`#79`), `dataDir` path warning (`#60`), fixed failure banner action buttons (`refineFailureNotice`), and merged community PRs `#74` (window restore) and `#82` (runtime download polish).

## 0.4.15 — Fixed v0.4.14 Package (Correct Game Executable)

- **v0.4.14 shipped an old `vodka.exe`:** the v0.4.14 download had the new launcher but a game executable from before v0.4.12. Ultrawide, DualSense triggers and haptics, DLAA / Ultra Quality, the City CPU Pack, the NVIDIA black-objects fix and the `mods` folder did not work, even though the launcher showed their options. This release ships the right `vodka.exe` with everything listed for 0.4.12–0.4.14. Update and everything works as described; no settings change is needed.
- **Release check:** both programs now carry a build ID, and the release script refuses to package an executable from any other build, so this cannot happen again. `vodka.exe` writes its build ID at the top of its log.
- **VI-Ultrawide credits** are back in `licenses\` (left out of the v0.4.14 zip).

## 0.4.14 — City CPU Pack (+7% FPS), DualSense Adaptive Triggers & Haptics, DLAA / Ultra Quality, Simple F9 Overlay

Drop-in update over `v0.4.13` with **zero shader-cache or PSO-cache invalidation**:

- **City CPU Performance Pack (+2.25 fps / +7.4% median in city A/B benchmark on RTX 3070, even larger on CPU-bound setups):**
  - **8-shard fed graphics heap (`#3859`):** eliminates global mutex contention across worker threads and copies upload bytes outside the lock.
  - **Pager refusal spin-loop backoff (`#3746`):** stops streaming threads from burning a full CPU core when VRAM budget saturates in the city.
  - **Intel `CLZERO` load-time binary patching (`#4648`):** replaces Xbox `clzero` zeroing loops with native x86-64 thunks on Intel CPUs instead of trapping via Windows VEH exceptions.
  - **Multi-threaded row-band texture detile (`#3635`):** splits large (>= 16 MiB) texture detiles across up to 4 threads.
  - **Faster decompression, audio & memory:** `libdeflate 1.27` (3x faster zlib), `libopus 1.5.2`, XMA 2-level O(1) VLC + `quant_table()`, and 256 MB arena page retention (`LARP_ARENA_KEEP`, default 256 MB).
  - **Direct GPU alias copies (`LARP_ALIAS_DIRECT`):** copies same-family aliased textures directly on the GPU; opt-in `LARP_ASYNC_COMPUTE=1` for true compute queue.
- **DualSense adaptive triggers, PS5 rumble, light bar & USB haptics (#48, #52, #55):** ported from LarpCity (`#1525`, `#840`, `#1380`, `#1672`) with launcher controls under **Controls** (adaptive triggers, trigger strength, light bar, USB haptics).
- **Native / DLAA and Ultra Quality upscaler modes (PR #46 by @endcerro):**
  - **Native / DLAA (1.0):** renders at full output resolution (DLAA on DLSS, Native AA on FSR). Series X only (hidden and safely clamped to Quality on Series S).
  - **Ultra Quality (0.77):** 1472x832 at 1080p, between Quality and Native, works on both profiles.
- **Simple F9 Performance Overlay:** pressing **F9** now cycles **Off → Simple** (compact 2-row corner HUD: FPS, frame-gen rate, frame time, and 1% low) **→ Full** (graph, lows, GPU, CPU, busiest thread, RAM, VRAM breakdown, pipelines) **→ Off**. `LARP_PERF_OVERLAY=mini` starts in Simple mode.
- **Controller tutorial pop-ups fix:** detects connected Xbox/XInput controllers at startup (matching PlayStation detection) so tutorial pop-ups show controller prompts instead of keyboard keys.
- **Smarter crash banner & launcher guard (#32):** GPU reset (`0x887A0005`) banners only suggest fixes not yet applied in PC Setup (with 1-click **Apply missing fixes** / **Open Graphics Settings** / **Open Logs Folder** buttons), and the launcher refuses to spawn `vodka-launcher.exe` recursively if mistakenly selected instead of `vodka.exe`.

## 0.4.13 — Ultrawide, CPU in the Overlay

- **Ultrawide support (#35):** new **Ultrawide** toggle in the Graphics page. With it on, the game renders at your monitor's own resolution (21:9 such as 3440x1440, 32:9 such as 5120x1440, or any other shape) with the HUD, menus and loading art laid out for it. This is [VI-Ultrawide](https://github.com/outcome/VI-Ultrawide) v0.1.9 by **outcome**, built into `vodka.exe`; thanks to outcome for it. Options (fixed resolution, FOV, HUD size) are in `ultrawide\uw-options.ini`. Off by default.
- **CPU in the performance overlay (F9):** VODKA's CPU use, the whole PC's, and the busiest thread as a share of one core (shown in orange from 90 %, where that thread limits the frame rate).

## 0.4.12 — Black Textures Fix, PC Setup, Mods Folder

- **Fewer black or flashing cars, faces, props and terrain on NVIDIA (#31, #36, #38):** ported LarpCity's fix (PR #2811) for an NVIDIA driver bug that hands some shaders an older draw's data, which got worse over a session and happens on every VRAM size. The shader cache is rebuilt once after updating.
- **New PC Setup page:** checks pagefile, NVIDIA shader cache profile, the GPU used on two-GPU PCs, hardware-accelerated GPU scheduling, driver, game files, controller remappers, overlays, RAM and disk, and the right settings for your VRAM (Series S; texture detail −2 on 6 GB cards). **Apply all recommended** fixes them in one go. Opens once on first start.
- **Import saves from LarpCity:** PC Setup finds LarpCity saves (or a folder you pick) and copies them in, backing up your VODKA saves first.
- **Mods folder:** `.dll` / `.asi` mods in `mods\` beside `vodka.exe` load before the game starts (ported from LarpCity; `.asi` files beside ViceHook are left to it; `LARP_NO_MODS=1` turns it off).
- **MFG-Unlocker menu no longer pops up on first start:** VODKA already configures it; open it with its hotkey when you need it.
- **Clearer crash messages:** `0xE06D7363` crashes now say what failed with a hint, and crashes while preparing shaders get their own advice (click Prepare Shaders again; it continues where it stopped).
- **NVIDIA only:** VODKA is now stated as NVIDIA-only. AMD users: please use LarpCity's AMD build.

## 0.4.11 — Series S at 4K Crash Fix

- **Series S no longer crashes at start with a 4K output (`0x80000003` at `+0x247af2d`):** switching the console profile to Series S after playing on Series X (which saves a 3840x2160 output), or choosing 4K on Series S, crashed the game right away. VODKA now sizes the title's back-buffer memory for 4K on both profiles.

## 0.4.10 — Update Mirror

- **Updates keep working when GitHub is down:** the launcher checks GitHub first and falls back to the mirror at [git.gtahub.st/skuza/vodka](https://git.gtahub.st/skuza/vodka) when GitHub cannot be reached or the download fails. Each download is still checked against the `SHA256SUMS.txt` of the release it came from.

## 0.4.9 — Foliage Vertex Explosion Fix

- **No more vertex explosions on palms, plants and ground cover (#16):** the four hand-written mesh shader replacements added in v0.4.6 (`adc5c689`, `89a62261` foliage, `a6a6702e` ground cover, `b7a81f5b` PBR mesh) are no longer shipped, and `vodka.exe` skips them even if an older copy is still in `shader-replace\` (the launcher update only adds files); the layer's own translated shaders are used for them again. The foliage ones mixed up meshlets in packed groups, so some triangles joined vertices from the wrong meshlet. Thanks to @dliedke for narrowing it down.

- **Clearer crash message (#12, #15):** when VODKA itself stops on an internal error, the launcher now says so and shows where, instead of blaming VRAM, the pagefile or the GPU choice.

## 0.4.8 — Borderless Letterboxing on 16:10 & Ultrawide, Community & Support Links

- **Borderless fullscreen keeps the picture's shape (PR #22 by @SixEyedVixen):** on monitors that are not 16:9 (16:10 such as 2560x1600 or 1920x1200, ultrawide such as 3440x1440), borderless mode no longer stretches the 16:9 picture. The game window is sized to the picture and centred, with black bars over the rest of the monitor; the bars hide when the game is minimized and follow the window to another monitor or after a display or scaling change. 16:9 monitors behave as before. `LARP_BORDERLESS_STRETCH=1` brings back the stretched picture. Not applied under Wine.
- **Launcher:** new **Join Fluxer** (VODKA community server) and **Support VODKA** (Ko-fi) buttons at the bottom of the sidebar, above the version card. They open in your default browser.
- **README:** links to the [VODKA Fluxer server](https://fluxer.gg/KWtkSeP9) and [Ko-fi](https://ko-fi.com/skuza).

## 0.4.7 — AMD RX 9070 XT `amdxc64.dll` Crash Fix, Async Opus/DSP Audio Crackling Cure, O(1) XMA Cursor & Fixed Launcher Crash Log Reader

Drop-in stability & audio hotfix over `v0.4.6` built with **Fat LTO (`x86-64-v3`)** and `vodka-launcher.exe` `0.4.7`:

- **AMD RDNA4 / RX 9070 XT `amdxc64.dll+0x861b9f` Crash Fix (Issue #8, LarpCity `#1723`):**
  - `getDimensions` on descriptor-heap buffers now uses a dedicated non-uniform handle (`size_view_handle` in `lower.rs`), `merge()` keeps uniform and non-uniform heap-handle indices apart (`heap_index_kinds` in `opt.rs`), and `fold_uniform_wave_reads` no longer clears `nonUniformIndex` on handles feeding `getDimensions`. Fixes the repeatable `0xC0000005` (`read 0x8`) crash in `amdxc64.dll` during shader compilation on RX 9070 XT (Adrenalin 25.x / 26.x).
- **Audio Crackling Fix — Async Opus Decode & DSP Reverb + O(1) XMA Reads (Issue #7, LarpCity `#3858` & `#3828`):**
  - **Async Opus & DSP Convolution (`apu.rs`, `dsp.rs`, `LARP_AUDIO_ASYNC`, default on):** Moves Opus packet decoding (`1..=4` `THREAD_PRIORITY_HIGHEST` workers) and 1024-frame FFT convolution reverb (`1..=2` `THREAD_PRIORITY_HIGHEST` workers) off the title's real-time audio mixing thread, preventing audio crackles during frame pacing or streaming spikes.
  - **O(1) Sequential XMA Frame Cursor (`xma.rs`, `audio.rs`):** Adds `PacketCursor` to carry the within-packet frame index across sequential XMA reads instead of rescanning from `first_frame_bit` on every frame (`O(N^2)` → `O(1)`).
- **Fixed Launcher Crash Log Lookup (`launcher/src-tauri/src/process.rs`, Issue #9):**
  - Fixed `read_recent_crash_tail` resolving `data\data\7952987A\crashes.log` instead of `data\7952987A\crashes.log`, so exact `0x80000003` offsets (like `+0x2237178` missing/corrupt `appdata0.rpf`) and faulting DLLs are now diagnosed reliably.

## 0.4.6 — Live Mid-Game KBM/PS5/Xbox Button Prompts, Native PS5/DS4 Controller Support (No SDL3 Needed), Crash Diagnostics & LarpCity Stability/Streaming PRs (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.5` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)** and `vodka-launcher.exe` `0.4.6`:

- **Live Mid-Game Auto-Switching Button Prompts (`Prompts = auto` — KBM ↔ PS5 ↔ Xbox, ported from LarpCity `#3135`):**
  - Embeds PC key caps, PlayStation symbols, and stock Xbox icons together into a single live Scaleform icon movie (`larp_live.LiveIcon`) with an `ApplicationDomain.getDefinition` detour, so **every prompt already on screen** (HUD, instructional buttons bar, weapon wheel, map, settings, doors, vehicles, QTEs) switches live on the very next frame based on the last active input device, with stick-drift filtering and a 4-count raw mouse motion threshold so bumping the desk doesn't flip prompts.
- **Native Windows HID PlayStation Controller Support (`gameinput/playstation.rs`):**
  - DualSense, DualSense Edge, DualShock 4, and Sony Wireless Adapter now work out of the box over **USB and Bluetooth** with **zero `SDL3.dll` required** (automatically falls back to native HID whenever SDL3 is not installed or doesn't claim the pad), fixing "No controller input" reports on PS5/PS4 pads.
- **Ported LarpCity Stability & Streaming PRs:**
  - **`#3033` (`fence.rs`, `queue.rs`):** Held queue `Wait`/`Signal` entries now retain a COM reference (`FenceRef`), preventing `0xC0000005` use-after-free crashes when a fence is released while queued.
  - **`#3951` (`dstorage.rs`):** Per-worker `ReOpenFile` handle pool eliminates Windows `FILE_OBJECT` lock serialization across storage workers (~4× faster parallel archive reads during loading and driving).
- **Friendly Crash Diagnostics in VODKA Launcher (`launcher/src-tauri/src/process.rs`):**
  - Automatically reads `data\7952987A\crashes.log` on non-zero exit and displays plain-English causes & fixes for `0xC0000005`, `0x887A0005`/`0x887A0006` (GPU device removed), `0xC0000409` (`WaterTarget`/iGPU/pagefile), `0x80000003` (exact `+0x...` game assertion offsets), and exit `78` (unsupported GPU).
- **Known Issue:**
  - **Glass RT reflections (#5):** Jason's body/clothes are missing in glass ray-traced reflections (only hair/cap/beard silhouette appears); tracked in [#5](https://github.com/skuza-oss/vodka/issues/5).

## 0.4.5 — HDR10 Output, Ray Tracing Off Moved to Advanced & Missing `shader-replace` Pre-Launch Guard (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.4` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)** and `vodka-launcher.exe` `0.4.5`:

- **HDR10 Output (`hdr = on` / `LARP_HDR=1`, ported from Darner/bandaid):**
  - Queries Windows HDR display luminance via `IDXGIOutput6` (`XDisplayTryEnableHdrMode`), sets `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020` + HDR10 static metadata on 10-bit swap chains, and falls back cleanly to SDR when Windows HDR is off.
  - Handles two-plane HDR10 presentation (Series S HUD plane over HDR10 scene) with sRGB→BT.2020→PQ UI conversion at configurable paper white (`LARP_HDR_PAPER_WHITE`, default 150 nits), PQ-encodes the in-game `F9`/`F10` overlays, and wires `TRANSFER_PQ` into FSR Frame Generation.
  - Selectable via **VODKA Launcher** (**Settings → Graphics → HDR10**), the in-game **F10 → Picture** menu, `settings.ini` (`hdr = on | off`), or `LARP_HDR=1`.
- **Moved Ray Tracing Off to Advanced (`launcher`):**
  - Removed **Ray tracing** from the **Play** screen Quick Settings and moved it to **Settings → Advanced** with a clear warning, since the title relies on hardware RTGI/reflections and turning RT Off causes broken indoor lighting and blown-out bloom.
- **Friendly Missing `shader-replace` Pre-Launch Check (`launcher`):**
  - Validates that the `shader-replace` folder exists beside `vodka.exe` before launching and shows a clear message telling users to extract the full `vodka-win64.zip` archive instead of failing with exit code 1.

## 0.4.4 — Redesigned VODKA Launcher UI (Downhill Revived-Style Shell, Archivo Typography & Interface Scaling) (0% Shader & PSO Cache Impact)

Drop-in launcher update over `v0.4.3` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact; `vodka.exe` runtime is identical to `v0.4.3` Fat LTO `x86-64-v3`):

- **New Downhill Revived-Style Launcher Shell (`launcher/src/shell.css`, `main.ts`):**
  - Clean sidebar rail with the VODKA wordmark and a persistent footer bar holding live status, **Prepare Shaders**, and the **Play / Stop** button.
  - Bundled **Archivo** webfont (`archivo-latin.woff2` / `archivo-italic-latin.woff2`, SIL OFL) and rebuilt layout strictly using the 14 existing theme tokens so every color theme continues to sync seamlessly.
  - Redesigned **Play** screen quick-settings rows, live FPS/stats panel, unified page headers, and cleaner **Settings** tab bar.
- **Interface Size / WebView Zoom (`Appearance → Interface size`):**
  - Added live UI scaling powered by Tauri's `getCurrentWebview().setZoom(...)` (with `core:webview:allow-set-webview-zoom` capability) and updated default window dimensions (`1040×700`, minimum `820×560`, dark `#0c0b0a` background on startup to prevent white flash).

## 0.4.3 — HDR-Safe AMD RCAS/CAS Sharpening (Replacing NIS) + Native Hybrid Rockstar PC Keyboard & Mouse + PC Key-Cap Prompts (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.2` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, `384/384` unit tests passing, and `vodka-launcher.exe` `0.4.3`:

- **HDR-Safe AMD RCAS & CAS Sharpening (`larp-gpu/sharpen.rs`, replaces NVIDIA NIS):**
  - Dropped NVIDIA NIS (`nis/` removed) and added native compute shaders for **AMD FidelityFX RCAS** (default — analytical anti-ringing lobe bounds + single-pixel denoise damping for RT/DLSS) and **AMD FidelityFX CAS** (3×3 contrast-adaptive micro-contrast), selectable live via **VODKA Launcher** (**Settings → Upscaling & Frame Gen**), the in-game **F10 overlay**, `settings.ini` (`upscaler_sharpener = rcas | cas`), or `LARP_SHARPENER`.
  - Both shaders wrap linear pre-tonemap HDR in a hue-preserving perceptual Reinhard transform with a local neighborhood radiance ceiling, eliminating NIS's dark halos, shimmering midtones, and bloom blowups.
  - Default upscaler sharpening is now subtle **`0.2` HDR-safe RCAS** (`Auto (0.2)`), easily adjustable (`0.1`–`1.0`) or disabled (`Off`) live.
- **Native Hybrid Rockstar PC Keyboard & Mouse Support (ported from `CNF-Mouse-Keyboard`, `Night6767/NativeKeyboardandMouse`, `Darner`, and `larpcity/larp`, GPL-3.0-or-later):**
  - **Surgical Native RAGE Action Bridge (`larp-hle/native_actions.rs`):** Scroll-wheel weapon switching (`WheelUp`/`WheelDown` on foot and in Weapon Wheel, leaving Map zoom & Menus untouched), `H` headlights without ducking, `G` quick-throw / detonate explosives, `X` swap camera shoulder while aiming (suppresses jump), `Ctrl` underwater dive, `RMB` car/boat drive-by aim without braking or opening Weapon Wheel, and **0 ms** instant minigame right-stick detection (lockpicking, hotwiring, fishing).
  - **Per-Seat Driving, Boats, Aircraft & Smart Camera Auto-Center (`larp-hle/vehicle.rs`, `mouselook.rs`):** Land vehicles (`W`/`S` gas/brake, `Shift`/`Ctrl` lean, `Space` handbrake, `LMB` fire, `RMB` aim), boats (`Space` stays boat-to-boat jump), Cinematic Camera (`Space` Auto Drive, `LMB`/`RMB` speed), aircraft (`Q`/`E` rudder yaw, `Space` fire), wheelchair detection, and `VehicleAutoCenter = auto` (1.5 s GTA V PC free-look hold, `F8` cycles live).
  - **PC Keyboard Key-Cap & PlayStation Button Prompts (`larp-game/prompts.rs`, `Prompts = auto`):** Replaces on-screen Xbox icons with crisp vector PC key caps dynamically matching `bindings.ini` (switchable to `auto`, `keys`, `xbox`, or `playstation`).
  - **Live `F10 → Controls` Editor & Upgraded Launcher Keybinds Tab (`menu.rs`, `bindings.rs`, `launcher`):** Live in-game rebinding (including `Mouse1`–`Mouse5` and `CapsLock`) with atomic saves, `0xE000` extended scan codes, Settings header/separator hover skip & scroll-edge clipping, controller coexistence without stationary mouse stealing focus, automatic default `bindings.ini` creation, and `Classic` in-game controller scheme reminders.

## 0.4.2 — Borderless Fullscreen Default, Window Modes & Alt-Tab Pipeline Compilation Fix (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.1` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, `274/274` unit tests passing, and `vodka-launcher.exe` `0.4.2`:

- **Window Modes (`Borderless Fullscreen` default + `Windowed`) — ported from `larpcity/larp` (`#116`, `#804`, `#1650`, `#2533`):**
  - Launches into **Borderless Fullscreen** by default with Direct Flip / Independent Flip (MPO), G-SYNC/VRR support, and instant Alt+Tab.
  - Added **Window mode** (`Borderless` | `Windowed`) to the **VODKA Launcher** (**Settings → Graphics**), the in-game **F10 overlay** (live switching, `When::Now`), `settings.ini` (`display_mode`), and `LARP_DISPLAY_MODE` env var, while keeping **Alt+Enter** instant toggling in sync.
  - Added **Per-Monitor DPI v2** borderless placement (`PerMonitorDpiAwareness`) so 125%/150%/200% Windows scaling places borderless windows at exact physical monitor pixels, plus oversized-swapchain / Composed Flip `WM_ACTIVATE` topmost Z-order handling so Alt+Tab never gets trapped behind the game.
- **Fixed Alt-Tab Pipeline Compilation Slowdown on Windows 11 (`larp-hle/runtime.rs`, `larp-gpu/pipeline/make.rs`):**
  - Opted the process out of `PROCESS_POWER_THROTTLING_EXECUTION_SPEED` (Windows 11 EcoQoS / background CPU throttling) in addition to `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`.
  - Opted `larp-pipelines-*` compile workers out of `THREAD_POWER_THROTTLING_EXECUTION_SPEED` and kept them at `THREAD_PRIORITY_NORMAL` during bulk startup/loading pipeline compilation (`HOLD` / `AT_PHASES`), automatically dropping back to `THREAD_PRIORITY_BELOW_NORMAL` once gameplay begins so Alt-Tabbing to a browser no longer starves pipeline builds.

## 0.4.1 — Fixed Warm-Start & Startup Blocky Shadows + DLSS Ray Reconstruction Car-Window & Denoiser Fixes (0% Shader Cache Impact)

Drop-in update over `v0.4.0` with **0% DXIL shader-cache invalidation** (all 25,689 translated shaders stay cached; static-sampler PSO blobs re-save once on first launch via NVIDIA's driver cache). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, `211/211` `larp-gpu` + `larp-game` unit tests passing, and `vodka-launcher.exe` `0.4.1`:

- **Warm-Start Blocky Shadows & Scrambled Static Samplers Fix (ported `larpcity/larp` `#1858` + `#3431`):**
  - Added [samplers.rs](crates/larp-gpu/src/pipeline/samplers.rs) priming all **27** static samplers in a fixed deterministic order right after `D3D12CreateDevice` on Windows NVIDIA and hashing their hardware table places into PSO blob names — permanently fixing warm-start blocky shadows and sampler mismatches across launches.
- **First-30s Blocky / Missing Shadows Fix (`pipeline/host.rs`):**
  - Kept depth-only shadow-map / static shadow-cache passes (`NumRenderTargets == 0`) synchronous while leaving depth-tested color world geometry (`NumRenderTargets > 0`) asynchronous, preventing dropped shadow casters during initial shadow-cache population.
- **DLSS Ray Reconstruction Car-Window Red Artifact & Shadow Grain Fix (`run.rs`, `larp-game`, `dlss.rs`, `rr.rs`, `rr/convert.rs`):**
  - Stopped automatically disabling the title's shadow and reflection spatial denoisers under `ray_reconstruction = on` (eliminating red/salmon car-window reflection blotches, stationary shadow grain, and `-16%` to `-34%` reflective-scene GPU regressions; `LARP_TITLE_DENOISERS=0` / `=reflections` kept as opt-in switches).
  - Wired `DLSS.Input.Bias.Current.Color.Mask` into DLSS Ray Reconstruction (preferring the title's reactive transparency mask with a computed `R8_UNORM` bright-specular reactive fallback).

## 0.4.0 — Open-World Performance Sprint (+19.7% City FPS vs LarpCity v1.2.6-rc.2), DLSS Ray Reconstruction, Lock-Free Recording & Water Foam Fix

Major performance, visual quality, and correctness release built with **Fat LTO (`x86-64-v3`)** and `_Mtx_init_in_situ` verified:

> **Note:** Because `v0.4.0` includes the `#3145` DXIL optimizer and water-foam shader fixes, shaders will re-translate once on first launch (or ahead of time via `vodka.exe prepare-shaders`). Your saves, settings, and runtimes are untouched.

- **Open-World CPU & GPU Performance Sprint (`larp-gpu`, `larp-formats`, `larp-hle`, `apps/larp`):**
  - **Lock-Free Recording & Sharded Hot Maps (`subrender.rs`, `draw.rs`, `list.rs`, `passes.rs`, `texevents.rs`):** Sharded hot lookup maps, cached `DispatchMesh` List7 recording paths, and eliminated recording-thread mutex contention — cutting dense open-world City CPU frame prep by **38.1%** (`3.9 ms` vs `6.3 ms` on `LarpCity v1.2.6-rc.2`).
  - **GPU Queue Overlap & Coalesced Uploads (`host.rs`, `heapfeed.rs`, `fence.rs`, `mips.rs`):** Coalesced graphics uploads, early copy-fence dispatch, deferred detiling, `mimalloc` global allocator, **AVX2 BCPack** texture decompression, and 2-worker XMA audio decoding (`#2458`).
  - **DXIL Shader Optimizer (`larpcity/larp` `#3145`, `#3096`, `#3121`, `#1965`):** Multi-pass bitcode optimizer (`opt.rs`) + updated hand-written compute shader replacements (`111` signed `.dxil` total, including `b1317a69b11072be`).
- **DLSS Ray Reconstruction & RTX 20/30 INT8 Acceleration (`larp-gpu`, `vodka-launcher.exe` `0.4.0`):**
  - Ported **DLSS Ray Reconstruction** (`PR #930`, `rr.rs` + G-buffer conversion) and RTX 20/30 **INT8 DLSS-G acceleration (`dlssg_sm86`)** with full launcher & `scripts/get-runtimes.ps1` support.
- **Expanding Water Foam Bug Fix & Upstream Water/SSR Fixes (`larp-shader`):**
  - **Water Foam Simulation Fix (`bitcode.rs`, `lower.rs`):** Guarded `v_mul_legacy_f32` (`0.0 * ±Inf` / `0.0 * NaN` always returns `0.0`), expanded `strict_fp_insts()` across the full backward dataflow cone of `dx.op.isSpecialFloat.*` / `ORD` / `UNO` and non-finite producers/consumers (`ShallowWaterSim:CS_SweepX/Y/Sweep`, `PS_FoamIntensity`, `PS_InteractionFoam`), and preserved the `< 1.0` clamp in `fract()` under `fast_fp` (`ShallowWaterSim:CS_AdvectionStep`) — fixing the expanding white foam band covering open water.
  - **Upstream Water/SSR Fixes:** Ported `larpcity/larp` `#3251` (`rcp_quantized`/`rcp_rounded`, fixing 4×4 water/glass SSR squares on NVIDIA) and `#3531` (`CS_CullWaterPatchesUsingCalmingInfo` + plane-shot idle LDS read fault). All `148/148` `larp-shader` unit tests pass.

### Benchmark Summary (`v0.4.0` vs `LarpCity v1.2.6-rc.2` — Back-to-Back Warm Runs)
Measured on **RTX 3070 8 GB + Ryzen 5 7600**, Xbox Series S preset, **1920×1080 DLSS Quality (Preset K)**, **Hardware Ray Tracing ON**, **Native / Frame Generation OFF**, 8 workers, `-NoCardTimes`:

| Benchmark | **VODKA v0.4.0** | LarpCity `v1.2.6-rc.2` (`06c7b857`) | Gain |
| --- | ---: | ---: | ---: |
| **City — Median (120 s open world)** | **`30.4 fps`** (`33.0 ms`) | `25.4 fps` (`39.4 ms`) | **+19.7%** (`+5.0 fps` / `-6.4 ms`) |
| **City — Matched Draws (`8.4k–9.1k`)** | **`29.8 fps`** | `26.0 fps` | **+14.6%** (`+3.8 fps`) |
| **City — 1% Low (p99 frametime)** | **`23.4 fps`** (`42.8 ms`) | `20.4 fps` (`49.1 ms`) | **+14.7%** (`+3.0 fps`) |
| **City — CPU Frame Prep** | **`3.9 ms`** | `6.3 ms` | **-38.1%** (`-2.4 ms`) |
| **Prologue — Median (best of 2 `rc.2`)** | **`47.0 fps`** | `43.2 fps` | **+8.8%** (`+3.8 fps`) |
| **Prologue — 1% Low (p99 frametime)** | **`36.2 fps`** | `33.0 fps` | **+9.7%** (`+3.2 fps`) |
| **Prologue — Peak VRAM** | **`6,122 MB`** | `6,414 MB` | **-292 MB** |

## 0.3.2 — Phone/Map/Shirt Streaming Fix, DLSS MIP Bias, Boxon CPU/Bandwidth Turbo, First-Person View & DualSense Touchpad (0% Shader & PSO Cache Impact)

Drop-in update over `v0.3.1` with **0% shader-cache and 0% PSO-cache invalidation** (keeps your entire warm shader/PSO cache, saves, settings, and runtimes). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, and **234+ unit tests passing**:

- **Phone/Map Stall & Stuck Low-Res Shirt/Textures Fix (`larpcity/larp` `#2411`, fixes `#2026` & `#2062`):**
  - Preserves the native `3977 MB` total streaming pool on 8 GB GPUs while still scaling category targets (`2416 MB`), reserves large-block costs before allocation, and allows existing small-page slots to be reused at the budget limit — fixing black/delayed in-game phone & map screens and character clothing/world textures getting stuck blurry.
- **Automatic DLSS/FSR Texture Sharpness (`larpcity/larp` `#2018`, `LARP_MIP_BIAS`):**
  - Applies NVIDIA's official `log2(render_w / display_w) - 1.0` sampler LOD bias (`auto`, `auto-soft`, or explicit float; `LARP_MIP_BIAS=0` to disable) while DLSS/FSR is active so textures stay crisp under DLSS Quality.
- **Black Phone Photos & Heap Leak Fixes (`larpcity/larp` `#2259`, `#1836`, `#1903`):**
  - Brackets `copy_into_block` readbacks with `COPY_SOURCE` Enhanced Barriers (fixing black in-game phone camera photos on AMD), evicts per-heap caches when descriptor heaps are destroyed (`#1836`), and computes F9 1%/0.1% frame-time lows consistently in O(N) (`#1903`).
- **City CPU, Write-Watch & Copy-Queue Turbo (`Androtim/MiniXS` `#482` / `CaullenOmdahl/Boxon` + `larpcity/larp` `#1066`, `#1073`, `#1161`, `#1566`, `#1602`, `#1926`, `#2158`, `#2159`, `#2167`):**
  - 64-way address-striped `watch.rs` (`JOURNALS[64]`, `WRITE_WATCH_LOCKS[64]`, two-level lock-free `PUBLISHED` bitmap, off-lock VEH block opening) + single-pass mapped-view alias lookup (`#1926`).
  - 4 KiB sub-page dirty tracking (`LARP_DIRTY_4K`) + 2 MiB `cold_skip` (`LARP_COLD_SKIP`) cutting shadow upload bandwidth, plus hybrid 1.5 ms frame-pacing spin tail (`frame.rs`) and dynamic `avrt.dll` MMCSS `"Games"` worker boost (zero static import).
  - Early copy-fence signaling during prep (`#1161`), preordered disjoint copy streaming (`#1066`/`#1073`), coalesced `heapfeed` copy regions (`#1602`), seqlock `finals` bounds (`#1566`), sorted-cursor RT instance scan (`#2167`), and retained allocator/query capacities (`#2158`/`#2159`).
  - **Measured gains (even before Fat LTO):** Prologue 1% low jumped to **`36.70 fps`** (new all-time record, **+11.30 FPS vs v0.2.2**), `3000–4500` draws broke **`40.70 fps`**, `cpu_med` hit **`2.90 ms`**, and City `7000+` draws 1% low jumped to **`27.60 fps`** (with `LARP_CARD_TIMES=1`).
- **HLE Stability & QOL Pack (`larpcity/larp` `#86`, `#2151`, `#2215`, `#2217`, `#2287`, `#2392`, `#2485`, `#2514`):**
  - **First-Person View Toggle (`#86`):** Toggle first-person camera via **`F7`**, the **`F10` menu**, or `LARP_FIRST_PERSON=1` (diagnostic capture moved to `F6`).
  - **DualSense / DualShock 4 Touchpad (`#2485`):** Touchpad click now maps cleanly to `VIEW` (camera/interaction).
  - **Keep Compiled Pipelines on Exit/Restart (`#2514`)**, zero-alloc keyboard polling (`#2151`), `ID3D12Fence::SetEventOnCompletion(NULL)` blocking (`#2215`), `XTaskQueueTerminate` & `XAsyncGetStatus` race fixes (`#2217`/`#2287`), and `xmem` placeholder joins (`#2392`).

## 0.3.1 — Black Close-Up Terrain & Streamed Texture Fixes (0% Shader Cache Impact)

Fixes black ground/terrain textures appearing up close (and intermittent black placed-texture slots) with **zero shader-cache invalidation**:

- **First-Filled Mip Level View Clamping (`LARP_FILLED_LEVELS`, default ON; `=0` to disable) — ported from `DropItLikeItsHot` (`RicerBoy/DropItLikeItsHot`) / `larpcity/larp` `#764`:**
  - When a placed texture's finer mip levels (`mip 0`/`mip 1`) have unmapped pages that would otherwise sample as zeros (rendering normal from afar on coarse mips, then black up close), views now clamp to the first mip level whose bytes are all present (`shown_from`) and re-check every 8 frames (`filled_watch`) to automatically upgrade the slot once finer mips arrive.
- **Placed Descriptor Remake & Pending Heap Queue Fix — ported from `larpcity/larp` `#939` + `Androtim/MiniXS` `#469` / `#471`:**
  - Fixes a `normalize_placed_desc()` interaction where re-placing a texture of the same shape at the same address reused the prior normalized descriptor key, causing `mirror` / `texture_drain` to skip rebuilding the D3D12 SRV before `unmake_shown` nulled the old texture's slot (black squares/ground patches).
  - `placed_record()` and `texture_drain()` now force `descriptor::remake()`, and `remake()` shares `with_host_or_pending()` so slots written before a shader-visible heap materializes are queued in `heap.pending` instead of silently dropped.
- **DirectStorage Unrun Mip-Read Cleanup — ported from `larpcity/larp` `#2231`:**
  - Calls `larp_gpu::mips::landed(into, false)` whenever unrun mip reads are dropped in `close_lane` or early-return `queue`, preventing leaked transient mip buffers and stuck `reads_pending` state.

## 0.3.0 — Major FPS & 1% Low Overhaul, Audio Crackling Cure, RAM/VRAM Leak Fixes, Fat LTO + PGO & Themed Overlays

Massive performance, stability, audio, memory, and UX release built with **Fat LTO + real Prologue/City Profile-Guided Optimization (`x86-64-v3`)**, integrating verified fixes from upstream `larpcity/larp` (GPL-3.0-or-later) and **GIMZZY v3.0.0** (GPL-3.0-or-later):

- **Audio Crackling Cure (`larp-hle` — ported from GIMZZY v3.0.0):**
  - Elevated the XMA decoder thread to `THREAD_PRIORITY_TIME_CRITICAL` with Windows MMCSS `"Pro Audio"` registration (`critical=true mmcss=true`) and preserved Windows wake priority boosts (`LARP_PRIORITY_BOOST=keep`).
  - Enabled x86_64 MXCSR Flush-to-Zero + Denormals-Are-Zero (`0x8040`, default ON; `LARP_DENORMALS=keep` to opt out) on all title and audio threads to eliminate denormal CPU spikes.
  - Added a 60 ms decoded-ahead XMA lead buffer, pooled `(VecDeque<i16>, Vec<i16>, Vec<u8>)` audio scratch wired to VODKA's `xma::read_frame_into()`, non-blocking `try_lock()` instant refill in `advance_read()` (with ring wrap fix), 50 ms `dry_since` underrun hold + `refill` resume, and pooled `OpusDecoder` instances in `apu.rs`.
- **RAM & VRAM Leak Fixes + Hitch Elimination (`larp-gpu`, `larp-hle` — GIMZZY v3.0.0 + upstream `#1017`, `#1403`, `#1549`, `#1585`, `#1717`):**
  - Added NVIDIA DXCache working-set trimmer (`drivercache.rs`, `LARP_DRIVER_CACHE_TRIM`, default ON) using `VirtualUnlock` — reclaimed up to **2,992 MB (~3.0 GB)** of system RAM working set in live open-world runs.
  - Added non-blocking `sweepfree` retirement (`LARP_SWEEP`, `LARP_BURY_LAG=64`) eliminating multi-second GPU settle hitches, and `cardwait` (`LARP_CARD_WAIT`) with 1 s wait slices and device-removal watchdog.
  - Gated diagnostic `PLACED_RAW`/`PLACED_TWINS` tables behind `#[cfg(feature = "diagnostics")]`, normalized placed descriptors with an unconditional 1M ownerless cap, and added a lock-free epoch-validated per-frame placed-view shape ring (`LARP_VIEW_SHAPES`).
  - Ported size-segregated texture heaps (`#1017`, preserving VODKA's 32 MiB compact mode), 16 MiB GPU-owned copy slabs (`#1717` `ownedslab.rs`), 4-arena idle staging cap (`#1403`), DirectStorage RAM-capped workers & exact 48-byte store keys (`#1549` + GIMZZY `dstorage/store.rs`), and BCPack/XMA/Opus/DSP scratch reductions (`#1585`).
  - Peak Prologue VRAM dropped by **>1.0 GB** (`7428 MB` → **`6415 MB`**); City open-world peak VRAM sits at **`5867 MB`** on RTX 3070 8 GB with Hardware RT ON.
- **CPU, GPU, DXR & Compute RT Performance (`larp-gpu`, `larp-formats`, `shaders/replace`):**
  - Optimized **81 compute-only RT & shadow HLSL replacements** (removed release `u252` counter atomics in all 6 `RaytraceVBuffer` shaders — dropping the #1 RT shader `6d7fe7745ab9c6d8` from `1.442 ms peak / 0.425 ms avg` to `< 0.10 ms`; added 253 `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` flags across 48 `RayQuery` shaders; kept all vertex/mesh/pixel `SV_Position` untouched). All 110 `.dxil` validated with Windows SDK `dxil.dll`.
  - Ported `#1444` 2 MiB VRAM `LiveSlab` + `RwLock` fast path + `INSTANCES` `Load4` + scoped UAV barriers, plus `LARP_RT_FAST_TRACE` (`PREFER_FAST_TRACE` for TLAS & static BLAS).
  - Ported scoped Enhanced `D3D12_BUFFER_BARRIER`s, `#1477` 64→1 group-aggregated clamp atomics, `#1437`/`#1447`/`#1459`/`#1526`/`#1713`/`#1716` (CLOCK-pinned RTV/DSV cache, seqlock `regions.rs`, `OnceLock` plans, macro-tile LUT detile/tile), `#1712` pre-decoded `[u64; 4]` records & lock-free `mirror_sampler_fast`, `#1432` chunk-stealing `WideBatch`, `#1400` `IN_AIR` fast path, `#1700` single-pass store classifier, `#1640` non-blocking quad-mask base-PSO fallback, and `#1684`/`#1719` sharded parallel PSO blob writers + 256-bucket `DiskIndex` (**world entry dropped from `52.4 s` → `42.4 s`**).
  - Ported GIMZZY `sendprep` (`LARP_SEND_AS_PREPARED`, splitting heavy submissions into up to 3 dependency-closed groups for up to **1.29 ms/frame** of CPU/GPU overlap and **+4–7 FPS 1% low**), `placeline` (`LARP_PLACE_MOVE`, promoting hot spilled read-only shadows back into VRAM up to 64 MiB/frame), and `cullfirst` (`LARP_CULL_FIRST`, preventing depth-pyramid/culling PSO skips).
- **Shader Translator & Correctness Fixes (`larp-shader`, `larp-gpu`, `larp-hle`):**
  - Ported GIMZZY `meshexact`/`meshcounts` (`LARP_MESH_EXACT`, exact `setMeshOutputCounts`), `interphigh` (`LARP_INTERP_HIGH_HALF`, fixing `v_interp_p2_f16` high half/clamp/omod), and `f16native` (`LARP_F16_NATIVE`), plus upstream `#1092`, `#1140`, `#1769`/`#1874`, `#1860`, `#1837` (signed overflow SCC), and `#1465` (barrier widening guard).
  - Ported `#1418` purple-outline NaN/visibility guards (`7c649c422f6208e4`, `b96880482a17f632`, `c4183d3cbee28e8e`) and 9 upstream stability/correctness fixes (`#1436` thick 3D mip layout, `#1127` APU checked bounds, `#1864` null staged SRVs, `#1755` `stage::changed`, `#1735` slot recycle race, `#1820` typed buffer validation, `#1818` neutral gray waiting texture fallback, `#1774` readback seqlock race, `#1679` zero-alloc replacement hash lookup).
- **Themed In-Game Overlays & Launcher UX (`vodka-launcher.exe` `0.3.0`):**
  - Synchronized all 3 in-game overlays (`F9` performance HUD, `F10` menu, Compiling Pipelines banner) to the launcher's active palette via `LARP_OVERLAY_THEME` (default Ember dark + orange).
  - Moved Palette Studio into **Settings → Game & Paths**, added an interactive **Settings → Keybinds** tab backed by `bindings.ini` (`bindings.rs`), and added a Lazy Pipelines visual-stutter warning.
- **Fat LTO + Profile-Guided Optimization (`vodka.exe`, `x86-64-v3`):**
  - Built with `lto = "fat"`, `codegen-units = 1`, and a merged `9.71 MB` LLVM PGO profile (`31,246` functions, `539B` counter hits) trained across both Prologue and dense 7000+ draw City — delivering an extra **+4.10 FPS median / +4.50 FPS on `500–2000` draws / −0.50 ms CPU prep** on top of Round 3.5 thin-LTO, with `_Mtx_init_in_situ` verified for full VC++ Redistributable compatibility.

### Benchmark Summary (`v0.3.0` — RTX 3070 8 GB + Ryzen 5 7600, 1080p Series S, DLSS Quality, Hardware RT ON, Native / No FG)

- **Apples-to-Apples Same-Path `v0.2.2` → `v0.3.0` (`LARP_CARD_TIMES=1`, `-Fast`):**
  - Overall Median: `38.70` → **`50.00 fps` (`20.00 ms`, +29.2% / +11.30 FPS)**
  - Overall Mean: `39.67` → **`47.14 fps` (+7.47 FPS)** · 1% Low: `25.40` → **`33.40 fps` (+31.5% / +8.00 FPS)**
  - CPU Prep Median: `6.20 ms` → **`3.00 ms` (>2× faster)** · `500–2000` draws: `49.50` → **`55.70 fps`** · `3000–4500` draws: `30.20` → **`37.60 fps`**
- **Full 120 s Prologue (`-NoCardTimes`):** `49.70 fps` median, **`47.11 fps` mean**, `55.20 fps` (`500–2000`), `38.60 fps` (`3000–4500`), `36.90 fps` (`4500–7000`), **`42.4 s` world entry (−10.0 s vs v0.2.2)**, **`6415 MB` peak VRAM (−1,013 MB vs v0.2.2)**.
- **Full 120 s City (`-NoCardTimes`, 7000+ draws):** **`33.00 fps` median**, **`32.96 fps` mean**, `37.70 fps` (`3000–4500`), `33.10 fps` (`4500–7000`), `32.00 fps` (`7000+`), **`48.4 s` world entry**, **`5867 MB` peak VRAM**.

## 0.2.2 — NVIDIA Shadow, Water & Reflection Fixes + GPU/CPU Perf Pack

Ported battle-tested shadow, graphics, ray-tracing, and CPU/GPU performance fixes from Community Enhanced larp (`gamingwithhomie/larp`, GPL-3.0-or-later):

- **Tiled Sun, Hair & Local-Light Shadow Fixes (`#432`, `#1249`, `1903165`, `b7a19c6`, `eae4837`, `11db1ac`, `4e4e005`):**
  - Fixed 16×16 blocky/staircase local-light shadows (`CS_ShadowRenderTiledMiscCB`) and dark square sun/hair shadows on 32-lane NVIDIA GPUs (`9` `CS_ShadowRenderTiled*` programs now translate in exact wave-exchanged form with `LOOPS_OPEN` + Darner's `CS_TransmissionVolumetrics_Tiled` stall guard).
  - Fixed `R32_UINT` shadow classifier UAV typing, cascade tile-list scalar `UINT` SRV reads (`191ecaed66eea3b1.compute.hlsl`), and heap-picked buffer atomics on typed `R32_UINT`/`R32_SINT` views.
- **Water Mosaic, Car/Window Reflections & Shader Correctness (`#1090`, `#1293`, `#1347`, `#1691`):**
  - Added hand-written `1aa247ed3653b616.compute.hlsl` (`CS_TransmissionVolumetrics_GenerateTiles`) fixing the dark water tile mosaic near lights on NVIDIA (110 replacement shaders total).
  - Fixed approximate wave32 reflection/probe/shadow passes (`CS_GenerateShadowMasks*`, `CS_DeferredFallback_*`, `CS_Gather_Reference`, `CS_ResolveVBuffer_Voxels`, `CS_IrradianceCache_Shade*`, `CS_TV_Tiled*`) for cleaner vehicle paint and glass reflections.
  - Emitted `textureLoad.i32` for integer `image_load` views and widened/non-uniformed scalar descriptors joined across per-lane skips.
- **Ray-Tracing Stability & Performance (`7e0a7f0`, `d6fd4bf`, `#1690`):**
  - Added `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` to translated `RayQuery` calls for faster hardware triangle traversal.
  - Stripped `ALLOW_COMPACTION` on in-place BLAS updates to prevent NVIDIA `Xid 109` / 10 s `CardWait` hangs.
  - Guarded heap-indexed RT light records with `SHIFT_STRUCTURE` (`shows_structure`) to prevent RDNA 2 world-entry crashes.
- **GPU/CPU Hot-Path Optimizations (`#1587`, `#1576`, `#1683`, `#1223`, `#1642`):**
  - Zero-allocation write-watch clean-guard scan, binary-searched ahead runs, and single-block VEH fast path (`watch.rs`).
  - Stamped prefix cursor in `slotfree.rs` eliminating $O(N^2)$ deferred-free rescans.
  - In-place resting-block settlement in `pager.rs`, lock-free `peek_host_pipeline()` for read-only draw probes, and symmetric dual-CCD L3 domain pinning in `placement.rs`.

## 0.2.1 — Zero-Stutter Async PSO Compilation, Auto `nvprofile` & Series S TAAU Fallback

- **Async Geometry / Shadow / Depth-Only / Quad-Mask PSO Compilation** *(ported from OceanDrive by SpaYco)*: Non-lasting depth-tested world geometry, depth-only/shadow, and quad-mask geometry pipelines now compile asynchronously on background workers instead of stalling the render thread, eliminating almost all mid-gameplay shader-compilation stutters while keeping compute, bake, fullscreen lighting, post-processing, and UI passes synchronous. Set `LARP_WAIT_PIPELINES=1` to force synchronous compilation for deterministic benchmarks.
- **Slow PSO Stall Telemetry:** Any remaining synchronous `wait_for` pipeline stall `>= 50 ms` now logs its duration, kind (`compute`, `bake`, `graphics_depth`, `graphics_no_depth`), render-target count, and whether it compiled inline.
- **Automatic NVIDIA Shader-Heap Profile (`nvprofile`) on Play:** On NVIDIA GPUs, `vodka-launcher.exe` now silently ensures the driver shader-heap profile is registered for `vodka.exe` before launching (prompting UAC once only if administrator permission is needed, and continuing cleanly if declined).
- **Series S Native TAAU Fallback:** Hooks `frame_upscaler_pick_mode` even when DLSS/FSR is off or unavailable so Series S cleanly falls back from `FFX_FSR4` to the title's native TAAU instead of stalling or failing on unsupported Xbox FSR4 shaders.

## 0.2.0 — Auto-Updater & `vodka.exe` Rename

- **GitHub Releases Auto-Updater:** `vodka-launcher.exe` now checks `skuza-oss/vodka` GitHub Releases automatically on startup (plus a manual **Check updates** button in the sidebar footer). When a newer release is available, clicking **Update & Restart** downloads `vodka-win64.zip`, verifies its SHA-256 digest against `SHA256SUMS.txt`, updates `vodka.exe`, `shader-replace/`, `scripts/`, and self-replaces `vodka-launcher.exe` atomically while preserving saves (`data/`), `settings.ini`, shader caches, and installed runtimes.
- **Renamed Core Executable to `vodka.exe`:** Renamed the core runner binary from `larp.exe` to `vodka.exe` across Cargo packaging, release builds, and the launcher UI. Existing `launcher-config.json` files pointing to `larp.exe` automatically migrate to `vodka.exe` on load.

## 0.1.1 — Heat Haze Toggle, App Icon & MSVC Compatibility Fix

- **Heat Haze Toggle (`heat_haze` / `LARP_HEAT_HAZE=0`):** Added an experimental **Heat Haze** toggle in **VODKA → Settings → Graphics → Post-Processing & Screen Effects**, `settings.ini`, and the in-game `F10` menu. Patches the 4 `PS_EarlyComposite_HeatHaze_*` pixel shaders and 2 `CS_*ApplyDiffusionInScattering_HeatHaze` compute shaders to take their built-in zero-heat-haze paths — skipping heat shimmer distortion, motion-vector perturbation, and 6–8 spherical noise texture samples per pixel while keeping sky and atmospheric in-scattering intact.
- **Fixed `0xc0000005` in `MSVCP140.dll!_Mtx_lock` on older VC++ Redistributables:** Compiled `D3D12MemAlloc.cpp` with `_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR` so `larp.exe` initializes `std::mutex` safely on every Visual C++ 2015–2022 Redistributable version (`< 14.40` and `>= 14.40`).
- **VODKA `V` App Icon:** Replaced the launcher executable icon with a multi-resolution (`16×16`–`256×256`) Ember dark + orange `V` icon.

## 0.1.0 — VODKA (by skuza)

First standalone Windows x64 release of **VODKA**. It includes an x86-64-v3 core binary (`larp.exe`), the custom-titlebar **VODKA** Tauri v2 desktop launcher (`vodka-launcher.exe`) with the default dark + ember-orange theme, 109 compiled replacement shaders, a SHA-256 manifest, and a verified runtime downloader (`scripts/get-runtimes.ps1`).

| Sprint | Changes |
| --- | --- |
| 1 | Removed recurring draw, barrier, and range allocations, reduced lock and COM traffic, and added 1080p output and DLSS controls. |
| 2 | Coalesced copy-queue drains, reduced descriptor allocation overhead, cached root signatures, and added integer-range DXIL optimizations. |
| 3 | Hoisted redundant descriptor operations, vectorized raw buffer loads, simplified sampler and lane operations, and added depth-of-field and foliage replacements. |
| 4 | Bypassed a redundant geometry-shader path, deferred state replay, and improved depth-twin and barrier handling. Added fast-math and native DXIL operations where applicable. |
| 5 | Coalesced command lists and batched ray-tracing BVH barriers. Widened more raw loads and added native SM 6.6 replacements for classification, terrain, and deferred lighting. |
| 6 | Coalesced maintenance lists, reused ray-tracing work, and made NIS sharpening zero-copy. Added native floating-point class tests, fold optimizations, and post-processing and foliage replacements. |
| 7 | Extended copy-back coalescing and read-only depth-twin synchronization. Removed redundant bitcasts, widened more loads, and added native SM 6.6 replacements for mesh and global illumination shaders. |
| 8 | Coalesced trailing copy-back and comparison work, tightened depth-twin subresource synchronization, and trimmed a 128 MiB spare DEFAULT heap. Added guarded select elimination and further Wave32 replacements for material masks, pedestrian meshes, cloud, and hair shaders. |
| Release Polish | Fixed `DepthFunc = EQUAL` Z-fighting black spots on character skin/clothing below the neck by keeping RDNA2 unfused `v_mad_*` / `v_mac_*` as separate `fmul + fadd` (disabling `FMad` contraction and LLVM `fast` `UnsafeAlgebra` flags in `larp-shader`, and using exact `precise` unfused `SV_Position` math in `ped_mesh_common.hlsli`). Restored `precise` qualifiers on the 83 stock RT/compute replacement shaders. Added `larp prepare-shaders` for offline disk cache prewarming with live progress output. Built the player-first minimal monochrome Tauri v2 launcher with instant auto-save, clean underline settings tabs, contextual option dimming, quick graphics controls on Play, built-in **Universal MFG-Unlocker v1.7.3** (`dashdogy/MFG-Unlocker`) for native RTX 20/30/40 Streamline DLSS Frame Generation + Reflex, live palette studio, and verified runtime manager. Fixed `LARP_CAPTURE` (`note_gpu_work`) so full-res 1080p PNG captures work reliably. |
| Community Fixes | Ported 16 verified stability, accuracy, VRAM, and performance fixes from [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp): save-slot recovery & identity checks (`d522834`, `4a13f4b`), unfilled indirect draw/mesh record guards (`037e2b7`), rebound descriptor stride-table lifetime retention (`a3eef66`), GPU-owned buffer copy synchronization (`c2821e4`), disjoint GPU write-range readback preservation (`eb7ea1f`), byte-exact BC7 dictionary index decoding (`7aecddd`), `Wait32BitValueX` guest mask enforcement (`7f6b7a3`), Chapter 1 boat/binoculars view-finish hang fix (`cf2ef8f`), per-submission buffer upload deduplication (`a7b8618`), auto-lowered stream budget on `<10 GiB` GPUs (`a086408`), earlier unused mip & idle upload arena reclamation (`e159429`), 64 MiB shadow snapshot pool cap with lock-free drops (`ed3d31d`), `RwLock` on RT structure map + cached `empty_gpu`/`counts_gpu` addresses (`da4376e`), hoisted 3×4 transform loads in the RT `TRIANGLES` compute shader (`8a84753`), and idle `query::drawn` fast-path + diagnostics-gated `halves` atomics (`de3ab30`). |

| Post-Processing | Ported experimental post-processing screen-effect toggles from Darner `v2026.12.04.01` / VIda / ZiZc3 VI-Patch & `gamingwithhomie/larp` PR #591: **Depth of Field** (`depth_of_field`), **Vignette** (`vignette`), **Aim & Speed Vignette** (`aim_vignette`, build 1.0.2.1), and **Dark Screen Edges** (`dark_edges`), with per-program shader cache keying (so only the ~10–13 modified shaders re-translate when toggled off), composite shader-replacement bypass when stripped, in-game `F10` menu entries, and dedicated **Post-Processing & Screen Effects** toggles in **VODKA → Settings → Graphics**. |

D3D12 submissions fell from **152.5 to 78 command lists per frame**. Level 1–5 DXIL compiler optimizations removed **more than 28,000 static DXIL instructions** from the benchmark shader corpus.

### Benchmark Summary (Prologue Cutscene — RTX 3070 8 GB, 1080p, Series S, DLSS Quality, Hardware RT ON, Native / No FG, 8 workers, Warm Cache)

- **Original `cnf` v2 (`ce75e9b`):** `40.20 fps` median (`25.60 ms`), `36.34 fps` mean, `60.5 s` load, `7511 MB` peak VRAM.
- **VODKA Final (`x86-64-v3`):** **`49.70 fps` median (`20.10 ms`, +23.6%)**, **`45.59 fps` mean (+25.5%)**, **`52.4 s` load (-13.4%)**, **`7428 MB` peak VRAM (-83 MB)**.
  - `500–2000` draws: `43.80` → **`52.50 fps`** (+19.9%)
  - `2000–3000` draws: `32.70` → **`47.90 fps`** (+46.5%)
  - `3000–4500` draws: `27.60` → **`35.90 fps`** (+30.1%)
  - `4500–7000` draws: `31.50` → **`35.90 fps`** (+14.0%)

The project is GPL-3.0-or-later and credits VIctory, XCL, Darner, larp (CNF build), and community contributors in the [README](README.md). The source and release archives contain no game files, game code, game assets, or proprietary SDK binaries. See [LICENSE](LICENSE) for the distribution terms.
