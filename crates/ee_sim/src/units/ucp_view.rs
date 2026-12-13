//! The people host's statements, using the current unit-class call's scratch buffers.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_body::game::uc_host;
use crate::units::uc_body::UnitEdit;
use crate::units::uc_view::Ctx;
use crate::units::ucp_people::*;
use crate::world::unit_fields::EeUnitsEffectHandle;
use crate::world::view::{ClassView, UnitView};

/// `kWorldAreaConversionRadius` (rust/data/world_constants.h)
const WORLD_AREA_CONVERSION_RADIUS: u32 = 35;
/// `EEComplexUnit::IsProtected`'s disabled reasons
const DISABLED_PROTECTED: [u32; 2] = [0x1a, 0x1c];
/// `HasEffect(4)`: the shield
const EFFECT_SHIELD: i64 = 4;

fn host(x: &Ctx<'_>, op: i32, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
    uc_host(op, [x.class, x.unit, a], [b, c], f)
}

/// A unit's player pointer (0: none), compared as the C++ compares `mPlayer`s.
fn player_of(u: &UnitView<'_>) -> u64 {
    u.player().map_or(0, |p| p.handle())
}

fn class_of<'t>(u: &UnitView<'t>) -> Option<ClassView<'t>> {
    u.class()
}

/// The people's statement `op` when it is one of these.
pub(crate) fn people_view(
    scratch: &mut super::uc_scratch_view::Scratch,
    x: &Ctx<'_>,
    op: i32,
    b: i64,
    c: i64,
    f: &mut [f32; 4],
) -> Option<i64> {
    let _ = c;
    // Decode plain unit writes before entering the World. Other operations may call the host.
    let edit = match op {
        EE_UNITS_UCP_CLEAR_RESOURCE_AMOUNT => Some(UnitEdit::ClearResourceAmount),
        EE_UNITS_UCP_SET_WORK_TIMER => Some(UnitEdit::WorkTimer(b as i32)),
        EE_UNITS_UCP_KEEP_HANDLE => Some(UnitEdit::ConversionEffect(scratch.conversion.mValue)),
        EE_UNITS_UCP_CLOAKED_HANDLE => Some(UnitEdit::Cloaked(scratch.conversion.mValue)),
        EE_UNITS_UCP_GROW_HANDLE => Some(UnitEdit::GrowTime(scratch.conversion.mValue)),
        EE_UNITS_UCP_CLEAR_GROW_TIME => Some(UnitEdit::GrowTime(0)),
        _ => None,
    };
    if let Some(edit) = edit {
        return crate::units::uc_body::apply_unit_edit(x.unit, edit).map(|()| 0);
    }
    let (u, o) = (|| x.u(), || x.o());
    Some(match op {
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
        // Keep only the handle produced by a successful creation.
        EE_UNITS_UCP_RESET_HANDLE => {
            scratch.conversion = EeUnitsEffectHandle { mValue: 0 };
            0
        }
        EE_UNITS_UCP_REMOVAL_EFFECT => {
            use crate::world::effects::{effects, EffectPlace, EffectRequest};
            let epoch = crate::units::uc_scratch_view::unit_epoch_media(x)?;
            let id = *epoch.removal_effects.get(b as usize)?;
            let at = ee_base::math::types::Ge3DPoint { x: f[0], y: f[1], z: f[2] };
            let created = effects().create(&EffectRequest {
                graphic_effect: effects().graphic_effect(id as u32),
                place: EffectPlace::Placed { at },
            });
            if !created.handle.is_none() {
                scratch.conversion = EeUnitsEffectHandle { mValue: created.handle.0 };
            }
            0
        }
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
                scratch.conversion = EeUnitsEffectHandle { mValue: created.handle.0 };
            }
            i64::from(created.result)
        }
        EE_UNITS_UCP_HANDLE_DIFFERS => i64::from(u()?.conversion_effect() != scratch.conversion.mValue),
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
            scratch.nearby.clear();
            0
        }
        EE_UNITS_UCP_UNITS_NEAR => {
            let radius = ee_data::tables::ee_data_world_entry(WORLD_AREA_CONVERSION_RADIUS).mFloatValue;
            let near = crate::units::uu_ffi::units_near([f[0], f[1], f[2]], radius);
            scratch.nearby = near;
            0
        }
        EE_UNITS_UCP_UNITS_LEN => scratch.nearby.len() as i64,
        EE_UNITS_UCP_UNITS_AT => scratch.nearby[b as usize] as i64,
        EE_UNITS_UCP_HAS_CLOAKED_EFFECT => i64::from(u()?.complex_fields().mCloaked as i32 > 0),
        EE_UNITS_UCP_HAS_GROW_EFFECT => i64::from(u()?.complex_fields().mGrowTime > 0),
        EE_UNITS_UCP_CAN_CONVERT_READ => can_convert_read(x, b, f)?,
        _ => return None,
    })
}

/// `EECanConvert`'s reads of the priest (the unit) and the target `a` (floats in `f[0]`).
fn can_convert_read(x: &Ctx<'_>, which: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (priest, target) = (x.u()?, x.o()?);
    let float = |f: &mut [f32; 4], v: f32| {
        f[0] = v;
        0
    };
    Some(match which {
        EE_UNITS_UCP_CC_CRUSADER => i64::from(crate::units::uc_is::ee_units_uc_is(
            priest.class()?.handle(),
            crate::units::uc_is::EE_UNITS_UC_IS_CRUSADER,
        )),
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
