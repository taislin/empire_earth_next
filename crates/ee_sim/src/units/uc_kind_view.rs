//! The kinds' hosts' plain statements over the world views (the units' lane, round 13): each `EE_UNITS_UCA_*`,
//! `_UCB_*`, `_UCG_*`, `_UCK_*`, `_UCP_*`, `_UCS_*` and `_UCX_*` statement that reads or stores one member of a
//! Rust record or layout entry, answered here before the kind's C++ host (EEUnitClassAir.cpp, Buildings, Ground,
//! Kinds, People, Shots, Transports) is asked; their cases left those switches. The kinds' operation values
//! overlap each other, so each kind has its own match, asked only by its own host ([`uc_view`]'s `kind`).
//!
//! As uc_view.rs: `class` the class, `unit` its unit, `a` an object (a unit, a class, a player, a goal, a tile or a
//! tile node), the C++ returns' conversions.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::rec::{unit_view, with_unit, with_unit_mut};
use crate::units::uc_view::{air_traffic, effect_detailed, long, physics_generate, physics_saved, ulong, Ctx, Kind};
use crate::world::view::UnitView;

use crate::units::uc_anim::*;
use crate::units::uc_create::*;
use crate::units::uc_rest::*;
use crate::units::uca_air::*;
use crate::units::ucb_gate::*;
use crate::units::ucb_release::*;
use crate::units::ucg_ground::*;
use crate::units::ucg_sea::*;
use crate::units::uck_dispatch::*;
use crate::units::uck_kinds::*;
use crate::units::ucp_people::*;
use crate::units::ucs_impact::*;
use crate::units::ucs_shots::*;
use crate::units::ucx_transports::*;

/// The kind `kind`'s statement `op` when it is a plain one.
pub(crate) fn kind_view(kind: Kind, x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    match kind {
        Kind::Class => None,
        Kind::Air => air(x, op, f).or_else(|| crate::units::uca_view::air_view(x, op, b, c, f)),
        Kind::Buildings => buildings(x, op, b, f).or_else(|| crate::units::ucb_view::buildings_view(x, op, b, c)),
        Kind::Ground => ground(x, op, b, c, f),
        Kind::Kinds => kinds(x, op, b).or_else(|| kinds_call(x, op, b, c, f)),
        Kind::People => people(x, op, f).or_else(|| crate::units::ucp_view::people_view(x, op, b, c, f)),
        Kind::Shots => shots(x, op, b, c, f),
        Kind::Transports => transports(x, op, f).or_else(|| crate::units::ucx_view::transports_view(x, op, b, c, f)),
    }
}

/// `kUnitCategoryBomb`, `kUnitTypeCpMissileBase`, `kUnitTypeMissileBase` (rust/sim/unit_ids.h)
const SHOTS_CATEGORY_BOMB: u64 = 11;
const SHOTS_TYPE_CP_MISSILE_BASE: u64 = 749;
const SHOTS_TYPE_MISSILE_BASE: u64 = 67;

/// A goal's `mKind` (an `unsigned char`).
fn goal_kind(goal: u64) -> Option<i64> {
    if goal == 0 {
        return None;
    }
    // SAFETY: a live goal's kind byte
    Some(i64::from(crate::units::goal_obj::goal_kind_at(goal as usize)))
}

/// `GE3DPoint(f[0], f[1], f[2])`.
fn point(f: &[f32; 4]) -> ee_base::math::types::Ge3DPoint {
    ee_base::math::types::Ge3DPoint { x: f[0], y: f[1], z: f[2] }
}

/// `GEOrientation(f[0], f[1], f[2])`.
pub(crate) fn orientation(f: &[f32; 4]) -> ee_base::math::types::GeOrientation {
    ee_base::math::types::GeOrientation { yaw: f[0], pitch: f[1], roll: f[2] }
}

/// `unit->mInitialContactLocation = (f[0], f[1], f[2])`.
fn set_contact(u: &UnitView<'_>, f: &[f32; 4]) {
    with_unit_mut(u.handle(), |unit| {
        unit.complex.mInitialContactLocation = point(f);
    });
}

/// `unit->mPlayer->mComputerPlayer`./// `kUnitTypeCatalina`, `kUnitTypeDock`, `kUnitTypeNavyYard` (rust/sim/unit_ids.h)
const KINDS_TYPE_CATALINA: u64 = 731;
const KINDS_TYPE_DOCK: u64 = 36;
const KINDS_TYPE_NAVY_YARD: u64 = 65;

/// The kinds' `UpdateEffects` tests: `class->mRippleEffect != NULL` (body 2 also the unit's class a Catalina, body 4
/// the class a dock's or navy yard's) and the unit's hit points `!= 0` (bodies 2, 3, 4) or `> 0` (body 5) and the
/// effect's detail level within `gEffectDetail`; the trail's: hit points `> 0`, `mTrailEffect`, a moving unit and
/// its detail level.
fn effects_due(x: &Ctx<'_>, op: i32) -> Option<bool> {
    let (cls, u) = (x.cls()?, x.u()?);
    let links = cls.links();
    let hp = u.hit_points();
    if op == EE_UNITS_UCK_TRAIL_DUE {
        let trail = links.mTrailEffect;
        let velocity: f32 = u.complex_fields().mVelocity;
        return Some(hp > 0 && !trail.is_null() && velocity != 0.0 && effect_detailed(trail.raw() as u64));
    }
    let ripple = links.mRippleEffect;
    let due = match op {
        EE_UNITS_UCK_RIPPLES_DUE => !ripple.is_null() && u.class()?.unit_type() == KINDS_TYPE_CATALINA && hp != 0,
        EE_UNITS_UCK_RIPPLES_DUE_4 => {
            (cls.unit_type() == KINDS_TYPE_DOCK || cls.unit_type() == KINDS_TYPE_NAVY_YARD)
                && !ripple.is_null()
                && hp != 0
        }
        EE_UNITS_UCK_RIPPLES_DUE_5 => !ripple.is_null() && hp > 0,
        _ => !ripple.is_null() && hp != 0,
    };
    Some(due && effect_detailed(ripple.raw() as u64))
}

fn computer_player(x: &Ctx<'_>) -> Option<i64> {
    Some(x.u()?.player()?.computer_player_handle() as i64)
}

fn air(x: &Ctx<'_>, op: i32, f: &mut [f32; 4]) -> Option<i64> {
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
        EE_UNITS_UCA_LOCATION => {
            f[..3].copy_from_slice(&u()?.location());
            0
        }
        EE_UNITS_UCA_GOAL_STATE => u()?.goal_handle() as i64,
        EE_UNITS_UCA_AIR_TRAFFIC_TYPE => long(u()?.class()?.unit_class().fields.mAirTrafficType),
        EE_UNITS_UCA_COMPLEX_OF => o()?.complex_unit_handle() as i64,
        EE_UNITS_UCA_TILE_SIZE_OF => o()?.class()?.tile_size(),
        EE_UNITS_UCA_TILE_X_OF => o()?.tile_xy().0,
        EE_UNITS_UCA_TILE_Y_OF => o()?.tile_xy().1,
        EE_UNITS_UCA_ATC => air_traffic(&u()?)? as i64,
        EE_UNITS_UCA_HOME_BASE => u()?.home_base_handle() as i64,
        EE_UNITS_UCA_CONTAINER => u()?.container_handle() as i64,
        EE_UNITS_UCA_PARATROOPER_BOMBER => i64::from(x.cls()?.unit_class().fields.mIsParatrooperBomber),
        EE_UNITS_UCA_HEIGHT => {
            f[0] = u()?.height();
            0
        }
        EE_UNITS_UCA_SET_HEIGHT_FIELD => {
            with_unit_mut(x.unit, |u| u.complex.mHeight = f[0])?;
            0
        }
        // units round 17 (fork A): the math members are the record's
        EE_UNITS_UCA_SET_CONTACT => {
            let p = point(f);
            with_unit_mut(x.unit, |u| {
                if u.complex.mInitialContactLocation != p {
                    u.complex.mInitialContactLocation = p;
                }
            })?;
            0
        }
        EE_UNITS_UCA_CONTACT_DIFFERS => {
            i64::from(with_unit(x.unit, |u| u.complex.mInitialContactLocation)? != point(f))
        }
        EE_UNITS_UCA_ANGULAR_VELOCITY => {
            let v = with_unit(x.unit, |u| u.complex.mAngularVelocity)?;
            f[..3].copy_from_slice(&[v.yaw, v.pitch, v.roll]);
            0
        }
        EE_UNITS_UCA_SET_ANGULAR_VELOCITY => {
            with_unit_mut(x.unit, |u| u.complex.mAngularVelocity = orientation(f))?;
            0
        }
        EE_UNITS_UCA_SET_ORIENTATION => {
            with_unit_mut(x.unit, |u| u.complex.mOrientation = orientation(f))?;
            0
        }
        EE_UNITS_UCA_SET_CONTACT_FIELD => {
            set_contact(&u()?, f);
            0
        }
        EE_UNITS_UCA_CONTACT_HEADING => {
            f[0] = u()?.complex_fields().mInitialContactHeading;
            0
        }
        EE_UNITS_UCA_SET_CONTACT_HEADING => {
            with_unit_mut(x.unit, |u| u.complex.mInitialContactHeading = f[0])?;
            0
        }
        EE_UNITS_UCA_GOAL_KIND => goal_kind(x.a)?,
        EE_UNITS_UCA_VELOCITY_OF => {
            f[0] = o()?.complex_fields().mVelocity;
            0
        }
        EE_UNITS_UCA_GRAVITY => {
            let p = x.class_of(x.cls()?.projectile_class_handle())?;
            f[0] = p.unit_class().fields.mAcceleration;
            0
        }
        EE_UNITS_UCA_AMMUNITION => ulong(u()?.complex_fields().mAmmunition),
        EE_UNITS_UCA_PLAYER_ID => i64::from(u()?.player()?.id()),
        EE_UNITS_UCA_CARGO_COUNT => u()?.cargo_len() as u32 as i64,
        EE_UNITS_UCA_CAPACITY => long(u()?.class()?.unit_class().fields.mTransportCapacity),
        EE_UNITS_UCA_CRUISE_FIELD => {
            f[0] = x.cls()?.unit_class().fields.mCruiseAltitude;
            0
        }
        EE_UNITS_UCA_OPACITY_OF => {
            f[0] = o()?.complex_fields().mOpacity;
            0
        }
        EE_UNITS_UCA_SET_OPACITY_OF => {
            with_unit_mut(x.a, |u| u.complex.mOpacity = f[0])?;
            0
        }
        EE_UNITS_UCA_NEXT_PART_OF => o()?.next_part_handle() as i64,
        EE_UNITS_UCA_HOME_TILE_X => unit_view(x.t, u()?.home_base_handle())?.tile_xy().0,
        EE_UNITS_UCA_HOME_TILE_Y => unit_view(x.t, u()?.home_base_handle())?.tile_xy().1,
        _ => return None,
    })
}

fn buildings(x: &Ctx<'_>, op: i32, b: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (u, o, cls, oc) = (|| x.u(), || x.o(), || x.cls(), || x.oc());
    Some(match op {
        EE_UNITS_UCB_UNIT_CLASS_OF => o()?.class().map_or(0, |k| k.handle() as i64),
        EE_UNITS_UCB_CLASS_IS_WALL => i64::from(oc()?.wall()),
        EE_UNITS_UCB_CLASS_TYPE => long(oc()?.unit_type() as u32 as i32),
        EE_UNITS_UCB_PLAYER_AT => x.world()?.player(b as usize).map_or(0, |p| p.handle() as i64),
        EE_UNITS_UCB_HIT_RATIO => {
            let o = o()?;
            f[0] = o.hit_points() as i32 as f32 / o.stats()?.max_hit_points() as i32 as f32;
            0
        }
        EE_UNITS_UCB_PLAYER_ID | EE_UNITS_UCB_PLAYER_ID_FIELD => i64::from(x.op()?.id()),
        EE_UNITS_UCB_COMMAND_TYPE_OF => i64::from(o()?.complex_unit()?.command_type()),
        EE_UNITS_UCB_GATE_DIRECTION_OF => ulong(o()?.complex_unit()?.complex_fields().mGateDirection),
        EE_UNITS_UCB_UNIT_PLAYER_ID => i64::from(o()?.player()?.id()),
        EE_UNITS_UCB_COMPLEX_OF | EE_UNITS_UCB_COMPLEX_FIELD | EE_UNITS_UCB_COMPLEX_FIELD_OF => {
            o()?.complex_unit_handle() as i64
        }
        EE_UNITS_UCB_BUILT_ALIVE => {
            let o = o()?;
            i64::from(o.complex_unit()?.is_built() && o.hit_points() > 0)
        }
        EE_UNITS_UCB_IS_TINTED => i64::from(o()?.complex_fields().mIsTinted),
        EE_UNITS_UCB_TILE_NODES | EE_UNITS_UCB_TILE_UNITS => {
            crate::units::rec::with_tile_mut(x.a, |tl| crate::world::map::tile_cursor::first(tl) as i64).unwrap_or(0)
        }
        EE_UNITS_UCB_GATE_NODE_UNIT | EE_UNITS_UCB_NODE_UNIT => crate::world::map::tile_cursor::unit(x.a) as i64,
        EE_UNITS_UCB_GATE_NODE_NEXT | EE_UNITS_UCB_NODE_NEXT => crate::world::map::tile_cursor::next(x.a) as i64,
        EE_UNITS_UCB_TINTED_WALL => {
            let o = o()?;
            i64::from(
                o.class()?.wall()
                    && o.hit_points() > 0
                    && o.has_tile_node()
                    && o.complex_unit()?.complex_fields().mIsTinted,
            )
        }
        EE_UNITS_UCB_UNIT_TILE_X => o()?.tile_xy().0,
        EE_UNITS_UCB_UNIT_TILE_Y => o()?.tile_xy().1,
        EE_UNITS_UCB_PREVIOUS_PART | EE_UNITS_UCB_PREVIOUS_PART_OF => o()?.previous_part_handle() as i64,
        EE_UNITS_UCB_NEXT_PART_OF => o()?.next_part_handle() as i64,
        EE_UNITS_UCB_COLLISION_STATE => i64::from(u()?.complex_fields().mCollisionState),
        EE_UNITS_UCB_SELF_TILE_X | EE_UNITS_UCB_TILE_X_FIELD => u()?.tile_xy().0,
        EE_UNITS_UCB_SELF_TILE_Y => u()?.tile_xy().1,
        EE_UNITS_UCB_CHAIN_HEAD => {
            let u = u()?;
            i64::from(u.previous_part_handle() == 0 && u.next_part_handle() != 0)
        }
        EE_UNITS_UCB_CARGO_SIZE => u()?.cargo_len() as i64,
        EE_UNITS_UCB_CARGO_INDEX => u()?.cargo_handle(b as usize) as i64,
        EE_UNITS_UCB_HIT_POINTS_OF | EE_UNITS_UCB_HIT_POINTS_FIELD_OF | EE_UNITS_UCB_UNIT_HIT_POINTS => {
            o()?.hit_points()
        }
        EE_UNITS_UCB_MAX_HIT_POINTS_OF | EE_UNITS_UCB_MAX_HIT_POINTS_FIELD_OF => o()?.stats()?.max_hit_points(),
        EE_UNITS_UCB_GOAL_STATE_OF | EE_UNITS_UCB_GOAL_OF => o()?.goal_handle() as i64,
        EE_UNITS_UCB_UNIT_ID_OF => i64::from(o()?.id()),
        EE_UNITS_UCB_DETACHED => i64::from(o()?.complex_fields().mIsDetachedFromAI),
        EE_UNITS_UCB_COMPUTER_PLAYER => computer_player(x)?,
        EE_UNITS_UCB_EXITING_ID => long(u()?.complex_fields().mExitingUnitID),
        EE_UNITS_UCB_AIR_TRAFFIC_SELF => long(u()?.class()?.unit_class().fields.mAirTrafficType),
        EE_UNITS_UCB_TILE_SIZE_FIELD => cls()?.tile_size(),
        EE_UNITS_UCB_FACING => u()?.facing() as i64,
        EE_UNITS_UCB_CATEGORY_SELF => u()?.class()?.category() as i64,
        EE_UNITS_UCB_UNIT_TYPE_SELF => u()?.class()?.unit_type() as i64,
        EE_UNITS_UCB_CATEGORY_OF => o()?.class()?.category() as i64,
        EE_UNITS_UCB_FAMILY_OF => o()?.class()?.family() as i64,
        EE_UNITS_UCB_PARATROOPER_OF => i64::from(o()?.class()?.unit_class().fields.mIsParatrooperBomber),
        EE_UNITS_UCB_UNIT_TYPE_OF => o()?.class()?.unit_type() as i64,
        EE_UNITS_UCB_RESOURCE_TYPE => u()?.resource_type() as i64,
        EE_UNITS_UCB_DISABLED => i64::from(u()?.complex_fields().mIsDisabled),
        EE_UNITS_UCB_PHYSICS_ACTION => ulong(u()?.complex_fields().mCurrentPhysicsAction),
        EE_UNITS_UCB_IS_MEDIC => i64::from(cls()?.unit_class().fields.mIsMedic),
        EE_UNITS_UCB_REGENERATION => long(u()?.stats()?.upgrade().fields.mRegeneration),
        EE_UNITS_UCB_CONVERSION_START => ulong(u()?.complex_fields().mConversionStartTime),
        EE_UNITS_UCB_CLEAR_CONVERSION_START => {
            with_unit_mut(x.unit, |u| u.complex.mConversionStartTime = 0)?;
            0
        }
        EE_UNITS_UCB_CRUISE_ALTITUDE => {
            f[0] = cls()?.unit_class().fields.mCruiseAltitude;
            0
        }
        EE_UNITS_UCB_TILE_SIZE_OF => o()?.class()?.tile_size(),
        _ => return None,
    })
}

fn ground(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
        // `gPhysics->mRandom.Generate()`, `gPhysics->GetRandom(f[0], f[1])`
        EE_UNITS_UCG_RANDOM_GENERATE => {
            f[0] = physics_generate();
            0
        }
        EE_UNITS_UCG_RANDOM_RANGE => {
            f[0] = physics_generate() * (f[1] - f[0]) + f[0];
            0
        }
        EE_UNITS_UCG_TILE_X_OF => o()?.tile_xy().0,
        EE_UNITS_UCG_TILE_Y_OF => o()?.tile_xy().1,
        EE_UNITS_UCG_QUEUED_FOR_DELETE => i64::from(o()?.queued_for_delete()),
        EE_UNITS_UCG_RESOURCE_TYPE => o()?.resource_type() as i64,
        EE_UNITS_UCG_UNIT_TYPE => u()?.class()?.unit_type() as i64,
        EE_UNITS_UCG_CRUISE_ALTITUDE_OF => {
            f[0] = x.oc()?.unit_class().fields.mCruiseAltitude;
            0
        }
        EE_UNITS_UCG_COLLISION_STATE => i64::from(u()?.complex_fields().mCollisionState),
        EE_UNITS_UCG_COLLISION_RADIUS => {
            f[0] = u()?.complex_fields().mCollisionRadius;
            0
        }
        EE_UNITS_UCG_WHEEL_COUNT => ulong(u()?.complex_fields().mNumWheels),
        // `theSimple->SetResourceType(theClass->mResourceType)`, `SetResourceAmount(theClass->mResourceAmount)`
        EE_UNITS_UCG_SET_RESOURCE_TYPE => {
            let v: i32 = x.cls()?.unit_class().fields.mResourceType;
            with_unit_mut(x.a, |u| u.unit.mResourceType = v as u32)?;
            0
        }
        EE_UNITS_UCG_SET_RESOURCE_AMOUNT => {
            let v: i32 = x.cls()?.unit_class().fields.mResourceAmount;
            with_unit_mut(x.a, |u| u.unit.mResourceAmount = v)?;
            0
        }
        // `theUnit->SetPower(theUnit->mUnitClass->mPower)`
        EE_UNITS_UCG_SET_CLASS_POWER => {
            let v: i32 = u()?.class()?.unit_class().fields.mPower;
            with_unit_mut(x.unit, |u| u.complex.mPower = v)?;
            0
        }
        // `theOther->SetFlightTime((unsigned long)inB)` (a long member)
        EE_UNITS_UCG_SET_FLIGHT_TIME_OF => {
            with_unit_mut(x.a, |u| u.complex.mFlightTime = b as u32 as i32)?;
            0
        }
        // `gWorld.GetMap()->GetTile(inB, inC)`
        EE_UNITS_UCG_MAP_TILE => {
            x.world()?.map()?.tile(b as i32 as i64, c as i32 as i64).map_or(0, |t| t.handle() as i64)
        }
        // `theUnit->mWaypoints.size()`, `GetNextWaypointPoint(f)` (the Rust list behind the member)
        EE_UNITS_UCG_WAYPOINT_COUNT => crate::units::waypoints::with_list(x.unit, |l| l.len())? as i64,
        EE_UNITS_UCG_NEXT_WAYPOINT => {
            if let Some((point, _)) = crate::units::waypoints::with_list(x.unit, |l| l.path_start())? {
                f[..3].copy_from_slice(&point);
            }
            0
        }
        _ => return None,
    })
}

fn kinds(x: &Ctx<'_>, op: i32, b: i64) -> Option<i64> {
    Some(match op {
        // the ripples' and trail's tests (`UpdateEffects`): the effect, the unit's hit points, its detail level
        EE_UNITS_UCK_RIPPLES_DUE
        | EE_UNITS_UCK_RIPPLES_DUE_3
        | EE_UNITS_UCK_RIPPLES_DUE_4
        | EE_UNITS_UCK_RIPPLES_DUE_5
        | EE_UNITS_UCK_TRAIL_DUE => i64::from(effects_due(x, op)?),
        EE_UNITS_UCK_D_DOMAINS => i64::from(x.cls()?.unit_class().fields.mDomains),
        EE_UNITS_UCK_D_IS_FLARE => i64::from(x.cls()?.unit_class().fields.mIsFlare),
        EE_UNITS_UCK_D_UNIT_TYPE_OF => x.o()?.class()?.unit_type() as i64,
        // `EEUnitClassKinds(theClass)`, `EEClassBody(theClass, inB)` (the category's rows of kinds.rs, cls_dispatch.rs)
        EE_UNITS_UCK_KINDS => {
            let category = x.cls()?.category();
            if category < 256 {
                crate::units::kinds::EE_UNIT_CLASS_KINDS[category as usize] as i64
            } else {
                0
            }
        }
        EE_UNITS_UCK_BODY => {
            let category = x.cls()?.category();
            if category < 256 {
                i64::from(crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES[b as usize][category as usize])
            } else {
                0
            }
        }
        // `!theUnit->IsFoundation() || theUnit->mHitPoints <= 0 || theUnit->mCurrentPhysicsAction == 2`
        EE_UNITS_UCK_PRIEST_UPDATES => {
            let u = x.u()?;
            let cx = u.complex_fields();
            i64::from(!cx.mIsFoundation || u.hit_points() <= 0 || cx.mCurrentPhysicsAction == 2)
        }
        _ => return None,
    })
}

fn people(x: &Ctx<'_>, op: i32, f: &mut [f32; 4]) -> Option<i64> {
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
        EE_UNITS_UCP_WORK_TIMER => long(u()?.complex_fields().mWorkTimer),
        EE_UNITS_UCP_CURRENT_RESEARCH => long(u()?.complex_fields().mCurrentResearch),
        EE_UNITS_UCP_POWER => u()?.power(),
        EE_UNITS_UCP_ENEMY_STATE => {
            let other = o()?.player()?.id() as usize;
            u()?.player()?.enemy(other) as i64
        }
        EE_UNITS_UCP_RESISTANCE => {
            f[0] = o()?.stats()?.upgrade().fields.mConversionResistance;
            0
        }
        EE_UNITS_UCP_UNIT_CATEGORY => u()?.class()?.category() as i64,
        EE_UNITS_UCP_TYPE_OF => o()?.class()?.unit_type() as i64,
        EE_UNITS_UCP_CONVERSION_RATE => {
            f[0] = u()?.stats()?.upgrade().fields.mConversionRate;
            0
        }
        EE_UNITS_UCP_CONVERSION_FACTOR => {
            f[0] = o()?.player()?.player().fields.mConversionFactor;
            0
        }
        EE_UNITS_UCP_DISABLED_OF => i64::from(o()?.complex_unit()?.complex_fields().mIsDisabled),
        EE_UNITS_UCP_PLAYER_OF => o()?.player().map_or(0, |p| p.handle() as i64),
        EE_UNITS_UCP_STATS_OF => o()?.stats().map_or(0, |s| s.handle() as i64),
        EE_UNITS_UCP_CONVERSION_START => ulong(u()?.complex_fields().mConversionStartTime),
        EE_UNITS_UCP_CLEAR_CONVERSION_START => {
            with_unit_mut(x.unit, |u| u.complex.mConversionStartTime = 0)?;
            0
        }
        EE_UNITS_UCP_STATS_CREATION_SOUND => {
            let s = crate::units::rec::stats_view(x.t, x.a)?;
            s.links().mCreationSound.raw() as i64
        }
        EE_UNITS_UCP_CLASS_CATEGORY => x.cls()?.category() as i64,
        EE_UNITS_UCP_CLOAKED => ulong(u()?.complex_fields().mCloaked),
        EE_UNITS_UCP_CLEAR_CLOAKED => {
            with_unit_mut(x.unit, |u| u.complex.mCloaked = 0)?;
            0
        }
        EE_UNITS_UCP_TICK_TIME => {
            f[0] = physics_saved(&x.world()?)?.mTickTime;
            0
        }
        EE_UNITS_UCP_RANDOM => {
            f[0] = physics_generate();
            0
        }
        _ => return None,
    })
}

fn shots(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
        EE_UNITS_UCS_GOAL_STATE => u()?.goal_handle() as i64,
        EE_UNITS_UCS_IMPACT_FLIGHT_TIME | EE_UNITS_UCS_FLIGHT_TIME => long(u()?.complex_fields().mFlightTime),
        EE_UNITS_UCS_GOAL_KIND => goal_kind(x.a)?,
        EE_UNITS_UCS_IMPACT_TILE_X | EE_UNITS_UCS_TILE_X_OF => o()?.tile_xy().0,
        EE_UNITS_UCS_IMPACT_TILE_Y | EE_UNITS_UCS_TILE_Y_OF => o()?.tile_xy().1,
        EE_UNITS_UCS_IMPACT_TILE_SIZE | EE_UNITS_UCS_TILE_SIZE_OF => o()?.class()?.tile_size(),
        EE_UNITS_UCS_START_Z => {
            f[0] = with_unit(x.unit, |u| u.complex.mProjectileStart.z)?;
            0
        }
        EE_UNITS_UCS_SET_CONTACT_LOCATION => {
            set_contact(&u()?, f);
            0
        }
        EE_UNITS_UCS_UNIT_TYPE => u()?.class()?.unit_type() as i64,
        EE_UNITS_UCS_LAUNCH_PITCH => {
            let l = x.class_of(u()?.launcher_class_handle())?;
            f[0] = l.unit_class().fields.mLaunchPitch;
            0
        }
        EE_UNITS_UCS_FIRST_CARGO => u()?.cargo_handle(0) as i64,
        EE_UNITS_UCS_COMPLEX_FIELD => o()?.complex_unit_handle() as i64,
        EE_UNITS_UCS_TILE_OF => o()?.tile().map_or(0, |t| t.handle() as i64),
        EE_UNITS_UCS_PREVIOUS_PART => o()?.previous_part_handle() as i64,
        EE_UNITS_UCS_NEXT_PART => o()?.next_part_handle() as i64,
        EE_UNITS_UCS_SET_LIFETIME => {
            with_unit_mut(x.unit, |u| u.complex.mCloaked = 300000)?;
            0
        }
        // units round 14: the shots' host's other plain statements
        EE_UNITS_UCS_TRAIL_DETAILED => i64::from(effect_detailed(x.cls()?.links().mTrailEffect.raw() as u64)),
        EE_UNITS_UCS_RIPPLE_DETAILED => i64::from(effect_detailed(x.cls()?.links().mRippleEffect.raw() as u64)),
        EE_UNITS_UCS_IS_BOMB => i64::from(x.cls()?.category() == SHOTS_CATEGORY_BOMB),
        EE_UNITS_UCS_LOCATION => {
            let at = u()?.location();
            f[..3].copy_from_slice(&at);
            0
        }
        EE_UNITS_UCS_LAUNCHER_CP_BASE | EE_UNITS_UCS_LAUNCHER_MISSILE_BASE => {
            let l = x.class_of(u()?.launcher_class_handle())?;
            let ty =
                if op == EE_UNITS_UCS_LAUNCHER_CP_BASE { SHOTS_TYPE_CP_MISSILE_BASE } else { SHOTS_TYPE_MISSILE_BASE };
            i64::from(l.unit_type() == ty)
        }
        EE_UNITS_UCS_SET_LAUNCH_DELAY => {
            let l = x.class_of(u()?.launcher_class_handle())?;
            let delay: i32 = l.unit_class().fields.mMissileDelayTime;
            with_unit_mut(x.unit, |u| u.complex.mFlightTime = delay)?;
            0
        }
        EE_UNITS_UCS_SET_FLIGHT_TIME => {
            with_unit_mut(x.unit, |u| u.complex.mFlightTime = b as u32 as i32)?;
            0
        }
        EE_UNITS_UCS_TILE_HEIGHT => {
            f[0] = u()?.tile()?.height();
            0
        }
        EE_UNITS_UCS_TILE_PRESENT => i64::from(x.world()?.map()?.tile(b as i32 as i64, c as i32 as i64).is_some()),
        EE_UNITS_UCS_SAME_TILE => {
            let (tx, ty) = (ee_base::random::float_to_long(f[0]), ee_base::random::float_to_long(f[1]));
            let tile = x.world()?.map()?.tile(i64::from(tx), i64::from(ty)).map_or(0, |t| t.handle());
            i64::from(tile == u()?.tile().map_or(0, |t| t.handle()))
        }
        EE_UNITS_UCS_SHELL_HOLE => i64::from(!u()?.class()?.links().mShellHoleEffect.is_null()),
        EE_UNITS_UCS_HAS_TRAIL => i64::from(!x.cls()?.links().mTrailEffect.is_null()),
        EE_UNITS_UCS_HAS_RIPPLE => i64::from(!x.cls()?.links().mRippleEffect.is_null()),
        // `EEUnitCast<EEComplexUnit>(a)`
        EE_UNITS_UCS_COMPLEX_CAST => unit_view(x.t, x.a).filter(|v| v.is_complex()).map_or(0, |v| v.handle() as i64),
        _ => return None,
    })
}

fn transports(x: &Ctx<'_>, op: i32, f: &mut [f32; 4]) -> Option<i64> {
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
        EE_UNITS_UCX_DOMAINS_OF => i64::from(o()?.class()?.unit_class().fields.mDomains),
        EE_UNITS_UCX_MAX_VELOCITY_OF => {
            f[0] = o()?.stats()?.upgrade().fields.mMaxVelocity;
            0
        }
        EE_UNITS_UCX_TILE_SIZE_OF => o()?.class()?.tile_size(),
        EE_UNITS_UCX_RESOURCE_TYPE => o()?.resource_type() as i64,
        EE_UNITS_UCX_CARGO_COUNT_OF => o()?.cargo_len() as u32 as i64,
        EE_UNITS_UCX_TILE_X_OF => o()?.tile_xy().0,
        EE_UNITS_UCX_TILE_Y_OF => o()?.tile_xy().1,
        EE_UNITS_UCX_TYPE_OF => o()?.class()?.unit_type() as i64,
        EE_UNITS_UCX_POWER => u()?.power(),
        EE_UNITS_UCX_CRUISE_ALTITUDE => {
            f[0] = x.cls()?.unit_class().fields.mCruiseAltitude;
            0
        }
        EE_UNITS_UCX_TRANSPORT_CAPACITY => long(u()?.class()?.unit_class().fields.mTransportCapacity),
        _ => return None,
    })
}

/// `unit->mPlayer->mPopulationCount -=` (or `+=`) `a->mUnitClass->GetPopulationCost()`.
fn population(x: &Ctx<'_>, add: bool) -> Option<()> {
    let cost: i32 = x.o()?.class()?.unit_class().fields.mWeight;
    let player = x.u()?.player()?.handle();
    crate::units::rec::with_player_mut(player, |p| {
        if add {
            p.saved.mPopulationCount += cost;
        } else {
            p.saved.mPopulationCount -= cost;
        }
    })
}

/// The kinds' host's statements that were a call of an `EEUnitClass` member whose inline body is one call of a
/// Rust entry point (ee/EEUnit.h): the entry point called here with the arguments the member passed on (a `long`
/// truncated, a bool 0 or 1, the location's and the transformation's floats in place), and the population count
/// stores of `POPULATION_SUB` and `_ADD`.
fn kinds_call(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::cls_host::{
        ee_units_cls_condition, ee_units_cls_landing_has_arrived, ee_units_tr_naval_has_arrived,
    };
    use crate::units::cls_move_host::ee_units_mv_has_arrived;
    use crate::units::uc_create::game::call as uc_call;
    use crate::units::uc_rest::game::call as uc_rest_call;
    use crate::units::uca_air::game::call as uca_call;
    use crate::units::ucb_gate::game::ee_units_ucb_gate;
    use crate::units::ucb_release::game::ee_units_ucb_call;
    use crate::units::ucg_ground::game::ee_units_ucg_call;
    use crate::units::ucg_sea::{game::call as sea_call, SeaArg};
    use crate::units::ucp_people::game::ee_units_ucp_call;
    use crate::units::ucs_impact::game::ee_units_ucs_impact;
    use crate::units::ucs_shots::game::ee_units_ucs_call;
    use crate::units::ucx_transports::game::ee_units_ucx_call;
    use std::os::raw::c_void;
    use std::ptr::{null_mut, with_exposed_provenance, with_exposed_provenance_mut};
    let (class, unit, a) = (x.class, x.unit, x.a);
    let p = |h: u64| with_exposed_provenance_mut::<c_void>(h as usize);
    let (k, u, n) = (p(class), p(unit), null_mut::<c_void>());
    // `(long)inB`, `(long)inC`, `inC != 0`, `(long)(inC >> 1)` and `inC & 1`, as the members took them
    let (lb, lc, bc) = (b as i32 as i64, c as i32 as i64, i64::from(c != 0));
    let (player, found) = ((c >> 1) as i32 as i64, c & 1);
    let m = with_exposed_provenance::<[[f32; 4]; 4]>(b as usize);
    let flag = |v: i64| i64::from(v != 0);
    // the Rust entry points the C++ members called, with the live class, unit and objects the body handed
    // over, as the members passed them on
    {
        match op {
            EE_UNITS_UCK_BOMB_UPDATE => {
                ee_units_ucs_call(EE_UNITS_UCS_DO_BOMB_UPDATE, (k as usize as u64, u as usize as u64), 0, None);
            }
            EE_UNITS_UCK_PRIEST_UPDATE => {
                ee_units_ucb_call(EE_UNITS_UCB_DO_PRIEST_UPDATE, [class, unit, 0], [0, 0], None);
            }
            EE_UNITS_UCK_CITIZEN_UPDATE => {
                ee_units_ucp_call(EE_UNITS_UCP_DO_UPDATE_CITIZEN, k, u, 0, 0);
            }
            EE_UNITS_UCK_UPDATE_RIPPLES => {
                uc_call(EE_UNITS_UC_DO_UPDATE_RIPPLES, [class, unit, 0], [0, 0], None, None);
            }
            EE_UNITS_UCK_UPDATE_TRAIL => {
                uc_call(EE_UNITS_UC_DO_UPDATE_TRAIL, [class, unit, 0], [0, 0], None, None);
            }
            EE_UNITS_UCK_PROJECTILE_EFFECTS => {
                ee_units_ucs_call(EE_UNITS_UCS_DO_PROJECTILE_EFFECTS, (k as usize as u64, u as usize as u64), 0, None);
            }
            EE_UNITS_UCK_CONDITION => return Some(i64::from(ee_units_cls_condition(class, unit, b as u32))),
            EE_UNITS_UCK_LANDING_ARRIVED => {
                return Some(i64::from(ee_units_cls_landing_has_arrived(class, unit, f[0], b != 0)))
            }
            EE_UNITS_UCK_SPACE_BUILDING_ARRIVED => {
                return Some(flag(ee_units_ucb_gate(
                    EE_UNITS_UCB_DO_SPACE_ARRIVED,
                    (k as usize as u64, u as usize as u64),
                    (0, 0, 0),
                    f[0],
                    None,
                )))
            }
            EE_UNITS_UCK_NAVAL_TRANSPORT_ARRIVED => return Some(i64::from(ee_units_tr_naval_has_arrived(unit, f[0]))),
            EE_UNITS_UCK_NAVAL_ARRIVED => {
                return Some(flag(ee_units_ucg_call(EE_UNITS_UCG_DO_NAVAL_ARRIVED, k, u, 0, f[0])))
            }
            EE_UNITS_UCK_SUBMERGED_ARRIVED => {
                let v = sea_call(EE_UNITS_UCG_DO_SUBMERGED_HAS_ARRIVED, [class, unit, 0], [0, 0], SeaArg::Float(f[0]));
                return Some(flag(v));
            }
            EE_UNITS_UCK_BASE_ARRIVED => return Some(i64::from(ee_units_mv_has_arrived(class, unit, f[0]) != 0)),
            EE_UNITS_UCK_FORTRESS_HAS_ROOM => {
                return Some(flag(ee_units_ucx_call(EE_UNITS_UCX_DO_FORTRESS_HAS_ROOM, k, u, a, 0, 0)))
            }
            EE_UNITS_UCK_NAVAL_SELECT => {
                return Some(flag(ee_units_ucb_call(
                    EE_UNITS_UCB_DO_NAVAL_SELECT_TO_RELEASE,
                    [class, unit, 0],
                    [0, 0],
                    None,
                )))
            }
            EE_UNITS_UCK_BUILDING_SELECT => {
                return Some(flag(ee_units_ucb_call(EE_UNITS_UCB_DO_SELECT_TO_RELEASE, [class, unit, 0], [0, 0], None)))
            }
            EE_UNITS_UCK_GATE_SURROUNDING => {
                ee_units_ucb_gate(
                    EE_UNITS_UCB_DO_GATE_SURROUNDING,
                    (k as usize as u64, u as usize as u64),
                    (a, lb, bc),
                    0.0,
                    None,
                );
            }
            EE_UNITS_UCK_BUILDING_SURROUNDING => {
                ee_units_ucb_call(EE_UNITS_UCB_DO_SURROUNDING_TILES, [class, unit, a], [lb, bc], None);
            }
            EE_UNITS_UCK_BASE_SURROUNDING => {
                uc_rest_call(EE_UNITS_UC_DO_R_BASE_SURROUNDING, (class, unit), (a, lb, bc));
            }
            EE_UNITS_UCK_D_BASE_ADD_TO_REGION => {
                uc_call(EE_UNITS_UC_DO_ADD_TO_REGION, [class, 0, a], [0, 0], None, None);
            }
            EE_UNITS_UCK_D_SPACE_TRANSPORT_ADD_TO_TILE => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_SPACE_ADD, k, n, a, 0, 0);
            }
            EE_UNITS_UCK_D_AMBIENT_ADD_TO_TILE => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_AMBIENT_ADD, k, n, a, 0.0);
            }
            EE_UNITS_UCK_D_RESOURCE_ADD_TO_TILE => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_RESOURCE_ADD, k, n, a, 0.0);
            }
            EE_UNITS_UCK_D_SUBMERGED_ADD_TO_TILE => {
                sea_call(EE_UNITS_UCG_DO_SUBMERGED_ADD_TO_TILE, [class, 0, a], [0, 0], SeaArg::None);
            }
            EE_UNITS_UCK_D_LAND_TRANSPORT_BADLY_HURT => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_BADLY_HURT, k, n, a, 0, 0);
            }
            EE_UNITS_UCK_D_LAND_CALL_PARATROOP_PLANE => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_CALL_PARATROOP_PLANE, k, u, 0, 0.0);
            }
            EE_UNITS_UCK_D_POPULATION_SUB | EE_UNITS_UCK_D_POPULATION_ADD => {
                population(x, op == EE_UNITS_UCK_D_POPULATION_ADD)?
            }
            EE_UNITS_UCK_BOARDING_LOCATION => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let at = *unsafe { crate::world::unit_arrays::ref_at::<[f32; 3]>(b as usize) };
                return Some(i64::from(crate::units::ucx_transports::game::ee_units_ucx_boarding(
                    [class, unit, a],
                    at,
                    c as u64,
                )));
            }
            EE_UNITS_UCK_D_BASE_SIMPLE_CREATED => {
                let max = x.o()?.stats()?.max_hit_points();
                crate::units::eu_body::game::ee_units_eu_body(
                    crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS,
                    p(a),
                    max,
                    0,
                    0,
                );
            }
            EE_UNITS_UCK_D_TORPEDO_GROUND_IMPACT => {
                return Some(i64::from(ee_units_ucs_impact(EE_UNITS_UCS_DO_TORPEDO_GROUND, k, u)))
            }
            EE_UNITS_UCK_D_MISSILE_GROUND_IMPACT => {
                return Some(i64::from(ee_units_ucs_impact(EE_UNITS_UCS_DO_MISSILE_GROUND, k, u)))
            }
            EE_UNITS_UCK_D_PROJECTILE_GROUND_IMPACT => {
                return Some(i64::from(ee_units_ucs_impact(EE_UNITS_UCS_DO_PROJECTILE_GROUND, k, u)))
            }
            EE_UNITS_UCK_D_MISSILE_WATER_IMPACT => {
                return Some(i64::from(ee_units_ucs_impact(EE_UNITS_UCS_DO_MISSILE_WATER, k, u)))
            }
            EE_UNITS_UCK_D_PROJECTILE_WATER_IMPACT => {
                return Some(i64::from(ee_units_ucs_impact(EE_UNITS_UCS_DO_PROJECTILE_WATER, k, u)))
            }
            // the creations (b the tile, x | y << 32; c the player * 2 + the foundation flag): the unit made
            EE_UNITS_UCK_D_MINING_CREATE_UNIT => {
                return Some(ee_units_ucb_call(
                    EE_UNITS_UCB_DO_MINING_CREATE_UNIT,
                    [class, 0, a],
                    [b, player * 2 + found],
                    None,
                ))
            }
            EE_UNITS_UCK_D_NAVAL_CITIZEN_CREATE_UNIT => {
                let w = EE_UNITS_UCG_DO_NAVAL_CITIZEN_CREATE_UNIT;
                return Some(sea_call(w, [class, 0, a], [b, player * 2 + found], SeaArg::None));
            }
            EE_UNITS_UCK_D_SPACE_BUILDING_CREATE_UNIT => {
                return Some(ee_units_ucb_call(
                    EE_UNITS_UCB_DO_SPACE_CREATE_UNIT,
                    [class, 0, a],
                    [b, player * 2 + found],
                    None,
                ))
            }
            EE_UNITS_UCK_D_BUILDING_CREATE_UNIT => {
                return Some(ee_units_ucb_call(
                    EE_UNITS_UCB_DO_CREATE_UNIT,
                    [class, 0, a],
                    [b, player * 2 + found],
                    None,
                ))
            }
            EE_UNITS_UCK_D_SUBMERGED_CREATE_UNIT => {
                let w = EE_UNITS_UCG_DO_SUBMERGED_CREATE_UNIT;
                return Some(sea_call(w, [class, 0, a], [b, player * 2 + found], SeaArg::None));
            }
            EE_UNITS_UCK_D_BASE_CREATE_UNIT => {
                let w = EE_UNITS_UC_DO_BASE_CREATE_UNIT;
                return Some(uc_call(w, [class, 0, a], [b, player * 2 + found], None, None));
            }
            // b the transformation
            EE_UNITS_UCK_D_MINING_CREATE_UNIT_AT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let mat =
                    (!m.is_null()).then(|| *unsafe { crate::world::unit_arrays::ref_at::<[[f32; 4]; 4]>(m as usize) });
                return Some(ee_units_ucb_call(
                    EE_UNITS_UCB_DO_MINING_CREATE_UNIT_AT,
                    [class, 0, a],
                    [player, found],
                    mat,
                ));
            }
            EE_UNITS_UCK_D_NAVAL_PRIEST_CREATE_UNIT_AT => {
                let w = EE_UNITS_UCG_DO_NAVAL_PRIEST_CREATE_UNIT_AT;
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let mat = unsafe { crate::world::unit_arrays::ref_at::<[[f32; 4]; 4]>(m as usize) };
                return Some(sea_call(w, [class, 0, a], [player * 2 + found, 0], SeaArg::Matrix(mat)));
            }
            EE_UNITS_UCK_D_SPACE_BUILDING_CREATE_UNIT_AT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let mat =
                    (!m.is_null()).then(|| *unsafe { crate::world::unit_arrays::ref_at::<[[f32; 4]; 4]>(m as usize) });
                return Some(ee_units_ucb_call(
                    EE_UNITS_UCB_DO_SPACE_CREATE_UNIT_AT,
                    [class, 0, a],
                    [player, found],
                    mat,
                ));
            }
            EE_UNITS_UCK_D_BUILDING_CREATE_UNIT_AT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let mat =
                    (!m.is_null()).then(|| *unsafe { crate::world::unit_arrays::ref_at::<[[f32; 4]; 4]>(m as usize) });
                return Some(ee_units_ucb_call(EE_UNITS_UCB_DO_CREATE_UNIT_AT, [class, 0, a], [player, found], mat));
            }
            EE_UNITS_UCK_D_SUBMERGED_CREATE_UNIT_AT => {
                let w = EE_UNITS_UCG_DO_SUBMERGED_CREATE_UNIT_AT;
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let mat = unsafe { crate::world::unit_arrays::ref_at::<[[f32; 4]; 4]>(m as usize) };
                return Some(sea_call(w, [class, 0, a], [player * 2 + found, 0], SeaArg::Matrix(mat)));
            }
            EE_UNITS_UCK_D_BASE_CREATE_UNIT_AT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let mat =
                    (!m.is_null()).then(|| *unsafe { crate::world::unit_arrays::ref_at::<[[f32; 4]; 4]>(m as usize) });
                return Some(uc_call(EE_UNITS_UC_DO_BASE_CREATE_UNIT_AT, [class, 0, a], [player, found], None, mat));
            }
            EE_UNITS_UCK_D_GATE_GATE_REPLACED => {
                ee_units_ucb_gate(EE_UNITS_UCB_DO_GATE_REPLACED, (k as usize as u64, a), (b as u64, 0, 0), 0.0, None);
            }
            EE_UNITS_UCK_D_BUILDING_GROUND_LOCATION => {
                let mut pt = [f[0], f[1], f[2]];
                sea_call(EE_UNITS_UCG_DO_BUILDING_GROUND_LOCATION, [class, 0, 0], [0, 0], SeaArg::PointMut(&mut pt));
                f[..3].copy_from_slice(&pt);
            }
            EE_UNITS_UCK_D_SUBMERGED_GROUND_LOCATION => {
                let mut pt = [f[0], f[1], f[2]];
                sea_call(EE_UNITS_UCG_DO_SUBMERGED_GROUND_LOCATION, [class, 0, 0], [0, 0], SeaArg::PointMut(&mut pt));
                f[..3].copy_from_slice(&pt);
            }
            EE_UNITS_UCK_D_BOMB_LAUNCH => {
                return Some(flag(ee_units_ucs_call(
                    EE_UNITS_UCS_DO_BOMB_LAUNCH,
                    (k as usize as u64, u as usize as u64),
                    0,
                    None,
                )))
            }
            EE_UNITS_UCK_D_MISSILE_LAUNCH => {
                return Some(flag(ee_units_ucs_call(
                    EE_UNITS_UCS_DO_MISSILE_LAUNCH,
                    (k as usize as u64, u as usize as u64),
                    0,
                    None,
                )))
            }
            EE_UNITS_UCK_D_PROJECTILE_LAUNCH => {
                let at = with_exposed_provenance::<[f32; 3]>(a as usize);
                return Some(flag(ee_units_ucs_call(
                    EE_UNITS_UCS_DO_PROJECTILE_LAUNCH,
                    (k as usize as u64, u as usize as u64),
                    0,
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    (!at.is_null()).then(|| unsafe { crate::world::unit_arrays::ref_at(at as usize) }),
                )));
            }
            // a the location, b and c the tile's x and y outputs
            EE_UNITS_UCK_D_NAVAL_CITIZEN_TO_TILE
            | EE_UNITS_UCK_D_SPACE_BUILDING_TO_TILE
            | EE_UNITS_UCK_D_AMBIENT_TO_TILE
            | EE_UNITS_UCK_D_SUBMERGED_TO_TILE => {
                let w = match op {
                    EE_UNITS_UCK_D_NAVAL_CITIZEN_TO_TILE => EE_UNITS_UCG_DO_NAVAL_CITIZEN_LOCATION_TO_TILE,
                    EE_UNITS_UCK_D_SPACE_BUILDING_TO_TILE => EE_UNITS_UCG_DO_SPACE_BUILDING_LOCATION_TO_TILE,
                    EE_UNITS_UCK_D_AMBIENT_TO_TILE => EE_UNITS_UCG_DO_AMBIENT_LOCATION_TO_TILE,
                    _ => EE_UNITS_UCG_DO_SUBMERGED_LOCATION_TO_TILE,
                };
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let point = *unsafe { crate::world::unit_arrays::ref_at::<[f32; 3]>(a as usize) };
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                let tx = unsafe { crate::world::unit_arrays::mut_at::<i32>(b as usize) };
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                let ty = unsafe { crate::world::unit_arrays::mut_at::<i32>(c as usize) };
                sea_call(w, [class, 0, 0], [0, 0], SeaArg::ToTile { point, x: tx, y: ty });
            }
            EE_UNITS_UCK_D_BASE_REMOVE_FROM_REGION => {
                uc_call(EE_UNITS_UC_DO_REMOVE_FROM_REGION, [class, 0, a], [0, 0], None, None);
            }
            EE_UNITS_UCK_D_SPACE_TRANSPORT_REMOVE => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_SPACE_REMOVE, k, n, a, 0, 0);
            }
            EE_UNITS_UCK_D_AMBIENT_REMOVE => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_AMBIENT_REMOVE, k, n, a, 0.0);
            }
            EE_UNITS_UCK_D_RESOURCE_SIMPLE_CREATED => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_RESOURCE_CREATED, k, n, a, 0.0);
            }
            EE_UNITS_UCK_D_AIR_ANIMAL_CREATED => {
                uca_call(EE_UNITS_UCA_DO_AIR_ANIMAL_CREATED, [class, unit], 0);
            }
            EE_UNITS_UCK_D_FORTRESS_CREATED => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_FORTRESS_CREATED, k, u, 0, 0, 0);
            }
            EE_UNITS_UCK_D_GATE_CREATED => {
                ee_units_ucb_gate(
                    EE_UNITS_UCB_DO_GATE_UNIT_CREATED,
                    (k as usize as u64, u as usize as u64),
                    (0, 0, 0),
                    0.0,
                    None,
                );
            }
            EE_UNITS_UCK_D_HELICOPTER_TRANSPORT_CREATED => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_HELICOPTER_CREATED, k, u, 0, 0, 0);
            }
            EE_UNITS_UCK_D_SPACE_BUILDING_CREATED => {
                ee_units_ucb_gate(
                    EE_UNITS_UCB_DO_SPACE_UNIT_CREATED,
                    (k as usize as u64, u as usize as u64),
                    (0, 0, 0),
                    0.0,
                    None,
                );
            }
            EE_UNITS_UCK_D_SPACE_TRANSPORT_CREATED => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_SPACE_CREATED, k, u, 0, 0, 0);
            }
            EE_UNITS_UCK_D_BUILDING_CREATED => {
                ee_units_ucb_call(EE_UNITS_UCB_DO_UNIT_CREATED, [class, unit, 0], [0, 0], None);
            }
            EE_UNITS_UCK_D_LAND_CREATED => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_LAND_CREATED, k, u, 0, 0.0);
            }
            EE_UNITS_UCK_D_LANDABLE_CREATED => {
                uca_call(EE_UNITS_UCA_DO_LANDABLE_CREATED, [class, unit], 0);
            }
            EE_UNITS_UCK_D_MISSILE_CREATED => {
                ee_units_ucs_call(EE_UNITS_UCS_DO_MISSILE_CREATED, (k as usize as u64, u as usize as u64), 0, None);
            }
            EE_UNITS_UCK_D_NAVAL_CREATED => {
                ee_units_ucg_call(EE_UNITS_UCG_DO_NAVAL_CREATED, k, u, 0, 0.0);
            }
            EE_UNITS_UCK_D_PROJECTILE_CREATED => {
                ee_units_ucs_call(EE_UNITS_UCS_DO_PROJECTILE_CREATED, (k as usize as u64, u as usize as u64), 0, None);
            }
            EE_UNITS_UCK_D_TRANSPORT_CREATED => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_TRANSPORT_CREATED, k, u, 0, 0, 0);
            }
            EE_UNITS_UCK_D_FORTRESS_UNLOAD_AT => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_FORTRESS_UNLOAD_AT, k, u, 0, lb, lc);
            }
            EE_UNITS_UCK_D_TRANSPORT_UNLOAD_AT => {
                ee_units_ucx_call(EE_UNITS_UCX_DO_UNLOAD_AT, k, u, 0, lb, lc);
            }
            _ => return None,
        }
    }
    Some(0)
}
