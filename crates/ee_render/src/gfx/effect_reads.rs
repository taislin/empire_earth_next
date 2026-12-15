//! The effects' answers that read the graphic objects, the tag points and the units' physical models (the Graphics
//! and LLE cluster, round 1): what `EEEffectHost.cpp`'s `Ask` answered by reading `EEGraphicObject` (its models,
//! textures, frames, orbitals, turret parts and tag points: tags.rs), `EEGraphicEffect`'s record and the complex
//! units' `mPhysicalModel` (location, scale, frame) and turret angles. The FFI hosts (effect_rising.rs,
//! effect_2d.rs) answer them here; the tests' hosts answer their own.
//!
//! The C++ objects are read in place at the offsets this build's compiler gave them ([`EeGfxObjectLayout`],
//! registered by `EEGraphicObject::LoadTable`), the units through `ee_sim::world`'s views. One call stays the C++'s:
//! a unit's graphic (`EEUnit::GetModel`, a virtual: a foundation shows its player's class graphic), asked through
//! the host before the views are opened.

// the C long widths differ by target (LP64): the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::sync::OnceLock;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};
use ee_data::tables::{EeDataGraphicEffectFields, EeDataGraphicObjectFields};
use ee_sim::world::{PlayerView, UnitView, WorldView};

use crate::gfx::effect_additive::EeGfxUnitFrame;
use crate::gfx::effect_beam::EeGfxBeamUnit;
use crate::gfx::effect_confirm::EeGfxConfirmUnit;
use crate::gfx::effect_glow::{EeGfxGlowPlace, EeGfxGlowSetUp};
use crate::gfx::effect_icons::EeGfxIconUnit;
use crate::gfx::effect_orbit::{EeGfxAnimation, EeGfxOrbital};
use crate::gfx::effect_particles::EeGfxEmitterUnit;
use crate::gfx::effect_smoke::EeGfxSmokeUnit;
use crate::gfx::effect_sprite::EeGfx2DPoint;
use crate::gfx::effect_state::EeGfxEffectRecord;
use crate::gfx::effect_tracer::EeGfxTracerEnds;
use crate::gfx::effect_vent::{EeGfxFrames, EeGfxVentPoints};
use crate::gfx::raster::{EeGfxModel, EeGfxTexture};
use crate::gfx::tags::{self, CacheModels, EeGfxGraphicTags, EeGfxTagList};
use crate::model_cache::cache;
use crate::renderer::textures::AnimatedTextureId;
use ee_sim::geom::model_handle::ModelHandle;

/// Where the C++ compiler put the members read here (offsets from the object's address: an `EEGraphicObject*`,
/// `EEGraphicEffect*`, `EETurretPart*`, `EEOrbital*` or `EEComplexUnit*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGfxObjectLayout {
    /// `sizeof(EeGfxObjectLayout)` as the C++ compiled it
    pub size: u64,
    /// `EEGraphicObject`: its record base (`EeDataGraphicObjectFields`), `mModels[14]`, `mTextures[14]`,
    /// `mTags`, `mModel`, `mDefaultPoint`, `mTopPoint`
    pub gobj_fields: u64,
    pub gobj_models: u64,
    pub gobj_textures: u64,
    pub gobj_tags: u64,
    pub gobj_model: u64,
    pub gobj_default_point: u64,
    pub gobj_top_point: u64,
    /// `EEComplexUnit`: `mTurretAngles`
    pub complex_turret_angles: u64,
    /// `EEUnitClassUpgrade::mModel` (the stats' graphic)
    pub stats_model: u64,
    /// File digest computed once from the decoded graphic object name.
    pub gobj_file_name_hash: u64,
    pub gobj_texture: u64,
    pub gobj_shadow_model: u64,
    pub gobj_shadow_texture: u64,
    pub gobj_bar: u64,
}

static LAYOUT: OnceLock<EeGfxObjectLayout> = OnceLock::new();

/// Registers the layout (once; a second registration must be the same).
pub fn ee_gfx_object_layout_set(layout: &EeGfxObjectLayout) {
    let l = *layout;
    assert_eq!(l.size, std::mem::size_of::<EeGfxObjectLayout>() as u64, "ee_gfx: a stale EeGfxObjectLayout header");
    let set = LAYOUT.get_or_init(|| l);
    assert_eq!(*set, l, "ee_gfx: two object layouts");
}

/// Registers a layout for the tests (the first one wins).
#[cfg(test)]
pub(crate) fn set_test_layout(l: EeGfxObjectLayout) {
    let _ = LAYOUT.set(l);
}

/// The registered layout (gobj_media.rs' reads and writes).
pub fn layout() -> &'static EeGfxObjectLayout {
    l()
}

fn l() -> &'static EeGfxObjectLayout {
    LAYOUT.get().expect("ee_gfx: the object layout is registered (EEGraphicObject::LoadTable)")
}

/// The registered object layout (the readers outside this module: the orbitals' and complex units' members).
pub fn object_layout() -> &'static EeGfxObjectLayout {
    l()
}

/// A member of `T` at `base + off`.
///
/// # Safety
/// The member is live and of type `T`.
unsafe fn rd<T: Copy>(base: usize, off: u64) -> T {
    // SAFETY: the caller's contract
    unsafe { std::ptr::read_unaligned(std::ptr::with_exposed_provenance::<T>(base + off as usize)) }
}

// ---- the models

/// The model's record (its facts as loaded: R4.5b step 4; none's or a stale one's, a model's as constructed).
pub fn model_info(model: Option<ModelHandle>) -> std::sync::Arc<crate::openformats::model_info::ModelInfo> {
    model.and_then(|m| cache().info(m)).unwrap_or_else(crate::openformats::model_info::ModelInfo::constructed)
}

/// `GetBoundingBox(frame)`.
pub fn model_box(model: Option<ModelHandle>, frame: usize) -> GeBoundingBox {
    model_info(model).bounding_box(frame).unwrap_or_default()
}

/// `GetBoundingRadius(frame)`.
pub fn model_radius(model: Option<ModelHandle>, frame: usize) -> f32 {
    model_info(model).radius(frame).unwrap_or_default()
}

/// `GetTagPoint(index, frame)`: the tag point `index` of frame `frame`.
pub fn model_tag_point(model: Option<ModelHandle>, index: usize, frame: usize) -> Ge3DPoint {
    model_info(model).tag_point(index, frame).unwrap_or_default()
}

/// `GetCenterPoint()`.
pub fn model_center(model: Option<ModelHandle>) -> Ge3DPoint {
    model_info(model).center
}

// ---- the graphic objects

/// An `EEGraphicObject*` (`EEModel*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gobj(pub usize);

impl Gobj {
    /// The object `h` (None for NULL).
    pub fn of(h: usize) -> Option<Gobj> {
        (h != 0).then_some(Gobj(h))
    }
    fn at<T: Copy>(self, off: u64) -> T {
        // SAFETY: a live graphic object's member (the readers' contract)
        unsafe { rd(self.0, off) }
    }
    /// `mModels[i]`
    pub fn model(self, i: usize) -> Option<ModelHandle> {
        self.at(l().gobj_models + (i * std::mem::size_of::<Option<ModelHandle>>()) as u64)
    }
    /// `mTextures[i]`: the renderer's texture (none while unloaded or not found)
    pub fn texture(self, i: usize) -> Option<AnimatedTextureId> {
        self.at(l().gobj_textures + (i * std::mem::size_of::<Option<AnimatedTextureId>>()) as u64)
    }
    /// `mTexture`: the renderer's texture
    pub fn shared_texture(self) -> Option<AnimatedTextureId> {
        self.at(l().gobj_texture)
    }
    /// `mModel`
    pub fn shared_model(self) -> Option<ModelHandle> {
        self.at(l().gobj_model)
    }
    /// `mShadowModel`
    pub fn shadow_model(self) -> Option<ModelHandle> {
        self.at(l().gobj_shadow_model)
    }
    /// `mShadowTexture`: the renderer's texture
    pub fn shadow_texture(self) -> Option<AnimatedTextureId> {
        self.at(l().gobj_shadow_texture)
    }
    pub fn default_point(self) -> Ge3DPoint {
        self.at(l().gobj_default_point)
    }
    pub fn top_point(self) -> Ge3DPoint {
        self.at(l().gobj_top_point)
    }
    /// The record (frames, loops)
    pub fn fields(self) -> &'static EeDataGraphicObjectFields {
        // SAFETY: a live object's record base
        unsafe { &*std::ptr::with_exposed_provenance::<EeDataGraphicObjectFields>(self.0 + l().gobj_fields as usize) }
    }
    /// Animation `i`'s start, frame time, count and last frame
    pub fn frames(self, i: usize) -> EeGfxFrames {
        let f = self.fields();
        EeGfxFrames {
            start: f.mStartFrames[i] as u32,
            time: f.mFrameTimes[i] as u32,
            count: f.mFrameCounts[i] as u32,
            last: f.mLastFrames[i] as u32,
        }
    }
    /// `PickPoint()`'s attack point at game time `time` (None: the default point then)
    pub fn pick(self, time: i32) -> Option<Ge3DPoint> {
        let store: *const EeGfxGraphicTags = self.at(l().gobj_tags);
        // SAFETY: the object's store, live while the object is loaded
        unsafe { store.as_ref() }.and_then(|s| s.pick(time).copied())
    }
    /// `mTagPoints[part]` (the weapon mounts)
    pub fn weapon_tags(self, part: usize) -> Option<&'static EeGfxTagList> {
        let store: *const EeGfxGraphicTags = self.at(l().gobj_tags);
        // SAFETY: as for tag_points, the store owns each weapon list while the object is loaded.
        unsafe { store.as_ref() }.and_then(|s| s.weapon(part))
    }
    /// `GetTagPoints(part, kind)`
    pub fn tag_points(self, part: usize, kind: i32) -> Option<&'static EeGfxTagList> {
        let store: *const EeGfxGraphicTags = self.at(l().gobj_tags);
        // SAFETY: the object's store, live while the object is loaded
        unsafe { store.as_ref() }.and_then(|s| s.find(self.model(part)?, kind))
    }
    pub fn with_parts<T>(
        self,
        graphics: &ee_sim::geom::graphic_store::GraphicLibrary,
        read: impl FnOnce(&ee_sim::geom::graphic_store::GraphicParts) -> T,
    ) -> T {
        let Some(row) = graphics.lookup(self.0) else {
            return read(&Default::default());
        };
        let storage = row.storage.lock().unwrap();
        read(&storage.parts)
    }

    /// No turret parts means the tag is used directly. A tag missing
    /// from a multipart model still needs an identity part transform.
    fn turret_part(
        self,
        graphics: &ee_sim::geom::graphic_store::GraphicLibrary,
        model: impl FnOnce() -> ModelHandle,
    ) -> Option<Option<usize>> {
        self.with_parts(graphics, |parts| {
            if parts.turrets.is_empty() {
                return None;
            }
            let model = Some(model());
            Some(parts.turrets.iter().position(|part| part.mModel == model))
        })
    }
}

/// An `EEGraphicEffect*`'s record and object.
#[derive(Clone, Copy, Debug)]
pub struct GraphicEffect<'a>(pub usize, pub &'a ee_sim::world::graphic_effects::GraphicEffects);

impl GraphicEffect<'_> {
    pub fn fields(self) -> EeDataGraphicEffectFields {
        self.1.read(self.0, |record| record.fields).unwrap_or_default()
    }
    pub fn object(self) -> Option<Gobj> {
        Gobj::of(self.1.read(self.0, |record| record.object)?)
    }
    /// The graphics sweep temporarily borrows an effect from another kind.
    pub fn set_kind(self, kind: i32) {
        self.1.set_kind(self.0, ee_sim::world::graphic_effects::GraphicKind(kind));
    }
    pub fn linked(self, i: usize) -> u64 {
        self.1.read(self.0, |record| record.linked.get(i).copied().unwrap_or(0)).unwrap_or(0) as u64
    }
}

// ---- a complex unit's physical model

/// A complex unit's `mPhysicalModel` and turret angles (`unit` an `EEComplexUnit*`).
#[derive(Clone, Copy, Debug)]
pub struct Physical {
    pub location: GeTransformation,
    pub scale: f32,
    pub frame: u32,
}

/// The complex unit `c`'s physical model.
pub fn physical(c: &UnitView<'_>) -> Physical {
    Physical { location: GeTransformation { m: c.transform() }, scale: c.model_scale(), frame: c.model_frame() as u32 }
}

/// `mTurretAngles[i]` of the complex unit `c`.
pub fn turret_angle(c: &UnitView<'_>, i: usize) -> f32 {
    c.complex_fields().mTurretAngles[i]
}

pub(crate) fn animation(c: &UnitView<'_>) -> usize {
    c.complex_fields().mAnimation as usize
}

/// `EEUnit::GetPosition` / `EEComplexUnit::GetPosition`
pub(crate) fn unit_position_in(world: &ee_sim::World, u: &UnitView<'_>) -> Ge3DPoint {
    try_unit_position_in(world, u).expect("the unit's tile")
}

pub(crate) fn try_unit_position_in(world: &ee_sim::World, u: &UnitView<'_>) -> Option<Ge3DPoint> {
    if u.is_complex() {
        return Some(position(&physical(u).location));
    }
    let (x, y) = u.tile_xy();
    Some(Ge3DPoint { x: x as i32 as f32 + 0.5, y: y as i32 as f32 + 0.5, z: u.tile_in(world)?.height() })
}

fn position(t: &GeTransformation) -> Ge3DPoint {
    Ge3DPoint { x: t.x(), y: t.y(), z: t.z() }
}

fn set_position(t: &mut GeTransformation, p: Ge3DPoint) {
    t.m[0][3] = p.x;
    t.m[1][3] = p.y;
    t.m[2][3] = p.z;
}

fn identity() -> GeTransformation {
    GeTransformation::IDENTITY
}

pub(crate) fn tag_point(
    list: &EeGfxTagList,
    i: usize,
    frame: u32,
    t: &GeTransformation,
    part: Option<&GeTransformation>,
) -> Ge3DPoint {
    tags::point_at(&CacheModels(cache()), list.point(i), frame as usize, t, part)
}

fn count(list: Option<&EeGfxTagList>) -> usize {
    list.map_or(0, |l| l.len())
}

// ---- the effect

/// The effect's C++ members the answers read (in both hosts): its record, its graphic effect, the addresses of its
/// kept graphic object, its unit's model and its target (members the C++ answers may change during the call), and
/// the one C++ call, a unit's graphic.
pub struct EeGfxEffectRefs {
    pub record: *mut EeGfxEffectRecord,
    /// `mGraphicEffect` (an `EEGraphicEffect*`)
    pub graphic_effect: u64,
    /// `&mGraphicObject`, `&mUnitModel` (`EEGraphicObject**`), `&mTarget`, `&mFromUnit`, `&mToUnit` (`EEUnit**`) and
    /// `&mVolcanoModel` (a built model: `EeGfxModel`)
    pub graphic_object: *const u64,
    pub unit_model: *const u64,
    pub target: *const u64,
    pub target_id: Option<ee_sim::ids::UnitId>,
    pub from_unit: *const u64,
    pub to_unit: *const u64,
    pub volcano_model: *const EeGfxModel,
    /// `mModel`: the 2D kinds' plane model (set when the effect begins)
    pub plane_model: EeGfxModel,
    /// `((EEUnit*)unit)->GetModel()`
    pub unit_graphic: fn(context: *mut c_void, unit: u64) -> u64,
}

/// The live session's effect resources. The library stays readable
/// during teardown and reentrant callbacks, independently of arena reads.
#[derive(Clone, Copy)]
pub struct EffectScope<'a> {
    pub world: &'a ee_sim::world::WorldRead,
    pub session: &'a ee_sim::world::game_hooks::SharedWorld,
}

impl<'a> EffectScope<'a> {
    pub fn graphic(self, handle: usize) -> GraphicEffect<'a> {
        GraphicEffect(handle, &self.session.graphic_effects)
    }
}

/// One answer's view of the effect: the host's context and refs, and its unit.
pub struct Ask<'a> {
    pub context: *mut c_void,
    pub refs: &'a EeGfxEffectRefs,
    pub unit: EffectUnit<'a>,
}

/// Attached units and beam targets carry the arena generation obtained
/// while retaining the unit. Marching endpoints have only a raw handle.
#[derive(Clone, Copy)]
pub struct EffectUnit<'a> {
    pub token: EffectScope<'a>,
    pub handle: u64,
    pub id: Option<ee_sim::ids::UnitId>,
}

impl<'a> EffectUnit<'a> {
    fn linked(self, u: &UnitView<'_>) -> Self {
        Self { handle: u.handle(), id: u.unit_id(), ..self }
    }

    pub(crate) fn with_views<R>(self, f: impl FnOnce(EffectViews<'_>) -> R) -> R {
        self.token.world.project_retained_unit(self.handle, self.id, |world, source| f(EffectViews { world, source }))
    }

    pub(crate) fn read<R>(self, f: impl FnOnce(&ee_sim::World, UnitView<'_>) -> R) -> R {
        self.with_views(|v| f(v.world, v.source().expect("a live effect unit")))
    }
}

/// All unit handles for one effect read are resolved in the same arena.
/// Resolve the current player only for visibility and ownership checks.
pub(crate) struct EffectViews<'w> {
    pub world: &'w ee_sim::World,
    source: Option<UnitView<'w>>,
}
impl<'w> EffectViews<'w> {
    pub fn source(&self) -> Option<UnitView<'w>> {
        self.source
    }
    pub fn player(&self) -> Option<PlayerView<'w>> {
        WorldView::from_world(self.world)?.current_player_in(self.world)
    }
    fn unit(&self, handle: u64) -> UnitView<'w> {
        UnitView::from_world_handle(self.world, handle).expect("a live unit")
    }
    fn endpoint(&self, handle: u64, fixed: Ge3DPoint) -> Ge3DPoint {
        if handle == 0 {
            fixed
        } else {
            unit_position_in(self.world, &self.unit(handle))
        }
    }
}

impl Ask<'_> {
    fn graphic_effect(&self) -> GraphicEffect<'_> {
        self.unit.token.graphic(self.refs.graphic_effect as usize)
    }
    /// `mGraphicObject` (as the call left it)
    fn object(&self) -> Gobj {
        // SAFETY: the effect's member
        Gobj(unsafe { *self.refs.graphic_object } as usize)
    }
    /// `mUnitModel`
    fn unit_model(&self) -> Gobj {
        // SAFETY: the effect's member
        Gobj(unsafe { *self.refs.unit_model } as usize)
    }
    fn target(&self) -> EffectUnit<'_> {
        EffectUnit { handle: Self::member(self.refs.target), id: self.refs.target_id, ..self.unit }
    }
    /// `((EEUnit*)unit)->GetModel()`
    fn graphic_of(&self, unit: u64) -> Gobj {
        Gobj((self.refs.unit_graphic)(self.context, unit) as usize)
    }
    /// `f` over the view of `self.unit`'s complex unit in a single world read.
    fn view_complex<R>(&self, f: impl FnOnce(UnitView<'_>) -> R) -> R {
        self.unit.read(|w, u| f(u.complex_unit_in(w).expect("a live complex unit")))
    }
    /// `f` over `(&World, complex_unit)` in a single world read.
    fn view_complex_in<R>(&self, f: impl FnOnce(&ee_sim::World, UnitView<'_>) -> R) -> R {
        self.unit.read(|w, u| f(w, u.complex_unit_in(w).expect("a live complex unit")))
    }
    fn member<T: Copy>(p: *const T) -> T {
        // SAFETY: the effect's member
        unsafe { *p }
    }

    // ---- the members, the graphic effect, the world
    /// `mModel`, `mVolcanoModel`
    pub fn plane_model(&self) -> EeGfxModel {
        self.refs.plane_model
    }
    pub fn volcano_model(&self) -> EeGfxModel {
        Self::member(self.refs.volcano_model)
    }
    /// `mGraphicEffect->mDuration`
    pub fn effect_duration(&self) -> u32 {
        self.graphic_effect().fields().mDuration as u32
    }
    /// The tracer beam's target's id for a save (0xffffffff: none)
    pub fn tracer_target_id(&self) -> u32 {
        let t = self.target();
        if t.handle == 0 {
            u32::MAX
        } else {
            t.read(|_, u| u.id())
        }
    }
    /// A marching line's end unit's id for a save (-1: none)
    pub fn march_unit_id(&self, which: u32) -> i32 {
        match Self::member(if which == 0 { self.refs.from_unit } else { self.refs.to_unit }) {
            0 => -1,
            u => self.unit.with_views(|v| v.unit(u).id() as i32),
        }
    }
    /// The marching line's ends: its end units' positions, else the points
    pub fn march_ends(&self, from: &Ge3DPoint, to: &Ge3DPoint) -> [Ge3DPoint; 2] {
        let (a, b) = (Self::member(self.refs.from_unit), Self::member(self.refs.to_unit));
        if a == 0 && b == 0 {
            return [*from, *to];
        }
        self.unit.with_views(|v| [v.endpoint(a, *from), v.endpoint(b, *to)])
    }
    /// `mUnit->GetPosition()` (`EEUnit::GetPosition`, a virtual: a complex unit's location, else its tile's centre on
    /// its tile's height)
    pub fn unit_position(&self) -> Ge3DPoint {
        self.unit.read(|w, u| unit_position_in(w, &u))
    }
    /// `mUnit->mComplexUnit->GetPosition()`
    pub fn complex_position(&self) -> Ge3DPoint {
        self.view_complex_in(|w, c| unit_position_in(w, &c))
    }
    /// `EEEffect::GetUnitLocation` (a complex unit's location, else its tile's centre on its tile's height, 0 off
    /// a tile; the origin without a unit)
    pub fn unit_point(&self) -> Ge3DPoint {
        if self.unit.handle == 0 {
            return Ge3DPoint::default();
        }
        self.unit.read(|w, u| match u.complex_unit_in(w) {
            Some(c) => position(&physical(&c).location),
            None => {
                let (x, y) = u.tile_xy();
                Ge3DPoint {
                    x: x as i32 as f32 + 0.5,
                    y: y as i32 as f32 + 0.5,
                    z: u.tile_in(w).map_or(0.0, |t| t.height()),
                }
            }
        })
    }
    /// The icon's place (`EEE3DIcon::UpdatePosition`): the unit's position raised by its complex unit's effect
    /// height while it is on the map and alive (`GetEffectHeight(false)`); the origin without a unit
    pub fn unit_raised_position(&self) -> Ge3DPoint {
        if self.unit.handle == 0 {
            return Ge3DPoint::default();
        }
        let (mut p, elevation) = self.unit.read(|w, u| {
            let p = unit_position_in(w, &u);
            let elevation = (u.has_tile_node() && u.hit_points() > 0).then(|| {
                let c = u.complex_unit_in(w).expect("an active icon's complex unit");
                let stats = c.stats().expect("the unit's stats");
                let ratio =
                    (!c.is_built()).then(|| c.hit_points() as i32 as f32 / stats.max_hit_points() as i32 as f32);
                (c.handle(), animation(&c), physical(&c).location, stats.scale(), ratio)
            });
            (p, elevation)
        });
        if let Some((c, anim, location, scale, ratio)) = elevation {
            let model = self.graphic_of(c).model(anim);
            let top = location.apply_point(model_box(model, 0).top_right_back);
            let mut height = scale * top.z;
            if let Some(ratio) = ratio {
                height *= ratio;
            }
            p.z += height;
        }
        p
    }
    /// The energy wall's gate: how open it is (`GetOpenFraction`; None on another category)
    pub fn gate_open(&self) -> Option<f32> {
        self.view_complex_in(|w, c| {
            if c.class_in(w).expect("the unit's class").category() != EE_GFX_CATEGORY_GATE {
                return None;
            }
            Some(c.complex_fields().mOpenFraction)
        })
    }
    /// The command confirmation's unit: its position; a tree's id, class tile size and tile; a unit without hit points
    /// with a complex unit and a shared model: its model's top point and scale (`EEE3DCommandConfirmation::Step`)
    pub fn confirm_unit(&self) -> EeGfxConfirmUnit {
        let (mut facts, dead_scale) = self.unit.read(|w, u| {
            let mut facts = EeGfxConfirmUnit { position: unit_position_in(w, &u), ..Default::default() };
            let class = u.class_in(w).expect("the unit's class");
            if class.tree() {
                let (x, y) = u.tile_xy();
                facts.tree = true;
                facts.id = u.id() as i32;
                facts.tile_size = class.unit_class().fields.mTileSize as i32;
                facts.tile_x = x as i32;
                facts.tile_y = y as i32;
            }
            let scale =
                if !facts.tree && u.hit_points() <= 0 { u.complex_unit_in(w).map(|c| c.model_scale()) } else { None };
            (facts, scale)
        });
        if let Some(scale) = dead_scale {
            let graphic = self.graphic_of(self.unit.handle);
            if graphic.shared_model().is_some() {
                facts.dead_top = true;
                facts.top = graphic.top_point();
                facts.scale = scale;
            }
        }
        facts
    }

    // ---- the graphic objects' reads

    /// `mGraphicEffect->mGraphicObject->mModels[0]->GetBoundingBox(0).GetHeight()`
    pub fn model_height(&self) -> f32 {
        let object = self.graphic_effect().object().expect("the graphic effect's object");
        model_box(object.model(0), 0).height
    }
    /// `mGraphicObject->mModel`
    pub fn model(&self) -> EeGfxModel {
        EeGfxModel::loaded(self.object().shared_model())
    }
    /// `mGraphicObject->mModels[i]`
    pub fn model_at(&self, i: u32) -> EeGfxModel {
        EeGfxModel::loaded(self.object().model(i as usize))
    }
    /// `mGraphicObject->mTextures[i]`
    pub fn texture_at(&self, i: u32) -> EeGfxTexture {
        EeGfxTexture::loaded(self.object().texture(i as usize))
    }
    /// `mGraphicObject`'s animation `i`
    pub fn frames(&self, i: u32) -> EeGfxFrames {
        self.object().frames(i as usize)
    }
    /// `mGraphicObject->mLoops[i]`
    pub fn loops(&self, i: u32) -> bool {
        self.object().fields().mLoops[i as usize]
    }
    /// `mGraphicObject`'s animation 13 (the disease's and the virus's)
    pub fn animation13(&self) -> EeGfxAnimation {
        let f = self.object().frames(13);
        EeGfxAnimation { start: f.start, frame_time: f.time, frame_count: f.count }
    }
    pub fn orbital_count(&self) -> u32 {
        self.object().with_parts(&self.unit.token.session.graphics, |p| p.orbitals.len() as u32)
    }
    pub fn orbital(&self, i: u32) -> EeGfxOrbital {
        self.object().with_parts(&self.unit.token.session.graphics, |p| {
            let o = &p.orbitals[i as usize];
            EeGfxOrbital { model: EeGfxModel::loaded(o.mModel), speed: o.mSpeed, angle: o.mAngle }
        })
    }
    /// `mUnitModel->mModels[0]->GetBoundingRadius(0)`
    pub fn unit_model_radius(&self) -> f32 {
        model_radius(self.unit_model().model(0), 0)
    }
    /// `mUnitModel->mModels[i]`
    pub fn unit_model_at(&self, i: u32) -> EeGfxModel {
        EeGfxModel::loaded(self.unit_model().model(i as usize))
    }

    // ---- the unit's reads

    /// `mUnit->mComplexUnit`'s frame and animation
    pub fn unit_frame(&self) -> EeGfxUnitFrame {
        self.view_complex(|c| EeGfxUnitFrame { frame: physical(&c).frame as u32, animation: animation(&c) as u32 })
    }
    /// The citizen beam's unit (`dynamic_cast<EEComplexUnit*>(mUnit)`)
    pub fn beam_unit(&self) -> EeGfxBeamUnit {
        if self.unit.handle == 0 {
            return EeGfxBeamUnit::default();
        }
        self.unit.read(|_, u| {
            if !u.is_complex() {
                return EeGfxBeamUnit::default();
            }
            EeGfxBeamUnit { complex: true, animation: animation(&u) as i32, frame: physical(&u).frame as i32 as i32 }
        })
    }
    /// `EEE3DBlastWave`'s and `EEE3DShield`'s `FollowUnit` (0xe904a): to the unit's first tag point of kind 0x12 in its
    /// scaled location (the orientation kept), else to its location; the record's transformation, then the host's
    /// `move_to`
    pub fn follow(&self, r: &mut EeGfxEffectRecord, move_to: impl FnOnce(Ge3DPoint)) {
        let (handle, p, a) = self.view_complex(|c| (c.handle(), physical(&c), animation(&c)));
        let graphic = self.graphic_of(handle);
        let mut location = p.location;
        if let Some(list) = graphic.tag_points(a, 0x12).filter(|l| !l.is_empty()) {
            tags::scale(&mut location, p.scale);
            let point = tag_point(list, 0, p.frame, &location, None);
            set_position(&mut location, point);
        }
        r.transformation = location;
        move_to(position(&location));
    }
    /// `EEE3DCitizenBeam::Aim` (0xe9606): the unit's first weapon tag point at its frame in its scaled location
    pub fn beam_start(&self) -> Ge3DPoint {
        let graphic = self.graphic_of(self.unit.handle);
        let (p, a) = self.view_complex(|c| (physical(&c), animation(&c)));
        let mut location = p.location;
        let list = graphic.weapon_tags(a).expect("the beam's weapon tag points");
        tags::scale(&mut location, p.scale);
        tag_point(list, 0, p.frame, &location, None)
    }
    /// The hurricane's spawn points: its graphic's tag points of kind 6 at animation 0 (0: none)
    pub fn spawn_count(&self) -> u32 {
        let object = self.graphic_effect().object().expect("the hurricane's object");
        count(object.tag_points(0, 6)) as u32
    }
    /// Spawn point `i` at `frame` around the unit, its location scaled by the graphic effect's size
    pub fn spawn_at(&self, i: u32, frame: u32) -> Ge3DPoint {
        let ge = self.graphic_effect();
        let list = ge.object().and_then(|o| o.tag_points(0, 6)).expect("the hurricane's spawn points");
        let size = ge.fields().mSize;
        let mut location = self.view_complex(|c| physical(&c).location);
        tags::scale(&mut location, size);
        tag_point(list, i as usize, frame, &location, None)
    }

    /// The damage vent's lists: kinds 5 (the vents) and 0x38 (the aims) of the unit's graphic at its complex unit's
    /// animation
    fn vent_lists(&self) -> (Option<&'static EeGfxTagList>, Option<&'static EeGfxTagList>) {
        let graphic = self.graphic_of(self.unit.handle);
        let a = self.view_complex(|c| animation(&c));
        (graphic.tag_points(a, 5), graphic.tag_points(a, 0x38))
    }
    /// The vents' count: none without both lists (the original read through a null list there) or with fewer aims
    /// than vents
    pub fn vent_count(&self) -> u32 {
        match self.vent_lists() {
            (Some(from), Some(to)) if to.len() >= from.len() => from.len() as u32,
            _ => 0,
        }
    }
    /// Vent `tag`'s and its aim's offsets at frame 0 (`EEE3DDamageVentPart::Aim`, 0xeb4e9)
    pub fn vent_offsets(&self, tag: i32) -> (Ge3DPoint, Ge3DPoint) {
        let (from, to) = self.vent_lists();
        let (from, to) = (from.expect("the vents"), to.expect("the aims"));
        (
            tags::offset(&CacheModels(cache()), from.point(tag as usize), 0, None),
            tags::offset(&CacheModels(cache()), to.point(tag as usize), 0, None),
        )
    }
    /// Vent `tag` and its aim at frame 0 in the unit's location scaled by its stats, and the vent's offset from the
    /// model's centre turned by that location (`EEE3DDamageVent::Step`)
    pub fn vent_points(&self, tag: i32) -> EeGfxVentPoints {
        let graphic = self.graphic_of(self.unit.handle);
        let (c, a, location, scale) = self.view_complex(|c| {
            (c.handle(), animation(&c), physical(&c).location, c.stats().expect("the unit's stats").scale())
        });
        let from = graphic.tag_points(a, 5).expect("the vents");
        let to = graphic.tag_points(a, 0x38).expect("the aims");
        let model = self.graphic_of(c).model(0);
        let mut t = location;
        tags::scale(&mut t, scale);
        let i = tag as usize;
        let p_from = tag_point(from, i, 0, &t, None);
        let p_to = tag_point(to, i, 0, &t, None);
        let offset = tags::offset(&CacheModels(cache()), from.point(i), 0, None);
        let center = model_center(model);
        let translation =
            t.apply_vector(GeVector { x: offset.x - center.x, y: offset.y - center.y, z: offset.z - center.z });
        EeGfxVentPoints { from: p_from, to: p_to, translation }
    }

    /// `EEE3DTracerBeam::Aim`'s ends (0xfc5a4): from the shooter's weapon tag point (on its turret part when the tag
    /// point's model is one), or its tag point of kind 6 (int param 1 is 1), or its stats' default point, to the
    /// target point on the target's location (scaled by the target's scale when the weapon tag point was used) or
    /// the fixed point
    pub fn tracer_ends(&self, weapon_tag_point: u32, target_point: Ge3DPoint) -> EeGfxTracerEnds {
        let graphic = self.graphic_of(self.unit.handle);
        let target = self.target();
        let int1 = self.graphic_effect().fields().mIntParam1;
        let weapon = weapon_tag_point as usize;
        let (unit_h, shooter, a, destination) = self.unit.with_views(|v| {
            let destination = (target.handle != 0).then(|| {
                let c = UnitView::retained_in(v.world, target.handle, target.id)
                    .expect("a live target")
                    .complex_unit_in(v.world)
                    .expect("the target's complex unit");
                physical(&c)
            });
            let c = v.source().expect("a live source").complex_unit_in(v.world).expect("the shooter's complex unit");
            (self.unit.linked(&c), physical(&c), animation(&c), destination)
        });
        let (mut from, scale, frame) = (shooter.location, shooter.scale, shooter.frame);
        let (mut to, target_scale) = destination.map_or_else(|| (identity(), 1.0), |p| (p.location, p.scale));
        let mut start = Ge3DPoint::default();
        let tag_list = graphic.weapon_tags(a);
        if int1 == 1 {
            if let Some(other) = self.graphic_of(unit_h.handle).tag_points(a, 6).filter(|l| !l.is_empty()) {
                tags::scale(&mut from, scale);
                start = tag_point(other, 0, frame, &from, None);
            }
        } else if int1 == 0 && count(tag_list) != 0 {
            let list = tag_list.expect("the weapon tag points");
            tags::scale(&mut from, scale);
            if let Some(index) = graphic.turret_part(&self.unit.token.session.graphics, || list.point(weapon).model) {
                let mut part = identity();
                if let Some(i) = index {
                    let yaw = unit_h.read(|_, c| turret_angle(&c, i));
                    part.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
                }
                start = tag_point(list, weapon, frame, &from, Some(&part));
            } else {
                start = tag_point(list, weapon, frame, &from, None);
            }
            tags::scale(&mut to, target_scale);
        } else {
            let graphic = self.unit.read(|_, u| u.stats().expect("the shooter's stats").links().mModel.raw());
            let default_point = Gobj::of(graphic).expect("the stats' model").default_point();
            start = from.apply_point(default_point);
        }
        let end = if target.handle != 0 { to.apply_point(target_point) } else { target_point };
        EeGfxTracerEnds { start, end, has_target: target.handle != 0 }
    }

    /// The smoke generators' unit (`EEE3DSmokeGenerator::Step`, 0xf9a1b); the damage smoke's (kind 0x2c) whole unit
    pub fn smoke_unit(&self, kind: i32) -> EeGfxSmokeUnit {
        let mut facts = EeGfxSmokeUnit::default();
        if kind == 0x2c {
            let (hp, max, anim, location, command) = self.unit.read(|w, u| {
                let c = u.complex_unit_in(w).expect("damage smoke's complex unit");
                (
                    u.hit_points(),
                    u.stats().expect("the unit's stats").max_hit_points(),
                    animation(&c),
                    physical(&c).location,
                    c.command_type(),
                )
            });
            let graphic = self.graphic_of(self.unit.handle);
            let list = graphic.tag_points(anim, 0);
            facts.has_unit = true;
            facts.position = position(&location);
            facts.command = command as i32;
            facts.hit_points = hp as i32;
            facts.max_hit_points = max as i32;
            facts.has_tag_points = list.is_some();
            facts.tag_point_count = count(list) as u32;
        } else if self.unit.handle != 0 {
            let (location, command) = self.view_complex(|c| (physical(&c).location, c.command_type()));
            facts.has_unit = true;
            facts.position = position(&location);
            facts.command = command as i32;
        }
        facts
    }
    /// The damage smoke's tag point `i` at its unit's frame in its scaled location (its kind 0 points)
    pub fn smoke_tag_point(&self, i: u32) -> Ge3DPoint {
        let graphic = self.graphic_of(self.unit.handle);
        let (p, a) = self.view_complex(|c| (physical(&c), animation(&c)));
        let list = graphic.tag_points(a, 0).expect("the smoke's tag points");
        let mut location = p.location;
        tags::scale(&mut location, p.scale);
        tag_point(list, i as usize, p.frame, &location, None)
    }

    /// The emitter's unit for its step (0xf6417): its death and hit points; followed (the graphic effect's flag 1),
    /// the tag point at its frame in its scaled location (turned by its turret part), else its position
    pub fn emitter_unit(&self, tag_point_idx: u32) -> EeGfxEmitterUnit {
        let mut facts = EeGfxEmitterUnit::default();
        if self.unit.handle == 0 {
            return facts;
        }
        facts.has_unit = true;
        let Some((c, p, a)) = self.unit.read(|w, u| {
            let Some(c) = u.complex_unit_in(w) else {
                facts.hit_points = u.hit_points() as i32;
                return None;
            };
            facts.complex = true;
            facts.dead = c.command_type() == EE_GFX_ACTION_DEAD;
            facts.hit_points = c.hit_points() as i32;
            Some((self.unit.linked(&c), physical(&c), animation(&c)))
        }) else {
            return facts;
        };
        let ge = self.graphic_effect().fields();
        if ge.mFlag1 {
            let graphic = self.graphic_of(self.unit.handle);
            let mut t = p.location;
            let list = graphic.tag_points(a, ge.mTagPointKind);
            let tag = tag_point_idx as usize;
            let location;
            match list {
                Some(list) if ge.mTagPointKind != 0x15 => {
                    tags::scale(&mut t, p.scale);
                    if let Some(index) =
                        graphic.turret_part(&self.unit.token.session.graphics, || list.point(tag).model)
                    {
                        let mut part = identity();
                        facts.follow_result = if index.is_some() { 0 } else { 3 };
                        if let Some(i) = index {
                            let yaw = c.read(|_, c| turret_angle(&c, i));
                            part.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
                        }
                        location = tag_point(list, tag, p.frame, &t, Some(&part));
                    } else {
                        location = tag_point(list, tag, p.frame, &t, None);
                    }
                }
                _ => location = position(&t),
            }
            facts.location = location;
            facts.transformation = t;
        }
        facts
    }

    // ---- the 2D kinds' reads

    /// A random one of the unit's tag points of `kind` (the unit itself without any; `EEE2DShockwave::SetUp`,
    /// 0xe6259): the effects' random draw only when there are points
    pub fn spawn_point(&self, kind: u32) -> Ge3DPoint {
        let (c, p, a) = self.view_complex(|c| (c.handle(), physical(&c), animation(&c)));
        let graphic = self.graphic_of(c);
        let mut t = p.location;
        match graphic.tag_points(a, kind as i32).filter(|l| !l.is_empty()) {
            Some(list) => {
                let n = list.len();
                let mut i = ee_base::math::um::lrintf(crate::gfx::effect_state::random() * n as f32) as i64;
                if i == n as i64 {
                    i = n as i64 - 1;
                }
                tags::scale(&mut t, p.scale);
                tag_point(list, i as usize, p.frame, &t, None)
            }
            None => position(&t),
        }
    }
    /// The unit's tag points of `kind` at its animation: -1 without a complex unit (`EEE2DImpact::PickTagPoint`)
    pub fn tag_count(&self, kind: u32) -> i32 {
        if self.unit.handle == 0 {
            return -1;
        }
        let Some((c, a)) = self.unit.read(|w, u| u.complex_unit_in(w).map(|c| (c.handle(), animation(&c)))) else {
            return -1;
        };
        let graphic = self.graphic_of(c);
        count(graphic.tag_points(a, kind as i32)) as i32
    }
    /// Tag point `index` of `kind` at the unit's frame in its scaled location (`EEE2DImpact::UpdatePosition`)
    pub fn tag_point(&self, kind: u32, index: u32) -> EeGfx2DPoint {
        if self.unit.handle == 0 {
            return EeGfx2DPoint::default();
        }
        let Some((c, p, a)) =
            self.unit.read(|w, u| u.complex_unit_in(w).map(|c| (c.handle(), physical(&c), animation(&c))))
        else {
            return EeGfx2DPoint::default();
        };
        let graphic = self.graphic_of(c);
        let mut t = p.location;
        let list = graphic.tag_points(a, kind as i32).expect("the impact's tag points");
        tags::scale(&mut t, p.scale);
        EeGfx2DPoint { has: true, point: tag_point(list, index as usize, p.frame, &t, None) }
    }
    /// `mUnit->GetModel()->mDefaultPoint`
    pub fn default_point(&self) -> Ge3DPoint {
        self.graphic_of(self.unit.handle).default_point()
    }
    /// The marching icons' unit (`EEE2DMarchingIcons`)
    pub fn icon_unit(&self) -> EeGfxIconUnit {
        if self.unit.handle == 0 {
            return EeGfxIconUnit::default();
        }
        self.unit.read(|w, u| {
            let class = u.class_in(w).expect("the unit's class");
            let mut facts = EeGfxIconUnit {
                has_unit: true,
                land_building: class.land_building(),
                tile_size: class.unit_class().fields.mTileSize as i32,
                ..Default::default()
            };
            if let Some(owner) = u.player_in(w) {
                facts.has_player = true;
                facts.player = owner.id();
                let c = u.complex_unit_in(w).expect("the unit's complex unit");
                let m = c.transform();
                facts.x = m[0][3];
                facts.y = m[1][3];
            }
            facts
        })
    }

    /// The light glows' unit: its light tags (kind 0xd) at its animation (at 0 without a complex unit) and where it
    /// stands (its tile's centre on the terrain without one: `terrain_z`)
    fn glow_tags(
        &self,
        terrain_z: &dyn Fn(f32, f32) -> f32,
    ) -> (Option<&'static EeGfxTagList>, Ge3DPoint, Option<(u64, Physical)>) {
        let graphic = self.graphic_of(self.unit.handle);
        let (tags, place, complex) = self.unit.read(|world, u| {
            if let Some(c) = u.complex_unit_in(world) {
                let p = physical(&c);
                (animation(&c), position(&p.location), Some((c.handle(), p)))
            } else {
                let class = u.class_in(world).expect("the unit's class");
                let (x, y) = u.tile_xy();
                let half = class.unit_class().fields.mTileSize as f32 * 0.5;
                (0, Ge3DPoint { x: half + x as f32, y: half + y as f32, z: 0.0 }, None)
            }
        });
        let list = graphic.tag_points(tags, 0xd);
        let place = if complex.is_none() { Ge3DPoint { z: terrain_z(place.x, place.y), ..place } } else { place };
        (list, place, complex)
    }
    /// `EEE2DLightGlow::SetUp` (0xe2067): the light tags' count and the unit's place
    pub fn glow_set_up(&self, terrain_z: &dyn Fn(f32, f32) -> f32) -> EeGfxGlowSetUp {
        let (list, position, _) = self.glow_tags(terrain_z);
        EeGfxGlowSetUp { count: count(list) as u32, position }
    }
    /// Light tag `i`'s name (its model's tag point name)
    pub fn glow_tag_name(&self, i: u32, terrain_z: &dyn Fn(f32, f32) -> f32) -> Vec<u8> {
        let (list, _, _) = self.glow_tags(terrain_z);
        let point = list.expect("the light tags").point(i as usize);
        tags::TagModels::tag_name(&CacheModels(cache()), point.model, point.index as usize)
    }
    /// `PlaceGlows`' unit (0xe266f): hidden for another player's cloaked unit or an unfinished land building; its
    /// light tags, its frame and its scaled location for `glow_point`
    pub fn glow_place(&self, terrain_z: &dyn Fn(f32, f32) -> f32) -> (EeGfxGlowPlace, GlowPlace) {
        let mut place = EeGfxGlowPlace { show: true, has_tags: false, position: Ge3DPoint::default() };
        let (list, position, p) = self.glow_tags(terrain_z);
        let (frame, mut location, scale);
        match p {
            Some((c, p)) => {
                place.show = self.unit.with_views(|v| {
                    let c = v.unit(c);
                    let cloaked = c.cloakable() && c.cloaked();
                    let hidden = cloaked && c.player_in(v.world).map(|o| o.handle()) != v.player().map(|p| p.handle());
                    let land = c.class_in(v.world).expect("the unit's class").land_building();
                    !hidden && (!land || c.is_built())
                });
                scale = p.scale;
                frame = p.frame;
                location = p.location;
            }
            None => {
                scale = self.unit.read(|_, u| u.stats().expect("the unit's stats").scale());
                frame = 0;
                location = identity();
                set_position(&mut location, position);
            }
        }
        if list.is_some() {
            tags::scale(&mut location, scale);
        }
        place.has_tags = list.is_some();
        place.position = position;
        (place, GlowPlace { list, frame, location })
    }
}

/// `PlaceGlows`' kept list, frame and scaled location.
pub struct GlowPlace {
    pub list: Option<&'static EeGfxTagList>,
    pub frame: u32,
    pub location: GeTransformation,
}

impl GlowPlace {
    /// Light tag `i` at the kept frame in the kept location
    pub fn point(&self, i: u32) -> Ge3DPoint {
        tag_point(self.list.expect("the light tags"), i as usize, self.frame, &self.location, None)
    }
}

/// `kActionDead`
const EE_GFX_ACTION_DEAD: u32 = 6003;
/// `kUnitCategoryGate`
const EE_GFX_CATEGORY_GATE: u64 = 0x19;

#[cfg(test)]
#[path = "effect_reads_tests.rs"]
pub(crate) mod tests;
