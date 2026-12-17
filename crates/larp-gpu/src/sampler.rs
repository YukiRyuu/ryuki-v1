//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    fn host(&self) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        let aniso = self.mag >= 2 || self.min >= 2;
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            0x55
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE(self.address[0] as i32),
            AddressV: D3D12_TEXTURE_ADDRESS_MODE(self.address[1] as i32),
            AddressW: D3D12_TEXTURE_ADDRESS_MODE(self.address[2] as i32),
            MipLODBias: self.bias,
            MaxAnisotropy: if aniso {
                if aniso16() { 16 } else { self.anisotropy.clamp(1, 16) }
            } else {
                1
            },
            ComparisonFunc: D3D12_COMPARISON_FUNC(self.compare.max(1) as i32),
            BorderColor: self.border,
            MinLOD: self.min_lod,
            // Without a mip filter the console samples mip 0 only.
            MaxLOD: if self.mip == 0 {
                self.min_lod
            } else {
                self.max_lod
            },
        }
    }
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
pub(crate) fn console(words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: level_bias(f(11), f(12)),
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host()
}

// Lab switches from larp-more-better (GPL-3.0-or-later, crates/larp-gpu/src/sampler.rs, v0.6.3), for a
// picture comparison (2026-12-17). Both off unless set, which leaves every sampler as before.

/// `LARP_ANISO_16=1`: a sampler the console makes anisotropic filters at 16x, whatever its own level.
pub(crate) fn aniso16() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_ANISO_16").is_ok_and(|v| matches!(v.trim(), "1" | "on"));
        if on {
            tracing::info!("samplers: anisotropic ones at 16x (LARP_ANISO_16)");
        }
        on
    })
}

/// What `LARP_TEXTURE_BIAS` asks of the description's second LOD bias (word 12), which the title sets
/// for its upscaler (about log2 of the render scale, less one).
#[derive(Clone, Copy, PartialEq, Debug)]
enum SecondBias {
    /// Unset or `off`: left out, the host's bias is the first word's alone (as before).
    Off,
    /// `raw` (0) or a number to 2: added, a negative one eased toward 0 by that much (raw is the console's).
    Eased(f32),
    /// `auto`: eased by the render size, as larp-more-better's default.
    Auto,
}

fn second_bias() -> SecondBias {
    static MODE: std::sync::OnceLock<SecondBias> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let v = std::env::var("LARP_TEXTURE_BIAS").unwrap_or_default();
        let mode = match v.trim().to_ascii_lowercase().as_str() {
            "" | "off" => SecondBias::Off,
            "raw" => SecondBias::Eased(0.0),
            "auto" => SecondBias::Auto,
            n => n.parse::<f32>().ok().filter(|n| n.is_finite()).map_or(SecondBias::Off, |n| SecondBias::Eased(n.clamp(0.0, 2.0))),
        };
        if mode != SecondBias::Off {
            tracing::info!(?mode, "samplers: the second LOD bias added (LARP_TEXTURE_BIAS)");
        }
        mode
    })
}

/// The render scale the launch asked for (`LARP_UPSCALER_SCALE`), if one.
fn render_scale() -> Option<f32> {
    std::env::var("LARP_UPSCALER_SCALE").ok()?.trim().parse::<f32>().ok().filter(|s| *s > 0.2 && *s <= 1.0)
}

/// larp-more-better's `auto`: ease by -log2(scale) (from the second bias where no scale is known), a
/// slower slope past one level, and never less than the 0.58 of its quality mode.
fn auto_offset(second: f32) -> f32 {
    let x = render_scale().map_or((-(second + 1.0)).max(0.0), |s| -s.log2()).max(0.0);
    let v = if x <= 1.0 { x } else { 1.0 + (x - 1.0) * (0.25 / 0.585) };
    ((v * 100.0).round() / 100.0).max(0.58)
}

/// The host's LOD bias from the description's first (word 11) and second (word 12) bias.
fn level_bias(first: f32, second: f32) -> f32 {
    // The first eight different (first, second) pairs with a second bias, to the log: whether the title
    // sets one on this host at all.
    static SEEN: std::sync::Mutex<Vec<(u32, u32)>> = std::sync::Mutex::new(Vec::new());
    if second != 0.0
        && let Ok(mut seen) = SEEN.lock()
        && seen.len() < 8
        && !seen.contains(&(first.to_bits(), second.to_bits()))
    {
        seen.push((first.to_bits(), second.to_bits()));
        tracing::info!(first, second, mode = ?second_bias(), "samplers: a second LOD bias from the title");
    }
    let offset = match second_bias() {
        SecondBias::Off => return first,
        SecondBias::Eased(o) => o,
        SecondBias::Auto => auto_offset(second),
    };
    let number = |v: f32| if v.is_finite() { v } else { 0.0 };
    // LOD_BIAS_SEC's range: six bits, four of them fraction.
    let second = number(second).clamp(-2.0, 31.0 / 16.0);
    let second = if second < 0.0 { (second + offset).min(0.0) } else { second };
    (number(first) + second).clamp(-16.0, 15.99)
}
