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

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use larp_tracy::Zone;

/// Places, for the time kept per place ([`TIMES`], every build).
const PLACES: usize = Place::SparseSend as usize + 1;
const NAMES: [&str; PLACES] = [
    "lock", "plan", "blocked", "sweep", "begin", "ask_once", "steps", "preludes", "flush", "snapshots",
    "pieces_send", "texture_send", "small_send", "card_before", "execute", "after", "sync", "title_queue", "join",
    "most(<256 wait)", "land", "release_held", "present", "title_signal", "title_wait", "frame_wait", "open_uses",
    "sparse_send",
];
/// Microseconds spent in each place or stage since the last [`report`], all threads.
static TIMES: [AtomicU64; PLACES] = [const { AtomicU64::new(0) }; PLACES];
/// The same per thread slot (the first [`SLOTS`] threads that time anything), for the busiest thread of a place.
const SLOTS: usize = 64;
static BY_THREAD: [[AtomicU64; PLACES]; SLOTS] = [const { [const { AtomicU64::new(0) }; PLACES] }; SLOTS];
static NEXT_SLOT: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static SLOT: usize = NEXT_SLOT.fetch_add(1, Ordering::Relaxed) as usize;
}

/// A place or stage that has a zone.
#[derive(Clone, Copy)]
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
    /// `Host::submit` after `texture_send`: the lists' open buffer-object uses sent up.
    OpenUses,
    /// `Host::submit`: `sparse::send`.
    SparseSend,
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

thread_local! {
    /// The zone of the stage this thread is in.
    static STAGE: RefCell<Option<Zone>> = const { RefCell::new(None) };
    /// The place or stage this thread's time goes to, and since when.
    static TIMED: Cell<Option<(Place, std::time::Instant)>> = const { Cell::new(None) };
}

/// Ends the time of this thread's current place or stage at `now`; returns it.
fn timed_end(now: std::time::Instant) -> Option<Place> {
    let cur = TIMED.with(|t| t.take());
    if let Some((place, since)) = cur {
        let us = now.saturating_duration_since(since).as_micros() as u64;
        TIMES[place as usize].fetch_add(us, Ordering::Relaxed);
        let slot = SLOT.with(|s| *s);
        if slot < SLOTS {
            BY_THREAD[slot][place as usize].fetch_add(us, Ordering::Relaxed);
        }
    }
    cur.map(|(p, _)| p)
}

fn timed_start(place: Option<Place>, now: std::time::Instant) {
    TIMED.with(|t| t.set(place.map(|p| (p, now))));
}

/// ms a frame in each place or stage since the last call (over `frames`), largest first;
/// the places under 0.05 ms left out. `LARP_SUBMIT_ZONES=0` turns the timing off.
pub(crate) fn report(frames: f64) -> Option<String> {
    if !timing() || frames <= 0.0 {
        return None;
    }
    // Per place: all threads, the busiest thread's share, and how many threads had any.
    let mut v: Vec<(f64, f64, usize, &str)> = (0..PLACES)
        .map(|i| {
            let mut top = 0u64;
            let mut threads = 0;
            for slot in &BY_THREAD {
                let us = slot[i].swap(0, Ordering::Relaxed);
                if us > 0 {
                    threads += 1;
                    top = top.max(us);
                }
            }
            (TIMES[i].swap(0, Ordering::Relaxed) as f64 / 1000.0 / frames, top as f64 / 1000.0 / frames, threads, NAMES[i])
        })
        .filter(|&(ms, ..)| ms >= 0.05)
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    Some(v.iter().map(|(ms, top, t, n)| format!("{n} {ms:.2} [{t} thr, top {top:.2}]")).collect::<Vec<_>>().join(", "))
}

fn timing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_SUBMIT_ZONES").map_or(true, |v| v.trim() != "0"))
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
        Place::OpenUses => at!("submit: open buffer-object uses"),
        Place::SparseSend => at!("submit: sparse_send"),
    })
}

/// A place's zone and the stage it interrupts, until the guard goes.
#[must_use]
pub(crate) struct Opened {
    zone: Option<Zone>,
    outer: Option<Zone>,
    /// The timed place or stage it interrupted (resumed when the guard goes).
    timed_outer: Option<Place>,
    timed: bool,
}

/// In `place` until the guard goes.
pub(crate) fn enter(place: Place) -> Opened {
    let (timed, timed_outer) = timed_enter(place);
    if !larp_tracy::ON {
        return Opened { zone: None, outer: None, timed_outer, timed };
    }
    let zone = of(place);
    let outer = STAGE.with(|s| s.take());
    Opened { zone: Some(zone), outer, timed_outer, timed }
}

fn timed_enter(place: Place) -> (bool, Option<Place>) {
    if !timing() {
        return (false, None);
    }
    let now = std::time::Instant::now();
    let outer = timed_end(now);
    timed_start(Some(place), now);
    (true, outer)
}

/// `Host::submit` until the guard goes: its first stage is the lock.
pub(crate) fn submission() -> Opened {
    let (timed, timed_outer) = timed_enter(Place::Lock);
    if !larp_tracy::ON {
        return Opened { zone: None, outer: None, timed_outer, timed };
    }
    let zone = larp_tracy::zone!("submission");
    let outer = STAGE.with(|s| s.replace(Some(of(Place::Lock))));
    Opened { zone: Some(zone), outer, timed_outer, timed }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if self.timed {
            let now = std::time::Instant::now();
            timed_end(now);
            timed_start(self.timed_outer, now);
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
    if timing() {
        let now = std::time::Instant::now();
        // Only inside a timed place: a stray `to` outside one starts nothing.
        if timed_end(now).is_some() {
            timed_start(Some(place), now);
        }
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
    f()
}
