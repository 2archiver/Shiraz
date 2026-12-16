//! `SHIRAZ_VRAM_TRIM` (on by default; `0` or `off` turns it off): when the
//! card's memory runs short, the host copies of title textures that no frame
//! has used for a while are let go, and made again at their next use, filled
//! whole from title memory as at their first making
//! (`crate::resource::trim_offer`, `trim_let_go`).
//!
//! Ported from Kelvaroq 0.3.1-test.46 (`engine/crates/kelvaroq-gpu/src/
//! memory/card_budget/trim.rs` and `trim/rules.rs`,
//! https://github.com/fablinoo/kelvaroq, GPL-3.0-or-later, the Kelvaroq
//! contributors). Only its first kind is ported, the title textures' host
//! copies; its buffer copies and kept mip heaps rest on structures Shiraz
//! does not have.
//!
//! **What may go**: a copy the title fills through its events (no target,
//! depth or unordered texture), that the host never wrote, outside the
//! alias pool, fed since it was made, that its memory fills again whole,
//! and that nothing else holds (no list, descriptor slot, staged view or
//! upload). Anything else is never touched.
//!
//! **When**: every quarter second, by how full the card is against its
//! budget (the use as the system counts it):
//!
//! | tier | from | idle at least | at most per pass |
//! |------|------|---------------|------------------|
//! | calm | below 70 % | 300 s and 9,000 frames | 4, 64 MB |
//! | steady | 70 % | 60 s and 1,800 frames | 8, 64 MB |
//! | expected | 80 % | 20 s and 600 frames | 16, 128 MB |
//! | critical | 88 % | 5 s and 150 frames | 32, 256 MB |
//! | over the budget | 100 % | 2 s and 60 frames | 64, 512 MB |
//!
//! The oldest go first. When copies let go come back soon, the idle ages
//! stretch (up to eight times) and ease again after a quiet half minute.
//!
//! **Shiraz's change**: Kelvaroq drops the stretch and the minute's
//! protection of a copy made again once the card is over its budget. A GTX
//! 1650 laptop is over its budget most of the time, so here both hold in
//! every tier: a copy the camera turns back to is not let go again within
//! a minute, and the trim backs off when what it lets go keeps coming back.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Whether the trim runs (`SHIRAZ_VRAM_TRIM`).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(
        &ON,
        "SHIRAZ_VRAM_TRIM",
        "VRAM trim: idle title texture copies let go by age when the card is short, made again at their next use",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    Calm = 0,
    Steady,
    Expected,
    Critical,
    Over,
}

impl Tier {
    fn name(self) -> &'static str {
        match self {
            Tier::Calm => "calm",
            Tier::Steady => "steady",
            Tier::Expected => "expected",
            Tier::Critical => "critical",
            Tier::Over => "over the budget",
        }
    }

    /// The use, in percent of the budget, from which the tier holds.
    const fn entry(self) -> u64 {
        match self {
            Tier::Calm => 0,
            Tier::Steady => 70,
            Tier::Expected => 80,
            Tier::Critical => 88,
            Tier::Over => 100,
        }
    }

    const fn pass(self) -> Pass {
        const MB: u64 = 1 << 20;
        match self {
            Tier::Calm => Pass { idle_ms: 300_000, idle_frames: 9_000, most: 4, most_bytes: 64 * MB, every: 4 },
            Tier::Steady => Pass { idle_ms: 60_000, idle_frames: 1_800, most: 8, most_bytes: 64 * MB, every: 4 },
            Tier::Expected => Pass { idle_ms: 20_000, idle_frames: 600, most: 16, most_bytes: 128 * MB, every: 2 },
            Tier::Critical => Pass { idle_ms: 5_000, idle_frames: 150, most: 32, most_bytes: 256 * MB, every: 1 },
            Tier::Over => Pass { idle_ms: 2_000, idle_frames: 60, most: 64, most_bytes: 512 * MB, every: 1 },
        }
    }
}

/// Percent below a tier's entry the use must fall before a higher tier is
/// left (so a use at the line does not swap tiers every pass).
const GAP: u64 = 4;
/// The pass clock.
const TICK_MS: u64 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pass {
    idle_ms: u64,
    idle_frames: u64,
    most: usize,
    most_bytes: u64,
    every: u32,
}

/// The card's memory as a pass sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Load {
    pub(crate) used: u64,
    pub(crate) budget: u64,
    /// What the layer aims to stay under (`crate::cardmem::Figures::target`).
    pub(crate) ceiling: u64,
}

impl Load {
    fn pct(&self) -> u64 {
        self.used.saturating_mul(100) / self.budget.max(1)
    }
}

fn tier(load: &Load, was: Tier) -> Tier {
    if load.budget == 0 {
        return Tier::Calm;
    }
    if load.used >= load.budget || (was == Tier::Over && load.used > load.ceiling) {
        return Tier::Over;
    }
    let pct = load.pct();
    let reached = [Tier::Critical, Tier::Expected, Tier::Steady]
        .into_iter()
        .find(|t| pct >= t.entry())
        .unwrap_or(Tier::Calm);
    let held = was.min(Tier::Critical);
    if reached < held && pct + GAP >= held.entry() { held } else { reached }
}

/// The bytes a pass of `tier` aims to let go.
fn goal(load: &Load, tier: Tier) -> u64 {
    let line = |pct: u64| load.used.saturating_sub(load.budget / 100 * pct);
    match tier {
        Tier::Calm | Tier::Steady => u64::MAX,
        Tier::Expected | Tier::Critical => line(tier.entry() - GAP),
        Tier::Over => load.used.saturating_sub(load.ceiling).max(line(Tier::Critical.entry() - GAP)),
    }
}

/// A host copy that may go (`crate::resource::trim_offer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// The title texture (its address).
    pub(crate) key: u64,
    /// When it was last used (`crate::host::moment`).
    pub(crate) used: u64,
    pub(crate) bytes: u64,
    /// Something else holds it: not let go.
    pub(crate) held: bool,
    /// It was made again after a trim.
    pub(crate) back: bool,
}

/// How long a copy made again after a trim is kept from the next.
const PROTECT_MS: u64 = 60_000;
const PROTECT_FRAMES: u64 = 1_800;

/// Whether `used` (a moment) lies `ms` and `frames` before `now`.
fn idle(now: u64, used: u64, ms: u64, frames: u64) -> bool {
    let tenths = (now & 0xffff_ffff).saturating_sub(used & 0xffff_ffff);
    (now >> 32).saturating_sub(used >> 32) >= frames && tenths.saturating_mul(100) >= ms
}

fn choose(offered: &[Candidate], now: u64, tier: Tier, stretch: u64, goal: u64) -> Vec<Candidate> {
    let pass = tier.pass();
    let stretch = stretch.clamp(1, STRETCH_MOST);
    let (ms, frames) = (pass.idle_ms * stretch, pass.idle_frames * stretch);
    let mut eligible: Vec<Candidate> = offered
        .iter()
        .copied()
        .filter(|c| !c.held && idle(now, c.used, ms, frames) && (!c.back || idle(now, c.used, PROTECT_MS, PROTECT_FRAMES)))
        .collect();
    eligible.sort_by(|a, b| a.used.cmp(&b.used).then(b.bytes.cmp(&a.bytes)));
    let (mut chosen, mut bytes) = (Vec::new(), 0u64);
    for c in eligible {
        if bytes >= goal || bytes >= pass.most_bytes || chosen.len() >= pass.most {
            break;
        }
        bytes += c.bytes;
        chosen.push(c);
    }
    chosen
}

const STRETCH_MOST: u64 = 8;
/// A copy made again within this long of its trim came back soon.
const SOON_MS: u64 = 30_000;
/// Seconds of let-gos and comebacks the stretch weighs.
const WINDOW_S: usize = 10;
/// Quiet seconds after which the stretch halves.
const EASE_S: u64 = 30;

fn stretch(was: u64, let_go: u64, back: u64, quiet_s: u64) -> u64 {
    let was = was.clamp(1, STRETCH_MOST);
    if back >= 4 && back.saturating_mul(4) >= let_go {
        (was * 2).min(STRETCH_MOST)
    } else if quiet_s >= EASE_S {
        (was / 2).max(1)
    } else {
        was
    }
}

struct State {
    tier: Tier,
    ticks: u64,
    stretch: u64,
    /// This second's let-gos and comebacks.
    second: [u64; 2],
    window: VecDeque<[u64; 2]>,
    quiet_s: u64,
}

impl State {
    const fn new() -> State {
        State { tier: Tier::Calm, ticks: 0, stretch: 1, second: [0; 2], window: VecDeque::new(), quiet_s: 0 }
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());
/// Copies made again since the last pass that came back soon.
static BACK_PENDING: AtomicU64 = AtomicU64::new(0);
/// Since the start: let go, their bytes, made again, made again soon.
static TOTAL: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static STARTED: std::sync::Once = std::sync::Once::new();

/// Starts the pass thread once (with the gameplay device).
pub(crate) fn start() {
    if !on() {
        return;
    }
    STARTED.call_once(|| {
        let made = std::thread::Builder::new().name("shiraz-vram-trim".to_owned()).spawn(|| {
            use windows_sys::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
            };
            // SAFETY: the pseudo handle of this thread.
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            let mut said = Said::default();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(TICK_MS));
                tick(&mut said);
            }
        });
        if let Err(e) = made {
            tracing::warn!(error = %e, "VRAM trim: its thread could not be made; nothing is let go");
        }
    });
}

/// A host copy let go at moment `trimmed` was made again
/// (`crate::resource` `hosted`).
pub(crate) fn made_again(trimmed: u64) {
    TOTAL[2].fetch_add(1, Relaxed);
    if !idle(crate::host::moment(), trimmed, SOON_MS, 0) {
        TOTAL[3].fetch_add(1, Relaxed);
        BACK_PENDING.fetch_add(1, Relaxed);
    }
}

#[derive(Default)]
struct Said {
    ticks: u64,
    totals: [u64; 4],
}

fn tick(said: &mut Said) {
    let load = crate::cardmem::figures()
        .filter(|f| f.budget != 0)
        .map(|f| Load { used: f.used, budget: f.budget, ceiling: f.target() });
    let back = BACK_PENDING.swap(0, Relaxed);
    let (was, tier, stretch_now) = {
        let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        s.ticks += 1;
        s.second[1] += back;
        if s.ticks.is_multiple_of(1000 / TICK_MS) {
            let second = s.second;
            s.window.push_back(second);
            if s.window.len() > WINDOW_S {
                s.window.pop_front();
            }
            s.quiet_s = if second[1] > 0 { 0 } else { s.quiet_s + 1 };
            let [let_go, back_soon] = s.window.iter().fold([0, 0], |a, w| [a[0] + w[0], a[1] + w[1]]);
            s.stretch = stretch(s.stretch, let_go, back_soon, s.quiet_s);
            s.second = [0; 2];
        }
        let was = s.tier;
        let tier = load.map_or(Tier::Calm, |l| tier(&l, was));
        s.tier = tier;
        if let Some(load) = load
            && (tier > was || s.ticks.is_multiple_of(u64::from(tier.pass().every)))
        {
            let goal = goal(&load, tier);
            if goal != 0 {
                let pass = tier.pass();
                let mut offered = Vec::new();
                crate::resource::trim_offer(pass.idle_ms * s.stretch, pass.idle_frames * s.stretch, &mut offered);
                let chosen = choose(&offered, crate::host::moment(), tier, s.stretch, goal);
                if !chosen.is_empty() {
                    let [n, bytes] = crate::resource::trim_let_go(&chosen);
                    s.second[0] += n;
                    TOTAL[0].fetch_add(n, Relaxed);
                    TOTAL[1].fetch_add(bytes, Relaxed);
                }
            }
        }
        (was, tier, s.stretch)
    };
    said.ticks += 1;
    let now = TOTAL.each_ref().map(|t| t.load(Relaxed));
    let active = now != said.totals || tier != Tier::Calm;
    if was != tier || (said.ticks >= 30_000 / TICK_MS && active) {
        said.ticks = 0;
        let mb = |b: u64| b >> 20;
        let l = load.unwrap_or(Load { used: 0, budget: 0, ceiling: 0 });
        tracing::info!(
            "VRAM trim: tier {}{}; the card {} MB of a budget of {} MB ({} %); idle ages x{}; since the last line let \
             go {} title texture copies ({} MB), made again {} ({} within {} s); since the start let go {} ({} MB), \
             made again {} ({} soon) (SHIRAZ_VRAM_TRIM=0 turns it off)",
            tier.name(),
            if was != tier { format!(" (was {})", was.name()) } else { String::new() },
            mb(l.used),
            mb(l.budget),
            l.pct(),
            stretch_now,
            now[0] - said.totals[0],
            mb(now[1] - said.totals[1]),
            now[2] - said.totals[2],
            now[3] - said.totals[3],
            SOON_MS / 1000,
            now[0],
            mb(now[1]),
            now[2],
            now[3],
        );
        said.totals = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    fn load(used_mb: u64) -> Load {
        Load { used: used_mb * MB, budget: 3344 * MB, ceiling: 3184 * MB }
    }

    fn at(frames: u64, ms: u64) -> u64 {
        (frames << 32) | (ms / 100)
    }

    #[test]
    fn tiers_follow_the_use_with_a_gap_on_the_way_down() {
        assert_eq!(tier(&load(1000), Tier::Calm), Tier::Calm);
        assert_eq!(tier(&load(2400), Tier::Calm), Tier::Steady);
        assert_eq!(tier(&load(2700), Tier::Calm), Tier::Expected);
        assert_eq!(tier(&load(3000), Tier::Calm), Tier::Critical);
        assert_eq!(tier(&load(5400), Tier::Calm), Tier::Over);
        // Over stays over until the use is under the ceiling.
        assert_eq!(tier(&load(3300), Tier::Over), Tier::Over);
        assert_eq!(tier(&load(3000), Tier::Over), Tier::Critical);
        // Within the gap below critical, critical holds.
        assert_eq!(tier(&load(2850), Tier::Critical), Tier::Critical);
        assert_eq!(tier(&Load { used: 1, budget: 0, ceiling: 0 }, Tier::Over), Tier::Calm);
    }

    #[test]
    fn over_the_budget_aims_under_the_ceiling() {
        let l = load(5400);
        assert_eq!(goal(&l, Tier::Over), l.used - (l.budget / 100 * 84));
        assert_eq!(goal(&load(2400), Tier::Steady), u64::MAX);
    }

    #[test]
    fn the_oldest_unheld_go_first_within_the_pass() {
        let now = at(1_000, 600_000);
        let c = |key, used, bytes, held, back| Candidate { key, used, bytes, held, back };
        let offered = [
            c(1, at(990, 599_000), 8 * MB, false, false), // used a second ago
            c(2, at(100, 100_000), 8 * MB, true, false),  // held
            c(3, at(200, 200_000), 8 * MB, false, false),
            c(4, at(100, 100_000), 8 * MB, false, false),
            c(5, at(900, 590_000), 8 * MB, false, true), // back, within the minute's protection
        ];
        let chosen: Vec<u64> = choose(&offered, now, Tier::Over, 1, u64::MAX).iter().map(|c| c.key).collect();
        assert_eq!(chosen, vec![4, 3]);
        // The goal stops the pass.
        let chosen = choose(&offered, now, Tier::Over, 1, 1);
        assert_eq!(chosen.len(), 1);
    }

    #[test]
    fn the_stretch_grows_when_copies_come_back_and_eases_when_quiet() {
        assert_eq!(stretch(1, 10, 4, 0), 2);
        assert_eq!(stretch(8, 10, 4, 0), 8);
        assert_eq!(stretch(4, 100, 4, 0), 4);
        assert_eq!(stretch(4, 0, 0, 30), 2);
        assert_eq!(stretch(1, 0, 0, 30), 1);
    }
}
