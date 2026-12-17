// Ported from the author's own panels for VIctory and Darner (their `hud.rs`): the palette.
//! What a painted panel is drawn from: the figures of the moment ([`Snapshot`], [`Frames`]), the
//! hitches' causes and the palette.

/// The figures a painted panel is drawn from, taken every half second.
#[derive(Clone)]
pub(super) struct Snapshot {
    /// The title's frame rate, its frame time and the 1 % low's rate.
    pub(super) fps: f64,
    pub(super) frame_ms: f64,
    pub(super) low1_fps: f64,
    /// Frame generation: frames shown for each of the title's (0: off), and whether it is AMD's.
    pub(super) generation: (u32, bool),
    /// The frames a second the screen shows (generated ones included).
    pub(super) screen_fps: f64,
    /// Whether any frame counts yet (until then the figures show "--").
    pub(super) counted: bool,
    pub(super) height: u32,
}

/// The full panel's figures beyond the small one's, taken on the frame thread: the last minute's
/// counted frames, oldest first, each's time (ms) and the kind `crate::hitches` named its cause by
/// when it was a hitch ([`NO_CAUSE`] if not), and the hitches so far by [`Cause`].
pub(super) struct Frames {
    pub(super) minute: Vec<(f32, u8)>,
    pub(super) hitches: [u32; CAUSES.len()],
    /// Seconds since the game's first present.
    pub(super) session_secs: u64,
}

/// A frame `crate::hitches` did not call a hitch.
pub(super) const NO_CAUSE: u8 = u8::MAX;

/// What a hitch's time went to, as the panel groups `crate::hitches`' kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cause {
    /// Pipelines made or waited for, shaders translated: in play, not at the menu.
    Pipelines = 0,
    /// Reading and unpacking the title's files, uploads, heaps and page mappings.
    Loading = 1,
    /// Waiting for the card: its work, copies back, the present call.
    Card = 2,
    /// The layer's own work on the processor: preparing submissions, its locks and guards.
    Layer = 3,
    /// Outside the layer's timed paths: the title's own threads, the driver or Windows.
    Other = 4,
}

/// Each [`Cause`]'s name on the panel and its colour.
pub(super) const CAUSES: [(&str, [u8; 3]); 5] = [
    ("pipelines", [255, 184, 77]),
    ("loading", [96, 165, 255]),
    ("card", [180, 140, 255]),
    ("layer", [255, 140, 200]),
    ("other", [255, 99, 99]),
];

/// The [`Cause`] of a `crate::hitches` kind (its index; `KINDS` for untimed).
pub(super) fn cause_of(kind: u8) -> Cause {
    use crate::hitches::Kind as K;
    let k = usize::from(kind);
    let is = |of: &[K]| of.iter().any(|&x| x as usize == k);
    if is(&[K::PipelineWait, K::PipelineMake, K::Translate]) {
        Cause::Pipelines
    } else if is(&[
        K::Upload,
        K::HeapMade,
        K::TileMap,
        K::FileRead,
        K::Save,
        K::Unpack,
        K::ReadOpen,
        K::ReadTell,
        K::SpanWait,
        K::Remap,
    ]) {
        Cause::Loading
    } else if is(&[K::CardWait, K::CopyBack, K::Present]) {
        Cause::Card
    } else if k < crate::hitches::KINDS {
        Cause::Layer
    } else {
        Cause::Other
    }
}

// Palette (sRGB 0..255). The build's own colour, #24c99d, is every panel's accent (2026-12-18).
pub(super) const ACCENT: [u8; 3] = [0x24, 0xc9, 0x9d];
pub(super) const O_WHITE: [u8; 3] = [255, 255, 255];
/// Labels: a light grey with a little of the accent in it.
pub(super) const O_LABEL: [u8; 3] = [176, 204, 196];
/// Quieter text (the footer, the graph's guides).
pub(super) const O_DIM: [u8; 3] = [128, 152, 146];
/// A figure to look at (a hitch, low free memory), and one that is wrong (refused pipelines).
pub(super) const O_WARN: [u8; 3] = [255, 184, 77];
pub(super) const O_BAD: [u8; 3] = [255, 99, 99];
