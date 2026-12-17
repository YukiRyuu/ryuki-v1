// Adapted from Sousa's larp (`crates/larp-gpu/src/xefg.rs`, v1.3.0 RC 5), itself adapted from Thanos Larp v5.5.1
// (GPL-3.0). Checked against Intel's XeSS SDK 3.0.2 headers and developer guides (`xefg_swapchain.h`,
// `xefg_swapchain_d3d12.h`, `xell.h`, `xess_fg_developer_guide_english.md`, `xell_developer_guide_english.md`).
//! Intel XeSS frame generation (XeSS-FG) from Intel's `libxess_fg.dll` and `libxell.dll` (in `bin\xess`, beside
//! `larp.exe`, or in `LARP_XESS_PATH`): named as the frame generator (`frame_generator = xess`, read at the start;
//! the multiplier is the menu's frame generation, changed while it runs), or `LARP_XESS_FG=<2..4>` (a fixed
//! multiplier, over the menu). On a card not Intel's, XeSS-FG generates one frame to each of the title's (2x).
//!
//! XeSS-FG is a swap chain: Intel's proxy is made in place of ours ([`swap_chain`]) and generates and paces the
//! frames itself at each present, on the queue it was made with. Nothing of the layer's own frame generation
//! (`crate::dlssfg`) runs beside it: the SDK supports no other frame generation on the same swap chain.
//!
//! It needs Intel's latency library (XeLL) on every card: its sleep before each game tick and its markers around
//! the tick, the submission and the present, with the same frame number as the present id. Those come from where
//! the layer already places Reflex's (`crate::reflex`: the tick on the title's update thread, the origin event on
//! its submit thread, the layer's present), which carries each frame's number from its tick to its present;
//! while XeSS-FG runs, they go to XeLL ([`xell_sleep`], [`xell_marker`]) and the present carries the same number
//! ([`before_present`]). Other latency reduction (Anti-Lag 2, NVIDIA's) stays off meanwhile, as the SDK asks.
//!
//! Each frame's inputs are the ones the upscaler's dispatch gives frame generation (`crate::dlssfg::dispatched`:
//! our copies of its depth and motion vectors, its jitter and motion-vector scale, the camera), tagged on the list
//! that copies the frame into the back buffer ([`tag`]), with the picture before the title's interface planes and
//! the layer's panel as the HUD-less picture ([`hudless_like`]). Works with the layer's upscalers (FSR, DLSS), not
//! with the title's own (no dispatch of ours gives the inputs).

use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_STATES, ID3D12CommandQueue, ID3D12Device, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4};
use windows::core::{GUID, Interface};

type Handle = *mut c_void;
type FgLogFn = unsafe extern "C" fn(*const c_char, u32, *mut c_void);
type XellLogFn = unsafe extern "C" fn(*const c_char, u32);

/// `XEFG_SWAPCHAIN_RESULT_SUCCESS` / `XELL_RESULT_SUCCESS`. Positive results are warnings, not failures
/// (XeSS-FG guide, Error Handling): every call is checked with [`ok`].
const SUCCESS: i32 = 0;
const INIT_INVERTED_DEPTH: u32 = 1 << 0;
const INIT_HIGH_RES_MV: u32 = 1 << 2;
const INIT_JITTERED_MV: u32 = 1 << 4;
const RES_HUDLESS_COLOR: u32 = 0;
const RES_DEPTH: u32 = 1;
const RES_MOTION_VECTOR: u32 = 2;
const RV_ONLY_NOW: u32 = 1;
const UI_MODE_BACKBUFFER_HUDLESS: u32 = 4;
const UI_COMPOSITION_ENABLED: u32 = 1;
const LOG_WARNING: u32 = 2;
const LOG_ERROR: u32 = 3;
/// `XEFG_SWAPCHAIN_USE_MAX_SUPPORTED_INTERPOLATED_FRAMES`.
const MAX_SUPPORTED: u32 = u32::MAX;

fn ok(code: i32) -> bool {
    code >= SUCCESS
}

// The SDK's structures, packed to 8 (`XEFG_SWAPCHAIN_PACK_B`, `XELL_PACK_B`): natural alignment on x64.

/// `xefg_swapchain_d3d12_init_params_t`.
#[repr(C)]
struct InitParams {
    application_swap_chain: *mut c_void,
    init_flags: u32,
    max_interpolated_frames: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
    ui_mode: u32,
}

/// `xefg_swapchain_d3d12_resource_data_t`.
#[repr(C)]
struct ResourceData {
    kind: u32,
    validity: u32,
    base: [u32; 2],
    size: [u32; 2],
    resource: *mut c_void,
    incoming_state: i32,
}

/// `xefg_swapchain_frame_constant_data_t`: matrices row-major and without jitter, jitter in pixels in
/// [-0.5, 0.5], motion vectors times the scale in pixels, the frame time in milliseconds (0: not known).
#[repr(C)]
struct FrameConstants {
    view: [f32; 16],
    projection: [f32; 16],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    reset_history: u32,
    frame_render_time: f32,
}

/// `xefg_swapchain_present_status_t`.
#[repr(C)]
#[derive(Default)]
struct PresentStatus {
    frames_presented: u32,
    frame_gen_result: i32,
    is_frame_gen_enabled: u32,
}

/// `xefg_swapchain_properties_t`.
#[repr(C)]
#[derive(Default)]
struct Properties {
    required_descriptor_count: u32,
    temp_buffer_heap_size: u64,
    temp_texture_heap_size: u64,
    constant_buffer_size: u64,
    max_supported_interpolations: u32,
}

/// `xefg_swapchain_version_t` / `xell_version_t`.
#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

/// `xell_sleep_params_t`: the interval, then `bLowLatencyMode : 1`, `bLowLatencyBoost : 1`.
#[repr(C)]
struct SleepParams {
    minimum_interval_us: u32,
    bits: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 72);
    assert!(size_of::<ResourceData>() == 40);
    assert!(size_of::<FrameConstants>() == 152);
    assert!(size_of::<Properties>() == 40);
    assert!(size_of::<PresentStatus>() == 12);
    assert!(size_of::<Version>() == 8);
    assert!(size_of::<SleepParams>() == 8);
};

struct Api {
    create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    destroy: unsafe extern "C" fn(Handle) -> i32,
    set_logging: unsafe extern "C" fn(Handle, u32, FgLogFn, *mut c_void) -> i32,
    set_latency: unsafe extern "C" fn(Handle, Handle) -> i32,
    init_from_desc: unsafe extern "C" fn(
        Handle,
        HWND,
        *const DXGI_SWAP_CHAIN_DESC1,
        *const c_void,
        *mut c_void,
        *mut c_void,
        *const InitParams,
    ) -> i32,
    swap_chain_ptr: unsafe extern "C" fn(Handle, *const GUID, *mut *mut c_void) -> i32,
    properties: unsafe extern "C" fn(Handle, *mut Properties) -> i32,
    set_interpolated: unsafe extern "C" fn(Handle, u32) -> i32,
    set_enabled: unsafe extern "C" fn(Handle, u32) -> i32,
    set_ui_composition: unsafe extern "C" fn(Handle, u32) -> i32,
    tag_resource: unsafe extern "C" fn(Handle, *mut c_void, u32, *const ResourceData) -> i32,
    tag_constants: unsafe extern "C" fn(Handle, u32, *const FrameConstants) -> i32,
    set_present_id: unsafe extern "C" fn(Handle, u32) -> i32,
    last_status: unsafe extern "C" fn(Handle, *mut PresentStatus) -> i32,
    xell_create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    xell_sleep_mode: unsafe extern "C" fn(Handle, *const SleepParams) -> i32,
    xell_set_logging: unsafe extern "C" fn(Handle, u32, XellLogFn) -> i32,
    xell_marker: unsafe extern "C" fn(Handle, u32, u32) -> i32,
    xell_sleep: unsafe extern "C" fn(Handle, u32) -> i32,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
static VERSION: OnceLock<String> = OnceLock::new();
static XELL_VERSION: OnceLock<String> = OnceLock::new();

/// `LARP_XESS_FG`'s multiplier: 2 to 4; anything else, 0 (the menu decides).
fn by_env() -> u32 {
    static ASKED: OnceLock<u32> = OnceLock::new();
    *ASKED.get_or_init(|| multiplier(std::env::var("LARP_XESS_FG").ok().as_deref()))
}

/// The multiplier fixed by `LARP_XESS_FG` (the menu's frame generation then changes nothing).
pub(crate) fn by_variable() -> bool {
    by_env() > 0
}

/// XeSS generates by what was asked: by `LARP_XESS_FG`, or as the menu's named generator.
pub(crate) fn generating_named() -> bool {
    by_variable() || crate::dlssfg::xess_named()
}

/// The multiplier asked for now: `LARP_XESS_FG`'s, else the menu's frame generation (1: off), at most 4x.
fn asked() -> u32 {
    match by_env() {
        0 => (crate::dlssfg::asked_count() + 1).min(4),
        n => n,
    }
}

/// For the menu, with XeSS named but its swap chain not made: why.
pub(crate) fn why_not_live() -> String {
    match API.get() {
        Some(Err(why)) => format!("XeSS Frame Generation not there: {why}"),
        Some(Ok(_)) => "XeSS Frame Generation could not make its swap chain (see the log)".into(),
        None => "XeSS Frame Generation starts with the next start (it presents through its own swap chain)".into(),
    }
}

fn multiplier(value: Option<&str>) -> u32 {
    value.and_then(|v| v.trim().trim_end_matches(['x', 'X']).parse().ok()).filter(|n| (2..=4).contains(n)).unwrap_or(0)
}

#[test]
fn xefg_multiplier_is_opt_in_and_bounded() {
    for value in [None, Some("0"), Some("1"), Some("5x"), Some("on")] {
        assert_eq!(multiplier(value), 0);
    }
    assert_eq!(multiplier(Some(" 2X ")), 2);
    assert_eq!(multiplier(Some("4")), 4);
}

/// `LARP_XEFG_UI=compose`: UI composition on (the interpolated HUD-less picture with the interface taken from the
/// back buffer laid over it, `XEFG_SWAPCHAIN_UI_MODE_BACKBUFFER_HUDLESS`). Unset: the SDK's default and Intel's
/// recommendation, the interface interpolated by the model with the HUD-less picture as a hint.
fn ui_composed() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_XEFG_UI").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "compose" | "composition" | "1"))
    })
}

/// The frames shown to each of the title's while XeSS FG generates now (0: not generating).
static SHOWN_EACH: AtomicU32 = AtomicU32::new(0);
static GENERATED: AtomicU64 = AtomicU64::new(0);

/// For the panel and the menu: the frames shown to each of the title's while XeSS-FG generates (0: not now).
pub(crate) fn shown_per_frame() -> u32 {
    SHOWN_EACH.load(Relaxed)
}

/// Where Intel's DLL `name` is: `LARP_XESS_PATH`'s folder, else `xess` beside `larp.exe`, else beside it.
fn sdk_path(name: &str) -> Result<PathBuf, String> {
    let mut tried = Vec::new();
    if let Some(dir) = std::env::var_os("LARP_XESS_PATH") {
        tried.push(PathBuf::from(dir).join(name));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)) {
        tried.push(dir.join("xess").join(name));
        tried.push(dir.join(name));
    }
    tried.iter().find(|p| p.is_file()).cloned().ok_or_else(|| {
        format!("no {name} (looked in {})", tried.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))
    })
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let open = |name: &str| -> Result<_, String> {
        use std::os::windows::ffi::OsStrExt;
        let path = sdk_path(name)?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a terminated path. Its own folder first for what it loads in turn.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() { Err(format!("{} could not be loaded", path.display())) } else { Ok(module) }
    };
    let xell = open("libxell.dll")?;
    let fg = open("libxess_fg.dll")?;
    let find = |m, name: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(m, name.as_ptr().cast()) }
            .map(|f| f as usize)
            .ok_or_else(|| format!("no {}", name.to_string_lossy()))
    };
    macro_rules! f {
        ($m:expr, $n:literal) => {
            // SAFETY: the SDK's export of the field's signature (its headers, SDK 3.0.2).
            unsafe { std::mem::transmute::<usize, _>(find($m, $n)?) }
        };
    }
    let fg_version: unsafe extern "C" fn(*mut Version) -> i32 = f!(fg, c"xefgSwapChainGetVersion");
    let xell_version: unsafe extern "C" fn(*mut Version) -> i32 = f!(xell, c"xellGetVersion");
    for (get, into) in [(fg_version, &VERSION), (xell_version, &XELL_VERSION)] {
        let mut v = Version::default();
        // SAFETY: room for the answer.
        if ok(unsafe { get(&mut v) }) {
            let _ = into.set(format!("{}.{}.{}", v.major, v.minor, v.patch));
        }
    }
    Ok(Api {
        create: f!(fg, c"xefgSwapChainD3D12CreateContext"),
        destroy: f!(fg, c"xefgSwapChainDestroy"),
        set_logging: f!(fg, c"xefgSwapChainSetLoggingCallback"),
        set_latency: f!(fg, c"xefgSwapChainSetLatencyReduction"),
        init_from_desc: f!(fg, c"xefgSwapChainD3D12InitFromSwapChainDesc"),
        swap_chain_ptr: f!(fg, c"xefgSwapChainD3D12GetSwapChainPtr"),
        properties: f!(fg, c"xefgSwapChainGetProperties"),
        set_interpolated: f!(fg, c"xefgSwapChainSetNumInterpolatedFrames"),
        set_enabled: f!(fg, c"xefgSwapChainSetEnabled"),
        set_ui_composition: f!(fg, c"xefgSwapChainSetUiCompositionState"),
        tag_resource: f!(fg, c"xefgSwapChainD3D12TagFrameResource"),
        tag_constants: f!(fg, c"xefgSwapChainTagFrameConstants"),
        set_present_id: f!(fg, c"xefgSwapChainSetPresentId"),
        last_status: f!(fg, c"xefgSwapChainGetLastPresentStatus"),
        xell_create: f!(xell, c"xellD3D12CreateContext"),
        xell_sleep_mode: f!(xell, c"xellSetSleepMode"),
        xell_set_logging: f!(xell, c"xellSetLoggingCallback"),
        xell_marker: f!(xell, c"xellAddMarkerData"),
        xell_sleep: f!(xell, c"xellSleep"),
    })
}

fn api() -> Option<&'static Api> {
    match API.get_or_init(load) {
        Ok(api) => Some(api),
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(why, "XeSS frame generation: not loaded; frames are presented as they are");
            }
            None
        }
    }
}

unsafe extern "C" fn fg_log(message: *const c_char, level: u32, _: *mut c_void) {
    if message.is_null() {
        return;
    }
    // SAFETY: the SDK passes a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= LOG_ERROR {
        tracing::warn!(%text, "XeSS frame generation (Intel's log)");
    } else {
        tracing::info!(%text, "XeSS frame generation (Intel's log)");
    }
}

unsafe extern "C" fn xell_log(message: *const c_char, level: u32) {
    if message.is_null() {
        return;
    }
    // SAFETY: the library passes a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= LOG_ERROR {
        tracing::warn!(%text, "XeLL (Intel's log)");
    } else {
        tracing::info!(%text, "XeLL (Intel's log)");
    }
}

/// XeLL's context, made once for the run and never destroyed: the title's update thread may be in its sleep
/// when the swap chain goes, and the SDK wants XeLL to outlive every XeSS-FG context. 0 before it is made.
static XELL: AtomicUsize = AtomicUsize::new(0);

fn xell_context(api: &Api, device: &ID3D12Device) -> Option<Handle> {
    static MADE: OnceLock<Option<usize>> = OnceLock::new();
    let made = *MADE.get_or_init(|| {
        let mut h: Handle = null_mut();
        // SAFETY: the host device and room for the handle.
        let code = unsafe { (api.xell_create)(device.as_raw(), &mut h) };
        if !ok(code) || h.is_null() {
            tracing::warn!(code, "XeSS frame generation: XeLL could not be made; presenting without it");
            return None;
        }
        // SAFETY: a made context. Warnings and errors to the log.
        unsafe { (api.xell_set_logging)(h, LOG_WARNING, xell_log) };
        // Latency reduction on, no frame limit of XeLL's: XeSS-FG generates nothing without it, and the title's
        // own clock caps the frame rate.
        // SAFETY: as above.
        let code = unsafe { (api.xell_sleep_mode)(h, &SleepParams { minimum_interval_us: 0, bits: 1 }) };
        if !ok(code) {
            tracing::warn!(code, "XeSS frame generation: XeLL refused its low latency mode");
            return None;
        }
        XELL.store(h as usize, Relaxed);
        Some(h as usize)
    });
    made.map(|h| h as Handle)
}

/// XeLL's calls refused since the last status line.
static XELL_REFUSED: AtomicU64 = AtomicU64::new(0);

/// XeLL's sleep before the game tick that opens frame `frame` (`crate::reflex::tick_begin`, while [`on`]).
pub(crate) fn xell_sleep(frame: u64) {
    let (Some(Ok(api)), h) = (API.get(), XELL.load(Relaxed)) else { return };
    if h != 0 {
        // SAFETY: XeLL's context, which lives for the run.
        if !ok(unsafe { (api.xell_sleep)(h as Handle, frame as u32) }) {
            XELL_REFUSED.fetch_add(1, Relaxed);
        }
    }
}

/// XeLL's marker `kind` (`xell_latency_marker_type_t`: the same numbers as NVIDIA's) for frame `frame`
/// (`crate::reflex`, while [`on`]).
pub(crate) fn xell_marker(frame: u64, kind: u32) {
    let (Some(Ok(api)), h) = (API.get(), XELL.load(Relaxed)) else { return };
    if h != 0 {
        // SAFETY: XeLL's context, which lives for the run.
        if !ok(unsafe { (api.xell_marker)(h as Handle, frame as u32, kind) }) {
            XELL_REFUSED.fetch_add(1, Relaxed);
        }
    }
}

/// The running XeSS-FG context: the flags it was made with, whether it generates, the frames it interpolates to
/// each of the title's now (multiplier - 1) and the most the card offers.
pub(crate) struct Running {
    api: &'static Api,
    fg: Handle,
    flags: u32,
    enabled: bool,
    last_frame: Option<std::time::Instant>,
    interpolated: u32,
    most: u32,
    /// The present id of the last frame [`tag`] saw: a present no game tick
    /// made has its predecessor's (`crate::reflex`), and is not tagged again.
    last_id: u64,
}

// SAFETY: used under the presenter's lock, one thread at a time.
unsafe impl Send for Running {}

static LIVE: AtomicBool = AtomicBool::new(false);

/// XeSS-FG's swap chain presents (it may be paused this frame).
pub(crate) fn on() -> bool {
    LIVE.load(Relaxed)
}

impl Drop for Running {
    fn drop(&mut self) {
        LIVE.store(false, Relaxed);
        SHOWN_EACH.store(0, Relaxed);
        if !self.fg.is_null() {
            // SAFETY: the proxy has been released (the presenter drops its swap chain first) and the presenter
            // has drained its work. XeLL's context stays ([`XELL`]).
            let code = unsafe { (self.api.destroy)(self.fg) };
            if !ok(code) {
                tracing::warn!(code, "XeSS frame generation: its context could not be destroyed (a reference to its swap chain is still held)");
            }
        }
    }
}

/// Intel's proxy swap chain for `hwnd` in place of a plain one, when XeSS-FG is asked for; `None` (asked for or
/// not) leaves the plain one to the caller. `queue` runs XeSS-FG's generation and presents. Depth inverted, motion
/// vectors at render size without jitter: the title's (1.0.2.1); a frame of another kind is presented without
/// generation ([`tag`]).
pub(crate) fn swap_chain(
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
) -> Option<(IDXGISwapChain3, Running)> {
    // Read at the start: the settings file is applied before the title makes its swap chain.
    if !generating_named() {
        return None;
    }
    let api = api()?;
    let xell = xell_context(api, device)?;
    let mut r = Running {
        api,
        fg: null_mut(),
        flags: INIT_INVERTED_DEPTH,
        enabled: false,
        last_frame: None,
        interpolated: 0,
        most: 0,
        last_id: 0,
    };
    // SAFETY: the host device and room for the handle.
    let code = unsafe { (api.create)(device.as_raw(), &mut r.fg) };
    if !ok(code) || r.fg.is_null() {
        r.fg = null_mut();
        tracing::warn!(code, "XeSS frame generation: not supported on this device (-1 device, -2 driver); presenting without it");
        return None;
    }
    let params = InitParams {
        application_swap_chain: null_mut(),
        init_flags: r.flags,
        // The most the card offers (one on a card not Intel's); the multiplier asked is set below within it.
        max_interpolated_frames: MAX_SUPPORTED,
        creation_node_mask: 0,
        visible_node_mask: 0,
        temp_buffer_heap: null_mut(),
        buffer_heap_offset: 0,
        temp_texture_heap: null_mut(),
        texture_heap_offset: 0,
        pipeline_library: null_mut(),
        ui_mode: UI_MODE_BACKBUFFER_HUDLESS,
    };
    let mut chain = null_mut();
    // SAFETY: live handles; the description, factory and queue outlive the call. XeLL attached before the
    // swap chain is made, which fails without it.
    let code = unsafe {
        (api.set_logging)(r.fg, LOG_WARNING, fg_log, null_mut());
        let latency = (api.set_latency)(r.fg, xell);
        if !ok(latency) {
            tracing::warn!(latency, "XeSS frame generation: could not attach XeLL; presenting without it");
            return None;
        }
        let code = (api.init_from_desc)(r.fg, hwnd, desc, null(), queue.as_raw(), factory.as_raw(), &params);
        if ok(code) { (api.swap_chain_ptr)(r.fg, &IDXGISwapChain4::IID, &mut chain) } else { code }
    };
    if !ok(code) || chain.is_null() {
        tracing::warn!(code, "XeSS frame generation: its swap chain could not be made; presenting without it");
        return None;
    }
    // SAFETY: the reference the SDK returned, ours from here on.
    let proxy = unsafe { IDXGISwapChain4::from_raw(chain) };
    let mut props = Properties::default();
    // SAFETY: a made context and room for the answer.
    if !ok(unsafe { (api.properties)(r.fg, &mut props) }) || props.max_supported_interpolations == 0 {
        tracing::warn!("XeSS frame generation: the SDK reported no supported interpolation count; presenting without it");
        return None;
    }
    // At least one: frame generation off in the menu pauses it ([`tag`]) rather than asking for none.
    let interpolated = (asked().max(2) - 1).min(props.max_supported_interpolations);
    // SAFETY: a made context.
    if !ok(unsafe { (api.set_interpolated)(r.fg, interpolated) }) {
        tracing::warn!(interpolated, "XeSS frame generation: the SDK refused the multiplier; presenting without it");
        return None;
    }
    if ui_composed() {
        // SAFETY: as above.
        let code = unsafe { (api.set_ui_composition)(r.fg, UI_COMPOSITION_ENABLED) };
        if !ok(code) {
            tracing::warn!(code, "XeSS frame generation: UI composition refused (LARP_XEFG_UI); the interface is interpolated");
        }
    }
    let Ok(proxy) = proxy.cast::<IDXGISwapChain3>() else {
        tracing::warn!("XeSS frame generation: its swap chain has no IDXGISwapChain3; presenting without it");
        return None;
    };
    tracing::info!(
        version = VERSION.get().map_or("?", String::as_str),
        xell = XELL_VERSION.get().map_or("?", String::as_str),
        asked = asked(),
        most = props.max_supported_interpolations + 1,
        multiplier = interpolated + 1,
        interface = if ui_composed() { "composed over the HUD-less picture" } else { "interpolated (Intel's default)" },
        "XeSS frame generation: its swap chain presents; XeLL's sleep and markers stand where Reflex's would"
    );
    r.interpolated = interpolated;
    r.most = props.max_supported_interpolations;
    LIVE.store(true, Relaxed);
    Some((proxy, r))
}

/// Tags the frame about to be presented as `present_id` (the frame number `crate::reflex` carried to this
/// present), on `list` (the one that copies it into the back buffer): its depth and motion vectors, `hudless`
/// (the picture before the interface planes, in its state, at `size`, the back buffer's) and its constants.
/// Without inputs (no dispatch of the layer's upscaler this frame) generation pauses.
pub(crate) fn tag(
    r: &mut Running,
    list: &crate::host::HostList,
    present_id: u64,
    hudless: Option<(&ID3D12Resource, D3D12_RESOURCE_STATES)>,
    size: [u32; 2],
) {
    let api = r.api;
    let now = std::time::Instant::now();
    let elapsed_ms = r.last_frame.replace(now).map_or(0.0, |prev| now.duration_since(prev).as_secs_f32() * 1000.0);
    let input = crate::dlssfg::take_for_xefg();
    let repeated = std::mem::replace(&mut r.last_id, present_id) == present_id;
    // Off in the menu (frame generation off, or another generator named): presented as it is.
    let multiplier = asked();
    if !generating_named() || multiplier < 2 || present_id == 0 {
        set_enabled(api, r, false);
        return;
    }
    // A present no game tick made (its predecessor's id): presented as it is.
    if repeated {
        COUNTS[REPEATED].fetch_add(1, Relaxed);
        set_enabled(api, r, false);
        return;
    }
    let interpolated = (multiplier - 1).min(r.most);
    if interpolated != r.interpolated {
        // SAFETY: a live context.
        if ok(unsafe { (api.set_interpolated)(r.fg, interpolated) }) {
            tracing::info!(multiplier = interpolated + 1, "XeSS frame generation: multiplier changed");
            r.interpolated = interpolated;
        }
    }
    let (Some(input), Some((hudless, hudless_state))) = (input, hudless) else {
        COUNTS[NO_INPUTS].fetch_add(1, Relaxed);
        set_enabled(api, r, false);
        return;
    };
    let want = (if input.depth_inverted { INIT_INVERTED_DEPTH } else { 0 })
        | (if input.vectors_jittered { INIT_JITTERED_MV } else { 0 })
        | (if input.vectors_at_output { INIT_HIGH_RES_MV } else { 0 });
    if want != r.flags {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                made = r.flags,
                frame = want,
                "XeSS frame generation: the frame's motion vectors or depth are of another kind than its swap chain was made for; presented as they are (said once)"
            );
        }
        COUNTS[OTHER_KIND].fetch_add(1, Relaxed);
        set_enabled(api, r, false);
        return;
    }
    // Depth and motion vectors must be tagged at one size (the render size: low-resolution vectors).
    if input.vectors_size != input.render {
        COUNTS[OTHER_KIND].fetch_add(1, Relaxed);
        set_enabled(api, r, false);
        return;
    }
    let tag = |kind: u32, res: &ID3D12Resource, size: [u32; 2], state: D3D12_RESOURCE_STATES| ResourceData {
        kind,
        validity: RV_ONLY_NOW,
        base: [0, 0],
        size,
        resource: res.as_raw(),
        incoming_state: state.0,
    };
    let rest = crate::dlssfg::XEFG_INPUT_STATE;
    // Ours until the list has run (XeSS-FG copies them on it: `RV_ONLY_NOW`).
    list.hold(Box::new((hudless.clone(), input.depth.clone(), input.vectors.clone())));
    let (view, projection) = input.camera;
    let constants = FrameConstants {
        view,
        projection,
        jitter: input.jitter,
        motion_scale: input.vectors_scale.map(|v| if v == 0.0 { 1.0 } else { v }),
        reset_history: u32::from(input.reset || !r.enabled),
        frame_render_time: elapsed_ms,
    };
    let raw = list.list.as_raw();
    let id = present_id as u32;
    // SAFETY: a live context and an open list; the resources live until the list has run.
    let code = unsafe {
        let mut code = (api.tag_resource)(r.fg, raw, id, &tag(RES_DEPTH, &input.depth, input.render, rest));
        if ok(code) {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_MOTION_VECTOR, &input.vectors, input.vectors_size, rest));
        }
        if ok(code) {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_HUDLESS_COLOR, hudless, size, hudless_state));
        }
        if ok(code) {
            code = (api.tag_constants)(r.fg, id, &constants);
        }
        code
    };
    if !ok(code) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(code, "XeSS frame generation: a frame could not be tagged; presented as it is (said once)");
        }
        set_enabled(api, r, false);
        return;
    }
    COUNTS[TAGGED].fetch_add(1, Relaxed);
    set_enabled(api, r, true);
}

/// For the status line ([`report`]): frames tagged, frames without the upscaler's inputs, frames with inputs of
/// another kind, presents, presents that showed generated frames; the last present's result and enabled flag.
const TAGGED: usize = 0;
const NO_INPUTS: usize = 1;
const OTHER_KIND: usize = 2;
const PRESENTS: usize = 3;
const WITH_GENERATED: usize = 4;
const REPEATED: usize = 5;
/// Pictures shown: the title's and the generated ones each present showed.
const SHOWN: usize = 6;
static COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
static LAST_RESULT: AtomicI32 = AtomicI32::new(0);
static LAST_ENABLED: AtomicU32 = AtomicU32::new(0);

/// Every 5 s while XeSS-FG runs: what it was given and what it answered.
fn report() {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    let at_before = *last;
    match *last {
        Some(at) if now.duration_since(at) < std::time::Duration::from_secs(5) => return,
        None => {
            *last = Some(now);
            return;
        }
        _ => *last = Some(now),
    }
    let seconds = now.duration_since(at_before.unwrap_or(now)).as_secs_f64();
    let [tagged, no_inputs, other_kind, presents, with_generated, repeated, shown] = COUNTS.each_ref().map(|c| c.swap(0, Relaxed));
    // The same line FSR's frame generation writes, so that logs read alike whichever generates.
    if with_generated > 0 && seconds > 0.0 {
        tracing::info!(
            "frame generation shown: {:.1} pictures/s by XeSS ({} generated, {} the title's)",
            shown as f64 / seconds,
            shown.saturating_sub(presents),
            presents
        );
    }
    tracing::info!(
        presents,
        tagged,
        no_upscaler_inputs = no_inputs,
        inputs_of_another_kind = other_kind,
        without_a_tick = repeated,
        with_generated,
        last_result = LAST_RESULT.load(Relaxed),
        reported_enabled = LAST_ENABLED.load(Relaxed),
        xell_refused = XELL_REFUSED.swap(0, Relaxed),
        "XeSS frame generation: status over the last 5 s"
    );
}

fn set_enabled(api: &Api, r: &mut Running, on: bool) {
    if r.enabled != on {
        // SAFETY: a live context.
        let result = unsafe { (api.set_enabled)(r.fg, u32::from(on)) };
        if ok(result) {
            r.enabled = on;
        } else {
            tracing::warn!(result, on, "XeSS frame generation: enable state could not be changed");
        }
        if !on {
            SHOWN_EACH.store(0, Relaxed);
        }
    }
}

/// Right before the present call: the frame's number as the present id (the one its tags and XeLL's markers
/// carry).
pub(crate) fn before_present(r: &Running, present_id: u64) {
    // SAFETY: a live context.
    unsafe { (r.api.set_present_id)(r.fg, present_id as u32) };
}

/// Right after the present call: what the present showed.
pub(crate) fn after_present(r: &mut Running, succeeded: bool) {
    let api = r.api;
    let mut status = PresentStatus::default();
    if succeeded {
        // SAFETY: a live context and room for the answer.
        unsafe { (api.last_status)(r.fg, &mut status) };
    }
    COUNTS[PRESENTS].fetch_add(1, Relaxed);
    COUNTS[SHOWN].fetch_add(u64::from(status.frames_presented.max(1)), Relaxed);
    if status.frames_presented > 1 {
        COUNTS[WITH_GENERATED].fetch_add(1, Relaxed);
    }
    LAST_RESULT.store(status.frame_gen_result, Relaxed);
    LAST_ENABLED.store(status.is_frame_gen_enabled, Relaxed);
    report();
    if r.enabled && !ok(status.frame_gen_result) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                result = status.frame_gen_result,
                "XeSS frame generation: generating failed; paused for this frame (said once; -12 inputs missing for the UI mode)"
            );
        }
        set_enabled(api, r, false);
        return;
    }
    SHOWN_EACH.store(if r.enabled { status.frames_presented } else { 0 }, Relaxed);
    if status.frames_presented > 1 && GENERATED.fetch_add(u64::from(status.frames_presented - 1), Relaxed) == 0 {
        tracing::info!(shown = status.frames_presented, "XeSS frame generation: generating");
    }
}

/// The HUD-less picture: a texture like the back buffer (its size and format, as XeSS-FG requires), into which the
/// present copies the picture after its first plane and before the title's interface planes and the layer's
/// panel. Made once per size and format; it rests in [`HUDLESS_REST`], the state Intel recommends for a resource
/// tagged `RV_ONLY_NOW`. One for every frame: the queue runs its copies and XeSS-FG's copy of it in order.
static HUDLESS: Mutex<Option<(ID3D12Resource, u64, u32, i32)>> = Mutex::new(None);

/// The state [`hudless_like`]'s texture rests in between presents: `D3D12_RESOURCE_STATE_COPY_SOURCE`.
pub(crate) const HUDLESS_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(0x800);

/// A texture like the back buffer `back` (its size and format, no other use), made once per size and format.
pub(crate) fn hudless_like(back: &ID3D12Resource) -> Option<ID3D12Resource> {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAG_NONE;
    // SAFETY: a live resource.
    let mut desc = unsafe { back.GetDesc() };
    let mut slot = HUDLESS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((texture, ..)) = slot.as_ref().filter(|(_, w, h, f)| (*w, *h, *f) == (desc.Width, desc.Height, desc.Format.0)) {
        return Some(texture.clone());
    }
    desc.Flags = D3D12_RESOURCE_FLAG_NONE;
    desc.Alignment = 0;
    let made = crate::dlssfg::texture(&desc, HUDLESS_REST)?;
    tracing::info!(
        width = desc.Width,
        height = desc.Height,
        format = desc.Format.0,
        "XeSS frame generation: HUD-less picture made at the back buffer's size"
    );
    *slot = Some((made.clone(), desc.Width, desc.Height, desc.Format.0));
    Some(made)
}
