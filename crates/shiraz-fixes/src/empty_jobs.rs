//! What the game's rays hit is shaded by one small job of the card's for each material, on a card whose rays hit nothing (Shiraz's own, for both renderers).
//!
//! Reflections, the light's probes and the rest of what is traced each end the same way: a trace writes down what its rays hit and counts the hits of each
//! material, one program (`GenerateShaderBinOffsets`, [`BINS`]) turns the counts into places, and then every material's own program is dispatched with as many
//! groups as it has hits, read by the card from a table. A card without ray tracing has every ray miss. No material has a hit then, and the card still walks
//! through hundreds of programs a frame that have nothing to do, one after the other. It costs the same at every resolution.
//!
//! Nothing here believes that a job is empty: the card is asked. A few times a second the numbers of groups of some of those jobs are copied to where the
//! processor can read them, at the very place where the card reads them for the dispatch. A job that said nought every time, [`SURE`] times over at least
//! [`FOR`], is left out from then on, and still looked at. The first one of those that has something to do after all brings all of them back, and each has to
//! show again that it is empty.
//!
//! Which programs these are is seen by how they come: many different ones in a row, each with its numbers close to the last one's ([`Row`]). Nothing else in a
//! frame looks like that. `SHIRAZ_EMPTY_JOBS=0`: all of them run, as in 4.0.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// `GenerateShaderBinOffsets`: what follows it in a list are the materials' jobs.
pub const BINS: u64 = 0x8DD8_D739_047F_E557;
/// Fog, clouds and lamps in it come in a row as well, one program for each kind of tile. They have none in one place and some around the next corner, and
/// nobody shall wait for them there: they always run.
const FOG: [u64; 64] = [
    0x0184_869D_6E47_E5FA, 0x037B_A4FA_5AEC_BF89, 0x0679_6B9A_23B4_A7B1, 0x0A4E_CA09_CAD1_51C0, 0x0D6E_8AC9_3CCE_A91B, 0x13F1_8B27_1BFD_ACA6,
    0x1AC5_F634_86C4_698B, 0x20AB_5EA4_4CAD_8DCA, 0x26CF_79A8_14C4_A7C8, 0x2862_E80A_E0BF_BD1F, 0x2D1A_812E_23C2_B70F, 0x2DC1_A067_9103_6E46,
    0x481D_8CAA_494C_661C, 0x4A88_A973_2B2F_30C4, 0x4C97_C2AC_777E_BC3C, 0x4C9C_D93D_98B9_347F, 0x4FED_4BF6_248D_BEA2, 0x5429_17A7_B1AF_4DCD,
    0x5B91_9F37_8A79_B1A1, 0x5D31_643F_FCD8_4085, 0x5E19_7CE9_5DA2_D6AD, 0x6697_DFF1_5287_E544, 0x7398_DF71_D31F_C190, 0x756F_A3F4_E4B4_E935,
    0x776D_835D_A5FF_A646, 0x782E_8E19_CFA2_1CE1, 0x7A07_1F90_6F98_311B, 0x7C14_19B5_888B_6D38, 0x84EA_FA50_504B_C9EF, 0x85F8_E9AB_A7FD_E2A6,
    0x87DF_9971_1607_DD60, 0x8A7B_6807_6089_F7A8, 0x8BBC_BDA6_008E_AA37, 0x8D08_99CE_5FCF_72A7, 0x90F6_6A7C_E8CD_6085, 0x915E_D81E_A580_A276,
    0x919B_AFE0_17D5_9512, 0x9523_3550_C259_A69E, 0x962A_7CFC_5520_CF4F, 0x9C15_F00B_C280_65F6, 0x9C66_37EF_8C1F_1D96, 0xA764_02B7_1586_13CF,
    0xA998_3F75_E1E9_74A1, 0xAB8B_D5A9_904B_AF76, 0xB307_7D23_EAFF_71B8, 0xB461_7349_31C9_23ED, 0xB493_9788_E50C_1ED7, 0xB90A_D53E_A8B0_86B0,
    0xBBA9_0B2F_0FF2_EADA, 0xBC6C_A78D_5425_C179, 0xC331_4946_6B53_52ED, 0xC5C4_A7E3_1B5A_A399, 0xC7FE_CCAE_4E01_E454, 0xCE30_CB33_0EF3_4306,
    0xD193_4235_B4C1_A802, 0xDAFA_EDF3_B3CF_3C09, 0xDB18_772F_FF8E_2C62, 0xDD1A_1A81_67AE_636E, 0xDF3A_EF23_E6DF_0B24, 0xE500_8781_A83E_9E6D,
    0xE510_F34F_4E2A_BADB, 0xE71C_92F2_A86C_8760, 0xEDE5_9E0C_382B_D4D9, 0xFB25_1BDC_3C45_0BD3,
];

/// Different programs in a row that make it one of materials: behind [`BINS`], and in a list of their own.
const LONG: [usize; 2] = [16, 96];
/// Their numbers lie no farther apart than this.
const NEAR: u64 = 0x1_0000;

/// Jobs that can be asked about; each has a place of 16 bytes for the card's answer.
const MOST: usize = 4096;
pub const BYTES: u64 = 16 * MOST as u64;
/// What stands there until the card has answered.
const NOT_YET: u32 = u32::MAX;
/// An answer that never came: the list was thrown away.
const LOST: Duration = Duration::from_secs(3);

const SURE: u32 = 6;
const FOR: Duration = Duration::from_secs(2);
/// A job that had something to do isn't thought empty for so long.
const BUSY: Duration = Duration::from_secs(60);
/// After a job that was left out had something to do, all run for so long; twice as long each time.
const PAUSE: Duration = Duration::from_secs(30);
/// Questions a second, and at once.
const RATE: f32 = 400.0;
const BURST: f32 = 48.0;
/// A job is asked about each so many times it comes: odd ones, for some come several times a frame and each time shall have its turn.
const AGAIN: [u64; 2] = [5, 37];
const EVERY: Duration = Duration::from_secs(180);

/// Where the jobs of one list stand. A new one for each list.
#[derive(Default)]
pub struct Row {
    behind_bins: bool,
    last: u64,
    seen: Vec<u64>,
    long: bool,
    /// The card's writes to the numbers of this row are waited for already.
    waited: bool,
}

/// What is to be done with a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Answer {
    /// It is left out.
    pub skip: bool,
    /// Its three numbers are to be copied to this byte of the memory given ([`give`]), before it runs.
    pub look: Option<u64>,
    /// The copy needs a wait for what wrote the numbers.
    pub wait: bool,
}

struct Job {
    slot: u32,
    /// It stood in a row of materials.
    of_a_row: bool,
    came: u64,
    next: u64,
    asked: Option<Instant>,
    empty: u32,
    since: Option<Instant>,
    busy: Option<Instant>,
}

#[derive(Default)]
struct Jobs {
    all: HashMap<u64, Job>,
    pause: Option<Instant>,
    alarms: u32,
    questions: f32,
    filled: Option<Instant>,
    said: Option<Instant>,
    left_out: u64,
    ran: u64,
    longest: [usize; 2],
}

static JOBS: Mutex<Option<Jobs>> = Mutex::new(None);
/// The memory the card's answers come to.
static WORDS: AtomicUsize = AtomicUsize::new(0);

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !crate::careful::benchmark() && crate::careful::new("SHIRAZ_EMPTY_JOBS"))
}

/// Whether the renderer still has to give the memory for the answers.
pub fn wants_memory() -> bool {
    WORDS.load(Relaxed) == 0
}

/// # Safety
/// `words`: [`BYTES`] of memory the card writes to and the processor reads, there for good.
pub unsafe fn give(words: *mut u32) {
    WORDS.store(words as usize, Relaxed);
}

impl Row {
    /// The program that sorts the hits was recorded: the materials come next.
    pub fn bins(&mut self) {
        *self = Row { behind_bins: true, ..Row::default() };
    }

    /// The job of program `key` comes, with its numbers at `at`. Those that turn out to stand in a row of materials with it, itself among them.
    fn next(&mut self, key: u64, at: u64) -> Vec<u64> {
        if self.last == 0 || at.abs_diff(self.last) > NEAR {
            (self.long, self.waited) = (false, false);
            self.seen.clear();
        }
        self.last = at;
        if self.long {
            return vec![key];
        }
        if !self.seen.contains(&key) {
            self.seen.push(key);
        }
        self.long = self.seen.len() >= LONG[usize::from(!self.behind_bins)];
        if self.long { std::mem::take(&mut self.seen) } else { Vec::new() }
    }
}

/// A job whose number of groups the card reads at `at` (one of them, with no count beside it) is about to be recorded. Only for a card whose rays all miss.
pub fn ask(row: &mut Row, key: u64, at: u64) -> Answer {
    let words = WORDS.load(Relaxed) as *mut u32;
    if words.is_null() || !on() || FOG.binary_search(&key).is_ok() {
        return Answer::default();
    }
    let mut jobs = JOBS.lock().unwrap_or_else(PoisonError::into_inner);
    let jobs = jobs.get_or_insert_default();
    // SAFETY: `give`'s promise; the slots are below `MOST`.
    let answer = unsafe { jobs.ask(row, key, at, Instant::now(), words) };
    if let Some(line) = jobs.line(Instant::now()) {
        tracing::info!("{line}");
    }
    answer
}

impl Jobs {
    /// # Safety
    /// `words`: as [`give`].
    unsafe fn ask(&mut self, row: &mut Row, key: u64, at: u64, now: Instant, words: *mut u32) -> Answer {
        let found = row.next(key, at);
        let kind = usize::from(!row.behind_bins);
        self.longest[kind] = self.longest[kind].max(row.seen.len()).max(found.len());
        for key in found {
            let slot = self.all.len() as u32;
            if slot < MOST as u32 || self.all.contains_key(&key) {
                self.all.entry(key).or_insert(Job { slot, of_a_row: true, came: 0, next: 0, asked: None, empty: 0, since: None, busy: None }).of_a_row = true;
            }
        }
        let Some(job) = self.all.get_mut(&key).filter(|job| job.of_a_row) else { return Answer::default() };
        job.came += 1;
        // SAFETY: inside the memory, which nobody else writes but the card.
        let place = unsafe { words.add(4 * job.slot as usize) };
        let mut alarm = false;
        if let Some(asked) = job.asked {
            // SAFETY: as above.
            let said = [0, 1, 2].map(|i| unsafe { place.add(i).read_volatile() });
            if !said.contains(&NOT_YET) {
                job.asked = None;
                if said.contains(&0) {
                    job.empty += 1;
                    job.since.get_or_insert(asked);
                } else {
                    alarm = job.sure(now);
                    (job.empty, job.since, job.busy) = (0, None, Some(now));
                }
            } else if now.saturating_duration_since(asked) > LOST {
                job.asked = None;
            }
        }
        let skip = job.sure(now) && self.pause.is_none_or(|until| now >= until);
        let filled = self.filled.replace(now).unwrap_or(now);
        self.questions = (self.questions + RATE * now.saturating_duration_since(filled).as_secs_f32()).min(BURST);
        // (Half as many once a job is left out: each copy interrupts the card a little.)
        let price = if skip { 2.0 } else { 1.0 };
        let look = job.asked.is_none() && job.came >= job.next && self.questions >= price;
        let slot = job.slot;
        if look {
            self.questions -= price;
            job.asked = Some(now);
            job.next = job.came + AGAIN[usize::from(skip)];
            // SAFETY: as above; the card's last answer has been read, or is given up.
            (0..3).for_each(|i| unsafe { place.add(i).write_volatile(NOT_YET) });
        }
        if alarm {
            self.pause = Some(now + PAUSE * 2u32.pow(self.alarms.min(6)));
            self.alarms += 1;
            self.all.values_mut().for_each(|job| (job.empty, job.since) = (0, None));
            tracing::warn!("empty jobs: {key:016x} was left out and has something to do now: all run again (the {}. time)", self.alarms);
        }
        let skip = skip && !alarm;
        if skip { self.left_out += 1 } else { self.ran += 1 }
        let wait = look && !row.waited;
        row.waited |= look;
        Answer { skip, look: look.then_some(16 * u64::from(slot)), wait }
    }

    fn line(&mut self, now: Instant) -> Option<String> {
        let said = *self.said.get_or_insert(now);
        if now.saturating_duration_since(said) < EVERY {
            return None;
        }
        self.said = Some(now);
        let empty = self.all.values().filter(|job| job.sure(now)).count();
        let mut busy: Vec<u64> = self.all.iter().filter(|(_, job)| job.busy.is_some()).map(|(&key, _)| key).collect();
        busy.sort_unstable();
        let first: Vec<String> = busy.iter().take(8).map(|key| format!("{key:016x}")).collect();
        let [behind, alone] = self.longest;
        Some(format!(
            "empty jobs: {} programs shade what rays hit, by how they come (the longest row: {behind} behind the sorting of hits, {alone} elsewhere); the card says {empty} of them \
             have nothing to do, {} had something [{}]; in the last {} s {} jobs were left out and {} ran; brought back {} times (SHIRAZ_EMPTY_JOBS=0 runs all)",
            self.all.len(),
            busy.len(),
            first.join(" "),
            now.saturating_duration_since(said).as_secs(),
            std::mem::take(&mut self.left_out),
            std::mem::take(&mut self.ran),
            self.alarms,
        ))
    }
}

impl Job {
    fn sure(&self, now: Instant) -> bool {
        let long = self.since.is_some_and(|since| now.saturating_duration_since(since) >= FOR);
        self.empty >= SURE && long && self.busy.is_none_or(|busy| now.saturating_duration_since(busy) >= BUSY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card that answers at once, and frames of a twelfth of a second.
    struct Card {
        jobs: Jobs,
        words: Vec<u32>,
        now: Instant,
        looks: u32,
        waits: u32,
    }

    impl Card {
        fn new() -> Card {
            Card { jobs: Jobs::default(), words: vec![0; 4 * MOST], now: Instant::now(), looks: 0, waits: 0 }
        }

        /// A frame with a row of `n` materials, `groups` for each. How many ran.
        fn frame(&mut self, n: u64, behind_bins: bool, groups: impl Fn(u64) -> u32) -> usize {
            self.now += Duration::from_millis(83);
            let mut row = Row::default();
            if behind_bins {
                row.bins();
            }
            (0..n)
                .filter(|&i| {
                    // SAFETY: as many words as there are slots.
                    let answer = unsafe { self.jobs.ask(&mut row, 1000 + i, 0x10_0000 + 12 * i, self.now, self.words.as_mut_ptr()) };
                    if let Some(at) = answer.look {
                        self.looks += 1;
                        self.waits += u32::from(answer.wait);
                        self.words[at as usize / 4..][..3].copy_from_slice(&[groups(i), 1, 1]);
                    }
                    !answer.skip
                })
                .count()
        }
    }

    #[test]
    fn what_the_card_says_is_empty_is_left_out_and_the_rest_runs() {
        let mut card = Card::new();
        assert_eq!(card.frame(120, true, |_| 0), 120, "nothing is taken for granted");
        for _ in 0..400 {
            card.frame(120, true, |i| u32::from(i % 40 == 7));
        }
        assert_eq!(card.frame(120, true, |i| u32::from(i % 40 == 7)), 3);
        assert!(card.waits <= 402, "one wait a row: {}", card.waits);
        let looks = card.looks;
        for _ in 0..100 {
            card.frame(120, true, |i| u32::from(i % 40 == 7));
        }
        assert!(card.looks > looks + 100, "and it goes on being asked");
    }

    #[test]
    fn one_that_has_something_to_do_brings_all_back() {
        let mut card = Card::new();
        for _ in 0..400 {
            card.frame(120, true, |_| 0);
        }
        assert_eq!(card.frame(120, true, |_| 0), 0);
        let hit = |i| u32::from(i == 50);
        let frames = (0..60).position(|_| card.frame(120, true, hit) == 120).expect("all run again");
        assert!(frames <= 40, "{frames} frames");
        for _ in 0..200 {
            assert_eq!(card.frame(120, true, hit), 120, "for half a minute");
        }
        for _ in 0..600 {
            card.frame(120, true, hit);
        }
        assert_eq!(card.frame(120, true, hit), 1, "then only the one that works");
    }

    #[test]
    fn a_few_jobs_or_far_apart_ones_are_no_materials() {
        let mut card = Card::new();
        for _ in 0..400 {
            assert_eq!(card.frame(15, true, |_| 0), 15);
        }
        let mut card = Card::new();
        for _ in 0..400 {
            assert_eq!(card.frame(64, false, |_| 0), 64, "a row in a list of its own has to be longer");
        }
        let mut row = Row::default();
        row.bins();
        assert!((0..100).all(|i| row.next(i, 0x10_0000 * (i + 1)).is_empty()));
        assert!((0..100).all(|i| row.next(i % 5, 0x10_0000 + 12 * i).is_empty()), "the same few");
    }

    #[test]
    fn the_fogs_programs_are_in_order() {
        assert!(FOG.is_sorted() && FOG.binary_search(&BINS).is_err());
    }

    #[test]
    fn an_answer_that_does_not_come_changes_nothing() {
        let mut card = Card::new();
        let mut row = Row::default();
        row.bins();
        for i in 0..40_000u64 {
            card.now += Duration::from_micros(700);
            // SAFETY: as many words as there are slots.
            let answer = unsafe { card.jobs.ask(&mut row, i % 100, 0x10_0000 + 12 * (i % 100), card.now, card.words.as_mut_ptr()) };
            assert!(!answer.skip);
        }
    }
}
