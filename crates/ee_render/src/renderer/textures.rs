//! The renderer's textures: decoded once from the game's PNG files into RGBA images (with their MIP chain), uploaded
//! to the device the first time a pass draws with them, and found again by name. Each is a [`TextureId`] into the
//! renderer's own table, never an address.

use std::collections::HashMap;

use super::ids::{Id, Table};
use super::models::{AddressMode, StageOp};

/// An RGBA image, 8 bits a channel, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// From a PNG texture's first frame (RGB frames get an opaque alpha).
    pub fn from_png(png: &ee_base::png::PngTexture) -> Option<Image> {
        let frame = png.frames.first()?;
        let (width, height) = (frame.width, frame.height);
        let rgba = match frame.channels {
            4 => frame.pixels.clone(),
            3 => frame.pixels.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
            _ => return None,
        };
        (width > 0 && height > 0 && rgba.len() == (width * height * 4) as usize).then_some(Image {
            width,
            height,
            rgba,
        })
    }

    /// Sets alpha to 0 for every texel whose RGB exactly matches `rgb` (pointer blue colour key).
    pub fn with_color_key(mut self, rgb: [u8; 3]) -> Self {
        for px in self.rgba.as_chunks_mut::<4>().0 {
            if px[0] == rgb[0] && px[1] == rgb[1] && px[2] == rgb[2] {
                px[3] = 0;
            }
        }
        self
    }

    /// The next MIP level: half the size each way (at least 1), filtered as the classic textures' MIP levels were
    /// made (`DX7Surface::Copy32BitWithFilter`: each texel the bilinear sample at its centre, rounded to even).
    pub fn half(&self) -> Image {
        use crate::dx7::filter::{copy_with_filter, Rect};
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut out = vec![0u32; (width * height) as usize];
        let rect = |w: u32, h: u32| Rect { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 };
        // the texels as A8R8G8B8 words, the classic surfaces' format (GE's pixel format 0)
        let source: Vec<u32> =
            self.rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| u32::from_le_bytes([b, g, r, a])).collect();
        copy_with_filter(
            &crate::dx7::surfobj::FormatOps(crate::gestate::GEPixelFormatID::kPixelFormatA8R8G8B8 as u32),
            rect(self.width, self.height),
            rect(width, height),
            self.width,
            width,
            |i| source[i as usize],
            |i, v| out[i as usize] = v,
        );
        let rgba = out.iter().map(|v| v.to_le_bytes()).flat_map(|[b, g, r, a]| [r, g, b, a]).collect();
        Image { width, height, rgba }
    }
}

/// How a texture is loaded: the MIP levels dropped from the top (the settings' texture detail), whether the passes
/// sample a MIP chain (trilinear filtering) or the top level only, and whether its file's alpha is ignored (a
/// surface without alpha: every texel opaque).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextureLoad {
    pub drop_levels: u32,
    pub mip_maps: bool,
    pub opaque: bool,
}

/// A texture's levels: the top first (after the dropped ones), then the MIP chain down to 1 x 1 when asked for.
pub fn levels(image: Image, load: TextureLoad) -> Vec<Image> {
    let mut top = image;
    if load.opaque {
        top.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    }
    for _ in 0..load.drop_levels {
        if top.width == 1 && top.height == 1 {
            break;
        }
        top = top.half();
    }
    let mut out = vec![top];
    if load.mip_maps {
        while let Some(last) = out.last().filter(|l| l.width > 1 || l.height > 1) {
            let next = last.half();
            out.push(next);
        }
    }
    out
}

/// Like [`levels`], packing the top level and filtering every MIP level in 16-bit `A4R4G4B4` (`DX7Surface` +
/// `CopyWithFilter` with `kPixelFormatA4R4G4B4`), then expanding each level's 4-bit channels as `nibble * 17`
/// (`gx/format.rs::to_bgra`) for GPU upload. Matches classic `load_cliff_textures` (`pixel_depth: 16, has_alpha: true`).
pub fn levels_a4r4g4b4(mut image: Image, load: TextureLoad) -> Vec<Image> {
    use crate::dx7::filter::{copy_with_filter, Rect};
    use crate::ge::pixel;
    const A4R4G4B4: u32 = crate::gestate::GEPixelFormatID::kPixelFormatA4R4G4B4 as u32;

    if load.opaque {
        image.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    }
    let ops = crate::dx7::surfobj::FormatOps(A4R4G4B4);
    let mut w = image.width;
    let mut h = image.height;
    let mut buf: Vec<u16> = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, a]| pixel::pack(A4R4G4B4, u32::from(r), u32::from(g), u32::from(b), u32::from(a)) as u16)
        .collect();
    let half_a4 = |src: &[u16], sw: u32, sh: u32| -> (Vec<u16>, u32, u32) {
        let (dw, dh) = ((sw / 2).max(1), (sh / 2).max(1));
        let mut dst = vec![0u16; (dw * dh) as usize];
        let rect = |rw: u32, rh: u32| Rect { left: 0.0, top: 0.0, right: rw as f32, bottom: rh as f32 };
        copy_with_filter(
            &ops,
            rect(sw, sh),
            rect(dw, dh),
            sw,
            dw,
            |i| u32::from(src[i as usize]),
            |i, v| dst[i as usize] = v as u16,
        );
        (dst, dw, dh)
    };
    let to_image = |src: &[u16], sw: u32, sh: u32| -> Image {
        let rgba = src
            .iter()
            .flat_map(|&p| {
                let a = (((p >> 12) & 0xf) * 17) as u8;
                let r = (((p >> 8) & 0xf) * 17) as u8;
                let g = (((p >> 4) & 0xf) * 17) as u8;
                let b = ((p & 0xf) * 17) as u8;
                [r, g, b, a]
            })
            .collect();
        Image { width: sw, height: sh, rgba }
    };
    for _ in 0..load.drop_levels {
        if w == 1 && h == 1 {
            break;
        }
        (buf, w, h) = half_a4(&buf, w, h);
    }
    let mut out = vec![to_image(&buf, w, h)];
    if load.mip_maps {
        while w > 1 || h > 1 {
            (buf, w, h) = half_a4(&buf, w, h);
            out.push(to_image(&buf, w, h));
        }
    }
    out
}

/// One texture: its levels until uploaded, then its view on the device.
pub struct Texture {
    levels: Vec<Image>,
    view: Option<wgpu::TextureView>,
}

pub type TextureId = Id<Texture>;

/// The renderer's textures, by id and by name.
#[derive(Default)]
pub struct Textures {
    table: Table<Texture>,
    by_name: HashMap<(String, TextureLoad), Option<TextureId>>,
}

/// Fallback disk read for a game texture name when the caller's reader returned `None` (on case-sensitive
/// filesystems like Linux, `Data/Textures/<stem>.png` is lowercase while DB names can be mixed case).
fn read_texture_fallback(name: &str) -> Option<ee_base::png::PngTexture> {
    let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let lower = stem.to_ascii_lowercase();
    let base = lower.strip_suffix(".png").unwrap_or(&lower);
    let bytes = std::fs::read(format!("Data/Textures/{base}.png")).ok()?;
    ee_base::png::png_to_texture(&[&bytes]).ok()
}

impl Textures {
    /// The texture `name` (a game texture name, as `textures\fx_cloudtexture`) loaded as `load`: found again when
    /// asked before (None when it was missing then), else decoded from `read`'s PNG.
    pub fn named(
        &mut self,
        name: &str,
        load: TextureLoad,
        read: impl FnOnce() -> Option<ee_base::png::PngTexture>,
    ) -> Option<TextureId> {
        let key = (name.to_ascii_lowercase(), load);
        if let Some(id) = self.by_name.get(&key) {
            return *id;
        }
        let png = read().or_else(|| read_texture_fallback(name));
        let id = png.as_ref().and_then(Image::from_png).map(|image| self.insert(image, load));
        self.by_name.insert(key, id);
        id
    }

    /// Like [`Textures::named`], quantizing the texture and its MIP chain to 16-bit `A4R4G4B4` (matching classic
    /// `pixel_depth: 16, has_alpha: true` textures such as space cliffs).
    pub fn named_a4r4g4b4(
        &mut self,
        name: &str,
        load: TextureLoad,
        read: impl FnOnce() -> Option<ee_base::png::PngTexture>,
    ) -> Option<TextureId> {
        let key = (format!("{}#a4r4g4b4", name.to_ascii_lowercase()), load);
        if let Some(id) = self.by_name.get(&key) {
            return *id;
        }
        let png = read().or_else(|| read_texture_fallback(name));
        let id = png.as_ref().and_then(Image::from_png).map(|image| {
            let levels = levels_a4r4g4b4(image, load);
            self.table.insert(Texture { levels, view: None })
        });
        self.by_name.insert(key, id);
        id
    }

    /// Like [`Textures::named`], but applies an RGB colour key (setting matching texels' alpha to 0) before upload.
    pub fn named_keyed(
        &mut self,
        name: &str,
        key_rgb: [u8; 3],
        load: TextureLoad,
        read: impl FnOnce() -> Option<ee_base::png::PngTexture>,
    ) -> Option<TextureId> {
        let key_name =
            format!("{}#key:{:02x}{:02x}{:02x}", name.to_ascii_lowercase(), key_rgb[0], key_rgb[1], key_rgb[2]);
        let key = (key_name, load);
        if let Some(id) = self.by_name.get(&key) {
            return *id;
        }
        let png = read().or_else(|| read_texture_fallback(name));
        let id = png.as_ref().and_then(Image::from_png).map(|image| self.insert(image.with_color_key(key_rgb), load));
        self.by_name.insert(key, id);
        id
    }

    /// An image as a new texture.
    pub fn insert(&mut self, image: Image, load: TextureLoad) -> TextureId {
        self.table.insert(Texture { levels: levels(image, load), view: None })
    }

    /// The size of the texture's top level.
    pub fn size(&self, id: TextureId) -> Option<(u32, u32)> {
        let t = self.table.get(id)?;
        t.levels.first().map(|l| (l.width, l.height))
    }

    /// Whether the texture has a MIP chain (it is sampled through it).
    pub fn mip_mapped(&self, id: TextureId) -> bool {
        self.table.get(id).is_some_and(|t| t.levels.len() > 1)
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// Drops all textures and cached name lookups.
    pub fn clear(&mut self) {
        self.table = Table::default();
        self.by_name.clear();
    }

    /// The texture's view on `device`, uploaded at the first call.
    pub fn view(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, id: TextureId) -> Option<&wgpu::TextureView> {
        let texture = self.table.get_mut(id)?;
        if texture.view.is_none() {
            texture.view = Some(upload(device, queue, &texture.levels));
        }
        texture.view.as_ref()
    }
}

/// How a material samples its texture (`GETStage`: the MIP bias, the addressing and the colour and alpha
/// operations), a property of the texture: every frame of an animated texture shares it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureStage {
    pub mip_map_bias: f32,
    pub address_mode: AddressMode,
    pub color_mode: StageOp,
    pub alpha_mode: StageOp,
}

impl TextureStage {
    /// The stage GE's modes ask for (`GETStage`'s colour and alpha operations, addressing and MIP bias; the bias
    /// clamped as GX clamped it).
    pub fn from_ge(color_mode: u32, alpha_mode: u32, addressing: u32, mip_map_bias: f32) -> TextureStage {
        TextureStage {
            mip_map_bias: mip_map_bias.clamp(-16.0, 15.99),
            address_mode: AddressMode::from_ge(addressing),
            color_mode: StageOp::from_ge(color_mode),
            alpha_mode: StageOp::from_ge(alpha_mode),
        }
    }
}

impl Default for TextureStage {
    fn default() -> Self {
        TextureStage {
            mip_map_bias: 0.0,
            address_mode: AddressMode::Wrap,
            color_mode: StageOp::Modulate,
            alpha_mode: StageOp::Modulate,
        }
    }
}

/// A texture as a material holds it: its frames (one for a still texture; a frame whose file is missing is drawn
/// untextured), the frame it shows now (set by the draws, e.g. a fire's or a sprite's animation) and its stage.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedTexture {
    frames: Vec<Option<TextureId>>,
    frame: u32,
    stage: TextureStage,
}

pub use ee_base::render_ids::AnimatedTextureId;

/// What a material samples: an animated texture at one of its frames, or (`frame` None) at the frame the texture
/// shows when the material is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialTexture {
    pub texture: AnimatedTextureId,
    pub frame: Option<u32>,
}

impl MaterialTexture {
    /// The texture at the frame it shows when drawn.
    pub fn current(texture: AnimatedTextureId) -> MaterialTexture {
        MaterialTexture { texture, frame: None }
    }
}

/// The renderer's animated textures, by id: what materials hold (a material takes a texture once, the draws then
/// change the frame it shows). The ones the renderer loaded itself ([`AnimatedTextures::insert_loaded`]) are found
/// again by their cache name while a load of them is not released, as GE's texture manager cached its textures: a
/// name's first load decides its files for every later load of it, until its last user releases it.
#[derive(Default)]
pub struct AnimatedTextures {
    table: ee_base::render_ids::TaggedTable<AnimatedTexture, ee_base::render_ids::AnimatedTextureKey>,
    /// The loaded textures in use by cache name: the texture and its uses (the loads not released since).
    loaded: HashMap<String, (AnimatedTextureId, u32)>,
    /// Every loaded texture's cache name and first frame's load (kept for the session, as the textures are).
    files: HashMap<AnimatedTextureId, (String, TextureLoad)>,
    /// The loaded textures decoded from the texture pack: the pack file and load of their first frame.
    packed: HashMap<AnimatedTextureId, (String, TextureLoad)>,
}

impl AnimatedTextures {
    /// The texture loaded as `name` (a cache name: `texture_files::texture_stem`) and not released by all its users,
    /// if any: one more use of it.
    pub fn use_loaded(&mut self, name: &str) -> Option<AnimatedTextureId> {
        let (texture, uses) = self.loaded.get_mut(name)?;
        *uses += 1;
        Some(*texture)
    }

    /// A texture of `frames` loaded as `name` (its first frame's load `load`), showing frame 0, sampled as `stage`:
    /// its first use, found again by [`AnimatedTextures::use_loaded`].
    pub fn insert_loaded(
        &mut self,
        name: &str,
        load: TextureLoad,
        frames: Vec<Option<TextureId>>,
        stage: TextureStage,
    ) -> AnimatedTextureId {
        let texture = self.insert(frames, 0, stage);
        self.loaded.insert(name.to_owned(), (texture, 1));
        self.files.insert(texture, (name.to_owned(), load));
        texture
    }

    /// One use of a loaded texture released: after its last, its name is loaded again by the next load (the id
    /// stays valid for whoever still holds it).
    pub fn release_loaded(&mut self, texture: AnimatedTextureId) {
        let Some((name, _)) = self.files.get(&texture) else { return };
        if let Some((held, uses)) = self.loaded.get_mut(name.as_str()) {
            if *held == texture {
                *uses -= 1;
                if *uses == 0 {
                    self.loaded.remove(name.as_str());
                }
            }
        }
    }

    /// A loaded texture's first frame decoded from the texture pack's `file` with `load` (the passes that decode a
    /// loaded texture's file again, the terrain's and the sky's, read it: [`AnimatedTextures::packed_as`]).
    pub fn set_packed(&mut self, texture: AnimatedTextureId, file: &str, load: TextureLoad) {
        self.packed.insert(texture, (file.to_owned(), load));
    }

    /// The pack file and load a loaded texture's first frame was decoded from (None: the original's, or not loaded
    /// by the renderer).
    pub fn packed_as(&self, texture: AnimatedTextureId) -> Option<(&str, TextureLoad)> {
        self.packed.get(&texture).map(|(file, load)| (file.as_str(), *load))
    }

    /// The cache name and first frame's load a texture was loaded as (None: not loaded by the renderer).
    pub fn loaded_as(&self, texture: AnimatedTextureId) -> Option<(&str, TextureLoad)> {
        self.files.get(&texture).map(|(name, load)| (name.as_str(), *load))
    }

    /// A texture of `frames`, showing `frame`, sampled as `stage`.
    pub fn insert(&mut self, frames: Vec<Option<TextureId>>, frame: u32, stage: TextureStage) -> AnimatedTextureId {
        self.table.insert(AnimatedTexture { frames, frame, stage })
    }

    /// The number of `texture`'s frames (0 for a stale id).
    pub fn frame_count(&self, texture: AnimatedTextureId) -> u32 {
        self.table.get(texture).map_or(0, |t| t.frames.len() as u32)
    }

    /// The frame `texture` shows from now.
    pub fn set_frame(&mut self, texture: AnimatedTextureId, frame: u32) {
        if let Some(t) = self.table.get_mut(texture) {
            t.frame = frame;
        }
    }

    /// The stage `texture` is sampled with from now.
    pub fn set_stage(&mut self, texture: AnimatedTextureId, stage: TextureStage) {
        if let Some(t) = self.table.get_mut(texture) {
            t.stage = stage;
        }
    }

    /// The addressing `texture` is sampled with from now (the rest of its stage kept).
    pub fn set_address_mode(&mut self, texture: AnimatedTextureId, mode: AddressMode) {
        if let Some(t) = self.table.get_mut(texture) {
            t.stage.address_mode = mode;
        }
    }

    /// What a material holding `texture` draws now: the frame's texture (None: untextured; a still texture shows its
    /// one frame whatever the frame asked) and the stage. None for a stale id.
    pub fn resolve(&self, texture: MaterialTexture) -> Option<(Option<TextureId>, TextureStage)> {
        let t = self.table.get(texture.texture)?;
        let frame = if t.frames.len() == 1 { 0 } else { texture.frame.unwrap_or(t.frame) };
        Some((t.frames.get(frame as usize).copied().flatten(), t.stage))
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

/// The levels as an RGBA texture on the device.
fn upload(device: &wgpu::Device, queue: &wgpu::Queue, levels: &[Image]) -> wgpu::TextureView {
    let top = &levels[0];
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("renderer texture"),
        size: wgpu::Extent3d { width: top.width, height: top.height, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, image) in levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            wgpu::Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// A 1 x 1 white texture (the untextured draws' sampler input: modulating by it changes nothing).
pub fn white(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    upload(device, queue, &[Image { width: 1, height: 1, rgba: vec![255; 4] }])
}

#[cfg(test)]
#[path = "textures_tests.rs"]
mod tests;
