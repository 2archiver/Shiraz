//! Programs of the game in a shorter form that draws the same picture.
//!
//! The pack has the translation of each of the game's programs. For those in `shorter/list.rs` there is a source in `shaders/shorter` that comes to the same
//! values with less work, and it runs in the translation's place. It reads by register, so all depends on the registers meaning what they meant when it was
//! written. Three things have to hold, or the pack's own runs ([`Shorter::why_not`]):
//! * the binding data the pack has for the program is, byte for byte, what the source was written against (its BLAKE3 is in the list);
//! * both declare the same signatures: what a mesh program hands on is what the pixel program behind it takes;
//! * it declares nothing to bind, and asks nothing of the card, that the pack's own does not (but waves, which all of these cards have).
//!
//! A program of ours in the pack therefore stays, and a driver that refuses one of these gets the pack's ([`super::pack::Pack::own`]).
//!
//! NVIDIA's cards alone. The sources are Mandy's (568196797, GPL-3.0-or-later), most of them from Tequila by recompdev (GPL-3.0-or-later), one from Coroq
//! (`4fb416369fc50b6e`, GPL-3.0-or-later). Mandy held each against the pack's own off the game on an RTX 4070 Laptop, with made-up inputs: most come out the
//! same to the last bit, the tiled lighting and the sun's shadow in half-lit tiles end on other last bits in some places. Less time there: lights of each
//! cell 42 to 48 %, tiled lighting half of it where there are lamps, the sun's shadow in half-lit tiles three quarters, its glow 14 to 54 %. Nobody has timed
//! them on a GTX 16. By the card's own clock in players' logs the largest of them are 1 to 5 ms of a frame of 40 to 90.
//!
//! Its shorter mesh programs are left out: on these cards Shiraz draws most of those as vertex programs ([`super::corners`]), which take no part in them.
//!
//! `SHIRAZ_SHORTER=0` turns them off, `=<hash>[,...]` all but those named.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::desc::Stage;
use super::driver_profile::NVIDIA;
use super::mfg::{Arch, classify_adapter_description};
use super::renewed::{declared, part, word};

struct Shorter {
    hash: u64,
    stage: Stage,
    /// The first eight bytes of the BLAKE3 of the binding data, as they are read.
    binds: u64,
    code: &'static [u8],
}

macro_rules! shorter {
    ($(($hash:literal, $stage:ident, $binds:literal, $name:literal, $profile:literal, $source:literal, [$($more:literal),*])),* $(,)?) => {
        &[$(Shorter { hash: $hash, stage: Stage::$stage, binds: $binds, code: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/shorter/", $name, ".dxil")) }),*]
    };
}

static ALL: &[Shorter] = include!("shorter/list.rs");

/// Those an RTX 50 does without: nobody has seen one compile them. Of other sources for the same two the compiler of drivers 616.00 to 620.99 saw no end
/// on these cards.
const NOT_ON_RTX50: [u64; 2] = [0xbe6c_e5d8_49d5_1127, 0x922e_1d0e_e1e1_9a85];

static ON_NVIDIA: AtomicBool = AtomicBool::new(false);
static ON_RTX50: AtomicBool = AtomicBool::new(false);

/// Says what the renderer draws with, before the first program is asked for. (Under Wine another compiler makes them, and nobody has looked.)
pub(super) fn drawn_with(vendor: u32, name: &str, wine: bool) {
    ON_RTX50.store(classify_adapter_description(name) == Arch::Blackwell, Relaxed);
    ON_NVIDIA.store(vendor == NVIDIA && !wine, Relaxed);
}

/// Which are not to run.
#[derive(Debug, PartialEq, Eq)]
enum Off {
    None,
    All,
    Some(Vec<u64>),
}

impl Off {
    fn read(value: Option<&str>, nvidia: bool, rtx50: bool) -> Self {
        match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
            _ if !nvidia => Self::All,
            "1" | "on" | "true" | "yes" => Self::None,
            "" if rtx50 => Self::Some(NOT_ON_RTX50.to_vec()),
            "" => Self::None,
            "0" | "off" | "false" | "no" => Self::All,
            named => Self::Some(named.split(',').filter_map(|n| u64::from_str_radix(n.trim().trim_start_matches("0x"), 16).ok()).collect()),
        }
    }

    fn has(&self, hash: u64) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Some(named) => named.contains(&hash),
        }
    }
}

fn off() -> &'static Off {
    static OFF: OnceLock<Off> = OnceLock::new();
    OFF.get_or_init(|| {
        // (After runs that ended badly what is new stands back.)
        let off = if shiraz_fixes::careful::new("SHIRAZ_SHORTER") { Off::read(std::env::var("SHIRAZ_SHORTER").ok().as_deref(), ON_NVIDIA.load(Relaxed), ON_RTX50.load(Relaxed)) } else { Off::All };
        if off != Off::All {
            tracing::info!(but = ?off, "PC renderer: programs of the game in a shorter form (SHIRAZ_SHORTER)");
        }
        off
    })
}

/// A program's signature: stream, name, index, meaning, type, register, components, precision of each entry.
type Signature = Vec<(u32, Vec<u8>, [u32; 6])>;

fn signature(code: &[u8], name: &[u8; 4]) -> Option<Signature> {
    let Some(part) = part(code, name) else { return Some(Vec::new()) };
    let mut out = (0..word(part, 0)? as usize)
        .map(|n| {
            let at = |field: usize| word(part, 8 + 32 * n + 4 * field);
            let text = part.get(at(1)? as usize..)?;
            let text = text.split(|&b| b == 0).next()?.to_ascii_uppercase();
            // (Of the components those it has, not which of them are read: a shorter program may leave one out.)
            Some((at(0)?, text, [at(2)?, at(3)?, at(4)?, at(5)?, at(6)? & 0xff, at(7)?]))
        })
        .collect::<Option<Signature>>()?;
    out.sort_unstable();
    Some(out)
}

/// What a program asks of a card (`D3D_SHADER_REQUIRES_...`).
fn asks(code: &[u8]) -> u64 {
    part(code, b"SFI0").and_then(|p| p.first_chunk()).map_or(0, |b| u64::from_le_bytes(*b))
}

/// What every NVIDIA card with mesh programs can do, so these may ask for it where the pack's own does not: waves (`D3D_SHADER_REQUIRES_WAVE_OPS`).
const WAVES: u64 = 0x4000;

impl Shorter {
    /// What keeps it from running in the place of `code`, which binds what `bindings` says.
    fn why_not(&self, bindings: &[u8], code: &[u8]) -> Option<&'static str> {
        if blake3::hash(bindings).as_bytes()[..8] != self.binds.to_be_bytes() {
            Some("other binding data")
        } else if asks(self.code) & !(asks(code) | WAVES) != 0 {
            Some("it asks more of the card")
        } else if ![b"ISG1", b"OSG1", b"PSG1"].iter().all(|name| signature(self.code, name).is_some_and(|own| Some(own) == signature(code, name))) {
            Some("another signature")
        } else if !declared(code).zip(declared(self.code)).is_some_and(|(there, own)| own.iter().all(|d| there.contains(d))) {
            Some("it binds what the pack's does not")
        } else {
            None
        }
    }
}

/// The shorter code of program `hash`, of which a pack has `code` and `bindings`.
pub(super) fn of(hash: u64, stage: Stage, bindings: &[u8], code: &[u8]) -> Option<&'static [u8]> {
    on(off(), hash, stage, bindings, code)
}

fn on(off: &Off, hash: u64, stage: Stage, bindings: &[u8], code: &[u8]) -> Option<&'static [u8]> {
    let one = ALL.iter().find(|s| s.hash == hash && s.stage == stage)?;
    (!off.has(hash) && one.why_not(bindings, code).is_none()).then_some(one.code)
}

/// Says once how many of those that are on run, and which the pack leaves aside, and why. `there`: the binding data and the code it has for a program, if a
/// shorter one would run in its place.
pub(super) fn say<'a, C: std::ops::Deref<Target = [u8]>>(there: impl Fn(u64, Stage) -> Option<(&'a [u8], C)>) {
    let off = off();
    let (mut run, mut aside) = (0, Vec::new());
    for s in ALL.iter().filter(|s| !off.has(s.hash)) {
        match there(s.hash, s.stage).map(|(bindings, code)| s.why_not(bindings, &code)) {
            Some(None) => run += 1,
            Some(Some(why)) => aside.push(format!("{:016x} {:?} ({why})", s.hash, s.stage)),
            None => aside.push(format!("{:016x} {:?} (not in the pack)", s.hash, s.stage)),
        }
    }
    if run > 0 || !aside.is_empty() {
        tracing::info!("PC renderer: {run} shorter programs run in the place of the pack's; left aside: {}", if aside.is_empty() { "none".into() } else { aside.join(", ") });
    }
}

/// Another name when others of these run: a preparation from before has their pipelines with other programs ([`super::prepare`]).
pub(super) fn named() -> super::compiled::Name {
    use super::compiled::{NAMELESS, name};
    let off = off();
    ALL.iter().filter(|s| !off.has(s.hash)).fold(NAMELESS, |of, s| name(name(of, &s.hash.to_le_bytes()), blake3::hash(s.code).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_there_once_and_whole() {
        for (n, s) in ALL.iter().enumerate() {
            assert!(s.code.starts_with(b"DXBC") && word(s.code, 24).unwrap() as usize == s.code.len(), "{:016x}", s.hash);
            assert!(s.code[4..20].iter().any(|&b| b != 0), "{:016x} is not signed", s.hash);
            assert!(s.stage != Stage::Mesh, "{:016x}", s.hash);
            assert!(ALL[..n].iter().all(|o| (o.hash, o.stage) != (s.hash, s.stage)), "{:016x} twice", s.hash);
            // (A form for the quad mask compiled without its switch is the other form: it leaves no pixel out, and reads its words where that one has them.)
            assert!(ALL[..n].iter().all(|o| o.hash != s.hash || o.code != s.code), "{:016x}: {:?} has the code of its other form", s.hash, s.stage);
            assert!(declared(s.code).is_some_and(|d| !d.is_empty()), "{:016x}", s.hash);
        }
    }

    /// One stands in for a program that binds and hands on the same, unless it is off.
    #[test]
    fn it_takes_the_place_of_what_binds_the_same_alone() {
        let bindings = b"what it was written against";
        let of = |s: &Shorter| Shorter { binds: u64::from_be_bytes(blake3::hash(bindings).as_bytes()[..8].try_into().unwrap()), ..*s };
        for s in ALL.iter().map(of) {
            assert_eq!(s.why_not(bindings, s.code), None, "{:016x}", s.hash);
            assert_eq!(s.why_not(&bindings[1..], s.code), Some("other binding data"), "{:016x}", s.hash);
        }
        // Another program's code: another interface.
        let (compute, pixel) = (ALL.iter().find(|s| s.stage == Stage::Compute).unwrap(), ALL.iter().find(|s| s.stage == Stage::Pixel).unwrap());
        assert!(of(pixel).why_not(bindings, compute.code).is_some());
        // Of a program whose binding data is not known, nothing runs in its place.
        assert!(ALL.iter().all(|s| on(&Off::None, s.hash, s.stage, bindings, s.code).is_none()));
    }

    #[test]
    fn they_are_on_with_nvidias_cards_alone() {
        assert_eq!(Off::read(None, true, false), Off::None);
        assert_eq!(Off::read(None, true, true), Off::Some(NOT_ON_RTX50.to_vec()));
        assert!([None, Some("1"), Some("34d88edf583f3778")].iter().all(|&said| Off::read(said, false, false) == Off::All));
        assert_eq!(Off::read(Some("0"), true, false), Off::All);
        let some = Off::read(Some("34d88edf583f3778, 0xbe6ce5d849d51127"), true, false);
        assert!(some.has(0x34d8_8edf_583f_3778) && some.has(0xbe6c_e5d8_49d5_1127) && !some.has(0x1cd9_bc63_4417_a981));
        assert!(NOT_ON_RTX50.iter().all(|hash| ALL.iter().any(|s| s.hash == *hash)));
    }
}
