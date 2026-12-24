use std::io;
use std::path::{Path, PathBuf};

/// The digest of the replacement shaders `files`: BLAKE3 over each one's name and content, in the
/// order of their names. The build records it (`build.rs`), and Benchmark mode compares the
/// folder in use with it (`larp-gpu`'s `shader_replace`), so both use this file.
#[allow(dead_code)] // (each of the two takes one of the functions from outside)
pub fn of_files(files: &[PathBuf]) -> io::Result<String> {
    let mut named: Vec<(String, &PathBuf)> =
        files.iter().filter_map(|f| Some((f.file_name()?.to_str()?.to_owned(), f))).collect();
    named.sort();
    let mut all = blake3::Hasher::new();
    for (name, file) in named {
        all.update(&(name.len() as u64).to_le_bytes());
        all.update(name.as_bytes());
        all.update(blake3::hash(&std::fs::read(file)?).as_bytes());
    }
    Ok(all.finalize().to_hex().to_string())
}

/// [`of_files`] for the files right in `dir`, without those `left_out` names (a file an older
/// release left there and the loader does not read) and hidden ones.
#[allow(dead_code)]
pub fn of(dir: &Path, left_out: impl Fn(&str) -> bool) -> io::Result<String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if path.is_file() && !name.starts_with('.') && !left_out(name) {
            files.push(path);
        }
    }
    of_files(&files)
}
