//! Exports the two data symbols the D3D12 loader reads to pick the Agility
//! SDK's runtime (`src/agility.rs`), and compiles the replacement shaders.
//!
//! The replacement shaders (`shaders/replace/`, its `README.md`) are loaded
//! by the layer from `target/shader-replace/`, compiled. They are compiled
//! here so that no build of the program leaves them out or behind their
//! sources: each `<16 hex>.<stage>.hlsl` into `<16 hex>.<stage>.dxil` when
//! that is missing or older than the source or than any include (`*.hlsli`,
//! `*.h` under `shaders/`); and a `.views` or `.interface` file beside a
//! source is copied beside the output. A file that fails, or is misnamed,
//! fails the build.
//!
//! The compiler is dxc: the one `DXC` names, else on a Windows host the
//! newest of the Windows Kits, else `dxc` on the path. Flags: `-O3` (dxc's
//! default, stated), plus a separate -Od tiled-shadow variant for affected
//! Blackwell drivers. Validation is on and also writes the container's hash
//! (native D3D12 refuses a container without one outside developer mode);
//! `-Qstrip_reflect` drops the reflection part, which no runtime reads.
//!
//! The script runs again when anything under `shaders/` changes, and when
//! the output folder does: a compiled file taken out of it (to see a fault
//! go with a replacement) is put back by the next build. A build that
//! wrote into that folder is therefore followed by one more run of the
//! script, which writes nothing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

#[path = "build_support/shader_output.rs"]
mod shader_output;
#[path = "build_support/replacement_digest.rs"]
mod replacement_digest;

include!("../../crates/larp-gpu/src/retired_shaders.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build_support/shader_output.rs");
    println!("cargo:rerun-if-changed=build_support/replacement_digest.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
        // Shiraz: the discrete GPU on NVIDIA Optimus and AMD switchable graphics laptops.
        println!("cargo:rustc-link-arg-bins=/EXPORT:NvOptimusEnablement,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:AmdPowerXpressRequestHighPerformance,DATA");
        // Shiraz: Windows reads `D3D12SDKVersion` when `d3d12.dll` loads. As a
        // plain import it loads before `main`, so `agility::choose` changed it
        // too late (0x887E0003 without `D3D12\`). Loaded on first use instead,
        // as upstream larp does.
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:d3d12.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        // Shiraz: the wine and neon icon, so vodka.exe is not blank in
        // Explorer and the taskbar. A prebuilt resource file (made from
        // the launcher's `icons/icon.ico` sizes), so no resource compiler
        // or build dependency is needed.
        println!("cargo:rerun-if-changed=shiraz-icon.res");
        let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        let icon = std::path::Path::new(&manifest).join("shiraz-icon.res");
        if icon.is_file() {
            println!("cargo:rustc-link-arg-bins={}", icon.display());
        }
        // Shiraz 3.2: "Shiraz" as the program's description and product name, so Task
        // Manager and the taskbar say Shiraz, not the file name. The file stays vodka.exe.
        if let Some(res) = version_resource() {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        }
    }
    replacements();
    build_id();
    shiraz_version();
    runtimes();
}

/// Shiraz: puts the Agility SDK runtime (`D3D12\`) and SDL3 beside the built program, with
/// `scripts/get-runtimes.ps1` (pinned versions, SHA-256 and signature checked; nothing is
/// downloaded again once they are there). Americas Launcher's custom runners only run `cargo
/// build`, and without `D3D12\` Windows' own runtime is used, which on a GTX 1650 with driver
/// 621.47 has no enhanced barriers: no host device, a white window. A failure is a warning, not a
/// failed build. `SHIRAZ_NO_RUNTIME_FETCH=1` skips it.
fn runtimes() {
    println!("cargo:rerun-if-env-changed=SHIRAZ_NO_RUNTIME_FETCH");
    println!("cargo:rerun-if-changed=../../scripts/get-runtimes.ps1");
    // Every outcome is a warning, so a build log (Americas Launcher's too) shows what happened.
    let warn = |text: &str| println!("cargo:warning=runtimes: {text}");
    if std::env::var("SHIRAZ_NO_RUNTIME_FETCH").is_ok_and(|v| v.trim() == "1") {
        return warn("not fetched, SHIRAZ_NO_RUNTIME_FETCH=1");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !cfg!(windows) {
        return;
    }
    // OUT_DIR is <target>/<profile>/build/<pkg>-<hash>/out: the program goes in <target>/<profile>.
    let Some(out) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        return warn("not fetched, cargo gave no OUT_DIR");
    };
    let Some(dest) = out.ancestors().nth(3).map(Path::to_path_buf) else {
        return warn(&format!("not fetched, no program folder above {}", out.display()));
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/get-runtimes.ps1");
    let Ok(script) = script.canonicalize() else {
        return warn(&format!("not fetched, {} is missing", script.display()));
    };
    // `-Command` (not `-File`), so the list reaches the script as a list.
    let plain = |p: &Path| {
        let text = p.display().to_string();
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
    };
    let quote = |p: &Path| format!("'{}'", plain(p).replace('\'', "''"));
    let command = format!("& {} -Destination {} -Components D3D12,FSR,SDL3", quote(&script), quote(&dest));
    // Windows PowerShell by its full path first, in case PATH lacks it in the builder's shell.
    let system = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .filter(|p| p.is_file());
    let shell = system.unwrap_or_else(|| PathBuf::from("powershell"));
    let run = |command: &str| {
        Command::new(&shell)
            // A PowerShell 7 module path breaks Windows PowerShell's own modules (Get-FileHash and the like).
            .env_remove("PSModulePath")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", command])
            .output()
    };
    let ran = run(&command);
    let dest_text = plain(&dest);
    let core = dest.join("D3D12").join("D3D12Core.dll");
    let fsr = dest.join("fsr").join("amd_fidelityfx_loader_dx12.dll");
    match ran {
        Ok(o) => {
            let said = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            let tail = lines[lines.len().saturating_sub(4)..].join(" | ");
            if o.status.success() && core.is_file() && fsr.is_file() {
                warn(&format!("D3D12 (Agility SDK 620), FSR and SDL3 are in {dest_text} ({tail})"));
            } else if o.status.success() && core.is_file() {
                warn(&format!("D3D12 (Agility SDK 620) is in {dest_text}, but FSR is not: no upscaler or FSR frame generation ({tail})"));
            } else if o.status.success() {
                warn(&format!("get-runtimes.ps1 ran, but {} is not there ({tail})", plain(&core)));
            } else {
                warn(&format!("NOT fetched into {dest_text} ({}): {tail}", o.status));
            }
        }
        Err(e) => warn(&format!("NOT fetched, {} did not start: {e}", shell.display())),
    }
    // DittoSR (Vancete/DittoSR, MIT) for its opt-in frame generation, on its own: where its
    // download fails, the runtimes above are untouched.
    let ditto = dest.join("dittosr").join("amd_fidelityfx_dx12.dll");
    let command = format!("& {} -Destination {} -Components DittoSR", quote(&script), quote(&dest));
    match run(&command) {
        Ok(o) if o.status.success() && ditto.is_file() => warn(&format!("DittoSR 0.7.1 is in {}", plain(&ditto))),
        Ok(o) => {
            let said = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            warn(&format!("DittoSR NOT fetched ({}): {}", o.status, lines[lines.len().saturating_sub(3)..].join(" | ")));
        }
        Err(e) => warn(&format!("DittoSR NOT fetched, {} did not start: {e}", shell.display())),
    }
    // Run again when one of them is taken away (a missing file counts as changed).
    for file in ["D3D12/D3D12Core.dll", "fsr/amd_fidelityfx_loader_dx12.dll", "SDL3.dll", "dittosr/amd_fidelityfx_dx12.dll"] {
        println!("cargo:rerun-if-changed={}", dest.join(file).display());
    }
}

/// Embeds `VODKA_BUILD_ID` (set by `scripts/build-release.ps1` to the commit
/// and a per-build nonce; `dev` otherwise) as `BUILD_ID` in `main.rs`. The
/// release script looks for that exact text in the executable it packages,
/// so it cannot ship an executable left over from an earlier build.
/// Shiraz 3.2: writes a resource file with the program's version information (RT_VERSION):
/// FileDescription and ProductName "Shiraz", the launcher's version. Built here from bytes, as
/// the icon is prebuilt, so no resource compiler is needed.
fn version_resource() -> Option<PathBuf> {
    let toml = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../launcher/src-tauri/Cargo.toml");
    let version = std::fs::read_to_string(&toml).ok().and_then(|text| package_version(&text)).unwrap_or_default();
    let out = PathBuf::from(std::env::var_os("OUT_DIR")?).join("shiraz-version.res");
    std::fs::write(&out, version_res(&version)).ok()?;
    Some(out)
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn pad4(bytes: &mut Vec<u8>) {
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
}

/// One block of a VS_VERSIONINFO tree: length, value length, type, key, value, children.
fn version_block(key: &str, value: &[u8], value_length: u16, kind: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend(value_length.to_le_bytes());
    b.extend(kind.to_le_bytes());
    b.extend(wide(key));
    pad4(&mut b);
    b.extend(value);
    for child in children {
        pad4(&mut b);
        b.extend(child);
    }
    let length = b.len() as u16;
    b[..2].copy_from_slice(&length.to_le_bytes());
    b
}

/// The bytes of a .res file holding one RT_VERSION resource for `version` ("3.2.0").
fn version_res(version: &str) -> Vec<u8> {
    let mut n = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0)).chain(std::iter::repeat(0));
    let [a, b, c, d] = [(); 4].map(|_| u32::from(n.next().unwrap_or(0)));
    let (ms, ls) = ((a << 16) | b, (c << 16) | d);
    let mut fixed = Vec::new();
    for word in [0xFEEF_04BDu32, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] {
        fixed.extend(word.to_le_bytes());
    }
    let shown = if version.is_empty() { "dev".to_owned() } else { shown_version(version) };
    let string = |key: &str, value: &str| {
        let v = wide(value);
        version_block(key, &v, (v.len() / 2) as u16, 1, &[])
    };
    let strings = [
        string("CompanyName", "2archiver"),
        string("FileDescription", "Shiraz"),
        string("FileVersion", &shown),
        string("InternalName", "Shiraz"),
        string("LegalCopyright", "GPL-3.0; see the licence and credits that come with it"),
        string("OriginalFilename", "vodka.exe"),
        string("ProductName", "Shiraz"),
        string("ProductVersion", &shown),
    ];
    let table = version_block("040904b0", &[], 0, 1, &strings);
    let string_info = version_block("StringFileInfo", &[], 0, 1, &[table]);
    let translation = version_block("Translation", &0x04B0_0409u32.to_le_bytes(), 4, 0, &[]);
    let var_info = version_block("VarFileInfo", &[], 0, 1, &[translation]);
    let mut data = version_block("VS_VERSION_INFO", &fixed, 52, 0, &[string_info, var_info]);
    pad4(&mut data);
    // A .res file: an empty first entry, then the resource's header and data.
    let mut res = Vec::new();
    for word in [0u32, 32, 0xFFFF, 0xFFFF, 0, 0, 0, 0] {
        res.extend(word.to_le_bytes());
    }
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for half in [0xFFFFu16, 16, 0xFFFF, 1] {
        res.extend(half.to_le_bytes());
    }
    res.extend(0u32.to_le_bytes());
    res.extend(0x0030u16.to_le_bytes());
    res.extend(0x0409u16.to_le_bytes());
    res.extend(0u32.to_le_bytes());
    res.extend(0u32.to_le_bytes());
    res.extend(data);
    res
}

fn build_id() {
    println!("cargo:rerun-if-env-changed=VODKA_BUILD_ID");
    let id = std::env::var("VODKA_BUILD_ID").ok().filter(|v| !v.is_empty());
    println!("cargo:rustc-env=VODKA_BUILD_ID={}", id.as_deref().unwrap_or("dev"));
}

/// Embeds the Shiraz release version as `SHIRAZ_VERSION`, read from the
/// launcher's `Cargo.toml` (the one place a release bumps it), so the game's
/// log says which Shiraz it is. `dev` when that file or its version line is
/// missing.
fn shiraz_version() {
    let toml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../launcher/src-tauri/Cargo.toml");
    println!("cargo:rerun-if-changed={}", toml.display());
    let version = std::fs::read_to_string(&toml).ok().and_then(|text| package_version(&text));
    println!("cargo:rustc-env=SHIRAZ_VERSION={}", version.as_deref().map_or_else(|| "dev".to_owned(), shown_version));
}

/// Shiraz 3.1: the version as people see it, a `.0` patch left off (`3.1.0`
/// reads `3.1`, `3.1.2` stays), as the launcher's `updater::shown_version`.
fn shown_version(v: &str) -> String {
    let parts: Vec<&str> = v.split('.').collect();
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if parts.len() == 3 && parts.iter().all(|p| numeric(p)) && parts[2] == "0" {
        format!("{}.{}", parts[0], parts[1])
    } else {
        v.to_owned()
    }
}

/// The `version = "..."` of a `Cargo.toml`'s `[package]` table.
fn package_version(toml: &str) -> Option<String> {
    let mut in_package = false;
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(rest) = line.strip_prefix("version") {
                let value = rest.trim_start().strip_prefix('=')?.trim();
                return Some(value.trim_matches('"').to_string()).filter(|v| !v.is_empty());
            }
        }
    }
    None
}

/// A replacement's stage names and dxc's target profiles.
const STAGES: [(&str, &str); 4] = [("compute", "cs_6_6"), ("pixel", "ps_6_6"), ("vertex", "vs_6_6"), ("mesh", "ms_6_6")];

/// The target profile of a file named `<16 hex>.<stage>` (without its
/// extension); `None` for any other name.
fn profile(name: &str) -> Option<&'static str> {
    let (hash, stage) = name.split_once('.')?;
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    STAGES.iter().find(|(s, _)| *s == stage).map(|(_, p)| *p)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The newest include under `dir`, by modification time.
fn newest_include(dir: &Path, newest: &mut Option<SystemTime>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            newest_include(&path, newest);
        } else if matches!(path.extension().and_then(|e| e.to_str()), Some("hlsli" | "h")) {
            *newest = (*newest).max(modified(&path));
        }
    }
}

fn dxc() -> PathBuf {
    if let Some(named) = std::env::var_os("DXC").filter(|d| !d.is_empty()) {
        return named.into();
    }
    #[cfg(windows)]
    {
        let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let mut found: Vec<PathBuf> = std::fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|version| version.path().join("x64").join("dxc.exe"))
            .filter(|exe| exe.is_file())
            .collect();
        found.sort();
        if let Some(newest) = found.pop() {
            return newest;
        }
    }
    "dxc".into()
}

/// One file compiled; written beside the output and renamed, so a reader
/// never sees half a file, and on failure the old output stays.
fn compile(dxc: &Path, from: &Path, to: &Path, profile: &str, opt: &str) -> Result<(), String> {
    let part = to.with_extension("dxil.part");
    let run = Command::new(dxc)
        .args(["-nologo", "-T", profile, "-E", "main", "-HV", "2021", opt, "-Qstrip_reflect"])
        .arg(from)
        .arg("-Fo")
        .arg(&part)
        .output()
        .map_err(|e| format!("dxc ({}) did not start: {e}; name the compiler in DXC", dxc.display()))?;
    if !run.status.success() {
        return Err(format!("{}:\n{}", from.display(), String::from_utf8_lossy(&run.stderr)));
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// The loader checks beside the executable and two directories above it.
/// Only the usual `target/<triple>/<profile>` layout reaches the packager's
/// shader folder that way. Stage the same files beside other Cargo builds.
fn stage_replacements(out: &Path, built: &[PathBuf]) {
    let cargo_out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    // <profile>/build/larp-<hash>/out
    let Some(bin) = cargo_out.ancestors().nth(2)
        .filter(|p| p.ends_with("build")).and_then(Path::parent) else {
        println!("cargo:warning=Cannot locate the profile folder from {}", cargo_out.display());
        return;
    };
    if bin.ancestors().nth(2) == out.parent() {
        return;
    }
    let dir = bin.join("shader-replace");
    println!("cargo:rerun-if-changed={}", dir.display());
    let stage = |dir: &Path, files: &[PathBuf]| {
        if !shader_output::stage(dir, files).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            println!("cargo:warning=Leaving custom shader folder intact: {}", dir.display());
            return false;
        }
        true
    };
    if stage(&dir, built) {
        let sidecar = out.join("nvidia-od").join("191ecaed66eea3b1.compute.dxil");
        if sidecar.is_file() {
            stage(&dir.join("nvidia-od"), &[sidecar]);
        }
    }
}

// The output directory is locked across builds. Within a build every job
// owns a distinct destination (and staging file). Limit parallel DXC memory
// use even on large machines, and keep cargo -j1 serial.
fn compile_pending(jobs: Vec<(&Path, PathBuf, &str, &str)>, failed: &mut Vec<String>) {
    if jobs.is_empty() {
        return;
    }
    let compiler = dxc();
    let workers = std::env::var("NUM_JOBS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 4)
        .min(jobs.len());
    let queue = std::sync::Mutex::new(jobs.into_iter());
    let worker = || {
        std::iter::from_fn(|| queue.lock().unwrap().next())
            .filter_map(|(from, to, profile, opt)| compile(&compiler, from, &to, profile, opt).err())
            .collect::<Vec<_>>()
    };
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..workers).map(|_| scope.spawn(worker)).collect();
        failed.extend(worker());
        for handle in others {
            failed.extend(handle.join().unwrap());
        }
    });
    failed.sort_unstable();
}

fn replacements() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let shaders = repo.join("shaders");
    let sources = shaders.join("replace");
    let out = repo.join("target").join("shader-replace");
    println!("cargo:rerun-if-changed={}", shaders.display());
    println!("cargo:rerun-if-changed={}", out.display());
    println!("cargo:rerun-if-env-changed=DXC");
    let Ok(entries) = std::fs::read_dir(&sources) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    // Debug, release and cross-target builds share this output, even with
    // separate Cargo target directories. Serialize the freshness check and
    // publication so another build cannot rename the same DXC staging file.
    let guard = std::fs::File::options().create(true).truncate(false).read(true).write(true)
        .open(repo.join("target").join("shader-replace.lock"))
        .expect("open shader replacement build lock");
    guard.lock().expect("lock shader replacement outputs");
    let mut include = None;
    newest_include(&shaders, &mut include);
    let mut jobs = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut built = Vec::new();
    for path in &files {
        let (Some(name), Some(kind)) =
            (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str()))
        else {
            continue;
        };
        if !matches!(kind, "hlsl" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs") {
            continue;
        }
        let Some(profile) = profile(name) else {
            failed.push(format!("{}: not named <16 hex digits>.<compute|pixel|vertex|mesh>.{kind}", path.display()));
            continue;
        };
        let from = modified(path);
        let extension = if kind == "hlsl" { "dxil" } else { kind };
        let to = out.join(format!("{name}.{extension}"));
        built.push(to.clone());
        if kind != "hlsl" {
            if modified(&to) < from
                && let Err(e) = std::fs::copy(path, &to)
            {
                failed.push(format!("{}: {e}", to.display()));
            }
            continue;
        }
        let fresh = |to: &Path| modified(to).is_some_and(|made| Some(made) >= from && Some(made) >= include);
        if !fresh(&to) {
            jobs.push((path.as_path(), to, profile, "-O3"));
        }
        if name == "191ecaed66eea3b1.compute" {
            let dir = out.join("nvidia-od");
            std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
            println!("cargo:rerun-if-changed={}", dir.display());
            let od = dir.join(format!("{name}.dxil"));
            if !fresh(&od) {
                jobs.push((path.as_path(), od, profile, "-Od"));
            }
        }
    }
    compile_pending(jobs, &mut failed);
    assert!(failed.is_empty(), "replacement shaders:\n{}", failed.join("\n"));
    stage_replacements(&out, &built);
    // Shiraz: what Benchmark mode's receipt compares the folder in use with (G0). Releases leave
    // the retired ones out and the loader does not read them, so they are not in it.
    println!("cargo:rerun-if-changed=../../crates/larp-gpu/src/retired_shaders.rs");
    built.retain(|file| {
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        !RETIRED.iter().any(|r| name.strip_prefix(r).is_some_and(|rest| rest.starts_with('.')))
    });
    match replacement_digest::of_files(&built) {
        Ok(digest) => println!("cargo:rustc-env=SHIRAZ_REPLACEMENTS={digest}"),
        Err(e) => println!("cargo:warning=replacement shaders' digest: {e}"),
    }
}
