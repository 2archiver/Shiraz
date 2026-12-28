//! `larp`: the command-line front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

mod agility;
mod census;
mod copyback;
mod first_person_fov;
mod hair;
mod heap_events;
mod hooks;
mod inspect;
mod mips;
mod mods;
mod pieces;
mod queue_put;
mod rage_opt;
mod rain;
mod ray_scene;
mod run;
mod shader;
mod subrender;
mod translate;
mod weather;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

/// The process's allocator: mimalloc v3 (3.3.2), whose per-thread heaps
/// keep the translation workers and the recording threads from queueing on
/// the system heap's locks. Only Rust's global allocator goes through
/// mimalloc; the title's CRT `malloc`, `XMemVirtualAlloc`, D3D12 and the
/// driver keep the system's heaps and `VirtualAlloc`.
#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static HEAP: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "diagnostics")]
#[global_allocator]
static HEAP: larp_gpu::Counting<mimalloc::MiMalloc> = larp_gpu::Counting(mimalloc::MiMalloc);

/// mimalloc commit tuning, from DarlingLucia `03ad2d8` (on the MiniXS
/// v2.1 base): purge freed pages after 200 ms instead of v3's 1000 ms and
/// commit page memory on demand, part of the lower commit charge of
/// DarlingLucia's v2.1.1 low-spec preset. Enum ids of `mi_option_e` in the mimalloc v3 the
/// `mimalloc` 0.1.52 / `libmimalloc-sys` 0.1.49 crates build (their default;
/// no `v2` feature here), checked against `c_src/mimalloc/v3/include/mimalloc.h`:
/// `mi_option_purge_delay` = 15, `mi_option_page_commit_on_demand` = 40.
/// Recheck both when bumping `libmimalloc-sys` (v2 has no
/// `page_commit_on_demand`; its option list ends at 38).
#[cfg(windows)]
const MI_OPTION_PURGE_DELAY: i32 = 15;
#[cfg(windows)]
const MI_OPTION_PAGE_COMMIT_ON_DEMAND: i32 = 40;

#[cfg(windows)]
unsafe extern "C" {
    // Exported by the mimalloc library the `mimalloc` crate links (without
    // its `extended` feature the binding is not re-exported).
    fn mi_option_set_default(option: i32, value: std::ffi::c_long);
}

/// Sets mimalloc's defaults (DarlingLucia / MiniXS tuning above). Defaults
/// only: a `MIMALLOC_PURGE_DELAY` / `MIMALLOC_PAGE_COMMIT_ON_DEMAND`
/// environment variable marks its option initialised and still wins.
#[cfg(windows)]
fn tune_allocator() {
    // SAFETY: writes mimalloc's option table for valid v3 option ids only.
    unsafe {
        mi_option_set_default(MI_OPTION_PURGE_DELAY, 200);
        mi_option_set_default(MI_OPTION_PAGE_COMMIT_ON_DEMAND, 1);
    }
}

/// The build's identity (`build.rs` `build_id`), kept in the executable as
/// `VODKA-BUILD-ID:<id>;` for the release script to check and logged at start.
#[used]
static BUILD_ID: &str = concat!("VODKA-BUILD-ID:", env!("VODKA_BUILD_ID"), ";");

#[derive(Parser)]
#[command(
    name = "vodka",
    version,
    about = "VODKA — Run an Xbox Series title natively on Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Replay a private descriptor table trace on the CPU with the title closed.
    #[cfg(feature = "replay")]
    ReplayTables {
        /// Complete .vkt captured with LARP_TABLE_REPLAY_CAPTURE.
        capture: PathBuf,
        /// New directory for the verification report and timing samples.
        #[arg(long)]
        out: PathBuf,
        /// Even number of four-slot control blocks, from 2 through 64.
        #[arg(long, default_value_t = 12)]
        iterations: u32,
        /// Number of worker threads across independent recorded lanes.
        #[arg(long, default_value_t = 1)]
        workers: usize,
    },
    /// Replay one private HDR sharpening capture without starting the title.
    #[cfg(feature = "replay")]
    Replay {
        /// A complete .vkr captured with LARP_REPLAY_CAPTURE.
        capture: PathBuf,
        /// New directory for raw samples, metadata and HLSL.
        #[arg(long)]
        out: PathBuf,
        /// Trusted local compute DXIL. Defaults to the tiled version of the same shader.
        #[arg(long)]
        candidate: Option<PathBuf>,
        /// Even number of ABBA/BAAB blocks in each of A/A and A/B.
        #[arg(long, default_value_t = 24)]
        blocks: u32,
    },
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the game directory
    /// (`LARP_GAME_DIR`).
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`LARP_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core; with --pipelines
        /// 3/4 of them, 2 to 24, fewer on low commit headroom).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Pre-warm the gameplay disk shader cache (`LARP_CACHE_DIR/shaders`)
    /// using the exact same host device limits and cache key as `larp run`.
    PrepareShaders {
        paths: Vec<PathBuf>,
        /// Also warm host D3D12 pipelines for each translated shader (alias for full).
        #[arg(long, conflicts_with = "prepare_mode")]
        pipelines: bool,
        /// Choose offline preparation. Without either flag, only translate shaders.
        #[arg(long, value_enum)]
        prepare_mode: Option<translate::PrepareMode>,
        /// Worker threads. Pipeline checks default to 3/4 of logical CPUs,
        /// capped at 24 (8 on AMD). Low memory can reduce concurrency.
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory).
        #[arg(long, value_enum, default_value_t = Console::SeriesX)]
        console: Console,
        /// Target in MB for lowering texture and geometry category budgets,
        /// relative to the console's streaming pool. The native total pool
        /// stays available for required loads. The title drops levels to fit
        /// the category targets.
        #[arg(long, value_name = "MB")]
        stream_budget: Option<u64>,
        /// The budget of the card's memory the layer goes by, in MB, in
        /// place of the system's where it is lower: for a card other
        /// programs share, or to run as a smaller card.
        #[arg(long, value_name = "MB")]
        card_budget: Option<u64>,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the paths the environment gives (`LARP_GAME_DIR`,
    /// `LARP_CACHE_DIR`, `LARP_DATA_DIR`) and check them.
    Config,
    /// Put NVIDIA's shader heap setting into this program's driver profile
    /// (`larp-gpu` `nvprofile.rs`). Exit code 0 set, 1 failed, 2 needs
    /// administrator rights, 3 nothing to do here.
    // VILauncher reports the hyphenated spelling (#668).
    #[command(visible_alias = "nv-profile")]
    Nvprofile,
}

impl Command {
    /// Whether this starts the title: only `run` with `--execute` does.
    fn starts_title(&self) -> bool {
        matches!(self, Command::Run { execute: true, .. })
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

/// What a run is launched with: in Shiraz's Benchmark mode (G6) no memory budget of the launch's
/// and none of the title's arguments but `-skipToIIS`, which skips the intro films; else as given.
fn benchmark_launch(
    benchmark: bool,
    stream_budget: Option<u64>,
    card_budget: Option<u64>,
    mut title_args: Vec<String>,
) -> (Option<u64>, Option<u64>, Vec<String>) {
    if !benchmark {
        return (stream_budget, card_budget, title_args);
    }
    let given = title_args.len();
    title_args.retain(|a| a == "-skipToIIS");
    if stream_budget.is_some() || card_budget.is_some() || title_args.len() != given {
        tracing::info!("Shiraz benchmark: the launch's memory budgets and other arguments for the game are not used");
    }
    (None, None, title_args)
}

#[cfg(test)]
#[test]
fn benchmark_mode_drops_the_launchs_budgets_and_arguments_and_normal_play_keeps_them() {
    let args = || vec!["-skipToIIS".to_owned(), "-other".to_owned()];
    assert_eq!(benchmark_launch(false, Some(1), Some(2), args()), (Some(1), Some(2), args()));
    assert_eq!(benchmark_launch(true, Some(1), Some(2), args()), (None, None, vec!["-skipToIIS".to_owned()]));
}

fn main() -> Result<()> {
    #[cfg(windows)]
    tune_allocator();
    let cli = Cli::try_parse();
    // The title's 32-bit graphics heap needs 185 MB in one piece below 4 GB.
    // Keep its place before the log's thread, the mods, the title's images
    // and the drivers can take it. Nothing but a run of the title needs it.
    let low_memory = cli
        .as_ref()
        .is_ok_and(|cli| cli.command.starts_title())
        .then(larp_hle::modules::xmem::reserve_low4g_cushion);
    larp_core::logging::init();
    struct LogFlushGuard;
    impl Drop for LogFlushGuard {
        fn drop(&mut self) {
            larp_core::logging::flush();
        }
    }
    let _log_flush = LogFlushGuard;
    // The baseline launcher inspects this marker before starting a v3 binary
    // on older CPUs. Leave custom builds targeting a lower baseline alone.
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        target_feature = "bmi1",
        target_feature = "bmi2",
        target_feature = "f16c",
        target_feature = "fma",
        target_feature = "lzcnt",
        target_feature = "movbe",
        target_feature = "popcnt",
        target_feature = "sse4.2",
        target_feature = "cmpxchg16b",
    ))]
    std::hint::black_box("VODKA-CPU:x86-64-v3;");
    // Shiraz: the release version first, so every log says which Shiraz it is.
    tracing::info!("Shiraz {}", env!("SHIRAZ_VERSION"));
    // Logs the whole marker so link-time optimisation cannot drop its text.
    tracing::info!(build = std::hint::black_box(BUILD_ID), "vodka build");
    if let Some(low_memory) = low_memory {
        low_memory.log("at the start");
    }
    larp_tracy::thread_name("larp-main");
    larp_tracy::wait_for_profiler();
    // Shiraz: Windows' own D3D12 runtime when the Agility SDK's is not beside
    // the program, before anything loads D3D12 (`agility`).
    let runtime = agility::choose();
    tracing::info!("{runtime}");
    // Shiraz: `SHIRAZ_PROBE_D3D12=1` makes one D3D12 device and exits (0 when it was made), so CI
    // can check the built program on a machine without `D3D12\` beside it.
    if std::env::var_os("SHIRAZ_PROBE_D3D12").is_some_and(|v| v == "1") {
        println!("{runtime}");
        match larp_gpu::nort::probe_device() {
            Ok((tier, enhanced, file)) => {
                println!("D3D12 probe: device made (ray-tracing tier {tier}, enhanced barriers {enhanced})");
                println!("D3D12 probe: runtime file {file}");
                return Ok(());
            }
            Err(e) => {
                println!("D3D12 probe: no device: {e}");
                std::process::exit(1);
            }
        }
    }
    let cli = cli.unwrap_or_else(|error| {
        larp_core::logging::flush();
        error.exit()
    });
    // Shiraz: its own folder (`%LOCALAPPDATA%\Shiraz`, `larp_core::config`), given to every part
    // that reads `LARP_DATA_DIR` / `LARP_CACHE_DIR`, before any other thread exists.
    if let Ok(cfg) = larp_core::Config::load() {
        // SAFETY: no other thread exists yet (as for `nort` below).
        unsafe { cfg.publish() };
        tracing::info!(data = %cfg.data_dir.display(), cache = %cfg.cache_dir.display(), "Shiraz folders");
    }
    // Shiraz Benchmark mode: the declared preset of the console asked for, in place of every
    // switch that could loosen a gate, before anything reads one (`larp_gpu::bench::lock`).
    // Nothing with it off.
    let locks = match cli.command {
        Command::Run { console, .. } => Some(Some(match console {
            Console::SeriesS => larp_gpu::bench::lock::Profile::SeriesS,
            Console::SeriesX => larp_gpu::bench::lock::Profile::SeriesX,
        })),
        Command::PrepareShaders { .. } | Command::Translate { .. } => Some(None),
        _ => None,
    };
    if let Some(profile) = locks {
        // SAFETY: as above: nothing has read these variables and no other thread does.
        if let Some(line) = unsafe { larp_gpu::bench::lock::apply(profile) } {
            tracing::info!("{line}");
        }
    }
    // Shiraz: below DXR tier 1.1 (the GTX 1650 has no DXR), software ray misses and the
    // ambient stand-in, before anything reads those switches (`larp_gpu::nort`).
    if matches!(cli.command, Command::Run { .. } | Command::PrepareShaders { .. } | Command::Translate { .. }) {
        // SAFETY: on Windows the environment is guarded by the OS; nothing has read these
        // switches yet (each is read once, later, by the translator and the layer).
        if let Some(line) = unsafe { larp_gpu::nort::apply_defaults() } {
            // Shiraz 1.6.3: expected on a card without DXR, not a warning.
            tracing::info!("{line}");
        }
    }
    if matches!(cli.command, Command::Run { .. }) {
        larp_gpu::keep_window_through_waits();
    }
    match cli.command {
        #[cfg(feature = "replay")]
        Command::ReplayTables { capture, out, iterations, workers } => {
            larp_gpu::tablefill::replay::run(&capture, &out, iterations, workers)
                .map_err(anyhow::Error::msg)
        }
        #[cfg(feature = "replay")]
        Command::Replay { capture, out, candidate, blocks } => {
            larp_gpu::sharpen::replay::run(&capture, &out, candidate.as_deref(), blocks)
                .map_err(anyhow::Error::msg)
        }
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            // `LARP_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
            // there, with the end of the title's slots that follows from it.
            if let Some(n) = std::env::var("LARP_VIEW_LIMIT").ok().and_then(|v| v.parse().ok()) {
                larp_hle::translate_as_host(n);
            }
            if pipelines {
                larp_loader::report_unhandled_crashes();
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::PrepareShaders {
            paths,
            pipelines,
            prepare_mode,
            jobs,
        } => {
            use translate::PrepareMode;
            // Include the faulting module in the launcher's current-run diagnostics.
            larp_loader::report_unhandled_crashes();
            let mode = prepare_mode.unwrap_or(if pipelines { PrepareMode::Full } else { PrepareMode::Fast });
            translate::prepare_shaders(paths, mode, jobs)
        }
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            stream_budget,
            card_budget,
            title_args,
        } => {
            // Shiraz Benchmark mode: the program's own hash for the receipt, the title's memory
            // budgets its own, and of the title's arguments only the one that skips the intro.
            larp_gpu::bench::note_build(
                env!("SHIRAZ_VERSION"),
                env!("VODKA_BUILD_ID"),
                option_env!("SHIRAZ_REPLACEMENTS").unwrap_or(""),
            );
            let (stream_budget, card_budget, title_args) =
                benchmark_launch(larp_gpu::bench::on(), stream_budget, card_budget, title_args);
            // Mods load before the title is mapped and started, as LarpCity's do.
            if execute {
                mods::start_ultrawide(exe.parent());
                mods::load_mods();
            }
            run::run(&exe, unimplemented, strict, execute, console, stream_budget, card_budget, &title_args)
        }
        Command::Config => show_config(),
        Command::Nvprofile => {
            let status = larp_hle::nvprofile::command();
            larp_core::logging::flush();
            std::process::exit(status)
        }
    }
}

fn show_config() -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!("game_dir    : {game}");
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = larp_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the game directory (`LARP_GAME_DIR`).
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let game = larp_core::Config::load()?.game_dir;
    anyhow::ensure!(game.is_some(), "no paths given and LARP_GAME_DIR is not set");
    Ok(game.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    #[test]
    fn only_a_run_of_the_title_reserves_low_memory() {
        let starts = |args: &[&str]| {
            Cli::try_parse_from([&["vodka"], args].concat()).is_ok_and(|cli| cli.command.starts_title())
        };
        // As the launcher starts it, and as the title starts itself again.
        assert!(starts(&["run", "game.exe", "--execute"]));
        assert!(starts(&["run", "game.exe", "--execute", "--console", "series-s", "--", "-again"]));
        for other in [
            &["run", "game.exe"][..],
            &["run", "game.exe", "--", "--execute"],
            &["prepare-shaders", "folder", "--pipelines"],
            &["translate", "folder"],
            &["shader-key"],
            &["inspect", "game.exe"],
            &["config"],
            &["nvprofile"],
            &["--version"],
            &["--help"],
            &["run", "--execute"],
            &[],
        ] {
            assert!(!starts(other), "{other:?}");
        }
    }

    #[test]
    fn low_memory_is_reserved_before_anything_is_loaded_or_started() {
        let source = include_str!("main.rs");
        let body = &source[source.find("fn main() -> Result<()> {").unwrap()..];
        let at = |text: &str| body.find(text).unwrap_or_else(|| panic!("{text}"));
        let reserved = at("xmem::reserve_low4g_cushion");
        for later in ["logging::init()", "wait_for_profiler()", "start_ultrawide(", "load_mods()", "run::run("] {
            assert!(reserved < at(later), "{later}");
        }
        // The second try, before the device and its drivers.
        let run = include_str!("run.rs");
        let again = run.find("reserve_low4g_cushion().log(\"before device creation\")").unwrap();
        assert!(again < run.find("require_gameplay_device()").unwrap());
    }

    #[test]
    fn nvprofile_answers_to_nv_profile_too() {
        for name in ["nvprofile", "nv-profile"] {
            let cli = Cli::try_parse_from(["vodka", name]).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(matches!(cli.command, Command::Nvprofile), "{name}");
            let help = Cli::try_parse_from(["vodka", name, "--help"]).err().expect("subcommand help");
            assert_eq!(help.kind(), ErrorKind::DisplayHelp, "{name}");
        }
        assert!(Cli::try_parse_from(["vodka", "nv_profile"]).is_err());
    }

    #[test]
    fn nvprofile_alias_is_visible_in_help() {
        let help = Cli::try_parse_from(["vodka", "--help"]).err().expect("top-level help");
        assert_eq!(help.kind(), ErrorKind::DisplayHelp);
        let text = help.to_string();
        assert!(text.split_whitespace().any(|word| word == "nvprofile"), "{text}");
        assert!(text.contains("nv-profile"), "{text}");
    }
}
