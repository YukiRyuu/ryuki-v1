//! The hitch recorder (`LARP_HITCHES`, on unless `0`): what each frame
//! spent its time on, kept for the last few seconds, and written out when
//! a frame takes much longer than the ones before it.
//!
//! The frame line every few seconds says how long frames took on average
//! and at their slowest, not why one of them was slow. Here the layer's
//! slow paths add their time to the frame in which they ran ([`add`],
//! [`timed`]): a draw waiting for its pipeline, a pipeline or a shader made
//! in play, a heap made, pages mapped, the copies back into title memory,
//! the title's file reads and saves. Each present closes a frame
//! ([`frame`]): its time since the present before and those sums go into a
//! ring of the last [`KEPT`] frames.
//!
//! A frame is a hitch when it took more than `LARP_HITCH_MS` (50 by
//! default) and more than [`OVER_MEDIAN`] times the median of the frames
//! before it. [`AFTER`] frames later the recorder writes:
//! - one line in the log (target `larp_gpu::hitches`): how long, the
//!   median, and the sums in the hitch frame from largest, with the share
//!   of the extra time each explains and the cause it names (the largest,
//!   if it explains a third of the extra time; otherwise "not in the
//!   layer's timed paths", the title's own threads or Windows);
//! - every frame of the window (the [`BEFORE`] frames before, the hitch,
//!   the [`AFTER`] after) as rows of `logs\hitches.csv`, for a closer look.
//!
//! Every minute a summary line counts the minute's hitches by cause, and
//! the totals since the start.
//!
//! The cost: a few relaxed atomic adds on paths that are slow anyway, and
//! at each present a copy of [`KINDS`] counters into the ring.

use std::collections::VecDeque;
use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What a frame's time is summed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Kind {
    /// Preparing the title's submissions on the CPU (lists, tables, copies).
    Prepare,
    /// A submission waiting for the card before it could go.
    CardWait,
    /// Copies into the card (uploads of title memory) made in the frame.
    Upload,
    /// Copies back from the card into title memory, waited for.
    CopyBack,
    /// A draw or dispatch that waited for its pipeline.
    PipelineWait,
    /// A pipeline made in play by the driver (from its blob or compiled).
    PipelineMake,
    /// A shader translated in play.
    Translate,
    /// A heap made (`CreateHeap`).
    HeapMade,
    /// Pages mapped or unmapped (`UpdateTileMappings`).
    TileMap,
    /// The title's file reads.
    FileRead,
    /// The title's game saves.
    Save,
    /// The present call itself (the swap chain's wait for a buffer).
    Present,
    /// Storage reads unpacked on the CPU (zlib inflate, BCPack decode).
    Unpack,
    /// Before a runtime read into title memory: its guarded blocks opened
    /// (`crate::watch::kernel_write_begins`).
    ReadOpen,
    /// After it: the consumers told (`crate::watch::kernel_wrote`).
    ReadTell,
    /// Reads in place and changes of mapping waiting for each other.
    SpanWait,
    /// Waits for the guards' or the write-watch journal's lock, on other
    /// threads than the one submitting.
    LockWait,
    /// The same on the thread submitting (inside its preparing).
    LockWaitSubmit,
    /// `VirtualProtect` (guarding, opening), other threads.
    Protect,
    /// `VirtualProtect` on the thread submitting.
    ProtectSubmit,
    /// `GetWriteWatch` and `VirtualQuery`, other threads.
    Watch,
    /// `GetWriteWatch` and `VirtualQuery` on the thread submitting.
    WatchSubmit,
    /// The runtime's changes of mapping (map, unmap, split a placeholder).
    Remap,
}

/// How many kinds there are.
pub const KINDS: usize = 23;

const NAMES: [&str; KINDS] = [
    "preparing submissions",
    "waiting for the card",
    "uploads",
    "copies back",
    "pipeline waits",
    "pipelines made in play",
    "shaders translated in play",
    "heaps made",
    "page mappings",
    "file reads",
    "saves",
    "present call",
    "storage unpacking",
    "reads: opening guarded memory",
    "reads: telling the textures",
    "reads and remaps waiting for each other",
    "lock waits (guards, journal)",
    "lock waits on the submitting thread",
    "page protection",
    "page protection on the submitting thread",
    "write-watch queries",
    "write-watch queries on the submitting thread",
    "the title's mapping changes",
];

/// Short column names for the CSV.
const COLUMNS: [&str; KINDS] = [
    "prepare_ms",
    "card_wait_ms",
    "upload_ms",
    "copy_back_ms",
    "pipeline_wait_ms",
    "pipeline_make_ms",
    "translate_ms",
    "heap_made_ms",
    "tile_map_ms",
    "file_read_ms",
    "save_ms",
    "present_ms",
    "unpack_ms",
    "read_open_ms",
    "read_tell_ms",
    "span_wait_ms",
    "lock_wait_ms",
    "lock_wait_submit_ms",
    "protect_ms",
    "protect_submit_ms",
    "watch_ms",
    "watch_submit_ms",
    "remap_ms",
];

/// The frames kept: about 10 s at 60 frames a second.
const KEPT: usize = 600;
/// The frames before a hitch written with it.
const BEFORE: usize = 60;
/// The frames after a hitch written with it (and waited for).
const AFTER: usize = 15;
/// A hitch takes at least this many times the median frame.
const OVER_MEDIAN: f64 = 2.5;
/// The frames the median is taken over.
const MEDIAN_OF: usize = 120;

static US: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
static COUNT: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// Whether the recorder is on (`LARP_HITCHES`, on unless `0`).
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_HITCHES").map_or(true, |v| v.trim() != "0");
        tracing::info!(
            on,
            threshold_ms = threshold_ms(),
            "hitches: recorder (LARP_HITCHES=0 turns it off; LARP_HITCH_MS the least a hitch takes); windows in logs\\hitches.csv"
        );
        on
    })
}

fn threshold_ms() -> f64 {
    static MS: OnceLock<f64> = OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("LARP_HITCH_MS").ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| *v > 0.0).unwrap_or(50.0)
    })
}

/// Adds `us` microseconds of `kind` to the frame being made.
#[inline]
pub fn add(kind: Kind, us: u64) {
    US[kind as usize].fetch_add(us, Relaxed);
    COUNT[kind as usize].fetch_add(1, Relaxed);
}

/// Adds the time of `elapsed` of `kind`.
#[inline]
pub fn add_time(kind: Kind, elapsed: Duration) {
    add(kind, elapsed.as_micros() as u64);
}

/// Adds `elapsed` of `kind`, rounded to the nearest microsecond (for short
/// calls, which `add_time` would mostly count as 0).
#[inline]
pub fn add_short(kind: Kind, elapsed: Duration) {
    add(kind, (elapsed.as_nanos() as u64 + 500) / 1000);
}

thread_local! {
    /// Above 0 while this thread prepares a submission ([`submitting`]).
    static SUBMITTING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// While the value lives, this thread counts as the one submitting: the
/// kinds that have a "submitting thread" twin go to it.
#[must_use]
pub fn submitting() -> Submitting {
    SUBMITTING.with(|s| s.set(s.get() + 1));
    Submitting(())
}

/// What [`submitting`] returns.
pub struct Submitting(());

impl Drop for Submitting {
    fn drop(&mut self) {
        SUBMITTING.with(|s| s.set(s.get().saturating_sub(1)));
    }
}

/// `other`, or `submit` on the thread preparing a submission.
#[inline]
pub fn by_thread(other: Kind, submit: Kind) -> Kind {
    if SUBMITTING.with(|s| s.get()) > 0 { submit } else { other }
}

/// A span of `kind` until dropped.
#[must_use]
pub struct Timed(Kind, Instant);

impl Drop for Timed {
    fn drop(&mut self) {
        add_time(self.0, self.1.elapsed());
    }
}

/// Times `kind` until the value is dropped.
#[inline]
pub fn timed(kind: Kind) -> Timed {
    Timed(kind, Instant::now())
}

/// One frame: from the present before to its own.
#[derive(Clone, Copy)]
struct Frame {
    /// Its number since the start.
    number: u64,
    /// When it was presented, ms since the recorder's start.
    at_ms: f64,
    /// Its time since the present before, µs.
    took_us: u32,
    /// Its draws.
    draws: u32,
    /// The sums by kind, µs, and how many times each was added.
    us: [u32; KINDS],
    n: [u16; KINDS],
}

struct State {
    start: Instant,
    frames: VecDeque<Frame>,
    number: u64,
    drawn: u64,
    /// Hitches waiting for their frames after: (the hitch's number, its
    /// median, µs).
    pending: Vec<(u64, u32)>,
    /// This minute's hitches by cause, and since the start.
    minute: [u32; KINDS + 1],
    total: [u32; KINDS + 1],
    minute_longest_ms: f64,
    minute_started: Instant,
    csv: Option<std::fs::File>,
    csv_tried: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The cause index for time outside the layer's timed paths.
const UNTIMED: usize = KINDS;

/// Closes a frame at its present: `took` is its time since the present
/// before, `drawn` the draws made since the start. Called by the thread
/// that counts presents, once each.
pub(crate) fn frame(took: Duration, drawn: u64) {
    if !on() {
        return;
    }
    let mut us = [0u32; KINDS];
    let mut n = [0u16; KINDS];
    for i in 0..KINDS {
        us[i] = US[i].swap(0, Relaxed).min(u64::from(u32::MAX)) as u32;
        n[i] = COUNT[i].swap(0, Relaxed).min(u64::from(u16::MAX)) as u16;
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let s = guard.get_or_insert_with(|| State {
        start: now,
        frames: VecDeque::with_capacity(KEPT),
        number: 0,
        drawn,
        pending: Vec::new(),
        minute: [0; KINDS + 1],
        total: [0; KINDS + 1],
        minute_longest_ms: 0.0,
        minute_started: now,
        csv: None,
        csv_tried: false,
    });
    s.number += 1;
    let draws = drawn.saturating_sub(s.drawn).min(u64::from(u32::MAX)) as u32;
    s.drawn = drawn;
    let took_us = took.as_micros().min(u128::from(u32::MAX)) as u32;
    let median = median_us(&s.frames);
    if s.frames.len() == KEPT {
        s.frames.pop_front();
    }
    s.frames.push_back(Frame {
        number: s.number,
        at_ms: (now - s.start).as_secs_f64() * 1e3,
        took_us,
        draws,
        us,
        n,
    });
    // The performance panel marks every frame over the hitch rule with its cause.
    if let Some(median) = median
        && f64::from(took_us) > threshold_ms() * 1e3
        && f64::from(took_us) > OVER_MEDIAN * f64::from(median)
        && let Some(f) = s.frames.back()
    {
        crate::overlay::perf::hitch(cause(f, median).0);
    }
    // A hitch: over the threshold and well over the frames before. Not
    // while one is waiting for its frames after (it is in that window).
    if let Some(median) = median
        && f64::from(took_us) > threshold_ms() * 1e3
        && f64::from(took_us) > OVER_MEDIAN * f64::from(median)
        && s.pending.iter().all(|&(at, _)| s.number > at + AFTER as u64)
    {
        s.pending.push((s.number, median));
    }
    // Hitches whose frames after are in.
    let ready: Vec<(u64, u32)> = s.pending.iter().copied().filter(|&(at, _)| s.number >= at + AFTER as u64).collect();
    s.pending.retain(|&(at, _)| s.number < at + AFTER as u64);
    for (at, median) in ready {
        write_hitch(s, at, median);
    }
    if now - s.minute_started >= Duration::from_secs(60) {
        minute_line(s);
        s.minute_started = now;
    }
}

fn median_us(frames: &VecDeque<Frame>) -> Option<u32> {
    if frames.len() < 30 {
        return None;
    }
    let mut last: Vec<u32> = frames.iter().rev().take(MEDIAN_OF).map(|f| f.took_us).collect();
    let mid = last.len() / 2;
    Some(*last.select_nth_unstable(mid).1)
}

/// The cause of a frame's extra time: the kind with the largest sum, if it
/// explains a third of the time over the median; otherwise [`UNTIMED`].
fn cause(f: &Frame, median: u32) -> (usize, f64) {
    let extra = f64::from(f.took_us.saturating_sub(median)).max(1.0);
    let (i, &largest) = f.us.iter().enumerate().max_by_key(|(_, us)| **us).unwrap_or((0, &0));
    let share = f64::from(largest) / extra;
    if share >= 1.0 / 3.0 { (i, share) } else { (UNTIMED, share) }
}

fn write_hitch(s: &mut State, at: u64, median: u32) {
    let Some(f) = s.frames.iter().find(|f| f.number == at).copied() else {
        return;
    };
    let (c, _) = cause(&f, median);
    s.minute[c] += 1;
    s.total[c] += 1;
    let took_ms = f64::from(f.took_us) / 1e3;
    s.minute_longest_ms = s.minute_longest_ms.max(took_ms);
    let extra = f64::from(f.took_us.saturating_sub(median)).max(1.0);
    let mut parts: Vec<(usize, u32)> = f.us.iter().copied().enumerate().filter(|(_, us)| *us >= 500).collect();
    parts.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    let parts: Vec<String> = parts
        .iter()
        .map(|&(i, us)| {
            format!("{} {:.1} ms ({}x, {:.0}% of the extra)", NAMES[i], f64::from(us) / 1e3, f.n[i], f64::from(us) * 100.0 / extra)
        })
        .collect();
    // The frames before: how many were slow too, and their sums' averages.
    let before: Vec<&Frame> = s.frames.iter().filter(|g| g.number < at && g.number + BEFORE as u64 >= at).collect();
    let slow_before = before.iter().filter(|g| f64::from(g.took_us) > 1.5 * f64::from(median)).count();
    let cause_name = if c == UNTIMED { "not in the layer's timed paths (the title's own threads, the driver or Windows)" } else { NAMES[c] };
    tracing::info!(
        target: "larp_gpu::hitches",
        "hitch: frame {} took {:.1} ms (median {:.1}, {} draws); cause: {}; in it: {}; slow frames in the second before: {}",
        f.number,
        took_ms,
        f64::from(median) / 1e3,
        f.draws,
        cause_name,
        if parts.is_empty() { "nothing over 0.5 ms".to_string() } else { parts.join(", ") },
        slow_before,
    );
    // The window as CSV rows.
    if !s.csv_tried {
        s.csv_tried = true;
        let dir = if std::path::Path::new("logs").is_dir() { std::path::PathBuf::from("logs") } else { std::path::PathBuf::from(".") };
        let path = dir.join("hitches.csv");
        let header = format!("hitch,frame,offset,at_ms,took_ms,draws,{}", COLUMNS.join(","));
        // A file of an older build has other columns: set aside, not appended to.
        if let Ok(old) = std::fs::read_to_string(&path).map(|t| t.lines().next().unwrap_or_default().to_owned())
            && old != header
        {
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let _ = std::fs::rename(&path, dir.join(format!("hitches-older-columns-{secs}.csv")));
        }
        let new = !path.exists();
        match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            Ok(mut file) => {
                if new {
                    let _ = writeln!(file, "{header}");
                }
                s.csv = Some(file);
            }
            Err(e) => tracing::warn!(target: "larp_gpu::hitches", "hitches: could not open {}: {e}", path.display()),
        }
    }
    if let Some(file) = s.csv.as_mut() {
        let mut out = String::new();
        for g in s.frames.iter().filter(|g| g.number + BEFORE as u64 >= at && g.number <= at + AFTER as u64) {
            use std::fmt::Write as _;
            let _ = write!(
                out,
                "{},{},{},{:.1},{:.2},{}",
                at,
                g.number,
                g.number as i64 - at as i64,
                g.at_ms,
                f64::from(g.took_us) / 1e3,
                g.draws
            );
            for us in g.us {
                let _ = write!(out, ",{:.2}", f64::from(us) / 1e3);
            }
            out.push('\n');
        }
        let _ = file.write_all(out.as_bytes());
    }
}

fn minute_line(s: &mut State) {
    let count = |a: &[u32; KINDS + 1]| -> String {
        let mut parts: Vec<(usize, u32)> = a.iter().copied().enumerate().filter(|(_, n)| *n > 0).collect();
        parts.sort_unstable_by(|x, y| y.1.cmp(&x.1));
        if parts.is_empty() {
            return "none".into();
        }
        parts
            .iter()
            .map(|&(i, n)| format!("{} {n}", if i == UNTIMED { "untimed" } else { NAMES[i] }))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let n: u32 = s.minute.iter().sum();
    let total: u32 = s.total.iter().sum();
    tracing::info!(
        target: "larp_gpu::hitches",
        "hitches in the last minute: {n} (longest {:.0} ms) by cause: {}; since the start {total}: {}",
        s.minute_longest_ms,
        count(&s.minute),
        count(&s.total),
    );
    s.minute = [0; KINDS + 1];
    s.minute_longest_ms = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_of(took_us: u32, us: [u32; KINDS]) -> Frame {
        Frame { number: 1, at_ms: 0.0, took_us, draws: 0, us, n: [0; KINDS] }
    }

    #[test]
    fn the_largest_sum_is_the_cause_when_it_explains_a_third() {
        let mut us = [0; KINDS];
        us[Kind::HeapMade as usize] = 60_000;
        assert_eq!(cause(&frame_of(100_000, us), 20_000).0, Kind::HeapMade as usize);
        us[Kind::HeapMade as usize] = 10_000;
        assert_eq!(cause(&frame_of(100_000, us), 20_000).0, UNTIMED);
    }

    #[test]
    fn the_median_needs_thirty_frames() {
        let mut frames = VecDeque::new();
        for i in 0..29 {
            frames.push_back(frame_of(16_000 + i, [0; KINDS]));
        }
        assert!(median_us(&frames).is_none());
        frames.push_back(frame_of(16_000, [0; KINDS]));
        assert!(median_us(&frames).is_some());
    }
}
