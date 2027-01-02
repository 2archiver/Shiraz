//! How much of the card's memory the game may take, and what goes beside it when that is not enough (`docs/PC_RENDER.md`, "A limit for the card's
//! memory").
//!
//! Windows says what it gives us of the card. The player may want the game to stay under less ([`set_most`]). And with [`set_beside`] the textures of the
//! files go into ordinary memory where the card would come nearer than a tenth to that: the card reads them there over the bus, which is slow, but
//! what it draws into and its structures for rays keep their places. (Without it Windows chooses what goes, and brings it back late.)
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Bytes the player lets the game have (0: what Windows gives).
static MOST: AtomicU64 = AtomicU64::new(0);
static BESIDE: AtomicBool = AtomicBool::new(false);
/// So much stays free under the limit at the least.
const FREE: u64 = 512 << 20;
/// So much of the PC's memory, and of what Windows can promise of it, is left to others.
const OTHERS: u64 = 2 << 30;

/// The game is to stay under so many MiB of the card's memory; none: under what Windows gives it. Counts at once.
pub(crate) fn set_most(mib: Option<u64>) {
    let bytes = mib.unwrap_or(0) << 20;
    if MOST.swap(bytes, Relaxed) != bytes {
        // (What it was before is no limit that fell: lowered and raised again, it would be held low for two minutes.)
        *seen() = None;
        tracing::info!("PC renderer: the card's memory: {}", mib.map_or("as much as Windows gives".into(), |mib| format!("{mib} MiB at the most")));
    }
}

/// Textures of the files go into ordinary memory when the card's comes near its limit. Counts at once.
pub(crate) fn set_beside(on: bool) {
    if BESIDE.swap(on, Relaxed) != on {
        tracing::info!("PC renderer: textures go beside the card when its memory comes near the limit: {}", if on { "yes" } else { "no" });
    }
}

pub(crate) fn beside() -> bool {
    BESIDE.load(Relaxed)
}

/// Of so many bytes that there are, those the game may have.
pub(crate) fn of(bytes: u64) -> u64 {
    match MOST.load(Relaxed) {
        0 => bytes,
        most => bytes.min(most),
    }
}

/// What Windows gives us of the card, held low for a while after it fell.
///
/// Another program that takes memory of the card's lowers it at once, and what we have beyond it then goes out while the picture stands still (a port
/// measured 1.7 to 3 s for 512 MiB, on a card filled up to the limit from before). Such programs come and go: a video, a window, an overlay. Whoever fills
/// the card again as soon as one has gone is over the limit again with the next.
/// From Mandy (`render/limit.rs`, 47da4f9ed and bdd29c859, GPL-3.0-or-later).
#[derive(Default)]
struct Steady {
    /// The most there was in each of the last three half seconds, the newest first, and when that began: a limit that is lower for less than this has
    /// not fallen, it only wavers.
    steps: [u64; 3],
    began: Option<Instant>,
    level: u64,
    /// The falls that still count, with what was left after each and when that was: the oldest and deepest first, each later one less deep than the one
    /// before it. (One that is as deep or deeper takes the place of those, and it takes a second at the least to fall: so there are never many.)
    low: Vec<(u64, Instant)>,
}

const WAVERS: Duration = Duration::from_millis(500);
const FELL: u64 = 64 << 20;
const STAYS_LOW: Duration = Duration::from_secs(120);

impl Steady {
    /// What to go by at `now`, with a limit of `room`: never more than that.
    fn step(&mut self, room: u64, now: Instant) -> u64 {
        match self.began.map(|began| now.saturating_duration_since(began)) {
            Some(passed) if passed < WAVERS => self.steps[0] = self.steps[0].max(room),
            Some(passed) if passed < 3 * WAVERS => (self.steps, self.began) = ([room, self.steps[0], self.steps[1]], Some(now)),
            _ => (self.steps, self.began) = ([room; 3], Some(now)),
        }
        let level = self.steps.into_iter().max().unwrap_or(room);
        let fell = level + FELL <= std::mem::replace(&mut self.level, level);
        self.low.retain(|&(_, since)| now.saturating_duration_since(since) < STAYS_LOW);
        // (Where it sinks a little at a time that is no fall, and the last one that is not deeper keeps its time.)
        let mut since = fell.then_some(now);
        while let Some((_, at)) = self.low.pop_if(|&mut (low, _)| level <= low) {
            since = since.or(Some(at));
        }
        self.low.extend(since.map(|since| (level, since)));
        self.low.first().map_or(room, |&(low, _)| low.min(room))
    }
}

fn seen() -> std::sync::MutexGuard<'static, Option<Steady>> {
    static SEEN: std::sync::Mutex<Option<Steady>> = std::sync::Mutex::new(None);
    SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The same for the game. `SHIRAZ_CARD_STEADY=0`: the limit as it is at the moment.
pub(super) fn steady(room: u64) -> u64 {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| shiraz_fixes::careful::new("SHIRAZ_CARD_STEADY")) {
        return room;
    }
    let mut seen = seen();
    let seen = seen.get_or_insert_default();
    let was = seen.low.first().map(|low| low.0);
    let goes_by = seen.step(room, Instant::now());
    let is = seen.low.first().map(|low| low.0);
    // (It fell, the lowest is over and another counts, or all are. Not where it only sinks further.)
    if is > was || is.is_none() && was.is_some() {
        let (room, goes_by) = (room >> 20, goes_by >> 20);
        tracing::info!("card memory: Windows gives {room} MiB of the card; the textures go by {goes_by}{}", if is.is_none() { " again" } else if was.is_some() { " still: a later fall counts" } else { " for two minutes: it fell" });
    }
    goes_by
}

/// What is left until textures go beside the card (below nought: what is over), with `used` bytes of a limit of `room`.
pub(super) fn left([used, room]: [u64; 2]) -> i64 {
    line(room) as i64 - used as i64
}

/// What the game's memory on the card is to stay under, of a limit of `room` bytes.
pub(crate) fn line(room: u64) -> u64 {
    room.saturating_sub((room / 10).max(FREE))
}

/// Memory of the PC's own that only the card uses.
pub(super) fn ordinary() -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    }
}

/// Whether the PC has so many bytes of its memory for the card, with enough left for everybody else.
pub(super) fn ordinary_has(bytes: u64) -> bool {
    // SAFETY: a plain question with a structure that says how large it is.
    let said = unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some(all)
    };
    said.is_some_and(|all| all.ullAvailPhys.min(all.ullAvailPageFile) >= bytes + OTHERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tenth_stays_free_and_half_a_gigabyte_at_the_least() {
        const GIB: u64 = 1 << 30;
        assert_eq!(left([4 * GIB, 10 * GIB]), 5 * GIB as i64);
        assert_eq!(left([4 * GIB, 4 * GIB]), -(FREE as i64));
        assert_eq!(left([GIB, 0]), -(GIB as i64));
    }

    #[test]
    fn a_fall_counts_for_its_own_two_minutes_whatever_comes_after_it() {
        let begins = Instant::now();
        // The limits in MiB, each up to a second, asked ten times in each; what is gone by at the end of each.
        let goes_by = |limits: &[(u64, u64)]| {
            let (mut seen, mut at) = (Steady::default(), 0);
            limits.iter().map(|&(room, until)| (10 * std::mem::replace(&mut at, until)..10 * until).map(|t| seen.step(room << 20, begins + Duration::from_millis(100 * t)) >> 20).last().unwrap()).collect::<Vec<_>>()
        };
        // Something small comes once a minute, for ten seconds.
        let wavers = goes_by(&[(7168, 10), (4096, 20), (7168, 70), (7065, 80), (7168, 130), (7065, 140), (7168, 190), (7065, 200), (7168, 250), (7065, 260), (7168, 370), (7168, 390)]);
        assert_eq!(wavers, [7168, 4096, 4096, 4096, 4096, 7065, 7065, 7065, 7065, 7065, 7065, 7168]);
        // As deep once more: from then on.
        assert_eq!(goes_by(&[(7168, 10), (4096, 20), (7168, 110), (4096, 120), (7168, 220), (7168, 240)]), [7168, 4096, 4096, 4096, 4096, 7168]);
        // Deeper: the same, and the first is not come back to.
        assert_eq!(goes_by(&[(7168, 10), (6144, 20), (7168, 110), (4096, 120), (7168, 220), (7168, 240)]), [7168, 6144, 6144, 4096, 4096, 7168]);
        // Less deep just before the first is over: that one counts for its own two minutes.
        assert_eq!(goes_by(&[(7168, 10), (4096, 20), (7168, 110), (6144, 120), (7168, 130), (7168, 140), (7168, 230), (7168, 250)]), [7168, 4096, 4096, 4096, 4096, 6144, 6144, 7168]);
        // Less deep than the first and deeper than the second: the second is forgotten, the first is not.
        assert_eq!(
            goes_by(&[(7168, 10), (4096, 20), (7168, 50), (6144, 60), (7168, 90), (5120, 100), (7168, 125), (7168, 140), (7168, 205), (7168, 220)]),
            [7168, 4096, 4096, 4096, 4096, 4096, 4096, 5120, 5120, 7168]
        );
        // It sinks by less than a fall at a time: as low as it came, and no longer than the fall counts.
        assert_eq!(goes_by(&[(7168, 10), (4096, 20), (4050, 30), (4000, 40), (7168, 120), (7168, 140)]), [7168, 4096, 4050, 4000, 4000, 7168]);
    }

    #[test]
    fn few_falls_are_kept_however_often_it_falls() {
        let begins = Instant::now();
        let most = |depth: &dyn Fn(u64) -> u64| {
            let mut seen = Steady::default();
            // Up for two seconds and down for two, for ten minutes.
            (0..6000).map(|t| {
                let room = if t / 20 % 2 == 0 { 7168 } else { depth(t / 40) };
                seen.step(room << 20, begins + Duration::from_millis(100 * t));
                seen.low.len()
            }).max()
        };
        assert_eq!(most(&|_| 4096), Some(1));
        assert_eq!(most(&|n| 6000 - n), Some(1), "each deeper than all before it");
        assert_eq!(most(&|n| 4096 + n), Some(30), "each less deep: those of two minutes");
    }

    #[test]
    fn a_number_the_player_changes_is_not_held_low() {
        // (Numbers no card has, so that no test beside this one goes by them.)
        let most = |tib: u64| set_most(Some(tib << 20));
        let fell = || Some(Steady { steps: [5500 << 20; 3], began: Some(Instant::now()), level: 5500 << 20, low: vec![(5500 << 20, Instant::now())] });
        most(2);
        *seen() = fell();
        most(2);
        assert!(seen().as_ref().is_some_and(|seen| !seen.low.is_empty()), "the same number changes nothing");
        most(1);
        assert!(seen().as_ref().is_none_or(|seen| seen.low.is_empty()), "lowered");
        *seen() = fell();
        set_most(None);
        assert!(seen().as_ref().is_none_or(|seen| seen.low.is_empty()), "and taken away");
    }
}
