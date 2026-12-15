//! `EEGraphicObject`'s media (EEGraphicObject.cpp 0xd85ed LoadMedia, 0xd907e UnloadMedia, 0xd8b09 LoadTexture,
//! 0xd76a1 CollectParts; the graphics + LLE cluster's third round): the first use loads the shared model, the shadow
//! model and texture, each part's texture and model (the animated parts that share frames with the frames their
//! model shares), the parts' tag points (tags.rs), the sounds and the part scan; the last use releases them in the
//! original's order.
//!
//! The game lends the renderer only the fields touched during a load or unload.
//! Part lists, model handles, texture IDs and tag storage stay with the allocation.

use std::collections::BTreeMap;
use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_data::tables::{graphic_frame_maps, EeDataGraphicObjectFields, GraphicFramePart, EE_DATA_GRAPHIC_STATES};

use crate::gfx::effect_orbit::is_orbital_name;
use crate::gfx::raster::{EeGfxTextureLoad, ADDRESSING_WRAP, MIP_FILTER_POINT, STAGE_OP_MODULATE};
use crate::gfx::tags::{CacheModels, EeGfxGraphicTags, ScanPoints};
use crate::model_cache::cache;
use crate::renderer::textures::AnimatedTextureId;
use ee_sim::geom::graphic_store::{EeOrbital, EeTurretPart, GraphicParts};
use ee_sim::geom::model_handle::ModelHandle;
use ee_sim::world::unit_fields::EeUnitsWheel;

/// The parts of a graphic object (`EEGraphicObject::mModels`, `mTextures`, the names, the sounds).
const PARTS: usize = EE_DATA_GRAPHIC_STATES;

/// Media fields lent to the renderer during the exclusive step of acquire or release.
/// The use counter remains borrowed by the game and is deliberately outside this view.
pub struct GraphicMedia<'a> {
    pub fields: &'a EeDataGraphicObjectFields,
    pub tags: &'a mut Option<Box<EeGfxGraphicTags>>,
    pub default_point: &'a mut Ge3DPoint,
    pub top_point: &'a mut Ge3DPoint,
    pub bar: &'a mut Ge3DPoint,
    pub model_name: &'a [u8],
    pub texture_name: &'a [u8],
    pub shadow_model_name: &'a [u8],
    pub shadow_texture_name: &'a [u8],
    pub model_names: [&'a [u8]; PARTS],
    pub texture_names: [&'a [u8]; PARTS],
    pub textures: &'a mut [Option<AnimatedTextureId>; PARTS],
    pub models: &'a mut [Option<ModelHandle>; PARTS],
    pub model: &'a mut Option<ModelHandle>,
    pub texture: &'a mut Option<AnimatedTextureId>,
    pub shadow_model: &'a mut Option<ModelHandle>,
    pub shadow_texture: &'a mut Option<AnimatedTextureId>,
    pub sounds: [&'a [usize; PARTS]; 2],
}

impl GraphicMedia<'_> {
    fn visit_sounds(&self, visit: fn(usize)) {
        for part in 0..PARTS {
            for sounds in self.sounds {
                let sound = sounds[part];
                if sound != 0 {
                    visit(sound);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct EeGfxGobjHost {
    pub sound_load: fn(usize),
    pub sound_unload: fn(usize),
    /// The renderer's texture `name` loaded as `load` asks (`gTextureManager->LoadTexture` and the stage settings
    /// made on it): one use of it; None when its file is not found
    pub load_texture: fn(name: &str, load: &EeGfxTextureLoad) -> Option<AnimatedTextureId>,
    /// One use of a texture `load_texture` loaded given back (`Dereference`)
    pub release_texture: fn(texture: AnimatedTextureId),
}

/// One load's world: the data path the models are found on (`gDataPath`, an `FSPath`), the texture settings
/// (`gTexturePixelDepth`, `gTextureMipLevelsToDrop`, `gTrilinearFilter`) and the host.
#[derive(Clone, Copy)]
pub struct EeGfxGobjLoad<'a> {
    pub collision: &'a ee_sim::geom::collision::CollisionStore,
    pub data_path: *mut c_void,
    pub pixel_depth: u32,
    pub mip_levels_to_drop: u32,
    pub trilinear: bool,
    pub host: &'a EeGfxGobjHost,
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

impl PartSink for GraphicParts {
    fn turret(
        &mut self,
        position: ee_base::math::types::Ge3DPoint,
        at: &ee_base::math::types::GeTransformation,
        model: ModelHandle,
    ) {
        let part = EeTurretPart { mPosition: position, mTransformation: *at, mModel: Some(model) };
        self.turrets.push(part);
    }

    fn orbital(&mut self, model: ModelHandle) {
        let info = crate::gfx::effect_reads::model_info(Some(model));
        let speed = crate::gfx::effect_orbit::orbital_speed(&info.name);
        self.orbitals.push(EeOrbital { mModel: Some(model), mSpeed: speed, mAngle: 0.0 });
    }

    fn maybe_wheel(&mut self, model: ModelHandle) {
        let info = crate::gfx::effect_reads::model_info(Some(model));
        if info.name.len() < 5 || !info.name[..5].eq_ignore_ascii_case(b"wheel") {
            return;
        }
        let radius = info.bounding_box(0).unwrap_or_default().height * 0.5;
        self.wheels.push(EeUnitsWheel { model: Some(model), radius, angle: 0.0 });
    }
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

fn load_model(load: &EeGfxGobjLoad<'_>, name: &[u8], shared: &[(u32, i32)]) -> Option<ModelHandle> {
    let model = cache().load(load.collision, load.data_path as usize, name, shared)?;
    cache().reference(model);
    Some(model)
}

fn load_texture(host: &EeGfxGobjHost, slot: &mut Option<AnimatedTextureId>, name: &[u8], load: &EeGfxTextureLoad) {
    if slot.is_none() && !name.is_empty() {
        *slot = (host.load_texture)(&String::from_utf8_lossy(name), load);
    }
}

/// The texture load and stage settings of the object's textures: `has_alpha`, the MIP chain and drop given, modulated,
/// bilinear (trilinear with the setting), biased by `bias`, wrapped.
fn texture_load(load: &EeGfxGobjLoad<'_>, has_alpha: bool, mip_maps: bool, drop: i32, bias: f32) -> EeGfxTextureLoad {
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

/// Load the shared resources, per-animation resources, sounds and parts.
pub fn ee_gfx_gobj_load(obj: &mut GraphicMedia<'_>, sink: &mut impl PartSink, load: &EeGfxGobjLoad<'_>) -> i32 {
    let host = load.host;
    let f = obj.fields;
    let mut result = 0;
    let tags = obj.tags.get_or_insert_with(Box::default);
    let parts = std::array::from_fn::<_, PARTS, _>(|i| GraphicFramePart {
        frame_count: f.mFrameCounts[i],
        shares: f.mSharesFrames[i],
        start: f.mStartFrames[i],
        last: f.mLastFrames[i],
        model: Some(obj.model_names[i]),
    });
    let (frames, slots) = frame_maps(&parts);
    if obj.model.is_none() && !obj.model_name.is_empty() {
        *obj.model = load_model(load, obj.model_name, &frames[PARTS]);
    }
    if obj.shadow_model.is_none() && !obj.shadow_model_name.is_empty() {
        *obj.shadow_model = load_model(load, obj.shadow_model_name, &[]);
        if obj.shadow_model.is_none() {
            result = 9;
        }
    }
    let bias = f.mMipMapBias;
    let drop = mip_levels_to_drop(f.mNumMipLevelsToDrop, load.mip_levels_to_drop, f.mMaxMipLevelsToDrop);
    let d = texture_load(load, f.mHasAlpha, f.mCreateMipMaps, drop, bias);
    let shadow = texture_load(load, true, true, 0, bias);
    load_texture(host, obj.texture, obj.texture_name, &d);
    load_texture(host, obj.shadow_texture, obj.shadow_texture_name, &shadow);
    let identity = GeTransformation::IDENTITY;
    for (part, &slot) in slots.iter().enumerate() {
        if !obj.texture_names[part].is_empty() {
            load_texture(host, &mut obj.textures[part], obj.texture_names[part], &d);
        } else if obj.texture.is_some() {
            obj.textures[part] = *obj.texture;
        }
        let name = obj.model_names[part];
        if !name.is_empty() {
            let shares = f.mFrameCounts[part] > 4 && f.mSharesFrames[part];
            let shared: &[(u32, i32)] = if shares { &frames[slot as usize] } else { &[] };
            let model = load_model(load, name, shared);
            obj.models[part] = model;
            if model.is_none() {
                result = 9;
            }
        } else {
            if let Some(shared_model) = *obj.model {
                cache().reference(shared_model);
            }
            obj.models[part] = *obj.model;
        }
        if let Some(model) = obj.models[part] {
            let mut out = ScanPoints { default_point: *obj.default_point, top: *obj.top_point, bar: *obj.bar };
            tags.collect(&CacheModels(cache()), part, model, &identity, obj.models[0], f.mLastFrames[5], &mut out);
            *obj.default_point = out.default_point;
            *obj.top_point = out.top;
            *obj.bar = out.bar;
        }
    }
    obj.visit_sounds(host.sound_load);
    if let Some(shared_model) = *obj.model {
        collect_parts(&CacheParts, sink, shared_model, &identity);
    }
    result
}

/// Release each weapon list before its model, then drop the remaining tag
/// lists before giving up the shared model and textures.
pub fn ee_gfx_gobj_unload(obj: &mut GraphicMedia<'_>, host: &EeGfxGobjHost) {
    if let Some(shadow) = obj.shadow_model.take() {
        cache().dereference(shadow);
    }
    for i in 0..PARTS {
        if let Some(texture) = obj.textures[i].take() {
            if !obj.texture_names[i].is_empty() {
                (host.release_texture)(texture);
            }
        }
        if let Some(tags) = obj.tags.as_mut() {
            tags.clear_weapon(&CacheModels(cache()), i);
        }
        if let Some(model) = obj.models[i].take() {
            cache().dereference(model);
        }
    }
    if let Some(mut tags) = obj.tags.take() {
        tags.clear(&CacheModels(cache()));
    }
    if let Some(model) = obj.model.take() {
        cache().dereference(model);
    }
    if let Some(texture) = obj.texture.take() {
        (host.release_texture)(texture);
    }
    if let Some(texture) = obj.shadow_texture.take() {
        (host.release_texture)(texture);
    }
    obj.visit_sounds(host.sound_unload);
}

#[cfg(test)]
#[path = "gobj_media_tests.rs"]
mod tests;
