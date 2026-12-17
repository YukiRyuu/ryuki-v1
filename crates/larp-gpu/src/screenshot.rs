//! Photos the title asks the system for (`XAppCaptureTakeScreenshot`: the
//! phone camera, Photo Studio): the next presented frame read back at full
//! size and written as an 8-bit RGB PNG by a thread of its own.
//!
//! The title asks ([`request`], from `larp-hle`'s display module) with the
//! path the picture is to have; the next present takes the request
//! ([`take`]), reads the picture back where the capture of
//! [`crate::capture`] does (the title's interface planes in, the layer's
//! panel not) and, once that list has run, saves it ([`save`]).

use std::path::PathBuf;
use std::sync::Mutex;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Paths asked for and not yet taken by a present, oldest first.
static PENDING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Asks for the next presented frame to be saved at `path`.
pub fn request(path: PathBuf) {
    tracing::info!(path = %path.display(), "photo: asked for; the next presented frame is saved");
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(path);
}

/// The oldest path asked for, if any: one per present.
pub(crate) fn take() -> Option<PathBuf> {
    if let Some(path) = triggered() {
        return Some(path);
    }
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    (!pending.is_empty()).then(|| pending.remove(0))
}

/// (lab, 2026-12-17) `LARP_PHOTO_TRIGGER=<folder>`: a file named `photo` there, holding a file name, asks
/// for a photo saved in that folder under that name (`.png` added; the file is removed). A scripted
/// run's pictures at set times, of the game's own frame whatever window is in front
/// (`lab\scripts\route-shots-lows.ps1 -Trigger`).
fn triggered() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let dir = DIR
        .get_or_init(|| std::env::var_os("LARP_PHOTO_TRIGGER").filter(|v| !v.is_empty()).map(PathBuf::from))
        .as_ref()?;
    let file = dir.join("photo");
    let name = std::fs::read_to_string(&file).ok()?;
    std::fs::remove_file(&file).ok()?;
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) {
        return None;
    }
    let path = dir.join(format!("{name}.png"));
    tracing::info!(path = %path.display(), "photo: asked for by the trigger file");
    Some(path)
}

/// How a read-back picture's pixels are laid out, for [`rgb_row`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Rgba8,
    Bgra8,
    Rgb10a2,
}

fn layout(format: DXGI_FORMAT) -> Option<Layout> {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => Some(Layout::Rgba8),
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => Some(Layout::Bgra8),
        DXGI_FORMAT_R10G10B10A2_UNORM => Some(Layout::Rgb10a2),
        _ => None,
    }
}

/// One row of `width` pixels as 8-bit RGB, after PNG's filter byte (0).
/// 10-bit colour keeps its top 8 bits (an HDR10 picture is saved as it is
/// encoded, not tone mapped).
fn rgb_row(out: &mut Vec<u8>, row: &[u8], width: usize, layout: Layout) {
    out.push(0);
    for p in row[..width * 4].chunks_exact(4) {
        match layout {
            Layout::Rgba8 => out.extend_from_slice(&p[..3]),
            Layout::Bgra8 => out.extend([p[2], p[1], p[0]]),
            Layout::Rgb10a2 => {
                let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                out.extend([(v >> 2) as u8, (v >> 12) as u8, (v >> 22) as u8]);
            }
        }
    }
}

/// A PNG of `raw` (filtered 8-bit RGB rows, [`rgb_row`]).
fn png(width: u32, height: u32, raw: &[u8]) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]); // 8-bit RGB
    crate::capture::chunk(&mut png, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, rc) = zlib_rs::compress_slice(&mut compressed, raw, zlib_rs::DeflateConfig::new(6));
    debug_assert_eq!(rc, zlib_rs::ReturnCode::Ok);
    crate::capture::chunk(&mut png, b"IDAT", idat);
    crate::capture::chunk(&mut png, b"IEND", &[]);
    png
}

/// Records a copy of `texture` (in the copy-source state) into a
/// read-back buffer.
pub(crate) fn read_back(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    crate::capture::read_back(device, list, texture)
}

/// Saves a picture read back by [`read_back`] at `path`, once the list
/// that copied it has run (the present's list is waited for when a photo
/// is asked for). The rows are taken here; the PNG is made and written by
/// a thread of its own.
pub(crate) fn save(path: PathBuf, buffer: &ID3D12Resource, footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
    let f = footprint.Footprint;
    let Some(layout) = layout(f.Format) else {
        tracing::warn!(format = f.Format.0, path = %path.display(), "photo: not saved; a picture format it cannot read");
        return;
    };
    let (width, height, pitch) = (f.Width as usize, f.Height as usize, f.RowPitch as usize);
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy has finished; the mapping spans the footprint's rows.
    unsafe {
        if let Err(e) = buffer.Map(0, None, Some(&mut data)) {
            tracing::warn!(error = %e, path = %path.display(), "photo: not saved; the read-back buffer did not map");
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * height);
        for y in 0..height {
            rgb_row(&mut raw, &rows[y * pitch..], width, layout);
        }
        buffer.Unmap(0, None);
    }
    let write = move || {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        match std::fs::write(&path, png(width as u32, height as u32, &raw)) {
            Ok(()) => tracing::info!(path = %path.display(), width, height, "photo: saved"),
            Err(e) => tracing::warn!(error = %e, path = %path.display(), "photo: not saved"),
        }
    };
    if let Err(e) = std::thread::Builder::new().name("photo".into()).spawn(write) {
        tracing::warn!(error = %e, "photo: not saved; no thread for it");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_taken_oldest_first() {
        while take().is_some() {}
        request("a.png".into());
        request("b.png".into());
        assert_eq!(take(), Some(PathBuf::from("a.png")));
        assert_eq!(take(), Some(PathBuf::from("b.png")));
        assert_eq!(take(), None);
    }

    #[test]
    fn rows_become_rgb() {
        let mut out = Vec::new();
        rgb_row(&mut out, &[1, 2, 3, 255, 9, 9, 9, 9], 1, Layout::Rgba8);
        assert_eq!(out, [0, 1, 2, 3]);
        out.clear();
        rgb_row(&mut out, &[1, 2, 3, 255], 1, Layout::Bgra8);
        assert_eq!(out, [0, 3, 2, 1]);
        out.clear();
        // R 1023, G 512, B 0, A 3.
        let v: u32 = 1023 | (512 << 10) | (3 << 30);
        rgb_row(&mut out, &v.to_le_bytes(), 1, Layout::Rgb10a2);
        assert_eq!(out, [0, 255, 128, 0]);
    }

    #[test]
    fn formats_it_reads() {
        assert_eq!(layout(DXGI_FORMAT_B8G8R8A8_UNORM_SRGB), Some(Layout::Bgra8));
        assert_eq!(layout(DXGI_FORMAT_R16G16B16A16_FLOAT), None);
    }

    #[test]
    fn a_png_has_its_chunks() {
        let raw = [0, 10, 20, 30, 40, 50, 60, 0, 1, 2, 3, 4, 5, 6];
        let png = png(2, 2, &raw);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..24], &[0, 0, 0, 2, 0, 0, 0, 2]);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        // IHDR's CRC over its kind and data.
        let crc = u32::from_be_bytes(png[29..33].try_into().unwrap());
        assert_eq!(crc, crate::capture::crc32(&png[12..29]));
    }
}
