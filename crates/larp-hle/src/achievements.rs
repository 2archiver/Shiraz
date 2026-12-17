//! The title's achievements, kept by Shiraz: the title tells its HTTP
//! library when an achievement moves ([`capture`] reads that, [`parse`]
//! decodes it), Shiraz keeps each one's progress in
//! `%LOCALAPPDATA%\Shiraz\Achievements\progress.txt`, shows a short notice
//! at the top when one unlocks, and lists them all on the F10 menu's
//! Achievements page.
//!
//! Ported from Darner v2026.12.16.03 (`darner_hle::achievements`, commit
//! cbc2566, GPL-3.0). Darner credits Meritline by SumoNoir
//! (https://github.com/iamdopamine/Meritline, commit 5659723, MIT,
//! Copyright (c) 2026 SumoNoir) for reading the updates, the JSON reader,
//! the progress format, gamerscores and short names. The descriptions are
//! Darner's. No picture of the title's or anyone's is used. Darner's pause
//! menu entries and full-screen page are not ported.

pub mod capture;
mod parse;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

/// How many achievements the title has.
pub const COUNT: usize = 54;

/// One achievement: its gamerscore, name, description and whether the
/// title keeps it secret, in id order from 1.
pub struct Info {
    pub score: u16,
    pub name: &'static str,
    pub about: &'static str,
    pub secret: bool,
}

const fn a(score: u16, name: &'static str, about: &'static str) -> Info {
    Info { score, name, about, secret: false }
}

const fn s(score: u16, name: &'static str, about: &'static str) -> Info {
    Info { score, name, about, secret: true }
}

/// Every achievement, id 1 first.
pub const LIST: [Info; COUNT] = [
    a(5, "Like paradise", "Complete the mission \"Big Catch\"."),
    a(20, "Paradise lost", "Finish Chapter 1."),
    a(20, "Sex, parties and drug money", "Finish Chapter 2."),
    a(20, "Vice City, baby!", "Finish Chapter 3."),
    a(20, "Top of the world, Mom", "Finish Chapter 4."),
    a(50, "Know when to quit", "Finish the last story mission."),
    a(10, "Do you trust me?", "Complete the mission \"Morning Exercise\"."),
    a(25, "Break the bank", "Complete the mission \"Cartel Heist\"."),
    a(15, "Family matters", "Complete the mission \"Adult Games\"."),
    a(15, "Change the record", "Complete the mission \"Main Attraction\"."),
    a(25, "Preflight preparation", "Complete the airport showdown mission."),
    a(25, "Snowstorm", "Complete the mission \"Operation Animal Fury\"."),
    a(100, "The long road", "Reach 100% completion."),
    a(40, "Stunt enthusiasts", "Pull off 250 stunts."),
    a(20, "Wide interests", "Try every kind of activity at least once."),
    a(40, "Marksman", "Get gold in every shooting range challenge."),
    a(15, "Top Fun", "Win every Top Fun race."),
    a(20, "Money, not fame", "Win 20 different races."),
    a(10, "Hooked", "Beat Cal in the fishing contest."),
    a(10, "Skilled hands", "Finish a game on an arcade machine."),
    a(15, "Road to rehabilitation", "Complete Andy's last mission."),
    a(15, "We need a bigger boat", "Complete Kenton's last mission."),
    a(15, "Lone rider", "Complete Billy's last mission."),
    a(30, "Strangers and eccentrics", "Complete 8 mission chains for local residents."),
    a(20, "Supply and demand", "Complete Randy's last mission."),
    a(15, "Round and round", "Complete Tyrone's last mission."),
    a(10, "More positivity", "Meditate at every meditation spot."),
    a(15, "Fair game", "Hunt a unique animal for Bret."),
    a(30, "Hands off the deck", "Collect 3 full sets of trading cards."),
    a(30, "Probing", "Use the WAiNK app in 100 places."),
    a(5, "Last but not least", "Complete 50 challenges."),
    a(20, "Hot couple", "Lose a four-star wanted level together with your partner."),
    a(20, "Retail therapy", "Rob 3 stores in a row with your partner without losing your wanted level."),
    a(20, "Sharp eye", "Discover 100 vehicles."),
    a(10, "Quick draw", "Take out 5 enemies in a single use of combat focus."),
    a(10, "Catch me if you can", "Take off from the airport without permission."),
    a(10, "Tank expert", "Things get hot inside a Rhino."),
    a(10, "Invisible", "Rob a jewelry store without being spotted."),
    a(40, "Maximum withdrawal", "Rob 5 bank vaults and get away."),
    a(10, "Classic blitz", "Rob an armored truck and get away."),
    a(20, "State of good vibes", "Visit every part of the state."),
    a(20, "Pest control", "Rob a hideout of every gang."),
    a(5, "In the beginning...", "Have a cocktail with a view of Ocean Beach."),
    a(5, "Major renovation", "Leave a car dealership through its window."),
    a(5, "Let's go bowling", "Clear out the Colts' bowling alley."),
    s(5, "Personal best", "A round for two."),
    s(5, "Judge by actions", "Choices made, good and bad."),
    s(5, "Just unlucky", "The second attempt."),
    s(5, "The truth is out there", "What was that?"),
    a(5, "Bowling pins", "Knock down pedestrians while driving past."),
    a(20, "Every penny counts", "Launder $250,000 of marked bills through contacts."),
    a(15, "Big spender", "Spend $100,000 in stores."),
    a(15, "Little boxes", "Buy every garage for sale."),
    a(15, "I'll be there soon", "Register 10 vehicles with the Scooter Bros app."),
];

/// One achievement's progress: percent done, and when it unlocked (Unix
/// seconds, 0 while locked).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Entry {
    pub pct: u8,
    pub unlocked_at: u64,
}

/// Every achievement's progress, id 1 at index 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub items: [Entry; COUNT],
}

impl Default for Progress {
    fn default() -> Self {
        Progress { items: [Entry::default(); COUNT] }
    }
}

impl Progress {
    /// Moves achievement `id` to `pct` percent at `now`. Percent never goes
    /// down; a bad id or a percent over 100 changes nothing. True the first
    /// time it reaches 100.
    pub fn apply(&mut self, id: u32, pct: u32, now: u64) -> bool {
        if pct > 100 || id == 0 || id as usize > COUNT {
            return false;
        }
        let entry = &mut self.items[id as usize - 1];
        let pct = pct as u8;
        if pct > entry.pct {
            entry.pct = pct;
        }
        if entry.pct == 100 && entry.unlocked_at == 0 {
            entry.unlocked_at = now.max(1);
            return true;
        }
        false
    }

    /// How many are unlocked, and their gamerscore together.
    pub fn unlocked(&self) -> (usize, u32) {
        self.items
            .iter()
            .zip(LIST.iter())
            .filter(|(entry, _)| entry.pct == 100)
            .fold((0, 0), |(count, score), (_, info)| (count + 1, score + u32::from(info.score)))
    }

    /// The saved form: one `id percent unlocked` line for each achievement
    /// that has moved.
    pub fn to_text(&self) -> String {
        let mut text = String::from("# id percent unlocked_unix\n");
        for (i, entry) in self.items.iter().enumerate() {
            if *entry != Entry::default() {
                text.push_str(&format!("{} {} {}\n", i + 1, entry.pct, entry.unlocked_at));
            }
        }
        text
    }

    /// Reads [`to_text`](Self::to_text)'s form, skipping lines it cannot
    /// read. An id given twice keeps its best percent and earliest unlock.
    pub fn from_text(text: &str) -> Self {
        let mut progress = Progress::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.split_whitespace();
            let (Some(id), Some(pct), Some(at), None) = (words.next(), words.next(), words.next(), words.next())
            else {
                continue;
            };
            let (Ok(id), Ok(pct), Ok(at)) = (id.parse::<usize>(), pct.parse::<u8>(), at.parse::<u64>()) else {
                continue;
            };
            if id == 0 || id > COUNT || pct > 100 {
                continue;
            }
            let entry = &mut progress.items[id - 1];
            entry.pct = entry.pct.max(pct);
            if at != 0 && (entry.unlocked_at == 0 || at < entry.unlocked_at) {
                entry.unlocked_at = at;
            }
        }
        progress
    }
}

/// Where the progress is kept, in Shiraz's own folder.
fn progress_path() -> Option<PathBuf> {
    Some(larp_core::config::user_base()?.join(larp_core::config::ROOT).join("Achievements").join("progress.txt"))
}

/// The progress as saved, read once.
static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);

fn with_progress<T>(f: impl FnOnce(&mut Progress) -> T) -> T {
    let mut held = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    let progress = held.get_or_insert_with(|| {
        progress_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| Progress::from_text(&text))
            .unwrap_or_default()
    });
    f(progress)
}

/// A copy of every achievement's progress, for the menu.
pub fn snapshot() -> Progress {
    with_progress(|progress| progress.clone())
}

fn save(progress: &Progress) {
    let Some(path) = progress_path() else {
        return;
    };
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, progress.to_text())?;
        std::fs::rename(&tmp, &path)
    };
    if let Err(error) = write() {
        tracing::warn!(%error, "achievements: progress not saved");
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Takes in what the title said: `(id, percent)` pairs. Saves when anything
/// moved and shows a notice for each new unlock.
pub(crate) fn record(events: &[(u32, u32)]) {
    if events.is_empty() {
        return;
    }
    let at = now();
    let (changed, unlocked) = with_progress(|progress| {
        let before = progress.clone();
        let unlocked: Vec<u32> = events.iter().filter(|(id, pct)| progress.apply(*id, *pct, at)).map(|(id, _)| *id).collect();
        let changed = *progress != before;
        if changed {
            save(progress);
        }
        (changed, unlocked)
    });
    if changed {
        tracing::info!(events = events.len(), "achievements: progress");
    }
    for id in unlocked {
        let info = &LIST[id as usize - 1];
        tracing::info!(id, name = info.name, score = info.score, "achievements: unlocked");
        notify(id);
    }
}

/// How long an unlock notice shows.
const NOTICE: Duration = Duration::from_secs(5);

static NOTICES: Mutex<Option<Sender<u32>>> = Mutex::new(None);

/// Queues a notice for `id`; one thread shows them one after the other.
fn notify(id: u32) {
    let mut held = NOTICES.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_none() {
        let (send, receive) = channel();
        let spawned = std::thread::Builder::new().name("achievement notices".into()).spawn(move || notices(receive));
        match spawned {
            Ok(_) => *held = Some(send),
            Err(error) => {
                tracing::warn!(%error, "achievements: no thread for notices");
                return;
            }
        }
    }
    if let Some(send) = held.as_ref() {
        let _ = send.send(id);
    }
}

fn notices(receive: Receiver<u32>) {
    while let Ok(id) = receive.recv() {
        let Some(number) = overlay::show_notice(notice_panel(id)) else {
            // The shaders' progress shows at the top; the unlock is still
            // kept and listed on the menu.
            continue;
        };
        std::thread::sleep(NOTICE);
        overlay::hide_notice(number);
    }
}

fn notice_panel(id: u32) -> Panel {
    const COLUMNS: u16 = 40;
    let info = &LIST[id as usize - 1];
    let score = format!("{} G", info.score);
    let name: String = info.name.chars().take(COLUMNS as usize - score.len() - 1).collect();
    Panel {
        columns: COLUMNS,
        rows: vec![
            Row { band: Band::Plain, spans: vec![Span { column: 0, text: "Achievement unlocked".into(), tone: Tone::Heading }] },
            Row {
                band: Band::Plain,
                spans: vec![
                    Span { column: 0, text: name, tone: Tone::Text },
                    Span { column: COLUMNS - score.len() as u16, text: score, tone: Tone::Value },
                ],
            },
        ],
    }
}

/// `secs` (Unix) as a `YYYY-MM-DD` date, in UTC (Hinnant's civil date).
pub fn date(secs: u64) -> String {
    let days = (secs / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_797_379_200), "2026-12-16");
    }

    #[test]
    fn the_list_adds_up_to_1000() {
        assert_eq!(LIST.iter().map(|info| u32::from(info.score)).sum::<u32>(), 1000);
        assert_eq!(LIST.iter().filter(|info| info.secret).count(), 4);
        assert!(LIST.iter().all(|info| info.name.is_ascii() && info.about.is_ascii()));
    }

    #[test]
    fn saved_text_reads_back() {
        let mut progress = Progress::default();
        assert!(!progress.apply(34, 74, 10));
        assert!(progress.apply(1, 100, 20));
        assert!(!progress.apply(1, 100, 30));
        assert!(!progress.apply(34, 50, 40));
        assert_eq!(progress.items[33].pct, 74);
        assert_eq!(progress.items[0].unlocked_at, 20);
        assert_eq!(Progress::from_text(&progress.to_text()), progress);
        assert_eq!(progress.unlocked(), (1, 5));
    }

    #[test]
    fn bad_ids_change_nothing() {
        let mut progress = Progress::default();
        assert!(!progress.apply(0, 100, 1));
        assert!(!progress.apply(55, 100, 1));
        assert!(!progress.apply(2, 101, 1));
        assert_eq!(progress, Progress::default());
    }

    #[test]
    fn repeated_lines_keep_the_best() {
        let progress = Progress::from_text("2 40 0\n2 100 900\n2 60 500\nnot a line\n99 100 1\n2 100 0\n");
        assert_eq!(progress.items[1], Entry { pct: 100, unlocked_at: 500 });
    }
}
