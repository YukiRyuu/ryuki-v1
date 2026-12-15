//! The colour without the interface for frame generation while the swap
//! chain presents HDR10 (`LARP_HDR=1`).
//!
//! In HDR10 the title draws its interface into a layer of its own (an 8-bit
//! 3840x2160 texture), and one full-screen pass of its own turns the scene
//! and that layer into the PQ picture it presents: there is no point at
//! which the presented texture holds the scene without the interface, so
//! `crate::hudless` finds no copy, and frame generation moves the
//! interface with the scene (the minimap, which turns, shows doubled).
//!
//! Here the layer is found by the minimap's draw into it ([`note_ui_layer`],
//! from `crate::draw`), and at the present a picture is made from the
//! presented one with every pixel the layer covers made black ([`record`]):
//! frame generation takes what differs from it as the interface and keeps
//! it from the title's own frame, unmoved. `LARP_FG_HDR_MASK=0` turns it off.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::object::This;
use crate::pipeline::host::HostPipeline;

const SOURCE: &str = r#"
Texture2D<float4> picture : register(t0);
Texture2D<float4> layer : register(t1);
float4 corner(uint i : SV_VertexID) : SV_Position {
    float2 uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    return float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}
float4 texel(float4 at : SV_Position) : SV_Target {
    uint pw, ph, lw, lh;
    picture.GetDimensions(pw, ph);
    layer.GetDimensions(lw, lh);
    int2 p = int2(at.xy);
    int2 q = int2(at.xy * float2(lw, lh) / float2(pw, ph));
    float4 c = picture.Load(int3(p, 0));
    float2 to_layer = float2(lw, lh) / float2(pw, ph);
    if (layer.Load(int3(q, 0)).a <= (1.0 / 255.0)) {
        return c;
    }
    // Where the interface layer covers the pixel: the nearest picture pixel
    // it does not cover (8 directions, growing steps), so the generation
    // finds the scene's colours at the interface's edges, not black.
    static const int2 dirs[8] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, -1), int2(1, -1), int2(-1, 1) };
    [loop] for (int d = 4; d <= 256; d *= 2) {
        [unroll] for (int k = 0; k < 8; k++) {
            int2 s = clamp(p + dirs[k] * d, int2(0, 0), int2(pw - 1, ph - 1));
            int2 sq = int2(float2(s) * to_layer);
            if (layer.Load(int3(sq, 0)).a <= (1.0 / 255.0)) {
                return picture.Load(int3(s, 0));
            }
        }
    }
    return float4(0.0, 0.0, 0.0, c.a);
}
"#;

/// Whether the mask is made: `LARP_FG_HDR_MASK` is not `0`.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let off = std::env::var("LARP_FG_HDR_MASK").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no"));
        if off {
            tracing::info!("frame generation: LARP_FG_HDR_MASK=0, no interface mask in HDR10");
        }
        !off
    })
}

/// The minimap's draw into the interface layer (`crate::draw`'s
/// `hud_viewport` names it by the same two shaders).
pub(crate) fn is_minimap(pipeline: &HostPipeline) -> bool {
    pipeline.stages.iter().any(|s| s.shader.hash == "67e814f3c3be6dac")
        && pipeline.stages.iter().any(|s| s.shader.hash == "46447d58f4954cd1")
}

static LAYER: Mutex<Option<Arc<crate::resource::HostTexture>>> = Mutex::new(None);

/// `target`, the minimap's draw's target, is the interface layer when it
/// is a whole screen's (16:9, 1280 wide or more): the same shaders also
/// draw the radar into its own small surface (994x624) first.
pub(crate) fn note_ui_layer(target: This) {
    let Some(texture) = crate::resource::host_copy(target) else { return };
    let mut layer = LAYER.lock().unwrap_or_else(|e| e.into_inner());
    if layer.as_ref().is_some_and(|l| l.texture.as_raw() == texture.texture.as_raw()) {
        return;
    }
    // SAFETY: a live texture.
    let desc = unsafe { texture.texture.GetDesc() };
    if desc.Width < 1280 || desc.Width * 9 != u64::from(desc.Height) * 16 {
        return;
    }
    tracing::info!(
        width = desc.Width,
        height = desc.Height,
        format = desc.Format.0,
        "frame generation: the interface layer in HDR10, found by the minimap's draw"
    );
    *layer = Some(texture);
}

pub(crate) fn layer() -> Option<Arc<crate::resource::HostTexture>> {
    if !on() || !crate::hdr::hdr_active() {
        return None;
    }
    LAYER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The textures the masked pictures go to in turn (a present's list may
/// still read one while the next is recorded), at rest as copy
/// destinations, as `crate::hudless`'s copies are.
struct Ring {
    size: [u32; 2],
    format: i32,
    textures: Vec<ID3D12Resource>,
    next: usize,
}

static RING: Mutex<Option<Ring>> = Mutex::new(None);

/// A texture of ours for the masked picture, like `picture`.
pub(crate) fn texture(picture: &ID3D12Resource) -> Option<ID3D12Resource> {
    // SAFETY: a live texture.
    let desc = unsafe { picture.GetDesc() };
    let size = [desc.Width as u32, desc.Height];
    let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
    if ring.as_ref().is_none_or(|r| r.size != size || r.format != desc.Format.0) {
        let ours = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: desc.Width,
            Height: desc.Height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: desc.Format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let textures = (0..4)
            .map(|_| crate::dlssfg::texture(&ours, D3D12_RESOURCE_STATE_COPY_DEST))
            .collect::<Option<Vec<_>>>()?;
        *ring = Some(Ring { size, format: desc.Format.0, textures, next: 0 });
    }
    let r = ring.as_mut()?;
    let t = r.textures[r.next % r.textures.len()].clone();
    r.next += 1;
    Some(t)
}

struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

/// Pairs of views in the heap, used as a ring.
const PAIRS: u32 = 16;

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| match Pass::new(device) {
        Ok(pass) => Some(pass),
        Err(e) => {
            tracing::warn!(error = %e, "frame generation: no interface mask pass in HDR10");
            None
        }
    })
    .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 2,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        };
        let params = [D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        }];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the description points at the live parameter and range;
        // the blob's bytes are used before it is dropped; plain creation.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: PAIRS * 2,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                made: Mutex::default(),
            })
        }
    }

    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = made.iter().find(|m| m.0 == format.0) {
            return p.clone();
        }
        let p = match self.make(device, format) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!(error = %e, format = format.0, "frame generation: no interface mask pipeline in HDR10");
                None
            }
        };
        made.push((format.0, p.clone()));
        p
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(SOURCE, s!("texel"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call.
        unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            device.CreateGraphicsPipelineState(&desc)
        }
    }
}

fn typed(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    Some(match format.0 {
        27 | 28 | 29 => DXGI_FORMAT_R8G8B8A8_UNORM,
        87 | 90 | 91 => DXGI_FORMAT_B8G8R8A8_UNORM,
        23 | 24 => DXGI_FORMAT_R10G10B10A2_UNORM,
        9 | 10 => DXGI_FORMAT_R16G16B16A16_FLOAT,
        _ => return None,
    })
}

/// Whether [`record`] draws for these textures (their formats are handled
/// and its pipeline could be made).
pub(crate) fn usable(picture: &ID3D12Resource, layer: &crate::resource::HostTexture) -> bool {
    let Some(host) = crate::host::host() else { return false };
    let Some(pass) = pass(&host.device) else { return false };
    // SAFETY: live textures.
    let (pd, ld) = unsafe { (picture.GetDesc(), layer.texture.GetDesc()) };
    match (typed(pd.Format), typed(ld.Format)) {
        (Some(pf), Some(_)) => pass.pipeline(&host.device, pf).is_some(),
        _ => false,
    }
}

/// Records into `list`, a list of ours: `out` (ours, from [`texture`], at
/// rest as a copy destination and left there) made from `picture` (ours,
/// readable by any shader: `NON_PIXEL_SHADER_RESOURCE` on entry and on
/// return) with the pixels `layer` (the title's, read where its layouts
/// hold a shader's read or bracketed to one) covers made black. False if
/// nothing was drawn; the list's heap, root signature, pipeline, target,
/// viewport, scissor and topology are not put back.
pub(crate) fn record(
    list: &ID3D12GraphicsCommandList,
    picture: &ID3D12Resource,
    layer: &crate::resource::HostTexture,
    out: &ID3D12Resource,
) -> bool {
    let Some(host) = crate::host::host() else { return false };
    let Some(pass) = pass(&host.device) else { return false };
    // SAFETY: live textures.
    let (pd, ld) = unsafe { (picture.GetDesc(), layer.texture.GetDesc()) };
    let (Some(pf), Some(lf)) = (typed(pd.Format), typed(ld.Format)) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::warn!(picture = pd.Format.0, layer = ld.Format.0, "frame generation: interface mask, formats not handled (said once)");
        }
        return false;
    };
    let Some(pipeline) = pass.pipeline(&host.device, pf) else { return false };
    let slot = pass.next.fetch_add(1, Ordering::Relaxed) % PAIRS;
    let view = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let first = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + (slot * 2 * pass.step) as usize };
    let second = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: first.ptr + pass.step as usize };
    let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * 2 * pass.step) };
    let target = host.rtv(0, Some(out), None);
    let (there, back) = crate::barriers::bracket(layer, crate::barriers::ACCESS_SHADER_RESOURCE);
    let both = D3D12_RESOURCE_STATES(D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0);
    // SAFETY: an open list of ours; slots of our heap; live textures in the
    // states and layouts named.
    unsafe {
        host.device.CreateShaderResourceView(picture, Some(&view(pf)), first);
        host.device.CreateShaderResourceView(&layer.texture, Some(&view(lf)), second);
        crate::barriers::record_textures(list, &there);
        list.ResourceBarrier(&[
            crate::host::transition(picture, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, both),
            crate::host::transition(out, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET),
        ]);
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(&pipeline);
        list.SetGraphicsRootDescriptorTable(0, gpu);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: pd.Width as f32,
            Height: pd.Height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: pd.Width as i32, bottom: pd.Height as i32 }]);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        list.DrawInstanced(3, 1, 0, 0);
        list.ResourceBarrier(&[
            crate::host::transition(picture, both, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            crate::host::transition(out, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
        crate::barriers::record_textures(list, &back);
    }
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::Relaxed) {
        tracing::info!(
            width = pd.Width,
            height = pd.Height,
            "frame generation: the colour without the interface in HDR10 is the picture less the interface layer (first time)"
        );
    }
    true
}
