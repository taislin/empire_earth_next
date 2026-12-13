//! The world channel's reads the world views answer (game core lane, round 17): the effect run's, Create Units', the
//! class attributes', the unit change's and the run host's single-statement reads of a unit, its complex unit, class
//! and stats, a player, a class by index, the map's tiles and the world, which were cases of EESMEffect.cpp's
//! `ee_scenariocpp_world_*` hosts. entry.rs's `world` asks [`answer`] first; None hands the operation on to the C++
//! host world_route.rs names (its statements on C++ objects, the run's own state).
//!
//! Each answer is the C++'s `int64_t` conversion of its expression: a `long` sign-extended, an `unsigned long`
//! zero-extended, a `bool` 0 or 1, a `float` its bits ([`ee_scenario_f32_bits`]), a pointer its address. A unit by id
//! is `gWorld.GetUnit(id)` (the host's [`Lookups::unit`]); where the C++ would have read through a NULL pointer the
//! answer is 0.

// the records keep the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use std::ffi::c_void;

use crate::game_ids::EETerrainType::{kTerrainDeepWater, kTerrainShallowWater};
use crate::scenario::ca_compose::*;
use crate::scenario::cinematic::*;
use crate::scenario::effect::*;
use crate::scenario::effect_text::*;
use crate::scenario::event::*;
use crate::scenario::fields::{EeScenarioEffectFields, EeScenarioObjectFields};
use crate::scenario::player::*;

use crate::scenario::host::*;
use crate::scenario::manager_compose::EE_SCENARIO_ROUND_CAMERA_ZOOM_FIELD;
use crate::scenario::object_reads::*;
use crate::scenario::objeval::*;
use crate::scenario::placement::*;
use crate::scenario::read_compose::*;
use crate::scenario::round::*;
use crate::scenario::unit_change::*;
use crate::scenario::world_compose::*;
use crate::scenario::world_route::ee_scenario_f32_bits as bits;
use crate::unit_ids::EEUnitActionID::kActionGatherResource;
use crate::unit_ids::EEUnitMovementFlag::{kMovementAir, kMovementSea};
use crate::world::view::{ClassView, PlayerView, Record, StatsView, TileView, UnitView, WorldRead, WorldView};
use crate::world::NodeView;

/// Shared read access to the simulation [`crate::World`] at a `scenario` boundary.
pub(crate) fn read_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    crate::world::game_hooks::with_world(f)
}

/// Exclusive write access to the simulation [`crate::World`] at a `scenario` boundary.
pub(crate) fn write_world<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    crate::world::game_hooks::with_world_mut(f)
}

/// Resolves a unit handle to its typed [`crate::ids::UnitId`] against `w`.
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    w.units().id_of_handle(handle)
}

/// Resolves a unit's complex unit `(handle, UnitId)` from its [`crate::ids::UnitId`] against `w`.
#[cfg(not(test))]
pub(crate) fn complex_of_id_in(w: &crate::World, id: crate::ids::UnitId) -> Option<(u64, crate::ids::UnitId)> {
    let cid = w.units().get(id)?.unit.mComplexUnit?;
    let ch = w.units().handle_of(cid)?;
    Some((ch, cid))
}

/// Reads plain fields of the unit at `handle` under a single [`crate::World`] read lock.
pub(crate) fn read_unit<R>(handle: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    read_world(|w| unit_id_in(w, handle).and_then(|id| w.units().get(id)).map(f))
}

/// Mutates plain fields of the unit at `handle` under a single [`crate::World`] write lock.
#[cfg(not(test))]
pub(crate) fn mutate_unit(handle: u64, f: impl FnOnce(&mut crate::world::unit::Unit)) {
    write_world(|w| {
        if let Some(id) = unit_id_in(w, handle) {
            if let Some(u) = w.units_mut().get_mut(id) {
                f(u);
            }
        }
    });
}

/// Reads plain fields of the complex unit of `handle` (passing `(&World, complex_handle, &Unit)`) under a single read lock.
#[cfg(not(test))]
pub(crate) fn read_complex<R>(
    handle: u64,
    f: impl FnOnce(&crate::World, u64, &crate::world::unit::Unit) -> R,
) -> Option<R> {
    read_world(|w| {
        let id = unit_id_in(w, handle)?;
        let (c, cid) = complex_of_id_in(w, id)?;
        w.units().get(cid).map(|u| f(w, c, u))
    })
}

/// Reads a unit class's plain fields by handle under a single [`WorldRead`] token.
pub(crate) fn with_class_fields(
    class: i64,
    f: &mut dyn FnMut(&crate::world::unit_class_fields::EeUnitsUnitClassFields),
) {
    with_read(|t| {
        if let Some(k) = ClassView::of(t, class as u64) {
            f(k.fields().get());
        }
    });
}

/// Mutates player `player_index`'s `EeCpFields` under a single [`crate::World`] write lock.
pub(crate) fn with_cp_fields_by_index_mut(player_index: i64, f: &mut dyn FnMut(&mut crate::cp::fields::EeCpFields)) {
    let Some(pl_handle) = with_read(|t| {
        if player_index < 0 {
            return None;
        }
        WorldView::global(t)?.player(player_index as usize).map(|p| p.handle())
    }) else {
        return;
    };
    write_world(|w| {
        if let Some(cp) = w
            .player_id_of_addr(pl_handle as usize)
            .and_then(|id| w.player_mut(id))
            .and_then(|p| p.computer.as_deref_mut())
        {
            f(&mut cp.fields);
        }
    });
}

/// Mutates plain fields of the complex unit of `handle` under a single [`crate::World`] write lock.
#[cfg(not(test))]
pub(crate) fn mutate_complex(handle: u64, f: impl FnOnce(&mut crate::world::unit::Unit)) {
    write_world(|w| {
        if let Some((_, cid)) = unit_id_in(w, handle).and_then(|id| complex_of_id_in(w, id)) {
            if let Some(u) = w.units_mut().get_mut(cid) {
                f(u);
            }
        }
    });
}

/// Read a view's `Record` in place (the record is live while its `WorldRead` token lives).
fn rec<T, R>(record: Record<'_, T>, f: impl FnOnce(&T) -> R) -> R {
    f(record.get())
}

/// Write a view's `Record` in place on the simulation thread, returning the written value.
fn put_rec<T, V: Copy>(record: Record<'_, T>, f: impl FnOnce(&mut T) -> V) -> V {
    // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
    f(unsafe { crate::world::unit_arrays::mut_at(record.ptr() as usize) })
}

/// Begins a read token for the simulation thread's world views.
pub(crate) fn token() -> WorldRead {
    crate::units::rec::read_token()
}

/// Begin a read token for the simulation thread's world views.
pub(crate) fn with_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    let t = token();
    f(&t)
}

/// What the C++ host still looks up for the views: a unit by id, an effect's record.
pub trait Lookups {
    /// `gWorld.GetUnit((unsigned long)id)`'s handle (0: none).
    fn unit(&self, id: i64) -> u64;
    /// The effect `effect`'s fields.
    fn effect(&self, effect: *mut c_void) -> Option<EeScenarioEffectFields>;
    /// `gWorld.mScenarioManager->GetArea(index)->GetCenterTile()`, packed (x low, y high).
    fn area_center(&self, index: i64) -> i64;
    /// `GetArea(index)`'s typed id.
    fn area(&self, index: i64) -> Option<crate::ids::ScenarioElementId>;
    /// `GetScenarioObject(index)`'s typed id.
    fn object(&self, index: i64) -> Option<crate::ids::ScenarioElementId>;
    /// `GetTrigger(index)`'s typed id.
    fn trigger(&self, index: i64) -> Option<crate::ids::ScenarioElementId>;
    /// `EEChangeUnit(attribute, percent, unit, minimum, maximum, random, mode)` (entry.rs's).
    #[allow(clippy::too_many_arguments)]
    fn change_unit(
        &self,
        attribute: u32,
        percent: bool,
        unit: u64,
        minimum: i32,
        maximum: u32,
        random: bool,
        mode: i32,
    );
}

/// `EEEpochCount()`.
fn epoch_count() -> i64 {
    crate::tech::tech_ids::ee_tech_epoch_count() as i64
}

/// `EEUnitClass::Is*()` (`EE_UNITS_UC_IS_*`) of the class `class`.
#[cfg(not(test))]
fn class_is(class: u64, which: i32) -> bool {
    crate::units::uc_is::ee_units_uc_is(class, which)
}
#[cfg(test)]
fn class_is(class: u64, which: i32) -> bool {
    class != 0 && which == crate::units::uc_is::EE_UNITS_UC_IS_TRANSPORT
}

/// `EEComplexUnit::GetMaxAngularVelocity()` of the complex unit `unit`.
#[cfg(not(test))]
fn max_angular_velocity(unit: u64) -> f32 {
    crate::units::pm_flight::unit_rate(unit, crate::units::pm_flight::EE_UNITS_PM_RATE_MAX_ANGULAR_VELOCITY)
}
#[cfg(test)]
fn max_angular_velocity(unit: u64) -> f32 {
    (unit & 1) as f32
}

/// `SMEID(unit)`: its id as 32 bits, -1 for none.
fn id_or_none(u: Option<UnitView>) -> i64 {
    u.map_or(-1, |u| u.id() as i64)
}

/// `GetUnitType()` (a `long`).
fn unit_type(k: ClassView) -> i64 {
    k.unit_type() as i32 as i64
}

/// `(mDomains & flag) != 0`.
fn domains(k: ClassView, flag: u8) -> bool {
    k.unit_class().fields.mDomains & flag != 0
}

/// `gWorld.GetPlayerIndex(player)`: the last world slot below `mNumPlayers` holding it, -1 for none.
fn player_index(w: &WorldView, player: u64) -> i64 {
    let mut result = -1;
    for i in 0..w.num_players() as usize {
        if w.player(i).map_or(0, |p| p.handle()) == player {
            result = i as i64;
        }
    }
    result
}

/// External queries may borrow World themselves. Only carry their arguments out
/// of the unit lookup, never a borrowed class, player or unit.
enum UnitAnswer {
    Value(i64),
    PlayerIndex(u64),
    Turns(u64),
    ClassIs(u64, i32),
}

impl UnitAnswer {
    fn finish(self, w: &WorldView) -> i64 {
        match self {
            Self::Value(v) => v,
            Self::PlayerIndex(player) => player_index(w, player),
            Self::Turns(handle) => (max_angular_velocity(handle) > 0.0) as i64,
            Self::ClassIs(class, which) => class_is(class, which) as i64,
        }
    }
}

/// `SMEUnitValue(id, field)` (`EE_SCENARIO_UV_*`). A missing source yields zero.
fn unit_value(world: &crate::World, handle: u64, field: i64) -> Option<UnitAnswer> {
    let u = UnitView::from_world_handle(world, handle)?;
    if field == EE_SCENARIO_UV_EXISTS {
        return Some(UnitAnswer::Value(1));
    }
    let c = u.complex_unit_in(world);
    let k = u.class_in(world);
    let container = |complex: UnitView| UnitView::from_world_id(world, complex.container_id()?);
    let value = match field {
        EE_SCENARIO_UV_COMPLEX => c.is_some() as i64,
        EE_SCENARIO_UV_HIT_POINTS => u.hit_points(),
        EE_SCENARIO_UV_DAMAGED => (u.hit_points() < u.stats()?.max_hit_points()) as i64,
        EE_SCENARIO_UV_TILE_X => u.tile_xy().0,
        EE_SCENARIO_UV_TILE_Y => u.tile_xy().1,
        EE_SCENARIO_UV_ON_TILE => u.tile_in(world).is_some() as i64,
        EE_SCENARIO_UV_PLAYER => u.player_in(world).map_or(-1, |p| p.id() as i64),
        EE_SCENARIO_UV_PLAYER_INDEX => {
            return Some(UnitAnswer::PlayerIndex(u.player_in(world).map_or(0, |p| p.handle())))
        }
        EE_SCENARIO_UV_TYPE => unit_type(k?),
        EE_SCENARIO_UV_CATEGORY => k?.category() as i64,
        EE_SCENARIO_UV_COMMAND => c?.command_type() as i64,
        EE_SCENARIO_UV_DISABLED => c?.complex_fields().mIsDisabled as i64,
        EE_SCENARIO_UV_COMMANDABLE => c?.complex_fields().mIsCommandable as i64,
        EE_SCENARIO_UV_CLASS_DELETABLE => k?.unit_class().fields.mIsDeletable as i64,
        EE_SCENARIO_UV_WALL => k?.wall() as i64,
        EE_SCENARIO_UV_HAS_GOAL => (c?.goal_handle() != 0) as i64,
        EE_SCENARIO_UV_TURNS => return Some(UnitAnswer::Turns(c?.handle())),
        EE_SCENARIO_UV_TREE => k?.tree() as i64,
        EE_SCENARIO_UV_ID => u.id() as i64,
        EE_SCENARIO_UV_CONTAINER => id_or_none(container(c?)),
        EE_SCENARIO_UV_CONTAINER_TYPE => unit_type(container(c?)?.class_in(world)?),
        EE_SCENARIO_UV_AIR => domains(k?, kMovementAir as u8) as i64,
        EE_SCENARIO_UV_LAND_BUILDING => k?.land_building() as i64,
        EE_SCENARIO_UV_TRANSPORT => {
            return Some(UnitAnswer::ClassIs(k?.handle(), crate::units::uc_is::EE_UNITS_UC_IS_TRANSPORT))
        }
        EE_SCENARIO_UV_DROP_SITE => {
            return Some(UnitAnswer::ClassIs(k?.handle(), crate::units::uc_is::EE_UNITS_UC_IS_DROP_SITE))
        }
        EE_SCENARIO_UV_GARRISON => k?.unit_class().fields.mGarrisonCapacity as i64,
        EE_SCENARIO_UV_DETACHED => c?.complex_fields().mIsDetachedFromAI as i64,
        EE_SCENARIO_UV_CARGO => c?.cargo_len() as i64,
        _ => 0,
    };
    Some(UnitAnswer::Value(value))
}

/// EEChangeUnit's read of field `field` (`EE_SCENARIO_CU_*`, the three unit variables after them) of the context's
/// unit `u` (`EE_SCENARIO_WORLD_CU_VALUE`).
fn change_unit_value(world: &crate::World, handle: u64, field: i64) -> i64 {
    let Some(u) = UnitView::from_world_handle(world, handle) else { return 0 };
    let c = u.complex_unit_in(world);
    let k = u.class_in(world);
    let s = u.stats();
    let v = || -> Option<i64> {
        Some(match field {
            EE_SCENARIO_CU_EXISTS => 1,
            EE_SCENARIO_CU_COMPLEX => c.is_some() as i64,
            EE_SCENARIO_CU_HIT_POINTS => u.hit_points(),
            EE_SCENARIO_CU_MAX_HIT_POINTS => s?.max_hit_points(),
            EE_SCENARIO_CU_CATEGORY => k?.category() as i64,
            EE_SCENARIO_CU_CARRY => s?.upgrade().fields.mCarryAmount as i64,
            EE_SCENARIO_CU_RESOURCE_AMOUNT => u.resource_amount(),
            EE_SCENARIO_CU_GATHERING => (c?.command_type() == kActionGatherResource as u32) as i64,
            EE_SCENARIO_CU_RESOURCE_TYPE => c?.resource_type() as i64,
            EE_SCENARIO_CU_STATS_FLIGHT_TIME => s?.upgrade().fields.mFlightTime as i64,
            EE_SCENARIO_CU_FLIGHT_TIME => c?.complex_fields().mFlightTime as i64,
            EE_SCENARIO_CU_GARRISON_CAPACITY => k?.unit_class().fields.mGarrisonCapacity as i64,
            EE_SCENARIO_CU_GARRISON => c?.complex_fields().mGarrisonCount as i64,
            EE_SCENARIO_CU_CLASS_AMMUNITION => k?.unit_class().fields.mAmmunition as i64,
            EE_SCENARIO_CU_AMMUNITION => c?.complex_fields().mAmmunition as u32 as i64,
            EE_SCENARIO_CU_CLASS_SCALE => bits(k?.unit_class().fields.mScale),
            EE_SCENARIO_CU_SCALE => bits(c?.model_scale()),
            EE_SCENARIO_CU_STATS_RELOAD => s?.upgrade().fields.mReloadTime as i64,
            EE_SCENARIO_CU_RELOAD_TIMER => c?.complex_fields().mReloadTimer as i64,
            EE_SCENARIO_CU_STATS_POWER => s?.upgrade().fields.mPower as i64,
            EE_SCENARIO_CU_POWER => c?.complex_fields().mPower as i64,
            EE_SCENARIO_CU_CLASS_ROTTING => k?.unit_class().fields.mRottingTime as i64,
            EE_SCENARIO_CU_ROTTING => c?.complex_fields().mRottingAwayTime as i64,
            f if (EE_SCENARIO_CU_VARIABLE..EE_SCENARIO_CU_VARIABLE + 3).contains(&f) => {
                i64::from(*c?.complex_fields().mUnitVariables.get((f - EE_SCENARIO_CU_VARIABLE) as usize)?)
            }
            _ => 0,
        })
    };
    v().unwrap_or(0)
}

/// Only the direct assignments from EEChangeUnit. Virtual actions stay with
/// the host, outside the mutable World borrow.
enum UnitEdit {
    ResourceAmount(i32),
    ResourceType(u32),
    FlightTime(i32),
    Variable(usize, i32),
    Ammunition(u32),
    ReloadTimer(i32),
    Power(i32),
    Rotting(i32),
}

impl UnitEdit {
    fn from_field(field: i64, value: i64) -> Option<Self> {
        Some(match field {
            EE_SCENARIO_CU_RESOURCE_AMOUNT => Self::ResourceAmount(value as i32),
            EE_SCENARIO_CU_RESOURCE_TYPE => Self::ResourceType(value as u32),
            EE_SCENARIO_CU_FLIGHT_TIME => Self::FlightTime(value as i32),
            f if (EE_SCENARIO_CU_VARIABLE..EE_SCENARIO_CU_VARIABLE + 3).contains(&f) => {
                Self::Variable((f - EE_SCENARIO_CU_VARIABLE) as usize, value as i32)
            }
            EE_SCENARIO_CU_AMMUNITION => Self::Ammunition(value as u32),
            EE_SCENARIO_CU_RELOAD_TIMER => Self::ReloadTimer(value as i32),
            EE_SCENARIO_CU_POWER => Self::Power(value as i32),
            EE_SCENARIO_CU_ROTTING => Self::Rotting(value as i32),
            _ => return None,
        })
    }

    fn apply(self, world: &mut crate::World, handle: u64) -> Option<i64> {
        let id = unit_id_in(world, handle);
        let units = world.units_mut();
        let complex = |id| units.get(id)?.unit.mComplexUnit;
        match self {
            // The host consumed these operations even when no target existed.
            Self::ResourceAmount(amount) => {
                if let Some(u) = id.and_then(|id| units.get_mut(id)) {
                    u.unit.mResourceAmount = amount;
                }
            }
            Self::ResourceType(kind) => {
                if let Some(u) = id.and_then(|id| units.get_mut(id)) {
                    u.unit.mResourceType = kind;
                }
            }
            Self::FlightTime(time) => {
                if let Some(u) = id.and_then(complex).and_then(|cid| units.get_mut(cid)) {
                    u.complex.mFlightTime = time;
                }
            }
            Self::Variable(index, value) => {
                if let Some(slot) = id
                    .and_then(complex)
                    .and_then(|cid| units.get_mut(cid))
                    .and_then(|u| u.complex.mUnitVariables.get_mut(index))
                {
                    *slot = value;
                }
            }
            Self::Ammunition(n) => units.get_mut(complex(id?)?)?.complex.mAmmunition = n,
            Self::ReloadTimer(t) => units.get_mut(complex(id?)?)?.complex.mReloadTimer = t,
            Self::Power(n) => units.get_mut(complex(id?)?)?.complex.mPower = n,
            Self::Rotting(t) => units.get_mut(complex(id?)?)?.complex.mRottingAwayTime = t,
        }
        Some(0)
    }
}

/// The answer to world operation `op` with the arguments `a` on the context `ctx` (an `EESMHostContext*`, an
/// `EESMEffectRun*` for the effect run's), or None for the C++ host's.
pub fn answer(
    ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>,
    op: u32,
    a: &[i64; 6],
    look: &dyn Lookups,
) -> Option<i64> {
    answer_from(None, (op, a), ctx, look)
}

fn answer_from(
    view: Option<WorldView<'_>>,
    (op, a): (u32, &[i64; 6]),
    ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>,
    look: &dyn Lookups,
) -> Option<i64> {
    let (ctx_host, ctx_run) = match ctx {
        crate::scenario::host::ScenarioHostTarget::Host(h) => (&mut **h, None),
        crate::scenario::host::ScenarioHostTarget::Run(r) => (&mut r.ctx, Some(&mut r.state)),
    };
    with_read(|t| {
        {
            let by = |handle: u64| UnitView::of(t, handle);
            let unit = |id: i64| by(look.unit(id));
            let complex = |id: i64| unit(id).and_then(|u| u.complex_unit());
            let stats_of = |handle: i64| StatsView::of(t, handle as u64);
            let class_of = |handle: i64| ClassView::of(t, handle as u64);
            let player_of = |handle: i64| PlayerView::of(t, handle as u64);
            let class_at = |i: i64| if i < 0 { None } else { ClassView::by_index(t, i as usize) };
            let h = |v: Option<u64>| v.unwrap_or(0) as i64;
            let effect = || look.effect(ctx_host.effect);
            let ctx_unit = ctx_host.unit as u64;
            let b = |v: bool| Some(v as i64);
            if op == EE_SCENARIO_WORLD_CU_VALUE {
                return Some(read_world(|world| change_unit_value(world, ctx_unit, a[0])));
            }
            if op == EE_SCENARIO_WORLD_CU_SET {
                let edit = UnitEdit::from_field(a[0], a[1])?;
                return write_world(|world| edit.apply(world, ctx_unit));
            }
            if let Some((c, x)) = camera_op(op, a[0], false) {
                // the camera's statements (gamecpp camera_io.rs)
                camera(c, x)?;
                return Some(0);
            }
            if crate::scenario::run_state::is_op(op) {
                let state = ctx_run?;
                let mut location = |o: u32, id: i64| {
                    let u = if o == EE_SCENARIO_WC_T_FROM { by(id as u64) } else { unit(id) };
                    Some(ee_base::math::types::GeTransformation { m: u?.complex_unit()?.transform() })
                };
                return crate::scenario::run_state::op(state, op, a, &mut location);
            }
            match op {
                // a gate's part (a[0] the `EEComplexUnit*` GATE_SECOND / GATE_FOURTH answered): `mIsLocked`, its write
                EE_SCENARIO_WX_PART_LOCKED => return b(by(a[0] as u64).is_some_and(|c| c.complex_fields().mIsLocked)),
                EE_SCENARIO_WX_PART_SET_LOCKED => {
                    let v = a[1] != 0;
                    return write_world(|w| {
                        let uid = unit_id_in(w, a[0] as u64)?;
                        w.units_mut().get_mut(uid)?.complex.mIsLocked = v;
                        Some(v as i64)
                    });
                }
                // the graphic effect's `mKind` (a[0] its record, which GFX_GET answered)
                EE_SCENARIO_WX_GFX_KIND => {
                    return Some(
                        crate::world::effects::effects()
                            .graphic_effect_fields_by_handle(a[0] as u64)
                            .map_or(0, |f| f.mKind as i64),
                    );
                }
                _ => {}
            }
            let w = match view {
                Some(w) => w,
                None => WorldView::global(t)?,
            };
            let node_of = |handle: i64| NodeView::of(t, handle as u64);
            let tile_of = |handle: i64| TileView::of(t, handle as u64);
            use crate::ids::{ScenarioElementId, ScenarioMessageId};
            use crate::scenario::store;
            let trigger =
                |e: i64| ScenarioElementId::from_raw(e as u64).and_then(|id| store::with_trigger(id, |r| r.mFields));
            let condition =
                |e: i64| ScenarioElementId::from_raw(e as u64).and_then(|id| store::with_condition(id, |r| r.mFields));
            let object =
                |e: i64| ScenarioElementId::from_raw(e as u64).and_then(|id| store::with_object(id, |r| r.mFields));
            let context_complex = || by(ctx_host.unit as u64).and_then(|u| u.complex_unit());
            let player = |i: i64| if i < 0 { None } else { w.player(i as usize) };
            let tile = |x: i64, y: i64| w.map().and_then(|m| m.tile(x as i32 as i64, y as i32 as i64));
            let effect_object_id = || look.object(effect()?.mObject as i64);
            let effect_object = || effect_object_id().and_then(|id| store::with_object(id, |o| o.mFields));
            let area = |i: i64| look.area(i).and_then(|id| store::with_area(id, |r| r.mFields));
            let msg_id = |m: i64| ScenarioMessageId::from_raw(m as u64);
            let trigger_id_at = |i: i64| look.trigger(i);
            // the effect's technology's node in player slot `i`'s tree
            let effect_node = |i: i64| player(i)?.tech_tree()?.node(effect()?.mTechnology as i64);
            match op {
                // a class attribute's and Set AI Variable's reads (ca_compose.rs, ai_store.rs; on handles)
                EE_SCENARIO_WK_PLAYER => Some(h(player(a[0]).map(|p| p.handle()))),
                EE_SCENARIO_WK_UPGRADE_FIELDS => Some(h(stats_of(a[0]).map(|s| s.fields().ptr() as u64))),
                EE_SCENARIO_WK_CLASS => Some(h(stats_of(a[0]).map(|s| s.class_handle()))),
                EE_SCENARIO_WK_CLASS_FIELDS => Some(h(class_of(a[0]).map(|k| k.fields().ptr() as u64))),
                EE_SCENARIO_WK_PLAYER_ID => Some(h(player_of(a[0]).map(|p| p.id() as u64))),
                EE_SCENARIO_WK_FIRST_UNIT => Some(h(player_of(a[0]).and_then(|p| p.first_unit()).map(|u| u.handle()))),
                EE_SCENARIO_WK_NEXT_UNIT => Some(h(by(a[0] as u64).and_then(|u| u.next()).map(|u| u.handle()))),
                EE_SCENARIO_WK_UNIT_COMPLEX => b(by(a[0] as u64).is_some_and(|u| u.complex_unit_handle() != 0)),
                EE_SCENARIO_WK_UNIT_CLASS => Some(h(by(a[0] as u64).and_then(|u| u.class()).map(|k| k.handle()))),
                // the run host's (effect.rs)
                EE_SCENARIO_WORLD_UNIT => {
                    let handle = look.unit(a[0]);
                    let answer = read_world(|world| unit_value(world, handle, a[1]));
                    Some(answer.map_or(0, |a| a.finish(&w)))
                }
                EE_SCENARIO_WORLD_AREA_CENTER => Some(look.area_center(a[0])),
                EE_SCENARIO_WORLD_CURRENT_PLAYER => Some(w.current_player_index()),
                EE_SCENARIO_WORLD_IN_CINEMATIC => b(w.in_cinematic()),
                EE_SCENARIO_WORLD_PLAYER_OBSERVER => b(player(a[0]).is_some_and(|p| p.observer())),
                // Create Units' unit's (world_compose.rs create_unit; on handles)
                EE_SCENARIO_WC_CLASS => Some(h(class_at(a[0]).map(|k| k.handle()))),
                EE_SCENARIO_WC_IS_LAND_BUILDING => b(class_of(a[0]).is_some_and(|k| k.land_building())),
                EE_SCENARIO_WC_ON_NODE => b(by(a[0] as u64).is_some_and(|u| u.has_tile_node())),
                EE_SCENARIO_WC_AIR => {
                    b(by(a[0] as u64).and_then(|u| u.class()).is_some_and(|k| domains(k, kMovementAir as u8)))
                }
                EE_SCENARIO_WC_MAP_SIZE => Some(w.map().map_or(0, |m| m.size())),
                EE_SCENARIO_WC_COMPLEX_POWER => Some(
                    by(a[0] as u64)
                        .and_then(|u| u.complex_unit()?.stats())
                        .map_or(0, |s| s.upgrade().fields.mPower as i64),
                ),
                EE_SCENARIO_WC_TECH_NODE => Some(h(w
                    .player(a[0] as u32 as usize)
                    .and_then(|p| p.tech_tree()?.node(class_of(a[1])?.technology()))
                    .map(|n| n.handle()))),
                EE_SCENARIO_WC_TECH_KIND => Some(
                    w.player(a[0] as u32 as usize)
                        .and_then(|p| p.tech_tree()?.node(class_of(a[1])?.technology())?.data())
                        .map_or(0, |d| d.mKind as i64),
                ),
                EE_SCENARIO_WC_ATTRIBUTE_CHECK => Some(object(ctx_host.object as i64)?.mHasAttributeCheck as i64),
                EE_SCENARIO_WORLD_CHANGE_UNIT => {
                    let u = if a[0] < 0 { 0 } else { look.unit(a[0]) };
                    look.change_unit(a[1] as u32, a[2] != 0, u, a[3] as i32, 0, false, a[4] as i32);
                    Some(0)
                }
                EE_SCENARIO_WC_CHANGE_UNIT => {
                    let o = object(ctx_host.object as i64)?;
                    let random = o.mHasAttributeCheck == 2;
                    let exactly = crate::scenario::ids::EE_SCENARIO_SM_ATTRIBUTE_MODE_EXACTLY as i32;
                    look.change_unit(
                        o.mAttribute,
                        o.mIsAttributePercent,
                        a[0] as u64,
                        o.mAttributeMin as i32,
                        o.mAttributeMax,
                        random,
                        exactly,
                    );
                    Some(0)
                }
                EE_SCENARIO_WK_EFFECT_FIELDS => Some(a[0]),
                EE_SCENARIO_WY_EFFECT_FIELDS => Some(ctx_host.effect as usize as i64),
                EE_SCENARIO_WY_MSG_DURATION => store::with_message_mut(msg_id(a[0])?, |m| {
                    m.mFields.mDuration = a[1] as u32;
                    m.mFields.mDuration as i64
                }),
                EE_SCENARIO_WY_MSG_CINEMATIC => b(store::with_message_mut(msg_id(a[0])?, |m| {
                    m.mFields.mIsCinematic = a[1] != 0;
                    m.mFields.mIsCinematic
                })?),
                EE_SCENARIO_WY_MSG_UNIT_TYPE => store::with_message_mut(msg_id(a[0])?, |m| {
                    m.mFields.mUnitType = a[1] as u32;
                    m.mFields.mUnitType as i64
                }),
                EE_SCENARIO_WY_MSG_SCROLL => store::with_message_mut(msg_id(a[0])?, |m| {
                    m.mFields.mScrollSpeed = a[1] as i32;
                    m.mFields.mScrollSpeed as i64
                }),
                EE_SCENARIO_WY_MSG_UNIT_ID => store::with_message_mut(msg_id(a[0])?, |m| {
                    m.mFields.mUnitID = a[1] as u32;
                    m.mFields.mUnitID as i64
                }),
                EE_SCENARIO_WORLD_TIME_OF_DAY_RUNS => {
                    put_rec(w.physics()?, |f| f.mTimeOfDayRuns = a[0] != 0);
                    Some(0)
                }
                EE_SCENARIO_WC_SOUND_LOCAL => b(by(a[0] as u64)
                    .and_then(|u| u.player())
                    .is_some_and(|p| p.id() == w.current_player_index() as u32)),
                // the effect run's texts' (effect_text.rs)
                EE_SCENARIO_WY_UNIT_ID => Some(by(a[0] as u64).map_or(0, |u| u.id() as i64)),
                // the effect run's single statements' (world_compose.rs; units by id, players by index)
                EE_SCENARIO_WX_HAS_COMPLEX => b(complex(a[0]).is_some_and(|c| c.complex_unit_handle() != 0)),
                EE_SCENARIO_WX_GOAL_KIND => Some(complex(a[0]).and_then(|c| c.goal()).map_or(0, |g| g.0 as i64)),
                EE_SCENARIO_WX_LOCATION_AT => {
                    let m = complex(a[0])?.transform();
                    Some(bits(*m.get(a[1] as usize)?.get(a[2] as usize)?))
                }
                EE_SCENARIO_WX_TILE_EXISTS => b(tile(a[0], a[1]).is_some()),
                EE_SCENARIO_WX_ENV_EXISTS => b(!rec(w.fields(), |f| f.mEnvironmentManager).is_null()),
                // computer player a[0]'s record (player/tech round 11: EEComputerPlayer is a player with the cp records
                // after it, cp fields.rs): the scenario's AI writes, toggles and favourite types, its next attack now
                crate::scenario::ai_store::EE_SCENARIO_WK_AI_FIELDS => {
                    let cp = player(a[0])?.player().computer.as_deref()?;
                    Some(core::ptr::from_ref(&cp.fields) as usize as i64)
                }
                #[cfg(not(test))]
                crate::scenario::ai_store::EE_SCENARIO_WK_AI_NEXT_ATTACK_NOW => {
                    let (p, now) = (player(a[0])?.handle(), w.game_time() as u32);
                    crate::cp::player_game::ee_cp_pl_set_next_attack_time(p, now);
                    Some(0)
                }
                f if (EE_SCENARIO_WX_AI_TOGGLE..=EE_SCENARIO_WX_AI_FAVORITE_SEA).contains(&f) => {
                    let pl = player(a[0])?;
                    let pl_handle = pl.handle();
                    let on = a[1] != 0;
                    let idx = f - EE_SCENARIO_WX_AI_TOGGLE;
                    #[cfg(not(test))]
                    if idx == 0 {
                        crate::cp::player_game::ee_cp_pl_set_active(pl_handle, on);
                        return Some(0);
                    }
                    write_world(|w| {
                        if let Some(cp) = w
                            .player_id_of_addr(pl_handle as usize)
                            .and_then(|id| w.player_mut(id))
                            .and_then(|p| p.computer.as_deref_mut())
                        {
                            let c = &mut cp.fields;
                            match idx {
                                #[cfg(test)]
                                0 => {}
                                1 => c.mIsCheating = on,
                                2 => c.mCanAttack = on,
                                3 => c.mCanDefend = on,
                                4 => c.mCanBuild = on,
                                5 => c.mCanExplore = on,
                                6 => c.mIgnoreOthers = on,
                                7 => c.mCanGather = on,
                                _ => {
                                    let v = a[1] as u32;
                                    match f {
                                        EE_SCENARIO_WX_AI_FAVORITE_AIR => c.mFavoriteAirType = v,
                                        EE_SCENARIO_WX_AI_FAVORITE_LAND => c.mFavoriteLandType = v,
                                        _ => c.mFavoriteSeaType = v,
                                    }
                                }
                            }
                        }
                    });
                    Some(0)
                }
                EE_SCENARIO_WX_TILE_HEIGHT | EE_SCENARIO_WX_TILE_GET_HEIGHT => Some(bits(tile(a[0], a[1])?.height())),
                EE_SCENARIO_WX_TILE_WATER => {
                    let terrain = tile(a[0], a[1])?.terrain_type();
                    b(terrain == kTerrainDeepWater as i64 || terrain == kTerrainShallowWater as i64)
                }
                EE_SCENARIO_WX_LOCKED => b(complex(a[0]).is_some_and(|c| c.complex_fields().mIsLocked)),
                EE_SCENARIO_WX_PLAYER_IS_CURRENT => {
                    b(h(player(a[0]).map(|p| p.handle())) == h(w.current_player().map(|p| p.handle())))
                }
                EE_SCENARIO_WX_UNIT_ON_TILE => b(unit(a[0]).is_some_and(|u| u.tile().is_some())),
                EE_SCENARIO_WX_UNIT_TILE_X => Some(unit(a[0]).map_or(0, |u| u.tile_xy().0)),
                EE_SCENARIO_WX_UNIT_TILE_Y => Some(unit(a[0]).map_or(0, |u| u.tile_xy().1)),
                EE_SCENARIO_WX_UNIT_HAS_COMPLEX => b(unit(a[0]).is_some_and(|u| u.complex_unit_handle() != 0)),
                EE_SCENARIO_WX_UNIT_IN_CONTAINER => b(complex(a[0]).is_some_and(|c| c.container_id().is_some())),
                EE_SCENARIO_WX_CONTAINER_ON_TILE => {
                    b(complex(a[0]).and_then(|c| c.container()).is_some_and(|k| k.tile().is_some()))
                }
                EE_SCENARIO_WX_CONTAINER_TILE_X => {
                    Some(complex(a[0]).and_then(|c| c.container()).map_or(0, |k| k.tile_xy().0))
                }
                EE_SCENARIO_WX_CONTAINER_TILE_Y => {
                    Some(complex(a[0]).and_then(|c| c.container()).map_or(0, |k| k.tile_xy().1))
                }
                EE_SCENARIO_WX_LAND_BUILDING => {
                    b(complex(a[0]).and_then(|c| c.class()).is_some_and(|k| k.land_building()))
                }
                EE_SCENARIO_WX_AIRPORT => {
                    let traffic =
                        unit(a[0]).and_then(|u| u.class()).is_some_and(|k| k.unit_class().fields.mAirTrafficType != 0);
                    let base = || {
                        complex(a[0])
                            .and_then(|c| c.class())
                            .is_some_and(|k| class_is(k.handle(), crate::units::uc_is::EE_UNITS_UC_IS_AIR_BASE))
                    };
                    b(traffic && base())
                }
                EE_SCENARIO_WX_UNIT_AIR => {
                    b(unit(a[0]).and_then(|u| u.class()).is_some_and(|k| domains(k, kMovementAir as u8)))
                }
                EE_SCENARIO_WX_UNIT_Z => Some(bits(complex(a[0])?.location()[2])),
                EE_SCENARIO_WX_CRUISE => Some(bits(unit(a[0])?.class()?.unit_class().fields.mCruiseAltitude)),
                EE_SCENARIO_WX_PITCHES => {
                    b(unit(a[0]).and_then(|u| u.class()).is_some_and(|k| k.unit_class().fields.mPitchesWithTerrain))
                }
                EE_SCENARIO_WX_ROLLS => {
                    b(unit(a[0]).and_then(|u| u.class()).is_some_and(|k| k.unit_class().fields.mRollsWithTerrain))
                }
                EE_SCENARIO_WX_CONTAINER_NULL => b(complex(a[0]).is_some_and(|c| c.container_id().is_none())),
                EE_SCENARIO_WX_TILE_SIZE => Some(unit(a[0]).and_then(|u| u.class()).map_or(0, |k| k.tile_size())),
                EE_SCENARIO_WX_CATEGORY => Some(unit(a[0]).and_then(|u| u.class()).map_or(0, |k| k.category() as i64)),
                EE_SCENARIO_WX_FLIGHT_TIME => Some(complex(a[0]).map_or(0, |c| c.complex_fields().mFlightTime as i64)),
                EE_SCENARIO_WX_HOME_BASE => b(complex(a[0]).is_some_and(|c| c.home_base_handle() != 0)),
                EE_SCENARIO_WX_EFFECT_TECH => Some(effect()?.mTechnology as i64),
                EE_SCENARIO_WX_EFFECT_TASK_AREA => Some(effect()?.mTaskArea as i64),
                EE_SCENARIO_WX_TECH_MAKES_UNIT => {
                    b(effect_node(a[0]).and_then(|n| n.data()).is_some_and(|d| d.mMakesUnit))
                }
                EE_SCENARIO_WX_TECH_CLASS_EXISTS => {
                    b(effect_node(a[0]).and_then(|n| n.data()).is_some_and(|d| class_at(d.mUnitClass as i64).is_some()))
                }
                EE_SCENARIO_WX_TECH_KIND => {
                    Some(effect_node(a[0]).and_then(|n| n.data()).map_or(0, |d| d.mKind as i64))
                }
                EE_SCENARIO_WX_TREE_END_EPOCH => {
                    Some(player(a[0]).and_then(|p| p.tech_tree()).map_or(0, |k| k.with_fields(|f| f.mEndEpoch) as i64))
                }
                EE_SCENARIO_WX_EPOCH_COUNT => Some(epoch_count()),
                EE_SCENARIO_WX_TECH_EPOCH_ZERO => Some(effect_node(a[0])?.update(|f| {
                    f.mEpoch = 0;
                    0i64
                })),
                EE_SCENARIO_WX_TECH_OBSOLETE_EPOCH => {
                    let v = epoch_count() as i32;
                    Some(effect_node(a[0])?.update(|f| {
                        f.mObsoleteEpoch = v;
                        v as i64
                    }))
                }
                EE_SCENARIO_WX_TECH_MEDIA_LOADED => b(effect_node(a[0])?.update(|f| {
                    f.mIsUnitMediaLoaded = true;
                    true
                })),
                EE_SCENARIO_WX_TREE_WONDERS_ZERO => Some(player(a[0])?.tech_tree()?.update(|f| {
                    f.mEpochsBeforeWonders = 0;
                    0i64
                })),
                EE_SCENARIO_WX_SET_LOCKED => {
                    let v = a[1] != 0;
                    let h = look.unit(a[0]);
                    write_world(|w| {
                        let uid = unit_id_in(w, h)?;
                        let cid = w.units().get(uid)?.unit.mComplexUnit?;
                        w.units_mut().get_mut(cid)?.complex.mIsLocked = v;
                        Some(v as i64)
                    })
                }
                EE_SCENARIO_WX_SET_SEES_ALL => {
                    let v = a[1] != 0;
                    let ph = player(a[0])?.handle();
                    write_world(|w| {
                        let pid = w.player_id_of_addr(ph as usize)?;
                        w.player_mut(pid)?.rts.mSeesAll = v;
                        Some(v as i64)
                    })
                }
                EE_SCENARIO_WX_TRIGGER_START => store::with_trigger_mut(trigger_id_at(a[0])?, |r| {
                    r.mFields.mConditionStartTime = a[1] as u32;
                    r.mFields.mConditionStartTime as i64
                }),
                EE_SCENARIO_WX_TRIGGER_ON => b(store::with_trigger_mut(trigger_id_at(a[0])?, |r| {
                    r.mFields.mIsOn = a[1] != 0;
                    r.mFields.mIsOn
                })?),
                EE_SCENARIO_WX_TRIGGER_FIRED => b(store::with_trigger_mut(trigger_id_at(a[0])?, |r| {
                    r.mFields.mHasFired = a[1] != 0;
                    r.mFields.mHasFired
                })?),
                EE_SCENARIO_WX_OBJECT_EXISTS => b(look.object(a[0]).is_some()),
                EE_SCENARIO_WX_OBJ_IN_AREA_CHECK => Some(effect_object()?.mInAreaCheck as i64),
                EE_SCENARIO_WX_OBJ_AREA => Some(effect_object()?.mArea as i64),
                EE_SCENARIO_WX_OBJ_NEAR_CHECK => Some(effect_object()?.mNearCheck as i64),
                EE_SCENARIO_WX_OBJ_SET_IN_AREA_CHECK => store::with_object_mut(effect_object_id()?, |o| {
                    o.mFields.mInAreaCheck = a[0] as u32;
                    o.mFields.mInAreaCheck as i64
                }),
                EE_SCENARIO_WX_OBJ_SET_AREA => store::with_object_mut(effect_object_id()?, |o| {
                    o.mFields.mArea = a[0] as u32;
                    o.mFields.mArea as i64
                }),
                EE_SCENARIO_WX_OBJ_SET_NEAR_CHECK => store::with_object_mut(effect_object_id()?, |o| {
                    o.mFields.mNearCheck = a[0] as u32;
                    o.mFields.mNearCheck as i64
                }),
                EE_SCENARIO_WX_AREA_EXISTS => b(area(a[0]).is_some()),
                EE_SCENARIO_WX_AREA_UNSET => b(area(a[0])?.is_unset()),
                EE_SCENARIO_WX_AREA_OFF_MAP => b(area(a[0])?.is_off_map()),
                EE_SCENARIO_WX_TASK_AREA_OFF_MAP => b(area(effect()?.mTaskArea as i64)?.is_off_map()),
                EE_SCENARIO_WX_CLASS_COUNT => Some(ClassView::count(t) as i64),
                EE_SCENARIO_WX_CLASS_EXISTS => b(class_at(a[0]).is_some()),
                EE_SCENARIO_WX_CLASS_AIR => b(class_at(a[0]).is_some_and(|k| domains(k, kMovementAir as u8))),
                EE_SCENARIO_WX_CLASS_SEA => b(class_at(a[0]).is_some_and(|k| domains(k, kMovementSea as u8))),
                EE_SCENARIO_WX_CLASS_PROJECTILE => {
                    b(class_at(a[0]).is_some_and(|k| k.unit_class().fields.mIsProjectile))
                }
                EE_SCENARIO_WX_CLASS_LAND_BUILDING => b(class_at(a[0]).is_some_and(|k| k.land_building())),
                EE_SCENARIO_WX_CLASS_ATTACKS => b(class_at(a[0]).is_some_and(|k| k.unit_class().fields.mAttack > 0)),
                EE_SCENARIO_WX_CLASS_MOVES => {
                    b(class_at(a[0]).is_some_and(|k| k.unit_class().fields.mMaxVelocity > 0.0))
                }
                EE_SCENARIO_WX_CLASS_CATEGORY => Some(class_at(a[0]).map_or(0, |k| k.category() as i64)),
                // the host's reads' (read_compose.rs; on handles)
                EE_SCENARIO_RX_TECH_NODE => {
                    Some(h(player(a[0]).and_then(|p| p.tech_tree()?.node(a[1] as i32 as i64)).map(|n| n.handle())))
                }
                EE_SCENARIO_RX_NODE_MAKES_UNIT => b(node_of(a[0]).and_then(|n| n.data()).is_some_and(|d| d.mMakesUnit)),
                EE_SCENARIO_RX_NODE_RESEARCHED => b(node_of(a[0]).is_some_and(|n| n.researched())),
                EE_SCENARIO_RX_NODE_SET_RESEARCHED => {
                    let v = a[1] != 0;
                    b(node_of(a[0])?.update(|f| {
                        f.mIsResearched = v;
                        v
                    }))
                }
                EE_SCENARIO_RX_OBJECT_HAS_ATTRIBUTE_CHECK => {
                    Some(object(a[0]).map_or(0, |o| o.mHasAttributeCheck as i64))
                }
                EE_SCENARIO_RX_UNIT => Some(look.unit(a[0]) as i64),
                EE_SCENARIO_RX_UNIT_TYPE => Some(by(a[0] as u64).and_then(|u| u.class()).map_or(0, unit_type)),
                EE_SCENARIO_RX_TRIGGER_FIRED => b(trigger(a[0]).is_some_and(|r| r.mHasFired)),
                EE_SCENARIO_RX_TRIGGER_ON => b(trigger(a[0]).is_some_and(|r| r.mIsOn)),
                EE_SCENARIO_RX_CONDITION_TYPE => Some(condition(a[0]).map_or(0, |r| r.mType as i64)),
                EE_SCENARIO_RX_CONDITION_PLAYER => Some(condition(a[0]).map_or(0, |r| r.mPlayer as i64)),
                EE_SCENARIO_RX_CONDITION_ATTRIBUTE => Some(condition(a[0]).map_or(0, |r| r.mAttribute as i64)),
                // the object reads' (object_reads.rs; units by 32-bit id or handle)
                EE_SCENARIO_WZ_UNIT => Some(look.unit(a[0] as i32 as u32 as i64) as i64),
                EE_SCENARIO_WZ_UNIT_HIT_POINTS => Some(by(a[0] as u64).map_or(0, |u| u.hit_points())),
                EE_SCENARIO_WZ_UNIT_IS_TREE => b(by(a[0] as u64).and_then(|u| u.class()).is_some_and(|k| k.tree())),
                EE_SCENARIO_WZ_UNIT_COMPLEX => b(by(a[0] as u64).is_some_and(|u| u.complex_unit_handle() != 0)),
                EE_SCENARIO_WZ_UNIT_CARRIED => {
                    b(by(a[0] as u64).and_then(|u| u.complex_unit()).is_some_and(|c| c.previous_part_handle() != 0))
                }
                EE_SCENARIO_WZ_PLAYER_SLOT => Some(h(player(a[0]).map(|p| p.handle()))),
                EE_SCENARIO_WZ_VIEWED_UNIT => b(player_of(a[0]).is_some_and(|p| p.viewed_unit_handle() == a[1] as u64)),
                EE_SCENARIO_WZ_FIRST_UNIT => Some(h(player_of(a[0]).and_then(|p| p.first_unit()).map(|u| u.handle()))),
                EE_SCENARIO_WZ_NEXT_UNIT => Some(h(by(a[0] as u64).and_then(|u| u.next()).map(|u| u.handle()))),
                EE_SCENARIO_WZ_CURSOR => Some(ctx_host.cursor as i64),
                EE_SCENARIO_WZ_SET_CURSOR => {
                    ctx_host.cursor = core::ptr::with_exposed_provenance_mut(a[0] as usize);
                    Some(0)
                }
                EE_SCENARIO_WZ_CHAIN_UNIT => Some(
                    by(a[0] as u64)
                        .map_or(-1, |u| u.id() as i64 | ((u.class().map_or(0, |k| k.unit_type()) as u32 as i64) << 32)),
                ),
                EE_SCENARIO_WZ_TILE => Some(h(tile(a[0], a[1]).map(|k| k.handle()))),
                EE_SCENARIO_WZ_TILE_TERRAIN => Some(tile_of(a[0]).map_or(0, |k| k.terrain_type())),
                EE_SCENARIO_WZ_UNIT_VARIABLE => {
                    Some(context_complex().and_then(|c| c.unit_variables().get(a[0] as usize).copied()).unwrap_or(0))
                }
                EE_SCENARIO_WZ_UNIT_SCALE => Some(context_complex().map_or(0, |c| bits(c.model_scale()))),
                _ => None,
            }
        }
    })
}

/// The answer to the host's read `op` (`EE_SCENARIO_READ_*`; the conditions', objects' and placements' reads that
/// the C++ host answered from the world: EEScenarioHost.cpp's and EESMObject.cpp's cases), or None for the C++
/// host's. `unit` is `gWorld.GetUnit(id)`'s handle, `object` the scenario object `GetScenarioObject(i)`'s record.
pub fn read(
    op: u32,
    a: i32,
    b: i32,
    unit: &mut dyn FnMut(i64) -> u64,
    object: &dyn Fn(i32) -> Option<EeScenarioObjectFields>,
) -> Option<i64> {
    read_from(None, (op, a, b), unit, object)
}

fn read_from(
    view: Option<WorldView<'_>>,
    (op, a, b): (u32, i32, i32),
    unit: &mut dyn FnMut(i64) -> u64,
    object: &dyn Fn(i32) -> Option<EeScenarioObjectFields>,
) -> Option<i64> {
    with_read(|t| {
        let w = match view {
            Some(w) => w,
            None => WorldView::global(t)?,
        };
        let pack = |x: i64, y: i64| crate::scenario::world_route::ee_scenario_pack_xy(x as i32, y as i32);
        // the world's player slot a (none outside the array, as no original index reached)
        let slot = || if a < 0 { None } else { w.player(a as usize) };
        let obj = || object(a);
        let fl = |v: bool| Some(v as i64);
        match op {
            EE_SCENARIO_READ_PLAYER_COMPUTER => return fl(slot().is_some_and(|p| p.has_computer_player())),
            EE_SCENARIO_READ_COMPUTER_DIFFICULTY => {
                return Some(
                    slot().and_then(|p| p.player().computer.as_deref()).map_or(-1, |cp| cp.fields.mDifficulty as i64),
                );
            }
            EE_SCENARIO_READ_EPOCH_COUNT => return Some(epoch_count()),
            EE_SCENARIO_READ_EPOCH => return Some(slot().and_then(|p| p.tech_tree()).map_or(0, |k| k.current_epoch())),
            EE_SCENARIO_READ_TOWN_COUNT => return Some(slot().map_or(0, |p| p.towns_len() as i64)),
            EE_SCENARIO_READ_OBJECT_EXISTS => return fl(obj().is_some()),
            EE_SCENARIO_READ_OBJECT_SELECT_ON_MAP => return fl(obj().is_some_and(|o| o.mIsSelectOnMap)),
            EE_SCENARIO_READ_OBJECT_SELECTED_BY_CHECK => return Some(obj().map_or(0, |o| o.mSelectedByCheck as i64)),
            EE_SCENARIO_READ_MAP_SIZE => {
                let r = &w.map()?.as_map().rts;
                return Some(pack(r.mL195610 as i64, r.mL195614 as i64));
            }
            EE_SCENARIO_READ_CLASS_TILE_SIZE => {
                return Some(if a < 0 { None } else { ClassView::by_index(t, a as usize) }.map_or(0, |k| k.tile_size()))
            }
            EE_SCENARIO_READ_MAP_TILE_EXISTS => {
                return fl(w.map().and_then(|m| m.tile(a as u32 as i64, b as u32 as i64)).is_some())
            }
            _ => {}
        }
        // the reads of the unit of 32-bit id a
        let id = a as u32 as i64;
        let of_unit = |u: UnitView| -> Option<i64> {
            Some(match op {
                EE_SCENARIO_READ_UNIT_CLASS_TYPE => u.class()?.unit_type() as i64,
                EE_SCENARIO_READ_UNIT_PLAYER => u.player()?.id() as i64,
                EE_SCENARIO_READ_UNIT_COMMAND => u.complex_unit()?.command_type() as i64,
                EE_SCENARIO_READ_UNIT_TILE_OF => pack(u.tile_xy().0, u.tile_xy().1),
                EE_SCENARIO_READ_UNIT_LINE_OF_SIGHT => {
                    let c = u.complex_unit()?;
                    bits(c.stats()?.upgrade().fields.mLineOfSight + c.sight())
                }
                EE_SCENARIO_READ_UNIT_RANGE => bits(u.stats()?.range()),
                EE_SCENARIO_READ_UNIT_TILE_SIZE => u.class()?.tile_size(),
                _ => return None,
            })
        };
        match op {
            EE_SCENARIO_READ_UNIT_CLASS_TYPE
            | EE_SCENARIO_READ_UNIT_PLAYER
            | EE_SCENARIO_READ_UNIT_COMMAND
            | EE_SCENARIO_READ_UNIT_TILE_OF
            | EE_SCENARIO_READ_UNIT_LINE_OF_SIGHT
            | EE_SCENARIO_READ_UNIT_RANGE
            | EE_SCENARIO_READ_UNIT_TILE_SIZE => {
                // SAFETY: `unit(id)` returns a live unit handle or 0 on the simulation thread
                Some({ UnitView::of(t, unit(id)) }.and_then(of_unit).unwrap_or(0))
            }
            _ => None,
        }
    })
}

/// `gWorld.mInCinematic` (false before the world is registered).
pub fn in_cinematic() -> bool {
    with_read(|t| WorldView::global(t).is_some_and(|w| w.in_cinematic()))
}

/// The host's write `op` (`EE_SCENARIO_WRITE_*`, player.rs) of player slot `player` the records take (the player's
/// plain members: EEScenarioHost.cpp's cases); false for the C++ host's.
pub fn write(op: u32, player: i64, b: i64, c: i64) -> bool {
    let Some(ph) = with_read(|t| {
        let w = WorldView::global(t)?;
        let p = if player < 0 { None } else { w.player(player as usize) }?;
        Some(p.handle())
    }) else {
        return false;
    };
    if !matches!(
        op,
        EE_SCENARIO_WRITE_RESOURCE
            | EE_SCENARIO_WRITE_SHARE_BONUS
            | EE_SCENARIO_WRITE_VARIABLE
            | EE_SCENARIO_WRITE_TRIBUTE
            | EE_SCENARIO_WRITE_MINING_LIMIT
            | EE_SCENARIO_WRITE_DIFFICULTY
    ) {
        return false;
    }
    write_world(|w| {
        let Some(p) = w.player_id_of_addr(ph as usize).and_then(|id| w.player_mut(id)) else {
            return;
        };
        match op {
            EE_SCENARIO_WRITE_RESOURCE => p.saved.mResourceCaps[b as usize] = c as i32,
            EE_SCENARIO_WRITE_SHARE_BONUS => p.fields.mShareBonus = b as i32,
            EE_SCENARIO_WRITE_VARIABLE => p.saved.mScenarioVariables[b as usize] = c as u32,
            EE_SCENARIO_WRITE_TRIBUTE => p.saved.mTributes[b as usize] = c as u32,
            EE_SCENARIO_WRITE_MINING_LIMIT => p.fields.mMiningLimit = b as i32,
            EE_SCENARIO_WRITE_DIFFICULTY => {
                if let Some(cp) = p.computer.as_deref_mut() {
                    cp.fields.mDifficulty = b as i32 as u32;
                }
            }
            _ => unreachable!(),
        }
    });
    true
}

/// The answer to the events' statement `op` (`EE_SCENARIO_EV_*`, event.rs; pointers as integers) that reads the
/// world (EEEvent.cpp's cases), or None for the C++ host's.
pub fn event(op: u32, a: &[i64; 4]) -> Option<i64> {
    event_from(None, (op, a))
}

fn event_from(view: Option<WorldView<'_>>, (op, a): (u32, &[i64; 4])) -> Option<i64> {
    with_read(|t| {
        let w = match view {
            Some(w) => w,
            None => WorldView::global(t)?,
        };
        let by = |handle: i64| UnitView::of(t, handle as u64);
        let player_of = |handle: i64| PlayerView::of(t, handle as u64);
        let stats_of = |handle: i64| StatsView::of(t, handle as u64);
        let class_of = |handle: i64| ClassView::of(t, handle as u64);
        let node_of = |handle: i64| NodeView::of(t, handle as u64);
        let h = |v: Option<u64>| v.unwrap_or(0) as i64;
        let complex = |handle: i64| by(handle).filter(|u| u.is_complex());
        Some(match op {
            EE_SCENARIO_EV_LOADING => w.loading_saved_game() as i64,
            EE_SCENARIO_EV_PLAYER => h(if a[0] < 0 { None } else { w.player(a[0] as usize) }.map(|p| p.handle())),
            EE_SCENARIO_EV_CURRENT_PLAYER => h(w.current_player().map(|p| p.handle())),
            EE_SCENARIO_EV_PLAYER_ID => player_of(a[0]).map_or(0, |p| p.id() as i64),
            EE_SCENARIO_EV_PLAYER_FIELDS => h(player_of(a[0]).map(|p| p.fields().ptr() as u64)),
            EE_SCENARIO_EV_CLASS => {
                h(if a[0] < 0 { None } else { ClassView::by_index(t, a[0] as usize) }.map(|k| k.handle()))
            }
            EE_SCENARIO_EV_CLASS_FIELDS => h(class_of(a[0]).map(|k| k.fields().ptr() as u64)),
            EE_SCENARIO_EV_CLASS_COUNT => ClassView::count(t) as i64,
            EE_SCENARIO_EV_UPGRADE_FIELDS => h(stats_of(a[0]).map(|s| s.fields().ptr() as u64)),
            EE_SCENARIO_EV_UPGRADE_CLASS => h(stats_of(a[0]).map(|s| s.class_handle())),
            EE_SCENARIO_EV_FIRST_UNIT => h(player_of(a[0]).and_then(|p| p.first_unit()).map(|u| u.handle())),
            EE_SCENARIO_EV_NEXT_UNIT => h(by(a[0]).and_then(|u| u.next()).map(|u| u.handle())),
            EE_SCENARIO_EV_PENDING_COUNT => player_of(a[0]).map_or(0, |p| p.pending_units_len() as i64),
            EE_SCENARIO_EV_PENDING_UNIT => h(player_of(a[0]).map(|p| p.pending_unit_handle(a[1] as u32 as usize))),
            EE_SCENARIO_EV_UNIT_TYPE => by(a[0]).and_then(|u| u.class()).map_or(0, |k| k.unit_type() as i64),
            EE_SCENARIO_EV_UNIT_HIT_POINTS => by(a[0]).map_or(0, |u| u.hit_points()),
            EE_SCENARIO_EV_UNIT_COMPLEX | EE_SCENARIO_EV_GET_COMPLEX => h(by(a[0]).map(|u| u.complex_unit_handle())),
            EE_SCENARIO_EV_COMPLEX_FLIGHT => complex(a[0]).map_or(0, |c| c.complex_fields().mFlightTime as i64),
            EE_SCENARIO_EV_COMPLEX_BUILT => complex(a[0]).is_some_and(|c| c.is_built()) as i64,
            EE_SCENARIO_EV_UNIT_ON_TILE => by(a[0]).is_some_and(|u| u.has_tile_node()) as i64,
            EE_SCENARIO_EV_COMPLEX_CARRIED => complex(a[0]).is_some_and(|c| c.previous_part_handle() != 0) as i64,
            EE_SCENARIO_EV_UNIT_ID => by(a[0]).map_or(0, |u| u.id() as i64),
            EE_SCENARIO_EV_COMPLEX_CLASS | EE_SCENARIO_EV_UNIT_CLASS => {
                h(by(a[0]).and_then(|u| u.class()).map(|k| k.handle()))
            }
            EE_SCENARIO_EV_COMPLEX_CLASS_TYPE => by(a[0]).and_then(|u| u.class()).map_or(0, |k| k.unit_type() as i64),
            EE_SCENARIO_EV_COMPLEX_AS_UNIT => a[0],
            EE_SCENARIO_EV_TREE_NODE => h(player_of(a[0]).and_then(|p| p.tech_tree()?.node(a[1])).map(|n| n.handle())),
            EE_SCENARIO_EV_NODE_UNIT_CLASS => node_of(a[0]).and_then(|n| n.data()).map_or(0, |d| d.mUnitClass as i64),
            EE_SCENARIO_EV_NODE_KIND => node_of(a[0]).and_then(|n| n.data()).map_or(0, |d| d.mKind as i64),
            EE_SCENARIO_EV_NODE_DELAY => node_of(a[0])?.update(|f| {
                let delay = f.mResearchDelay;
                f.mResearchDelay = delay.wrapping_add(1);
                delay
            }) as i64,
            EE_SCENARIO_EV_TREE_SET_MEDIA => {
                let v = a[1] as i32;
                player_of(a[0])?.tech_tree()?.update(|f| {
                    f.mMediaID = v;
                    v
                }) as i64
            }
            _ => return None,
        })
    })
}

/// The answer to the scenario capture's read `op` (`EE_SCENARIO_CAP_*`, sm_capture.rs; `p` an object's address)
/// that reads the world (EEScenarioCapture.cpp's cases), or None for the C++ host's. (An element's record is no
/// read: sm_capture.rs reads it in the scenario store by the element's id.)
pub fn capture(op: u32, p: u64, a: i64) -> Option<i64> {
    capture_from(None, (op, p, a))
}

fn capture_from(view: Option<WorldView<'_>>, (op, p, a): (u32, u64, i64)) -> Option<i64> {
    use crate::scenario::sm_capture::*;
    with_read(|t| {
        if matches!(
            op,
            EE_SCENARIO_CAP_UNIT_TILE_NODE
                | EE_SCENARIO_CAP_LOCATION
                | EE_SCENARIO_CAP_UNIT_PLAYER
                | EE_SCENARIO_CAP_UNIT_HIT_POINTS
                | EE_SCENARIO_CAP_UNIT_TILE_X
                | EE_SCENARIO_CAP_UNIT_TILE_Y
                | EE_SCENARIO_CAP_UNIT_COMPLEX
                | EE_SCENARIO_CAP_UNIT_ID
                | EE_SCENARIO_CAP_UNIT_RESOURCE_AMOUNT
                | EE_SCENARIO_CAP_UNIT_RESOURCE_TYPE
                | EE_SCENARIO_CAP_COMMAND
                | EE_SCENARIO_CAP_GOAL
                | EE_SCENARIO_CAP_QUEUES
                | EE_SCENARIO_CAP_DISABLED
                | EE_SCENARIO_CAP_COMMANDABLE
                | EE_SCENARIO_CAP_DELETABLE
                | EE_SCENARIO_CAP_LOCKED
                | EE_SCENARIO_CAP_DETACHED
                | EE_SCENARIO_CAP_BEHAVIOR
                | EE_SCENARIO_CAP_CONTAINER
                | EE_SCENARIO_CAP_FLIGHT_TIME
                | EE_SCENARIO_CAP_AMMUNITION
                | EE_SCENARIO_CAP_CARGO
                | EE_SCENARIO_CAP_GARRISON
                | EE_SCENARIO_CAP_RELOAD_TIMER
                | EE_SCENARIO_CAP_POWER
                | EE_SCENARIO_CAP_ROTTING
                | EE_SCENARIO_CAP_BUILT
                | EE_SCENARIO_CAP_PAUSED
                | EE_SCENARIO_CAP_VARIABLES
                | EE_SCENARIO_CAP_VARIABLE_AT
        ) {
            return read_world(|world| {
                let id = unit_id_in(world, p);
                let u = || id.and_then(|id| UnitView::of_id_in(t, world, id));
                let c = || u().filter(|u| u.is_complex());
                Some(match op {
                    EE_SCENARIO_CAP_UNIT_TILE_NODE => id
                        .and_then(|id| world.units().get(id))
                        .map_or(0, |u| crate::ids::TileNodeHandle::opt_raw(u.rts.mTileNode) as i64),
                    EE_SCENARIO_CAP_LOCATION => id
                        .and_then(|id| world.units().get(id))
                        .map_or(0, |u| core::ptr::from_ref(&u.physical_model.location) as usize as i64),
                    EE_SCENARIO_CAP_UNIT_PLAYER => {
                        u().and_then(|u| u.player_in(world)).map_or(0, |p| p.handle() as i64)
                    }
                    EE_SCENARIO_CAP_UNIT_HIT_POINTS => u().map_or(0, |u| u.hit_points()),
                    EE_SCENARIO_CAP_UNIT_TILE_X => u().map_or(0, |u| u.tile_xy().0),
                    EE_SCENARIO_CAP_UNIT_TILE_Y => u().map_or(0, |u| u.tile_xy().1),
                    EE_SCENARIO_CAP_UNIT_COMPLEX => u()
                        .and_then(|u| u.unit_fields().mComplexUnit)
                        .and_then(|cid| world.units().handle_of(cid))
                        .unwrap_or(0) as i64,
                    EE_SCENARIO_CAP_UNIT_ID => u().map_or(0, |u| u.id() as i64),
                    EE_SCENARIO_CAP_UNIT_RESOURCE_AMOUNT => u().map_or(0, |u| u.resource_amount()),
                    EE_SCENARIO_CAP_UNIT_RESOURCE_TYPE => u().map_or(0, |u| u.resource_type() as i64),
                    EE_SCENARIO_CAP_COMMAND => c().map_or(0, |c| c.command_type() as i64),
                    EE_SCENARIO_CAP_GOAL => c().map_or(0, |c| c.goal_handle() as i64),
                    EE_SCENARIO_CAP_QUEUES => c().map_or(0, |c| c.goal_queues_in(world).len() as i64),
                    EE_SCENARIO_CAP_DISABLED => c().is_some_and(|c| c.complex_fields().mIsDisabled) as i64,
                    EE_SCENARIO_CAP_COMMANDABLE => c().is_some_and(|c| c.complex_fields().mIsCommandable) as i64,
                    EE_SCENARIO_CAP_DELETABLE => c().is_some_and(|c| c.complex_fields().mIsDeletable) as i64,
                    EE_SCENARIO_CAP_LOCKED => c().is_some_and(|c| c.complex_fields().mIsLocked) as i64,
                    EE_SCENARIO_CAP_DETACHED => c().is_some_and(|c| c.complex_fields().mIsDetachedFromAI) as i64,
                    EE_SCENARIO_CAP_BEHAVIOR => c().map_or(0, |c| c.behavior_handle() as i64),
                    EE_SCENARIO_CAP_CONTAINER => {
                        c().and_then(|c| c.container_id()).and_then(|cid| world.units().handle_of(cid)).unwrap_or(0)
                            as i64
                    }
                    EE_SCENARIO_CAP_FLIGHT_TIME => c().map_or(0, |c| c.complex_fields().mFlightTime as i64),
                    EE_SCENARIO_CAP_AMMUNITION => c().map_or(0, |c| c.complex_fields().mAmmunition as i64),
                    EE_SCENARIO_CAP_CARGO => c().map_or(0, |c| c.cargo_len() as i64),
                    EE_SCENARIO_CAP_GARRISON => c().map_or(0, |c| c.complex_fields().mGarrisonCount as i64),
                    EE_SCENARIO_CAP_RELOAD_TIMER => c().map_or(0, |c| c.complex_fields().mReloadTimer as i64),
                    EE_SCENARIO_CAP_POWER => c().map_or(0, |c| c.complex_fields().mPower as i64),
                    EE_SCENARIO_CAP_ROTTING => c().map_or(0, |c| c.complex_fields().mRottingAwayTime as i64),
                    EE_SCENARIO_CAP_BUILT => c().is_some_and(|c| c.complex_fields().mIsBuilt) as i64,
                    EE_SCENARIO_CAP_PAUSED => c().is_some_and(|c| c.complex_fields().mIsAnimationPaused) as i64,
                    EE_SCENARIO_CAP_VARIABLES => c().map_or(0, |c| c.unit_variables().len() as i64),
                    EE_SCENARIO_CAP_VARIABLE_AT => {
                        c().and_then(|c| c.unit_variables().get(a as usize).copied()).unwrap_or(0)
                    }
                    _ => return None,
                })
            });
        }
        let w = match view {
            Some(w) => w,
            None => WorldView::global(t)?,
        };
        let pl = || PlayerView::of(t, p);
        let area = || {
            crate::ids::ScenarioElementId::from_raw(p)
                .and_then(|id| crate::scenario::store::with_area(id, |a| a.mFields))
        };
        let cp_fields = || pl().and_then(|c| c.player().computer.as_deref());
        let at = |v: &[u32]| v.get(a as usize).map_or(0, |&x| x as i64);
        Some(match op {
            EE_SCENARIO_CAP_MANAGER => rec(w.fields(), |f| f.mScenarioManager) as i64,
            EE_SCENARIO_CAP_IN_CINEMATIC => w.in_cinematic() as i64,
            EE_SCENARIO_CAP_NUM_PLAYERS => w.num_players() as i64,
            EE_SCENARIO_CAP_PLAYER => w.player(a as usize).map_or(0, |p| p.handle() as i64),
            EE_SCENARIO_CAP_PLAYER_RESULT => pl().map_or(0, |p| p.player().saved.mGameResult as i64),
            EE_SCENARIO_CAP_PLAYER_SEES_ALL => pl().is_some_and(|p| p.sees_all()) as i64,
            EE_SCENARIO_CAP_PLAYER_OBSERVER => pl().is_some_and(|p| p.observer()) as i64,
            EE_SCENARIO_CAP_PLAYER_ENEMY => pl().map_or(0, |p| p.enemy(a as usize) as i64),
            EE_SCENARIO_CAP_PLAYER_RESOURCE => {
                pl().map_or(0, |p| p.player().saved.mResourceCaps.get(a as usize).map_or(0, |&x| x as i64))
            }
            EE_SCENARIO_CAP_PLAYER_SHARE_BONUS => pl().map_or(0, |p| p.player().fields.mShareBonus as i64),
            EE_SCENARIO_CAP_PLAYER_VARIABLE => pl().map_or(0, |p| at(&p.player().saved.mScenarioVariables)),
            EE_SCENARIO_CAP_PLAYER_TRIBUTE => pl().map_or(0, |p| at(&p.player().saved.mTributes)),
            EE_SCENARIO_CAP_PLAYER_MINING_LIMIT => pl().map_or(0, |p| p.player().fields.mMiningLimit as i64),
            EE_SCENARIO_CAP_PLAYER_ID => pl().map_or(0, |p| p.id() as i64),
            EE_SCENARIO_CAP_PLAYER_PATROL_GROUPS => {
                pl().map_or(0, |p| p.list(crate::units::player_lists::EE_UNITS_LISTS_PATROLS).len() as i64)
            }
            EE_SCENARIO_CAP_TIME_OF_DAY_RUNS => w.physics().is_some_and(|r| rec(r, |f| f.mTimeOfDayRuns)) as i64,
            EE_SCENARIO_CAP_UPGRADE_FIELDS => StatsView::of(t, p).map_or(0, |s| s.fields().ptr() as i64),
            EE_SCENARIO_CAP_COMPUTER_LAND => cp_fields().map_or(0, |c| c.fields.mFavoriteLandType as i64),
            EE_SCENARIO_CAP_COMPUTER_SEA => cp_fields().map_or(0, |c| c.fields.mFavoriteSeaType as i64),
            EE_SCENARIO_CAP_COMPUTER_AIR => cp_fields().map_or(0, |c| c.fields.mFavoriteAirType as i64),
            EE_SCENARIO_CAP_COMPUTER_DIFFICULTY => cp_fields().map_or(0, |c| c.fields.mDifficulty as i64),
            EE_SCENARIO_CAP_GOAL_KIND => i64::from(crate::units::goal_obj::goal_kind_at(p as usize)),
            EE_SCENARIO_CAP_WEATHER => {
                let m = rec(w.fields(), |f| f.mEnvironmentManager) as u64;
                (m != 0 && environment_enabled(m).unwrap_or(false)) as i64
            }
            EE_SCENARIO_CAP_CAMERA_KEYS => camera(EE_SCENARIO_CAMERA_KEYS, 0)?,
            EE_SCENARIO_CAP_CAMERA_PATH => camera(EE_SCENARIO_CAMERA_PATH_INDEX, 0)?,
            EE_SCENARIO_CAP_AREA_ID => area().map_or(0, |r| r.mID as i64),
            EE_SCENARIO_CAP_AREA_SELECT => area().map_or(0, |r| r.mSelectMode as i64),
            EE_SCENARIO_CAP_AREA_ANCHOR_X => area().map_or(0, |r| r.mAnchor.mX as i64),
            EE_SCENARIO_CAP_AREA_ANCHOR_Y => area().map_or(0, |r| r.mAnchor.mY as i64),
            _ => return None,
        })
    })
}

/// The scenario capture's float read `op` (`ee_scenariocpp_capture_f`'s) the views and records answer, or None.
pub fn capture_f(op: u32, p: u64) -> Option<f32> {
    use crate::scenario::sm_capture::*;
    with_read(|t| {
        let area = || {
            crate::ids::ScenarioElementId::from_raw(p)
                .and_then(|id| crate::scenario::store::with_area(id, |a| a.mFields))
        };
        Some(match op {
            EE_SCENARIO_CAP_AREA_LEFT => area()?.mRect.mLeft,
            EE_SCENARIO_CAP_AREA_TOP => area()?.mRect.mTop,
            EE_SCENARIO_CAP_AREA_RIGHT => area()?.mRect.mRight,
            EE_SCENARIO_CAP_AREA_BOTTOM => area()?.mRect.mBottom,
            EE_SCENARIO_CAP_GAME_SPEED => WorldView::global(t)?.game_speed(),
            EE_SCENARIO_CAP_SCALE => read_unit(p, |u| u.physical_model.scale)?,
            _ => return None,
        })
    })
}

// ---- the camera's statements (`EECameraControl`'s: gamecpp camera_io.rs, which registers them at start-up)
/// `ResetPath()`.
pub const EE_SCENARIO_CAMERA_RESET_PATH: u32 = 0;
/// `ClearUnitA()`.
pub const EE_SCENARIO_CAMERA_CLEAR_A: u32 = 1;
/// `ClearUnitB()`.
pub const EE_SCENARIO_CAMERA_CLEAR_B: u32 = 2;
/// `mTurnYaw = 0.0f`.
pub const EE_SCENARIO_CAMERA_TURN_RESET: u32 = 3;
/// `SetMode(a)`.
pub const EE_SCENARIO_CAMERA_SET_MODE: u32 = 4;
/// `SetChanged()`.
pub const EE_SCENARIO_CAMERA_SET_CHANGED: u32 = 5;
/// `Update(0.0f)`.
pub const EE_SCENARIO_CAMERA_UPDATE: u32 = 6;
/// `mMode`.
pub const EE_SCENARIO_CAMERA_MODE: u32 = 7;
/// `GetZoom()` (`mZoom`), its bits.
pub const EE_SCENARIO_CAMERA_ZOOM: u32 = 8;
/// `SetZoom(a's float)`.
pub const EE_SCENARIO_CAMERA_SET_ZOOM: u32 = 9;
/// `mKeys.size()`.
pub const EE_SCENARIO_CAMERA_KEYS: u32 = 10;
/// `mPathIndex`.
pub const EE_SCENARIO_CAMERA_PATH_INDEX: u32 = 11;

/// Cinematic key operations borrow the actual source or destination field for one call.
pub enum ScenarioCameraCommand<'a> {
    Scalar(u32, i64),
    SetOffset(&'a ee_base::math::types::Ge3DPoint),
    SetLocation(&'a ee_base::math::types::Ge3DPoint),
    SetViewTurn(&'a ee_base::math::types::GeTransformation),
    SetOffsetTurn(&'a ee_base::math::types::GeTransformation),
    GetOffset(&'a mut ee_base::math::types::Ge3DPoint),
    GetLocation(&'a mut ee_base::math::types::Ge3DPoint),
    GetViewTurn(&'a mut ee_base::math::types::GeTransformation),
    GetOffsetTurn(&'a mut ee_base::math::types::GeTransformation),
}

/// Bind each cinematic operation to the matching field of the saved camera key.
pub(crate) fn key_command(
    zoom: f32,
    key: &mut crate::scenario::store::ScenarioCameraKey,
    op: u32,
) -> Option<ScenarioCameraCommand<'_>> {
    use ScenarioCameraCommand as Cmd;
    let command = match op {
        EE_SCENARIO_ROUND_CAMERA_SET_ZOOM => Cmd::Scalar(EE_SCENARIO_CAMERA_SET_ZOOM, i64::from(zoom.to_bits())),
        EE_SCENARIO_ROUND_CAMERA_SET_OFFSET => Cmd::SetOffset(&key.offset),
        EE_SCENARIO_ROUND_CAMERA_SET_LOCATION => Cmd::SetLocation(&key.focus),
        EE_SCENARIO_ROUND_CAMERA_SET_VIEW_TURN => Cmd::SetViewTurn(&key.view_turn),
        EE_SCENARIO_ROUND_CAMERA_SET_OFFSET_TURN => Cmd::SetOffsetTurn(&key.offset_turn),
        EE_SCENARIO_ROUND_CAMERA_GET_OFFSET => Cmd::GetOffset(&mut key.offset),
        EE_SCENARIO_ROUND_CAMERA_GET_LOCATION => Cmd::GetLocation(&mut key.focus),
        EE_SCENARIO_ROUND_CAMERA_GET_VIEW_TURN => Cmd::GetViewTurn(&mut key.view_turn),
        EE_SCENARIO_ROUND_CAMERA_GET_OFFSET_TURN => Cmd::GetOffsetTurn(&mut key.offset_turn),
        _ => return None,
    };
    Some(command)
}

pub type EeScenarioCameraFn = fn(ScenarioCameraCommand<'_>) -> i64;
static CAMERA: std::sync::OnceLock<EeScenarioCameraFn> = std::sync::OnceLock::new();

/// ee_game's camera (its first registration stands: one world, one camera).
pub fn register_camera(f: EeScenarioCameraFn) {
    let _ = CAMERA.set(f);
}

/// The camera's statement `op` (None before ee_game registered the camera).
fn camera(op: u32, a: i64) -> Option<i64> {
    camera_command(ScenarioCameraCommand::Scalar(op, a))
}

pub(crate) fn camera_command(command: ScenarioCameraCommand<'_>) -> Option<i64> {
    CAMERA.get().map(|f| f(command))
}

/// Whether the weather manager `manager` is enabled (`static_cast<EeEnvironmentFields*>(manager)->mIsEnabled`).
pub type EeScenarioEnvironmentFn = fn(manager: u64) -> bool;
static ENVIRONMENT: std::sync::OnceLock<EeScenarioEnvironmentFn> = std::sync::OnceLock::new();

/// ee_game's weather-enabled query (its first registration stands).
pub fn register_environment(f: EeScenarioEnvironmentFn) {
    let _ = ENVIRONMENT.set(f);
}

/// Whether weather is enabled on `manager` (`None` before `ee_game` registered the query).
fn environment_enabled(manager: u64) -> Option<bool> {
    ENVIRONMENT.get().map(|f| f(manager))
}

/// The camera statement a round's or an effect's operation `op` is (`(statement, argument)`), if it is one.
fn camera_op(op: u32, a: i64, round: bool) -> Option<(u32, i64)> {
    Some(if round {
        match op {
            EE_SCENARIO_ROUND_CAMERA_RESET_PATH => (EE_SCENARIO_CAMERA_RESET_PATH, 0),
            EE_SCENARIO_ROUND_CAMERA_CLEAR_B => (EE_SCENARIO_CAMERA_CLEAR_B, 0),
            EE_SCENARIO_ROUND_CAMERA_CLEAR_A => (EE_SCENARIO_CAMERA_CLEAR_A, 0),
            EE_SCENARIO_ROUND_CAMERA_TURN_RESET => (EE_SCENARIO_CAMERA_TURN_RESET, 0),
            EE_SCENARIO_ROUND_CAMERA_SET_MODE => (EE_SCENARIO_CAMERA_SET_MODE, a as i32 as i64),
            EE_SCENARIO_ROUND_CAMERA_SET_CHANGED => (EE_SCENARIO_CAMERA_SET_CHANGED, 0),
            EE_SCENARIO_ROUND_CAMERA_UPDATE => (EE_SCENARIO_CAMERA_UPDATE, 0),
            EE_SCENARIO_ROUND_CAMERA_MODE => (EE_SCENARIO_CAMERA_MODE, 0),
            EE_SCENARIO_ROUND_CAMERA_ZOOM | EE_SCENARIO_ROUND_CAMERA_ZOOM_FIELD => (EE_SCENARIO_CAMERA_ZOOM, 0),
            _ => return None,
        }
    } else {
        match op {
            EE_SCENARIO_WORLD_CAMERA_RESET => (EE_SCENARIO_CAMERA_RESET_PATH, 0),
            EE_SCENARIO_WORLD_CAMERA_TURN_RESET => (EE_SCENARIO_CAMERA_TURN_RESET, 0),
            EE_SCENARIO_WORLD_CAMERA_MODE => (EE_SCENARIO_CAMERA_SET_MODE, 3),
            EE_SCENARIO_WX_CAMERA_SET_ZOOM => (EE_SCENARIO_CAMERA_SET_ZOOM, a),
            _ => return None,
        }
    })
}

/// The answer to the round's operation `op` (`EE_SCENARIO_ROUND_*`, round.rs) that reads the world
/// (EEScenarioManager.cpp's cases), or None for the C++ host's.
pub fn round(op: u32, a: i64) -> Option<i64> {
    round_from(None, (op, a))
}

fn round_from(view: Option<WorldView<'_>>, (op, a): (u32, i64)) -> Option<i64> {
    if let Some((c, x)) = camera_op(op, a, true) {
        return camera(c, x);
    }
    with_read(|t| {
        let w = match view {
            Some(w) => w,
            None => WorldView::global(t)?,
        };
        let player = || if a < 0 { None } else { w.player(a as u32 as usize) };
        Some(match op {
            EE_SCENARIO_ROUND_GAME_SPEED => bits(w.game_speed()),
            EE_SCENARIO_ROUND_IN_CINEMATIC => w.in_cinematic() as i64,
            EE_SCENARIO_ROUND_NUM_PLAYERS => w.num_players() as i64,
            EE_SCENARIO_ROUND_PLAYER_EXISTS => player().is_some() as i64,
            EE_SCENARIO_ROUND_PLAYER_OBSERVER => player().is_some_and(|p| p.observer()) as i64,
            EE_SCENARIO_ROUND_SET_IN_CINEMATIC => {
                put_rec(w.fields(), |f| f.mInCinematic = a != 0);
                (a != 0) as i64
            }
            _ => return None,
        })
    })
}

#[cfg(test)]
#[path = "world_views_tests.rs"]
mod tests;
