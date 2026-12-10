//! The people's host's statements answered over the world views (the units' lane, round 14): EEUnitClassPeople.cpp's
//! reads and stores of plain members (the goal queue, the timers, the conversion's handles, the can-convert reads),
//! its scratch values (the effect handle, the area conversion's units) kept here as this thread's cells, and the
//! statements whose callee is Rust. A statement that still calls C++ and fills the handle is passed on to
//! `ee_units_uc_host` with the cell's address in `c` (an operand the original left unused). Asked by
//! [`kind_view`](super::uc_kind_view::kind_view) for the people's kind after its plain reads.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::cell::{Cell, RefCell};

use crate::units::rec::with_unit_mut;
use crate::units::uc_body::game::uc_host;
use crate::units::uc_view::Ctx;
use crate::units::ucp_people::*;
use crate::world::unit_fields::EeUnitsEffectHandle;
use crate::world::view::{ClassView, UnitView};

thread_local! {
    /// the people's effect handle (the effect manager fills it; 0 when it makes none)
    static HANDLE: Cell<EeUnitsEffectHandle> = const { Cell::new(EeUnitsEffectHandle { mValue: 0 }) };
    /// the area conversion's units (`EEGetUnitsNear`'s)
    static UNITS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// `kWorldAreaConversionRadius` (rust/data/world_constants.h)
const WORLD_AREA_CONVERSION_RADIUS: u32 = 35;
/// `EEComplexUnit::IsProtected`'s disabled reasons
const DISABLED_PROTECTED: [u32; 2] = [0x1a, 0x1c];
/// `HasEffect(4)`: the shield
const EFFECT_SHIELD: i64 = 4;

fn host(x: &Ctx<'_>, op: i32, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
    uc_host(op, [x.class, x.unit, a], [b, c], f)
}

fn handle_cell() -> i64 {
    HANDLE.with(|h| h.as_ptr() as usize as i64)
}

/// A unit's player pointer (0: none), compared as the C++ compares `mPlayer`s.
fn player_of(u: &UnitView<'_>) -> u64 {
    u.player().map_or(0, |p| p.handle())
}

fn class_of<'t>(u: &UnitView<'t>) -> Option<ClassView<'t>> {
    u.class()
}

/// The people's statement `op` when it is one of these.
pub(crate) fn people_view(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let _ = c;
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
        // `theUnit->mGoalQueues[0].mGoals.size()` and its goal b's kind (an `unsigned char`)
        EE_UNITS_UCP_QUEUE0_LEN | EE_UNITS_UCP_QUEUE0_KIND => {
            let goals = crate::units::goals::with_queue(x.unit, 0, |q| q.goals.clone()).unwrap_or_default();
            if op == EE_UNITS_UCP_QUEUE0_LEN {
                goals.len() as i64
            } else {
                let goal = goals[b as usize];
                i64::from(crate::units::goal_obj::goal_kind_at(goal as usize))
            }
        }
        EE_UNITS_UCP_CLEAR_RESOURCE_AMOUNT => {
            with_unit_mut(x.unit, |u| u.unit.mResourceAmount = 0)?;
            0
        }
        EE_UNITS_UCP_SET_WORK_TIMER => {
            with_unit_mut(x.unit, |u| u.complex.mWorkTimer = b as i32)?;
            0
        }
        EE_UNITS_UCP_WORK_TIMER_INT => i64::from(u()?.complex_fields().mWorkTimer as i32),
        // the tech node a's record's `mMakesUnit`, `mKind`
        EE_UNITS_UCP_NODE_MAKES_UNIT | EE_UNITS_UCP_NODE_KIND => {
            let data = crate::units::rec::node_view(x.t, x.a)?.data()?;
            if op == EE_UNITS_UCP_NODE_MAKES_UNIT {
                i64::from(data.mMakesUnit)
            } else {
                data.mKind as i64
            }
        }
        // the effect handle: reset, filled by a C++ creation (its address in c), compared, kept
        EE_UNITS_UCP_RESET_HANDLE => {
            HANDLE.set(EeUnitsEffectHandle { mValue: 0 });
            0
        }
        EE_UNITS_UCP_REMOVAL_EFFECT => host(x, op, x.a, b, handle_cell(), f),
        EE_UNITS_UCP_CREATE_INDICATOR | EE_UNITS_UCP_CREATE_EFFECT => {
            use crate::world::effects::{effects, EffectPlace, EffectRequest};
            let (unit, id) = if op == EE_UNITS_UCP_CREATE_INDICATOR {
                (x.a, crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32)
            } else {
                (x.unit, b as i32 as u32)
            };
            let fx = effects().graphic_effect(id);
            let place = EffectPlace::Unit { unit, keeps_unit: false, tag_point: 0, goal_index: 0 };
            let created = effects().create(&EffectRequest { graphic_effect: fx, place });
            if !created.handle.is_none() {
                HANDLE.set(EeUnitsEffectHandle { mValue: created.handle.0 });
            }
            i64::from(created.result)
        }
        EE_UNITS_UCP_HANDLE_DIFFERS => i64::from(u()?.conversion_effect() != HANDLE.get().mValue),
        EE_UNITS_UCP_KEEP_HANDLE => {
            with_unit_mut(x.unit, |u| u.complex.mConversionEffect = HANDLE.get())?;
            0
        }
        EE_UNITS_UCP_CLOAKED_HANDLE => {
            with_unit_mut(x.unit, |u| u.complex.mCloaked = HANDLE.get().mValue as u32)?;
            0
        }
        EE_UNITS_UCP_GROW_HANDLE => {
            with_unit_mut(x.unit, |u| u.complex.mGrowTime = HANDLE.get().mValue as u32)?;
            0
        }
        EE_UNITS_UCP_NO_CONVERSION_EFFECT => i64::from(u()?.conversion_effect() == 0xffff_ffff),
        EE_UNITS_UCP_SAME_PLAYER => i64::from(player_of(&o()?) == player_of(&u()?)),
        // `gPhysics->mGameTime - mConversionStartTime < (unsigned long)theClass->mMinConversionTime`
        EE_UNITS_UCP_TOO_SOON => {
            let now = x.world()?.game_time() as i32 as u32;
            let start: u32 = u()?.complex_fields().mConversionStartTime;
            let min: i32 = x.cls()?.unit_class().fields.mMinConversionTime;
            i64::from(now.wrapping_sub(start) < min as u32)
        }
        EE_UNITS_UCP_IS_CRUSADER => {
            let class = u()?.class()?.handle();
            i64::from(crate::units::uc_is::ee_units_uc_is(class, crate::units::uc_is::EE_UNITS_UC_IS_CRUSADER))
        }
        EE_UNITS_UCP_UNIT_PLAYER_CURRENT => i64::from(player_of(&u()?) == x.current_player()?),
        EE_UNITS_UCP_PLAYER_CURRENT => i64::from(x.a == x.current_player()?),
        EE_UNITS_UCP_AREA_CONVERSION => i64::from(u()?.player()?.player().fields.mAreaConversion),
        // the area conversion's units around f (`ee_units_uu_units_near` with the world table's radius)
        EE_UNITS_UCP_UNITS_CLEAR => {
            UNITS.with(|v| v.borrow_mut().clear());
            0
        }
        EE_UNITS_UCP_UNITS_NEAR => {
            let radius = ee_data::tables::ee_data_world_entry(WORLD_AREA_CONVERSION_RADIUS).mFloatValue;
            let near = crate::units::uu_ffi::units_near([f[0], f[1], f[2]], radius);
            UNITS.with(|v| *v.borrow_mut() = near);
            0
        }
        EE_UNITS_UCP_UNITS_LEN => UNITS.with(|v| v.borrow().len()) as i64,
        EE_UNITS_UCP_UNITS_AT => UNITS.with(|v| v.borrow()[b as usize]) as i64,
        EE_UNITS_UCP_HAS_CLOAKED_EFFECT => i64::from(u()?.complex_fields().mCloaked as i32 > 0),
        EE_UNITS_UCP_HAS_GROW_EFFECT => i64::from(u()?.complex_fields().mGrowTime > 0),
        EE_UNITS_UCP_CLEAR_GROW_TIME => {
            with_unit_mut(x.unit, |u| u.complex.mGrowTime = 0)?;
            0
        }
        EE_UNITS_UCP_CAPTURE_ACTIVE => i64::from(crate::app::capture::ee_app_capture_active()),
        EE_UNITS_UCP_TIMER => timer(&u()?, b, f)?,
        EE_UNITS_UCP_SET_TIMER => {
            set_timer(&u()?, b, c, f);
            0
        }
        EE_UNITS_UCP_CAN_CONVERT_READ => can_convert_read(x, b, f)?,
        _ => return None,
    })
}

/// The step timers by ucp_people.rs's index (0 reload, 1 target search, 2 rotting, 3 resource amount, 4 heal search
/// into `f[0]`).
fn timer(u: &UnitView<'_>, which: i64, f: &mut [f32; 4]) -> Option<i64> {
    let c = u.complex_fields();
    Some(match which {
        0 => c.mReloadTimer as i64,
        1 => c.mTargetSearchTimer as i64,
        2 => c.mRottingAwayTime as i64,
        3 => u.resource_amount(),
        4 => {
            f[0] = c.mHealSearchTimer;
            0
        }
        _ => 0,
    })
}

fn set_timer(u: &UnitView<'_>, which: i64, value: i64, f: &[f32; 4]) {
    with_unit_mut(u.handle(), |unit| match which {
        0 => unit.complex.mReloadTimer = value as i32,
        1 => unit.complex.mTargetSearchTimer = value as i32,
        2 => unit.complex.mRottingAwayTime = value as i32,
        3 => unit.unit.mResourceAmount = value as i32,
        4 => unit.complex.mHealSearchTimer = f[0],
        _ => {}
    });
}

/// `EECanConvert`'s reads of the priest (the unit) and the target `a` (floats in `f[0]`).
fn can_convert_read(x: &Ctx<'_>, which: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (priest, target) = (x.u()?, x.o()?);
    let float = |f: &mut [f32; 4], v: f32| {
        f[0] = v;
        0
    };
    Some(match which {
        EE_UNITS_UCP_CC_CRUSADER => people_view(x, EE_UNITS_UCP_IS_CRUSADER, 0, 0, f)?,
        EE_UNITS_UCP_CC_ADAPTATION => host(x, EE_UNITS_UCP_HAS_ADAPTATION, x.a, 0, 0, f),
        EE_UNITS_UCP_CC_SAME_PLAYER => i64::from(player_of(&target) == player_of(&priest)),
        EE_UNITS_UCP_CC_ENEMY => i64::from(priest.player()?.enemy(target.player()?.id() as usize) != 0),
        EE_UNITS_UCP_CC_CONVERSION_RATE => float(f, priest.stats()?.upgrade().fields.mConversionRate),
        EE_UNITS_UCP_CC_TARGET_DISABLED => i64::from(target.complex_fields().mIsDisabled),
        EE_UNITS_UCP_CC_TARGET_PROTECTED => {
            let cx = target.complex_fields();
            i64::from(cx.mIsDisabled && DISABLED_PROTECTED.contains(&cx.mDisabledReason))
        }
        EE_UNITS_UCP_CC_RESISTANCE => float(f, target.stats()?.upgrade().fields.mConversionResistance),
        EE_UNITS_UCP_CC_TARGET_TYPE => class_of(&target)?.unit_type() as i64,
        EE_UNITS_UCP_CC_TARGET_HIT_POINTS => i64::from(target.hit_points() as i32),
        EE_UNITS_UCP_CC_ATTACKABLE => i64::from(!class_of(&target)?.unit_class().fields.mIsFlare),
        EE_UNITS_UCP_CC_AMMO_TYPE => class_of(&priest)?.unit_class().fields.mAmmoType as i64,
        EE_UNITS_UCP_CC_DAMAGE => {
            let family = class_of(&target)?.family() as i32;
            let ammo: i32 = class_of(&priest)?.unit_class().fields.mAmmoType;
            float(f, crate::combat::damage_table::ee_combat_damage_factor(family, ammo))
        }
        EE_UNITS_UCP_CC_TARGET_CATEGORY => class_of(&target)?.category() as i64,
        EE_UNITS_UCP_CC_PRIEST_CATEGORY => class_of(&priest)?.category() as i64,
        EE_UNITS_UCP_CC_CONVERTS_PRIESTS => i64::from(priest.stats()?.upgrade().fields.mConvertsPriests),
        EE_UNITS_UCP_CC_POWER => i64::from(priest.power() as i32),
        EE_UNITS_UCP_CC_CONVERTS_BUILDINGS => i64::from(priest.stats()?.upgrade().fields.mConvertsBuildings),
        // `IsLandBuilding()`: the kinds' dispatcher's row (uck_dispatch.rs)
        EE_UNITS_UCP_CC_TARGET_LAND_BUILDING => {
            let cat = class_of(&target)?.category();
            i64::from(
                cat < 256
                    && matches!(
                        crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES
                            [crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING][cat as usize],
                        1 | 3
                    ),
            )
        }
        EE_UNITS_UCP_CC_EPOCH => priest.player()?.tech_tree()?.current_epoch(),
        EE_UNITS_UCP_CC_RANGE => float(f, priest.stats()?.range()),
        EE_UNITS_UCP_CC_PRIEST_CYBER => i64::from(class_of(&priest)?.unit_class().fields.mIsCyber),
        EE_UNITS_UCP_CC_TARGET_CYBER => i64::from(class_of(&target)?.unit_class().fields.mIsCyber),
        // `HasEffect(4)` (u12a_small.rs)
        EE_UNITS_UCP_CC_SHIELDED => i64::from(
            crate::units::u12a_small::game::call(
                crate::units::u12a_small::EE_UNITS_CU_T_DO_HAS_EFFECT,
                [target.handle(), 0],
                [EFFECT_SHIELD, 0],
                [0.0; 3],
            ) != 0,
        ),
        _ => 0,
    })
}
