//! The class host's plain statements over the world views (the units' lane, round 13): each `EE_UNITS_UC_*`
//! statement that reads or stores one member of a Rust record (the class's `EeUnitsUnitClassFields` and
//! `EeUnitsUnitClassLinks`, the db row's `DbUnitClass`, the unit's records, its stats', its player's, its tile's,
//! the world's and the physics'), or that calls a Rust function, answered here before the C++ host is asked. Their
//! cases left EEUnitClass.cpp's `ee_units_uc_host`. Every `UcHost` of the game (the class host's and the kinds'
//! hosts', whose own cases never take an `EE_UNITS_UC_*` value) asks [`uc_view`] first.
//!
//! The conversions are the C++ returns': a `long` sign-extends, an `unsigned long` zero-extends, a bool is 0 or 1,
//! a pointer is its address, a float goes out in `f`.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_anim::*;
use crate::units::uc_body::*;
use crate::units::uc_class::*;
use crate::units::uc_create::*;
use crate::units::uc_media::*;
use crate::units::uc_produce::*;
use crate::units::uc_rest::*;
use crate::units::ucp_people::{EE_UNITS_UCP_QUEUE0_KIND, EE_UNITS_UCP_QUEUE0_LEN};
use crate::world::unit_class_fields::{EeUnitsUnitClassFields, EeUnitsUnitClassLinks};
use crate::world::view::{ClassView, PlayerView, TileView, UnitView, WorldRead, WorldView};
use ee_data::tables::DbUnitClass;

/// Looks up the physics model kind (`0..12`) for a `PhysicsModelHandle` pointing into `pm::MODELS`.
pub(crate) fn physics_model_kind(handle: usize) -> Option<i32> {
    if handle == 0 {
        return None;
    }
    (0..12).find(|&k| crate::units::pm::ee_units_pm_model(k) as usize == handle)
}

/// Mutates a class's `UnitClass` in place.
fn with_unit_class_mut<R>(c: &ClassView<'_>, f: impl FnOnce(&mut crate::world::UnitClass) -> R) -> R {
    let handle = c.handle();
    crate::world::game_hooks::with_world_mut(|w| {
        f(w.unit_classes_mut().by_handle_mut(handle).expect("live unit class"))
    })
}

/// Mutates a class's `EeUnitsUnitClassLinks` record in place.
fn with_links_mut<R>(c: &ClassView<'_>, f: impl FnOnce(&mut EeUnitsUnitClassLinks) -> R) -> R {
    with_unit_class_mut(c, |uc| f(&mut uc.links))
}

/// Mutates a class's `EeUnitsUnitClassFields` record in place.
pub(crate) fn with_class_mut<R>(c: &ClassView<'_>, f: impl FnOnce(&mut EeUnitsUnitClassFields) -> R) -> R {
    with_unit_class_mut(c, |uc| f(&mut uc.fields))
}

/// `gPhysics->mRandom.Generate()`.
pub(crate) fn physics_generate() -> f32 {
    crate::world::game_hooks::physics_generate()
}

/// Reads `gPhysics`'s saved block (`EeUnitsPhysicsSaved`), if `gPhysics` is live.
pub(crate) fn physics_saved(world: &WorldView<'_>) -> Option<crate::units::physics_save::EeUnitsPhysicsSaved> {
    crate::units::rec::physics_saved(world)
}

/// `gPhysics->GetRandom(min, max)` (`long`s; ee_game rts/physics.rs `random_range` over the same generator; units
/// round 20: were EEGroup.cpp's `ee_units_host_random` and the active group host's `RANDOM`).
pub(crate) fn physics_random_range(min: i32, max: i32) -> i32 {
    let limit = max.wrapping_add(1);
    let value = physics_generate() * limit.wrapping_sub(min) as f32 + min as f32;
    let result = ee_base::math::um::lrintf(value) as i32;
    if result == limit {
        max
    } else {
        result
    }
}

/// A live graphic effect's record (`EeDataGraphicEffectFields`), copied by value from the registered table.
pub(crate) fn effect_fields(effect: u64) -> ee_data::tables::EeDataGraphicEffectFields {
    crate::world::effects::effects().graphic_effect_fields_by_handle(effect).unwrap_or_default()
}

/// `effect->mDetailLevel <= gEffectDetail` (a `long` with an `unsigned long`: unsigned) for a live effect.
pub(crate) fn effect_detailed(effect: u64) -> bool {
    let level = effect_fields(effect).mDetailLevel;
    level as u32 <= crate::world::game_hooks::effect_detail()
}

pub(crate) fn long(v: i32) -> i64 {
    v as i64
}

pub(crate) fn ulong(v: u32) -> i64 {
    v as u64 as i64
}

/// The host a body's statements go to: the class host's, or a kind's (whose own statements are tried first).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Class,
    Air,
    Buildings,
    Ground,
    Kinds,
    People,
    Shots,
    Transports,
}

/// A statement's objects over one world read: the class, its unit and the object `a`.
pub(crate) struct Ctx<'t> {
    pub(crate) t: &'t WorldRead,
    pub(crate) class: u64,
    pub(crate) unit: u64,
    pub(crate) a: u64,
}

impl<'t> Ctx<'t> {
    pub(crate) fn class_of(&self, h: u64) -> Option<ClassView<'t>> {
        crate::units::rec::class_view(self.t, h)
    }
    pub(crate) fn cls(&self) -> Option<ClassView<'t>> {
        self.class_of(self.class)
    }
    pub(crate) fn u(&self) -> Option<UnitView<'t>> {
        crate::units::rec::unit_view(self.t, self.unit)
    }
    /// `a` as a unit
    pub(crate) fn o(&self) -> Option<UnitView<'t>> {
        crate::units::rec::unit_view(self.t, self.a)
    }
    /// `a` as a class
    pub(crate) fn oc(&self) -> Option<ClassView<'t>> {
        self.class_of(self.a)
    }
    /// `a` as a player
    pub(crate) fn op(&self) -> Option<PlayerView<'t>> {
        crate::units::rec::player_view(self.t, self.a)
    }
    /// `a` as a tile
    pub(crate) fn ot(&self) -> Option<TileView<'t>> {
        crate::units::rec::tile_view(self.t, self.a)
    }
    pub(crate) fn world(&self) -> Option<WorldView<'t>> {
        WorldView::global(self.t)
    }
    /// `gWorld.GetCurrentPlayer()`'s handle (`mPlayers[mCurrentPlayer]`)
    pub(crate) fn current_player(&self) -> Option<u64> {
        let w = self.world()?;
        Some(w.player(w.current_player_index() as usize).map_or(0, |p| p.handle()))
    }
}

/// `u->mPlayer->mAirTraffic[u->mUnitClass->mAirTrafficType - 1]` (None for no control).
pub(crate) fn air_traffic(u: &UnitView<'_>) -> Option<crate::ids::AtcId> {
    let kind: i32 = u.class()?.unit_class().fields.mAirTrafficType;
    let atc = u.player()?.player().objects.mAirTraffic;
    usize::try_from(kind as i64 - 1).ok().and_then(|i| atc.get(i).copied()).flatten()
}

/// `player->mAirTraffic[kind - 1]` of a live player (its objects record; None for no control).
pub(crate) fn player_atc(player: u64, kind: i64) -> Option<crate::ids::AtcId> {
    let atc = crate::units::uu_host::player_read(player, |p| p.player().objects.mAirTraffic);
    usize::try_from(kind - 1).ok().and_then(|i| atc.get(i).copied()).flatten()
}

/// The statement `op` of a body's host `kind` when it is a plain one (`class` the class, `unit` its unit, `a` an
/// object, `b` and `c` values, `f` floats in and out); None for the C++ host's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn uc_view(
    scratch: &mut super::uc_scratch_view::Scratch,
    kind: Kind,
    op: i32,
    class: u64,
    unit: u64,
    a: u64,
    b: i64,
    c: i64,
    f: &mut [f32; 4],
) -> Option<i64> {
    if let Some(v) = shots(scratch.capture, op, class, unit, b) {
        return Some(v);
    }
    crate::units::uu_host::read(|t| {
        let x = Ctx { t, class, unit, a };
        if kind != Kind::Class {
            if let Some(v) = crate::units::uc_kind_view::kind_view(scratch, kind, &x, op, b, c, f) {
                return Some(v);
            }
        }
        if let Some(v) = crate::units::uc_fwd_view::fwd_view(scratch, kind, &x, op, b, c, f) {
            return Some(v);
        }
        if let Some(v) = crate::units::uc_scratch_view::scratch_view(scratch, &x, op, b, c, f) {
            return Some(v);
        }
        base(&x, op, b, c, f)
    })
}

/// The shots' ActionChanged, Update and trigger tests of `class` on `unit` (`b` the event): their Rust bodies (units
/// round 21: were the class host's cases, EECombatShotStep and EECombatCondition).
fn shots(scope: crate::combat::cg_query::CaptureScope, op: i32, class: u64, unit: u64, b: i64) -> Option<i64> {
    use crate::combat::cg_query::*;
    use crate::combat::goals::{EE_COMBAT_GOAL_MISSILE, EE_COMBAT_GOAL_PROJECTILE, EE_COMBAT_GOAL_TORPEDO};
    use crate::combat::shots::{
        shot_step_of, EE_COMBAT_SHOT_MISSILE, EE_COMBAT_SHOT_PROJECTILE, EE_COMBAT_SHOT_TORPEDO,
    };
    use crate::units::uck_kinds::*;
    let step = |kind: i32, update: bool, func: u32| {
        shot_step_of(scope, kind, update, func, class, unit);
        Some(0)
    };
    let condition = |kind: i32| {
        let target = crate::combat::cg_query::cgq_shot_target(unit);
        Some(i64::from(crate::combat::cg_goal::ee_units_cg_condition(kind, unit, b as u32, target, 0, class)))
    };
    match op {
        EE_UNITS_UCK_MISSILE_ACTION_CHANGED => step(EE_COMBAT_SHOT_MISSILE, false, EE_COMBAT_SO_MISSILE_ACTION),
        EE_UNITS_UCK_PROJECTILE_ACTION_CHANGED => {
            step(EE_COMBAT_SHOT_PROJECTILE, false, EE_COMBAT_SO_PROJECTILE_ACTION)
        }
        EE_UNITS_UCK_TORPEDO_UPDATE => step(EE_COMBAT_SHOT_TORPEDO, true, EE_COMBAT_SO_TORPEDO_UPDATE),
        EE_UNITS_UCK_MISSILE_UPDATE => step(EE_COMBAT_SHOT_MISSILE, true, EE_COMBAT_SO_MISSILE_UPDATE),
        EE_UNITS_UCK_PROJECTILE_UPDATE | crate::units::ucs_shots::EE_UNITS_UCS_PROJECTILE_UPDATE => {
            step(EE_COMBAT_SHOT_PROJECTILE, true, EE_COMBAT_SO_PROJECTILE_UPDATE)
        }
        EE_UNITS_UCK_TORPEDO_CONDITION => condition(EE_COMBAT_GOAL_TORPEDO),
        EE_UNITS_UCK_MISSILE_CONDITION => condition(EE_COMBAT_GOAL_MISSILE),
        EE_UNITS_UCK_PROJECTILE_CONDITION => condition(EE_COMBAT_GOAL_PROJECTILE),
        _ => None,
    }
}

/// The class host's own statements.
fn base(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (unit, a) = (x.unit, x.a);
    // Decode plain unit writes before entering the World. Other operations may call the host.
    let edit = match op {
        EE_UNITS_UC_SET_HEAL_HANDLE => Some(UnitEdit::HealEffect(b as u32)),
        EE_UNITS_UC_R_SET_CAMOUFLAGE_TIMER => Some(UnitEdit::CamouflageTimer(b as u32)),
        EE_UNITS_UC_CLEAR_SPECIAL => Some(UnitEdit::ClearSpecial),
        EE_UNITS_UC_SET_WAKE_TIMER => Some(UnitEdit::WakeTimer(b as i32)),
        EE_UNITS_UC_SET_TURRET_ANGLE => Some(UnitEdit::TurretAngle(b as usize, f[0])),
        _ => None,
    };
    if let Some(edit) = edit {
        return crate::units::uc_body::apply_unit_edit(unit, edit).map(|()| 0);
    }
    let t = x.t;
    let cls = || x.cls();
    let u = || x.u();
    let o = || x.o();
    let oc = || x.oc();
    let world = || x.world();
    let db_i32 = |p: u64, off: usize| {
        ee_data::tables::object_bytes_by_addr(p as usize)
            .map(|b| i32::from_ne_bytes(b[off..off + 4].try_into().unwrap()))
    };
    let db_f32 = |p: u64, off: usize| {
        ee_data::tables::object_bytes_by_addr(p as usize)
            .map(|b| f32::from_ne_bytes(b[off..off + 4].try_into().unwrap()))
    };
    let db_u8 = |p: u64, off: usize| ee_data::tables::object_bytes_by_addr(p as usize).map(|b| b[off]);
    Some(match op {
        // the constructor's (the unit is the class's db row)
        // units round 17 (fork A): the math members are the record's
        EE_UNITS_UC_SET_ORIENTATION => {
            crate::units::uc_body::apply_unit_edit(
                a,
                UnitEdit::Orientation(crate::units::uc_kind_view::orientation(f)),
            )?;
            0
        }
        EE_UNITS_UC_SET_PHYSICS_MODEL => {
            with_links_mut(&cls()?, |l| {
                l.mPhysicsModel = crate::world::unit_class_fields::PhysicsModelHandle::from_raw(a as usize)
            });
            0
        }
        // `inPlayer->mPendingUnits.push_back(inUnit)`: the player's Rust list (player_lists.rs)
        EE_UNITS_UC_PENDING_PUSH => {
            crate::units::player_lists::with_lists_mut(a, |l| {
                l.lists[crate::units::player_lists::EE_UNITS_LISTS_PENDING as usize].push(b as u64);
            });
            0
        }
        EE_UNITS_UC_RECORD_ATTRIBUTES => i64::from(db_i32(unit, core::mem::offset_of!(DbUnitClass, mNumAttributes))?),
        EE_UNITS_UC_LOS_TOO_FAR => i64::from(db_f32(unit, core::mem::offset_of!(DbUnitClass, mLineOfSight))? > 32.0),
        EE_UNITS_UC_SET_EFFECT => {
            with_links_mut(&cls()?, |l| {
                *l.effect_slot(b as usize) = crate::world::unit_class_fields::GraphicEffectHandle::from_raw(a as usize)
            });
            0
        }
        EE_UNITS_UC_AI_SCRIPT => cls()?.links().mAIScript.raw() as i64,
        // CreateUnitClasses' (a the row or the class)
        EE_UNITS_UC_RECORD_ENABLED => i64::from(db_u8(a, core::mem::offset_of!(DbUnitClass, mIsEnabled))?),
        EE_UNITS_UC_RECORD_TYPE => i64::from(db_i32(a, core::mem::offset_of!(DbUnitClass, mUnitType))?),
        EE_UNITS_UC_RECORD_CATEGORY => i64::from(db_i32(a, core::mem::offset_of!(DbUnitClass, mCategory))?),
        EE_UNITS_UC_RECORD_RELATED => {
            let off = [
                core::mem::offset_of!(DbUnitClass, mProjectileType),
                core::mem::offset_of!(DbUnitClass, mScaffoldingType),
                core::mem::offset_of!(DbUnitClass, mDeathType),
                core::mem::offset_of!(DbUnitClass, mDeathSpawnType),
                core::mem::offset_of!(DbUnitClass, mPackedType),
                core::mem::offset_of!(DbUnitClass, mRemainsType),
            ][b as usize];
            i64::from(db_i32(a, off)?)
        }
        EE_UNITS_UC_SET_RELATED => {
            let to = ClassView::by_index(t, c as usize).map(|k| k.unit_class().id());
            with_links_mut(&oc()?, |l| *l.related_slot(b as usize) = to);
            0
        }
        // Resolve the source and its linked records together. NEXT_PART alone
        // treats a null argument as a request for the receiver's successor.
        EE_UNITS_UC_HEAL_EFFECT
        | EE_UNITS_UC_YAW_VELOCITY
        | EE_UNITS_UC_CARGO_AT
        | EE_UNITS_UCP_QUEUE0_LEN
        | EE_UNITS_UCP_QUEUE0_KIND
        | EE_UNITS_UC_R_HIGH_GROUND_BONUS
        | EE_UNITS_UC_INSTANT_BUILD
        | EE_UNITS_UC_UNIT_PLAYER_ID
        | EE_UNITS_UC_COMPUTER_PLAYER
        | EE_UNITS_UC_IS_CURRENT_PLAYER
        | EE_UNITS_UC_PLAYER_IS_CURRENT
        | EE_UNITS_UC_PRODUCER_IS_CURRENT
        | EE_UNITS_UC_TILE_NODE
        | EE_UNITS_UC_PRODUCER_TYPE
        | EE_UNITS_UC_TRANSPORT_CAPACITY
        | EE_UNITS_UC_PARATROOPER_BOMBER
        | EE_UNITS_UC_R_CATEGORY_OF
        | EE_UNITS_UC_UNIT_CATEGORY
        | EE_UNITS_UC_R_LAUNCHER_CATEGORY
        | EE_UNITS_UC_R_TILE_HEIGHT_OF
        | EE_UNITS_UC_R_RTS_TILE_OF
        | EE_UNITS_UC_R_NEXT_PART
        | EE_UNITS_UC_R_PREVIOUS_PART
        | EE_UNITS_UC_COMPLEX_OF
        | EE_UNITS_UC_CONTAINER_OF
        | EE_UNITS_UC_CAN_GARRISON
        | EE_UNITS_UC_OUTER_SPHERE
        | EE_UNITS_UC_NEXT_PART
        | EE_UNITS_UC_CONTAINER
        | EE_UNITS_UC_MUZZLE_FLASH
        | EE_UNITS_UC_CLASS_OF
        | EE_UNITS_UC_UNIT_TILE
        | EE_UNITS_UC_UNIT_IS_WALL
        | EE_UNITS_UC_CAN_FLY
        | EE_UNITS_UC_TILE_HEIGHT
        | EE_UNITS_UC_IS_PATH_MARKER => {
            let source = match op {
                EE_UNITS_UC_HEAL_EFFECT
                | EE_UNITS_UC_YAW_VELOCITY
                | EE_UNITS_UC_CARGO_AT
                | EE_UNITS_UCP_QUEUE0_LEN
                | EE_UNITS_UCP_QUEUE0_KIND
                | EE_UNITS_UC_R_HIGH_GROUND_BONUS
                | EE_UNITS_UC_INSTANT_BUILD
                | EE_UNITS_UC_UNIT_PLAYER_ID
                | EE_UNITS_UC_COMPUTER_PLAYER
                | EE_UNITS_UC_IS_CURRENT_PLAYER
                | EE_UNITS_UC_PLAYER_IS_CURRENT
                | EE_UNITS_UC_PRODUCER_IS_CURRENT
                | EE_UNITS_UC_PRODUCER_TYPE
                | EE_UNITS_UC_TRANSPORT_CAPACITY
                | EE_UNITS_UC_R_LAUNCHER_CATEGORY
                | EE_UNITS_UC_CONTAINER
                | EE_UNITS_UC_UNIT_TILE
                | EE_UNITS_UC_UNIT_IS_WALL
                | EE_UNITS_UC_CAN_FLY
                | EE_UNITS_UC_TILE_HEIGHT => unit,
                EE_UNITS_UC_NEXT_PART if a == 0 => unit,
                _ => a,
            };
            let current = match op {
                EE_UNITS_UC_IS_CURRENT_PLAYER | EE_UNITS_UC_PLAYER_IS_CURRENT | EE_UNITS_UC_PRODUCER_IS_CURRENT => {
                    Some(x.current_player()?)
                }
                _ => None,
            };
            crate::units::host_fwd::with_world_unit(source, |w, u| {
                // Preserve ownership while a player is staged during loading.
                let player = || PlayerView::of(t, w.player_handle(u.rts.mPlayer?));
                let class = || w.class(u.unit.mUnitClass?);
                let tile = || w.map()?.tile_at_pos(u.rts.mTile?);
                Some(match op {
                    EE_UNITS_UC_R_HIGH_GROUND_BONUS => {
                        f[0] = player()?.player().saved.mHighGroundBonus;
                        0
                    }
                    EE_UNITS_UC_YAW_VELOCITY => {
                        f[0] = u.complex.mAngularVelocity.yaw;
                        0
                    }
                    EE_UNITS_UC_TILE_NODE => crate::ids::TileNodeHandle::opt_raw(u.rts.mTileNode) as i64,
                    EE_UNITS_UCP_QUEUE0_LEN => u.owned_goal_queue(0).map_or(0, |q| q.goals.len() as i64),
                    EE_UNITS_UCP_QUEUE0_KIND => i64::from(crate::units::ucp_people::queued_kind(w, u, b as usize)),
                    EE_UNITS_UC_CARGO_AT => {
                        w.units().handle_of_opt(u.complex.mCargo.get(b as usize).copied().flatten()) as i64
                    }
                    EE_UNITS_UC_COMPUTER_PLAYER => player()?.computer_player_handle() as i64,
                    EE_UNITS_UC_UNIT_PLAYER_ID => i64::from(player()?.id()),
                    EE_UNITS_UC_INSTANT_BUILD => i64::from(player()?.player().fields.mInstantBuild),
                    EE_UNITS_UC_IS_CURRENT_PLAYER | EE_UNITS_UC_PLAYER_IS_CURRENT | EE_UNITS_UC_PRODUCER_IS_CURRENT => {
                        i64::from(player().map_or(0, |p| p.handle()) == current?)
                    }
                    EE_UNITS_UC_HEAL_EFFECT => class()?.links.mHealEffect.raw() as i64,
                    EE_UNITS_UC_PRODUCER_TYPE => long(class()?.fields.mUnitType as i32),
                    EE_UNITS_UC_TRANSPORT_CAPACITY => long(class()?.fields.mTransportCapacity),
                    EE_UNITS_UC_PARATROOPER_BOMBER => i64::from(class()?.fields.mIsParatrooperBomber),
                    EE_UNITS_UC_R_CATEGORY_OF | EE_UNITS_UC_UNIT_CATEGORY => ulong(class()?.fields.mCategory),
                    EE_UNITS_UC_R_LAUNCHER_CATEGORY => ulong(w.class(u.complex.mLauncherClass?)?.fields.mCategory),
                    EE_UNITS_UC_R_TILE_HEIGHT_OF | EE_UNITS_UC_TILE_HEIGHT => {
                        f[0] = tile()?.height();
                        0
                    }
                    EE_UNITS_UC_R_RTS_TILE_OF | EE_UNITS_UC_UNIT_TILE => tile().map_or(0, |t| t.as_handle() as i64),
                    EE_UNITS_UC_R_NEXT_PART | EE_UNITS_UC_NEXT_PART => {
                        w.units().handle_of_opt(u.complex.mNextPart) as i64
                    }
                    EE_UNITS_UC_R_PREVIOUS_PART => w.units().handle_of_opt(u.complex.mPreviousPart) as i64,
                    EE_UNITS_UC_COMPLEX_OF => w.units().handle_of_opt(u.unit.mComplexUnit) as i64,
                    EE_UNITS_UC_CONTAINER_OF | EE_UNITS_UC_CONTAINER => {
                        w.units().handle_of_opt(u.complex.mContainer) as i64
                    }
                    EE_UNITS_UC_CAN_GARRISON => i64::from(class()?.fields.mCanGarrison),
                    EE_UNITS_UC_OUTER_SPHERE => i64::from(class()?.fields.mOuterCollisionSphere.to_bits()),
                    EE_UNITS_UC_MUZZLE_FLASH => class()?.links.mMuzzleFlashEffect.raw() as i64,
                    EE_UNITS_UC_CLASS_OF => class().map_or(0, |cls| cls.as_handle() as i64),
                    EE_UNITS_UC_UNIT_IS_WALL => i64::from(class()?.fields.mIsWall),
                    EE_UNITS_UC_CAN_FLY => i64::from(class()?.fields.mCanFly),
                    EE_UNITS_UC_IS_PATH_MARKER => i64::from(matches!(class()?.fields.mUnitType, 0x104 | 0xdf)),
                    _ => unreachable!(),
                })
            })??
        }
        EE_UNITS_UC_HEAL_HANDLE => i64::from(u()?.heal_effect()),
        // ProduceUnit's (a a class or a unit)
        EE_UNITS_UC_CLASS_UNIT_TYPE => long(oc()?.unit_type() as u32 as i32),
        EE_UNITS_UC_CLASS_POPULATION_COST => long(oc()?.unit_class().fields.mWeight),
        EE_UNITS_UC_CLASS_CATEGORY | EE_UNITS_UC_CLASS_CATEGORY_FIELD => oc()?.category() as i64,
        EE_UNITS_UC_CLASS_AIR_TRAFFIC => long(oc()?.unit_class().fields.mAirTrafficType),
        EE_UNITS_UC_CLASS_WEIGHT => long(oc()?.unit_class().fields.mWeight),
        EE_UNITS_UC_CARGO_ROOM => long(u()?.complex_fields().mCargoRoom),
        EE_UNITS_UC_CLASS_FAMILY => oc()?.family() as i64,
        EE_UNITS_UC_THIS_UNIT_TYPE => cls()?.unit_type() as i64,
        // round 9's bodies'
        EE_UNITS_UC_R_LINE_OF_SIGHT => {
            let u = u()?;
            let sight: f32 = u.stats()?.upgrade().fields.mLineOfSight;
            f[0] = sight + u.sight();
            0
        }
        EE_UNITS_UC_R_CRUISE_ALTITUDE => {
            f[0] = cls()?.unit_class().fields.mCruiseAltitude;
            0
        }
        EE_UNITS_UC_R_CATEGORY => cls()?.category() as i64,
        EE_UNITS_UC_R_HEIGHT | EE_UNITS_UC_HEIGHT_FIELD => {
            f[0] = u()?.height();
            0
        }
        EE_UNITS_UC_R_TILE_X_OF | EE_UNITS_UC_UNIT_TILE_X => o()?.tile_xy().0,
        EE_UNITS_UC_R_TILE_Y_OF | EE_UNITS_UC_UNIT_TILE_Y => o()?.tile_xy().1,
        EE_UNITS_UC_R_HAS_TILE_NODE => i64::from(o()?.has_tile_node()),
        EE_UNITS_UC_R_TABLE_GET | EE_UNITS_UC_CLASS_AT => {
            ClassView::by_index(t, b as usize).map_or(0, |k| k.handle() as i64)
        }
        EE_UNITS_UC_R_CLASS_COUNT | EE_UNITS_UC_CLASS_COUNT => ClassView::count(t) as u32 as i64,
        EE_UNITS_UC_R_UNIT_REMOVED => with_class_mut(&cls()?, |p| {
            p.mNumUnits -= 1;
            long(p.mNumUnits)
        }),
        EE_UNITS_UC_NUM_UNITS_INC => {
            with_class_mut(&cls()?, |p| p.mNumUnits += 1);
            0
        }
        EE_UNITS_UC_R_ACTIVE_GROUP => u()?.active_group_handle() as i64,
        EE_UNITS_UC_R_STATS_INVERSE_VELOCITY => {
            f[0] = u()?.stats()?.upgrade().fields.mInverseMaxVelocity;
            0
        }
        EE_UNITS_UC_R_GROUP_INVERSE_VELOCITY => {
            // `EEActiveGroup::GetInverseMaxVelocity(unit)`: the group's when it moves together, else the unit's
            // stats' (units round 20: was EEGroup.cpp's)
            let g = crate::units::group_obj::active_group_fields(a);
            f[0] = if g.mMovesTogether { g.mInverseSpeed } else { u()?.stats()?.upgrade().fields.mInverseMaxVelocity };
            0
        }
        EE_UNITS_UC_R_CAMOUFLAGE_TIMER => ulong(u()?.complex_fields().mCamouflageTimer),
        EE_UNITS_UC_R_TERRAIN_OF | EE_UNITS_UC_TILE_TERRAIN => x.ot()?.terrain_type(),
        EE_UNITS_UC_CLASS_DOMAINS => i64::from(oc()?.unit_class().fields.mDomains),
        EE_UNITS_UC_TILE_SIZE => cls()?.tile_size(),
        EE_UNITS_UC_ACTIVE_GOAL => o()?.active_goal_handle() as i64,
        EE_UNITS_UC_GOAL_STATE => o()?.goal_handle() as i64,
        EE_UNITS_UC_CREATION_SOUND => o()?.stats()?.links().mCreationSound.raw() as i64,
        EE_UNITS_UC_PRODUCER_TILE_X | EE_UNITS_UC_TILE_X => u()?.tile_xy().0,
        EE_UNITS_UC_PRODUCER_TILE_Y => u()?.tile_xy().1,
        // UpdateBuilding's
        EE_UNITS_UC_DISABLED => i64::from(u()?.complex_fields().mIsDisabled),
        EE_UNITS_UC_HIT_POINTS | EE_UNITS_UC_GET_HIT_POINTS => u()?.hit_points(),
        EE_UNITS_UC_PRODUCTION_TIME => long(u()?.complex_fields().mProductionTime),
        EE_UNITS_UC_TICK_MS => world()?.tick_ms(),
        EE_UNITS_UC_COMMAND_KIND | EE_UNITS_UC_COMMAND_TYPE => i64::from(u()?.command_type()),
        // UpdateAnimal's
        EE_UNITS_UC_FRAME => u()?.model_frame() as i64,
        EE_UNITS_UC_HAS_PHYSICS_MODEL => i64::from(!cls()?.links().mPhysicsModel.is_null()),
        // RefreshSound's
        EE_UNITS_UC_HAS_SOUND => i64::from(u()?.complex_fields().mSound.is_some()),
        EE_UNITS_UC_TICKS_DONE => ulong(physics_saved(&world()?)?.mNumTicksDone),
        EE_UNITS_UC_UNIT_ID => i64::from(u()?.id()),
        // CreateDeathUnit's
        EE_UNITS_UC_DEATH_SPAWN_CLASS => {
            crate::world::unit_class::class_id_to_handle(cls()?.links().mDeathSpawnClass) as i64
        }
        EE_UNITS_UC_LOCATION => {
            let p = o()?.location();
            f[..3].copy_from_slice(&p);
            0
        }
        // the creations', launches' and deaths'
        EE_UNITS_UC_IS_COMPLEX => long(cls()?.unit_class().fields.mIsComplex),
        EE_UNITS_UC_PITCHES => i64::from(cls()?.unit_class().fields.mPitchesWithTerrain),
        EE_UNITS_UC_ROLLS => i64::from(cls()?.unit_class().fields.mRollsWithTerrain),
        EE_UNITS_UC_WORLD_MAP => world()?.map().map_or(0, |m| m.handle() as i64),
        EE_UNITS_UC_PLAYER_AT => world()?.player(b as usize).map_or(0, |p| p.handle() as i64),
        EE_UNITS_UC_ATTACHED_EFFECT => cls()?.links().mAttachedEffect.raw() as i64,
        EE_UNITS_UC_CLASS_TILE_SIZE => oc()?.tile_size(),
        EE_UNITS_UC_PLAYER_ID => i64::from(x.op()?.id()),
        EE_UNITS_UC_REMAINS_CLASS => crate::world::unit_class::class_id_to_handle(cls()?.links().mRemainsClass) as i64,
        EE_UNITS_UC_PROJECTILE_CLASS => cls()?.projectile_class_handle() as i64,
        EE_UNITS_UC_CREATION_EFFECT => cls()?.links().mCreationEffect.raw() as i64,
        EE_UNITS_UC_VELOCITY_FIELD | EE_UNITS_UC_GET_VELOCITY => {
            f[0] = u()?.complex_fields().mVelocity;
            0
        }
        EE_UNITS_UC_SPECIAL_ATTACK => i64::from(u()?.complex_fields().mIsSpecialAttack),
        EE_UNITS_UC_HAS_SPECIAL_ATTACK => i64::from(cls()?.unit_class().fields.mHasSpecialAttack),
        EE_UNITS_UC_WEAPON_TAG => ulong(u()?.complex_fields().mWeaponTagPoint),
        EE_UNITS_UC_STATS_SCALE | EE_UNITS_UC_STATS_SCALE_FIELD => {
            f[0] = u()?.stats()?.scale();
            0
        }
        EE_UNITS_UC_TURRET_ANGLE => {
            f[0] = u()?.complex_fields().mTurretAngles[b as usize];
            0
        }
        EE_UNITS_UC_DEATH_CLASS => crate::world::unit_class::class_id_to_handle(cls()?.links().mDeathClass) as i64,
        EE_UNITS_UC_DEATH_EFFECT => cls()?.links().mDeathEffect.raw() as i64,
        EE_UNITS_UC_DEATH_SOUND => u()?.stats()?.links().mDeathSound.raw() as i64,
        EE_UNITS_UC_GOAL_STATE_SELF => u()?.goal_handle() as i64,
        // the per-tick bodies'
        EE_UNITS_UC_ANIMATION => ulong(u()?.complex_fields().mAnimation),
        EE_UNITS_UC_PAUSED => i64::from(u()?.complex_fields().mIsAnimationPaused),
        EE_UNITS_UC_CAN_FIRE_OVER_WALLS => i64::from(u()?.stats()?.upgrade().fields.mCanFireOverWalls),
        EE_UNITS_UC_ANIMATION_TIME => ulong(u()?.complex_fields().mAnimationTime),
        EE_UNITS_UC_MAX_VELOCITY => {
            f[0] = cls()?.unit_class().fields.mMaxVelocity;
            0
        }
        EE_UNITS_UC_MAX_ANGULAR_VELOCITY => {
            f[0] = cls()?.unit_class().fields.mMaxAngularVelocity;
            0
        }
        EE_UNITS_UC_SOUND_INSTANCE => crate::ids::SoundInstanceHandle::opt_raw(u()?.complex_fields().mSound) as i64,
        EE_UNITS_UC_IS_HORSE => i64::from(cls()?.unit_class().fields.mIsHorse),
        EE_UNITS_UC_TURRET_RATE => {
            f[0] = u()?.stats()?.upgrade().fields.mTurretMaxAngularVelocity;
            0
        }
        EE_UNITS_UC_TICK_SECONDS => {
            f[0] = physics_saved(&world()?)?.mTickSeconds;
            0
        }
        EE_UNITS_UC_TRAIL_TIMER => long(u()?.complex_fields().mTrailEffectTimer),
        EE_UNITS_UC_WAKE_TIMER => long(u()?.complex_fields().mWakeTimer),
        EE_UNITS_UC_HEALING_POINTS => long(u()?.stats()?.upgrade().fields.mHealingPoints),
        EE_UNITS_UC_CARGO_COUNT => u()?.cargo_len() as u32 as i64,
        EE_UNITS_UC_WORLD_IN_CINEMATIC => i64::from(world()?.in_cinematic()),
        EE_UNITS_UC_UNIT_REGIONS => world()?.map()?.unit_regions() as usize as i64,
        EE_UNITS_UC_TILE_HEIGHT_OF => {
            f[0] = x.ot()?.height();
            0
        }
        // the media and lifetime bodies'
        EE_UNITS_UC_ACKNOWLEDGE_SOUND => cls()?.links().mAcknowledgeSounds[b as usize].raw() as i64,
        EE_UNITS_UC_SELECTION_SOUND => cls()?.links().mSelectionSounds[b as usize].raw() as i64,
        EE_UNITS_UC_CLASS_DEATH_SOUND => cls()?.links().mDeathSound.raw() as i64,
        EE_UNITS_UC_CLASS_CREATION_SOUND => cls()?.links().mCreationSound.raw() as i64,
        EE_UNITS_UC_CLASS_MODEL => cls()?.links().mModel.raw() as i64,
        EE_UNITS_UC_CLASS_BUTTON => cls()?.links().mButton.raw() as i64,
        EE_UNITS_UC_COMMAND => ulong(cls()?.unit_class().fields.mCommands[b as usize]),
        EE_UNITS_UC_RELATED_CLASS => {
            crate::world::unit_class::class_id_to_handle(cls()?.links().related_class(b as usize)) as i64
        }
        EE_UNITS_UC_CLASS_TYPE_FIELD => oc()?.unit_type() as i64,
        EE_UNITS_UC_EFFECT_AT => cls()?.effect_handle(b as usize) as i64,
        EE_UNITS_UC_CLEAR_AI_SCRIPT => {
            with_links_mut(&cls()?, |l| l.mAIScript = crate::world::unit_class_fields::AiScriptHandle::NONE);
            0
        }
        // the constructor's tables (the unit is the class's db row; a negative index is past the end: NULL)
        EE_UNITS_UC_SET_IMPROVEMENTS => {
            let index = db_i32(unit, core::mem::offset_of!(DbUnitClass, mUpgradeTableIndex))? as usize;
            let p = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::Upgrades, index);
            with_links_mut(&cls()?, |l| {
                l.mImprovements = crate::world::unit_class_fields::UpgradeDataHandle::from_ptr(p.cast())
            });
            0
        }
        EE_UNITS_UC_SET_CLASS_BEHAVIOR => {
            let index = db_i32(unit, core::mem::offset_of!(DbUnitClass, mBehavior))? as usize;
            let id = crate::world::unit_fields::behavior_id_from_index(index);
            with_links_mut(&cls()?, |l| l.mBehavior = id);
            0
        }
        EE_UNITS_UC_RIPPLE_TIME1 | EE_UNITS_UC_RIPPLE_TIME2 => {
            let r = effect_fields(cls()?.links().mRippleEffect.raw() as u64);
            if op == EE_UNITS_UC_RIPPLE_TIME1 {
                ulong(r.mTime1)
            } else {
                long(r.mTime2)
            }
        }
        EE_UNITS_UC_CLEAR_RELATED => {
            with_links_mut(&cls()?, |l| *l.related_slot(b as usize) = None);
            0
        }
        _ => return None,
    })
}
