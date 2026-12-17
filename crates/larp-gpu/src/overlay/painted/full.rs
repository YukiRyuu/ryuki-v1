//! The full performance panel (F9's second size), painted in the build's colour: what we measure
//! when we look at a run, on one card, so that a screenshot of it says how the game ran and on
//! what.
//!
//! - The head: the title's frames a second (the real ones), the frame time, and what frame
//!   generation shows; under it whether the card is the limit (its busy share).
//! - A graph of the last five seconds by time: each frame as wide as it lasted and as high, so a
//!   hitch shows as long as it was felt. Slow frames (half again the median) in amber, hitches
//!   (`crate::hitches`' rule) in their cause's colour; lines at 60 and 30 frames a second.
//! - The last minute's lows (the frames the slowest hundredth and thousandth are over, as rates),
//!   its longest frame and its hitches.
//! - A frame of the last second: draws and draws dropped, the processor's preparing and its wait
//!   for the card, title memory copied up and back.
//! - Stutter sources since the start: pipelines ready and being made, those made in play (each a
//!   draw that waited: a first session's stutters), the longest, pipelines the driver refused, and
//!   the hitches by cause.
//! - Memory: the card's in use by the layer's pools (a bar, with the layer's target and the
//!   budget), the four largest pools, the process's commit and what Windows can still commit.
//! - The card and its driver, the render and output sizes and the upscaler, the build and the
//!   session's time.

use super::super::panels;
use super::canvas::{Align, Canvas, FIGURES};
use super::paint::{
    ACCENT, CAUSES, Cause, Frames, NO_CAUSE, O_BAD, O_DIM, O_LABEL, O_WARN, O_WHITE, Snapshot,
    cause_of,
};
use super::small::scale;
use crate::hostmem::{Place, Pool};
use crate::overlay::perf::Second;

/// The panel's width, in reference units ([`scale`]).
const W: f32 = 292.0;
/// Room at the sides.
const PAD: f32 = 12.0;
/// The graph's span, ms.
const GRAPH_MS: f32 = 5000.0;
/// The lows have figures from this many frames of the last minute on.
const LOWS_LEAST: usize = 100;
/// `crate::hitches`' rule, for frames it did not see (`LARP_HITCHES=0`): over this and this many
/// times the median.
const HITCH_MS: f32 = 50.0;
const OVER_MEDIAN: f32 = 2.5;
/// A slow frame: this many times the median.
const SLOW: f32 = 1.5;
/// Commit Windows can still give under which the row warns, and is red (the layer stops keeping
/// pipelines below 4 GiB).
const COMMIT_WARN: u64 = 8 << 30;
const COMMIT_LOW: u64 = 4 << 30;

/// What the painting thread adds to the frame thread's figures: counts kept elsewhere and the
/// system's queries, made there and not on the present's path.
pub(super) struct Gathered {
    pub(super) second: Option<Second>,
    /// Pipelines made and loaded, being made, queued.
    pub(super) pipelines: [u64; 4],
    /// Made in play: how many, the driver's ms for them, the longest ms.
    pub(super) in_play: (u64, f64, f64),
    pub(super) refused: u64,
    /// The card's memory: in use, the layer's target, the budget; then by pools, largest first.
    pub(super) vram: Option<[u64; 3]>,
    pub(super) pools: Vec<(&'static str, u64, [u8; 3])>,
    /// The PC's memory shared with the card: in use, budget.
    pub(super) shared: Option<[u64; 2]>,
    /// The process's commit, and what Windows can still commit.
    pub(super) commit: u64,
    pub(super) free_commit: Option<u64>,
    pub(super) adapter: Option<(String, String)>,
    pub(super) upscaler: Option<(&'static str, [u32; 2], [u32; 2])>,
    pub(super) output: (u32, u32),
    pub(super) build: String,
}

impl Gathered {
    pub(super) fn now(output: (u32, u32)) -> Gathered {
        let host = crate::host::host();
        let groups = host.and_then(|h| h.video_memory_groups());
        let (vram, pools, shared) = match groups {
            Some(g) => {
                let target = crate::cardmem::figures().map_or(g[0][0], |f| f.target());
                let shared = (g[1][1] >= 1 << 29).then_some([g[1][1], g[1][0]]);
                (Some([g[0][1], target, g[0][0]]), pools(g[0][1]), shared)
            }
            None => (None, Vec::new(), None),
        };
        Gathered {
            second: crate::overlay::perf::last_second(),
            pipelines: crate::pipeline::host_counts(),
            in_play: crate::pipeline::in_play(),
            refused: crate::pipeline::REFUSED.load(std::sync::atomic::Ordering::Relaxed),
            vram,
            pools,
            shared,
            commit: crate::host::private_bytes(),
            free_commit: free_commit(),
            adapter: host.and_then(|h| h.adapter_text()),
            upscaler: crate::overlay::perf::upscaler(),
            output,
            build: build(),
        }
    }
}

/// The card's memory by the layer's pools, largest first, with the heaps' free room and what no
/// pool names (of `used`).
fn pools(used: u64) -> Vec<(&'static str, u64, [u8; 3])> {
    let a = crate::hostmem::now();
    let mut parts: Vec<(&'static str, u64, [u8; 3])> = a
        .largest(Place::Card)
        .into_iter()
        .map(|(p, bytes)| (short(p), bytes, colour(p)))
        .collect();
    if a.free[Place::Card as usize] > 0 {
        parts.push(("heaps free", a.free[Place::Card as usize], [112, 132, 162]));
    }
    let unnamed = used.saturating_sub(a.total(Place::Card));
    if unnamed > 0 {
        parts.push(("no pool", unnamed, [84, 92, 110]));
    }
    parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
    parts
}

/// A pool's name, short enough for half the panel's width with its size.
fn short(pool: Pool) -> &'static str {
    match pool {
        Pool::Streamed => "streamed",
        Pool::Textures => "textures",
        Pool::Copies => "title copies",
        Pool::FedHeap => "fed heap",
        Pool::Geometry => "geometry",
        Pool::RayTracing => "ray tracing",
        Pool::Bind => "bind tables",
        Pool::FrameGen => "frame gen",
        Pool::Sharpen => "sharpening",
        Pool::Upload => "uploads",
        Pool::ReadBack => "read-backs",
        Pool::Diagnostics => "diagnostics",
        Pool::AliasPool => "alias pool",
    }
}

/// A pool's colour, distinct from the others' on the panel's dark ground.
fn colour(pool: Pool) -> [u8; 3] {
    match pool {
        Pool::Streamed => [86, 156, 255],
        Pool::Textures => [255, 146, 72],
        Pool::Copies => ACCENT,
        Pool::FedHeap => [236, 206, 76],
        Pool::Geometry => [184, 124, 255],
        Pool::RayTracing => [255, 98, 124],
        Pool::Bind => [80, 214, 214],
        Pool::FrameGen => [244, 124, 206],
        Pool::Sharpen => [140, 232, 176],
        Pool::Upload => [168, 196, 92],
        Pool::ReadBack => [204, 164, 126],
        Pool::Diagnostics => [164, 164, 196],
        Pool::AliasPool => [226, 232, 120],
    }
}

/// What Windows can still commit (the commit limit less what is committed), bytes.
fn free_commit() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a plain structure of numbers; its length set, then a plain query into it.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: as above.
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.ullAvailPageFile)
}

/// The build's name (`LARP_BUILD_NAME`, the launcher's) and the day the executable was made.
fn build() -> String {
    static TEXT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TEXT.get_or_init(|| {
        let name = std::env::var("LARP_BUILD_NAME")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| format!("larp {}", env!("CARGO_PKG_VERSION")));
        let made = std::env::current_exe()
            .and_then(std::fs::metadata)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        match made {
            // (The day where the PC is, not in UTC: a build made after midnight is that day's.)
            Some(d) => format!(
                "{name} · built {}",
                day((d.as_secs() as i64 + local_offset_secs()).max(0) as u64 / 86_400)
            ),
            None => name,
        }
    })
    .clone()
}

/// How far the PC's clock is ahead of UTC, seconds (now: daylight saving as it stands today).
fn local_offset_secs() -> i64 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let secs = |t: &SYSTEMTIME| {
        days_from_civil(i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay)) * 86_400
            + i64::from(t.wHour) * 3600
            + i64::from(t.wMinute) * 60
            + i64::from(t.wSecond)
    };
    // SAFETY: plain queries into structures of ours.
    let (mut local, mut utc): (SYSTEMTIME, SYSTEMTIME) =
        unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    // SAFETY: as above.
    unsafe {
        GetLocalTime(&mut local);
        GetSystemTime(&mut utc);
    }
    // (Rounded to the quarter hour: the two readings are a moment apart.)
    ((secs(&local) - secs(&utc)) as f64 / 900.0).round() as i64 * 900
}

/// Days from 1970-01-01 to a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A day counted from 1970-01-01 as "18 Dec 2026" (the civil calendar, proleptic Gregorian).
fn day(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

/// Draws in reference units on a canvas scaled by `k`.
struct Pen {
    c: Canvas,
    k: f32,
}

impl Pen {
    /// `t` with its middle at `mid`; returns its width as seen (without the mask's room).
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        x: f32,
        mid: f32,
        size: f32,
        weight: i32,
        color: [u8; 3],
        align: Align,
        t: &str,
    ) -> f32 {
        if t.is_empty() {
            return 0.0;
        }
        // (As the small panel: figures are drawn larger than asked and sit a little lower.)
        let (drawn, lift) = if weight >= 600 {
            (if size <= 18.0 { size * FIGURES } else { size }, 1.2)
        } else {
            (size, 0.0)
        };
        let top = mid - lift - drawn * 0.62;
        let k = self.k;
        let w = self
            .c
            .text(x * k, top * k, size * k, weight, color, 1.0, align, t);
        ((w - 4.0) / k).max(0.0)
    }

    /// The width `t` would take, as [`Pen::text`] gives it.
    fn measure(&mut self, size: f32, weight: i32, t: &str) -> f32 {
        self.c.measure(size * self.k, weight, t) / self.k
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 3], alpha: f32) {
        let k = self.k;
        self.c.fill(x * k, y * k, w * k, h * k, color, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 3], alpha: f32) {
        let k = self.k;
        self.c
            .round_fill(x * k, y * k, w * k, h * k, r * k, color, alpha);
    }

    /// A section's title: a mark in the accent, the title, a hairline to the right edge.
    fn section(&mut self, y: f32, title: &str) -> f32 {
        self.rect(PAD, y + 2.0, 2.5, 9.0, ACCENT, 1.0);
        let w = self.text(PAD + 6.0, y + 6.5, 9.5, 600, ACCENT, Align::Left, title);
        let from = PAD + 6.0 + w + 6.0;
        self.rect(from, y + 6.5, (W - PAD - from).max(0.0), 0.6, O_LABEL, 0.22);
        y + 16.0
    }

    /// A label and its value in one of the two columns (0 left, 1 right) of a row whose middle is
    /// `mid`.
    fn pair(&mut self, column: u8, mid: f32, label: &str, value: &str, color: [u8; 3]) {
        let (x0, x1) = if column == 0 {
            (PAD, W / 2.0 - 7.0)
        } else {
            (W / 2.0 + 7.0, W - PAD)
        };
        self.text(x0, mid, 10.0, 400, O_LABEL, Align::Left, label);
        self.text(x1, mid, 12.0, 600, color, Align::Right, value);
    }
}

/// The frame time as a rate.
fn rate(ms: f32) -> String {
    if ms > 0.0 {
        format!("{:.0}", 1000.0 / ms)
    } else {
        "--".into()
    }
}

/// A count with thousands set apart: 88,412.
fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

/// The median of `times`.
fn median(times: &[f32]) -> f32 {
    if times.is_empty() {
        return 0.0;
    }
    let mut t = times.to_vec();
    let mid = t.len() / 2;
    *t.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// How a frame is marked on the graph.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    Plain,
    Slow,
    Hitch(u8),
}

/// The frame's mark against `median`, with `crate::hitches`' cause where it named one.
fn mark(ms: f32, cause: u8, median: f32) -> Mark {
    if cause != NO_CAUSE {
        Mark::Hitch(cause_of(cause) as u8)
    } else if median > 0.0 && ms > HITCH_MS && ms > OVER_MEDIAN * median {
        Mark::Hitch(Cause::Other as u8)
    } else if median > 0.0 && ms > SLOW * median {
        Mark::Slow
    } else {
        Mark::Plain
    }
}

/// The full panel for a screen `top.height` high.
pub(super) fn paint(top: &Snapshot, frames: &Frames, g: &Gathered) -> Canvas {
    let k = scale(top.height) * panels::scale();
    // Drawn on a tall picture, then cut to what it took.
    let mut canvas = Canvas::new((W * k).ceil() as u32, (640.0 * k).ceil() as u32);
    canvas.k = k;
    let mut p = Pen { c: canvas, k };
    p.rect(0.0, 0.0, W, 2.5, ACCENT, 1.0);
    let mut y = 8.0;

    // The head.
    let fps = if top.fps > 0.0 {
        format!("{:.0}", top.fps)
    } else {
        "--".into()
    };
    let wf = p.text(PAD, y + 17.0, 30.0, 600, O_WHITE, Align::Left, &fps);
    p.text(
        PAD + wf + 4.0,
        y + 22.0,
        10.0,
        400,
        O_LABEL,
        Align::Left,
        "FPS",
    );
    let ms = if top.frame_ms > 0.0 {
        format!("{:.1} ms", top.frame_ms)
    } else {
        "-- ms".into()
    };
    p.text(W - PAD, y + 9.0, 14.0, 600, O_WHITE, Align::Right, &ms);
    let (shown_each, generator) = (top.generation.0, frames_generator());
    if shown_each > 1 {
        let mut x = W - PAD;
        x -= p.text(x, y + 26.0, 10.0, 400, O_LABEL, Align::Right, "shown") + 4.0;
        x -= p.text(
            x,
            y + 26.0,
            13.0,
            600,
            ACCENT,
            Align::Right,
            &format!("{:.0}", top.screen_fps),
        ) + 5.0;
        p.text(
            x,
            y + 26.0,
            10.0,
            400,
            O_LABEL,
            Align::Right,
            &format!("{generator} FG"),
        );
    } else {
        p.text(
            W - PAD,
            y + 26.0,
            10.0,
            400,
            O_DIM,
            Align::Right,
            "no frame generation",
        );
    }
    y += 38.0;

    // Whether the card is the limit.
    let second = g.second;
    match second.and_then(|s| s.busy) {
        Some(busy) => {
            let (chip, fill, ink) = if busy >= 90.0 {
                (Some("CARD-BOUND"), ACCENT, [8, 30, 24])
            } else if busy < 75.0 {
                (Some("CARD WAITING"), O_WARN, [40, 26, 4])
            } else {
                (None, ACCENT, O_WHITE)
            };
            let mut x = PAD;
            if let Some(chip) = chip {
                let w = p.measure(9.5, 600, chip);
                p.round(PAD, y, w + 10.0, 13.0, 3.0, fill, 1.0);
                p.text(PAD + 5.0, y + 6.5, 9.5, 600, ink, Align::Left, chip);
                x += w + 16.0;
            }
            p.text(
                x,
                y + 6.5,
                10.0,
                400,
                O_LABEL,
                Align::Left,
                &format!("card {busy:.0}% busy"),
            );
        }
        None => {
            p.text(
                PAD,
                y + 6.5,
                10.0,
                400,
                O_DIM,
                Align::Left,
                "card busy: not known yet",
            );
        }
    }
    y += 18.0;

    // The graph.
    let (gx, gy, gw, gh) = (PAD, y, W - 2.0 * PAD, 48.0);
    p.round(gx, gy, gw, gh, 3.0, [0, 0, 0], 0.30);
    let minute: Vec<f32> = frames.minute.iter().map(|f| f.0).collect();
    let recent_median = median(&minute[minute.len().saturating_sub(120)..]);
    // The last five seconds, newest at the right: each pixel column's longest frame and worst mark.
    let columns = (gw * k).floor().max(1.0) as usize;
    let mut cols: Vec<(f32, Mark)> = vec![(0.0, Mark::Plain); columns];
    let mut t = 0.0f32;
    for &(ms, cause) in frames.minute.iter().rev() {
        if t >= GRAPH_MS {
            break;
        }
        let m = mark(ms, cause, recent_median);
        let (a, b) = (t, (t + ms).min(GRAPH_MS));
        t += ms;
        let c0 =
            (((1.0 - b / GRAPH_MS) * columns as f32).floor().max(0.0) as usize).min(columns - 1);
        let c1 = (((1.0 - a / GRAPH_MS) * columns as f32).ceil() as usize).clamp(c0 + 1, columns);
        for col in &mut cols[c0..c1] {
            col.0 = col.0.max(ms);
            col.1 = col.1.max(m);
        }
    }
    // The scale keeps the usual frames readable: hitches past its top are cut (and marked).
    let top_ms = (2.5 * recent_median).clamp(40.0, 100.0);
    let base = (gy + gh) * k;
    let gh_px = (gh - 2.0) * k;
    for (i, &(ms, m)) in cols.iter().enumerate() {
        if ms <= 0.0 {
            continue;
        }
        let x = gx * k + i as f32;
        let h = (ms / top_ms).min(1.0) * gh_px;
        let colour = match m {
            Mark::Plain => ACCENT,
            Mark::Slow => O_WARN,
            Mark::Hitch(c) => CAUSES[usize::from(c)].1,
        };
        let body = if matches!(m, Mark::Hitch(_)) {
            0.85
        } else {
            0.32
        };
        p.c.fill(x, base - h, 1.0, h, colour, body);
        p.c.fill(x, base - h, 1.0, (1.4 * k).min(h.max(1.0)), colour, 1.0);
        if ms > top_ms {
            // Past the top: a light cap.
            p.c.fill(x, base - gh_px - k, 1.0, 1.6 * k, O_WHITE, 0.9);
        }
    }
    for (ms, label) in [(1000.0 / 60.0, "60"), (1000.0 / 30.0, "30")] {
        if ms < top_ms {
            let ly = gy + gh - ms / top_ms * (gh - 2.0);
            p.rect(gx, ly, gw, 0.5, O_LABEL, 0.30);
            p.text(
                gx + gw - 2.0,
                ly + 4.5,
                7.5,
                400,
                O_DIM,
                Align::Right,
                label,
            );
        }
    }
    p.text(gx + 4.0, gy + 6.0, 7.5, 400, O_DIM, Align::Left, "last 5 s");
    y += gh + 5.0;

    // The last minute's lows and hitches.
    let counted = minute.len() >= LOWS_LEAST;
    let mut sorted = minute.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |q: f32| sorted[((sorted.len() as f32 * q) as usize).min(sorted.len() - 1)];
    let minute_median = if sorted.is_empty() {
        0.0
    } else {
        sorted[sorted.len() / 2]
    };
    let minute_hitches = frames
        .minute
        .iter()
        .filter(|&&(ms, c)| matches!(mark(ms, c, minute_median), Mark::Hitch(_)))
        .count();
    let tiles: [(&str, String, &str, [u8; 3]); 4] = [
        (
            "1% LOW",
            if counted { rate(at(0.99)) } else { "--".into() },
            "fps",
            O_WHITE,
        ),
        (
            "0.1% LOW",
            if counted {
                rate(at(0.999))
            } else {
                "--".into()
            },
            "fps",
            O_WHITE,
        ),
        (
            "WORST",
            if counted {
                format!("{:.0}", sorted[sorted.len() - 1])
            } else {
                "--".into()
            },
            "ms",
            O_WHITE,
        ),
        (
            "HITCHES",
            format!("{minute_hitches}"),
            "/min",
            if minute_hitches > 0 { O_WARN } else { ACCENT },
        ),
    ];
    let tw = (W - 2.0 * PAD - 3.0 * 4.0) / 4.0;
    for (i, (label, value, unit, colour)) in tiles.iter().enumerate() {
        let tx = PAD + i as f32 * (tw + 4.0);
        p.round(tx, y, tw, 31.0, 3.0, O_WHITE, 0.06);
        p.text(tx + 5.0, y + 7.0, 7.5, 400, O_LABEL, Align::Left, label);
        let vw = p.text(tx + 5.0, y + 21.0, 15.0, 600, *colour, Align::Left, value);
        p.text(
            tx + 5.0 + vw + 2.5,
            y + 23.0,
            8.0,
            400,
            O_DIM,
            Align::Left,
            unit,
        );
    }
    y += 31.0 + 9.0;

    // A frame of the last second.
    y = p.section(y, "PER FRAME, LAST SECOND");
    let fig = |v: Option<String>| v.unwrap_or_else(|| "--".into());
    let s = second;
    p.pair(
        0,
        y + 6.0,
        "Draws",
        &fig(s.map(|s| count(s.draws.round() as u64))),
        O_WHITE,
    );
    p.pair(
        1,
        y + 6.0,
        "Dropped",
        &fig(s.map(|s| format!("{:.0}", s.dropped))),
        O_WHITE,
    );
    y += 15.0;
    p.pair(
        0,
        y + 6.0,
        "CPU preparing",
        &fig(s.map(|s| format!("{:.1} ms", s.prepare_ms))),
        O_WHITE,
    );
    p.pair(
        1,
        y + 6.0,
        "Waiting for card",
        &fig(s.map(|s| format!("{:.1} ms", s.wait_ms))),
        O_WHITE,
    );
    y += 15.0;
    p.pair(
        0,
        y + 6.0,
        "Copied up",
        &fig(s.map(|s| format!("{:.1} MB", s.copy_mb))),
        O_WHITE,
    );
    p.pair(
        1,
        y + 6.0,
        "Copied back",
        &fig(s.map(|s| format!("{:.1} MB", s.back_mb))),
        O_WHITE,
    );
    y += 15.0 + 7.0;

    // Stutter sources since the start.
    y = p.section(y, "STUTTER SOURCES, SESSION");
    let [made, loaded, making, waiting] = g.pipelines;
    p.pair(0, y + 6.0, "Pipelines", &count(made + loaded), O_WHITE);
    let queued = waiting.saturating_sub(making);
    let compiling = if waiting > 0 {
        format!("{making} +{queued}")
    } else {
        "0".into()
    };
    p.pair(
        1,
        y + 6.0,
        "Compiling",
        &compiling,
        if waiting > 0 { O_WARN } else { O_WHITE },
    );
    y += 15.0;
    let (n, total_ms, longest_ms) = g.in_play;
    let in_play = if n > 0 {
        format!("{} · {:.1} s", count(n), total_ms / 1000.0)
    } else {
        "0".into()
    };
    p.pair(
        0,
        y + 6.0,
        "Made in play",
        &in_play,
        if n > 0 { O_WARN } else { O_WHITE },
    );
    p.pair(
        1,
        y + 6.0,
        "Longest",
        &if n > 0 {
            format!("{longest_ms:.0} ms")
        } else {
            "--".into()
        },
        O_WHITE,
    );
    y += 15.0;
    p.pair(
        0,
        y + 6.0,
        "Refused",
        &count(g.refused),
        if g.refused > 0 { O_BAD } else { O_WHITE },
    );
    let hitches: u32 = frames.hitches.iter().sum();
    p.pair(
        1,
        y + 6.0,
        "Hitches",
        &count(u64::from(hitches)),
        if hitches > 0 { O_WARN } else { O_WHITE },
    );
    y += 15.0;
    // The hitches by cause, as chips of their colours.
    if hitches > 0 {
        let mut x = PAD;
        for (i, &n) in frames.hitches.iter().enumerate() {
            if n == 0 {
                continue;
            }
            let (name, c) = CAUSES[i];
            let figure = n.to_string();
            // (A chip that would pass the edge starts the next line.)
            let wide = 10.0 + p.measure(9.0, 400, name) + 3.0 + p.measure(11.0, 600, &figure);
            if x > PAD && x + wide > W - PAD {
                x = PAD;
                y += 13.0;
            }
            p.round(x, y + 2.5, 7.0, 7.0, 1.5, c, 1.0);
            x += 10.0;
            x += p.text(x, y + 6.0, 9.0, 400, O_LABEL, Align::Left, name) + 3.0;
            x += p.text(x, y + 6.0, 11.0, 600, O_WHITE, Align::Left, &figure) + 9.0;
        }
    } else {
        p.text(
            PAD,
            y + 6.0,
            9.0,
            400,
            O_DIM,
            Align::Left,
            "no hitches so far",
        );
    }
    y += 15.0 + 7.0;

    // Memory.
    y = p.section(y, "MEMORY");
    if let Some([used, target, budget]) = g.vram {
        let lw = p.text(PAD, y + 6.0, 10.0, 400, O_LABEL, Align::Left, "VRAM");
        p.round(PAD + lw + 7.0, y + 4.5, 1.6, 4.5, 0.5, ACCENT, 1.0);
        p.text(
            PAD + lw + 11.0,
            y + 6.0,
            9.0,
            400,
            O_DIM,
            Align::Left,
            &format!("target {:.1}", gb(target)),
        );
        let over = used > budget;
        let mut x = W - PAD;
        x -= p.text(
            x,
            y + 6.0,
            9.0,
            400,
            O_DIM,
            Align::Right,
            &format!("of {:.1} GB", gb(budget)),
        ) + 4.0;
        p.text(
            x,
            y + 6.0,
            12.0,
            600,
            if over { O_BAD } else { O_WHITE },
            Align::Right,
            &format!("{:.1}", gb(used)),
        );
        y += 14.0;
        // The bar: the pools stacked on a track as long as the budget (or the use, if more), a mark
        // in the accent at the layer's target.
        let scale = budget.max(used).max(1) as f32;
        let (bx, bw) = (PAD, W - 2.0 * PAD);
        p.round(bx, y, bw, 6.0, 2.0, O_WHITE, 0.10);
        let mut x = bx;
        for &(_, bytes, c) in &g.pools {
            let w = bytes as f32 / scale * bw;
            p.rect(x, y, w.min(bx + bw - x), 6.0, c, 1.0);
            x += w;
        }
        let tx = bx + (target as f32 / scale).min(1.0) * bw;
        p.rect(
            (tx - 0.6).min(bx + bw - 1.2),
            y - 2.0,
            1.2,
            10.0,
            ACCENT,
            1.0,
        );
        y += 10.0;
        // The four largest, two to a row.
        for (i, &(name, bytes, c)) in g.pools.iter().take(4).enumerate() {
            let (x0, x1) = if i % 2 == 0 {
                (PAD, W / 2.0 - 7.0)
            } else {
                (W / 2.0 + 7.0, W - PAD)
            };
            let mid = y + 6.0 + (i / 2) as f32 * 13.0;
            p.round(x0, mid - 3.5, 7.0, 7.0, 1.5, c, 1.0);
            p.text(x0 + 10.0, mid, 9.0, 400, O_LABEL, Align::Left, name);
            p.text(
                x1,
                mid,
                10.5,
                600,
                O_WHITE,
                Align::Right,
                &format!("{:.2} GB", gb(bytes)),
            );
        }
        y += 13.0 * g.pools.len().min(4).div_ceil(2) as f32 + 2.0;
    } else {
        p.text(
            PAD,
            y + 6.0,
            10.0,
            400,
            O_DIM,
            Align::Left,
            "VRAM: not known",
        );
        y += 15.0;
    }
    p.pair(
        0,
        y + 6.0,
        "Commit",
        &format!("{:.1} GB", gb(g.commit)),
        O_WHITE,
    );
    match g.free_commit {
        Some(free) => {
            let c = if free < COMMIT_LOW {
                O_BAD
            } else if free < COMMIT_WARN {
                O_WARN
            } else {
                O_WHITE
            };
            p.pair(1, y + 6.0, "Free commit", &format!("{:.1} GB", gb(free)), c);
        }
        None => p.pair(1, y + 6.0, "Free commit", "--", O_WHITE),
    }
    y += 15.0;
    if let Some([used, budget]) = g.shared {
        p.pair(
            0,
            y + 6.0,
            "Shared",
            &format!("{:.1} / {:.1} GB", gb(used), gb(budget)),
            O_WHITE,
        );
        y += 15.0;
    }
    y += 5.0;

    // What it ran on.
    p.rect(PAD, y, W - 2.0 * PAD, 0.6, O_LABEL, 0.22);
    y += 9.0;
    let card = match &g.adapter {
        Some((name, driver)) if !driver.is_empty() => format!("{name} · driver {driver}"),
        Some((name, _)) => name.clone(),
        None => "card not known".into(),
    };
    let sizes = match g.upscaler {
        Some((name, r, o)) if r == o => format!("{}×{} native · {name}", o[0], o[1]),
        Some((name, r, o)) => format!(
            "render {}×{} · output {}×{} · {name}",
            r[0], r[1], o[0], o[1]
        ),
        None => format!("output {}×{} · no upscaler seen", g.output.0, g.output.1),
    };
    let secs = frames.session_secs;
    let session = format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
    for line in [card, sizes, format!("{} · {session}", g.build)] {
        p.text(PAD, y, 8.5, 400, O_DIM, Align::Left, &line);
        y += 11.5;
    }
    y += 2.0;

    // Cut to what it took.
    let c = p.c;
    let h = ((y * k).ceil() as u32).min(c.h);
    let mut out = Canvas::new(c.w, h);
    out.k = k;
    out.px.copy_from_slice(&c.px[..(c.w * h * 4) as usize]);
    out
}

/// The frame generator's name, as the panel shows it.
fn frames_generator() -> &'static str {
    match crate::overlay::perf::generation() {
        (n, name, _, _) if n > 1 && !name.is_empty() => name,
        _ => "",
    }
}
