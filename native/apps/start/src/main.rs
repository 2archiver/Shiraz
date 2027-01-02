//! `shiraz-native-start <the game's folder or its exe>`: Shiraz's start of its native mode (README.md). `shiraz-native-start card` answers what the
//! graphics card can do, for the start itself ([`card`]).
//!
//! Everything it writes lies in the folder it is in (Shiraz's install folder `native\`); the game program it starts keeps its saves and caches in
//! `%LOCALAPPDATA%\Shiraz\native` (`darner_core::Config`). Nothing of an installed Darner is read or written.
//!
//! What it does follows Darner's starter (`native/darner/apps/darner/src/native.rs`, GPL-3.0-or-later, TrustNo1 and Darner's contributors), written
//! again for Shiraz.

mod card;
mod import;
mod list;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};

/// The build of the game the native program is for: the BLAKE3 of its exe (`darner_pc::title::BUILD`, game 1.0.2.1).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// The game's exe in its folder.
const GAME: &str = "game_scarlett_master.exe";
/// What is made of it, beside the library it begins in.
const PROGRAM: &str = "shiraz-game.exe";
/// Shiraz: memory for the shader pack's threads from a store of each thread's own, as the game's library has it (`apps/game`): converting the
/// game's shaders asks for memory all the time on every thread, and Windows' own heap makes them wait for each other. What is made is the same.
#[global_allocator]
static MEMORY: mimalloc::MiMalloc = mimalloc::MiMalloc;

const LIBRARY: &str = "shiraz_native.dll";
/// What makes it (`apps/game`'s `pc-program`).
const MAKER: &str = "shiraz-native.exe";
/// The game's shaders as programs for this kind of card, and what they were made for.
const PACK: &str = "render.pack";
const PACK_FOR: &str = "render.pack.for";
/// Shiraz: the word in the pack's note that says its pixel programs that read across lanes were made with helper lanes taking their own value
/// (`darner_pack::make_redoing`).
const LANES: &str = "lanes1";
/// Shiraz: the word that says its programs but the pixel ones report their loops the limit stops (`darner_pack::set_card`).
const REPORTS: &str = "report1";
/// Shiraz: the word that says the lights past the sixteenth of a tile are taken (`darner_pack`'s `LIGHTS`, among those it always makes anew);
/// and that the screens, the fire, the particles' emitters and the last pass over the picture have rules of their own (`SCREENS` there).
const LIGHTS: &str = "lights1 stops1 screens1 rain1";
/// Shiraz: the word that says the mesh programs have the vertex programs they once were with them (`render/corners.rs`); on NVIDIA's cards, which draw with
/// those. A pack without them has its mesh programs made again, and only those.
const SHAPES: &str = " shapes1";
/// The programs that could not be made, each with its reason.
const MISSING: &str = "render.pack.missing.txt";
/// Microsoft's runtime the program asks Windows for (`D3D12SDKVersion` 620, `D3D12SDKPath` `.\D3D12\`), and where Shiraz carries it.
const RUNTIME: &str = "D3D12/D3D12Core.dll";
/// Microsoft's C++ runtime, which the game's program asks Windows for by name.
const CPP: [&str; 3] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];
/// What this start ends with where the native mode cannot start at all (no such card, another build of the game, a part missing): the launcher then
/// says why and starts nothing else. Anything the game program itself ends with comes after the line `shiraz-native started`.
const CANNOT: u8 = 75;
/// The data folder of Shiraz's other renderer, whose saves and settings are copied in once (the launcher sets it).
const IMPORT_FROM: &str = "SHIRAZ_NATIVE_IMPORT_FROM";

fn main() -> ExitCode {
    let given: Vec<_> = std::env::args_os().skip(1).collect();
    if given.first().is_some_and(|what| what == "card") {
        println!("{}", card::look());
        return ExitCode::SUCCESS;
    }
    // Shiraz 3.7: `prepare <game>` makes the shader pack and the game's PC program, and plays nothing (the launcher's Prepare Shaders).
    let (game, only_ready) = match &given[..] {
        [game] => (game, false),
        [what, game] if what == "prepare" => (game, true),
        _ => {
            eprintln!("shiraz-native-start [prepare] <the game's folder, or {GAME}>");
            return ExitCode::from(2);
        }
    };
    match start(Path::new(game), only_ready) {
        // (The game's own code, whole, as Windows has it: a crash's too.)
        Ok(code) => std::process::exit(code),
        Err(why) => {
            println!("shiraz-native cannot start: {why:#}");
            ExitCode::from(CANNOT)
        }
    }
}

fn say(what: impl std::fmt::Display) {
    println!("shiraz-native {what}");
}

fn start(given: &Path, only_ready: bool) -> Result<i32> {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.to_owned()))
        .context("this program's folder")?;
    let given = std::path::absolute(given).unwrap_or_else(|_| given.to_owned());
    let game = if given.is_dir() {
        given.join(GAME)
    } else {
        given
    };
    let game_dir = game.parent().context("the game's folder")?.to_owned();
    ensure!(
        !running(&folder.join(PROGRAM)),
        "the game is running already"
    );

    let build =
        blake3::hash(&std::fs::read(&game).with_context(|| format!("reading {}", game.display()))?)
            .to_hex();
    if build.as_str() != BUILD {
        bail!(
            "{} is another build of the game than the native mode is for (game 1.0.2.1); its BLAKE3 is {build}",
            game.display()
        );
    }
    let card = card::ask()?;
    say(format_args!("card {card}"));
    let kind = card::kind(&card).to_owned();
    let made_for: darner_pack::Card = kind
        .parse()
        .map_err(|()| anyhow::anyhow!("no kind of card to make programs for in `{card}`"))?;

    runtime(&folder)?;
    let system =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
            .join("System32");
    let put = cpp_runtime(&folder, &game_dir, &system)?;
    if !put.is_empty() {
        say(format_args!(
            "Windows lacks {}: the game's own go beside its program",
            put.join(", ")
        ));
    }
    // (With our own programs' sum: a Shiraz with other ones makes the pack again, once.)
    // (And the converter's fixes Shiraz made since, by name: a pack without one has the programs it changes made again, and only those.)
    let shapes = if made_for.nvidia { SHAPES } else { "" };
    pack(&game_dir, &folder, &format!("{build} {kind} ours {:016x} {LANES} {REPORTS} {LIGHTS}{shapes}", darner_pack::ours_digest()), made_for)?;
    program(&game, &folder)?;
    // Shiraz 3.8: what the game is known to create, for the preparation and for play without one. (Without the list everything still runs, only
    // with what it compiles while playing: no reason not to start.)
    match list::put(&folder) {
        Ok(true) => say("pipelines: the list of what the game creates, which comes with Shiraz, is put beside the pack"),
        Ok(false) => {}
        Err(why) => say(format_args!("pipelines: the list that comes with Shiraz could not be written ({why})")),
    }
    if let Ok(config) = darner_core::Config::load() {
        list_of_3_5(&config.cache_dir);
        what_default_drew_with(&config.cache_dir);
    }
    if only_ready {
        return prepare_pipelines(&folder, &game_dir);
    }
    // Before the game program writes anything: the other renderer's saves and settings, once. Where that fails, the native renderer does not start,
    // so that nothing is played without them.
    if let Some(from) = std::env::var_os(IMPORT_FROM).filter(|from| !from.is_empty()) {
        let to = darner_core::Config::load()
            .context("the native renderer's folders")?
            .data_dir;
        match import::once(Path::new(&from), &to)
            .context("copying the saves of Shiraz's other renderer")?
        {
            Some(copied) => say(format_args!(
                "copied {} saves{}{} of Shiraz's other renderer; the originals are as they were",
                copied.saves,
                if copied.storage {
                    ", the game's kept storage"
                } else {
                    ""
                },
                if copied.settings {
                    " and the in-game settings"
                } else {
                    ""
                }
            )),
            None => {}
        }
    }
    play(&folder, &game_dir)
}

/// Whether the program is running: Windows keeps a running exe from being opened for writing.
fn running(program: &Path) -> bool {
    program.is_file()
        && std::fs::OpenOptions::new()
            .write(true)
            .open(program)
            .is_err_and(|e| e.raw_os_error() == Some(32))
}

/// Writes a file under its name only once it is whole.
fn put(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut part = to.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    std::fs::write(&part, bytes)
        .and_then(|()| std::fs::rename(&part, to))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
}

/// `D3D12\D3D12Core.dll` beside the program, from Shiraz's own (the install folder above this one), where it is missing or another one.
fn runtime(folder: &Path) -> Result<()> {
    let to = folder.join(RUNTIME);
    let ours = folder
        .parent()
        .map(|install| install.join(RUNTIME))
        .filter(|ours| ours.is_file());
    let Some(ours) = ours else {
        ensure!(
            to.is_file(),
            "Microsoft's Direct3D 12 Agility SDK is not installed ({} is not there): press Install beside it under Runtimes in the launcher",
            to.display()
        );
        return Ok(());
    };
    let bytes = std::fs::read(&ours).with_context(|| format!("reading {}", ours.display()))?;
    if std::fs::read(&to).ok().as_deref() != Some(&bytes[..]) {
        std::fs::create_dir_all(to.parent().context("D3D12")?)?;
        put(&to, &bytes).with_context(|| format!("writing {}", to.display()))?;
        say("put Microsoft's D3D12Core.dll beside the program");
    }
    Ok(())
}

/// Where Windows (`system`) lacks a file of the C++ runtime, the copy that came with the game goes beside the game's program. Those put there.
fn cpp_runtime(folder: &Path, game: &Path, system: &Path) -> Result<Vec<&'static str>> {
    let mut put_there = Vec::new();
    for name in CPP {
        let to = folder.join(name);
        if system.join(name).is_file() || to.is_file() {
            continue;
        }
        let bytes = std::fs::read(game.join(name))
            .with_context(|| format!("neither Windows nor the game's folder has {name}; Microsoft's Visual C++ Redistributable (x64) brings it"))?;
        put(&to, &bytes).with_context(|| format!("writing {}", to.display()))?;
        put_there.push(name);
    }
    Ok(put_there)
}

/// `render.pack`, made from the game's own files where there is none for this build and kind of card. A start that was stopped goes on where it was:
/// what it had made is kept in `making\<kind>`.
fn pack(game: &Path, folder: &Path, made_for: &str, card: darner_pack::Card) -> Result<()> {
    let (pack, note) = (folder.join(PACK), folder.join(PACK_FOR));
    let was = std::fs::read_to_string(&note).ok();
    if pack.is_file() && was.as_deref().is_some_and(|was| was.trim() == made_for) {
        return Ok(());
    }
    // Shiraz 3.7: the pack there, made of the same game for the same kind of card (another Shiraz made it, with other programs of its own), is
    // where what comes out the same is taken from: after an update only what changed is made. It stays as it is until the new one is whole.
    let same = |note: &str| note.split_whitespace().take(2).eq(made_for.split_whitespace().take(2));
    let before = (pack.is_file() && was.as_deref().is_some_and(same)).then(|| pack.clone());
    say(format_args!(
        "making the shader pack for {card} from the game's files{}",
        if before.is_some() { ", taking what is the same from the one there" } else { "; this is once, and again only for another kind of card" }
    ));
    let began = Instant::now();
    // (One thread is left to the window, and to whatever else the player does meanwhile.)
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .saturating_sub(1)
        .max(1);
    let containers = darner_pack::of_game(game, threads)
        .with_context(|| format!("reading the game's shaders in {}", game.display()))?;
    ensure!(
        !containers.is_empty(),
        "the game's files hold no shaders that can be read"
    );
    let work = folder.join("making").join(card.to_string());
    std::fs::create_dir_all(&work).with_context(|| format!("making {}", work.display()))?;
    let out = folder.join(format!("{PACK}.part"));
    let said = std::cell::Cell::new(None::<Instant>);
    let tell = |done: u64, all: u64| {
        if done >= all
            || said
                .get()
                .is_none_or(|then| then.elapsed() >= Duration::from_millis(500))
        {
            said.set(Some(Instant::now()));
            say(format_args!("pack {done} {all}"));
        }
    };
    // (A pack of a Shiraz before the lanes fix: those programs are made again.)
    let lacks = |word: &str| before.is_some() && was.as_deref().is_some_and(|was| !was.split_whitespace().any(|w| w == word));
    let (lanes, reports) = (lacks(LANES), lacks(REPORTS));
    let went = darner_pack::make_redoing(
        &containers,
        card,
        before.as_deref(),
        lanes,
        reports,
        &work,
        &out,
        threads,
        &|_| Ok(()),
        &tell,
    )
    .map_err(|why| anyhow::anyhow!(why))?;
    let made: usize = went.made.iter().sum();
    ensure!(
        made > 0,
        "none of the game's {} shaders could be converted, such as {}",
        containers.len(),
        went.missing.first().map_or("", |m| &m.why)
    );
    std::fs::File::options()
        .write(true)
        .open(&out)?
        .sync_all()?;
    // (The old note first: a pack with a note that is not its own would be taken as made for that.)
    match std::fs::remove_file(&note) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).context("the note of the pack before");
        }
        _ => {}
    }
    std::fs::rename(&out, &pack).with_context(|| format!("writing {}", pack.display()))?;
    put(&note, made_for.as_bytes())?;
    let mut text = format!(
        "{made} programs and {} halves of pairs made for {card}, {} not\n",
        went.joined,
        went.missing.len()
    );
    for m in &went.missing {
        text += &format!("{:016x} {:?}: {}\n", m.hash, m.stage, m.why);
    }
    // (Only told: the pack is as good without it.)
    let _ = std::fs::write(folder.join(MISSING), text);
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir(folder.join("making"));
    say(format_args!(
        "shader pack made in {:.0} s: {made} programs, {} left out",
        began.elapsed().as_secs_f64(),
        went.missing.len()
    ));
    Ok(())
}

/// `shiraz-game.exe`, made from the game's exe by `shiraz-native.exe pc-program`, which leaves one that is there already as it is.
fn program(game: &Path, folder: &Path) -> Result<()> {
    for part in [MAKER, LIBRARY] {
        ensure!(
            folder.join(part).is_file(),
            "{part} is missing from {}; the Shiraz download has it",
            folder.display()
        );
    }
    let name = format!("Shiraz Native {}", env!("CARGO_PKG_VERSION"));
    let made = Command::new(folder.join(MAKER))
        .arg("pc-program")
        .arg(game)
        .arg(folder.join(PROGRAM))
        .arg(name)
        .current_dir(folder)
        .output()
        .context("making the game's PC program")?;
    if !made.status.success() {
        bail!(
            "the game's PC program was not made: {}",
            String::from_utf8_lossy(&made.stderr).trim()
        );
    }
    Ok(())
}

/// Where the Default renderer keeps its pipelines and its lists of them.
fn default_pipelines() -> Option<PathBuf> {
    let cache = std::env::var_os("SHIRAZ_CACHE_DIR").map(PathBuf::from);
    let cache = cache.or_else(|| std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Shiraz").join("cache")));
    Some(cache?.join("pipelines"))
}

/// The Default renderer's lists, and what they are called beside this renderer's (`render/used.rs` there).
const DEFAULTS: [(&str, &str); 3] =
    [("drawn-pipelines.txt", "default-drawn.txt"), ("quad-pipelines.txt", "default-quads.txt"), ("compute-pipelines.txt", "default-computes.txt")];

/// Shiraz 3.9: what the Default renderer drew with on this PC, for the native one: play waits for those pipelines and not for all the engine has. They
/// grow with every run of it, so each start looks; one that says the same stays, for with a new one the renderer looks through what it has. The
/// originals are only read.
fn what_default_drew_with(native_cache: &Path) {
    let Some(from) = default_pipelines() else { return };
    let n = copied_lists(&from, &native_cache.join("pipelines"));
    if n > 0 {
        say(format_args!("pipelines: what the Default renderer drew with on this PC is known here, too ({n} pipelines)"));
    }
}

/// Copies those of [`DEFAULTS`] that say something else than their copies: so many lines are in the first of them, if any was copied.
fn copied_lists(from: &Path, to: &Path) -> usize {
    let mut n = 0;
    for (theirs, ours) in DEFAULTS {
        let Some(have) = std::fs::read(from.join(theirs)).ok().filter(|have| !have.is_empty()) else { continue };
        let ours = to.join(ours);
        if std::fs::read(&ours).is_ok_and(|was| was == have) {
            continue;
        }
        match std::fs::create_dir_all(to).and_then(|()| put(&ours, &have)) {
            Ok(()) => n = n.max(have.iter().filter(|b| **b == b'\n').count()),
            Err(why) => say(format_args!("pipelines: {} could not be written ({why})", ours.display())),
        }
    }
    n
}

/// The list of the pipelines the engine created in Shiraz 3.5's runs on this PC (its other renderer, the same file format as the native renderer's,
/// `VICPSOS1`), copied once to where the native renderer reads it: so the first preparation knows what the game creates without a game start. The
/// original is only read.
fn list_of_3_5(native_cache: &Path) {
    const FILE: &str = "created-pipelines.bin";
    let to = native_cache.join("pipelines").join(FILE);
    if to.is_file() {
        return;
    }
    let Some(from) = default_pipelines().map(|folder| folder.join(FILE)).filter(|from| from.is_file()) else {
        return;
    };
    let part = to.with_extension("part");
    let copied = std::fs::create_dir_all(to.parent().expect("a folder"))
        .and_then(|()| std::fs::copy(&from, &part))
        .and_then(|bytes| std::fs::rename(&part, &to).map(|()| bytes));
    match copied {
        Ok(bytes) => say(format_args!("pipelines: the list from Shiraz 3.5's runs is used ({} KB)", bytes / 1024)),
        Err(why) => {
            let _ = std::fs::remove_file(&part);
            say(format_args!("pipelines: the list from Shiraz 3.5's runs could not be copied ({why})"));
        }
    }
}

/// The launcher's Prepare Shaders, after the pack: the game's PC program compiles every pipeline play needs and ends (`SHIRAZ_PREPARE_ONLY`), and
/// how far it is goes to the launcher as `shiraz-native pipelines <done> <work> <made> <missing> <seconds left or -1>`. Stopping it is safe: what
/// is compiled is kept, and the next time goes on there. 0: everything is compiled; 3: not all of it.
fn prepare_pipelines(folder: &Path, game: &Path) -> Result<i32> {
    let program = folder.join(PROGRAM);
    let logs = folder.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let report = logs.join("prepare-progress.txt");
    let _ = std::fs::remove_file(&report);
    let mut run = Command::new(&program);
    run.current_dir(folder)
        .env("SHIRAZ_NATIVE_GAME_DIR", game)
        .env("SHIRAZ_NATIVE_LOG_FILE", logs.join("native-prepare.log"))
        .env("SHIRAZ_PREPARE_ONLY", &report);
    let began = Instant::now();
    let mut running = run.spawn().with_context(|| format!("starting {}", program.display()))?;
    say("pipelines: compiling what play needs");
    let mut last = String::new();
    let ended = loop {
        if let Some(ended) = running.try_wait()? {
            break ended;
        }
        std::thread::sleep(Duration::from_millis(500));
        if let Ok(now) = std::fs::read_to_string(&report)
            && now.trim() != last
            && now.split_whitespace().count() == 5
        {
            last = now.trim().to_owned();
            say(format_args!("pipelines {last}"));
        }
    };
    if let Ok(now) = std::fs::read_to_string(&report)
        && now.trim() != last
    {
        say(format_args!("pipelines {}", now.trim()));
    }
    let code = ended.code().unwrap_or(1);
    say(format_args!("pipelines: the step ended after {:.0} s ({code})", began.elapsed().as_secs_f64()));
    match code {
        0 => {
            say("ready");
            Ok(0)
        }
        3 => Ok(3),
        _ => bail!("the pipelines were not compiled (the game's program ended with {code}; logs\\native-prepare.log says why)"),
    }
}

/// Starts the game's PC program in its folder and waits for it to end: its exit code. Its log goes to `logs\native.log` there (with the user's name
/// masked) and, through this start's own output, to the launcher's log.
fn play(folder: &Path, game: &Path) -> Result<i32> {
    let program = folder.join(PROGRAM);
    let logs = folder.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let mut run = Command::new(&program);
    run.current_dir(folder)
        .env("SHIRAZ_NATIVE_GAME_DIR", game)
        .env("SHIRAZ_NATIVE_LOG_FILE", logs.join("native.log"));
    let began = Instant::now();
    let mut running = run
        .spawn()
        .with_context(|| format!("starting {}", program.display()))?;
    say(format_args!("started {}", program.display()));
    let ended = running.wait()?;
    say(format_args!(
        "the game ended after {:.0} s ({ended})",
        began.elapsed().as_secs_f64()
    ));
    Ok(ended.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_default_renderer_drew_with_is_copied_when_it_says_something_new() {
        let at = std::env::temp_dir().join(format!("shiraz-default-lists-{}", std::process::id()));
        let (from, to) = (at.join("default"), at.join("native"));
        std::fs::create_dir_all(&from).unwrap();
        assert_eq!(copied_lists(&from, &to), 0);
        assert!(!to.exists(), "nothing is made for nothing");
        std::fs::write(from.join("drawn-pipelines.txt"), "one\ntwo\n").unwrap();
        std::fs::write(from.join("quad-pipelines.txt"), "").unwrap();
        assert_eq!(copied_lists(&from, &to), 2);
        assert_eq!(std::fs::read_to_string(to.join("default-drawn.txt")).unwrap(), "one\ntwo\n");
        assert!(!to.join("default-quads.txt").exists());
        // The same again is not touched: its date is what the renderer goes by.
        assert_eq!(copied_lists(&from, &to), 0);
        std::fs::write(from.join("compute-pipelines.txt"), "three\n").unwrap();
        assert_eq!(copied_lists(&from, &to), 1);
        assert_eq!(std::fs::read_to_string(to.join("default-computes.txt")).unwrap(), "three\n");
        std::fs::remove_dir_all(&at).unwrap();
    }
}
