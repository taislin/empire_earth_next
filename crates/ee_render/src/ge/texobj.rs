//! `GETextureManager` as a whole Rust object (R4.3, seventh part): the cache of textures by name (the original's
//! `std::map<UString, GETexture*>`, in `strcmp` order), the texture search path (held), the lock, the screen and the
//! memory footprint, with every method of GETextureManager.cpp and its file helpers (the cache name's stem, the
//! texture pack's file first, the surface description a texture description asks for).
//!
//! As `manobj.rs`'s model manager: the C++ `GETextureManager` stays the type the game, `GEScreen` and `GETexture` use;
//! its methods are one-line forwarders and its only member is this object; every call the original made on another
//! object goes through the C++ host (`GETextureManagerHost`), in its order. A texture's fields the original read or
//! wrote directly (`mIsFromTexturePack`, `mTexturePackMipLevels`, `mNumMipLevelsToDrop`, `mIsManaged`, its stage) are
//! host operations too. The surface description is this module's C-layout mirror of `GESurfaceDescription`
//! (GETextureManager.cpp asserts the layout), so `RefreshAllTextures` keeps one description across its textures as the
//! original did (`GETexture::Load` writes into it).
//!
//! The texture pack's settings and the made textures' counter stay `managers.rs`'s process-wide state.
//!
//! LLE round 8: the host operations on a texture that only crossed into C++ to reach its Rust object (the fields,
//! the stage, the frames, the reference count, `Load`, `Recreate`, the logical shift, the allocated size, the
//! non-virtual `Dereference`) are answered here for a manager the C++ made (`ee_ge_texman_new`): the texture is a
//! `GETexture`, read in place (`cppobj::counted`), and each answer is the C++ forwarder's call with its casts. A
//! manager made over a recorded world (`create`, the replays) asks its host as before. What stays C++: making a
//! texture, `UReferenceCounter::Dereference` (the virtual destructor), the surface reads (`GESurface`'s virtuals),
//! the files, the lock, the path and the dump.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};

use crate::ge::cppobj;
use crate::ge::managers::{self, with_pack, NOT_FOUND, OK};
use crate::ge::manobj::{c_bytes, c_string, dump_line, next_after, EeGeManHostFn, EeGeManOp};
use crate::ge::texobj_tex::{self as tex, EeGeTexStageField, EeGeTexVal, EeGeTexture};

/// The original's buffer for a made texture's name (`char theName[64]`).
const MADE_NAME_CAPACITY: usize = 64;
/// The original's buffer for a texture pack name (`char theBuffer[1024]`).
const PACK_NAME_CAPACITY: usize = 1024;
/// The texture manager's dump heading.
const TEXTURE_DUMP_HEADER: &[u8] = b"\n\n*********Texture Manager - Current Loaded Files In Memory*********\n\n\0";

/// `GESurfaceDescription`: the C++ struct derives from it (lle/GESurface.h), so C++ names its fields.
/// cbindgen:field-names=[mType, mPixelFormat, mSurfaceVolatility, mWidth, mHeight, m14, mMipLevelCount, mPixelDepth, mIs3DRenderable, mIsTransparencyEnabled, mNoAlpha]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGeSurfaceDescription {
    /// `mType` +0x00: GETexture::Load: 5 texture, 6 texture with a mip chain.
    pub kind: u32,
    /// +0x04 GetPixelFormat.
    pub pixel_format: u32,
    /// +0x08 GetSurfaceVolatility.
    pub surface_volatility: u32,
    /// +0x0c GETexture::Load (the file header's width).
    pub width: u32,
    /// +0x10.
    pub height: u32,
    /// +0x14 GETexture::Load stores 0.
    pub m14: u32,
    /// +0x18 signed (GETexture::Load's mip loop: jl).
    pub mip_level_count: i32,
    /// +0x1c GetPixelDepth.
    pub pixel_depth: u32,
    /// +0x20 GetIs3DRenderable.
    pub is_3d_renderable: bool,
    /// +0x21 GetIsTransparencyEnabled.
    pub is_transparency_enabled: bool,
    /// +0x22 32-bit surfaces only: !GETextureDescription::mHasAlpha; the constructor's one store (false).
    pub no_alpha: bool,
}

/// `GETextureDescription`: the C++ struct derives from it (lle/GETextureManager.h), so C++ names its fields.
/// cbindgen:field-names=[mSurfaceVolatility, mFrameFormat, mPixelDepth, mNumMipLevelsToDrop, mIs3DRenderable, mIsTransparencyEnabled, mHasAlpha, mCreateMIPMaps, mUseTexturePack]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGeTextureDescription {
    pub surface_volatility: u32,
    pub frame_format: u32,
    pub pixel_depth: u32,
    pub num_mip_levels_to_drop: i32,
    pub is_3d_renderable: bool,
    pub is_transparency_enabled: bool,
    pub has_alpha: bool,
    pub create_mipmaps: bool,
    pub use_texture_pack: bool,
}

/// `GETexture::Load`'s arguments but the texture and the screen (`EeGeManOp::TexLoad`'s `a`).
#[derive(Clone, Copy, Debug)]
pub struct EeGeTexLoad {
    /// The decoded file (`const EeOfTexture*`).
    pub file: *mut c_void,
    /// The description `Load` reads and writes.
    pub description: *mut EeGeSurfaceDescription,
    pub create_mipmaps: bool,
    pub num_mip_levels_to_drop: i32,
    pub frame_format: u32,
}

/// A texture's field (`EeGeManOp::TexGet` / `TexSet`'s `a`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeTexField {
    /// `mIsFromTexturePack` (0 or 1).
    FromPack = 1,
    /// `mTexturePackMipLevels`.
    PackMipLevels,
    /// `mNumMipLevelsToDrop` (`GetNumMipLevelsToDrop`).
    NumMipLevelsToDrop,
    /// `mIsManaged` (set only).
    IsManaged,
    /// `GetCreateMIPMaps()` (get only).
    CreateMipMaps,
    /// `GetFrameFormat()` (get only).
    FrameFormat,
    /// `GetFrameCount()` (get only).
    FrameCount,
    /// `SetIsPromoted(b != 0)` (set only).
    Promoted,
}

/// A stage setting (`EeGeManOp::TexStage`'s and `TexSetStage`'s `a`): the `GETStage` field and its `SetStage...`
/// setter (always for stage -1, as the manager calls them). The bias is its `f32` bits.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeTexStage {
    AlphaMode = 1,
    ColorMode,
    MagFilterMode,
    MinFilterMode,
    MipFilterMode,
    MipMapBias,
    TextureAddressingMode,
}

/// `kStageOpModulate`, `kMipFilterPoint`, `kAddressingClamp` (rust/render/gestate.h).
const STAGE_OP_MODULATE: isize = 2;
const MIP_FILTER_POINT: isize = 1;
const ADDRESSING_CLAMP: isize = 0;

/// The texture manager.
pub struct EeGeTextureManager {
    host: EeGeManHostFn,
    owner: *mut c_void,
    /// `mTextures`: name -> texture (the cache's reference).
    textures: BTreeMap<Vec<u8>, usize>,
    /// `mCriticalSection`.
    lock: usize,
    /// `mTexturePath` (referenced).
    path: usize,
    /// `mScreen`.
    screen: usize,
    /// `mMemoryFootprint`: the cached textures' `GetAllocatedSize`s.
    footprint: u32,
    /// Made by the C++ (`ee_ge_texman_new`): its textures are `GETexture`s, whose Rust objects it reaches directly.
    direct: bool,
}

/// The `EeGeTexField` of a host operation's `a` (the manager passes only its own values).
fn tex_field(a: isize) -> Option<EeGeTexField> {
    use EeGeTexField as F;
    [
        F::FromPack,
        F::PackMipLevels,
        F::NumMipLevelsToDrop,
        F::IsManaged,
        F::CreateMipMaps,
        F::FrameFormat,
        F::FrameCount,
        F::Promoted,
    ]
    .into_iter()
    .find(|f| *f as isize == a)
}

/// The `EeGeTexStage` of a host operation's `a`.
fn tex_stage(a: isize) -> Option<EeGeTexStage> {
    use EeGeTexStage as S;
    [
        S::AlphaMode,
        S::ColorMode,
        S::MagFilterMode,
        S::MinFilterMode,
        S::MipFilterMode,
        S::MipMapBias,
        S::TextureAddressingMode,
    ]
    .into_iter()
    .find(|s| *s as isize == a)
}

/// A host operation on the texture `obj` answered on its Rust object as the C++ host's forwarder made it (the
/// GETexture.h accessor's or GETexture.cpp member's call, with its casts); `None` for one the C++ makes.
///
/// # Safety
/// For a texture operation `obj` is a live `GETexture*`; the arguments are as `EeGeManOp` says.
pub(crate) unsafe fn tex_direct(op: EeGeManOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    use EeGeManOp as O;
    use EeGeTexField as F;
    use EeGeTexStage as S;
    let t = || cppobj::counted::<EeGeTexture>(obj);
    let get = |v: EeGeTexVal| tex::ee_ge_tex_get(t(), v);
    let set = |v: EeGeTexVal, value: isize| crate::ge::texobj_tex::EeGeTexture::set(t(), v, value);
    Some(match op {
        // the host's TexGet: bools 0 or 1, long sign-extended, unsigned long zero-extended
        O::TexGet => match tex_field(a)? {
            F::FromPack => (get(EeGeTexVal::FromPack) != 0) as isize,
            F::PackMipLevels => get(EeGeTexVal::PackMipLevels) as i32 as isize,
            F::NumMipLevelsToDrop => get(EeGeTexVal::NumMipLevelsToDrop) as u32 as isize,
            F::CreateMipMaps => (get(EeGeTexVal::CreateMipMaps) != 0) as isize,
            F::FrameFormat => get(EeGeTexVal::FrameFormat) as u32 as isize,
            F::FrameCount => get(EeGeTexVal::FrameCount) as u32 as isize,
            F::IsManaged | F::Promoted => 0,
        },
        // the host's TexSet: SetIsFromTexturePack(b != 0), SetTexturePackMipLevels((long)b),
        // SetNumMipLevelsToDrop((unsigned long)b), SetIsManaged(b != 0), SetIsPromoted(b != 0)
        O::TexSet => {
            match tex_field(a)? {
                F::FromPack => set(EeGeTexVal::FromPack, (b != 0) as isize),
                F::PackMipLevels => set(EeGeTexVal::PackMipLevels, b as i32 as isize),
                F::NumMipLevelsToDrop => set(EeGeTexVal::NumMipLevelsToDrop, b as u32 as isize),
                F::IsManaged => set(EeGeTexVal::IsManaged, (b != 0) as isize),
                F::Promoted => set(EeGeTexVal::IsPromoted, (b != 0) as isize),
                F::CreateMipMaps | F::FrameFormat | F::FrameCount => {}
            }
            0
        }
        // GetStage()'s field (the bias as its bits)
        O::TexStage => {
            let s = &*tex::ee_ge_tex_stage(t());
            match tex_stage(a)? {
                S::AlphaMode => s.alpha_mode as isize,
                S::ColorMode => s.color_mode as isize,
                S::MagFilterMode => s.mag_filter_mode as isize,
                S::MinFilterMode => s.min_filter_mode as isize,
                S::MipFilterMode => s.mip_filter_mode as isize,
                S::MipMapBias => s.mip_map_bias.to_bits() as isize,
                S::TextureAddressingMode => s.texture_addressing_mode as isize,
            }
        }
        // SetStage...((unsigned long)b, -1); the bias from its bits
        O::TexSetStage => {
            let field = match tex_stage(a)? {
                S::AlphaMode => EeGeTexStageField::AlphaMode,
                S::ColorMode => EeGeTexStageField::ColorMode,
                S::MagFilterMode => EeGeTexStageField::MagFilterMode,
                S::MinFilterMode => EeGeTexStageField::MinFilterMode,
                S::MipFilterMode => EeGeTexStageField::MipFilterMode,
                S::TextureAddressingMode => EeGeTexStageField::TextureAddressingMode,
                S::MipMapBias => {
                    tex::ee_ge_tex_set_stage_bias(t(), f32::from_bits(b as u32));
                    return Some(0);
                }
            };
            tex::ee_ge_tex_set_stage(t(), field, b as u32);
            0
        }
        O::TexSetLogicalShift => {
            crate::ge::texobj_tex::EeGeTexture::set_logical_shift(t(), a as u32);
            0
        }
        O::TexFrame => tex::ee_ge_tex_frame_texture(t(), a as u32) as isize,
        O::TexReference => {
            cppobj::reference(obj);
            0
        }
        O::TexDereference => {
            tex::ee_ge_tex_dereference(t());
            0
        }
        O::RefCount => cppobj::reference_count(obj) as isize,
        O::TexSurfaceDescription => {
            EeGeTexture::surface_description(t(), &mut *(a as *mut EeGeSurfaceDescription));
            0
        }
        O::TexPackLog => {
            EeGeTexture::pack_log(t(), c_bytes(a as *const c_char), b as i32);
            0
        }
        O::TexRecreate => tex::ee_ge_tex_recreate(t(), a as *mut c_void) as isize,
        O::TexAllocatedSize => crate::ge::texobj_tex::EeGeTexture::allocated_size(t()) as isize,
        O::TexLoad => {
            let l = *(a as *const EeGeTexLoad);
            tex::ee_ge_tex_load(
                t(),
                l.file,
                l.description,
                b as *mut c_void,
                l.create_mipmaps,
                l.num_mip_levels_to_drop,
                l.frame_format,
            ) as isize
        }
        _ => return None,
    })
}

/// The surface description a texture description asks for (`GESurfaceDescriptionFor`): its depth, format and alpha;
/// the volatility and the two flags copied; the rest as `d` had them.
pub fn surface_description_for(t: &EeGeTextureDescription, d: &mut EeGeSurfaceDescription) {
    let (depth, format, no_alpha) = managers::surface_format(t.pixel_depth, t.has_alpha);
    d.pixel_depth = depth;
    d.pixel_format = format;
    d.no_alpha = no_alpha;
    d.surface_volatility = t.surface_volatility;
    d.is_3d_renderable = t.is_3d_renderable;
    d.is_transparency_enabled = t.is_transparency_enabled;
}

/// A name through the original's fixed buffer: cut to `capacity - 1` bytes, NUL-terminated.
fn buffered(mut name: Vec<u8>, capacity: usize) -> Vec<u8> {
    name.truncate(capacity - 1);
    c_string(&name)
}

impl EeGeTextureManager {
    /// A host call.
    ///
    /// # Safety
    /// The operation's arguments are as `EeGeManOp` describes.
    unsafe fn op(&self, op: EeGeManOp, obj: usize, a: isize, b: isize, c: isize) -> isize {
        if let Some(r) = crate::ge::manobj::direct_op(self.owner, op, obj, a, b, c) {
            return r;
        }
        if self.direct {
            if let Some(r) = tex_direct(op, obj, a, b) {
                return r;
            }
        }
        (self.host)(self.owner, op, obj as *mut c_void, a, b, c)
    }

    /// # Safety
    /// `tex` is a texture.
    unsafe fn get(&self, tex: usize, field: EeGeTexField) -> isize {
        self.op(EeGeManOp::TexGet, tex, field as isize, 0, 0)
    }

    /// `GetFrameCount()`.
    ///
    /// # Safety
    /// `tex` is a texture.
    unsafe fn frame_count(&self, tex: usize) -> usize {
        self.get(tex, EeGeTexField::FrameCount) as usize
    }

    /// # Safety
    /// `tex` is a texture.
    unsafe fn set(&self, tex: usize, field: EeGeTexField, value: isize) {
        self.op(EeGeManOp::TexSet, tex, field as isize, value, 0);
    }

    /// # Safety
    /// `tex` is a texture.
    unsafe fn set_stage(&self, tex: usize, stage: EeGeTexStage, value: isize) {
        self.op(EeGeManOp::TexSetStage, tex, stage as isize, value, 0);
    }

    /// # Safety
    /// The manager's lock is live.
    unsafe fn enter(&self) {
        self.op(EeGeManOp::LockEnter, self.lock, 0, 0, 0);
    }

    /// # Safety
    /// The manager's lock is live.
    unsafe fn leave(&self) {
        self.op(EeGeManOp::LockLeave, self.lock, 0, 0, 0);
    }

    /// `GEFindTextureFile(path, name, *file)`.
    ///
    /// # Safety
    /// The manager's host is live.
    unsafe fn find(&self, path: usize, name: &[u8], file: &mut usize) -> i32 {
        let name = c_string(name);
        self.op(EeGeManOp::TexFindFile, path, name.as_ptr() as isize, 0, std::ptr::from_mut(file) as isize) as i32
    }

    /// `GEFindCachedTextureFile`: a cached texture's files, the pack's first when it was loaded from there (the
    /// original's when the pack's are gone).
    ///
    /// # Safety
    /// The manager's host is live.
    unsafe fn find_cached(&self, path: usize, name: &[u8], from_pack: bool, file: &mut usize) -> i32 {
        if from_pack {
            if let Some(packed) = with_pack(|k| k.pack_name(name)) {
                let packed = buffered(packed, PACK_NAME_CAPACITY);
                if self.find(path, &packed[..packed.len() - 1], file) == OK {
                    return OK;
                }
            }
        }
        self.find(path, name, file)
    }

    /// `SetTexturePackSizes`: a texture just loaded from the pack with `mips` more levels dropped than the caller asked.
    ///
    /// # Safety
    /// `tex` is a texture.
    unsafe fn set_pack_sizes(&self, tex: usize, mips: i32) {
        self.set(tex, EeGeTexField::FromPack, 1);
        self.set(tex, EeGeTexField::PackMipLevels, mips as isize);
        let drop = self.get(tex, EeGeTexField::NumMipLevelsToDrop) as u32;
        let (new_drop, shift) = with_pack(|k| k.pack_sizes(drop, mips));
        self.set(tex, EeGeTexField::NumMipLevelsToDrop, new_drop as isize);
        self.op(EeGeManOp::TexSetLogicalShift, tex, shift as isize, 0, 0);
    }

    /// `GETexture::Load(file, *description, mScreen, ...)`.
    ///
    /// # Safety
    /// `tex` is a texture.
    unsafe fn load_texture(
        &self,
        tex: usize,
        file: usize,
        description: &mut EeGeSurfaceDescription,
        mipmaps: bool,
        drop: i32,
        frame_format: u32,
    ) -> i32 {
        let args = EeGeTexLoad {
            file: file as *mut c_void,
            description,
            create_mipmaps: mipmaps,
            num_mip_levels_to_drop: drop,
            frame_format,
        };
        self.op(EeGeManOp::TexLoad, tex, std::ptr::from_ref(&args) as isize, self.screen as isize, 0) as i32
    }

    /// The constructor: no screen, no textures, the path referenced, then the lock.
    ///
    /// # Safety
    /// `host` is valid for `owner` from now until `destroy`.
    pub unsafe fn create(host: EeGeManHostFn, owner: *mut c_void, path: usize) -> *mut Self {
        let mut mgr = Box::new(Self {
            host,
            owner,
            textures: BTreeMap::new(),
            lock: 0,
            path,
            screen: 0,
            footprint: 0,
            direct: false,
        });
        if path != 0 {
            mgr.op(EeGeManOp::PathReference, path, 0, 0, 0);
        }
        let mut lock: usize = 0;
        let created = mgr.op(EeGeManOp::LockCreate, 0, std::ptr::from_mut(&mut lock) as isize, 0, 0);
        mgr.op(EeGeManOp::LockVerify, 0, created, 0, 0);
        mgr.lock = lock;
        Box::into_raw(mgr)
    }

    /// The destructor: every unreferenced texture removed, the path released, the lock destroyed, the object freed.
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        let mut mgr = Box::from_raw(p);
        mgr.remove_all();
        if mgr.path != 0 {
            mgr.op(EeGeManOp::PathDereference, mgr.path, 0, 0, 0);
        }
        mgr.op(EeGeManOp::LockDestroy, mgr.lock, 0, 0, 0);
    }

    /// `DumpAllLoadedMedia`: the heading and each cached texture's line, in name order.
    ///
    /// # Safety
    /// `file` is the host's.
    pub unsafe fn dump(&self, file: usize) {
        self.enter();
        self.op(EeGeManOp::DumpText, file, TEXTURE_DUMP_HEADER.as_ptr() as isize, 0, 0);
        let mut at: Option<Vec<u8>> = None;
        while let Some((key, tex)) = next_after(&self.textures, at.as_deref()) {
            let count = self.op(EeGeManOp::RefCount, tex, 0, 0, 0) as i32;
            let line = dump_line("texture", &key, count);
            self.op(EeGeManOp::DumpText, file, line.as_ptr() as isize, 0, 0);
            at = Some(key);
        }
        self.leave();
    }

    /// `LoadTexture`: the cached texture of the name's stem, else its files found (the pack's first when the
    /// description allows it) and loaded; 0 when there are none or they do not load.
    ///
    /// # Safety
    /// `name` is NUL-terminated; `t` is valid.
    pub unsafe fn load(&mut self, name: *const c_char, t: &EeGeTextureDescription) -> usize {
        self.enter();
        let name = c_bytes(name);
        let stem = name[..managers::texture_stem(name)].to_vec();
        let mut tex = self.textures.get(&stem).copied().unwrap_or(0);
        if tex == 0 {
            let mut file: usize = 0;
            let path = self.path;
            let mut from_pack = false;
            if t.use_texture_pack {
                if let Some(packed) = with_pack(|k| k.enabled_pack_name(&stem)) {
                    let packed = buffered(packed, PACK_NAME_CAPACITY);
                    from_pack = self.find(path, &packed[..packed.len() - 1], &mut file) == OK;
                }
            }
            let found = if from_pack { OK } else { self.find(path, &stem, &mut file) };
            if found == OK {
                let mut description = EeGeSurfaceDescription::default();
                surface_description_for(t, &mut description);
                tex = self.op(EeGeManOp::TexNew, 0, 0, 0, 0) as usize;
                let (pack_drop, drop, mipmaps) =
                    with_pack(|k| k.load_plan(t.create_mipmaps, t.num_mip_levels_to_drop, from_pack));
                if self.load_texture(tex, file, &mut description, mipmaps, drop, t.frame_format) == OK {
                    if from_pack {
                        self.set_pack_sizes(tex, pack_drop);
                        let logged = c_string(&stem);
                        self.op(EeGeManOp::TexPackLog, tex, logged.as_ptr() as isize, drop as isize, 0);
                    }
                    self.textures.insert(stem, tex);
                    let size = self.op(EeGeManOp::TexAllocatedSize, tex, 0, 0, 0) as u32;
                    self.footprint = self.footprint.wrapping_add(size);
                    self.set(tex, EeGeTexField::IsManaged, 1);
                } else {
                    self.op(EeGeManOp::BaseDereference, tex, 0, 0, 0);
                    tex = 0;
                }
                self.op(EeGeManOp::TexFreeFile, file, 0, 0, 0);
            }
        }
        self.leave();
        tex
    }

    /// `MakeTexture`: `surface` in a new cached texture named by the made textures' counter, modulating, clamped,
    /// point MIP filtered.
    ///
    /// # Safety
    /// `surface` is the host's.
    pub unsafe fn make(&mut self, surface: usize) -> usize {
        self.enter();
        let tex = self.op(EeGeManOp::TexNewFromSurface, surface, 0, 0, 0) as usize;
        let name = buffered(managers::next_made_texture_name(), MADE_NAME_CAPACITY);
        self.textures.insert(name[..name.len() - 1].to_vec(), tex);
        self.set_stage(tex, EeGeTexStage::AlphaMode, STAGE_OP_MODULATE);
        self.set_stage(tex, EeGeTexStage::ColorMode, STAGE_OP_MODULATE);
        self.set_stage(tex, EeGeTexStage::MinFilterMode, 1);
        self.set_stage(tex, EeGeTexStage::MagFilterMode, 1);
        self.set_stage(tex, EeGeTexStage::MipFilterMode, MIP_FILTER_POINT);
        self.set_stage(tex, EeGeTexStage::MipMapBias, 0.0f32.to_bits() as isize);
        self.set_stage(tex, EeGeTexStage::TextureAddressingMode, ADDRESSING_CLAMP);
        self.set(tex, EeGeTexField::IsManaged, 1);
        self.leave();
        tex
    }

    /// `PromoteTexture`: the texture marked promoted; always OK.
    ///
    /// # Safety
    /// `tex` is a texture.
    pub unsafe fn promote(&self, tex: usize) -> i32 {
        self.set(tex, EeGeTexField::Promoted, 1);
        OK
    }

    /// `ReloadTexture`: the cached texture of exactly that name loaded again from its files (its pack's when it came
    /// from there); 3 when it is not cached.
    ///
    /// # Safety
    /// `name` is NUL-terminated; `t` is valid.
    pub unsafe fn reload(&mut self, name: *const c_char, t: &EeGeTextureDescription) -> i32 {
        self.enter();
        let name = c_bytes(name).to_vec();
        let mut result;
        if let Some(&tex) = self.textures.get(&name) {
            let mut file: usize = 0;
            let path = self.path;
            let cached_from_pack = self.get(tex, EeGeTexField::FromPack) != 0;
            result = self.find_cached(path, &name, cached_from_pack, &mut file);
            if result == OK {
                let mut description = EeGeSurfaceDescription::default();
                surface_description_for(t, &mut description);
                let size = self.op(EeGeManOp::TexAllocatedSize, tex, 0, 0, 0) as u32;
                self.footprint = self.footprint.wrapping_sub(size);
                let from_pack = self.get(tex, EeGeTexField::FromPack) != 0;
                let pack_drop = self.get(tex, EeGeTexField::PackMipLevels) as i32;
                let mipmaps = t.create_mipmaps || (from_pack && self.get(tex, EeGeTexField::CreateMipMaps) != 0);
                result = self.load_texture(
                    tex,
                    file,
                    &mut description,
                    mipmaps,
                    t.num_mip_levels_to_drop.wrapping_add(pack_drop),
                    t.frame_format,
                );
                if result == OK && from_pack {
                    self.set_pack_sizes(tex, pack_drop);
                }
                if result == OK {
                    let size = self.op(EeGeManOp::TexAllocatedSize, tex, 0, 0, 0) as u32;
                    self.footprint = self.footprint.wrapping_add(size);
                }
                // the original's file Close result (always kErrorOK for the in-memory file it read)
                result = OK;
                self.op(EeGeManOp::TexFreeFile, file, 0, 0, 0);
            }
        } else {
            result = NOT_FOUND;
        }
        self.leave();
        result
    }

    /// `RefreshAllTextures`: every cached texture loaded again from its files (or its surface recreated when they are
    /// gone), its frames' stage settings applied to it again; the last result. One surface description and one frame
    /// list serve every texture, as the original's locals did.
    ///
    /// # Safety
    /// The manager's host and cached textures are live.
    pub unsafe fn refresh_all(&mut self) -> i32 {
        let mut result = OK;
        let mut frames: Vec<usize> = Vec::new();
        let mut description = EeGeSurfaceDescription::default();
        self.enter();
        let mut at: Option<Vec<u8>> = None;
        while let Some((key, tex)) = next_after(&self.textures, at.as_deref()) {
            let mut file: usize = 0;
            let path = self.path;
            let cached_from_pack = self.get(tex, EeGeTexField::FromPack) != 0;
            if self.find_cached(path, &key, cached_from_pack, &mut file) == OK {
                self.op(EeGeManOp::TexSurfaceDescription, tex, std::ptr::from_mut(&mut description) as isize, 0, 0);
                if self.frame_count(tex) > 1 {
                    if self.frame_count(tex) > frames.len() {
                        frames.resize(self.frame_count(tex), 0);
                    }
                    let mut i = 1;
                    while i < self.frame_count(tex) {
                        frames[i] = self.op(EeGeManOp::TexFrame, tex, i as isize, 0, 0) as usize;
                        self.op(EeGeManOp::TexReference, frames[i], 0, 0, 0);
                        i += 1;
                    }
                }
                let from_pack = self.get(tex, EeGeTexField::FromPack) != 0;
                let pack_drop = self.get(tex, EeGeTexField::PackMipLevels) as i32;
                let mipmaps = self.get(tex, EeGeTexField::CreateMipMaps) != 0;
                let drop = (self.get(tex, EeGeTexField::NumMipLevelsToDrop) as i32).wrapping_add(pack_drop);
                let frame_format = self.get(tex, EeGeTexField::FrameFormat) as u32;
                if self.load_texture(tex, file, &mut description, mipmaps, drop, frame_format) == OK && from_pack {
                    self.set_pack_sizes(tex, pack_drop);
                }
                if self.frame_count(tex) > 1 {
                    let mut i = 1;
                    while i < self.frame_count(tex) {
                        // a frame past the list (a reload that added frames) was the original's stale read
                        let frame = frames.get(i).copied().unwrap_or(0);
                        for stage in [
                            EeGeTexStage::AlphaMode,
                            EeGeTexStage::ColorMode,
                            EeGeTexStage::MagFilterMode,
                            EeGeTexStage::MinFilterMode,
                            EeGeTexStage::MipFilterMode,
                            EeGeTexStage::MipMapBias,
                            EeGeTexStage::TextureAddressingMode,
                        ] {
                            let value = self.op(EeGeManOp::TexStage, frame, stage as isize, 0, 0);
                            self.set_stage(tex, stage, value);
                        }
                        self.op(EeGeManOp::TexDereference, frame, 0, 0, 0);
                        i += 1;
                    }
                }
                // the original's file Close result (always kErrorOK for the in-memory file it read)
                result = OK;
                self.op(EeGeManOp::TexFreeFile, file, 0, 0, 0);
            } else {
                let screen = self.screen;
                result = self.op(EeGeManOp::TexRecreate, tex, screen as isize, 0, 0) as i32;
            }
            at = Some(key);
        }
        self.leave();
        result
    }

    /// The cache's removal of `tex` (named `key`) at its reference count: released and uncached when the cache's
    /// reference is the last; the decision's result.
    ///
    /// # Safety
    /// `tex` is a live texture.
    unsafe fn remove_entry(&mut self, key: &[u8], tex: usize) -> i32 {
        let count = self.op(EeGeManOp::RefCount, tex, 0, 0, 0) as u32;
        let (remove, result) = managers::remove_decision(count);
        if remove {
            let size = self.op(EeGeManOp::TexAllocatedSize, tex, 0, 0, 0) as u32;
            self.footprint = self.footprint.wrapping_sub(size);
            self.op(EeGeManOp::BaseDereference, tex, 0, 0, 0);
            self.textures.remove(key);
        }
        result
    }

    /// `RemoveAllTextures`: every texture nobody else references released; 5 when some are still in use.
    ///
    /// # Safety
    /// The manager's host and cached textures are live.
    pub unsafe fn remove_all(&mut self) -> i32 {
        let mut result = OK;
        self.enter();
        let mut at: Option<Vec<u8>> = None;
        while let Some((key, tex)) = next_after(&self.textures, at.as_deref()) {
            let decision = self.remove_entry(&key, tex);
            if decision != OK {
                result = decision;
            }
            at = Some(key);
        }
        self.leave();
        result
    }

    /// `RemoveTexture`: `tex` released if nobody else references it; 3 when it is not cached, 5 when in use.
    ///
    /// # Safety
    /// The manager's host and cached textures are live.
    pub unsafe fn remove(&mut self, tex: usize) -> i32 {
        let mut result = NOT_FOUND;
        self.enter();
        let mut at: Option<Vec<u8>> = None;
        while let Some((key, cached)) = next_after(&self.textures, at.as_deref()) {
            if cached == tex {
                result = self.remove_entry(&key, tex);
                break;
            }
            at = Some(key);
        }
        self.leave();
        result
    }

    /// `SetTexturePath`: the old path released, the new one held.
    ///
    /// # Safety
    /// `path` is a live path or 0.
    pub unsafe fn set_path(&mut self, path: usize) {
        let old = self.path;
        if old != 0 {
            self.op(EeGeManOp::PathDereference, old, 0, 0, 0);
        }
        self.path = path;
        if path != 0 {
            self.op(EeGeManOp::PathReference, path, 0, 0, 0);
        }
    }

    /// `UpdateMIPFilterMode`: the MIP filter of every cached texture that MIP filters.
    ///
    /// # Safety
    /// The manager's host and cached textures are live.
    pub unsafe fn update_mip_filter(&self, mode: u32) {
        self.enter();
        let mut at: Option<Vec<u8>> = None;
        while let Some((key, tex)) = next_after(&self.textures, at.as_deref()) {
            if self.op(EeGeManOp::TexStage, tex, EeGeTexStage::MipFilterMode as isize, 0, 0) != 0 {
                self.set_stage(tex, EeGeTexStage::MipFilterMode, mode as isize);
            }
            at = Some(key);
        }
        self.leave();
    }
}

/// `GETextureManager::GETextureManager(path)`: the object of the C++ manager `owner`.
///
/// # Safety
/// `host` serves `owner` until `ee_ge_texman_free`.
pub unsafe fn ee_ge_texman_new(host: EeGeManHostFn, owner: *mut c_void, path: *mut c_void) -> *mut EeGeTextureManager {
    let p = EeGeTextureManager::create(host, owner, path as usize);
    (*p).direct = true;
    p
}

/// `~GETextureManager`.
///
/// # Safety
/// `p` is from `ee_ge_texman_new` (freed).
pub unsafe fn ee_ge_texman_free(p: *mut EeGeTextureManager) {
    EeGeTextureManager::destroy(p)
}

/// `DumpAllLoadedMedia(file)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_dump(p: *mut EeGeTextureManager, file: *mut c_void) {
    (*p).dump(file as usize)
}

/// `GetMemoryFootprint`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_footprint(p: *mut EeGeTextureManager) -> u32 {
    (*p).footprint
}

/// `GetScreen`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_screen(p: *mut EeGeTextureManager) -> *mut c_void {
    (*p).screen as *mut c_void
}

/// `SetScreen(screen)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_set_screen(p: *mut EeGeTextureManager, screen: *mut c_void) {
    (*p).screen = screen as usize
}

/// `GetTexturePath`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_path(p: *mut EeGeTextureManager) -> *mut c_void {
    (*p).path as *mut c_void
}

/// `GetTextureCount`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_count(p: *mut EeGeTextureManager) -> u32 {
    (&*p).textures.len() as u32
}

/// `GetTextureAt(index)`: the cache's texture at `index` in name order (NULL past the end).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_at(p: *mut EeGeTextureManager, index: u32) -> *mut c_void {
    (&*p).textures.values().nth(index as usize).copied().unwrap_or(0) as *mut c_void
}

/// `LoadTexture(name, description)`.
///
/// # Safety
/// `p` is live; `name` is NUL-terminated; `description` is valid.
pub unsafe fn ee_ge_texman_load(
    p: *mut EeGeTextureManager,
    name: *const c_char,
    description: *const EeGeTextureDescription,
) -> *mut c_void {
    (*p).load(name, &*description) as *mut c_void
}

/// `MakeTexture(surface)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_make(p: *mut EeGeTextureManager, surface: *mut c_void) -> *mut c_void {
    (*p).make(surface as usize) as *mut c_void
}

/// `PromoteTexture(texture)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_promote(p: *mut EeGeTextureManager, texture: *mut c_void) -> i32 {
    (*p).promote(texture as usize)
}

/// `RefreshAllTextures`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_refresh_all(p: *mut EeGeTextureManager) -> i32 {
    (*p).refresh_all()
}

/// `ReloadTexture(name, description)`.
///
/// # Safety
/// `p` is live; `name` is NUL-terminated; `description` is valid.
pub unsafe fn ee_ge_texman_reload(
    p: *mut EeGeTextureManager,
    name: *const c_char,
    description: *const EeGeTextureDescription,
) -> i32 {
    (*p).reload(name, &*description)
}

/// `RemoveAllTextures`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_remove_all(p: *mut EeGeTextureManager) -> i32 {
    (*p).remove_all()
}

/// `RemoveTexture(texture)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_remove(p: *mut EeGeTextureManager, texture: *mut c_void) -> i32 {
    (*p).remove(texture as usize)
}

/// `SetTexturePath(path)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_set_path(p: *mut EeGeTextureManager, path: *mut c_void) {
    (*p).set_path(path as usize)
}

/// `UpdateMIPFilterMode(mode)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_texman_update_mip_filter(p: *mut EeGeTextureManager, mode: u32) {
    (*p).update_mip_filter(mode)
}

#[cfg(test)]
#[path = "texobj_tests.rs"]
mod tests;
