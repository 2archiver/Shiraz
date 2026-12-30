//! Shiraz 3.9: the game clears no car the player can see (`SHIRAZ_CARS_IN_VIEW`).
//!
//! Traffic is not part of the map: the game makes cars round the player and takes them away again, by rules of its own, and those take some that are
//! in view (seen on every program that plays this build). It has a word for a car that is not to be cleared, "permanent", one of the kinds every car
//! is of; its scripts give it to a car they want to stay. Here each car of the traffic has that word while it is in view, and the kind it had before
//! again as soon as it is not: then it is cleared as ever. It is the game's own function that changes the kind ([`SET_KIND`]), called where its scripts
//! call it from, so its counts and lists stay right.
//!
//! What stays costs a place in the street: so that there are no more cars than the player's setting says, the game is told to make so many fewer
//! new ones ([`share`]). Nothing here makes or removes a car, and nothing touches one of a mission, of the player's or one a script holds.
//!
//! The places in the game's memory are those of Menyoo DX12's co-op part as Darner ships it (`darner-coop`, MIT, joeplenty): the vehicles' pool, the
//! kinds and that function, the camera. The idea, the rule and the code are Shiraz's. All of it is compared before it is used: the program by its
//! file, the function by the table of each car's own class, and its effect by reading the kind back. One surprise, and it is off for the run.
//!
//! In 3.9 it hung on another of the game's functions, the one that runs a single script, and waited for a call of it that is within no other. In
//! the logs of players it never looked at a car, in neither renderer, and nothing said why. Now it has its turn when the update of all scripts is through
//! ([`scripts_ran`]): both renderers hook that one anyway, and the pad's triggers have read the player's car there all along.
//!
//! 4.0 had its turn and still looked at none: it took a car in the pool to be 0x320 bytes at the least, and the pool's own word for it was outside of
//! that. So the size is the pool's to say. What shows that it is the vehicles' pool, and read rightly, is each car's number: its lowest 17 bits are
//! its place there ([`Pool::read`]). What the pool says is in the log if it is refused again.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const FRAME_NUMBER: usize = 0xa94_37ac;
/// The vehicles' pool (a pointer to it), and the player's vehicle (a pointer, 0 on foot).
const POOL: usize = 0xabb_e8c8;
const PLAYERS: usize = 0xab7_60c8;
/// The player, whose place is where a car's is.
const PLAYER: usize = 0xab5_6e38;
/// The camera the frame is drawn with: right, ahead, up and where it is; its angle from top to bottom in degrees.
const CAMERA: usize = 0xa02_cf40;
const ANGLE: usize = 0xa02_cf90;
/// `(car, kind)`, and its place in the table of a car's class.
const SET_KIND: usize = 0xcb_6f80;
const SET_KIND_SLOT: usize = 0x310;
/// In a car: its place, its number and its kind (four bits from the 18th).
const PLACE: usize = 0x70;
const NUMBER: usize = 0x9c;
const KIND: usize = 0xe8;
const KIND_SHIFT: u32 = 18;
/// Of a car's number: its place in the pool.
const SLOT: u32 = 0x1_ffff;
/// A car's bytes in the pool: what is read of one, at the least; at the most as our reading of the people's pool has it (`larp-hle`, `vehicle.rs`).
const EACH: std::ops::RangeInclusive<u32> = (KIND as u32 + 4)..=0x4_0000;

/// The kinds of traffic: random, parked, patrols, of scenes, ambient. The others: 6 the one that stays, 7 a mission's.
const TRAFFIC: std::ops::RangeInclusive<u8> = 1..=5;
const STAYS: u8 = 6;

/// Metres from the camera. Nearer than the first a car may be about to be the player's, and is the game's again: it clears none beside him.
const NEAR: f32 = 10.0;
const FAR: f32 = 200.0;
/// A car that is kept is so for this much more, and for this long out of view: a look aside does not cost it.
const MORE: f32 = 30.0;
const ASIDE: Duration = Duration::from_secs(2);
/// So many at the most, and of the pool's places so many stay free (one in ...). (Up to 4.1 24, what Menyoo keeps so. The first log of a player in which it
/// ran had all 24 taken in busy streets, 140 to 320 of 700 places used, and the cars that still went had come when there was no room.)
const MOST: usize = 40;
/// With as many as that, one so much farther away makes room for a nearer one.
const NEARER: f32 = 40.0;
const FREE: usize = 5;

type Place = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Car {
    /// Its place in the pool, and its number, which no two cars there have had.
    slot: u32,
    number: u32,
    at: Place,
    kind: u8,
}

struct Camera {
    at: Place,
    ahead: Place,
    /// The cosine of the angle within which something is in view.
    within: f32,
}

impl Camera {
    fn new(at: Place, ahead: Place, degrees: f32) -> Camera {
        // From top to bottom, to from side to side of 16:9, half of it; and a car's own size.
        let half = (degrees.clamp(20.0, 100.0).to_radians() / 2.0).tan() * 16.0 / 9.0;
        Camera { at, ahead, within: (half.atan() + 0.17).min(1.4).cos() }
    }

    /// Where nobody can say how it stands: the player's place, and all round it is in view.
    fn all_round(at: Place) -> Camera {
        Camera { at, ahead: [0.0; 3], within: -1.0 }
    }

    fn distance(&self, at: Place) -> f32 {
        (0..3).map(|i| (at[i] - self.at[i]).powi(2)).sum::<f32>().sqrt()
    }

    fn sees(&self, at: Place) -> bool {
        let distance = self.distance(at);
        // (Beside the camera the middle of a car can be out of a picture that shows half of it.)
        distance < 6.0 || (0..3).map(|i| (at[i] - self.at[i]) * self.ahead[i]).sum::<f32>() > distance * self.within
    }
}

struct Kept {
    slot: u32,
    number: u32,
    was: u8,
    seen: Instant,
}

/// A car that was in view and is not there any more.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gone {
    distance: f32,
    kind: u8,
    kept: bool,
}

#[derive(Default)]
struct Keeper {
    kept: Vec<Kept>,
    /// The cars that were in view at the last look, with their distance.
    seen: Vec<(Car, f32)>,
}

/// What a look comes to: the cars whose kind changes, and to which.
#[derive(Default, Debug, PartialEq)]
struct Look {
    changes: Vec<(u32, u32, u8)>,
    gone: Vec<Gone>,
}

impl Keeper {
    /// `cars`: all in the pool, which has `places`; `players`: the place of the player's own.
    fn look(&mut self, cars: &[Car], places: usize, players: Option<u32>, camera: &Camera, now: Instant) -> Look {
        let mut look = Look::default();
        let there = |slot: u32, number: u32| cars.iter().find(|c| c.slot == slot && c.number == number);
        for (car, distance) in self.seen.drain(..) {
            if there(car.slot, car.number).is_none() {
                let kept = self.kept.iter().any(|k| (k.slot, k.number) == (car.slot, car.number));
                look.gone.push(Gone { distance, kind: car.kind, kept });
            }
        }
        // As there is less room, the farthest are let go first.
        let room = (places / FREE).saturating_sub(places.saturating_sub(cars.len()));
        let mut far: Vec<f32> = self.kept.iter().filter_map(|k| there(k.slot, k.number)).map(|c| camera.distance(c.at)).collect();
        far.sort_unstable_by(f32::total_cmp);
        let limit = if room == 0 { FAR + MORE } else { far.len().checked_sub(room).and_then(|i| far.get(i)).copied().unwrap_or(0.0) };
        self.kept.retain_mut(|k| {
            let Some(car) = there(k.slot, k.number) else { return false };
            if car.kind != STAYS {
                // (A script has it now, or the game made something else of it.)
                return false;
            }
            let distance = camera.distance(car.at);
            if camera.sees(car.at) {
                k.seen = now;
            }
            let stays = Some(car.slot) != players && (NEAR..limit).contains(&distance) && now.saturating_duration_since(k.seen) < ASIDE;
            if !stays {
                look.changes.push((car.slot, car.number, k.was));
            }
            stays
        });
        let mut new: Vec<(&Car, f32)> = Vec::new();
        for car in cars {
            let distance = camera.distance(car.at);
            if distance >= FAR || !camera.sees(car.at) {
                continue;
            }
            if TRAFFIC.contains(&car.kind) || self.kept.iter().any(|k| k.slot == car.slot) {
                self.seen.push((*car, distance));
            }
            // (A little farther than where one that is kept is let go, or it would go to and fro.)
            if TRAFFIC.contains(&car.kind) && distance > NEAR + 2.0 && Some(car.slot) != players && room == 0 && !look.changes.iter().any(|c| c.0 == car.slot) {
                new.push((car, distance));
            }
        }
        new.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
        let spare = (places.saturating_sub(cars.len())).saturating_sub(places / FREE);
        // All are taken: the farthest of them for the nearest that has none, one for one.
        let short = if spare == 0 { 0 } else { (self.kept.len() + new.len()).saturating_sub(MOST).min(new.len()) };
        if short != 0 {
            let away = |k: &Kept| there(k.slot, k.number).map_or(f32::MAX, |c| camera.distance(c.at));
            self.kept.sort_by(|a, b| away(a).total_cmp(&away(b)));
            for (_, distance) in new.iter().skip(MOST.saturating_sub(self.kept.len())).take(short) {
                if self.kept.last().is_none_or(|k| away(k) < distance + NEARER) {
                    break;
                }
                if let Some(k) = self.kept.pop() {
                    look.changes.push((k.slot, k.number, k.was));
                }
            }
        }
        for (car, _) in new.into_iter().take(MOST.saturating_sub(self.kept.len()).min(if spare == 0 { 0 } else { MOST })) {
            self.kept.push(Kept { slot: car.slot, number: car.number, was: car.kind, seen: now });
            look.changes.push((car.slot, car.number, STAYS));
        }
        look
    }
}

/// What the player's share of traffic is to be while `kept` cars are not counted as such and `others` are: together as many as without.
fn thinned(asked: f32, others: usize, kept: usize) -> f32 {
    if kept == 0 {
        return asked;
    }
    let share = asked * others as f32 / (others + kept) as f32;
    // (Never none at all: the streets behind the player fill too.)
    share.max(asked.min(0.1))
}

/// Floats: what the player asks for, and what is given for it now.
static ASKED: AtomicU32 = AtomicU32::new(1f32.to_bits());
static GIVEN: AtomicU32 = AtomicU32::new(1f32.to_bits());
/// `fn(f32)`: the renderer's way to say how much traffic the game makes; 0: none told.
static TELL: AtomicUsize = AtomicUsize::new(0);

/// The player's share of traffic is `asked` from now on, and `tell` says it to the game: at once, and again as cars are kept.
pub fn share(asked: f32, tell: fn(f32)) {
    ASKED.store(asked.to_bits(), Relaxed);
    GIVEN.store(asked.to_bits(), Relaxed);
    TELL.store(tell as usize, Relaxed);
    tell(asked);
}

static PEOPLE: AtomicU32 = AtomicU32::new(1f32.to_bits());

/// The player's share of people is `asked` from now on: only for the log.
pub fn people(asked: f32) {
    PEOPLE.store(asked.to_bits(), Relaxed);
}

/// The two shares, for the line with the frame rate: as many draws with other shares don't cost the same, and a log that is read later doesn't tell.
pub fn shares() -> String {
    let [cars, people] = [&ASKED, &PEOPLE].map(|share| f32::from_bits(share.load(Relaxed)) * 100.0);
    format!("traffic {cars:.0}%, crowd {people:.0}%")
}

fn give(others: usize, kept: usize) {
    let now = thinned(f32::from_bits(ASKED.load(Relaxed)), others, kept);
    let was = f32::from_bits(GIVEN.load(Relaxed));
    let tell = TELL.load(Relaxed);
    if tell == 0 || (now - was).abs() < 0.01 {
        return;
    }
    GIVEN.store(now.to_bits(), Relaxed);
    // SAFETY: only `share` stores one, a function of this type.
    let tell: fn(f32) = unsafe { std::mem::transmute(tell) };
    tell(now);
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static LAST_FRAME: AtomicU32 = AtomicU32::new(0);
static OFF: AtomicBool = AtomicBool::new(false);
/// The cars are left to the game.
static CARS_OFF: AtomicBool = AtomicBool::new(false);
/// For the one line ([`told`]): the updates of the scripts that were through, and the looks at the cars that could be.
static UPDATES: AtomicU32 = AtomicU32::new(0);
static LOOKED: AtomicU32 = AtomicU32::new(0);
/// The line that says it runs is out.
static STARTED: AtomicBool = AtomicBool::new(false);
static MINUTES: AtomicU32 = AtomicU32::new(0);
/// Lines of one sort in five minutes, at the most.
const LINES: u32 = 20;
/// Why the last look could not be; and what the camera's place was taken from.
static WHY: Mutex<String> = Mutex::new(String::new());
static ROUND: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

struct State {
    keeper: Keeper,
    /// For the lines: the last one, how many a minute, and what was since.
    said: Option<Instant>,
    lines: u32,
    most: usize,
    /// Cars that were kept from some moment on, and how many of those lines there were.
    began: u32,
    began_lines: u32,
    went: u32,
}

static STATE: Mutex<State> = Mutex::new(State { keeper: Keeper { kept: Vec::new(), seen: Vec::new() }, said: None, lines: 0, most: 0, began: 0, began_lines: 0, went: 0 });

pub(crate) fn value<const N: usize>(address: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    super::mem::read(address, &mut bytes).then_some(bytes)
}

pub(crate) fn pointer(address: usize) -> Option<usize> {
    value(address).map(usize::from_le_bytes).filter(|p| *p > 0x1_0000)
}

fn word(address: usize) -> Option<u32> {
    value(address).map(u32::from_le_bytes)
}

/// A place as the game keeps it: within a square of 32 metres, and which square.
pub(crate) fn place([x, y, z, square]: [u32; 4]) -> Option<Place> {
    let [x, y, z] = [x, y, z].map(f32::from_bits);
    let at = [x + f32::from(square as i16) * 32.0, y + f32::from((square >> 16) as i16) * 32.0, z];
    at.iter().all(|v| v.is_finite() && v.abs() < 80_000.0).then_some(at)
}

pub(crate) fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|i| u32::from_le_bytes([0, 1, 2, 3].map(|b| bytes[4 * i + b])))
}

struct Pool {
    cars: Vec<Car>,
    places: usize,
    begins: usize,
    each: usize,
}

impl Pool {
    /// The pool at `base + POOL`; none before the game has one, or if it is not laid out as it should be.
    fn read(base: usize) -> Result<Pool, String> {
        let pool = pointer(base + POOL).ok_or("there is no pool of vehicles")?;
        let (Some(begins), Some(flags), Some(sizes), Some(mask)) = (pointer(pool), pointer(pool + 0x28), value::<8>(pool + 8), word(pool + 0x30)) else {
            return Err("the pool of vehicles cannot be read".into());
        };
        let [each, places] = words(&sizes);
        if !EACH.contains(&each) || each % 4 != 0 || !(1..=32_768).contains(&places) {
            return Err(format!("the pool of vehicles is not laid out as it should be: {places} places of {each:#x} bytes"));
        }
        let mut used = vec![0; 4 * places as usize];
        if !super::mem::read(flags, &mut used) {
            return Err("which places of the pool are taken cannot be read".into());
        }
        let used = used.chunks_exact(4).map(|f| u32::from_le_bytes([f[0], f[1], f[2], f[3]]));
        let taken = (0..).zip(used).filter(|(_, flag)| if mask == 0 { *flag != 0 } else { flag & mask == mask });
        let (mut cars, mut others) = (Vec::new(), 0);
        for (slot, _) in taken {
            match Pool::car(slot, begins + slot as usize * each as usize) {
                Some(car) => cars.push(car),
                None => others += 1,
            }
        }
        // (One that is just being made may have no number yet.)
        if others > 2 + cars.len() {
            return Err(format!("{others} of {} taken places in the pool of vehicles hold no car of that place: {places} places of {each:#x} bytes", others + cars.len()));
        }
        Ok(Pool { cars, places: places as usize, begins, each: each as usize })
    }

    fn car(slot: u32, at: usize) -> Option<Car> {
        let bytes = value::<{ KIND + 4 }>(at)?;
        let [number] = words(&bytes[NUMBER..]);
        let [kind] = words(&bytes[KIND..]);
        // (What kind of thing a number is of is in it: 2 for vehicles.)
        let vehicle = number & SLOT == slot && number & 0x3e_0000 == 0x4_0000;
        let at = place(words(&bytes[PLACE..]))?;
        vehicle.then_some(Car { slot, number, at, kind: (kind >> KIND_SHIFT & 15) as u8 })
    }

    fn address(&self, slot: u32) -> usize {
        self.begins + slot as usize * self.each
    }
}

fn camera(base: usize) -> Option<Camera> {
    let rows: [u32; 16] = words(&value::<64>(base + CAMERA)?);
    let ahead = [rows[4], rows[5], rows[6]].map(f32::from_bits);
    let length = ahead.iter().map(|v| v * v).sum::<f32>().sqrt();
    let at = place([rows[12], rows[13], rows[14], rows[15]])?;
    let degrees = f32::from_bits(word(base + ANGLE)?);
    ((0.9..1.1).contains(&length) && degrees.is_finite()).then(|| Camera::new(at, ahead.map(|v| v / length), degrees))
}

fn players_place(base: usize) -> Option<Place> {
    pointer(base + PLAYER).and_then(|player| value::<16>(player + PLACE)).and_then(|bytes| place(words(&bytes)))
}

/// Gives the car at `car` another kind, by the function its class has for it. An error: it is not that function, or it did something else.
///
/// # Safety
/// On the game's script thread; `car` is in the pool.
unsafe fn set_kind(base: usize, car: usize, kind: u8) -> Result<(), String> {
    let has = pointer(car).and_then(|class| pointer(class + SET_KIND_SLOT));
    if has != Some(base + SET_KIND) {
        return Err(format!("a car's class changes its kind by {has:x?}"));
    }
    // SAFETY: the function the game has there, in the one build this is for (`install`), with a live car of its class (the caller).
    unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32)>(base + SET_KIND)(car, kind.into()) };
    let now = word(car + KIND).map(|k| (k >> KIND_SHIFT & 15) as u8);
    if now == Some(kind) { Ok(()) } else { Err(format!("a car's kind is {now:?} and not {kind}")) }
}

/// How the looks at the cars went, for one line in the log.
pub(crate) fn told() -> String {
    let looked = LOOKED.load(Relaxed);
    let how = match (OFF.load(Relaxed), CARS_OFF.load(Relaxed), looked) {
        (true, ..) | (_, true, _) => "the cars are left to the game".into(),
        (.., 0) => {
            let why = WHY.lock().unwrap_or_else(PoisonError::into_inner);
            format!("the cars could not be looked at: {}", if why.is_empty() { "no update of the scripts was through" } else { &why })
        }
        _ => format!("the cars were looked at {looked} times{}", if ROUND.load(Relaxed) { ", those all round the player, for the camera cannot be read" } else { "" }),
    };
    format!("{how} ({} updates of the scripts)", UPDATES.load(Relaxed))
}

/// Once a frame, after the scripts.
fn tick(base: usize) {
    if CARS_OFF.load(Relaxed) {
        return;
    }
    let pool = match Pool::read(base) {
        Ok(pool) => pool,
        Err(why) => {
            *WHY.lock().unwrap_or_else(PoisonError::into_inner) = why;
            return;
        }
    };
    // (A camera that makes no sense is none.)
    let camera = match (camera(base), players_place(base)) {
        (Some(camera), _) => camera,
        (None, Some(player)) => {
            ROUND.store(true, Relaxed);
            Camera::all_round(player)
        }
        (None, None) => {
            *WHY.lock().unwrap_or_else(PoisonError::into_inner) = "neither the camera nor the player can be read".into();
            return;
        }
    };
    LOOKED.fetch_add(1, Relaxed);
    let players = pointer(base + PLAYERS).and_then(|p| p.checked_sub(pool.begins)).filter(|o| o % pool.each == 0).map(|o| (o / pool.each) as u32);
    let now = Instant::now();
    // (With no car there yet it shows nothing: the menu has a pool too.)
    if !pool.cars.is_empty() && !STARTED.swap(true, Relaxed) {
        let traffic = pool.cars.iter().filter(|c| TRAFFIC.contains(&c.kind)).count();
        let camera = if ROUND.load(Relaxed) { "cannot be read: all round the player counts as in view" } else { "is read" };
        tracing::info!(cars = pool.cars.len(), traffic, places = pool.places, bytes = pool.each, "cars in view: it runs from now on; the camera {camera}");
    }
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let look = state.keeper.look(&pool.cars, pool.places, players, &camera, now);
    for &(slot, number, kind) in &look.changes {
        // SAFETY: in the pool a moment ago, and the script thread is where the game takes cars out of it for its scripts.
        if let Err(why) = unsafe { set_kind(base, pool.address(slot), kind) } {
            CARS_OFF.store(true, Relaxed);
            tracing::warn!("cars in view: {why} (number {number:#x}): left to the game for the rest of the run");
            give(1, 0);
            return;
        }
        if kind == STAYS {
            state.began += 1;
            state.began_lines += 1;
            if state.began_lines <= LINES
                && let Some(car) = pool.cars.iter().find(|c| c.slot == slot)
            {
                tracing::info!(metres = camera.distance(car.at).round(), was = car.kind, number = format_args!("{number:#x}"), "cars in view: keeps a car");
            }
        }
    }
    let kept = state.keeper.kept.len();
    give(pool.cars.iter().filter(|c| TRAFFIC.contains(&c.kind)).count().saturating_sub(look.changes.iter().filter(|c| c.2 == STAYS).count()), kept);
    state.most = state.most.max(kept);
    state.went += look.gone.len() as u32;
    // How many were kept, once a minute; and a line for each car that began to be, and for each that went in view, few in five minutes.
    let since = state.said.map_or(Duration::MAX, |said| now.saturating_duration_since(said));
    if since >= Duration::from_secs(60) {
        if state.said.is_some() {
            let traffic = f32::from_bits(GIVEN.load(Relaxed));
            tracing::info!(
                now = kept, most = state.most, began = state.began, went = state.went, places = pool.places, used = pool.cars.len(), traffic,
                "cars in view: kept now, at once at the most, begun to be kept, and gone all the same, in a minute"
            );
        }
        MINUTES.fetch_add(1, Relaxed);
        if MINUTES.load(Relaxed) % 5 == 1 {
            (state.lines, state.began_lines) = (0, 0);
        }
        (state.said, state.most, state.began, state.went) = (Some(now), kept, 0, 0);
    }
    for gone in &look.gone {
        state.lines += 1;
        if state.lines <= LINES {
            tracing::info!(metres = gone.distance.round(), kind = gone.kind, kept = gone.kept, used = pool.cars.len(), places = pool.places, "cars in view: one went (kept=false: the game took it before it was kept; true: something other than the traffic's clearing did)");
        }
    }
}

/// After each update of the game's scripts, on the thread that ran it, where the game's functions for scripts may be called. The renderer calls it:
/// it has the hook. (There are several updates a frame, on whichever of the game's threads takes them.)
pub fn scripts_ran() {
    let base = BASE.load(Relaxed);
    if base == 0 || OFF.load(Relaxed) {
        return;
    }
    UPDATES.fetch_add(1, Relaxed);
    // (Counted by the frames shown as well: whichever goes on.)
    let Some(frame) = word(base + FRAME_NUMBER).map(|frame| frame.wrapping_add(crate::menu_button::frames())) else { return };
    if frame == LAST_FRAME.load(Relaxed) || BUSY.swap(true, std::sync::atomic::Ordering::Acquire) {
        return;
    }
    LAST_FRAME.store(frame, Relaxed);
    if std::panic::catch_unwind(|| tick(base)).is_err() {
        OFF.store(true, Relaxed);
        tracing::error!("cars in view: it stopped itself; the cars are left to the game");
    }
    BUSY.store(false, std::sync::atomic::Ordering::Release);
}

/// Before the game runs.
pub fn install(blake3_hex: &str, base: usize) {
    if blake3_hex != super::BUILD {
        return;
    }
    if !super::switch::on_by_default("SHIRAZ_CARS_IN_VIEW") {
        tracing::info!("cars in view: off (SHIRAZ_CARS_IN_VIEW)");
        CARS_OFF.store(true, Relaxed);
        return;
    }
    BASE.store(base, Relaxed);
    tracing::info!("cars in view: the traffic is looked at once a frame, after the scripts' update: no car goes while it is in view (SHIRAZ_CARS_IN_VIEW)");
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: usize = 300;

    fn car(slot: u32, at: Place) -> Car {
        Car { slot, number: 0x4_0000 + slot, at, kind: 5 }
    }

    /// At the origin, looking along y.
    fn camera() -> Camera {
        Camera::new([0.0; 3], [0.0, 1.0, 0.0], 50.0)
    }

    /// As the game does what the look says.
    fn done(cars: &mut [Car], look: &Look) {
        for &(slot, number, kind) in &look.changes {
            cars.iter_mut().find(|c| (c.slot, c.number) == (slot, number)).unwrap().kind = kind;
        }
    }

    #[test]
    fn without_a_camera_all_that_is_near_is_in_view() {
        let camera = Camera::all_round([5.0, 5.0, 0.0]);
        for at in [[100.0, 5.0, 0.0], [-100.0, 5.0, 0.0], [5.0, -60.0, 9.0], [5.0, 5.0, 0.0]] {
            assert!(camera.sees(at), "{at:?}");
        }
    }

    #[test]
    fn what_is_in_view_stays_until_it_is_not() {
        let (mut keeper, start) = (Keeper::default(), Instant::now());
        // Ahead; at the side of the picture; behind; too far; beside the player.
        let mut cars = vec![car(1, [0.0, 60.0, 0.0]), car(2, [40.0, 50.0, 0.0]), car(3, [0.0, -60.0, 0.0]), car(4, [0.0, 210.0, 0.0]), car(5, [0.0, 7.0, 0.0])];
        cars[1].kind = 2;
        let look = keeper.look(&cars, PLACES, None, &camera(), start);
        assert_eq!(look.changes.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), [(1, STAYS), (2, STAYS)]);
        done(&mut cars, &look);
        assert_eq!(keeper.look(&cars, PLACES, None, &camera(), start), Look::default());
        // A look aside for a second, and then for longer: each is of the kind it was.
        let aside = Camera::new([0.0; 3], [0.0, -1.0, 0.0], 50.0);
        let at = |ms| start + Duration::from_millis(ms);
        let look = keeper.look(&cars, PLACES, None, &aside, at(1000));
        assert_eq!(look.changes.iter().map(|c| c.0).collect::<Vec<_>>(), [3]);
        done(&mut cars, &look);
        let look = keeper.look(&cars, PLACES, None, &aside, at(2100));
        assert_eq!(look.changes.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), [(1, 5), (2, 2)]);
    }

    #[test]
    fn a_car_the_player_comes_to_and_a_missions_are_the_games() {
        let (mut keeper, start) = (Keeper::default(), Instant::now());
        let mut cars = vec![car(1, [0.0, 40.0, 0.0]), car(2, [5.0, 40.0, 0.0]), car(3, [9.0, 40.0, 0.0])];
        cars[2].kind = 7;
        let look = keeper.look(&cars, PLACES, None, &camera(), start);
        assert_eq!(look.changes.len(), 2);
        done(&mut cars, &look);
        // The player walks up to one, gets into it and drives off: it is of the game's kind before that, and is not touched again.
        cars[0].at = [0.0, 9.0, 0.0];
        let look = keeper.look(&cars, PLACES, None, &camera(), start);
        assert_eq!(look.changes, [(1, 0x4_0001, 5)]);
        done(&mut cars, &look);
        cars[0].kind = STAYS;
        cars[0].at = [0.0, 30.0, 0.0];
        assert_eq!(keeper.look(&cars, PLACES, Some(1), &camera(), start), Look::default());
        cars[0].at = [0.0, -50.0, 0.0];
        assert_eq!(keeper.look(&cars, PLACES, None, &camera(), start + ASIDE * 2).changes, [], "his own, now: the game says what it is");
        // A script takes the other for a mission: it is the script's.
        cars[1].kind = 7;
        cars[1].at = [0.0, -50.0, 0.0];
        assert_eq!(keeper.look(&cars, PLACES, None, &camera(), start + ASIDE * 4).changes, []);
        assert!(keeper.kept.is_empty());
    }

    #[test]
    fn a_car_that_goes_in_view_is_told_and_another_in_its_place_is_not_it() {
        let (mut keeper, start) = (Keeper::default(), Instant::now());
        let mut cars = vec![car(1, [0.0, 60.0, 0.0]), car(2, [0.0, 80.0, 0.0])];
        let look = keeper.look(&cars, PLACES, None, &camera(), start);
        done(&mut cars, &look);
        cars[0].number = 0x44_0001;
        cars[0].kind = 5;
        cars.pop();
        let look = keeper.look(&cars, PLACES, None, &camera(), start);
        assert_eq!(look.gone.len(), 2);
        assert!(look.gone.iter().all(|g| g.kept));
        assert_eq!(look.changes, [(1, 0x44_0001, STAYS)], "the new one is kept as itself");
    }

    #[test]
    fn a_full_pool_lets_the_farthest_go_and_takes_no_new_ones() {
        let (mut keeper, start) = (Keeper::default(), Instant::now());
        let mut cars: Vec<Car> = (0..20).map(|n| car(n, [0.0, 20.0 + 5.0 * n as f32, 0.0])).collect();
        let look = keeper.look(&cars, 100, None, &camera(), start);
        assert_eq!(look.changes.len(), 20);
        done(&mut cars, &look);
        // 84 of 100: four more than leave a fifth free.
        cars.extend((100..164).map(|n| car(n, [0.0, -50.0, 0.0])));
        cars.push(car(200, [0.0, 30.0, 0.0]));
        cars.pop();
        let look = keeper.look(&cars, 100, None, &camera(), start);
        assert_eq!(look.changes.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), [(16, 5), (17, 5), (18, 5), (19, 5)]);
    }

    #[test]
    fn never_more_than_so_many_are_kept() {
        let cars: Vec<Car> = (0..200).map(|n| car(n, [0.0, 20.0 + 0.5 * n as f32, 0.0])).collect();
        let look = Keeper::default().look(&cars, 2048, None, &camera(), Instant::now());
        assert_eq!(look.changes.len(), MOST);
        assert!(look.changes.iter().all(|c| c.0 < MOST as u32), "the nearest");
    }

    #[test]
    fn a_nearer_car_takes_the_farthest_ones_place() {
        let (mut keeper, start) = (Keeper::default(), Instant::now());
        let mut cars: Vec<Car> = (0..MOST as u32).map(|n| car(n, [0.0, 100.0 + n as f32, 0.0])).collect();
        let look = keeper.look(&cars, 2048, None, &camera(), start);
        assert_eq!(look.changes.len(), MOST);
        done(&mut cars, &look);
        // One a little nearer than the farthest, one much nearer.
        cars.extend([car(500, [0.0, 110.0, 0.0]), car(501, [0.0, 50.0, 0.0])]);
        let look = keeper.look(&cars, 2048, None, &camera(), start);
        assert_eq!(look.changes.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), [(MOST as u32 - 1, 5), (501, STAYS)]);
        done(&mut cars, &look);
        assert_eq!(keeper.look(&cars, 2048, None, &camera(), start), Look::default(), "and that is all");
    }

    #[test]
    fn there_are_no_more_cars_than_the_player_asked_for() {
        assert_eq!(thinned(0.25, 20, 0), 0.25);
        assert_eq!(thinned(0.8, 10, 10), 0.4);
        assert_eq!(thinned(0.25, 2, 30), 0.1, "down to a tenth");
        assert_eq!(thinned(0.05, 2, 30), 0.05, "never more than asked for");
        assert_eq!(thinned(0.0, 2, 30), 0.0);
    }

    #[test]
    fn places_and_kinds_are_read_as_the_game_keeps_them() {
        assert_eq!(place([1.5f32.to_bits(), (-2.0f32).to_bits(), 7f32.to_bits(), 0xffff_0003]), Some([97.5, -34.0, 7.0]));
        assert_eq!(place([f32::NAN.to_bits(), 0, 0, 0]), None);
        let mut bytes = vec![0u8; 0x320];
        bytes[PLACE..PLACE + 4].copy_from_slice(&3f32.to_le_bytes());
        bytes[NUMBER..NUMBER + 4].copy_from_slice(&0x4_0009u32.to_le_bytes());
        bytes[KIND..KIND + 4].copy_from_slice(&(0xffc0_0000u32 | 5 << KIND_SHIFT | 7).to_le_bytes());
        assert_eq!(Pool::car(9, bytes.as_ptr() as usize), Some(Car { slot: 9, number: 0x4_0009, at: [3.0, 0.0, 0.0], kind: 5 }));
        assert_eq!(Pool::car(8, bytes.as_ptr() as usize), None, "of another place");
        bytes[NUMBER + 2] = 6;
        assert_eq!(Pool::car(9, bytes.as_ptr() as usize), None, "of another pool");
    }

    #[test]
    fn a_kind_is_changed_only_by_the_function_its_class_has() {
        #[repr(C)]
        struct Table([usize; SET_KIND_SLOT / 8 + 1]);
        extern "system" fn set(car: usize, kind: u32) {
            // SAFETY: the bytes below.
            unsafe { ((car + KIND) as *mut u32).write_unaligned(kind << KIND_SHIFT) };
        }
        extern "system" fn other(_: usize, _: u32) {}
        for (function, right) in [(set as *const () as usize, true), (other as *const () as usize, false)] {
            let class = Table([function; SET_KIND_SLOT / 8 + 1]);
            let mut car = vec![0u64; 0x320 / 8];
            car[0] = &raw const class as u64;
            let at = car.as_ptr() as usize;
            // SAFETY: a car of these bytes, and `base` such that the class has the function there.
            let done = unsafe { set_kind(function.wrapping_sub(SET_KIND), at, STAYS) };
            assert_eq!(done.is_ok(), right);
            // SAFETY: as above; nothing is called.
            assert!(unsafe { set_kind(function.wrapping_sub(SET_KIND) + 16, at, 5) }.is_err());
        }
    }

    /// The whole way, over memory laid out as the game's: a script's call, the pool, the camera, the game's function, and the kind back again.
    #[test]
    fn a_scripts_call_keeps_the_car_in_view_and_lets_it_go() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualAlloc(at: *const u8, bytes: usize, how: u32, protection: u32) -> *mut u8;
        }
        const IMAGE: usize = 0xac0_0000;
        // (Less than a car was taken to have in 4.0, and no even part of a page.)
        const EACH: usize = 0x2f0;
        // SAFETY: fresh memory, reserved and committed (0x3000), that may be written and run (0x40); it stays for the process's life.
        let base = unsafe { VirtualAlloc(std::ptr::null(), IMAGE + 16 * EACH, 0x3000, 0x40) } as usize;
        assert_ne!(base, 0);
        let put = |at: usize, bytes: &[u8]| {
            assert!(at >= base && at + bytes.len() <= base + IMAGE + 16 * EACH);
            // SAFETY: inside that memory.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) }
        };
        let number = |at: usize, n: u32| put(at, &n.to_le_bytes());
        let address = |at: usize, n: usize| put(at, &n.to_le_bytes());
        let floats = |at: usize, all: [f32; 4]| all.iter().enumerate().for_each(|(i, f)| number(at + 4 * i, f.to_bits()));
        // The game's function, as it is called: `car.kind = kind`.
        put(base + SET_KIND, &[0x8B, 0x81, 0xE8, 0, 0, 0, 0x25, 0xFF, 0xFF, 0xC3, 0xFF, 0x83, 0xE2, 0x0F, 0xC1, 0xE2, 0x12, 0x09, 0xD0, 0x89, 0x81, 0xE8, 0, 0, 0, 0xC3]);
        let (pool, flags, class, cars) = (base + 0x1000, base + 0x2000, base + 0x3000, base + IMAGE);
        address(base + POOL, pool);
        address(pool, cars);
        number(pool + 8, EACH as u32);
        number(pool + 12, 16);
        address(pool + 0x28, flags);
        address(class + SET_KIND_SLOT, base + SET_KIND);
        // One ahead, and one behind.
        for (slot, y) in [(3usize, 60f32), (4, -60.0)] {
            let car = cars + slot * EACH;
            number(flags + 4 * slot, 1);
            address(car, class);
            floats(car + PLACE, [0.0, y, 0.0, 0.0]);
            number(car + NUMBER, 0x4_0000 + slot as u32);
            number(car + KIND, 5 << KIND_SHIFT | 0x11);
        }
        let look = |ahead: f32| {
            floats(base + CAMERA, [1.0, 0.0, 0.0, 0.0]);
            floats(base + CAMERA + 16, [0.0, ahead, 0.0, 0.0]);
            floats(base + CAMERA + 48, [0.0; 4]);
            number(base + ANGLE, 50f32.to_bits());
        };
        BASE.store(base, Relaxed);
        let mut frame = 100;
        let mut call = |frames: u32| {
            frame += frames;
            number(base + FRAME_NUMBER, frame);
            scripts_ran();
        };
        let kinds = || [3, 4].map(|slot| word(cars + slot * EACH + KIND).unwrap());
        look(1.0);
        // First with a size that cannot be: it says what the pool says. Then with one the cars' numbers do not go with.
        number(pool + 8, 0x40);
        call(1);
        assert!(told().contains("16 places of 0x40 bytes"), "{}", told());
        number(pool + 8, EACH as u32);
        (6..12).for_each(|slot| number(flags + 4 * slot, 1));
        call(1);
        assert!(told().contains("6 of 8 taken places"), "{}", told());
        (6..12).for_each(|slot| number(flags + 4 * slot, 0));
        call(1);
        assert_eq!(kinds(), [6 << KIND_SHIFT | 0x11, 5 << KIND_SHIFT | 0x11]);
        assert!(STARTED.load(Relaxed) && told().contains("looked at 1 times"), "{}", told());
        call(0);
        assert!(told().contains("looked at 1 times") && told().contains("4 updates"), "once a frame: {}", told());
        // He turns round: after two seconds the first is the game's again.
        look(-1.0);
        std::thread::sleep(ASIDE + Duration::from_millis(100));
        call(1);
        assert_eq!(kinds(), [5 << KIND_SHIFT | 0x11, 6 << KIND_SHIFT | 0x11]);
        // Another function in the class's place: it stops for good.
        address(class + SET_KIND_SLOT, base + SET_KIND + 16);
        look(1.0);
        std::thread::sleep(ASIDE + Duration::from_millis(100));
        call(1);
        assert!(told().starts_with("the cars are left to the game"), "{}", told());
        assert_eq!(kinds(), [5 << KIND_SHIFT | 0x11, 6 << KIND_SHIFT | 0x11]);
    }
}
