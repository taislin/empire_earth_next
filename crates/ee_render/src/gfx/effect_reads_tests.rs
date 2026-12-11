//! effect_reads.rs' tests: fake graphic objects, graphic effects and units at a layout this test registers (the
//! world's is the fill replay's, the test binary's one), read as the effect hosts read them. The tag points'
//! geometry over real lists is tags_tests.rs'; here the objects carry no tag store, so every reader takes its
//! "no list" path (the unit's own location or position), as the C++ did for a model without such points.

#![allow(clippy::vec_box)]

use std::mem::offset_of;
use std::sync::Once;

use super::*;

/// The fixtures' loaded model `n` (its index the fixture's number).
fn ge(n: u32) -> EeGfxModel {
    EeGfxModel::test_loaded(n)
}

/// The handle of the fixtures' loaded model `n`.
fn h(n: u32) -> Option<ee_sim::geom::model_handle::ModelHandle> {
    match ge(n) {
        EeGfxModel::Loaded(h) => Some(h),
        _ => None,
    }
}
use crate::gfx::effect_state::EeGfxEffectRecord;
use crate::gfx::golden_fill_replay::{FClass, FCommand, FPlayer, FStats};
use ee_data::media::EeDataMediaUse;
use ee_sim::world::unit::Unit;
use ee_sim::world::unit_fields::EeUnitsComplexUnitFields;

pub(crate) struct FGobj {
    pub(crate) fields: EeDataGraphicObjectFields,
    pub(crate) models: [Option<ee_sim::geom::model_handle::ModelHandle>; 14],
    pub(crate) textures: [Option<crate::renderer::textures::AnimatedTextureId>; 14],
    pub(crate) tag_points: [usize; 14],
    pub(crate) tags: usize,
    pub(crate) model: Option<ee_sim::geom::model_handle::ModelHandle>,
    pub(crate) default_point: Ge3DPoint,
    pub(crate) top_point: Ge3DPoint,
    pub(crate) turrets: [usize; 3],
    pub(crate) orbitals: [usize; 3],
    pub(crate) media_use: EeDataMediaUse,
}

impl Default for FGobj {
    fn default() -> Self {
        FGobj {
            fields: ee_data::tables::graphic_object_default(),
            models: [None; 14],
            textures: [None; 14],
            tag_points: [0; 14],
            tags: 0,
            model: None,
            default_point: Ge3DPoint::default(),
            top_point: Ge3DPoint::default(),
            turrets: [0; 3],
            orbitals: [0; 3],
            media_use: EeDataMediaUse::default(),
        }
    }
}

#[derive(Default)]
#[repr(C)]
struct FTurret {
    position: [f32; 3],
    model: Option<ee_sim::geom::model_handle::ModelHandle>,
}

#[derive(Default)]
#[repr(C)]
struct FOrbital {
    vtable: usize,
    model: Option<ee_sim::geom::model_handle::ModelHandle>,
    speed: f32,
    angle: f32,
}

#[derive(Default)]
#[repr(C)]
pub(crate) struct FGeffect {
    pub(crate) count: usize,
    pub(crate) fields: EeDataGraphicEffectFields,
    pub(crate) object: usize,
    pub(crate) linked: [usize; 3],
    pub(crate) num_loads: i32,
}

pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        set_test_layout(EeGfxObjectLayout {
            size: std::mem::size_of::<EeGfxObjectLayout>() as u64,
            gobj_fields: offset_of!(FGobj, fields) as u64,
            gobj_models: offset_of!(FGobj, models) as u64,
            gobj_textures: offset_of!(FGobj, textures) as u64,
            gobj_tag_points: offset_of!(FGobj, tag_points) as u64,
            gobj_tags: offset_of!(FGobj, tags) as u64,
            gobj_model: offset_of!(FGobj, model) as u64,
            gobj_default_point: offset_of!(FGobj, default_point) as u64,
            gobj_top_point: offset_of!(FGobj, top_point) as u64,
            gobj_turret_parts: offset_of!(FGobj, turrets) as u64,
            gobj_orbitals: offset_of!(FGobj, orbitals) as u64,
            turret_part_model: offset_of!(FTurret, model) as u64,
            orbital_model: offset_of!(FOrbital, model) as u64,
            orbital_speed: offset_of!(FOrbital, speed) as u64,
            orbital_angle: offset_of!(FOrbital, angle) as u64,
            geffect_fields: offset_of!(FGeffect, fields) as u64,
            geffect_object: offset_of!(FGeffect, object) as u64,
            complex_turret_angles: (offset_of!(Unit, complex) + offset_of!(EeUnitsComplexUnitFields, mTurretAngles))
                as u64,
            stats_model: (offset_of!(FStats, links)
                + offset_of!(ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeLinks, mModel))
                as u64,
            geffect_linked: offset_of!(FGeffect, linked) as u64,
            gobj_media_use: offset_of!(FGobj, media_use) as u64,
            geffect_num_loads: offset_of!(FGeffect, num_loads) as u64,
            ..Default::default()
        });
    });
}

fn addr<T>(b: &T) -> usize {
    std::ptr::from_ref(b) as usize
}

/// A vector's three words over `items`.
fn vector(items: &[usize]) -> [usize; 3] {
    let begin = items.as_ptr() as usize;
    let end = begin + std::mem::size_of_val(items);
    [begin, end, end]
}

thread_local! {
    static GRAPHIC: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn unit_graphic(_context: *mut c_void, _unit: u64) -> u64 {
    GRAPHIC.with(|g| g.get())
}

struct World {
    unit_ids: Vec<ee_sim::ids::UnitId>,
    unit_handles: Vec<u64>,
    _class: Box<FClass>,
    _stats: Box<FStats>,
    _player: Box<FPlayer>,
    _command: Box<FCommand>,
    graphic: Box<FGobj>,
    _effect_object: Box<FGobj>,
    effect: Box<FGeffect>,
    _turrets: Vec<Box<FTurret>>,
    _orbitals: Vec<Box<FOrbital>>,
    _lists: Vec<Vec<usize>>,
    record: *mut EeGfxEffectRecord,
    kept: u64,
    unit_model: u64,
    target: u64,
    none: u64,
    volcano: EeGfxModel,
    plane: u64,
}

impl Drop for World {
    fn drop(&mut self) {
        ee_sim::world::game_hooks::with_world_mut(|w| {
            for &id in &self.unit_ids {
                w.units_mut().remove(id);
            }
        });
        // SAFETY: the record of `ee_gfx_effect_record_new`
        unsafe { crate::gfx::ffi_effect::ee_gfx_effect_record_free(self.record) };
    }
}

fn moved(x: f32, y: f32, z: f32) -> [[f32; 4]; 4] {
    let mut t = GeTransformation::IDENTITY;
    t.m[0][3] = x;
    t.m[1][3] = y;
    t.m[2][3] = z;
    t.m
}

/// A complex unit (index 0) of class tile size 2 and a plain unit (index 1), the graphic object they show, the
/// effect's graphic effect and its own object.
fn world(kind: i32) -> World {
    register();
    let mut class = FClass::new();
    class.fields.mTileSize = 2;
    class.fields.mIsLandBuildingClass = true;
    let mut stats = FStats::new(None);
    stats.fields.mScale = 1.5;
    stats.fields.mMaxHitPoints = 80;
    let mut player = Box::new(FPlayer::default());
    player.head.rts.mPlayerID = 3;
    let command = Box::new(FCommand { kind: 6003 });
    let mut graphic = Box::new(FGobj::default());
    graphic.default_point = Ge3DPoint { x: 0.0, y: 0.0, z: 2.0 };
    graphic.fields.mStartFrames[13] = 4;
    graphic.fields.mFrameTimes[13] = 50;
    graphic.fields.mFrameCounts[13] = 6;
    graphic.fields.mLastFrames[2] = 9;
    graphic.fields.mLoops[3] = true;
    graphic.textures[1] = crate::renderer::textures::AnimatedTextureId::from_raw(0x7100);
    graphic.models[2] = h(0x7200);
    graphic.model = h(0x7300);
    stats.links.mModel = ee_sim::world::unit_class_fields::GraphicObjectHandle::from_raw(addr(&*graphic));
    let turrets = vec![
        Box::new(FTurret { model: h(0x8100), ..Default::default() }),
        Box::new(FTurret { model: h(0x8200), ..Default::default() }),
    ];
    let orbitals = vec![Box::new(FOrbital { model: h(0x9100), speed: 2.0, angle: 0.25, ..Default::default() })];
    let lists =
        vec![turrets.iter().map(|t| addr(&**t)).collect::<Vec<_>>(), orbitals.iter().map(|o| addr(&**o)).collect()];
    graphic.turrets = vector(&lists[0]);
    graphic.orbitals = vector(&lists[1]);
    let effect_object = Box::new(FGobj { model: h(0x7400), ..Default::default() });
    let mut effect = Box::new(FGeffect::default());
    effect.fields.mSize = 3.0;
    effect.fields.mFlag1 = true;
    effect.fields.mDuration = 1500;
    effect.object = addr(&*effect_object);
    let class_id = ee_sim::ids::ClassId::new(500);
    let player_id = ee_sim::ids::PlayerId::new(3).unwrap();
    let mut sim_player = Box::new(ee_sim::world::Player::new());
    sim_player.rts.mPlayerID = 3;
    let mut u0 = Box::new(Unit::new(true));
    let mut u1 = Box::new(Unit::new(false));
    for u in [&mut u0, &mut u1] {
        u.unit.mUnitClass = Some(class_id);
        u.unit.mStats = ee_sim::ids::StatsHandle::from_raw(addr(&*stats));
        u.rts.mPlayer = Some(player_id);
        u.unit.mHitPoints = 40;
        u.rts.mObjectKind.mValue = 1;
    }
    u0.rts.mObjectKind.mValue = 2;
    u0.physical_model.location.m = moved(10.0, 20.0, 1.0);
    u0.physical_model.scale = 0.5;
    u0.physical_model.frame = 7;
    u0.complex.mAnimation = 2;
    u0.complex.mCommand = ee_sim::ids::ActionHandle::from_raw(addr(&*command));
    u1.rts.mTileX = 4;
    u1.rts.mTileY = 6;
    let (id0, h0, id1, h1) = ee_sim::world::game_hooks::with_world_mut(|w| {
        w.set_player(player_id, sim_player);
        let mut c = FClass::new();
        c.fields.mTileSize = 2;
        c.fields.mIsLandBuildingClass = true;
        w.unit_classes_mut().insert(class_id, c);
        let (id0, h0) = w.units_mut().insert(u0, true);
        w.units_mut().get_mut(id0).unwrap().unit.mComplexUnit = Some(id0);
        let (id1, h1) = w.units_mut().insert(u1, true);
        (id0, h0, id1, h1)
    });
    let unit_ids = vec![id0, id1];
    let unit_handles = vec![h0, h1];
    GRAPHIC.with(|g| g.set(addr(&*graphic) as u64));
    let kept = addr(&*graphic) as u64;
    World {
        unit_ids,
        unit_handles,
        _class: class,
        _stats: stats,
        _player: player,
        _command: command,
        graphic,
        _effect_object: effect_object,
        effect,
        _turrets: turrets,
        _orbitals: orbitals,
        _lists: lists,
        record: crate::gfx::ffi_effect::ee_gfx_effect_record_new(kind),
        kept,
        unit_model: kept,
        target: 0,
        none: 0,
        volcano: EeGfxModel::NULL,
        plane: 0x7500,
    }
}

fn refs(w: &World) -> EeGfxEffectRefs {
    EeGfxEffectRefs {
        record: w.record,
        graphic_effect: addr(&*w.effect) as u64,
        graphic_object: &w.kept,
        unit_model: &w.unit_model,
        target: &w.target,
        from_unit: &w.none,
        to_unit: &w.none,
        plane_model: ge(w.plane as u32),
        volcano_model: &w.volcano,
        unit_graphic,
    }
}

fn ask<'a>(w: &World, r: &'a EeGfxEffectRefs, unit: usize) -> Ask<'a> {
    Ask { context: std::ptr::null_mut(), refs: r, unit: w.unit_handles[unit], player: 0 }
}

#[test]
fn the_kept_objects_members_and_records() {
    let w = world(0x1a);
    let r = refs(&w);
    let a = ask(&w, &r, 0);
    assert_eq!(a.texture_at(1), EeGfxTexture::loaded(crate::renderer::textures::AnimatedTextureId::from_raw(0x7100)));
    assert_eq!(a.model_at(2), ge(0x7200));
    assert_eq!(a.model(), ge(0x7300));
    assert_eq!(a.unit_model_at(2), ge(0x7200));
    assert_eq!(a.animation13(), EeGfxAnimation { start: 4, frame_time: 50, frame_count: 6 });
    assert_eq!(a.frames(2).last, 9);
    assert!(a.loops(3) && !a.loops(2));
    assert_eq!(a.orbital_count(), 1);
    assert_eq!(a.orbital(0), EeGfxOrbital { model: ge(0x9100), speed: 2.0, angle: 0.25 });
    assert_eq!(Gobj(addr(&*w.graphic)).num_parts(), 2);
    assert_eq!(Gobj(addr(&*w.graphic)).find_turret_part(h(0x8200)), (0, Some(1)));
    assert_eq!(Gobj(addr(&*w.graphic)).find_turret_part(h(0x8300)), (3, None));
    assert_eq!(a.default_point(), Ge3DPoint { x: 0.0, y: 0.0, z: 2.0 });
}

#[test]
fn the_unit_reads_its_physical_model() {
    let w = world(0x1a);
    let r = refs(&w);
    let a = ask(&w, &r, 0);
    assert_eq!(a.unit_frame(), EeGfxUnitFrame { frame: 7, animation: 2 });
    assert_eq!(a.beam_unit(), EeGfxBeamUnit { complex: true, animation: 2, frame: 7 });
    assert_eq!(ask(&w, &r, 1).beam_unit(), EeGfxBeamUnit::default());
    let s = a.smoke_unit(0x2c);
    assert!(s.has_unit && !s.has_tag_points);
    assert_eq!(s.position, Ge3DPoint { x: 10.0, y: 20.0, z: 1.0 });
    assert_eq!(s.command, 6003);
}

#[test]
fn without_tag_points_the_readers_take_the_units_own_place() {
    let w = world(0x1a);
    let r = refs(&w);
    let a = ask(&w, &r, 0);
    let mut moved_to = false;
    let mut rec = EeGfxEffectRecord::new(0x1a);
    a.follow(&mut rec, |_| moved_to = true);
    assert!(moved_to);
    assert_eq!(rec.transformation.m, moved(10.0, 20.0, 1.0));
    let seed = crate::gfx::effect_state::random_seed();
    assert_eq!(a.spawn_point(5), Ge3DPoint { x: 10.0, y: 20.0, z: 1.0 });
    assert_eq!(crate::gfx::effect_state::random_seed(), seed, "no random draw without points");
    assert_eq!(a.tag_count(5), 0);
    assert_eq!(ask(&w, &r, 1).tag_count(5), -1);
    assert_eq!(a.vent_count(), 0);
    assert_eq!(a.spawn_count(), 0);
    // the emitter follows its unit (flag 1) without a list: its position in its unscaled location
    let e = a.emitter_unit(0);
    assert!(e.has_unit && e.complex && e.dead);
    assert_eq!(e.location, Ge3DPoint { x: 10.0, y: 20.0, z: 1.0 });
    assert_eq!(e.transformation.m, moved(10.0, 20.0, 1.0));
    assert_eq!(e.hit_points, 40);
    let plain = ask(&w, &r, 1).emitter_unit(0);
    assert!(plain.has_unit && !plain.complex);
    assert_eq!(plain.hit_points, 40);
}

#[test]
fn the_tracer_without_a_list_starts_at_the_stats_default_point() {
    let w = world(0x40);
    let r = refs(&w);
    let a = ask(&w, &r, 0);
    let ends = a.tracer_ends(0, Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
    assert_eq!(ends.start, Ge3DPoint { x: 10.0, y: 20.0, z: 3.0 });
    assert_eq!(ends.end, Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
    assert!(!ends.has_target);
}

#[test]
fn the_icons_and_glows_read_the_owner_and_the_tile() {
    let w = world(0x2d);
    let r = refs(&w);
    let icon = ask(&w, &r, 0).icon_unit();
    assert!(icon.has_unit && icon.land_building && icon.has_player);
    assert_eq!((icon.tile_size, icon.player, icon.x, icon.y), (2, 3, 10.0, 20.0));
    let z = |x: f32, y: f32| x + y;
    let set_up = ask(&w, &r, 1).glow_set_up(&z);
    // the plain unit's tile centre (4 + 1, 6 + 1) on the "terrain"
    assert_eq!(set_up, EeGfxGlowSetUp { count: 0, position: Ge3DPoint { x: 5.0, y: 7.0, z: 12.0 } });
    let (place, kept) = ask(&w, &r, 0).glow_place(&z);
    // an unfinished land building's glows are hidden
    assert!(!place.show && !place.has_tags);
    assert_eq!(kept.frame, 7);
    assert_eq!(kept.location.m, moved(10.0, 20.0, 1.0), "no list: the location unscaled");
}

#[test]
fn the_members_positions_and_ids() {
    let w = world(0x2d);
    let r = refs(&w);
    let a = ask(&w, &r, 0);
    assert_eq!(a.plane_model(), ge(0x7500));
    assert!(a.volcano_model().is_null());
    assert_eq!(a.effect_duration(), 1500);
    assert_eq!(a.tracer_target_id(), 0xffff_ffff);
    assert_eq!(a.march_unit_id(0), -1);
    let (from, to) = (Ge3DPoint { x: 1.0, y: 0.0, z: 0.0 }, Ge3DPoint { x: 2.0, y: 0.0, z: 0.0 });
    assert_eq!(a.march_ends(&from, &to), [from, to]);
    let here = Ge3DPoint { x: 10.0, y: 20.0, z: 1.0 };
    assert_eq!(a.unit_position(), here);
    assert_eq!(a.complex_position(), here);
    assert_eq!(a.unit_point(), here);
    // the plain unit off a tile: its tile's centre at 0
    assert_eq!(ask(&w, &r, 1).unit_point(), Ge3DPoint { x: 4.5, y: 6.5, z: 0.0 });
    assert_eq!(a.gate_open(), None, "not a gate");
    let c = a.confirm_unit();
    assert_eq!(c.position, here);
    assert!(!c.tree && !c.dead_top, "alive");
}
