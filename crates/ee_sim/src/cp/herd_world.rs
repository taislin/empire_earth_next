//! The herd host's bodies that call several C++ operations (AI Thread cluster round 7; were `ee_cp_herd_host`'s
//! multi-statement cases in EEHerd.cpp): the unit's record from the world views, the formations, `CanStandOn`,
//! `GiveGoal` and the goals, `GiveBirth`'s newborn, the attacker's and holder's release, the units in a rectangle
//! with the herd's filter, the area's hull bounds and test; and the one-call operations those bodies ask (player/tech
//! round 10: were `ee_cp_herd_host`'s cases, EEHerd.cpp, deleted), in the original's order. Absent from a test binary but [`herd_filter`].

// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

// ---- the herd host's one-statement operations the bodies below ask (EEHerd.cpp)
/// unit `a`'s `mWaypoints.size()`; `mStats->mModel` (its `EEMedia`)
pub const EE_CP_HERD_UNIT_WAYPOINTS: i32 = 64;
pub const EE_CP_HERD_UNIT_MODEL: i32 = 65;
/// `EEFormation::Create(6)`; the formation `b`'s `Dereference()` (67..71, its members and Place: the formation's
/// Rust record, formations/units.rs, units round 14)
pub const EE_CP_HERD_FORM_NEW: i32 = 66;
pub const EE_CP_HERD_FORM_DEREF: i32 = 72;
/// the tile unit `b`'s `IsPassableBy(a)`; unit `a`'s class `CanMoveOnTerrain(a, v0)`; `GetTileAtLocation((v0, v1))`
pub const EE_CP_HERD_PASSABLE_BY: i32 = 73;
pub const EE_CP_HERD_CAN_MOVE_ON: i32 = 74;
pub const EE_CP_HERD_TILE_AT: i32 = 75;
/// `mHolder->ReleaseHeld(a)` (the two NULL stores, 76 and 78: herd_op over the record)
pub const EE_CP_HERD_RELEASE_HELD: i32 = 77;
/// unit `a`'s goal queue 0's goal `v0`; whether the goal `b` is a location goal; its `GetLocation()` into `f0..f2`
pub const EE_CP_HERD_GOAL_AT: i32 = 79;
pub const EE_CP_HERD_GOAL_IS_LOCATION: i32 = 80;
pub const EE_CP_HERD_GOAL_POINT: i32 = 81;
/// the goals: `NewLocation(f0, f1, f2, v0, v1, v2, f3, false, false)`, `NewLocation(&(f0, f1, f2), v0, v1, v2, f3,
/// false, false)`, `NewAttackUnit(a, b, true, false)`
pub const EE_CP_HERD_NEW_LOCATION: i32 = 82;
pub const EE_CP_HERD_NEW_LOCATION_AT: i32 = 83;
pub const EE_CP_HERD_NEW_ATTACK: i32 = 84;
/// unit `a`'s `SetGoal(b, v0, 0)`, `StartAction(v0)`, `mUnitClass->ActionChanged(a)`; `delete b`
pub const EE_CP_HERD_SET_GOAL: i32 = 85;
pub const EE_CP_HERD_START_ACTION: i32 = 86;
pub const EE_CP_HERD_ACTION_CHANGED: i32 = 87;
pub const EE_CP_HERD_DELETE_GOAL: i32 = 88;
/// animal `a`'s `GetUnitClass()`, `GetNewbornGrowth()` into `f0`; class `a`'s `CreateUnit(v0, v1, v2, 0, NULL)`;
/// `dynamic_cast<EEComplexUnit*>` of unit `a`
pub const EE_CP_HERD_ANIMAL_CLASS: i32 = 89;
pub const EE_CP_HERD_NEWBORN_GROWTH: i32 = 90;
pub const EE_CP_HERD_CREATE_UNIT: i32 = 91;
pub const EE_CP_HERD_TO_COMPLEX: i32 = 92;
/// unit `a`'s `SetTargetSearchTimer(v0)`, `HoldUnit(b)`
pub const EE_CP_HERD_SET_TARGET_SEARCH: i32 = 93;
pub const EE_CP_HERD_HOLD_UNIT: i32 = 94;
// (95, 96 were the path request's cancel and Dereference: herd.rs over ee_sim::astar request.rs)

/// The animal table's reads `ee_cp_animal_host` answers (EEPlayer.cpp; the table is C++): `EEAnimal::Get(v)`, the
/// animal `v`'s record (`EeDataAnimalFields`), its `mMedia`, its `GetUnitClass()`; whether the unit `v` is an animal
/// on the map (`EEHerd::IsAnimalOnMap`)
pub const EE_CP_ANIMAL_GET: i32 = 0;
pub const EE_CP_ANIMAL_FIELDS: i32 = 1;
pub const EE_CP_ANIMAL_MEDIA: i32 = 2;
pub const EE_CP_ANIMAL_CLASS: i32 = 3;
/// `EEAnimal::Find(v)`: the last animal of unit type `v`, or 0
pub const EE_CP_ANIMAL_FIND: i32 = 4;

/// cbindgen:ignore
#[cfg_attr(test, allow(dead_code))]
mod k {
    pub(super) const MOVEMENT_SEA: u8 = 4;
    pub(super) const TYPE_FISHING_BOAT_STONE: u32 = 0x6c;
    pub(super) const TYPE_FISHING_BOAT_BRONZE: u32 = 0x6d;
    pub(super) const TYPE_FISHING_BOAT_MODERN: u32 = 0xd3;
    pub(super) const CATEGORY_SUBMERGED_NAVAL: u32 = 0xa;
    pub(super) const CATEGORY_SEA_ANIMAL: u32 = 0x1b;
    pub(super) const ACTION_INITIAL_ATTACK_STATE: i64 = 2016;
    pub(super) const ACTION_PREPARE_TO_MOVE: i64 = 8000;
}
use k::*;

/// What the herd's unit filter reads of a unit.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FilterUnit {
    pub on_map: bool,
    pub domains: u8,
    pub unit_type: u32,
    pub category: u32,
    pub player_id: u32,
    pub hit_points: i32,
}

/// The filter of Chase/GetPrey (`EEHerdUnitFilter`): a living sea-going unit on the map, on `continent` (0: any),
/// either a fishing boat (`huntable`) or a non-gaia unit that is no submarine or sea animal, moving when `moving`
/// (more than one waypoint). `unit_continent` and `waypoints` are asked only where the original's `&&` asked them.
pub(crate) fn herd_filter(
    huntable: bool,
    moving: bool,
    continent: u16,
    u: &FilterUnit,
    unit_continent: impl FnOnce() -> u16,
    waypoints: impl FnOnce() -> i64,
) -> bool {
    if u.domains & MOVEMENT_SEA == 0 || !u.on_map {
        return false;
    }
    let kind = if huntable {
        u.unit_type >= TYPE_FISHING_BOAT_STONE
            && (u.unit_type <= TYPE_FISHING_BOAT_BRONZE || u.unit_type == TYPE_FISHING_BOAT_MODERN)
    } else {
        u.category != CATEGORY_SUBMERGED_NAVAL && u.category != CATEGORY_SEA_ANIMAL && u.player_id != 0
    };
    kind && (continent == 0 || unit_continent() == continent) && (!moving || waypoints() > 1) && u.hit_points > 0
}

#[cfg(not(test))]
pub(crate) use game::*;

#[cfg(not(test))]
pub mod game {
    use std::ffi::c_void;

    use super::super::herd::{self, EeHerdIo};
    use super::*;
    use crate::world::{ClassView, UnitView, WorldRead, WorldView};

    /// `kUnitFamilyAnimal`, `kUnitFamilyFish`
    const FAMILY_ANIMAL: u32 = 0x11;
    const FAMILY_FISH: u32 = 0x12;

    /// Whether unit `unit` (an `EEUnit*`) is a placed animal or fish of a known animal type (was
    /// `EEHerd::IsAnimalOnMap`, EEPlayer.cpp; player/tech round 11).
    pub fn ee_cp_is_animal_on_map(unit: u64) -> bool {
        let Some((tile_x, tile_y, family, unit_type)) = crate::cp::cp_world(|w| {
            let id = crate::cp::unit_id_in(w, unit)?;
            let u = w.units().get(id)?;
            let cls = w.class(u.unit.mUnitClass?)?;
            Some((u.rts.mTileX, u.rts.mTileY, cls.fields.mFamily, cls.fields.mUnitType as i32))
        }) else {
            return false;
        };
        (family == FAMILY_ANIMAL || family == FAMILY_FISH)
            && (crate::host::game().ee_cp_animal_host)(EE_CP_ANIMAL_FIND, unit_type as i64 as u64) != 0
            && tile_x != -10000
            && tile_y != -10000
    }

    /// `herd->GetAnimal()`'s record (`herd` a live `EEHerd*`; units round 21: the unit AI's herd flags)
    ///
    /// # Safety
    /// A live herd of a live animal.
    pub(crate) unsafe fn herd_animal(herd: u64) -> *const ee_data::tables::EeDataAnimalFields {
        let f = crate::cp::herd_game::ee_cp_herd_record(herd);
        // SAFETY: the caller's contract
        let p = (crate::host::game().ee_cp_animal_host)(EE_CP_ANIMAL_FIELDS, (*f).mAnimal) as usize;
        std::ptr::with_exposed_provenance(p)
    }

    /// `gPhysics->GetRandom(min, max)` (ee_game rts physics.rs `random_range`): one draw scaled to `min..=max`,
    /// rounded (`UMFloatToLong`), a result past `max` clamped.
    pub(crate) fn random_long(min: i32, max: i32) -> i32 {
        let limit = max.wrapping_add(1);
        let value = crate::units::uc_view::physics_generate() * limit.wrapping_sub(min) as f32 + min as f32;
        let result = ee_base::math::um::lrintf(value) as i32;
        if result == limit {
            max
        } else {
            result
        }
    }

    /// An area's draws (the town's and the herd's random point: `EE_CP_HERD_RANDOM_LONG`; 0 for any other).
    pub(crate) fn area_draw(op: i32, io: &EeHerdIo) -> i64 {
        if op == herd::EE_CP_HERD_RANDOM_LONG {
            random_long(io.v[0] as i32, io.v[1] as i32) as i64
        } else {
            0
        }
    }

    /// The herd's one-call operations (were `ee_cp_herd_host`'s cases, EEHerd.cpp): each the Rust body or record
    /// its C++ member reached. `a`, `b` units (`EEComplexUnit*`), goals, formations, animals or media.
    pub(crate) fn cpp(herd: u64, op: i32, a: u64, b: u64, io: &mut EeHerdIo) -> i64 {
        use crate::cp::{cp_world as with_sim_world, cp_world_mut as with_sim_world_mut};
        use crate::units::group_obj::GroupHost;
        use herd::*;
        let _ = herd;
        let p = |h: u64| std::ptr::with_exposed_provenance_mut::<c_void>(h as usize);
        let v = io.v;
        // SAFETY: `herd`, `a`, `b` are live simulation objects for the requested operation.
        unsafe {
            match op {
                EE_CP_HERD_REF => crate::units::unit_calls::shims::reference(a as usize),
                EE_CP_HERD_DEREF => crate::units::unit_calls::shims::dereference(a as usize),
                EE_CP_HERD_SET_HERD
                | EE_CP_HERD_SET_GRAZE
                | EE_CP_HERD_SET_GROW_TIME
                | EE_CP_HERD_SET_TARGET_SEARCH => with_sim_world_mut(|w| {
                    let Some(id) = crate::cp::unit_id_in(w, a) else { return };
                    if let Some(u) = w.units_mut().get_mut(id) {
                        match op {
                            EE_CP_HERD_SET_HERD => u.complex.mHerd = crate::ids::HerdHandle::from_u64(b),
                            EE_CP_HERD_SET_GRAZE => u.complex.mGrazeTime = v[0] as u32,
                            EE_CP_HERD_SET_GROW_TIME => u.complex.mGrowTime = v[0] as u32,
                            EE_CP_HERD_SET_TARGET_SEARCH => u.complex.mTargetSearchTimer = v[0] as i32,
                            _ => unreachable!(),
                        }
                    }
                }),
                EE_CP_HERD_SET_GROWTH => {
                    crate::units::cu_body::game::ee_units_cu_body(
                        crate::units::cu_world::EE_UNITS_CU_DO_SET_GROWTH,
                        p(a),
                        i64::from(io.f[0].to_bits()),
                        0,
                        0,
                    );
                }
                EE_CP_HERD_RANDOM_FLOAT => {
                    io.f[0] = crate::units::uc_view::physics_generate() * (io.f[1] - io.f[0]) + io.f[0];
                }
                EE_CP_HERD_RANDOM | EE_CP_HERD_GENERATE => io.f[0] = crate::units::uc_view::physics_generate(),
                EE_CP_HERD_MAP_EDGE => {
                    // GetRandomContinent(kContinentCategoryMapEdge, gPhysics->mRandom)
                    let mut cm_io = crate::astar::cm_io::EeAStarCmIo::default();
                    let random =
                        crate::astar::cm_io::call_host(crate::astar::cm_world::EE_ASTAR_CM_PHYSICS_RANDOM, &mut cm_io)
                            as u64;
                    return crate::astar::world_view::registered().random_continent(5, random) as i64;
                }
                EE_CP_HERD_UNIT_WAYPOINTS => return crate::units::waypoints::list(a).len() as i64,
                EE_CP_HERD_UNIT_MODEL => {
                    // mStats->mModel (the upgrade's links record; an EEGraphicObject is its EEMedia)
                    let stats = with_unit(a, |u| crate::ids::StatsHandle::opt_raw(u.unit.mStats)).unwrap_or(0);
                    return (*std::ptr::with_exposed_provenance::<crate::world::UnitClassUpgrade>(stats)).model_handle()
                        as i64;
                }
                EE_CP_HERD_FORM_NEW => return crate::units::group_host::GameGroups.formation_new(6) as i64,
                EE_CP_HERD_FORM_DEREF => crate::units::group_host::GameGroups.formation_dereference(b),
                EE_CP_HERD_PASSABLE_BY => {
                    return crate::units::unit_calls::game::ee_units_unit_call(
                        crate::units::unit_calls::EE_UNITS_VC_IS_PASSABLE_BY,
                        p(b),
                        a as i64,
                        0,
                        0,
                        0,
                    )
                }
                EE_CP_HERD_CAN_MOVE_ON => {
                    let (class_h, stats_h) = with_unit(a, |u| {
                        (
                            crate::units::rec::class_handle(u.unit.mUnitClass),
                            crate::ids::StatsHandle::opt_u64(u.unit.mStats),
                        )
                    })
                    .unwrap_or((0, 0));
                    let t = WorldRead::begin();
                    let Some(class) = ClassView::of(&t, class_h) else { return 0 };
                    let stats = crate::world::StatsView::of(&t, stats_h);
                    return i64::from(
                        crate::units::cls_answers::ee_units_cls_can_move_on_terrain(
                            class.fields().get(),
                            stats.map(|s| s.fields().get()),
                            v[0] as i32,
                        ) != 0,
                    );
                }
                EE_CP_HERD_TILE_AT => {
                    let t = WorldRead::begin();
                    return WorldView::global(&t)
                        .and_then(|w| w.map())
                        .and_then(|m| m.tile(v[0] as i32 as i64, v[1] as i32 as i64))
                        .map_or(0, |tile| tile.handle() as i64);
                }
                EE_CP_HERD_RELEASE_HELD => {
                    let holder = with_sim_world(|w| {
                        let units = w.units();
                        units.get_by_handle(a).map_or(0, |u| units.handle_of_opt(u.complex.mHolder))
                    });
                    crate::units::cu_body::game::ee_units_cu_body(
                        crate::units::cu_world::EE_UNITS_CU_DO_RELEASE_HELD,
                        p(holder),
                        a as i64,
                        0,
                        0,
                    );
                }
                EE_CP_HERD_GOAL_AT => {
                    let q = crate::units::goals::unit_queues(a)[0];
                    return (&(*q).goals)[v[0] as usize] as i64;
                }
                EE_CP_HERD_GOAL_IS_LOCATION => {
                    return i64::from(
                        b != 0
                            && crate::units::goal_obj::goal_kind_at(b as usize)
                                == crate::units::location::GOAL_LOCATION,
                    )
                }
                EE_CP_HERD_GOAL_POINT => {
                    let q = crate::units::goal_calls::ee_units_location_goal_point(b);
                    io.f[0] = q.x;
                    io.f[1] = q.y;
                    io.f[2] = q.z;
                }
                EE_CP_HERD_NEW_LOCATION | EE_CP_HERD_NEW_LOCATION_AT => {
                    // NewLocation(f0, f1, f2, v0, v1, v2, f3, false, false) (the point form unpacks f0..f2 the same)
                    return crate::units::goal_calls::ee_units_goal_new_location(
                        v[0] != 0,
                        io.f[0],
                        io.f[1],
                        io.f[2],
                        v[1] != 0,
                        v[2] != 0,
                        io.f[3],
                        false,
                        0,
                    ) as usize as i64;
                }
                EE_CP_HERD_NEW_ATTACK => {
                    // NewAttackUnit(a, b, true, false)
                    return crate::units::goal_calls::ee_units_goal_new_call(
                        2,
                        true,
                        crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK,
                        a,
                        b,
                        0,
                        0,
                        0,
                    ) as usize as i64;
                }
                EE_CP_HERD_SET_GOAL => crate::units::goals::ee_units_unit_set_goal(a, b, v[0] != 0, 0),
                EE_CP_HERD_START_ACTION => {
                    crate::units::cu_body::game::ee_units_cu_body(
                        crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION,
                        p(a),
                        v[0] as i32 as i64,
                        0,
                        0,
                    );
                }
                EE_CP_HERD_ACTION_CHANGED => {
                    let class = p(crate::units::rec::unit_class_handle(a));
                    crate::units::uck_kinds::game::ee_units_uck_call(
                        crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED,
                        class,
                        p(a),
                        0,
                        0,
                        0,
                        0.0,
                    );
                }
                EE_CP_HERD_DELETE_GOAL => crate::units::goal_obj::goal_delete(b),
                EE_CP_HERD_ANIMAL_CLASS => {
                    return (crate::host::game().ee_cp_animal_host)(EE_CP_ANIMAL_CLASS, a) as i64
                }
                EE_CP_HERD_NEWBORN_GROWTH => {
                    let f =
                        std::ptr::with_exposed_provenance::<ee_data::tables::EeDataAnimalFields>((crate::host::game()
                            .ee_cp_animal_host)(
                            EE_CP_ANIMAL_FIELDS,
                            a,
                        )
                            as usize);
                    io.f[0] = (*f).mNewbornGrowth;
                }
                EE_CP_HERD_CREATE_UNIT => {
                    // CreateUnit(v0, v1, v2, false, NULL)
                    return crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                        crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT,
                        p(a),
                        std::ptr::null_mut(),
                        0,
                        i64::from(v[0] as i32 as u32) | (i64::from(v[1] as i32 as u32) << 32),
                        (v[2] as u32 as i32 as i64) * 2,
                        std::ptr::null_mut(),
                    );
                }
                EE_CP_HERD_TO_COMPLEX => {
                    // EEUnitCast<EEComplexUnit>(a)
                    let complex = with_unit(a, |u| {
                        crate::units::kinds::object_kinds_of(u.rts.mObjectKind.mValue)
                            & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT
                            != 0
                    })
                    .unwrap_or(false);
                    return if complex { a as i64 } else { 0 };
                }
                EE_CP_HERD_HOLD_UNIT => {
                    crate::units::cu_small::game::ee_units_cu_small(
                        crate::units::cu_small::EE_UNITS_CU_S_DO_HOLD_UNIT,
                        p(a),
                        p(b),
                        0,
                    );
                }
                EE_CP_HERD_MEDIA_LOAD | EE_CP_HERD_MEDIA_UNLOAD => {
                    (crate::host::game().ee_units_media_load)(a, op == EE_CP_HERD_MEDIA_LOAD);
                }
                EE_CP_HERD_ANIMAL => {
                    return (crate::host::game().ee_cp_animal_host)(EE_CP_ANIMAL_GET, v[0] as i32 as i64 as u64) as i64
                }
                EE_CP_HERD_ANIMAL_FIELDS => {
                    return (crate::host::game().ee_cp_animal_host)(EE_CP_ANIMAL_FIELDS, a) as i64
                }
                EE_CP_HERD_ANIMAL_MEDIA => {
                    return (crate::host::game().ee_cp_animal_host)(EE_CP_ANIMAL_MEDIA, a) as i64
                }
                EE_CP_HERD_FLEE => {
                    let class = crate::units::rec::unit_class_handle(a);
                    crate::units::cls_move_host::ee_units_mv_flee(class, a)
                }
                EE_CP_HERD_DAMAGE_FACTOR => {
                    io.f[0] = crate::combat::damage_table::ee_combat_damage_factor(v[0] as i32, v[1] as i32)
                }
                EE_CP_HERD_HELD => {
                    return with_sim_world(|w| {
                        let uid = crate::cp::unit_id_in(w, a)?;
                        let held = w.units().get(uid)?.complex.mHeldUnits.get(v[0] as usize).copied().flatten();
                        Some(w.units().handle_of_opt(held) as i64)
                    })
                    .unwrap_or(0);
                }
                EE_CP_HERD_WAYPOINT => {
                    let w = crate::units::waypoints::list(a).get(v[0] as usize).map_or([0.0; 3], |w| w.location);
                    io.f[..3].copy_from_slice(&w);
                }
                EE_CP_HERD_POSITION => {
                    // GetPosition: a complex unit's model's location
                    let l = with_unit(a, |u| {
                        let m = u.physical_model.location.m;
                        [m[0][3], m[1][3], m[2][3]]
                    })
                    .unwrap_or([0.0; 3]);
                    io.f[..3].copy_from_slice(&l);
                }
                EE_CP_HERD_DISTANCE => {
                    let mats = with_sim_world(|w| {
                        let id_a = crate::cp::unit_id_in(w, a)?;
                        let id_b = crate::cp::unit_id_in(w, b)?;
                        let units = w.units();
                        let ma = units.get(id_a)?.physical_model.location.m;
                        let mb = units.get(id_b)?.physical_model.location.m;
                        Some((ma, mb))
                    });
                    if let Some((ma, mb)) = mats {
                        io.f[0] = crate::units::u12a_small::game::cu_distance_squared(&ma, &mb);
                    }
                }
                EE_CP_HERD_MAP_Z => {
                    let map = {
                        let t = WorldRead::begin();
                        WorldView::global(&t).and_then(|w| w.map()).map_or(0, |m| m.handle())
                    };
                    io.f[0] = crate::units::uu::UuHost::mesh_z(
                        &mut crate::units::uu_host::Game,
                        map,
                        v[0] as i32 as i32,
                        v[1] as i32 as i32,
                    );
                }
                EE_CP_HERD_MAP_SIZE => {
                    // gMapWidth, gMapHeight (the continent manager's record's), the map's size
                    let (w, h) = crate::astar::world_view::cm().map_or((0, 0), |r| (r.width, r.height));
                    io.v[0] = w as i64;
                    io.v[1] = h as i64;
                    let t = WorldRead::begin();
                    io.v[2] = WorldView::global(&t).and_then(|w| w.map()).map_or(0, |m| m.size());
                }
                EE_CP_HERD_FIELDS_OF => {
                    return if a == 0 { 0 } else { crate::astar::objects::herd_fields_ptr(a) as usize as i64 };
                }
                EE_CP_HERD_GOALS => return crate::units::goals::queue_len(a, 0).unwrap_or(0) as i64,
                EE_CP_HERD_FLAGS => {
                    let t = WorldRead::begin();
                    return WorldView::global(&t)
                        .map_or(0, |w| i64::from(w.loading_saved_game()) | (i64::from(w.clearing()) << 1));
                }
                EE_CP_HERD_PLAYER => {
                    let t = WorldRead::begin();
                    return WorldView::global(&t)
                        .and_then(|w| w.player(v[0] as u32 as usize))
                        .map_or(0, |p| p.handle() as i64);
                }
                EE_CP_HERD_UNIT_BY_ID => return crate::world::game_hooks::world_complex(v[0] as u32) as i64,
                EE_CP_HERD_SAVE_FLAGS => {
                    let (major, minor) = (v[0] as u32, v[1] as u32);
                    return i64::from(crate::save_versions::EESaveHasLiveState(major, minor))
                        | (i64::from(crate::save_versions::EESaveHasContinentRegions(major, minor)) << 1);
                }
                EE_CP_HERD_ANIMAL_ON_MAP => return i64::from(ee_cp_is_animal_on_map(a)),
                _ => return area_draw(op, io),
            }
        }
        0
    }

    fn cpp_call(herd: u64, op: i32, ab: (u64, u64), io: &mut EeHerdIo) -> i64 {
        cpp(herd, op, ab.0, ab.1, io)
    }

    fn cpp0(herd: u64, op: i32, a: u64, b: u64) -> i64 {
        cpp_call(herd, op, (a, b), &mut EeHerdIo::default())
    }

    fn with_v(v: &[i64]) -> EeHerdIo {
        let mut io = EeHerdIo::default();
        io.v[..v.len()].copy_from_slice(v);
        io
    }

    fn with_f(f: &[f32]) -> EeHerdIo {
        let mut io = EeHerdIo::default();
        io.f[..f.len()].copy_from_slice(f);
        io
    }

    fn world_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
        crate::cp::cp_world_read(f)
    }

    fn unit_by_id<R>(id: crate::ids::UnitId, f: impl FnOnce(UnitView<'_>) -> R) -> Option<R> {
        world_read(|t| UnitView::of_id(t, id).map(f))
    }

    fn unit<R>(handle: u64, f: impl FnOnce(UnitView<'_>) -> R) -> Option<R> {
        let id = crate::cp::unit_id_of(handle)?;
        unit_by_id(id, f)
    }

    fn with_unit<R>(handle: u64, f: impl FnOnce(&crate::world::Unit) -> R) -> Option<R> {
        crate::cp::cp_world(|w| {
            let id = crate::cp::unit_id_in(w, handle)?;
            w.units().get(id).map(f)
        })
    }

    fn take_complex_ptr(handle: u64, last_attacker: bool) -> u64 {
        crate::cp::cp_world_mut(|w| {
            let Some(id) = crate::cp::unit_id_in(w, handle) else { return 0 };
            let taken = {
                let Some(u) = w.units_mut().get_mut(id) else { return 0 };
                if last_attacker {
                    u.complex.mLastAttacker.take()
                } else {
                    u.complex.mHolder.take()
                }
            };
            w.units().handle_of_opt(taken)
        })
    }

    /// The operations below in Rust (`None`: the C++ host's).
    pub(crate) fn herd_op(herd: u64, op: i32, a: u64, b: u64, io: &mut EeHerdIo) -> Option<i64> {
        use herd::*;
        Some(match op {
            EE_CP_HERD_UNIT => {
                unit_record(herd, a, io);
                0
            }
            EE_CP_HERD_FORMATION => {
                formation(herd, io);
                0
            }
            EE_CP_HERD_STAND => i64::from(stand(herd, a, io)),
            EE_CP_HERD_CLEAR_ATTACKER => {
                let attacker = take_complex_ptr(a, true);
                if attacker != 0 {
                    cpp0(herd, EE_CP_HERD_DEREF, attacker, 0);
                }
                0
            }
            EE_CP_HERD_RELEASE_HOLDER => {
                cpp0(herd, EE_CP_HERD_RELEASE_HELD, a, 0);
                let holder = take_complex_ptr(a, false);
                if holder != 0 {
                    cpp0(herd, EE_CP_HERD_DEREF, holder, 0);
                }
                0
            }
            EE_CP_HERD_GOAL_LOCATION => {
                let goal = cpp(herd, EE_CP_HERD_GOAL_AT, a, 0, &mut with_v(&[io.v[0]])) as u64;
                if cpp0(herd, EE_CP_HERD_GOAL_IS_LOCATION, 0, goal) == 0 {
                    return Some(0);
                }
                let mut q = EeHerdIo::default();
                cpp(herd, EE_CP_HERD_GOAL_POINT, 0, goal, &mut q);
                io.f[0] = q.f[0];
                io.f[1] = q.f[1];
                1
            }
            EE_CP_HERD_GOAL_ATTACK => {
                let goal = cpp0(herd, EE_CP_HERD_NEW_ATTACK, a, b) as u64;
                i64::from(give_goal(herd, a, crate::cp::unit_id_of(a), goal, false, ACTION_INITIAL_ATTACK_STATE))
            }
            EE_CP_HERD_GOAL_MOVE => {
                let mut q = EeHerdIo { v: io.v, f: io.f, ..Default::default() };
                let op = if io.v[4] != 0 { EE_CP_HERD_NEW_LOCATION } else { EE_CP_HERD_NEW_LOCATION_AT };
                let goal = cpp(herd, op, a, 0, &mut q) as u64;
                i64::from(give_goal(herd, a, crate::cp::unit_id_of(a), goal, io.v[3] != 0, ACTION_PREPARE_TO_MOVE))
            }
            EE_CP_HERD_BIRTH => {
                birth(herd, a, b);
                0
            }
            EE_CP_HERD_UNITS_IN_RECT => {
                units_in_rect(herd, io);
                0
            }
            _ => return area_op(herd, op, io),
        })
    }

    /// An area's operations of the random point (`ee_cp_area_host`'s) over the area's Rust record: its hull's
    /// bounds and test, the map. `None` for the C++ host's (the draws, the base point, the map's tile).
    ///
    /// # Safety
    /// `area` a live `EEAIArea*`.
    pub(crate) fn area_op(area: u64, op: i32, io: &mut EeHerdIo) -> Option<i64> {
        use crate::astar::hull::EeHullPoint;
        use herd::*;
        Some(match op {
            EE_CP_HERD_HULL_BOUNDS => {
                let b = crate::astar::objects::with_area(area, |a, _| a.hull_bounds).unwrap_or_default();
                io.v[0] = b.bottom as i64;
                io.v[1] = b.left as i64;
                io.v[2] = b.right as i64;
                io.v[3] = b.top as i64;
                0
            }
            EE_CP_HERD_HULL_CONTAINS => {
                let p = EeHullPoint::new(io.v[0] as i32, io.v[1] as i32);
                i64::from(
                    crate::astar::objects::with_area(area, |a, _| crate::astar::area_ops::hull_contains(a, p))
                        .unwrap_or(false),
                )
            }
            EE_CP_HERD_HAS_MAP => world_read(|t| i64::from(WorldView::global(t).is_some_and(|w| w.map().is_some()))),
            EE_CP_HERD_MAP_TILE_AT => world_read(|t| {
                let tile = WorldView::global(t).and_then(|w| w.map()).and_then(|m| m.tile(io.v[0], io.v[1]));
                i64::from(tile.is_some())
            }),
            EE_CP_HERD_BASE_POINT => {
                // the area's own random point (`EEAIArea::AreaRandomPoint`), x high, y low
                let p = crate::astar::cm_world::ee_astar_area_random_point(area);
                (i64::from(p.x as u32) << 32) | i64::from(p.y as u32)
            }
            _ => return None,
        })
    }

    /// `EE_CP_HERD_UNIT`: the unit's record, from the world views (its waypoints and model from the C++).
    fn unit_record(herd: u64, handle: u64, io: &mut EeHerdIo) {
        let waypoints = cpp0(herd, EE_CP_HERD_UNIT_WAYPOINTS, handle, 0);
        let model = cpp0(herd, EE_CP_HERD_UNIT_MODEL, handle, 0) as u64;
        let Some(id) = crate::cp::unit_id_of(handle) else { return };
        let r = &mut io.unit;
        unit_by_id(id, |u| {
            let (tx, ty) = u.tile_xy();
            let c = u.complex_fields();
            r.unit_id = u.id();
            r.handle = r.unit_id;
            r.tile_x = tx as i32;
            r.tile_y = ty as i32;
            r.hit_points = u.hit_points() as i32;
            r.growth = c.mGrowth;
            r.graze_time = c.mGrazeTime;
            r.grow_time = c.mGrowTime;
            r.command = u.command_type() as i32;
            r.waypoints = waypoints;
            r.held = u.held_unit_handles().len() as i64;
            r.holder = u.holder_handle();
            r.herd = u.herd_handle();
            r.player = u.player().map_or(0, |p| p.handle());
            r.last_attacker = u.last_attacker_handle();
            r.model = model;
            if let Some(k) = u.class() {
                let f = &k.unit_class().fields;
                r.attack = f.mAttack;
                r.ammo_type = f.mAmmoType;
                r.family = f.mFamily;
                r.animal_id = f.mAnimalID;
                r.can_be_attacked = !f.mIsFlare;
            }
            r.disabled = c.mIsDisabled;
            r.initialized = u.stats().is_some_and(|s| s.upgrade().fields.mIsInitialized);
            r.has_goal = u.goal_handle() != 0;
            r.regrowing = c.mIsRegrowing;
            r.b34f = c.mB34F;
        });
    }

    /// `EE_CP_HERD_FORMATION`: an inward circle placed over the `input` units (Chase, MoveTo, Surround).
    fn formation(herd: u64, io: &mut EeHerdIo) {
        let f = cpp0(herd, EE_CP_HERD_FORM_NEW, 0, 0) as u64;
        let center = [io.f[0], io.f[1], io.f[2]];
        let set = |op: i32, x: &[f32]| cpp(herd, op, 0, f, &mut with_f(x));
        let random_radius = || {
            let mut q = with_f(&[1.25, 2.75]);
            cpp(herd, herd::EE_CP_HERD_RANDOM_FLOAT, 0, 0, &mut q);
            q.f[0]
        };
        let units = &io.input;
        let (list, list2) = (&mut io.list, &mut io.list2);
        // the formation's members are its Rust record (formations/units.rs; units round 14)
        let mut place = || {
            // the input units placed: the units (Place leaves them as they came) into list2, the slots into list
            let slots = crate::formations::units::formation_place(f, units);
            for &u in units {
                list2.push([u as i64, 0, 0, 0]);
            }
            for s in &slots {
                let b = |v: f32| i64::from(v.to_bits());
                list.push([b(s.position[0]), b(s.position[1]), b(s.position[2]), b(s.heading)]);
            }
        };
        match io.v[0] {
            0 => {
                // Chase (the original never released this formation)
                crate::formations::units::with_formation_fields(f, |fields| fields.mCenter = center);
                let r = random_radius();
                crate::formations::units::with_formation_fields(f, |fields| fields.mMinRadius = r);
                place();
            }
            1 => {
                // MoveTo
                if io.v[1] != 0 {
                    crate::formations::units::with_formation_fields(f, |fields| {
                        fields.mCenter = center;
                        fields.mMinRadius = io.f[3];
                    });
                    place();
                } else {
                    // nothing placed: the units as they came, no slots
                    for &u in units {
                        list2.push([u as i64, 0, 0, 0]);
                    }
                }
                set(EE_CP_HERD_FORM_DEREF, &[]);
            }
            _ => {
                // Surround
                crate::formations::units::with_formation_fields(f, |fields| fields.mCenter = center);
                let r = random_radius();
                crate::formations::units::with_formation_fields(f, |fields| fields.mMinRadius = r);
                place();
                set(EE_CP_HERD_FORM_DEREF, &[]);
            }
        }
    }

    /// `CanStandOn` (0xa1e75): walkable terrain, passable units and no other herd member (the `input` units) there.
    fn stand(herd: u64, handle: u64, io: &mut EeHerdIo) -> bool {
        let tile = cpp(herd, EE_CP_HERD_TILE_AT, 0, 0, &mut with_v(&[io.v[0], io.v[1]])) as u64;
        if tile == 0 {
            return false;
        }
        let Some((terrain, nodes)) = world_read(|t| {
            let v = crate::cp::cp_tile_view(t, tile)?;
            let nodes: Vec<(u64, Option<crate::ids::UnitId>)> =
                v.units().map(|u| u.map_or((0, None), |u| (u.handle(), u.unit_id()))).collect();
            Some((v.terrain_type(), nodes))
        }) else {
            return false;
        };
        let mut result = cpp(herd, EE_CP_HERD_CAN_MOVE_ON, handle, 0, &mut with_v(&[terrain])) != 0;
        if !result || nodes.is_empty() {
            return result;
        }
        let members: &[u64] = &io.input;
        let (handle_holder, node_info) = crate::cp::cp_world(|w| {
            let units = w.units();
            let handle_holder = crate::cp::unit_id_in(w, handle)
                .and_then(|id| units.get(id))
                .map_or(0, |u| units.handle_of_opt(u.complex.mHolder));
            let info: Vec<(u64, u64, u64)> = nodes
                .into_iter()
                .map(|(node, node_id)| {
                    let nid = node_id.or_else(|| crate::cp::unit_id_in(w, node));
                    let owner_id = nid.and_then(|id| units.get(id)).and_then(|u| u.unit.mComplexUnit);
                    let owner = units.handle_of_opt(owner_id);
                    let owner_holder =
                        owner_id.and_then(|oid| units.get(oid)).map_or(0, |u| units.handle_of_opt(u.complex.mHolder));
                    (node, owner, owner_holder)
                })
                .collect();
            (handle_holder, info)
        });
        for (node, owner, owner_holder) in node_info {
            if !result {
                break;
            }
            result = cpp0(herd, EE_CP_HERD_PASSABLE_BY, handle, node) != 0;
            if result && owner != 0 && handle_holder != owner && members.contains(&owner) && owner_holder != handle {
                result = false;
            }
        }
        result
    }

    /// `GiveGoal` (0xa31b4): a live, enabled, placed animal takes the goal and starts the action; else the goal is
    /// deleted.
    fn give_goal(herd: u64, handle: u64, id: Option<crate::ids::UnitId>, goal: u64, keep: bool, action: i64) -> bool {
        let ok = id.is_some_and(|id| {
            crate::cp::cp_world(|w| {
                w.units()
                    .get(id)
                    .is_some_and(|u| u.unit.mHitPoints > 0 && !u.complex.mIsDisabled && u.rts.mTileX != -10000)
            })
        });
        if ok {
            cpp_call(herd, EE_CP_HERD_SET_GOAL, (handle, goal), &mut with_v(&[i64::from(keep)]));
            cpp_call(herd, EE_CP_HERD_START_ACTION, (handle, 0), &mut with_v(&[action]));
            cpp0(herd, EE_CP_HERD_ACTION_CHANGED, handle, 0);
            return true;
        }
        if goal != 0 {
            cpp0(herd, EE_CP_HERD_DELETE_GOAL, 0, goal);
        }
        false
    }

    /// `GiveBirth`'s newborn (0xa3d9c): the animal's class made at the parent's tile for its player, its growth,
    /// grow time and search timer, held by the parent.
    fn birth(herd: u64, parent: u64, animal: u64) {
        let class = cpp0(herd, EE_CP_HERD_ANIMAL_CLASS, animal, 0) as u64;
        let (x, y, player) = unit(parent, |u| {
            let (x, y) = u.tile_xy();
            (x, y, u.player().map_or(0, |p| i64::from(p.id())))
        })
        .unwrap_or((0, 0, 0));
        let new = cpp(herd, EE_CP_HERD_CREATE_UNIT, class, 0, &mut with_v(&[x, y, player])) as u64;
        let young = cpp0(herd, EE_CP_HERD_TO_COMPLEX, new, 0) as u64;
        let mut q = EeHerdIo::default();
        cpp(herd, EE_CP_HERD_NEWBORN_GROWTH, animal, 0, &mut q);
        cpp(herd, herd::EE_CP_HERD_SET_GROWTH, young, 0, &mut q);
        let (now, search) = world_read(|t| {
            let now = WorldView::global(t).map_or(0, |w| w.game_time()) as u32;
            let search: i32 =
                crate::cp::cp_class_view(t, class).map_or(0, |c| c.unit_class().fields.mTargetSearchInterval);
            (now, search)
        });
        cpp(herd, herd::EE_CP_HERD_SET_GROW_TIME, young, 0, &mut with_v(&[now.wrapping_add(4000) as i64]));
        cpp(herd, EE_CP_HERD_SET_TARGET_SEARCH, young, 0, &mut with_v(&[search as i64]));
        cpp0(herd, EE_CP_HERD_HOLD_UNIT, parent, young);
    }

    /// `EE_CP_HERD_UNITS_IN_RECT`: `EEGetUnitsInRectangle(rect, units, filter, false)` (not made unique) over the
    /// map's unit regions, each region's units from its last.
    fn units_in_rect(herd: u64, io: &mut EeHerdIo) {
        let (bottom, left, right, top) = (io.v[0] as i32, io.v[1] as i32, io.v[2] as i32, io.v[3] as i32);
        let continent = io.v[4] as u16;
        let (huntable, moving) = (io.v[5] & 1 != 0, io.v[5] & 2 != 0);
        let mut dims = EeHerdIo::default();
        cpp(herd, herd::EE_CP_HERD_MAP_SIZE, 0, 0, &mut dims);
        let (width, height) = (dims.v[0] as u32, dims.v[1] as u32);
        let Some(candidates): Option<Vec<u64>> = world_read(|t| {
            let map = WorldView::global(t).and_then(|w| w.map())?;
            // SAFETY: the map's live regions table
            let regions = unsafe { map.unit_regions().as_ref()? };
            let (l, tp, r, b) = regions.rect(left, top, right, bottom);
            let mut out = Vec::new();
            for x in l..=r {
                for y in tp..=b {
                    if let Some(region) = regions.region(x as u32, y as u32) {
                        out.extend(region.iter().rev().copied());
                    }
                }
            }
            Some(out)
        }) else {
            return;
        };
        let resolved: Vec<(u64, crate::ids::UnitId)> = crate::cp::cp_world(|w| {
            candidates.into_iter().filter_map(|u| Some((u, crate::cp::unit_id_in(w, u)?))).collect()
        });
        for (u, id) in resolved {
            let facts = world_read(|t| {
                let v = UnitView::of_id(t, id)?;
                let (x, y) = v.tile_xy();
                let c = v.class();
                let f = FilterUnit {
                    on_map: (x as i32 as u32) < width && (y as i32 as u32) < height,
                    domains: c.map_or(0, |c| c.domains()),
                    unit_type: c.map_or(0, |c| c.unit_type()) as u32,
                    category: c.map_or(0, |c| c.category()) as u32,
                    player_id: v.player().map_or(0, |p| p.id()),
                    hit_points: v.hit_points() as i32,
                };
                Some((x, y, f))
            });
            let Some((x, y, f)) = facts else { continue };
            if x < i64::from(left) || x > i64::from(right) || y < i64::from(top) || y > i64::from(bottom) {
                continue;
            }
            let unit_continent = || {
                crate::astar::world_view::cm().map_or(0, |r| {
                    if (x as u32) < r.width && (y as u32) < r.height {
                        r.continent_id_at(x as i32, y as i32)
                    } else {
                        0
                    }
                })
            };
            let waypoints = || cpp0(herd, EE_CP_HERD_UNIT_WAYPOINTS, u, 0);
            if herd_filter(huntable, moving, continent, &f, unit_continent, waypoints) {
                io.list.push([u as i64, 0, 0, 0]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boat() -> FilterUnit {
        FilterUnit { on_map: true, domains: 4, unit_type: 0x6c, category: 1, player_id: 2, hit_points: 5 }
    }

    #[test]
    fn the_filter_takes_living_sea_units_of_its_kind() {
        let b = boat();
        assert!(herd_filter(true, false, 0, &b, || unreachable!(), || unreachable!()));
        assert!(herd_filter(true, false, 0, &FilterUnit { unit_type: 0xd3, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { unit_type: 0x6e, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { domains: 1, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { on_map: false, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { hit_points: 0, ..b }, || 0, || 0));
        // not huntable: any non-gaia ship but submarines and sea animals
        assert!(herd_filter(false, false, 0, &FilterUnit { unit_type: 9, ..b }, || 0, || 0));
        assert!(!herd_filter(false, false, 0, &FilterUnit { player_id: 0, ..b }, || 0, || 0));
        assert!(!herd_filter(false, false, 0, &FilterUnit { category: 0x1b, ..b }, || 0, || 0));
    }

    #[test]
    fn the_filter_asks_the_continent_and_the_waypoints_only_when_needed() {
        let b = boat();
        assert!(herd_filter(true, true, 3, &b, || 3, || 2));
        assert!(!herd_filter(true, true, 3, &b, || 4, || unreachable!()));
        assert!(!herd_filter(true, true, 0, &b, || unreachable!(), || 1));
    }
}
