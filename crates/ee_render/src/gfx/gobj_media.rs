//! `EEGraphicObject`'s media (EEGraphicObject.cpp 0xd85ed LoadMedia, 0xd907e UnloadMedia, 0xd8b09 LoadTexture,
//! 0xd76a1 CollectParts; the graphics + LLE cluster's third round): the first use loads the shared model, the shadow
//! model and texture, each part's texture and model (the animated parts that share frames with the frames their
//! model shares), the parts' tag points (tags.rs), the sounds and the part scan; the last use releases them in the
//! original's order.
//!
//! The object is the C++ `EEGraphicObject` (its members read and written in place through the registered layout,
//! effect_reads.rs); the models are the model cache's (R4.5b step 6: its load and references, the objects holding
//! their handles); the textures are the renderer's (R4.5b step 5: the host's load, `texture_files`' decisions and
//! the stage settings, a use each given back at the unload), held as ids. The C++ keeps the media lock
//! (`EEMediaAcquire` / `EEMediaRelease` around these calls) and what [`EeGfxGobjHost`] answers: the sounds' virtual
//! `LoadMedia` / `UnloadMedia` and the part lists (`EETurretPart`, `EEOrbital`, `EEWheel` are C++ objects other
//! code reads).

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};

use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_data::tables::{graphic_frame_maps, EeDataGraphicObjectFields, GraphicFramePart, EE_DATA_GRAPHIC_STATES};

use crate::ge::cppobj;
use crate::gfx::effect_orbit::is_orbital_name;
use crate::gfx::effect_reads::{layout, EeGfxObjectLayout};
use crate::gfx::raster::{EeGfxTextureLoad, ADDRESSING_WRAP, MIP_FILTER_POINT, STAGE_OP_MODULATE};
use crate::gfx::tags::{ee_gfx_tags_free, ee_gfx_tags_new, CacheModels, EeGfxGraphicTags, EeGfxTagList, ScanPoints};
use crate::model_cache::cache;
use crate::renderer::textures::AnimatedTextureId;
use ee_sim::geom::model_handle::ModelHandle;

/// The parts of a graphic object (`EEGraphicObject::mModels`, `mTextures`, the names, the sounds).
const PARTS: usize = EE_DATA_GRAPHIC_STATES;

/// The C++ calls of the load and unload (EEGraphicObject.cpp).
#[derive(Clone, Copy)]
pub struct EeGfxGobjHost {
    /// `sound->LoadMedia()` (an `EESoundObject*`, the `EEMedia` virtual)
    pub sound_load: fn(sound: *mut c_void),
    /// `sound->UnloadMedia()`
    pub sound_unload: fn(sound: *mut c_void),
    /// `mTurretParts.push_back(new EETurretPart(position, transformation, model))`
    pub add_turret: fn(object: *mut c_void, position: &Ge3DPoint, at: &GeTransformation, model: ModelHandle),
    /// `mOrbitals.push_back(new EEOrbital(model))`
    pub add_orbital: fn(object: *mut c_void, model: ModelHandle),
    /// `EEIsWheelModel(model)`, then `mWheels.push_back(new EEWheel(model))` when it is; whether it was
    pub add_wheel: fn(object: *mut c_void, model: ModelHandle) -> bool,
    /// The orbitals, turret parts and wheels deleted and their lists emptied (in that order)
    pub clear_parts: fn(object: *mut c_void),
    /// The renderer's texture `name` loaded as `load` asks (`gTextureManager->LoadTexture` and the stage settings
    /// made on it): one use of it; None when its file is not found
    pub load_texture: fn(name: &str, load: &EeGfxTextureLoad) -> Option<AnimatedTextureId>,
    /// One use of a texture `load_texture` loaded given back (`Dereference`)
    pub release_texture: fn(texture: AnimatedTextureId),
}

/// One load's world: the data path the models are found on (`gDataPath`, an `FSPath`), the texture settings
/// (`gTexturePixelDepth`, `gTextureMipLevelsToDrop`, `gTrilinearFilter`) and the host.
#[derive(Clone, Copy)]
pub struct EeGfxGobjLoad {
    pub data_path: *mut c_void,
    pub pixel_depth: u32,
    pub mip_levels_to_drop: u32,
    pub trilinear: bool,
    pub host: *const EeGfxGobjHost,
}

// ---- the decisions (no C++ object)

/// The shared-frame maps of the 14 parts (`std::map<unsigned long, long> theFrames[15]`, the shared model's last):
/// each slot's entries in frame order, a frame's first value kept (`std::map::insert`); and each part's slot.
#[allow(clippy::unnecessary_cast)] // c_ulong and c_long are u64 and i64 on LP64
pub fn frame_maps(parts: &[GraphicFramePart<'_>]) -> (Vec<Vec<(u32, i32)>>, Vec<i32>) {
    let mut maps: Vec<BTreeMap<u32, i32>> = vec![BTreeMap::new(); PARTS + 1];
    let slots = graphic_frame_maps(parts, |slot, frame, value| {
        maps[slot as usize].entry(frame).or_insert(value);
    });
    let frames =
        maps.iter().map(|m| m.iter().map(|(&frame, &offset)| (frame as u32, offset as i32)).collect()).collect();
    (frames, slots)
}

/// The parts' texture's mip levels to drop: the record's and the settings' sum (unsigned, as the C++'s mixed sum)
/// while below the record's maximum, else the maximum.
pub fn mip_levels_to_drop(record: i32, settings: u32, maximum: u32) -> i32 {
    let sum = (record as u32).wrapping_add(settings);
    if sum < maximum {
        sum as i32
    } else {
        maximum as i32
    }
}

/// What a model of the part scan is, by its name: a turret part ("turret_", case kept), an orbital ("orbital_cw_"
/// or "orbital_ccw_", any case), else possibly a wheel (the host's `EEIsWheelModel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Turret,
    Orbital,
    Other,
}

pub fn part_kind(name: &[u8]) -> PartKind {
    if name.starts_with(b"turret_") {
        PartKind::Turret
    } else if is_orbital_name(name) {
        PartKind::Orbital
    } else {
        PartKind::Other
    }
}

/// The models the part scan walks.
pub trait PartModels {
    fn name(&self, model: ModelHandle) -> Vec<u8>;
    /// `GetInternalTransform(0)`
    fn internal0(&self, model: ModelHandle) -> GeTransformation;
    /// The sub-models (the empty slots left out).
    fn sub_models(&self, model: ModelHandle) -> Vec<ModelHandle>;
}

/// What the part scan found, in its order.
pub trait PartSink {
    fn turret(&mut self, position: Ge3DPoint, at: &GeTransformation, model: ModelHandle);
    fn orbital(&mut self, model: ModelHandle);
    /// A wheel when the model is one (`EEIsWheelModel`).
    fn maybe_wheel(&mut self, model: ModelHandle);
}

/// `CollectParts(model, parent)` (0xd76a1): the model under the parent's transformation, then its sub-models under
/// that one, depth first.
pub fn collect_parts(
    models: &impl PartModels,
    sink: &mut impl PartSink,
    model: ModelHandle,
    parent: &GeTransformation,
) {
    let at = parent.compose(&models.internal0(model));
    match part_kind(&models.name(model)) {
        PartKind::Turret => sink.turret(at.apply_point(Ge3DPoint::default()), &at, model),
        PartKind::Orbital => sink.orbital(model),
        PartKind::Other => sink.maybe_wheel(model),
    }
    for sub in models.sub_models(model) {
        collect_parts(models, sink, sub, &at);
    }
}

// ---- the C++ object

/// The model cache's nodes as the part scan reads them.
struct CacheParts;

/// The model's record (its facts as loaded: R4.5b step 4).
fn info(model: ModelHandle) -> std::sync::Arc<crate::openformats::model_info::ModelInfo> {
    cache().info(model).unwrap_or_else(crate::openformats::model_info::ModelInfo::constructed)
}

impl PartModels for CacheParts {
    fn name(&self, model: ModelHandle) -> Vec<u8> {
        info(model).name.clone()
    }
    fn internal0(&self, model: ModelHandle) -> GeTransformation {
        info(model).internal(0).unwrap_or(GeTransformation::IDENTITY)
    }
    fn sub_models(&self, model: ModelHandle) -> Vec<ModelHandle> {
        cache().sub_models(model).into_iter().flatten().collect()
    }
}

struct HostParts<'a> {
    object: usize,
    host: &'a EeGfxGobjHost,
}

impl PartSink for HostParts<'_> {
    fn turret(&mut self, position: Ge3DPoint, at: &GeTransformation, model: ModelHandle) {
        (self.host.add_turret)(std::ptr::with_exposed_provenance_mut(self.object), &position, at, model);
    }
    fn orbital(&mut self, model: ModelHandle) {
        (self.host.add_orbital)(std::ptr::with_exposed_provenance_mut(self.object), model);
    }
    fn maybe_wheel(&mut self, model: ModelHandle) {
        (self.host.add_wheel)(std::ptr::with_exposed_provenance_mut(self.object), model);
    }
}

fn c_bytes(text: *const c_char) -> Vec<u8> {
    if text.is_null() {
        return Vec::new();
    }
    // SAFETY: a UString's NUL-terminated text
    unsafe { CStr::from_ptr(text) }.to_bytes().to_vec()
}

/// The object's members through the layout.
#[derive(Clone, Copy)]
struct Obj(usize);

impl Obj {
    fn slot<T>(self, off: u64, i: usize) -> *mut T {
        std::ptr::with_exposed_provenance_mut(self.0 + off as usize + i * std::mem::size_of::<T>())
    }
    /// Member `off`'s element `i` (an array of `T`; 0 for a single member).
    fn read<T: Copy>(self, off: u64, i: usize) -> T {
        // SAFETY: a live object's member of type `T` (the layout's)
        unsafe { std::ptr::read_unaligned(self.slot(off, i)) }
    }
    fn write<T>(self, off: u64, i: usize, value: T) {
        // SAFETY: as read
        unsafe { std::ptr::write_unaligned(self.slot(off, i), value) }
    }
    /// A pointer member's element.
    fn get(self, off: u64, i: usize) -> usize {
        self.read(off, i)
    }
    fn set(self, off: u64, i: usize, value: usize) {
        self.write(off, i, value)
    }
    /// A model member's element (the model cache's, none while unloaded).
    fn model(self, off: u64, i: usize) -> Option<ModelHandle> {
        self.read(off, i)
    }
    fn set_model(self, off: u64, i: usize, model: Option<ModelHandle>) {
        self.write(off, i, model)
    }
    /// A texture member's element (the renderer's texture, none while unloaded).
    fn texture(self, off: u64, i: usize) -> Option<AnimatedTextureId> {
        self.read(off, i)
    }
    fn set_texture(self, off: u64, i: usize, texture: Option<AnimatedTextureId>) {
        self.write(off, i, texture)
    }
    fn fields(self, l: &EeGfxObjectLayout) -> EeDataGraphicObjectFields {
        // SAFETY: the object's record base
        unsafe {
            std::ptr::read_unaligned(std::ptr::with_exposed_provenance::<EeDataGraphicObjectFields>(
                self.0 + l.gobj_fields as usize,
            ))
        }
    }
    fn point(self, off: u64) -> *mut Ge3DPoint {
        std::ptr::with_exposed_provenance_mut(self.0 + off as usize)
    }
}

/// A `UString*` name's text and whether it has one (`name != NULL && name->GetLength() > 0`).
fn name_text(name: usize) -> Option<*const c_char> {
    if name == 0 {
        return None;
    }
    // SAFETY: a live UString
    unsafe { (cppobj::str_length(name) > 0).then(|| cppobj::str_text(name)) }
}

/// `gModelManager->LoadModel(name, shared)` (the model cache's load), its result referenced for the object.
fn load_model(load: &EeGfxGobjLoad, name: *const c_char, shared: &[(u32, i32)]) -> Option<ModelHandle> {
    let model = cache().load(load.data_path as usize, &c_bytes(name), shared)?;
    cache().reference(model);
    Some(model)
}

/// `LoadTexture(name, slot, description, drawn)` (0xd8b09): the renderer's texture loaded into an empty slot (a use
/// of it), modulated, filtered, biased, wrapped (`load`).
fn load_texture(host: &EeGfxGobjHost, obj: Obj, off: u64, i: usize, name: usize, load: &EeGfxTextureLoad) {
    if obj.texture(off, i).is_some() {
        return;
    }
    let Some(text) = name_text(name) else { return };
    let name = String::from_utf8_lossy(&c_bytes(text)).into_owned();
    obj.set_texture(off, i, (host.load_texture)(&name, load));
}

/// The texture load and stage settings of the object's textures: `has_alpha`, the MIP chain and drop given, modulated,
/// bilinear (trilinear with the setting), biased by `bias`, wrapped.
fn texture_load(load: &EeGfxGobjLoad, has_alpha: bool, mip_maps: bool, drop: i32, bias: f32) -> EeGfxTextureLoad {
    EeGfxTextureLoad {
        pixel_depth: load.pixel_depth,
        mip_levels_to_drop: drop as u32,
        frame_format: 0,
        volatility: 1,
        use_pack: true,
        has_alpha,
        mip_maps,
        alpha_mode: STAGE_OP_MODULATE,
        color_mode: STAGE_OP_MODULATE,
        min_filter: 1,
        mag_filter: 1,
        mip_filter: if load.trilinear { MIP_FILTER_LINEAR } else { MIP_FILTER_POINT },
        mip_bias: bias,
        addressing: ADDRESSING_WRAP,
    }
}

/// `kMipFilterLinear`.
const MIP_FILTER_LINEAR: u32 = 2;

/// `EEGraphicObject::LoadMedia`'s first load (the C++ runs it under the database lock, `EEMediaAcquire`): 0, or 9
/// when a model failed.
///
/// # Safety
/// `object` is a live `EEGraphicObject` of the registered layout; `load` and its host are valid; the managers live.
pub unsafe fn ee_gfx_gobj_load(object: *mut c_void, load: *const EeGfxGobjLoad) -> i32 {
    let l = layout();
    // SAFETY: the caller's contract
    let load = unsafe { &*load };
    // SAFETY: the caller's contract
    let host = unsafe { &*load.host };
    let obj = Obj(object as usize);
    let f = obj.fields(l);
    let mut result = 0;
    if obj.get(l.gobj_tags, 0) == 0 {
        obj.set(l.gobj_tags, 0, ee_gfx_tags_new() as usize);
    }
    // the texture-frame maps of the animated parts that share frames, by model (ee_data tables.rs)
    let names: Vec<Vec<u8>> = (0..PARTS)
        .map(|i| {
            let n = obj.get(l.gobj_model_names, i);
            // SAFETY: a live UString
            if n == 0 {
                Vec::new()
            } else {
                c_bytes(unsafe { cppobj::str_text(n) })
            }
        })
        .collect();
    let parts: Vec<GraphicFramePart<'_>> = (0..PARTS)
        .map(|i| GraphicFramePart {
            frame_count: f.mFrameCounts[i],
            shares: f.mSharesFrames[i],
            start: f.mStartFrames[i],
            last: f.mLastFrames[i],
            model: (obj.get(l.gobj_model_names, i) != 0).then_some(names[i].as_slice()),
        })
        .collect();
    let (frames, slots) = frame_maps(&parts);
    if obj.model(l.gobj_model, 0).is_none() {
        if let Some(name) = name_text(obj.get(l.gobj_file_name, 0)) {
            obj.set_model(l.gobj_model, 0, load_model(load, name, &frames[PARTS]));
        }
    }
    if obj.model(l.gobj_shadow_model, 0).is_none() {
        if let Some(name) = name_text(obj.get(l.gobj_shadow_model_name, 0)) {
            let model = load_model(load, name, &[]);
            obj.set_model(l.gobj_shadow_model, 0, model);
            if model.is_none() {
                result = 9;
            }
        }
    }
    let bias = f.mMipMapBias;
    let drop = mip_levels_to_drop(f.mNumMipLevelsToDrop, load.mip_levels_to_drop, f.mMaxMipLevelsToDrop);
    let d = texture_load(load, f.mHasAlpha, f.mCreateMipMaps, drop, bias);
    let shadow = texture_load(load, true, true, 0, bias);
    let texture_name = obj.get(l.gobj_texture_name, 0);
    if texture_name != 0 {
        load_texture(host, obj, l.gobj_texture, 0, texture_name, &d);
    }
    let shadow_name = obj.get(l.gobj_shadow_texture_name, 0);
    if shadow_name != 0 {
        load_texture(host, obj, l.gobj_shadow_texture, 0, shadow_name, &shadow);
    }
    let identity = GeTransformation::IDENTITY;
    for part in 0..PARTS {
        let texture_name = obj.get(l.gobj_texture_names, part);
        let shared_texture = obj.texture(l.gobj_texture, 0);
        if name_text(texture_name).is_some() {
            load_texture(host, obj, l.gobj_textures, part, texture_name, &d);
        } else if shared_texture.is_some() {
            // the shared texture (its use is the shared slot's: a part without a name of its own takes none)
            obj.set_texture(l.gobj_textures, part, shared_texture);
        }
        let shared_model = obj.model(l.gobj_model, 0);
        if let Some(name) = name_text(obj.get(l.gobj_model_names, part)) {
            let shares = f.mFrameCounts[part] > 4 && f.mSharesFrames[part];
            let shared: &[(u32, i32)] = if shares { &frames[slots[part] as usize] } else { &[] };
            let model = load_model(load, name, shared);
            obj.set_model(l.gobj_models, part, model);
            if model.is_none() {
                result = 9;
            }
        } else if let Some(shared_model) = shared_model {
            cache().reference(shared_model);
            obj.set_model(l.gobj_models, part, Some(shared_model));
        } else {
            obj.set_model(l.gobj_models, part, None);
        }
        // the part's tag points, colour groups and points (tags.rs: CollectTagPoints 0xd8bb2)
        if let Some(model) = obj.model(l.gobj_models, part) {
            // SAFETY: the store, the models and the object's points and lists
            unsafe {
                let tags = &mut *std::ptr::with_exposed_provenance_mut::<EeGfxGraphicTags>(obj.get(l.gobj_tags, 0));
                let default_point = obj.point(l.gobj_default_point);
                let top = obj.point(l.gobj_top_point);
                let bar = obj.point(l.gobj_bar);
                let mut out = ScanPoints { default_point: *default_point, top: *top, bar: *bar };
                let part0 = obj.model(l.gobj_models, 0);
                tags.collect(&CacheModels(cache()), part, model, &identity, part0, f.mLastFrames[5], &mut out);
                *default_point = out.default_point;
                *top = out.top;
                *bar = out.bar;
                *obj.slot::<*mut EeGfxTagList>(l.gobj_tag_points, part) = tags.weapon_ptr(part);
            }
        }
    }
    for part in 0..PARTS {
        for off in [l.gobj_sounds1, l.gobj_sounds2] {
            let sound = obj.get(off, part);
            if sound != 0 {
                (host.sound_load)(std::ptr::with_exposed_provenance_mut(sound));
            }
        }
    }
    if let Some(shared_model) = obj.model(l.gobj_model, 0) {
        collect_parts(&CacheParts, &mut HostParts { object: obj.0, host }, shared_model, &identity);
    }
    result
}

/// `EEGraphicObject::UnloadMedia`'s last unload (the C++ runs it under the database lock, `EEMediaRelease`): the
/// shadow model, each part's texture, weapon list and model, the tag store, the shared model and texture, the
/// shadow texture, the sounds, the parts.
///
/// # Safety
/// `object` is a live `EEGraphicObject` of the registered layout; `host` is valid.
pub unsafe fn ee_gfx_gobj_unload(object: *mut c_void, host: *const EeGfxGobjHost) {
    let l = layout();
    // SAFETY: the caller's contract
    let host = unsafe { &*host };
    let obj = Obj(object as usize);
    if let Some(shadow) = obj.model(l.gobj_shadow_model, 0) {
        cache().dereference(shadow);
        obj.set_model(l.gobj_shadow_model, 0, None);
    }
    let tags: *mut EeGfxGraphicTags = std::ptr::with_exposed_provenance_mut(obj.get(l.gobj_tags, 0));
    for i in 0..PARTS {
        // a part's own texture's use given back (one sharing the shared texture took none)
        if let Some(texture) = obj.texture(l.gobj_textures, i) {
            if name_text(obj.get(l.gobj_texture_names, i)).is_some() {
                (host.release_texture)(texture);
            }
            obj.set_texture(l.gobj_textures, i, None);
        }
        if !tags.is_null() {
            // SAFETY: the store and its live models
            unsafe { (*tags).clear_weapon(&CacheModels(cache()), i) };
        }
        obj.set(l.gobj_tag_points, i, 0);
        if let Some(model) = obj.model(l.gobj_models, i) {
            cache().dereference(model);
            obj.set_model(l.gobj_models, i, None);
        }
    }
    // the kinds' lists (by kind, then by model), the colour groups and the attack points (tags.rs)
    // SAFETY: the store (or NULL), not used again
    unsafe { ee_gfx_tags_free(tags) };
    obj.set(l.gobj_tags, 0, 0);
    if let Some(model) = obj.model(l.gobj_model, 0) {
        cache().dereference(model);
        obj.set_model(l.gobj_model, 0, None);
    }
    for off in [l.gobj_texture, l.gobj_shadow_texture] {
        if let Some(texture) = obj.texture(off, 0) {
            (host.release_texture)(texture);
            obj.set_texture(off, 0, None);
        }
    }
    for part in 0..PARTS {
        for off in [l.gobj_sounds1, l.gobj_sounds2] {
            let sound = obj.get(off, part);
            if sound != 0 {
                (host.sound_unload)(std::ptr::with_exposed_provenance_mut(sound));
            }
        }
    }
    (host.clear_parts)(object);
}

#[cfg(test)]
#[path = "gobj_media_tests.rs"]
mod tests;
