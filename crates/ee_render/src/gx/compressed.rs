//! Block-compressed textures (BC1, BC3, BC7 from `.dds` files) and material maps, handed from the texture finder to
//! GX past the CPU's DirectDraw surfaces.
//!
//! A texture's colour may come as `<name>.dds` (BC compressed, its own MIP levels); the game's CPU side then sees a
//! small grey placeholder and never the pixels, and GX uploads the blocks straight to the GPU. A texture may also have
//! a material map, `<name>_m.dds`: R, G the surface's slope along the texture's u and v (128 - 127 x slope), B the
//! roughness, A the shine (16 + 239 x shine; under 0.03 no effect). The fixed-function shader reads it at binding 3.
//!
//! The finder registers what it found per decoded texture ([`register`]); `ee_of_texture_info` (the start of a
//! texture's `Load`) makes it pending ([`set_pending`]); every texture surface GX creates until the texture is freed
//! takes it ([`pending`]); the first upload sends it to the GPU and drops it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// One block-compressed picture: `levels` from the largest, each the blocks of a `max(1, w >> i)` x `max(1, h >> i)`
/// level, rows of 4 x 4 blocks.
#[derive(Debug, PartialEq)]
pub struct CompressedImage {
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
    pub levels: Vec<Vec<u8>>,
}

impl CompressedImage {
    pub fn block_bytes(&self) -> u32 {
        block_bytes(self.format)
    }
}

/// One uncompressed picture, RGBA8: a material map from `<name>_m.png`.
#[derive(Debug, PartialEq)]
pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A material map on the GPU: a BC file (`<name>_m.dds`) or a decoded PNG (`<name>_m.png`).
#[derive(Debug, PartialEq)]
pub enum MaterialImage {
    Compressed(CompressedImage),
    Rgba(RawImage),
}

/// What GX puts on the GPU for one texture besides (or instead of) the CPU's pixels.
#[derive(Debug, Default)]
pub struct GpuPayload {
    /// the colour, compressed: the CPU's pixels are a placeholder
    pub color: Option<CompressedImage>,
    pub material: Option<MaterialImage>,
}

/// The GPU samples BC textures (set when the device starts).
static BC_SUPPORTED: AtomicBool = AtomicBool::new(false);
/// decoded texture (its address) -> its payload
static REGISTRY: Mutex<Option<HashMap<usize, Arc<GpuPayload>>>> = Mutex::new(None);
/// the texture being loaded and its payload
static PENDING: Mutex<Option<(usize, Arc<GpuPayload>)>> = Mutex::new(None);

pub fn set_bc_supported(on: bool) {
    BC_SUPPORTED.store(on, Ordering::SeqCst);
}

pub fn bc_supported() -> bool {
    BC_SUPPORTED.load(Ordering::SeqCst)
}

pub fn register(texture: usize, payload: GpuPayload) {
    if payload.color.is_none() && payload.material.is_none() {
        return;
    }
    REGISTRY.lock().unwrap().get_or_insert_with(HashMap::new).insert(texture, Arc::new(payload));
}

/// `ee_of_texture_info`: `texture`'s load starts.
pub fn set_pending(texture: usize) {
    let found = REGISTRY.lock().unwrap().as_ref().and_then(|r| r.get(&texture).cloned());
    *PENDING.lock().unwrap() = found.map(|p| (texture, p));
}

/// `ee_of_texture_free`.
pub fn forget(texture: usize) {
    if let Some(r) = REGISTRY.lock().unwrap().as_mut() {
        r.remove(&texture);
    }
    let mut pending = PENDING.lock().unwrap();
    if pending.as_ref().is_some_and(|(t, _)| *t == texture) {
        *pending = None;
    }
}

/// The payload of the texture being loaded, for a texture surface GX creates now.
pub fn pending() -> Option<Arc<GpuPayload>> {
    PENDING.lock().unwrap().as_ref().map(|(_, p)| p.clone())
}

pub fn block_bytes(format: wgpu::TextureFormat) -> u32 {
    match format {
        wgpu::TextureFormat::Bc1RgbaUnorm => 8,
        _ => 16,
    }
}

const DDS_MAGIC: &[u8; 4] = b"DDS ";
const DDPF_FOURCC: u32 = 0x4;
const DDSD_MIPMAPCOUNT: u32 = 0x20000;

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// A `.dds` file's blocks: DXT1 / DXT5 (legacy header) or the DX10 header's BC1, BC3, BC7 (UNORM or SRGB, both read
/// as UNORM: the game's colours are not linearised). One 2D picture with its MIP levels; anything else is an error.
pub fn parse_dds(bytes: &[u8]) -> Result<CompressedImage, String> {
    if bytes.len() < 128 || &bytes[0..4] != DDS_MAGIC || le32(bytes, 4) != 124 {
        return Err("not a DDS file".into());
    }
    let flags = le32(bytes, 8);
    let height = le32(bytes, 12);
    let width = le32(bytes, 16);
    let mip_count = if flags & DDSD_MIPMAPCOUNT != 0 { le32(bytes, 28).max(1) } else { 1 };
    let pf_flags = le32(bytes, 80);
    let four_cc = &bytes[84..88];
    if pf_flags & DDPF_FOURCC == 0 {
        return Err("uncompressed DDS".into());
    }
    let (format, mut offset) = match four_cc {
        b"DXT1" => (wgpu::TextureFormat::Bc1RgbaUnorm, 128),
        b"DXT5" => (wgpu::TextureFormat::Bc3RgbaUnorm, 128),
        b"DX10" => {
            if bytes.len() < 148 {
                return Err("short DX10 header".into());
            }
            let dxgi = le32(bytes, 128);
            let dimension = le32(bytes, 132);
            let array_size = le32(bytes, 140);
            if dimension != 3 || array_size > 1 {
                return Err("not one 2D texture".into());
            }
            let format = match dxgi {
                71 | 72 => wgpu::TextureFormat::Bc1RgbaUnorm,
                77 | 78 => wgpu::TextureFormat::Bc3RgbaUnorm,
                98 | 99 => wgpu::TextureFormat::Bc7RgbaUnorm,
                _ => return Err(format!("DXGI format {dxgi}")),
            };
            (format, 148)
        }
        other => return Err(format!("FourCC {:?}", String::from_utf8_lossy(other))),
    };
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(format!("size {width} x {height}"));
    }
    let block = block_bytes(format) as usize;
    let mut levels = Vec::new();
    for i in 0..mip_count.min(15) {
        let (w, h) = ((width >> i).max(1), (height >> i).max(1));
        let size = w.div_ceil(4) as usize * h.div_ceil(4) as usize * block;
        if offset + size > bytes.len() {
            if levels.is_empty() {
                return Err("truncated".into());
            }
            break;
        }
        levels.push(bytes[offset..offset + size].to_vec());
        offset += size;
        if w == 1 && h == 1 {
            break;
        }
    }
    Ok(CompressedImage { format, width, height, levels })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(width: u32, height: u32, mips: u32, four_cc: &[u8; 4], dxgi: Option<u32>) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[0..4].copy_from_slice(DDS_MAGIC);
        b[4..8].copy_from_slice(&124u32.to_le_bytes());
        b[8..12].copy_from_slice(&(0x1007 | DDSD_MIPMAPCOUNT).to_le_bytes());
        b[12..16].copy_from_slice(&height.to_le_bytes());
        b[16..20].copy_from_slice(&width.to_le_bytes());
        b[28..32].copy_from_slice(&mips.to_le_bytes());
        b[76..80].copy_from_slice(&32u32.to_le_bytes());
        b[80..84].copy_from_slice(&DDPF_FOURCC.to_le_bytes());
        b[84..88].copy_from_slice(four_cc);
        if let Some(d) = dxgi {
            let mut x = vec![0u8; 20];
            x[0..4].copy_from_slice(&d.to_le_bytes());
            x[4..8].copy_from_slice(&3u32.to_le_bytes());
            x[12..16].copy_from_slice(&1u32.to_le_bytes());
            b.extend_from_slice(&x);
        }
        b
    }

    #[test]
    fn a_bc7_file_gives_every_level() {
        let mut b = header(16, 8, 5, b"DX10", Some(98));
        // 16x8: 4x2 blocks, 8x4: 2x1, 4x2: 1x1, 2x1: 1x1, 1x1: 1x1
        for (i, blocks) in [8usize, 2, 1, 1, 1].iter().enumerate() {
            b.extend(std::iter::repeat_n(i as u8, blocks * 16));
        }
        let image = parse_dds(&b).unwrap();
        assert_eq!(image.format, wgpu::TextureFormat::Bc7RgbaUnorm);
        assert_eq!((image.width, image.height), (16, 8));
        assert_eq!(image.levels.iter().map(Vec::len).collect::<Vec<_>>(), vec![128, 32, 16, 16, 16]);
        assert!(image.levels[3].iter().all(|&x| x == 3));
    }

    #[test]
    fn legacy_dxt1_and_a_truncated_tail() {
        let mut b = header(8, 8, 4, b"DXT1", None);
        b.extend(vec![0u8; 4 * 8 + 8]); // the third level is missing
        let image = parse_dds(&b).unwrap();
        assert_eq!(image.format, wgpu::TextureFormat::Bc1RgbaUnorm);
        assert_eq!(image.levels.len(), 2);
    }

    #[test]
    fn other_files_are_refused() {
        assert!(parse_dds(b"PNG").is_err());
        assert!(parse_dds(&header(8, 8, 1, b"DX10", Some(28))).is_err());
        assert!(parse_dds(&header(8, 8, 1, b"DXT1", None)).is_err());
    }

    #[test]
    fn the_payload_follows_the_texture_being_loaded() {
        let payload = GpuPayload {
            color: None,
            material: parse_dds(&{
                let mut b = header(4, 4, 1, b"DXT5", None);
                b.extend(vec![0u8; 16]);
                b
            })
            .ok()
            .map(MaterialImage::Compressed),
        };
        register(0x1234, payload);
        set_pending(0x1234);
        assert!(pending().is_some_and(|p| p.material.is_some()));
        set_pending(0x5678);
        assert!(pending().is_none());
        set_pending(0x1234);
        forget(0x1234);
        assert!(pending().is_none());
        set_pending(0x1234);
        assert!(pending().is_none());
    }
}
