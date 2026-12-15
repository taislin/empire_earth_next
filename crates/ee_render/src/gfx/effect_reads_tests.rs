//! effect_reads.rs' tests: fake graphic objects, graphic effects and units at a layout this test registers (the
//! world's is the fill replay's, the test binary's one), read as the effect hosts read them. The tag points'
//! geometry over real lists is tags_tests.rs'; here the objects carry no tag store, so every reader takes its
//! "no list" path (the unit's own location or position), as the C++ did for a model without such points.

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
use ee_sim::world::unit::Unit;
use ee_sim::world::unit_fields::EeUnitsComplexUnitFields;

pub(crate) use ee_sim::geom::graphic_store::EeGameGraphicObject as FGobj;
use ee_sim::geom::graphic_store::{EeOrbital, EeTurretPart, GraphicAllocation, GraphicParts, GraphicTable};

use crate::gfx::geffect_table::TestEffect;

pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        set_test_layout(EeGfxObjectLayout {
            size: std::mem::size_of::<EeGfxObjectLayout>() as u64,
            gobj_fields: offset_of!(FGobj, fields) as u64,
            gobj_models: offset_of!(FGobj, mModels) as u64,
            gobj_textures: offset_of!(FGobj, mTextures) as u64,
            gobj_tags: offset_of!(FGobj, mTags) as u64,
            gobj_model: offset_of!(FGobj, mModel) as u64,
            gobj_default_point: offset_of!(FGobj, mDefaultPoint) as u64,
            gobj_top_point: offset_of!(FGobj, mTopPoint) as u64,
            complex_turret_angles: (offset_of!(Unit, complex) + offset_of!(EeUnitsComplexUnitFields, mTurretAngles))
                as u64,
            stats_model: (offset_of!(FStats, links)
                + offset_of!(ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeLinks, mModel))
                as u64,
            ..Default::default()
        });
    });
}

fn addr<T>(b: &T) -> usize {
    std::ptr::from_ref(b) as usize
}

thread_local! {
    static GRAPHIC: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn unit_graphic(_context: *mut c_void, _unit: u64) -> u64 {
    GRAPHIC.with(|g| g.get())
}

struct World {
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    token: ee_sim::world::WorldRead,
    unit_ids: Vec<ee_sim::ids::UnitId>,
    unit_handles: Vec<u64>,
    _class: Box<FClass>,
    _stats: Box<FStats>,
    _player: Box<FPlayer>,
    _command: Box<FCommand>,
    graphic: usize,
    saved_table: GraphicTable,
    _effect_object: Box<FGobj>,
    effect: TestEffect,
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
        drop(ee_sim::world::game_hooks::test_shared().graphics.replace(std::mem::take(&mut self.saved_table), |_| {}));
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
    let command = Box::new(FCommand::new(6003));
    let mut graphic = FGobj { mDefaultPoint: Ge3DPoint { x: 0.0, y: 0.0, z: 2.0 }, ..Default::default() };
    graphic.fields.mStartFrames[13] = 4;
    graphic.fields.mFrameTimes[13] = 50;
    graphic.fields.mFrameCounts[13] = 6;
    graphic.fields.mLastFrames[2] = 9;
    graphic.fields.mLoops[3] = true;
    graphic.mTextures[1] = crate::renderer::textures::AnimatedTextureId::from_raw(0x7100);
    graphic.mModels[2] = h(0x7200);
    graphic.mModel = h(0x7300);
    graphic.fields.mMediaIndex = 1;
    let parts = GraphicParts {
        turrets: [0x8100, 0x8200]
            .map(|id| EeTurretPart {
                mModel: h(id),
                mPosition: Default::default(),
                mTransformation: Default::default(),
            })
            .into(),
        orbitals: vec![EeOrbital { mModel: h(0x9100), mSpeed: 2.0, mAngle: 0.25 }],
        ..Default::default()
    };
    let mut table = GraphicTable::default();
    struct TestMedia;
    impl ee_sim::geom::graphic_store::GraphicMedia for TestMedia {
        fn load_media(&self, _: bool) -> i32 {
            0
        }
    }
    table.push(
        GraphicAllocation { record: graphic, parts, names: Box::new(std::array::from_fn(|_| Box::<[u8]>::default())) },
        |_| TestMedia,
    );
    let graphic = *table.indices().keys().next().unwrap();
    let saved_table = ee_sim::world::game_hooks::test_shared().graphics.replace(table, |_| {});
    stats.links.mModel = ee_sim::world::unit_class_fields::GraphicObjectHandle::from_raw(graphic);
    let effect_object = Box::new(FGobj { mModel: h(0x7400), ..Default::default() });
    let effect = TestEffect::new(
        &ee_sim::world::game_hooks::test_shared().graphic_effects,
        EeDataGraphicEffectFields { mSize: 3.0, mFlag1: true, mDuration: 1500, ..Default::default() },
        addr(&*effect_object),
    );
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
    GRAPHIC.with(|g| g.set(graphic as u64));
    let kept = graphic as u64;
    World {
        session: ee_sim::world::game_hooks::test_shared(),
        token: ee_sim::world::WorldRead::unpublished(),
        unit_ids,
        unit_handles,
        _class: class,
        _stats: stats,
        _player: player,
        _command: command,
        graphic,
        _effect_object: effect_object,
        effect,
        saved_table,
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
        graphic_effect: w.effect.0 as u64,
        graphic_object: &w.kept,
        unit_model: &w.unit_model,
        target: &w.target,
        target_id: None,
        from_unit: &w.none,
        to_unit: &w.none,
        plane_model: ge(w.plane as u32),
        volcano_model: &w.volcano,
        unit_graphic,
    }
}

fn ask<'a>(w: &'a World, r: &'a EeGfxEffectRefs, unit: usize) -> Ask<'a> {
    Ask {
        context: std::ptr::null_mut(),
        refs: r,
        unit: EffectUnit {
            token: EffectScope { world: &w.token, session: &w.session },
            handle: w.unit_handles[unit],
            id: Some(w.unit_ids[unit]),
        },
    }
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
    let graphics = &w.session.graphics;
    assert_eq!(Gobj(w.graphic).turret_part(graphics, || h(0x8200).unwrap()), Some(Some(1)));
    assert_eq!(Gobj(w.graphic).turret_part(graphics, || h(0x8300).unwrap()), Some(None));
    assert_eq!(Gobj(0).turret_part(graphics, || unreachable!()), None);
    assert_eq!(a.default_point(), Ge3DPoint { x: 0.0, y: 0.0, z: 2.0 });
}

#[test]
fn retained_ids_and_address_only_effects_resolve_the_same_live_unit() {
    let w = world(0x40);
    let handle = w.unit_handles[0];
    let stale = ee_sim::ids::UnitId::from_parts(u32::MAX - 1, 9);
    for id in [Some(w.unit_ids[0]), None, Some(stale), Some(w.unit_ids[1])] {
        let unit = EffectUnit { token: EffectScope { world: &w.token, session: &w.session }, handle, id };
        assert_eq!(unit.read(|_, u| u.unit_id()), Some(w.unit_ids[0]));
    }
    let missing =
        EffectUnit { token: EffectScope { world: &w.token, session: &w.session }, handle: 0, id: Some(w.unit_ids[0]) };
    assert!(missing.with_views(|v| v.source().is_none()));
}

#[test]
fn retained_unit_rechecks_live_state_after_a_callback_on_the_same_token() {
    let w = world(0x40);
    let id = w.unit_ids[0];
    let unit = EffectUnit {
        token: EffectScope { world: &w.token, session: &w.session },
        handle: w.unit_handles[0],
        id: Some(id),
    };
    let before = unit.read(|_, u| u.hit_points());
    ee_sim::world::game_hooks::with_world_mut(|world| {
        world.units_mut().get_mut(id).unwrap().unit.mHitPoints += 1;
    });
    assert_eq!(unit.read(|_, u| u.hit_points()), before + 1);
    ee_sim::world::game_hooks::with_world_mut(|world| {
        world.units_mut().remove(id).unwrap();
    });
    assert!(unit.with_views(|v| v.source().is_none()));
}

#[test]
fn swept_endpoints_resolve_physical_positions_and_defer_missing_tiles() {
    let w = world(0x1a);
    ee_sim::world::game_hooks::with_world(|sim| {
        let [placed, orphan] = [0, 1].map(|i| UnitView::from_world_id(sim, w.unit_ids[i]).unwrap());
        assert_eq!(try_unit_position_in(sim, &placed), Some(Ge3DPoint { x: 10.0, y: 20.0, z: 1.0 }));
        assert_eq!(try_unit_position_in(sim, &orphan), None);
    });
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
    let _turn = crate::gfx::effect_state::RANDOM_TESTS.lock();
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

#[test]
fn marching_lines_resolve_each_unit_endpoint_and_keep_the_fixed_point() {
    let w = world(0x2d);
    let fixed = Ge3DPoint { x: 7.0, y: 8.0, z: 9.0 };
    let here = Ge3DPoint { x: 10.0, y: 20.0, z: 1.0 };
    for (from, to, expected) in [
        (&w.none, &w.unit_handles[0], [fixed, here]),
        (&w.unit_handles[0], &w.none, [here, fixed]),
        (&w.unit_handles[0], &w.unit_handles[0], [here, here]),
    ] {
        let r = EeGfxEffectRefs { from_unit: from, to_unit: to, ..refs(&w) };
        assert_eq!(ask(&w, &r, 0).march_ends(&fixed, &fixed), expected);
    }
}

#[test]
fn tracer_resolves_both_complex_endpoints_and_transforms_the_target_offset() {
    let w = world(0x40);
    let r = EeGfxEffectRefs { target: &w.unit_handles[0], ..refs(&w) };
    let ends = ask(&w, &r, 0).tracer_ends(0, Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
    assert!(ends.has_target);
    assert_eq!(ends.end, Ge3DPoint { x: 11.0, y: 22.0, z: 4.0 });
}
