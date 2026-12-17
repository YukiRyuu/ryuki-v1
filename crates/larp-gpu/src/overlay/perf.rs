//! The performance panel, in a corner of the output. F9 (`larp_hle`'s gameinput) goes through its
//! sizes: small (one line: the rate, the frame time and the 1 % low), full (the panel of
//! [`super::painted`]'s `full`: the title's frames and those shown, a graph of the last seconds'
//! frames by their time with the hitches by cause, the last minute's lows, what a frame costs, the
//! pipelines made in play and refused, the card's and the PC's memory, and the card, driver, sizes
//! and build) and off. Shown from the start with `LARP_PERF_OVERLAY` (`mini`, or `1` or `medium`).
//! The settings menu, in the middle, shows beside it. Both sizes are painted ([`super::painted`]).
//!
//! Hidden, a present reads one atomic here (and, at most every 50 ms, F9: [`poll_key`]). Shown, each
//! of the title's frames at the host's present notes its time ([`frame`]); a thread of the panel's
//! own makes the picture a few times a second from those times and counts kept elsewhere: atomics,
//! the frame line's per-second figures ([`second`]) and the system's memory queries; no lock of the
//! submission path is taken.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// The panel's size: off, small or medium.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Small = 1,
    Medium = 2,
}

impl Size {
    pub fn of(n: u32) -> Size {
        match n % 3 {
            1 => Size::Small,
            2 => Size::Medium,
            _ => Size::Off,
        }
    }
}

/// Presses of F9 so far (the size is this modulo 3, [`Size::of`]), with the environment's start
/// size; [`UNREAD`] until the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = match std::env::var("LARP_PERF_OVERLAY").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => Size::Off,
        "mini" | "small" => Size::Small,
        _ => Size::Medium,
    };
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// The panel's size now.
pub fn size() -> Size {
    Size::of(toggles())
}

/// Whether F9 is held, as last seen.
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// F9 seen held or not (by the title's input or by [`poll_key`]): a press shows the next size.
pub fn key(held: bool) {
    if HELD.swap(held, Ordering::AcqRel) != held && held {
        toggle();
    }
}

/// F9 read while the game's window has the focus, at most every [`POLL_EVERY_MS`]: the title does not
/// poll its input at every moment (at the start, while it loads), and a press then was lost. (A
/// press is held for longer than that, and the queries are system calls: not made at each present.)
fn poll_key() {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
    let last = LAST.load(Ordering::Relaxed);
    if last != 0 && now - last < POLL_EVERY_MS {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    // SAFETY: plain queries of the foreground window and the key's state.
    let ours = unsafe {
        let window = GetForegroundWindow();
        !window.is_invalid() && GetWindowThreadProcessId(window, Some(&mut pid)) != 0 && pid == std::process::id()
    };
    if ours {
        // SAFETY: as above.
        // (lab) F3 as well, the panel key of the VIctory builds he knows.
        key(unsafe { GetAsyncKeyState(0x78) } as u16 & 0x8000 != 0 || unsafe { GetAsyncKeyState(0x72) } as u16 & 0x8000 != 0);
    }
}

/// The time between two readings of F9 by [`poll_key`].
const POLL_EVERY_MS: u64 = 50;

/// The next size: small, medium, off, and small again.
pub fn toggle() {
    toggles();
    let now = Size::of(TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1));
    if now == Size::Off {
        super::hide_corner();
    }
    super::painted::sized(now);
}

/// Shows the panel at `size` from now on (the settings menu): as F9 would after enough presses.
pub fn set_size(size: Size) {
    let t = toggles();
    let ahead = (size as u32 + 3 - t % 3) % 3;
    if ahead == 0 {
        return;
    }
    TOGGLES.store(t + ahead, Ordering::Release);
    if size == Size::Off {
        super::hide_corner();
    }
    super::painted::sized(size);
}

/// Frame generation now: frames shown for each of the title's (0: off), its name, whether it is
/// AMD's (one added to each), and whether Streamline presents the generated frames (our presents
/// then count only the title's).
pub(super) fn generation() -> (u32, &'static str, bool, bool) {
    if crate::slfg::live() {
        let n = crate::slfg::shown_per_frame();
        return if n > 1 { (n, "DLSS", false, true) } else { (0, "", false, true) };
    }
    // XeSS frame generation presents its generated frames itself too
    // (`crate::xefg`): our presents count only the title's.
    if crate::xefg::on() {
        let n = crate::xefg::shown_per_frame();
        return if n > 1 { (n, "XeSS", false, true) } else { (0, "", false, true) };
    }
    match crate::dlssfg::running() {
        Some(g) => (
            crate::dlssfg::generated_each() + 1,
            g.name(),
            matches!(g, crate::dlssfg::Generator::Fsr | crate::dlssfg::Generator::Ditto),
            false,
        ),
        None => (0, "", false, false),
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// The frame line's figures of a second (`host`'s meter), per frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Second {
    /// The card's busy share in percent, while the card's clock watches.
    pub busy: Option<f64>,
    /// Ms preparing the title's submissions, and ms the submitting thread waited for the card.
    pub prepare_ms: f64,
    pub wait_ms: f64,
    /// Title memory copied up and copied back, MB.
    pub copy_mb: f64,
    pub back_mb: f64,
    /// Draws made, and draws dropped (no host pipeline, or left out).
    pub draws: f64,
    pub dropped: f64,
}

/// The last [`Second`], and when it came.
static SECOND: std::sync::Mutex<Option<(std::time::Instant, Second)>> = std::sync::Mutex::new(None);

/// The frame line's figures of the second just counted.
pub(crate) fn second(figures: Second) {
    *SECOND.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), figures));
}

/// The last second's figures, if they are fresh (the frame line stops while the title loads).
pub(super) fn last_second() -> Option<Second> {
    let held = SECOND.lock().unwrap_or_else(|e| e.into_inner());
    held.filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(3)).map(|(_, s)| s)
}

/// The upscaler that ran last: its name (its place in [`UPSCALER_NAMES`] plus one, 0 for none), and the sizes
/// it was given, `width << 16 | height`, render then output.
static UPSCALER: AtomicU64 = AtomicU64::new(0);
static UPSCALED: AtomicU64 = AtomicU64::new(0);
const UPSCALER_NAMES: [&str; 2] = ["FSR", "DLSS"];

/// The title's upscaler ran in place of its own (`name`), from `render` to `upscale` pixels.
pub(crate) fn upscaled(name: &'static str, render: [u32; 2], upscale: [u32; 2]) {
    let i = UPSCALER_NAMES.iter().position(|n| *n == name).map_or(0, |i| i as u64 + 1);
    UPSCALER.store(i, Ordering::Relaxed);
    let pack = |s: [u32; 2]| u64::from(s[0].min(0xffff)) << 16 | u64::from(s[1].min(0xffff));
    UPSCALED.store(pack(render) << 32 | pack(upscale), Ordering::Relaxed);
}

/// The last upscaler's name and sizes (render, output).
pub(super) fn upscaler() -> Option<(&'static str, [u32; 2], [u32; 2])> {
    let i = UPSCALER.load(Ordering::Relaxed) as usize;
    let v = UPSCALED.load(Ordering::Relaxed);
    let size = |p: u64| [(p >> 16) as u32 & 0xffff, p as u32 & 0xffff];
    (i > 0 && v != 0).then(|| (UPSCALER_NAMES[i - 1], size(v >> 32), size(v & 0xffff_ffff)))
}

/// The cause of the frame now closing, if `crate::hitches` found it a hitch: the index of its kind
/// (`crate::hitches::KINDS` for time outside the layer's timed paths), plus one; 0 for none.
static HITCH: AtomicU32 = AtomicU32::new(0);

/// `crate::hitches` found the frame closing now a hitch, its time mostly `cause`'s.
pub(crate) fn hitch(cause: usize) {
    HITCH.store(cause as u32 + 1, Ordering::Relaxed);
}

/// The game's first present.
static FIRST: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Seconds since the game's first present.
pub(super) fn session_secs() -> u64 {
    FIRST.get().map_or(0, |at| at.elapsed().as_secs())
}

/// One of the title's frames reached the host's present (on either path); `crate::hitches` saw it
/// first, on the same thread.
pub(crate) fn frame() {
    FIRST.get_or_init(std::time::Instant::now);
    poll_key();
    let cause = HITCH.swap(0, Ordering::Relaxed);
    let size = size();
    if size == Size::Off {
        return;
    }
    super::painted::frame(PRESENTS.load(Ordering::Relaxed), size, cause.checked_sub(1).map(|c| c as u8));
}
