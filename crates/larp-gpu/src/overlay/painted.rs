//! The performance panels, painted: the frame thread only records frame times ([`frame`]); a
//! thread of its own paints the panel of the size shown (GDI, Windows' own fonts) into a picture
//! the overlay blends over the output: the small one twice a second ([`small`]), the full one four
//! times ([`full`]). The drawing is the author's own, ported from his panels for VIctory and
//! Darner (`painted/*`); the full panel is the build's own (2026-12-18).

mod canvas;
mod full;
mod paint;
mod small;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use paint::{Frames, NO_CAUSE, Snapshot};

use super::perf::Size;

/// How often each size is painted anew.
const EVERY_SMALL: Duration = Duration::from_millis(500);
const EVERY_FULL: Duration = Duration::from_millis(250);
/// What the lows are of.
const MINUTE_MS: f64 = 60_000.0;
/// After the panel opens, frames are not counted for this long (the first frames after a load or
/// a switch are not the game's usual ones).
const WARM_MS: f64 = 2000.0;
/// The shortest while a rate is figured over.
const MIN_RATE_MS: f64 = 100.0;
/// The fewest frames of the last minute for a 1 % low to be shown (fewer, it is the worst frame, not
/// a low).
const LOWS_LEAST: usize = 100;

/// The output's size the panel was last asked for, as `width << 32 | height` (0: not yet).
static OUTPUT: AtomicU64 = AtomicU64::new(0);

/// The frames recorded while a panel shows (either size: going from one to the other keeps them).
struct Recorder {
    start: Instant,
    /// The last minute's counted frames: when each ended (ms since `start`), its time, and the
    /// kind `crate::hitches` named as its cause if it was a hitch ([`NO_CAUSE`] if not).
    minute: VecDeque<(f64, f32, u8)>,
    /// The hitches so far (while a panel showed) by the panel's grouping of their causes.
    hitches: [u32; paint::CAUSES.len()],
    /// The presents' count and the time at the last paint, and the title's frames since.
    counts: (u64, f64, u32),
    last_paint: f64,
    /// When the last frame was noted.
    last_frame: Option<Instant>,
    to_paint: Sender<Job>,
}

/// What the painting thread is given.
enum Job {
    Small(Snapshot),
    Full(Snapshot, Frames),
}

static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

/// One of the title's frames reached the host's present, while a panel of `size` shows; `cause`,
/// the kind `crate::hitches` named if it found the frame a hitch.
pub(super) fn frame(presents: u64, size: Size, cause: Option<u8>) {
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    // The size is read again under the lock that hiding the panel takes: a present that read it
    // before F9 turned the panel off must not make a record (and a thread) anew.
    if super::perf::size() != size || size == Size::Off {
        return;
    }
    let r = held.get_or_insert_with(|| Recorder {
        start: Instant::now(),
        minute: VecDeque::new(),
        hitches: [0; paint::CAUSES.len()],
        counts: (presents, 0.0, 0),
        last_paint: -1e9,
        last_frame: None,
        to_paint: painter(),
    });
    let at = Instant::now();
    let now = at.duration_since(r.start).as_secs_f64() * 1000.0;
    // (The time since the last frame: none at the first.)
    let ms = r
        .last_frame
        .replace(at)
        .map_or(0.0, |last| at.duration_since(last).as_secs_f32() * 1000.0);
    r.counts.2 += 1;
    if ms > 0.0 && now >= WARM_MS {
        let cause = cause.unwrap_or(NO_CAUSE);
        if cause != NO_CAUSE {
            r.hitches[paint::cause_of(cause) as usize] += 1;
        }
        r.minute.push_back((now, ms, cause));
        while r.minute.front().is_some_and(|f| now - f.0 > MINUTE_MS) {
            r.minute.pop_front();
        }
    }
    let every = if size == Size::Small { EVERY_SMALL } else { EVERY_FULL };
    // (Not at the first frames: a rate over a few milliseconds is not one.)
    if now - r.last_paint < every.as_secs_f64() * 1000.0 || now - r.counts.1 < MIN_RATE_MS {
        return;
    }
    r.last_paint = now;
    let job = if size == Size::Small {
        Job::Small(r.snapshot(now, presents, true))
    } else {
        let snapshot = r.snapshot(now, presents, false);
        let frames = Frames {
            minute: r.minute.iter().map(|f| (f.1, f.2)).collect(),
            hitches: r.hitches,
            session_secs: super::perf::session_secs(),
        };
        Job::Full(snapshot, frames)
    };
    let _ = r.to_paint.send(job);
}

/// F9 or the menu changed the panel's size to `size`: off, the record goes with the panel.
pub(super) fn sized(size: Size) {
    // Under the record's lock, with the painting thread's showing the picture: what it paints for
    // the size left is not shown after this.
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    if size == Size::Off {
        *held = None;
        super::hide_corner();
    }
}

impl Recorder {
    /// The figures of the moment; the 1 % low only if `low` (the full panel figures its lows from
    /// the minute's frames on the painting thread).
    fn snapshot(&mut self, now: f64, presents: u64, low: bool) -> Snapshot {
        // Rates over the last paint's while.
        let (presents0, at0, frames) = self.counts;
        let secs = ((now - at0) / 1000.0).max(0.001);
        let title = f64::from(frames) / secs;
        let screen = (presents - presents0) as f64 / secs;
        self.counts = (presents, now, 0);
        // The 1 % low: the frame time one hundredth of the last minute's frames are over.
        let slowest = if low {
            let mut minute: Vec<f32> = self.minute.iter().map(|f| f.1).collect();
            minute.sort_by(f32::total_cmp);
            minute.get(((minute.len() as f32 * 0.99) as usize).min(minute.len().saturating_sub(1))).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let (times, _, amd, streamline) = super::perf::generation();
        let (_, height) = output();
        Snapshot {
            fps: title,
            frame_ms: if title > 0.0 { 1000.0 / title } else { 0.0 },
            low1_fps: if slowest > 0.0 {
                1000.0 / f64::from(slowest)
            } else {
                0.0
            },
            generation: (times, amd),
            // (Through Streamline our presents are the title's: the generated ones are its own.)
            screen_fps: if times > 1 && streamline {
                title * f64::from(times)
            } else if times > 1 {
                screen
            } else {
                title
            },
            counted: self.minute.len() >= LOWS_LEAST,

            height,
        }
    }
}

fn output() -> (u32, u32) {
    match OUTPUT.load(Ordering::Relaxed) {
        0 => (1920, 1080),
        v => ((v >> 32) as u32, v as u32),
    }
}

/// A painted picture: its size and straight-alpha pixels.
type Strip = Arc<(u32, u32, Vec<[u8; 4]>)>;

/// Starts the painting thread; it ends when the recorder (the sender) goes.
fn painter() -> Sender<Job> {
    let (to, from) = std::sync::mpsc::channel::<Job>();
    let _ = std::thread::Builder::new()
        .name("larp-perf-panel".into())
        .spawn(move || paint_loop(from));
    to
}

fn paint_loop(from: Receiver<Job>) {
    while let Ok(mut job) = from.recv() {
        // Only the newest.
        while let Ok(newer) = from.try_recv() {
            job = newer;
        }
        if RECORDER.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            continue;
        }
        let (canvas, size) = match &job {
            Job::Small(s) => {
                let mut canvas = small::paint(s, s.height);
                shade(&mut canvas.px, canvas.w, |_| 0.9 * super::panels::opacity());
                (canvas, Size::Small)
            }
            Job::Full(s, frames) => {
                let gathered = full::Gathered::now(output());
                let mut canvas = full::paint(s, frames, &gathered);
                // (A larger panel over the picture: a little more ground under it than the small
                // one's, the menu's strength still in charge.)
                let strength = (0.3 + 0.9 * super::panels::opacity()).min(1.0);
                shade(&mut canvas.px, canvas.w, |_| strength);
                round_corners(&mut canvas.px, canvas.w, (5.0 * canvas.k).round().max(1.0));
                (canvas, Size::Medium)
            }
        };
        let strip = Arc::new((canvas.w, canvas.h, straight(&canvas.px)));
        // Under the record's lock, which a change of size takes: a picture made as the panel is
        // hidden is not shown after.
        let held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
        if held.is_some() && super::perf::size() == size {
            super::show_painted_in_corner(shows(strip));
        }
    }
}

/// A premultiplied picture `w` wide with its corners rounded by `r` pixels: what is outside the
/// quarter circles is let through.
fn round_corners(px: &mut [u8], w: u32, r: f32) {
    let rows = px.len() / (w as usize * 4).max(1);
    let (w, h) = (w as usize, rows);
    let ri = r.ceil() as usize;
    for y in 0..ri.min(h) {
        for x in 0..ri.min(w) {
            // How much of the pixel is inside the circle about (r, r), by its middle's distance.
            let (dx, dy) = (r - (x as f32 + 0.5), r - (y as f32 + 0.5));
            let keep = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if dx <= 0.0 || dy <= 0.0 || keep >= 1.0 {
                continue;
            }
            for (cx, cy) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                let i = (cy * w + cx) * 4;
                for c in &mut px[i..i + 4] {
                    *c = (f32::from(*c) * keep).round() as u8;
                }
            }
        }
    }
}

/// The background's colour gradient under a premultiplied picture `w` wide, `strength(row)` (0 to
/// 1) at each row.
fn shade(px: &mut [u8], w: u32, strength: impl Fn(usize) -> f32) {
    // The colour chosen in the menu, at the picture's corners (top left, top right, bottom left,
    // bottom right).
    let colour = super::panels::background();
    let rows = px.len() / (w as usize * 4).max(1);
    for (y, row) in px.chunks_exact_mut((w * 4) as usize).enumerate() {
        let s = strength(y).clamp(0.0, 1.0);
        if s <= 0.0 {
            continue;
        }
        let fy = y as f32 / rows.max(2).saturating_sub(1) as f32;
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let fx = x as f32 / w.max(2).saturating_sub(1) as f32;
            let a = f32::from(p[3]) / 255.0;
            let under = s * (1.0 - a);
            for i in 0..3 {
                let top = colour[0][i] + (colour[1][i] - colour[0][i]) * fx;
                let bottom = colour[2][i] + (colour[3][i] - colour[2][i]) * fx;
                let at = top + (bottom - top) * fy;
                p[i] = (f32::from(p[i]) + under * at).round().min(255.0) as u8;
            }
            p[3] = ((a + under) * 255.0).round() as u8;
        }
    }
}

/// Premultiplied RGBA bytes as straight-alpha pixels.
fn straight(px: &[u8]) -> Vec<[u8; 4]> {
    px.chunks_exact(4)
        .map(|p| {
            let a = p[3];
            if a == 0 {
                [0, 0, 0, 0]
            } else {
                let un =
                    |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
                [un(p[0]), un(p[1]), un(p[2]), a]
            }
        })
        .collect()
}

/// A painter for the overlay giving `strip`, if it was painted for that output.
fn shows(strip: Strip) -> super::Painter {
    let painted_for = output();
    Arc::new(move |w, h| {
        OUTPUT.store((u64::from(w) << 32) | u64::from(h), Ordering::Relaxed);
        // (Whether it fits is the overlay's to say, once squeezed as the picture is.)
        ((w, h) == painted_for && strip.1 > 0).then(|| (strip.0, strip.1, strip.2.clone()))
    })
}

/// (lab: the tests, and `cargo run -p larp-gpu --example panel_pictures --features panel-pictures`)
/// Both panels with figures of a run, laid over a grey picture at several screens' sizes, written
/// into `dir` (`small-<w>x<h>.ppm`, `full-<w>x<h>.ppm`); also the full panel's own pixels
/// (`full-<w>x<h>.rgba`: a line "RGBA <width> <height>", then straight-alpha bytes) to lay over a
/// screenshot.
#[cfg(any(test, feature = "panel-pictures"))]
pub fn write_pictures(dir: &std::path::Path) {
    /// `canvas` (premultiplied) over a grey `w` x `h` picture, where the corner panel goes, as P6.
    fn over_grey(shown: &[[u8; 4]], (cw, ch): (u32, u32), (w, h): (u32, u32)) -> Vec<u8> {
        let mut px = vec![[70u8, 80, 90]; (w * h) as usize];
        let (x0, y0) = super::panels::place((cw, ch), (w, h), (14 * h).div_ceil(941));
        for y in 0..ch.min(h.saturating_sub(y0)) {
            for x in 0..cw.min(w.saturating_sub(x0)) {
                let [r, g, b, a] = shown[(y * cw + x) as usize];
                let d = &mut px[((y0 + y) * w + x0 + x) as usize];
                let mix = |o: u8, c: u8| ((u32::from(c) * u32::from(a) + u32::from(o) * (255 - u32::from(a))) / 255) as u8;
                *d = [mix(d[0], r), mix(d[1], g), mix(d[2], b)];
            }
        }
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        out.extend(px.iter().flatten());
        out
    }
    for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160), (2560, 1600)] {
        let s = Snapshot {
            fps: 60.0,
            frame_ms: 16.7,
            low1_fps: 56.0,
            generation: (2, false),
            screen_fps: 120.0,
            counted: true,
            height: h,
        };
        let mut canvas = small::paint(&s, h);
        shade(&mut canvas.px, canvas.w, |_| 0.9 * super::panels::opacity());
        let shown = straight(&canvas.px);
        std::fs::write(dir.join(format!("small-{w}x{h}.ppm")), over_grey(&shown, (canvas.w, canvas.h), (w, h)))
            .expect("written");
    }
    const G: u64 = 1 << 30;
    // A minute at about 72 frames a second, some slow frames, three hitches in the last 5 s.
    let mut seed = 12345u32;
    let mut minute: Vec<(f32, u8)> = (0..4300)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32;
            let ms = 13.2 + 2.4 * noise + if i % 97 == 0 { 9.0 } else { 0.0 };
            (ms, NO_CAUSE)
        })
        .collect();
    let n = minute.len();
    minute[n - 300] = (96.0, crate::hitches::Kind::PipelineMake as u8);
    minute[n - 160] = (61.0, crate::hitches::Kind::FileRead as u8);
    minute[n - 40] = (148.0, crate::hitches::KINDS as u8);
    let frames = Frames { minute, hitches: [8, 28, 2, 2, 5], session_secs: 754 };
    let gathered = full::Gathered {
        second: Some(crate::overlay::perf::Second {
            busy: Some(97.0),
            prepare_ms: 1.8,
            wait_ms: 9.4,
            copy_mb: 3.1,
            back_mb: 0.4,
            draws: 4226.0,
            dropped: 12.0,
        }),
        pipelines: [86_512, 1_912, 0, 0],
        in_play: (12, 431.0, 120.0),
        refused: 0,
        vram: Some([11 * G + G / 5, 15 * G + G / 2, 19 * G + G / 5]),
        pools: vec![
            ("streamed", 4 * G + G / 10, [86, 156, 255]),
            ("textures", 2 * G + 6 * G / 10, [255, 146, 72]),
            ("title copies", G + 9 * G / 10, paint::ACCENT),
            ("geometry", 9 * G / 10, [184, 124, 255]),
            ("ray tracing", 6 * G / 10, [255, 98, 124]),
            ("no pool", 6 * G / 10, [84, 92, 110]),
            ("heaps free", G / 2, [112, 132, 162]),
        ],
        shared: None,
        commit: 14 * G + G / 5,
        free_commit: Some(21 * G + 4 * G / 10),
        adapter: Some(("AMD Radeon RX 7900 XT".into(), "32.0.21025.10016".into())),
        upscaler: Some(("FSR", [2560, 1440], [2560, 1440])),
        output: (2560, 1440),
        build: "Ryuki V1.1-lab7 · built 18 Dec 2026".into(),
    };
    for (w, h) in [(1920u32, 1080u32), (2560, 1440), (3840, 2160)] {
        let s = Snapshot {
            fps: 71.6,
            frame_ms: 13.97,
            low1_fps: 0.0,
            generation: (2, false),
            screen_fps: 143.0,
            counted: true,
            height: h,
        };
        let mut canvas = full::paint(&s, &frames, &gathered);
        let strength = (0.3 + 0.9 * super::panels::opacity()).min(1.0);
        shade(&mut canvas.px, canvas.w, |_| strength);
        round_corners(&mut canvas.px, canvas.w, (5.0 * canvas.k).round().max(1.0));
        let shown = straight(&canvas.px);
        let mut raw = format!("RGBA {} {}\n", canvas.w, canvas.h).into_bytes();
        raw.extend(shown.iter().flatten());
        std::fs::write(dir.join(format!("full-{w}x{h}.rgba")), raw).expect("written");
        std::fs::write(dir.join(format!("full-{w}x{h}.ppm")), over_grey(&shown, (canvas.w, canvas.h), (w, h))).expect("written");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorder with `frames` counted frames in its last minute, as 10 ms ones.
    fn recorder_with(frames: usize) -> Recorder {
        let (to_paint, _) = std::sync::mpsc::channel();
        Recorder {
            start: Instant::now(),
            minute: (0..frames).map(|i| (i as f64, 10.0, NO_CAUSE)).collect(),
            hitches: [0; paint::CAUSES.len()],
            counts: (0, 0.0, 0),
            last_paint: -1e9,
            last_frame: None,
            to_paint,
        }
    }

    /// The 1 % low is shown from `LOWS_LEAST` frames, not before.
    #[test]
    fn low_needs_enough_frames() {
        assert!(!recorder_with(0).snapshot(1000.0, 0, true).counted);
        assert!(!recorder_with(1).snapshot(1000.0, 0, true).counted);
        assert!(!recorder_with(LOWS_LEAST - 1).snapshot(1000.0, 0, true).counted);
        assert!(recorder_with(LOWS_LEAST).snapshot(1000.0, 0, true).counted);
    }

    /// The panels' pictures, written where `LARP_PANEL_PICTURES` says (nothing without it).
    #[test]
    fn pictures() {
        if let Some(dir) = std::env::var_os("LARP_PANEL_PICTURES") {
            write_pictures(std::path::Path::new(&dir));
        }
    }
}
