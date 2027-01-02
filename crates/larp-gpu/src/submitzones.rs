//! The submit path's zones in the profiler (builds that are its client,
//! `larp_tracy::ON`; nothing otherwise): the title's queue calls and
//! present, the frame event wait, the layer's places around a submission
//! ([`enter`]), the stages of a submission one after another inside it
//! ([`submission`], [`to`]), and the waits and host calls inside those
//! ([`within`], [`host`]).
//!
//! A place entered is a zone until its guard goes; a stage is a zone from
//! its [`to`] until the next one or the end of the place it is in. A place
//! entered inside a stage is a zone inside the stage's, its own stages end
//! with it, and the stage goes on after it: zones end in the order they
//! began.
//! A reader of the trace finds the frames by "the title's present".
//!
//! Shiraz: every build also keeps the longest stage and the longest host call
//! since the last present ([`longest`]), for the line on a long frame: a
//! player's logs had 0.2 to 1.1 s "preparing" that no copy explained, and
//! nothing said where.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_tracy::Zone;

/// A place or stage that has a zone.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub(crate) enum Place {
    // `Host::submit`, stage by stage.
    /// Waiting for the submission lock.
    Lock,
    /// `plan_card_order`.
    Plan,
    /// `late_blocked` and the settle or wait it asks for.
    Blocked,
    /// The sweep, with the settle made for it.
    Sweep,
    /// `make_waiting`, `shadow::preparing`.
    Begin,
    /// The one write-watch asking, its rechecks and the settles they ask for.
    AskOnce,
    /// `run_deferred` of each list (with its planned fills' wait).
    Steps,
    /// `prelude` of each list.
    Preludes,
    /// `Batch::flush`.
    Flush,
    /// `ask_once_end`, `take_snapshots`, the settle for card results.
    Snapshots,
    PiecesSend,
    TextureSend,
    SmallSend,
    CardBefore,
    /// The host's `ExecuteCommandLists` of the lists, its `Signal`, the
    /// card clock's signal.
    Execute,
    /// After the send: the ranges the flight declares, until the return.
    After,
    /// A submission that is waited for: from its execute to the return.
    Sync,
    // Outside `Host::submit`.
    /// The title's `ExecuteCommandLists`, outside what is below.
    Queue,
    /// `execute_late` around its submission: joining the line of flights.
    Join,
    /// `execute_late` after the join: the settle or wait it asks for
    /// (fewer than 256 lists in the air; bottom-of-pipe writes).
    Most,
    /// `land`: landed flights' lists reset and kept.
    Land,
    /// `queue::release_held`, outside the submissions it makes.
    Release,
    /// The title's present, outside the above.
    Present,
    /// The title's queue `Signal`.
    Signal,
    /// The title's queue `Wait`.
    Wait,
    /// The frame event wait (`frame::wait`, sleeping to the tick).
    FrameWait,
}

/// A wait or host call inside a place ([`within`]).
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Waiting for flights to land, or for the card.
    Landings,
    /// Waiting for the submission lock outside a submission.
    Lock,
    /// A host call of the layer's own: list resets and closes,
    /// `ExecuteCommandLists`, `UpdateTileMappings`, signals.
    Host,
}

/// The longest since the last present: its microseconds above, the [`Place`] in the low byte.
static LONGEST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// What is shorter is not worth a write that other threads see.
const WORTH: Duration = Duration::from_millis(2);

/// A stage, or a host call inside one, that took so long.
fn took(host: bool, place: Place, time: Duration) {
    if time >= WORTH {
        LONGEST[usize::from(host)].fetch_max((time.as_micros() as u64) << 8 | place as u64, Relaxed);
    }
}

/// The longest stage and the longest host call since the last call of this, each with its milliseconds: "Steps 212.3, host call in Steps 210.9".
pub(crate) fn longest() -> String {
    let [stage, host] = LONGEST.each_ref().map(|longest| longest.swap(0, Relaxed));
    let say = |longest: u64, what: &str| {
        let name = NAMES.iter().find(|(place, _)| *place as u64 == longest & 0xff).map_or("?", |(_, name)| name);
        format!("{what}{name} {:.1}", (longest >> 8) as f64 / 1e3)
    };
    match (stage, host) {
        (0, 0) => "none over 2 ms".into(),
        (stage, 0) => say(stage, ""),
        (0, host) => say(host, "host call in "),
        (stage, host) => format!("{}, {}", say(stage, ""), say(host, "host call in ")),
    }
}

/// Forgets the frame's longest, where no line is written.
pub(crate) fn forget_longest() {
    for longest in &LONGEST {
        longest.store(0, Relaxed);
    }
}

/// The stages by the names they have in the log.
const NAMES: [(Place, &str); 17] = [
    (Place::Lock, "the submission lock"),
    (Place::Plan, "planning copies"),
    (Place::Blocked, "waiting for earlier work"),
    (Place::Sweep, "the sweep"),
    (Place::Begin, "waiting slots and events"),
    (Place::AskOnce, "asking what was written"),
    (Place::Steps, "the lists' copies"),
    (Place::Preludes, "helper lists"),
    (Place::Flush, "flushing copies"),
    (Place::Snapshots, "snapshots"),
    (Place::PiecesSend, "geometry"),
    (Place::TextureSend, "textures"),
    (Place::SmallSend, "small copies and tiles"),
    (Place::CardBefore, "copies on the card"),
    (Place::Execute, "handing over"),
    (Place::After, "after handing over"),
    (Place::Sync, "a submission waited for"),
];

thread_local! {
    /// The stage of the submission this thread is in, and since when.
    static SINCE: Cell<Option<(Place, Instant)>> = const { Cell::new(None) };
    /// The zone of the stage this thread is in.
    static STAGE: RefCell<Option<Zone>> = const { RefCell::new(None) };
}

fn of(place: Place) -> Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return Zone::off();
    }
    Zone::at(match place {
        Place::Lock => at!("submit: the submission lock"),
        Place::Plan => at!("submit: plan_card_order"),
        Place::Blocked => at!("submit: late_blocked"),
        Place::Sweep => at!("submit: sweep"),
        Place::Begin => at!("submit: make_waiting"),
        Place::AskOnce => at!("submit: the write-watch asking"),
        Place::Steps => at!("submit: steps (copies, refreshes, fills)"),
        Place::Preludes => at!("submit: preludes"),
        Place::Flush => at!("submit: flushes"),
        Place::Snapshots => at!("submit: snapshots"),
        Place::PiecesSend => at!("submit: pieces_send"),
        Place::TextureSend => at!("submit: texture_send"),
        Place::SmallSend => at!("submit: small_send"),
        Place::CardBefore => at!("submit: card_before"),
        Place::Execute => at!("submit: execute and signal"),
        Place::After => at!("submit: after the send"),
        Place::Sync => at!("submit: waited-for submission"),
        Place::Queue => at!("the title's ExecuteCommandLists"),
        Place::Join => at!("execute_late: join the line"),
        Place::Most => at!("execute_late: the wait under 256 lists"),
        Place::Land => at!("land: lists reset"),
        Place::Release => at!("release_held"),
        Place::Present => at!("the title's present"),
        Place::Signal => at!("the title's queue Signal"),
        Place::Wait => at!("the title's queue Wait"),
        Place::FrameWait => at!("frame event wait"),
    })
}

/// A place's zone and the stage it interrupts, until the guard goes.
#[must_use]
pub(crate) struct Opened {
    /// A submission: its last stage ends with it.
    submission: bool,
    zone: Option<Zone>,
    outer: Option<Zone>,
}

/// In `place` until the guard goes.
pub(crate) fn enter(place: Place) -> Opened {
    if !larp_tracy::ON {
        return Opened { submission: false, zone: None, outer: None };
    }
    let zone = of(place);
    let outer = STAGE.with(|s| s.take());
    Opened { submission: false, zone: Some(zone), outer }
}

/// `Host::submit` until the guard goes: its first stage is the lock.
pub(crate) fn submission() -> Opened {
    SINCE.set(Some((Place::Lock, Instant::now())));
    if !larp_tracy::ON {
        return Opened { submission: true, zone: None, outer: None };
    }
    let zone = larp_tracy::zone!("submission");
    let outer = STAGE.with(|s| s.replace(Some(of(Place::Lock))));
    Opened { submission: true, zone: Some(zone), outer }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if self.submission && let Some((place, since)) = SINCE.take() {
            took(false, place, since.elapsed());
        }
        if !larp_tracy::ON {
            return;
        }
        // Its last stage, then itself, then the stage it interrupted
        // goes on: zones end in the order they began.
        drop(STAGE.with(|s| s.take()));
        drop(self.zone.take());
        let outer = self.outer.take();
        STAGE.with(|s| *s.borrow_mut() = outer);
    }
}

/// The next stage of a submission (or the next part of a place).
pub(crate) fn to(place: Place) {
    if let Some((was, since)) = SINCE.get() {
        let now = Instant::now();
        took(false, was, now - since);
        SINCE.set(Some((place, now)));
    }
    if !larp_tracy::ON {
        return;
    }
    drop(STAGE.with(|s| s.take()));
    let next = of(place);
    STAGE.with(|s| *s.borrow_mut() = Some(next));
}

/// A wait or host call, a zone until it goes.
pub(crate) fn within(kind: Kind) -> Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return Zone::off();
    }
    Zone::at(match kind {
        Kind::Landings => at!("wait: landings or the card"),
        Kind::Lock => at!("wait: the submission lock"),
        Kind::Host => at!("host call"),
    })
}

/// `f`, a host call of the layer's own ([`Kind::Host`]).
pub(crate) fn host<R>(f: impl FnOnce() -> R) -> R {
    let _host = within(Kind::Host);
    let Some((place, _)) = SINCE.get() else { return f() };
    let began = Instant::now();
    let done = f();
    took(true, place, began.elapsed());
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_stage_and_host_call_of_a_frame_are_named() {
        forget_longest();
        assert_eq!(longest(), "none over 2 ms");
        {
            let _submission = submission();
            to(Place::TextureSend);
            host(|| std::thread::sleep(Duration::from_millis(12)));
            to(Place::Execute);
        }
        let said = longest();
        let [stage, call] = said.split(", ").collect::<Vec<_>>()[..] else { panic!("{said}") };
        assert!(stage.starts_with("textures ") && call.starts_with("host call in textures "), "{said}");
        // Outside a submission nothing is kept, and a frame begins with nothing.
        host(|| std::thread::sleep(Duration::from_millis(4)));
        assert_eq!(longest(), "none over 2 ms");
        for (n, (place, _)) in NAMES.iter().enumerate() {
            assert_eq!(*place as usize, n, "{place:?}");
        }
    }
}
