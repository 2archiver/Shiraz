//! The list of the pipelines the game is known to create, which comes with Shiraz (`pipelines/README.md`): inside this program, small, and written
//! beside the pack, where the renderer reads it (`render.pipelines`). With it Prepare Shaders compiles what play needs on a PC no game ever ran
//! on. Without it only the 2,682 compute programs could be, and the rest was compiled while playing.

use std::io::Read;
use std::path::Path;

/// The list, deflated; how long it is and its BLAKE3 when it is not.
const PACKED: &[u8] = include_bytes!("../pipelines/render.pipelines.deflate");
const BYTES: usize = 60_896_329;
const SUM: &str = include_str!("../pipelines/render.pipelines.blake3");
/// Its name beside the pack: the pack's, with this ending. The note says which list lies there.
const FILE: &str = "render.pipelines";
const NOTE: &str = "render.pipelines.for";

fn whole() -> Result<Vec<u8>, String> {
    let mut list = Vec::with_capacity(BYTES);
    flate2::read::DeflateDecoder::new(PACKED).take(BYTES as u64 + 1).read_to_end(&mut list).map_err(|e| e.to_string())?;
    if list.len() != BYTES || blake3::hash(&list).to_hex().as_str() != SUM.trim() {
        return Err("this program's own list is damaged".into());
    }
    Ok(list)
}

/// Puts the list into `folder`, where another one or none is there. Whether it was written: one that is right is not touched, for with a file of
/// another date the renderer goes through everything it has compiled again.
pub fn put(folder: &Path) -> Result<bool, String> {
    let (list, note) = (folder.join(FILE), folder.join(NOTE));
    let there = std::fs::metadata(&list).is_ok_and(|m| m.is_file() && m.len() == BYTES as u64);
    if there && std::fs::read_to_string(&note).is_ok_and(|was| was.trim() == SUM.trim()) {
        return Ok(false);
    }
    let bytes = whole()?;
    // (The note is lost, or the file is another of the same length.)
    let new = !there || std::fs::read(&list).ok().as_deref() != Some(&bytes[..]);
    if new {
        crate::put(&list, &bytes).map_err(|e| format!("{}: {e}", list.display()))?;
    }
    crate::put(&note, SUM.trim().as_bytes()).map_err(|e| format!("{}: {e}", note.display()))?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_inside_is_whole() {
        let list = whole().unwrap();
        assert_eq!(&list[..8], b"VICPSOS1");
    }

    #[test]
    fn it_is_written_once_and_again_only_over_another() {
        let folder = std::env::temp_dir().join(format!("shiraz-list-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(put(&folder), Ok(true));
        let when = || std::fs::metadata(folder.join(FILE)).unwrap().modified().unwrap();
        let first = when();
        assert_eq!(put(&folder), Ok(false));
        std::fs::remove_file(folder.join(NOTE)).unwrap();
        assert_eq!(put(&folder), Ok(false), "right, though its note is lost");
        assert_eq!(when(), first, "its date stays");
        std::fs::write(folder.join(FILE), b"VICPSOS1").unwrap();
        assert_eq!(put(&folder), Ok(true));
        assert_eq!(std::fs::metadata(folder.join(FILE)).unwrap().len(), BYTES as u64);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
