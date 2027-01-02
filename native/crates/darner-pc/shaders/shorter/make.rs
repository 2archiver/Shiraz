//! Makes the programs of `src/render/shorter/list.rs` from their sources here, with Microsoft's compiler (`DXC` names it, else the newest of the Windows SDK).
//! They are committed beside them, for the build has no compiler. In this folder: `rustc -O --edition 2024 make.rs && ./make <where to>`. (After the build
//! script of Mandy's native renderer, GPL-3.0-or-later; the step behind the compiler is after Tequila's `restore_mad`.)
mod assembled;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

type Made = (&'static str, &'static str, &'static str, &'static [&'static str]);

macro_rules! shorter {
    ($(($hash:literal, $stage:ident, $binds:literal, $name:literal, $profile:literal, $source:literal, [$($more:literal),*])),* $(,)?) => {
        &[$(($name, $profile, $source, &[$($more),*])),*]
    };
}

const ALL: &[Made] = include!("../../src/render/shorter/list.rs");

/// Stands among what the compiler is told of a program whose products and sums are to come out as they stand in its source (`-Gis`) and whose `mad`s may be
/// done in one step, as the game's are. The compiler knows all or nothing of that: `-Gis` marks the `mad`s too, and NVIDIA's cards then take two steps.
const FUSED: &str = "@fused";

fn fused(dxc: &Path, program: &Path) -> Result<(), String> {
    let said = Command::new(dxc).arg("-dumpbin").arg(program).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&said.stdout).replace('\r', "");
    let (mut out, mut many) = (String::with_capacity(text.len()), 0);
    for line in text.lines() {
        match line.split_once(", !dx.precise !").filter(|_| line.contains("@dx.op.tertiary.f32(i32 46,")) {
            Some((before, behind)) => {
                many += 1;
                out.extend([before, behind.trim_start_matches(|c: char| c.is_ascii_digit())]);
            }
            None => out += line,
        }
        out.push('\n');
    }
    if many == 0 {
        return Err("no `mad` of it was marked".into());
    }
    std::fs::write(program, assembled::assembled(dxc, &out)?).map_err(|e| e.to_string())
}

fn compiler() -> PathBuf {
    if let Some(named) = std::env::var_os("DXC").filter(|d| !d.is_empty()) {
        return named.into();
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let newest = std::fs::read_dir(kits).into_iter().flatten().flatten().map(|v| v.path().join(r"x64\dxc.exe")).filter(|p| p.is_file()).max();
    newest.unwrap_or_else(|| "dxc".into())
}

fn main() {
    let to = PathBuf::from(std::env::args().nth(1).expect("where to"));
    std::fs::create_dir_all(&to).expect("that folder");
    let (dxc, left, wrong) = (compiler(), Mutex::new(ALL.iter()), Mutex::new(0));
    println!("{}", dxc.display());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let Some(&(name, profile, source, more)) = left.lock().unwrap().next() else { break };
                    let at = to.join(format!("{name}.dxil"));
                    let run = Command::new(&dxc)
                        .args(["-nologo", "-T", profile, "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect", "-Qstrip_debug"])
                        .args(more.iter().filter(|m| **m != FUSED))
                        .arg("-Fo")
                        .arg(&at)
                        .arg(source)
                        .output()
                        .unwrap_or_else(|e| panic!("{}: {e}; name the compiler in DXC", dxc.display()));
                    let done = if !run.status.success() { Err(String::from_utf8_lossy(&run.stderr).into_owned()) } else if more.contains(&FUSED) { fused(&dxc, &at) } else { Ok(()) };
                    if let Err(why) = done {
                        *wrong.lock().unwrap() += 1;
                        println!("{name}: {why}");
                    }
                }
            });
        }
    });
    let wrong = *wrong.lock().unwrap();
    println!("{} programs, {wrong} not made", ALL.len());
    std::process::exit(wrong.min(1));
}
