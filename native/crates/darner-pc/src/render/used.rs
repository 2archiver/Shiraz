//! Which of the engine's pipelines play uses (Shiraz 3.9; `docs/PC_RENDER.md`, "Pipelines before play").
//!
//! The engine creates some 115,000 pipelines and draws with some 6,000 of them in ten hours of play. All of them take a laptop's processor more than
//! an hour (an i7-10750H: 18 % in nine and a half minutes, 12-29), so play waits for those it uses alone, and the rest is made later. What this
//! renderer drew with itself it writes down ([`super::ahead`]). But a first start has no such list, and there are two others that know:
//!
//! * Shiraz's Default renderer, which draws the same game with the same pipelines, writes down in every run what it drew with: `drawn-pipelines.txt`,
//!   and which of these in the form with the quad mask, `quad-pipelines.txt`, and since 3.9 the programs of compute, `compute-pipelines.txt`. `shiraz-native-start` copies both beside this renderer's lists.
//! * [`EARLY`]: what two first runs of VODKA's asked for from the loading screen to some minutes into the first mission, the programs of compute among
//!   them, which the Default renderer's lists leave out.
//!
//! * [`WAITED`]: the pairs of programs that draws of this renderer stood still for in the logs of players (4.2 and before), because the driver compiled them
//!   in the middle of play: 1,143 pairs, some 2,400 pipelines. They are named by their hashes alone, and every form the engine has of a pair counts. (Left
//!   out: pairs with more than eight forms each.) Nine vertex programs are there with every pixel program the engine has for them: in a tester's 4.2 log one
//!   frame stood still for 41 seconds while thirty of one such family were made one after the other.
//!
//! The first two name a pipeline by a sum over the programs and all of the fixed state as the Default renderer writes it out ([`key`]). So here the same words
//! are written, from the same description.
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;

use windows::Win32::Graphics::Direct3D12::*;

use super::ahead::{Wanted, name_of};
use super::desc::{Graphics, Pipeline};

/// The Default renderer's lists, beside `created-pipelines.bin` (`shiraz-native-start` puts them there).
pub(super) const DRAWN: &str = "default-drawn.txt";
pub(super) const QUADS: &str = "default-quads.txt";
/// The programs of compute it used, whose names are not among those (from Shiraz 3.9 on).
pub(super) const COMPUTES: &str = "default-computes.txt";
/// (VODKA's, GPL-3.0-or-later: names alone, for the build of the game this program is for.)
const EARLY: &str = include_str!("../../../darner-game/src/early_pipelines/b99f876b74d4a77f.txt");

/// A program for shapes or compute, its pixel program or `-`, and `q` if it was wanted in the form with the quad mask too.
const WAITED: &str = include_str!("waited.txt");

type Key = u128;
/// A mesh, vertex or compute program and the pixel program with it (0: none).
type Pair = [u64; 2];

/// What the lists say.
#[derive(Default)]
pub(super) struct Used {
    /// Drawn with whole, or in the form with the quad mask if the name is that form's.
    keys: HashSet<Key>,
    /// Drawn with in the form with the quad mask: the names of the whole forms.
    quads: HashSet<Key>,
    /// [`WAITED`], and whether in the form with the quad mask as well.
    waited: HashMap<Pair, bool>,
    /// So many the Default renderer drew with on this PC.
    pub(super) by_default: usize,
}

/// Where these lists are, if they are there: with others there is something else to make.
pub(super) fn lists(folder: &Path) -> impl Iterator<Item = std::path::PathBuf> {
    [DRAWN, QUADS, COMPUTES].map(|name| folder.join(name)).into_iter().filter(|list| list.is_file())
}

fn keys(text: &str) -> HashSet<Key> {
    text.lines().map(str::trim).filter(|line| line.len() == 32).filter_map(|line| Key::from_str_radix(line, 16).ok()).collect()
}

fn waited(text: &str) -> HashMap<Pair, bool> {
    let hash = |word: &str| u64::from_str_radix(word, 16).ok();
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (first, pixel) = (hash(words.next()?)?, words.next()?);
            Some(([first, if pixel == "-" { 0 } else { hash(pixel)? }], words.next() == Some("q")))
        })
        .collect()
}

impl Used {
    /// The lists in `folder`, as far as they are there, and [`EARLY`].
    pub(super) fn read(folder: &Path) -> Used {
        let list = |name: &str| keys(&std::fs::read_to_string(folder.join(name)).unwrap_or_default());
        let (mut all, quads) = (list(DRAWN), list(QUADS));
        let by_default = all.len();
        all.extend(list(COMPUTES));
        all.extend(keys(EARLY));
        Used { keys: all, quads, waited: waited(WAITED), by_default }
    }

    /// In which forms `of` is among them: whole, and with the quad mask.
    pub(super) fn has(&self, of: &Pipeline) -> [bool; 2] {
        let mut has = [false; 2];
        for key in of_default(of).into_iter().flatten() {
            has[0] |= self.keys.contains(&key);
            has[1] |= self.quads.contains(&key) || self.keys.contains(&with_the_mask(key));
        }
        if let Some(&quad) = of.mesh.or(of.vertex).or(of.compute).and_then(|first| self.waited.get(&[first, of.pixel.unwrap_or(0)])) {
            has = [true, has[1] || quad];
        }
        has[1] &= of.graphics.is_some();
        has
    }

    /// Those of `all` they name, but for those of `before`.
    pub(super) fn among(&self, all: &[Pipeline], before: &[Wanted]) -> Vec<Wanted> {
        let mut had: HashSet<_> = before.iter().map(|(of, quad)| name_of(of, *quad)).collect();
        // (A sum over half a page of words for each of 200,000: a second or two for one thread.)
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).max(1);
        let has: Vec<[bool; 2]> = std::thread::scope(|s| {
            let some = all.chunks(all.len().div_ceil(threads).max(1));
            let all: Vec<_> = some.map(|some| s.spawn(move || some.iter().map(|of| self.has(of)).collect::<Vec<_>>())).collect();
            all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
        });
        let mut found = Vec::new();
        for (of, has) in all.iter().zip(has) {
            for quad in [false, true] {
                if has[usize::from(quad)] && had.insert(name_of(of, quad)) {
                    found.push((of.clone(), quad));
                }
            }
        }
        found
    }
}

/// The Default renderer's name of the form with the quad mask (its `quad_key`).
fn with_the_mask(key: Key) -> Key {
    short(&blake3::hash(format!("{key:032x} quad mask").as_bytes()))
}

fn short(sum: &blake3::Hash) -> Key {
    Key::from_be_bytes(*sum.as_bytes().first_chunk().expect("thirty-two are more"))
}

/// Formats a card may refuse to draw into, and what the Default renderer has in their place then (its `target_format`).
const STAND_INS: [(i32, i32); 3] = [(86, 28), (115, 28), (67, 10)];

/// What the Default renderer calls a pipeline (its `make::key_of`): one name; two where it depends on the card which formats it has.
fn of_default(of: &Pipeline) -> [Option<Key>; 2] {
    let depends = of.graphics.as_ref().is_some_and(|g| g.targets.RTFormats.iter().any(|f| STAND_INS.iter().any(|s| s.0 == f.0)));
    [Some(key(of, false)), depends.then(|| key(of, true))]
}

fn key(of: &Pipeline, stands_in: bool) -> Key {
    let mut sum = blake3::Hasher::new();
    // (In the order the engine passes them.)
    for (stage, program) in [("vertex", of.vertex), ("pixel", of.pixel), ("compute", of.compute), ("mesh", of.mesh)] {
        if let Some(hash) = program {
            sum.update(stage.as_bytes());
            sum.update(format!("{hash:016x}").as_bytes());
        }
    }
    if let Some(g) = &of.graphics {
        sum.update(described(g, stands_in).as_bytes());
    }
    short(&sum.finalize())
}

/// Three formats of the console's own by the numbers a PC has for them.
fn of_pc(format: i32) -> i32 {
    match format {
        118..=120 => format - 73,
        other => other,
    }
}

/// The fixed state in the Default renderer's words (its `GraphicsState::describe`), which are those Rust has for the structures.
fn described(g: &Graphics, stands_in: bool) -> String {
    let d = &g.depth;
    let depth = D3D12_DEPTH_STENCIL_DESC {
        DepthEnable: d.DepthEnable,
        DepthWriteMask: d.DepthWriteMask,
        DepthFunc: d.DepthFunc,
        StencilEnable: d.StencilEnable,
        StencilReadMask: d.StencilReadMask,
        StencilWriteMask: d.StencilWriteMask,
        FrontFace: d.FrontFace,
        BackFace: d.BackFace,
    };
    let mut targets = g.targets;
    for f in &mut targets.RTFormats {
        f.0 = of_pc(f.0);
        if let Some(other) = STAND_INS.iter().find(|s| stands_in && s.0 == f.0) {
            f.0 = other.1;
        }
    }
    let inputs: Vec<String> = g
        .inputs
        .iter()
        .map(|i| {
            let name = std::ffi::CString::new(i.name.strip_suffix(&[0]).unwrap_or(&i.name)).unwrap_or_default();
            format!("{name:?} {} {} {} {} {} {}", i.index, of_pc(i.format.0), i.slot, i.offset, u32::from(i.per_instance), i.step)
        })
        .collect();
    let bounds = if d.DepthBoundsTestEnable.as_bool() { " depth-bounds" } else { "" };
    let mut out = String::with_capacity(2560);
    let _ = write!(
        out,
        "{:?} {} {:?} {depth:?}{bounds} {inputs:?} {} {} {targets:?} {} {:?}",
        g.blend,
        g.sample_mask,
        g.rasterizer,
        g.strip_cut.0,
        g.topology,
        of_pc(g.depth_format.0),
        g.samples
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::ahead::tests::{compute, of, pair};
    use crate::render::compiled::tests::folder;

    /// The list that comes with Shiraz has what the first runs asked for, under the names those wrote down. (So the words here are the Default
    /// renderer's to the letter: one that differs changes every name.)
    #[test]
    fn the_default_renderers_names_are_found_in_the_shipped_list() {
        let packed = include_bytes!("../../../../apps/start/pipelines/render.pipelines.deflate");
        let mut list = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&packed[..]), &mut list).unwrap();
        let (all, _) = crate::render::created::list(&list).unwrap();
        let mut used = Used::read(Path::new("there is no such folder"));
        let waited = std::mem::take(&mut used.waited);
        assert_eq!((used.by_default, used.keys.len()), (0, 1970));
        let began = std::time::Instant::now();
        let found = used.among(&all, &[]);
        println!("{} of {} pipelines found in {:?}", found.len(), all.len(), began.elapsed());
        let computes = found.iter().filter(|(p, _)| p.compute.is_some()).count();
        assert_eq!((found.len(), computes), (1587, 989));
        assert!(used.among(&all, &found).is_empty(), "each once");
        // What players' draws waited for: every pair is one of the engine's, and they are not many more to make.
        assert_eq!(waited.len(), 1143);
        let pairs: HashSet<Pair> = all.iter().filter_map(|p| Some([p.mesh.or(p.vertex).or(p.compute)?, p.pixel.unwrap_or(0)])).collect();
        assert!(waited.keys().all(|pair| pairs.contains(pair)));
        used.waited = waited;
        let more = used.among(&all, &found);
        println!("{} more that draws waited for", more.len());
        assert!((1700..=2500).contains(&more.len()), "{}", more.len());
    }

    #[test]
    fn what_the_default_renderer_drew_with_is_known_in_its_form() {
        let at = folder("used");
        std::fs::create_dir_all(&at).unwrap();
        let all = [compute(7), pair(1, 2), pair(3, 4), pair(5, 6), pair(7, 8)].map(|w| of(&w));
        let name = |i: usize| of_default(&all[i])[0].unwrap();
        // One drawn whole, one whose name is the masked form's, one named by its whole form among the masked; and lines that are no names.
        std::fs::write(at.join(DRAWN), format!("{:032x}\n{:032x}\r\nnot a name\n\n12", name(1), with_the_mask(name(2)))).unwrap();
        std::fs::write(at.join(QUADS), format!("{:032x}\n", name(3))).unwrap();
        let used = Used::read(&at);
        assert_eq!(used.by_default, 2);
        let found = |before: &[Wanted]| used.among(&all, before).iter().map(|(p, quad)| (p.vertex.unwrap(), *quad)).collect::<Vec<_>>();
        assert_eq!(found(&[]), [(1, false), (3, true), (5, true)]);
        assert_eq!(found(&[(all[1].clone(), false), (all[2].clone(), false)]), [(3, true), (5, true)]);
        let _ = std::fs::remove_dir_all(&at);
    }
}
