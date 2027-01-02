//! Shiraz 4.2: the two programs a mesh program comes apart into (`larp_shader::emit::mesh_as_vertices`), kept beside the translations, so that a start
//! reads them and does not take some thousand mesh programs apart again.
//!
//! And why the translations of 4.1 are still good ([`without_shapes`]): what that needed in the translator stands between two marks there, changes no
//! translation, and is left out of what the translations go by. A PC that has them translates nothing again because of it.
use std::borrow::Cow;
use std::sync::OnceLock;

use larp_pipeline::CacheKey;
use larp_shader::dxbc::{Container, FourCC};
use larp_shader::emit::HostShader;

use super::{Cache, build, hash_source_normalized};

const BEGINS: &str = concat!("/*shapes", "{*/");
const ENDS: &str = concat!("/*}", "shapes*/");
/*later{*/
/// What came into the translator after 4.2: it changes the translations of the programs named in `emit/by_hash.rs` alone, whose own digest says so
/// (`larp_shader::emit::rules_for`), so every other one a PC has stays good.
const LATER: [&str; 2] = [concat!("/*later", "{*/"), concat!("/*}", "later*/")];

fn without_later(source: &str) -> Cow<'_, str> {
    let [begins, ends] = LATER;
    if !source.contains(begins) {
        return Cow::Borrowed(source);
    }
    let mut parts = source.split(begins);
    let mut kept = parts.next().unwrap_or_default().to_owned();
    parts.for_each(|part| kept.push_str(part.split_once(ends).map_or("", |rest| rest.1)));
    Cow::Owned(kept)
}

/// `source` without either kind of marks: what the translations go by.
pub(super) fn of_the_translations(source: &str) -> String {
    without_shapes(&without_later(source)).into_owned()
}
/*}later*/

/// `source` without what stands between the marks; what has no second mark goes on to the end.
///
/// Whoever changes the translator changes it outside of them. Should what is between them ever change a translation, the marks have to go.
pub(super) fn without_shapes(source: &str) -> Cow<'_, str> {
    if !source.contains(BEGINS) {
        return Cow::Borrowed(source);
    }
    let mut kept = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(BEGINS) {
        kept.push_str(&rest[..at]);
        rest = rest[at..].find(ENDS).map_or("", |to| &rest[at + to + ENDS.len()..]);
    }
    kept.push_str(rest);
    Cow::Owned(kept)
}

/// A mesh program's two others.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Apart {
    pub(crate) vertex: Vec<u8>,
    pub(crate) corners: Vec<u8>,
    /// What `corners` reads: register, space, class.
    pub(crate) reads: Vec<(u32, u32, u8)>,
}

/// The programs of `container`, a mesh program whose translation the pipeline has is `cached` and stands with `original`, for the pixel program `pixel`.
/// `Err`: why there are none. Kept on the disk either way.
pub(crate) fn mesh(container: &[u8], cached: &[u8], original: &HostShader, pixel: Option<&[u8]>, lean: bool) -> Result<Apart, String> {
    let make = || {
        let mut two = larp_shader::emit::mesh_as_vertices(container, cached, pixel, lean)?;
        let vertex = std::mem::take(&mut two.vertex.dxil);
        let same = HostShader { dxil: Vec::new(), ..original.clone() } == two.vertex;
        same.then(|| Apart { vertex, corners: two.corners.dxil, reads: two.reads }).ok_or_else(|| "it reads other things as a vertex program".to_owned())
    };
    match super::CACHE.disk.get() {
        Some(cache) => kept(cache, &key(container, cached, pixel, lean), make),
        None => make(),
    }
}

fn key(container: &[u8], cached: &[u8], pixel: Option<&[u8]>, lean: bool) -> CacheKey {
    // The whole translator, with what stands between the marks.
    static WHOLE: OnceLock<[u8; 32]> = OnceLock::new();
    let whole = WHOLE.get_or_init(|| {
        let mut hash = blake3::Hasher::new();
        for source in larp_shader::sources().iter().copied().chain([include_str!("apart.rs")]) {
            /*later{*/
            let kept = without_later(source);
            if kept.is_empty() {
                continue;
            }
            let source = &*kept;
            /*}later*/
            hash_source_normalized(&mut hash, source);
        }
        *hash.finalize().as_bytes()
    });
    let mut hash = blake3::Hasher::new();
    hash.update(whole).update(build()).update(&[u8::from(lean), u8::from(pixel.is_some())]);
    // (Of the pixel program only what it takes in counts, `larp_shader::emit::link_mesh`.)
    let takes = pixel.and_then(|p| Container::parse(p).ok()).and_then(|c| c.part(FourCC::ISG1).map(|part| part.data.to_vec())).unwrap_or_default();
    for bytes in [container, cached, &takes] {
        hash.update(&(bytes.len() as u64).to_le_bytes()).update(bytes);
    }
    CacheKey::for_version("mesh-apart", 1, hash.finalize().as_bytes())
}

fn kept(cache: &Cache, key: &CacheKey, make: impl FnOnce() -> Result<Apart, String>) -> Result<Apart, String> {
    if let Some(known) = std::fs::read(cache.path_for(key)).ok().and_then(|bytes| read(key, &bytes)) {
        return known;
    }
    let made = make();
    if cache.store(key, &written(key, &made)).is_err() {
        super::CACHE.store_failures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    made
}

fn digest(key: &CacheKey, body: &[u8]) -> [u8; 32] {
    *blake3::Hasher::new().update(key.as_bytes()).update(body).finalize().as_bytes()
}

fn written(key: &CacheKey, made: &Result<Apart, String>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut part = |bytes: &[u8]| {
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(bytes);
    };
    match made {
        Ok(two) => {
            let reads: Vec<u8> = two.reads.iter().flat_map(|&(register, space, class)| [register, space, class.into()]).flat_map(u32::to_le_bytes).collect();
            for bytes in [&two.vertex, &two.corners, &reads] {
                part(bytes);
            }
        }
        Err(why) => part(why.as_bytes()),
    }
    out.extend(digest(key, &out));
    out
}

fn read(key: &CacheKey, bytes: &[u8]) -> Option<Result<Apart, String>> {
    let (mut body, sum) = bytes.split_last_chunk::<32>()?;
    if digest(key, body) != *sum {
        return None;
    }
    let mut parts = Vec::new();
    while !body.is_empty() {
        let (long, rest) = body.split_first_chunk::<4>()?;
        let (part, rest) = rest.split_at_checked(u32::from_le_bytes(*long) as usize)?;
        parts.push(part);
        body = rest;
    }
    match parts[..] {
        [why] => Some(Err(String::from_utf8_lossy(why).into_owned())),
        [vertex, corners, reads] => {
            let word = |at: &[u8]| Some(u32::from_le_bytes(at.try_into().ok()?));
            let reads = reads.chunks(12).map(|r| Some((word(r.get(..4)?)?, word(r.get(4..8)?)?, word(r.get(8..12)?)? as u8))).collect::<Option<_>>()?;
            Some(Ok(Apart { vertex: vertex.to_vec(), corners: corners.to_vec(), reads }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_translations_of_4_1_are_still_good() {
        let mut hash = blake3::Hasher::new();
        for source in larp_shader::sources().iter().copied().chain([include_str!("../shader_cache.rs")]) {
            // (Git on Windows gives texts over several lines other ends of lines, in 4.1's build as in this one.)
            /*later{*/ let source = &*without_later(source); /*}later*/
            let kept = without_shapes(source).replace("\r\n", "\n");
            if !kept.is_empty() {
                hash_source_normalized(&mut hash, &kept);
            }
        }
        // (A translator that translates something in another way has another one: then this test goes, and the marks with it.)
        assert_eq!(hash.finalize().to_hex().as_str(), "666385f2611cf9cd96b95d66b239f094d6c62c5aeb23ebd0b19cf18e85c9a08c");
    }

    /*later{*/
    /// (Here the marks of 4.2 count, and what came after does not.)
    #[test]
    fn the_programs_4_2_took_apart_are_still_good() {
        let mut hash = blake3::Hasher::new();
        for source in larp_shader::sources().iter().copied().chain([include_str!("apart.rs")]) {
            let kept = without_later(source).replace("\r\n", "\n");
            if !kept.is_empty() {
                hash_source_normalized(&mut hash, &kept);
            }
        }
        assert_eq!(hash.finalize().to_hex().as_str(), "d38c72b476b0a93064f2d29310ea86d2fa400783f6c81d03e9d1f3bc94702a56");
    }

    #[test]
    fn what_came_later_is_left_out_of_both() {
        let [begins, ends] = LATER;
        let text = format!("a{begins}b{ends}c{BEGINS}d{begins}e{ends}{ENDS}f");
        assert_eq!(without_later(&text), format!("ac{BEGINS}d{ENDS}f"));
        assert_eq!(of_the_translations(&text), "acf");
    }
    /*}later*/

    #[test]
    fn what_stands_between_the_marks_is_left_out() {
        let text = format!("a{BEGINS}b{ENDS}c{BEGINS}d{ENDS}{BEGINS}e");
        assert_eq!(without_shapes(&text), "ac");
        assert_eq!(without_shapes("abc"), "abc");
        assert_eq!(without_shapes(BEGINS), "");
    }

    #[test]
    fn two_programs_come_back_from_the_disk() {
        let root = std::env::temp_dir().join(format!("shiraz-apart-{}", std::process::id()));
        let cache = Cache::open(&root).unwrap();
        let key = |n: u8| CacheKey::for_version("mesh-apart", 1, &[n]);
        let two = Apart { vertex: vec![1, 2, 3], corners: vec![4; 9], reads: vec![(5, 6, 2), (7, 0, 0)] };
        assert_eq!(kept(&cache, &key(1), || Ok(two.clone())), Ok(two.clone()));
        assert_eq!(kept(&cache, &key(1), || panic!("it is there")), Ok(two.clone()));
        // Why there are none is kept too.
        assert_eq!(kept(&cache, &key(2), || Err("so".to_owned())), Err("so".to_owned()));
        assert_eq!(kept(&cache, &key(2), || panic!("it is there")), Err("so".to_owned()));
        // Another's, or a broken one, is made again.
        std::fs::copy(cache.path_for(&key(2)), cache.path_for(&key(1))).unwrap();
        assert_eq!(kept(&cache, &key(1), || Ok(two.clone())), Ok(two.clone()));
        let _ = std::fs::remove_dir_all(root);
    }
}
