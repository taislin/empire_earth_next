//! The texture manager's decisions in the renderer (R4.5b step 5, part 2; were `GETextureManager::LoadTexture` and
//! `GETexture::Load`'s, `ge/texobj.rs`, `ge/texobj_tex.rs`, `ge/managers.rs`): a texture's cache name, the texture
//! pack (its settings, a texture's name in it, a pack file's MIP decisions), whether a surface ignores its file's
//! alpha, and an animated texture's frames' files. [`texture_files`] gives a texture's files and loads as the
//! renderer decodes them ([`super::textures::Textures`]); the GE texture manager, while it lives, makes the same
//! decisions through these functions.
//!
//! The renderer decodes a texture from its cache name's files (`<name>`, `<name>@1`, ...) whether or not the pack
//! had it: the pack decides the file's frame count and the load (a pack file always gets a MIP chain), as the GE
//! texture's facts did when the renderer read them.

use std::sync::Mutex;

use super::textures::TextureLoad;

/// `GETextureStem`: the length of a texture's cache name within its name. The name as given, or without its last
/// extension when it holds ".sst" (the original cached "<name>.tga"/"<name>.sst" and loaded those files; the stems are
/// the files its open-format lookup read in their place), so "textures\x" and "textures\x.sst" share one texture.
pub fn texture_stem(name: &[u8]) -> usize {
    if !name.windows(4).any(|w| w == b".sst") {
        return name.len();
    }
    let file = name.iter().rposition(|&c| c == b'\\' || c == b'/').map_or(0, |p| p + 1);
    match name[file..].iter().rposition(|&c| c == b'.') {
        Some(dot) => file + dot,
        None => name.len(),
    }
}

/// The texture pack (`GETextureManager::SetTexturePack`): a directory that stands in for "textures\" and holds files
/// `1 << scale_shift` times the originals' size, of which `mip_levels_to_drop` more levels are dropped. The directory
/// stays set when the pack is turned off, so a texture loaded from it is reloaded from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TexturePack {
    /// With its trailing separator; empty before the first `set`.
    pub directory: Vec<u8>,
    pub enabled: bool,
    pub scale_shift: i32,
    pub mip_levels_to_drop: i32,
}

/// `sTexturePackDirectory`'s size: the directory, its separator and the NUL must fit.
const DIRECTORY_CAPACITY: usize = 64;
const TEXTURES: &[u8] = b"textures\\";
const MODELS: &[u8] = b"models\\";
/// The pictures the game reads as data (their pixels are values, not art): never from the pack.
const DATA_PICTURES: [&[u8]; 3] = [b"colorpalette", b"waterpalette", b"volcano"];

impl TexturePack {
    /// `SetTexturePack`: NULL or "" turns the pack off; a directory too long for the original's buffer too.
    pub fn set(&mut self, directory: &[u8], scale_shift: i32, mip_levels_to_drop: i32) {
        self.enabled = !directory.is_empty() && directory.len() + 2 <= DIRECTORY_CAPACITY;
        if self.enabled {
            self.directory = directory.to_vec();
            self.directory.push(b'\\');
        }
        self.scale_shift = if scale_shift > 0 { scale_shift } else { 0 };
        self.mip_levels_to_drop = if mip_levels_to_drop > 0 { mip_levels_to_drop } else { 0 };
        if self.mip_levels_to_drop > self.scale_shift {
            self.mip_levels_to_drop = self.scale_shift;
        }
    }

    /// `GETexturePackName`: the pack's name of "textures\x" ("<directory>x"), whether the pack is on or off; none for a
    /// name outside "textures\" (compared without case), with no pack directory, or for a data picture.
    pub fn pack_name(&self, name: &[u8]) -> Option<Vec<u8>> {
        if self.directory.is_empty()
            || name.len() <= TEXTURES.len()
            || !name[..TEXTURES.len()].eq_ignore_ascii_case(TEXTURES)
        {
            return None;
        }
        let file = &name[TEXTURES.len()..];
        for picture in DATA_PICTURES {
            if file.len() >= picture.len()
                && file[..picture.len()].eq_ignore_ascii_case(picture)
                && (file.len() == picture.len() || file[picture.len()] == b'.')
            {
                return None;
            }
        }
        let mut out = self.directory.clone();
        out.extend_from_slice(file);
        Some(out)
    }

    /// `GetTexturePackName`: the pack's name only while the pack is on.
    pub fn enabled_pack_name(&self, name: &[u8]) -> Option<Vec<u8>> {
        if self.enabled {
            self.pack_name(name)
        } else {
            None
        }
    }

    /// `GetTexturePackLogicalShift`: a pack file's logical shift after its extra drop.
    pub fn logical_shift(&self) -> i32 {
        self.scale_shift - self.mip_levels_to_drop
    }

    /// `LoadTexture`'s MIP decisions for a texture description asking for `create_mipmaps` and `drop` levels dropped:
    /// (the pack's extra drop, the levels to drop, whether to build MIP levels). A pack file is drawn smaller by
    /// dropping more levels on top of the caller's, and gets MIP levels when it is bigger than its logical size.
    pub fn load_plan(&self, create_mipmaps: bool, drop: i32, from_pack: bool) -> (i32, i32, bool) {
        let pack_drop = if from_pack { self.mip_levels_to_drop } else { 0 };
        (pack_drop, drop.wrapping_add(pack_drop), create_mipmaps || (from_pack && self.scale_shift > pack_drop))
    }

    /// `SetTexturePackSizes` for a texture whose load dropped `mip_levels` more than the caller asked and whose
    /// `mNumMipLevelsToDrop` is `drop`: the caller's drop as its drop (the 2D code computes the original's size as
    /// `GetWidth() << GetNumMipLevelsToDrop()`) and its logical shift.
    pub fn pack_sizes(&self, drop: u32, mip_levels: i32) -> (u32, u32) {
        let new_drop = if drop as i32 > mip_levels { drop.wrapping_sub(mip_levels as u32) } else { 0 };
        let shift = self.scale_shift - mip_levels;
        (new_drop, if shift > 0 { shift as u32 } else { 0 })
    }
}

static PACK: Mutex<TexturePack> =
    Mutex::new(TexturePack { directory: Vec::new(), enabled: false, scale_shift: 0, mip_levels_to_drop: 0 });

/// The game's one texture pack (`GETextureManager`'s statics).
pub fn with_pack<R>(f: impl FnOnce(&mut TexturePack) -> R) -> R {
    let mut pack = PACK.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut pack)
}

/// The models' pack (the settings' "Goliath Models" line): while on, a model under "models\\" is looked for in
/// `Data\Models-goliath\` first. Unlike a texture, a model the pack does not have comes from `Data\Models\`, so
/// one pack may be dropped in alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelPack {
    /// Whether the pack is on.
    pub enabled: bool,
}

impl ModelPack {
    /// `models\x` -> `models-goliath\x`; none when the pack is off or the name is outside "models\\".
    pub fn pack_name(&self, name: &[u8]) -> Option<Vec<u8>> {
        if !self.enabled || name.len() <= MODELS.len() || !name[..MODELS.len()].eq_ignore_ascii_case(MODELS) {
            return None;
        }
        let mut out = b"models-goliath\\".to_vec();
        out.extend_from_slice(&name[MODELS.len()..]);
        Some(out)
    }
}

static MODEL_PACK: Mutex<ModelPack> = Mutex::new(ModelPack { enabled: false });

/// The game's one model pack.
pub fn with_model_pack<R>(f: impl FnOnce(&mut ModelPack) -> R) -> R {
    let mut pack = MODEL_PACK.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut pack)
}

/// The model pack's name of a model (none while the pack is off).
pub fn model_pack_name(name: &[u8]) -> Option<Vec<u8>> {
    with_model_pack(|p| p.pack_name(name))
}
/// What a loader asks of a texture: the fields of `GETextureDescription` the texture manager's decisions read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureRequest {
    /// `mPixelDepth` (16, else 32)
    pub pixel_depth: u32,
    /// `mHasAlpha`
    pub has_alpha: bool,
    /// `mCreateMIPMaps`
    pub mip_maps: bool,
    /// `mNumMipLevelsToDrop`
    pub drop_levels: i32,
    /// `mFrameFormat`: 0 one texture per frame, 1 the frames in one grid surface
    pub frame_format: u32,
    /// `mUseTexturePack`
    pub use_pack: bool,
}

/// Whether a surface ignores its file's alpha (`GESurfaceDescriptionFor`'s `mNoAlpha`): only a 32-bit one without
/// alpha. A 16-bit one without alpha is R5G6B5, whose flag stays false.
pub fn no_alpha(pixel_depth: u32, has_alpha: bool) -> bool {
    pixel_depth != 16 && !has_alpha
}

/// `GetTexturePackName`'s buffer (`char[1024]`): a pack name is cut to 1,023 bytes.
const PACK_NAME_CAPACITY: usize = 1024;

/// A texture's files: its cache name, whether the pack's file was found for it, each frame's file and load as GE's
/// texture held them (the original's name and size: the facts the game reads, `loaded_as`), and each frame's file and
/// load the renderer decodes (`decode`: the pack's files at the pack's size when the pack had the texture, approved by
/// the owner 2026-12-10; else the same as `frames`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureFiles {
    pub name: String,
    pub from_pack: bool,
    pub frames: Vec<(String, TextureLoad)>,
    pub decode: Vec<(String, TextureLoad)>,
}

/// `LoadTexture(name, request)`'s choice: the pack's file when the request takes the pack, the pack is on and has
/// it, else the original; None when neither is found. `frames_in(file)` is the found file's frame count (`<file>`,
/// `<file>@1`, ... on the data path), None when it is not found.
pub fn texture_files(
    name: &str,
    request: &TextureRequest,
    pack: &TexturePack,
    mut frames_in: impl FnMut(&str) -> Option<u32>,
) -> Option<TextureFiles> {
    let stem = &name[..texture_stem(name.as_bytes())];
    let packed = request.use_pack.then(|| pack.enabled_pack_name(stem.as_bytes())).flatten().map(|mut packed| {
        packed.truncate(PACK_NAME_CAPACITY - 1);
        String::from_utf8_lossy(&packed).into_owned()
    });
    let (packed, count) = match packed.and_then(|p| frames_in(&p).map(|count| (p, count))) {
        Some((packed, count)) => (Some(packed), count),
        None => (None, frames_in(stem)?),
    };
    let from_pack = packed.is_some();
    let frames = frame_loads(stem, request, pack, from_pack, count);
    let decode = match packed {
        Some(packed) => pack_decode_loads(&packed, request, pack, count),
        None => frames.clone(),
    };
    Some(TextureFiles { name: stem.to_owned(), from_pack, frames, decode })
}

/// A pack file's frames as the renderer decodes them: the pack's files (`<packed>`, `<packed>@k`) with every level
/// GE's load dropped from the pack file (the caller's and the pack's extra drop) and its MIP chain; later frames
/// bare, as `frame_loads`.
pub fn pack_decode_loads(
    packed: &str,
    request: &TextureRequest,
    pack: &TexturePack,
    frame_count: u32,
) -> Vec<(String, TextureLoad)> {
    let (_, drop, mip_maps) = pack.load_plan(request.mip_maps, request.drop_levels, true);
    let opaque = no_alpha(request.pixel_depth, request.has_alpha);
    let first = (packed.to_owned(), TextureLoad { drop_levels: drop.max(0) as u32, mip_maps, opaque });
    if request.frame_format == 0 && frame_count > 1 {
        let frame = TextureLoad { drop_levels: 0, mip_maps: false, opaque };
        std::iter::once(first).chain((1..frame_count).map(|i| (format!("{packed}@{i}"), frame))).collect()
    } else {
        vec![first]
    }
}

/// A loaded texture's frames (`GETexture::Load`, then `SetTexturePackSizes` for a pack file) as the renderer decodes
/// them: frame 0 is the texture itself, with the caller's dropped levels (a pack file's extra drop given back) and
/// the load's MIP chain; with one texture per frame (`frame_format` 0) frame k is `<name>@k`, a texture the manager
/// made bare (no dropped levels, no MIP chain of its own) over the texture's surface description. Every frame
/// ignores its file's alpha when the surface does.
pub fn frame_loads(
    name: &str,
    request: &TextureRequest,
    pack: &TexturePack,
    from_pack: bool,
    frame_count: u32,
) -> Vec<(String, TextureLoad)> {
    let (pack_drop, drop, mip_maps) = pack.load_plan(request.mip_maps, request.drop_levels, from_pack);
    let drop_levels = if from_pack { pack.pack_sizes(drop as u32, pack_drop).0 } else { drop as u32 };
    let opaque = no_alpha(request.pixel_depth, request.has_alpha);
    let first = (name.to_owned(), TextureLoad { drop_levels, mip_maps, opaque });
    if request.frame_format == 0 && frame_count > 1 {
        let frame = TextureLoad { drop_levels: 0, mip_maps: false, opaque };
        std::iter::once(first).chain((1..frame_count).map(|i| (format!("{name}@{i}"), frame))).collect()
    } else {
        vec![first]
    }
}

#[cfg(test)]
#[path = "texture_files_tests.rs"]
mod tests;
