//! The unit hosts' statements that were one call of a unit or class member whose body is Rust (the units' lane,
//! round 17): `ee_units_eu_host`'s and `ee_units_cu_host`'s (EEUnit.cpp, EEComplexUnit.cpp) member calls answered
//! here with the Rust entry point the member called, before the C++ host is asked; their cases left the hosts'
//! switches. A virtual member is dispatched on the unit's object kind (`EEUnit` or `EEComplexUnit`, the only two
//! unit classes), as its vtable would. Also the reference counts (`UReferenceCounter::mReferenceCount`, the unit
//! head's counter) and the out-of-synch dump's lines that only print a value Rust has (written to the dump's `FILE*`
//! with the C format's text).

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::os::raw::c_void;
use std::ptr::null_mut;

use crate::units::cls_dispatch::*;
use crate::units::cu_body::*;
use crate::units::cu_cargo::*;
use crate::units::cu_dump::*;
use crate::units::cu_life::*;
use crate::units::cu_misc::*;
use crate::units::cu_small::*;
use crate::units::cu_world::*;
use crate::units::eu_body::*;
use crate::units::eu_hit::*;
use crate::units::eu_more::*;
use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
use crate::units::rec::{with_unit, with_unit_mut, with_units, with_units_mut};
use crate::units::u12a_small::*;
use crate::units::uc_rest::EE_UNITS_UC_DO_R_UNIT_REMOVED;
use crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
use crate::units::uu_cloak::{EE_UNITS_CK_DO_LAND_CONTINENT_OF, EE_UNITS_CK_DO_REMOVE_CLOAK_EFFECT};
use crate::world::unit_class_fields::{EeUnitsUnitClassFields, EeUnitsUnitClassLinks};

/// `kActionUnderAttack`
const ACTION_UNDER_ATTACK: i32 = 2018;

fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

fn at<T>(object: u64, offset: usize) -> *mut T {
    (object as usize + offset) as *mut T
}

/// Resolves `unit` to its [`crate::ids::UnitId`] once and runs `f` with mutable unit-table access.
fn with_unit_id_mut<R>(
    unit: u64,
    f: impl FnOnce(&mut crate::world::unit::Units, crate::ids::UnitId) -> R,
) -> Option<R> {
    with_units_mut(|units| {
        let id = units.id_of_handle(unit)?;
        Some(f(units, id))
    })
}

/// `mReferenceCount` of a unit (arena holder count).
pub(crate) fn reference_count(unit: u64) -> u32 {
    with_units(|units| units.id_of_handle(unit).and_then(|id| units.holders(id))).unwrap_or(0)
}

/// `UReferenceCounter::Reference()` on a unit (increments arena holder count).
pub(crate) fn add_unit_ref(unit: u64) {
    with_unit_id_mut(unit, |units, id| units.add_holder(id));
}

/// `UReferenceCounter::Reference()` on a unit (increments arena holder count).
///
/// # Safety
/// A live unit.
pub fn unit_reference(unit: u64) {
    add_unit_ref(unit);
}

/// `RTSUnit::Dereference()` on a unit: decrements the arena holder count, or at the last holder invokes the virtual
/// `LastDereference` of its class (H6: dying units remain readable until the last holder releases).
pub(crate) fn release_unit_ref(unit: u64) {
    let (remaining, complex) = with_unit_id_mut(unit, |units, id| {
        let remaining = units.release_holder(id);
        let complex = units.get(id).is_some_and(|u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT);
        (remaining, complex)
    })
    .unwrap_or((None, false));
    if remaining.is_none_or(|n| n > 0) {
        return;
    }
    if complex {
        crate::units::cu_small::game::run_small(EE_UNITS_CU_S_DO_LAST_DEREFERENCE, unit, (0, 0));
    } else {
        crate::units::eu_more::game::run_eu_more(EE_UNITS_EUM_DO_LAST_DEREFERENCE, unit, (0, 0, 0));
    }
}

/// `RTSUnit::Dereference()` on a unit: decrements the arena holder count, or at the last holder invokes the virtual
/// `LastDereference` of its class (H6: dying units remain readable until the last holder releases).
///
/// # Safety
/// A live unit.
pub fn unit_dereference(unit: u64) {
    release_unit_ref(unit);
}

/// Sets the arena holder count of `unit` to `value`, returning `true` if `unit` is in the arena.
fn set_arena_holders(unit: u64, value: u32) -> bool {
    with_unit_id_mut(unit, |units, id| units.set_holders(id, value)).unwrap_or(false)
}

fn is_complex(unit: u64) -> bool {
    with_unit(unit, |u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT).unwrap_or(false)
}

/// `mUnitClass`
fn class(unit: u64) -> u64 {
    crate::units::rec::unit_class_handle(unit)
}

/// `mUnitClass`'s `fields` record.
fn class_fields(unit: u64) -> *mut EeUnitsUnitClassFields {
    at(class(unit), std::mem::offset_of!(crate::world::UnitClass, fields))
}

/// `mUnitClass`'s `links` record.
fn links(unit: u64) -> *mut EeUnitsUnitClassLinks {
    at(class(unit), std::mem::offset_of!(crate::world::UnitClass, links))
}

/// `mUnitClass->FindAction(key)` (`ee_units_script_find` over the class's script)
fn find_action(unit: u64, key: i32) -> u64 {
    let script =
        crate::units::host_fwd::with_unit_and_class(unit, |_, _, cls| cls.map(|c| c.links.mAIScript.raw() as u64))
            .flatten()
            .unwrap_or(0);
    crate::units::script::ee_units_script_find(script, key)
}

/// Marks `unit` dying in the arena and returns whether it is a complex unit.
fn mark_dying_is_complex(unit: u64) -> bool {
    with_unit_id_mut(unit, |units, id| {
        units.mark_dying(id);
        units.get(id).is_some_and(|u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT)
    })
    .unwrap_or(false)
}

/// The virtual `SightOn(x, y)` / `SightOff(x, y)` (an `EEUnit`'s are empty).
fn sight(unit: u64, x: i64, y: i64, on: bool) -> i64 {
    if is_complex(unit) {
        crate::units::sight_host::ee_units_sight(unit, x as u32, y as u32, u8::from(on));
    }
    0
}

/// `SightOn`/`SightOff` at the unit's own tile.
fn sight_here(unit: u64, on: bool) -> i64 {
    let Some((x, y)) = with_unit(unit, |u| (u.rts.mTileX as i64, u.rts.mTileY as i64)) else {
        return 0;
    };
    sight(unit, x, y, on)
}

/// The virtual `IsFoundation()` (an `EEUnit`'s is false).
pub(crate) fn is_foundation(unit: u64) -> i64 {
    i64::from(
        with_unit(unit, |u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation)
            .unwrap_or(false),
    )
}

/// The complex unit's location's x, y, z (its transformation's last column)
fn location(unit: u64) -> [f32; 3] {
    with_unit(unit, |u| {
        let m = &u.physical_model.location.m;
        [m[0][3], m[1][3], m[2][3]]
    })
    .unwrap_or([0.0; 3])
}

/// `fputs(text, file)`
///
/// # Safety
/// `file` a live `FILE*` open for writing.
pub(crate) unsafe fn put(file: u64, text: &str) -> i64 {
    // SAFETY: the caller's contract
    unsafe { libc::fwrite(text.as_ptr().cast(), 1, text.len(), file as usize as *mut libc::FILE) };
    0
}

// ---- units round 20 (fork C): the owner's and the class's members whose bodies are Rust (player_kind.rs,
// player_econ.rs, uck_dispatch.rs) and the plain reads of the player records, called here (the hosts' cases went)

/// `mPlayer` (an `EEPlayer*`)
pub(crate) fn owner(unit: u64) -> u64 {
    crate::units::rec::unit_player_handle(unit)
}

/// `GetUnitClass()->GetUnitType()`
fn unit_type(unit: u64) -> i32 {
    crate::units::host_fwd::with_unit_and_class(unit, |_, _, cls| cls.map(|c| c.fields.mUnitType as i32))
        .flatten()
        .unwrap_or(0)
}

/// `IsHuman()` (the player's kind tag; false for none)
pub(crate) fn human(player: u64) -> i64 {
    i64::from(crate::units::player_kind::kind_of(player) == crate::units::player_kind::EeUnitsPlayerKindTag::Human)
}

/// A class member without arguments (`IsLandBuilding`, `FliesOver`: `ee_units_uck_dispatch(row, class, ...)`)
///
/// # Safety
/// A live unit class.
pub(crate) fn class_test(row: usize, class: u64) -> i64 {
    i64::from(crate::units::uck_dispatch::game::run_dispatch(row, (class, 0), (0, 0, 0), None) != 0)
}

fn is_land_building_category(cat: u32) -> bool {
    use crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES;
    let body =
        if (cat as usize) < 256 { EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_IS_LAND_BUILDING][cat as usize] } else { 0 };
    body == 1 || body == 3
}

/// `IsLandBuilding()` of the class `class` (pure table lookup via `EE_UNIT_CLASS_BODIES`).
pub(crate) fn is_land_building_class(class: u64) -> bool {
    crate::units::host_fwd::with_class(class, |c| is_land_building_category(c.fields.mCategory)).unwrap_or(false)
}

/// `IsAircraft()` of the class `class`
pub(crate) fn is_aircraft(class: u64) -> i64 {
    use crate::unit_ids::EEUnitCategory::{kUnitCategoryNavalBuilding, kUnitCategorySpaceBuilding};
    crate::units::host_fwd::with_class(class, |c| {
        let (air_type, category) = (c.fields.mAirTrafficType, c.fields.mCategory);
        if air_type == 0
            || category == kUnitCategoryNavalBuilding as u32
            || category == kUnitCategorySpaceBuilding as u32
        {
            0
        } else {
            i64::from(!is_land_building_category(category))
        }
    })
    .unwrap_or(0)
}

/// The player's objects record (`mLists`, the groups, the viewed units)
fn objects(player: u64) -> *mut crate::units::player_objects::EeUnitsPlayerObjects {
    crate::world::player_fields::objects_of(player)
}

/// `EEGetAttackFrameSet(unit)` over the records (cu_wheel.rs)
pub(crate) fn attack_frame_set(unit: u64) -> i32 {
    crate::units::host_fwd::with_world_read(|t| {
        let Some(u) = crate::units::rec::unit_view(t, unit) else { return 0 };
        let Some(class) = u.class() else { return 0 };
        let Some(stats) = u.stats() else { return 0 };
        let cx = u.complex_fields();
        crate::units::cu_wheel::ee_units_cu_attack_frame_set(
            cx.mIsSpecialAttack,
            class.unit_type() as u32,
            stats.upgrade().fields.mCanFireOverWalls,
            cx.mIsFiringHigh,
        )
    })
}

/// `gWorld.mEffectManager->CreateUnitEffect(unit, effect, NULL, keeps_unit, 0, 0)` (world effects.rs: the game's
/// registered effects)
pub(crate) fn unit_effect(unit: u64, graphic_effect: u64, keeps_unit: bool) {
    use crate::world::effects::{effects, EffectPlace, EffectRequest};
    effects().create(&EffectRequest {
        graphic_effect,
        place: EffectPlace::Unit { unit, keeps_unit, tag_point: 0, goal_index: 0 },
    });
}

/// `EEGraphicEffect::Get(index)`
fn graphic_effect(index: u32) -> u64 {
    crate::world::effects::effects().graphic_effect(index)
}

/// `EEUnitClassOfKind<EE_CLASS_KIND_TRANSPORT>(GetUnitClass())`: the unit's class when it is a transport, else 0
pub(crate) fn transport_class(unit: u64) -> u64 {
    crate::units::host_fwd::with_unit_and_class(unit, |_, _, cls| {
        let cls = cls?;
        let category = cls.fields.mCategory;
        let kinds = if category < 256 { crate::units::kinds::EE_UNIT_CLASS_KINDS[category as usize] } else { 0 };
        (kinds & crate::units::kinds::EE_CLASS_KIND_TRANSPORT != 0).then(|| cls.as_handle())
    })
    .flatten()
    .unwrap_or(0)
}

/// `gWorld.mGameOptions.mIsScenarioGame`
fn scenario_game() -> i64 {
    i64::from(crate::world::view::world_options(false).mIsScenarioGame)
}

/// `gWorld.mClearing`
fn world_clearing() -> i64 {
    crate::units::host_fwd::with_world_read(|t| {
        crate::world::view::WorldView::global(t).map_or(0, |w| i64::from(w.clearing()))
    })
}

/// `%6.6f` of a float as the C formats a finite one (None: the C's own text for a NaN or an infinity)
fn f6(v: f32) -> Option<String> {
    v.is_finite().then(|| format!("{:6.6}", v as f64))
}

/// The answer of `ee_units_eu_host`'s (EEUnit.cpp) statement `op` when its member's body is Rust (None: the game's
/// host answers it).
///
/// # Safety
/// As the host's: `unit` a live `EEUnit` (or the unit being made: none of these runs on one), `a` the statement's
/// object.
pub(crate) unsafe fn eu_fwd(op: i32, unit: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    {
        use crate::world::unit_arrays::{mut_at, ref_at};
        Some(match op {
            // units round 20 (fork C): the owner's members (player_kind.rs) and records
            EE_UNITS_EU_UNIT_TAKEN => {
                crate::units::player_kind::unit_taken(owner(unit), unit, b != 0);
                0
            }
            EE_UNITS_EU_DAMAGE_TAKEN => {
                crate::units::player_kind::damage_taken(owner(unit), b as u32 as i32, c as i32, unit);
                0
            }
            EE_UNITS_EU_SELECTED => {
                let complex = crate::units::rec::with_units(|units| {
                    units.get_by_handle(unit).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit))
                });
                i64::from(crate::units::group_host::ee_units_group_contains(
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe {
                        ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(owner(unit)) as usize)
                    }
                    .mSelectedGroup
                    .cast(),
                    p(complex),
                ))
            }
            EE_UNITS_EU_REMOVE_OFF_MAP => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let lists = unsafe {
                    ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(owner(unit)) as usize)
                }
                .mLists
                .as_ptr();
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                unsafe { mut_at::<crate::units::player_lists::EeUnitsPlayerLists>(lists as usize) }
                    .off_map(crate::units::player_lists::OffMapOp::Remove { unit });
                0
            }
            EE_UNITS_EUM_CLEARING => world_clearing(),
            // the effects on the unit (world effects.rs; the class's from its links record)
            EE_UNITS_EU_SPARKS => {
                unit_effect(
                    unit,
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(links(unit) as usize) }
                        .mImpactSparksEffect
                        .raw() as u64,
                    false,
                );
                0
            }
            EE_UNITS_EU_BLOOD => {
                unit_effect(
                    unit,
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(links(unit) as usize) }
                        .mImpactBloodEffect
                        .raw() as u64,
                    false,
                );
                0
            }
            EE_UNITS_EU_DEATH_EFFECT => {
                unit_effect(
                    unit,
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(links(unit) as usize) }
                        .mDeathEffect
                        .raw() as u64,
                    false,
                );
                0
            }
            EE_UNITS_EU_EFFECT_ON_SELF => {
                unit_effect(unit, a, false);
                0
            }
            EE_UNITS_EU_ICBM_EXPLOSION => {
                // kGraphicEffectAircraftExplosion
                unit_effect(unit, graphic_effect(207), false);
                0
            }
            EE_UNITS_EU_HAS_UNDER_ATTACK => {
                let complex = crate::units::rec::with_units(|units| {
                    units.get_by_handle(unit).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit))
                });
                i64::from(find_action(complex, ACTION_UNDER_ATTACK) != 0)
            }
            EE_UNITS_EU_ACTION_CHANGED => {
                let complex = crate::units::rec::with_units(|units| {
                    units.get_by_handle(unit).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit))
                });
                crate::units::uck_kinds::game::ee_units_uck_call(
                    EE_UNITS_UCK_DO_ACTION_CHANGED,
                    p(class(complex)),
                    p(complex),
                    0,
                    0,
                    0,
                    0.0,
                );
                0
            }
            EE_UNITS_EU_KILL => {
                if mark_dying_is_complex(unit) {
                    crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_KILL, p(unit), 1, 0, 0);
                } else {
                    crate::units::eu_body::game::ee_units_eu_body(EE_UNITS_EU_DO_KILL, p(unit), 1, 0, 0);
                }
                0
            }
            EE_UNITS_EU_IS_FOUNDATION => is_foundation(unit),
            EE_UNITS_EU_SIGHT_MOVED => {
                if let Some((true, tx, ty)) = with_unit(unit, |u| {
                    (u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT, u.rts.mTileX as i64, u.rts.mTileY as i64)
                }) {
                    crate::units::cu_world::game::ee_units_cu_sight_moved(p(unit), tx, ty, b, c);
                }
                0
            }
            EE_UNITS_EU_REMOVE_FROM_REGION => crate::units::uck_dispatch::game::run_dispatch(
                EE_UNITS_BODY_REMOVE_FROM_REGION,
                (class(unit), 0),
                (unit, 0, 0),
                None,
            ),
            EE_UNITS_EU_REMOVE_FROM_TILE => crate::units::uck_dispatch::game::run_dispatch(
                EE_UNITS_BODY_REMOVE_FROM_TILE,
                (class(unit), 0),
                (unit, 0, 0),
                None,
            ),
            EE_UNITS_EU_ADD_TO_TILE => crate::units::uck_dispatch::game::run_dispatch(
                EE_UNITS_BODY_ADD_TO_TILE,
                (class(unit), 0),
                (unit, 0, 0),
                None,
            ),
            EE_UNITS_EU_ADD_TO_REGION => crate::units::uck_dispatch::game::run_dispatch(
                EE_UNITS_BODY_ADD_TO_REGION,
                (class(unit), 0),
                (unit, 0, 0),
                None,
            ),
            EE_UNITS_EU_UPDATE_HIDDEN => {
                crate::units::hidden::ee_units_update_hidden(unit);
                0
            }
            EE_UNITS_EU_SIGHT_OFF_HERE => sight_here(unit, false),
            EE_UNITS_EU_SIGHT_ON_HERE => sight_here(unit, true),
            // eu_more.rs's
            EE_UNITS_EUM_UNIT_REMOVED => {
                crate::units::uc_rest::game::call(EE_UNITS_UC_DO_R_UNIT_REMOVED, (class(unit), 0), (0, 0, 0));
                0
            }
            // RTSUnit::CopyFrom is empty
            EE_UNITS_EUM_RTS_COPY_FROM => 0,
            EE_UNITS_EUM_REFERENCE_COUNT => reference_count(unit) as u64 as i64,
            EE_UNITS_EUM_REFERENCE_ONE => {
                set_arena_holders(unit, 1);
                0
            }
            EE_UNITS_EUM_ZERO_REFERENCES => {
                set_arena_holders(unit, 0);
                0
            }
            EE_UNITS_EUM_REFERENCE_OF => {
                unit_reference(a);
                0
            }
            EE_UNITS_EUM_MOVE_TO_TILE => {
                crate::units::eu_body::game::ee_units_eu_body(
                    EE_UNITS_EU_DO_MOVE_TO,
                    p(unit),
                    b as i32 as i64,
                    c as i32 as i64,
                    0,
                );
                0
            }
            EE_UNITS_EUM_CARBON_ROCK => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let t = unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(class_fields(unit) as usize)
                }
                .mUnitType as u64;
                i64::from(matches!(t, 0x2fb | 0x306 | 0x307 | 0x340..=0x345 | 0x348 | 0x24b | 0x24c))
            }
            EE_UNITS_EUM_CX_RESET_COMPLEX => {
                crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_RESET, p(unit), 1, 0, 0);
                0
            }
            EE_UNITS_EUM_RESET_EE_UNIT => {
                crate::units::eu_more::game::ee_units_eu_more(EE_UNITS_EUM_DO_RESET, p(unit), null_mut(), 0, 0);
                0
            }
            // units round 20: the statements that called a former virtual or a one-call member
            EE_UNITS_EU_PART_TAKE_HIT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let args = unsafe { ref_at::<[i64; 4]>(b as usize) };
                crate::units::eu_hit::game::ee_units_eu_take_hit(
                    p(a),
                    p(args[0] as u64),
                    args[1] as i32 as i64,
                    args[2] as u32 as u32,
                    args[3] as i32 as i64,
                );
                0
            }
            EE_UNITS_EUM_FREE_NODE => {
                crate::units::unit_calls::game::ee_units_unit_call(
                    crate::units::unit_calls::EE_UNITS_VC_FREE_NODE,
                    p(unit),
                    0,
                    0,
                    0,
                    0,
                );
                0
            }
            EE_UNITS_EUM_RTS_RESET => {
                crate::world::game_hooks::rts_reset(unit);
                0
            }
            EE_UNITS_EUM_INITIALIZE => {
                crate::world::game_hooks::rts_initialize(unit, b as i32 as i64);
                0
            }
            EE_UNITS_EUM_SHUTDOWN => i64::from(ee_base::util::system::ee_util_shutdown_in_progress()),
            // `ee_units_uck_sound(mUnitClass, this, mStats->mDeathSound, the three floors at a)`
            EE_UNITS_EU_DEATH_SOUND_PARAMETERS => {
                let stats_ptr = with_unit(unit, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or(0);
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let links = unsafe {
                    ref_at::<crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks>(
                        stats_ptr as usize + std::mem::offset_of!(crate::world::UnitClassUpgrade, links),
                    )
                };
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                let [f0, f1, f2] = unsafe { mut_at::<[f32; 3]>(a as usize) };
                crate::units::uck_dispatch::game::ee_units_uck_sound(
                    p(class(unit)),
                    p(unit),
                    links.mDeathSound.as_ptr().cast(),
                    f0,
                    f1,
                    f2,
                );
                0
            }
            EE_UNITS_EUM_DEREFERENCE_LAST_ATTACKER => {
                let last = crate::units::rec::with_units(|units| {
                    units.get_by_handle(unit).map_or(0, |u| units.handle_of_opt(u.complex.mLastAttacker))
                });
                unit_dereference(last);
                0
            }
            // units round 21 (fork C): the statements whose callee is Rust (host_fwd.rs)
            _ => return crate::units::host_fwd::eu(op, unit, a, b, c),
        })
    }
}

/// The answer of `ee_units_cu_host`'s (EEComplexUnit.cpp) statement `op` when its member's body is Rust (None: the
/// game's host answers it).
///
/// # Safety
/// As the host's: `unit` a live `EEComplexUnit`, `a` the statement's object (another unit, a file), `f` its floats.
pub(crate) unsafe fn cu_fwd(op: i32, unit: u64, a: u64, b: i64, c: i64, fl: &mut [f32; 4]) -> Option<i64> {
    {
        use crate::units::player::{EE_UNITS_PLAYER_CAN_AFFORD, EE_UNITS_PLAYER_HERO_COUNT};
        use crate::units::player_econ::EE_UNITS_ECON_REFUND_TECHNOLOGY;
        use crate::units::player_kind as pk;
        use crate::world::unit_arrays::{cstr_bytes_at, mut_at, ref_at};
        // the host's `theClass`: the class `a`, else the unit's
        let the_class = || if a != 0 { a } else { class(unit) };
        Some(match op {
            // units round 20 (fork C): the owner's members (player_kind.rs, player_econ.rs)
            EE_UNITS_CU_UNIT_TAKEN => {
                pk::unit_taken(owner(unit), unit, b != 0);
                0
            }
            EE_UNITS_CU_UPDATE_FREE_UNIT_POWER => {
                // `UpdateFreeUnitPower()`: EEPlayerUnits(player, 12)
                if let Some(refs) = crate::units::player::refs_of(a) {
                    crate::units::player_units::ee_units_player_units(&refs, 12, null_mut(), false, false);
                }
                0
            }
            EE_UNITS_CU_CAN_PRODUCE => i64::from(pk::ee_units_player_can_produce(
                p(owner(unit)),
                b as i32,
                unit_type(unit),
                1,
                false,
                2,
                null_mut(),
            )),
            EE_UNITS_CU_REFUND_TECHNOLOGY | EE_UNITS_CU_PLAYER_REFUND_TECHNOLOGY => {
                let fraction = f32::from_bits(b as u32);
                if let Some(refs) = crate::units::player::refs_of(owner(unit)) {
                    crate::units::player_econ::game::ee_units_player_econ(
                        &refs,
                        EE_UNITS_ECON_REFUND_TECHNOLOGY,
                        p(a),
                        unit_type(unit) as i64,
                        0,
                        0,
                        0,
                        0,
                        fraction,
                        null_mut(),
                    );
                }
                0
            }
            EE_UNITS_CU_REFUND_ONE => {
                if let Some(refs) = crate::units::player::refs_of(owner(unit)) {
                    crate::units::player_econ::game::ee_units_player_econ(
                        &refs,
                        EE_UNITS_ECON_REFUND_TECHNOLOGY,
                        p(a),
                        unit_type(unit) as i64,
                        0,
                        0,
                        0,
                        0,
                        1.0,
                        null_mut(),
                    );
                }
                0
            }
            EE_UNITS_CU_PART_UNIT_COMPLETED => {
                pk::unit_completed(b as u64, a);
                0
            }
            EE_UNITS_CU_PAY => {
                pk::ee_units_player_pay(p(owner(unit)), p(a), unit_type(unit), 1.0);
                0
            }
            EE_UNITS_CU_CAN_AFFORD => {
                let v = crate::units::player::refs_of(owner(unit)).map_or(0, |refs| {
                    crate::units::player_econ::ee_units_player_virtual(
                        &refs,
                        EE_UNITS_PLAYER_CAN_AFFORD,
                        p(a),
                        unit_type(unit) as i64,
                        1,
                        false,
                    )
                });
                i64::from(v != 0)
            }
            EE_UNITS_CU_HERO_COUNT => crate::units::player::refs_of(owner(unit)).map_or(0, |refs| {
                crate::units::player_econ::ee_units_player_virtual(
                    &refs,
                    EE_UNITS_PLAYER_HERO_COUNT,
                    null_mut(),
                    1,
                    1,
                    false,
                )
            }) as i32 as i64,
            EE_UNITS_CU_UNIT_IS_HUMAN => human(owner(a)),
            EE_UNITS_CU_PLAYER_IS_HUMAN => human(owner(unit)),
            EE_UNITS_CU_EE_PLAYER => owner(a) as i64,
            // the player's objects record
            EE_UNITS_CU_OFF_MAP_INFO => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let lists =
                    unsafe { ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(owner(a)) as usize) }
                        .mLists
                        .as_ptr();
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                crate::units::player_lists::ee_units_off_map_info(unsafe { mut_at(lists as usize) }, a) as usize as i64
            }
            EE_UNITS_CU_SET_OFF_MAP_REASON => {
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                unsafe { mut_at::<crate::units::player_lists::EeUnitsOffMapInfo>(a as usize) }.mReason = b as i32;
                0
            }
            EE_UNITS_CU_ACTIVE_GROUP_HAS => i64::from(crate::units::group_host::ee_units_group_contains(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(owner(unit)) as usize) }
                    .mActiveGroup
                    .cast(),
                p(a),
            )),
            EE_UNITS_CU_PLAYER_VIEWS => i64::from(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(b as u64) as usize) }
                    .mViewedUnit
                    .raw() as u64
                    == a,
            ),
            EE_UNITS_CU_PLAYER_SELECTED_VIEWS => i64::from(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(b as u64) as usize) }
                    .mSelectedViewedUnit
                    .raw() as u64
                    == a,
            ),
            EE_UNITS_CU_DESELECT => {
                crate::units::group_host::selection_call(owner(unit), 7, (a, 0), &[], (false, false));
                0
            }
            EE_UNITS_CU_PLAYER_UPDATE_SELECTION => {
                crate::units::group_host::selection_call(b as u64, 0, (0, 0), &[], (true, false));
                0
            }
            EE_UNITS_CU_PLAYER_CLEAR_SELECTED_VIEWED => {
                crate::units::player_body::game::ee_units_player_body(
                    p(b as u64),
                    crate::units::player_body::EE_UNITS_PLAYER_DO_SET_SELECTED_VIEWED,
                    0,
                    0,
                    0,
                    0.0,
                );
                0
            }
            EE_UNITS_CU_NUM_TOWNS => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let lists = unsafe {
                    ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(owner(unit)) as usize)
                }
                .mLists
                .as_ptr();
                crate::units::player_lists::ee_units_lists_len(
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at(lists as usize) },
                    crate::units::player_lists::EE_UNITS_LISTS_TOWNS,
                ) as u32 as i64
            }
            EE_UNITS_CU_TOWN_AT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let lists = unsafe {
                    ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(objects(owner(unit)) as usize)
                }
                .mLists
                .as_ptr();
                crate::units::player_lists::ee_units_lists_at(
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at(lists as usize) },
                    crate::units::player_lists::EE_UNITS_LISTS_TOWNS,
                    b as u32 as usize,
                ) as i64
            }
            // the class's members (uck_dispatch.rs)
            EE_UNITS_CU_IS_LAND_BUILDING => class_test(EE_UNITS_BODY_IS_LAND_BUILDING, class(unit)),
            EE_UNITS_CU_PART_IS_LAND_BUILDING => class_test(EE_UNITS_BODY_IS_LAND_BUILDING, class(a)),
            EE_UNITS_CU_FLIES_OVER => class_test(EE_UNITS_BODY_FLIES_OVER, the_class()),
            EE_UNITS_CU_CLASS_IS_AIRCRAFT => is_aircraft(the_class()),
            // the area-effect lists' sizes (the record's)
            EE_UNITS_CU_AFFECTING_SIZE | EE_UNITS_CU_AFFECTING_COUNT => {
                with_unit(unit, |u| u.complex.mAffectingAreaEffects.len() as i64).unwrap_or(0)
            }
            EE_UNITS_CU_AREA_EFFECTS_SIZE | EE_UNITS_CU_AREA_EFFECT_COUNT => {
                with_unit(unit, |u| u.complex.mAreaEffects.len() as i64).unwrap_or(0)
            }
            EE_UNITS_CU_WORLD_CLEARING => world_clearing(),
            EE_UNITS_CU_SCENARIO_GAME => scenario_game(),
            EE_UNITS_CU_RANDOM => i64::from(crate::units::uc_view::physics_generate().to_bits()),
            // the unit sets (app unit_sets.rs)
            EE_UNITS_CU_UNIT_SET => crate::app::unit_sets::ee_unit_sets_get(b as u32 as usize) as usize as i64,
            EE_UNITS_CU_SET_HAS_TYPE => i64::from(crate::app::unit_sets::ee_unit_set_contains(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::app::unit_sets::EeUnitSet>(a as usize) },
                unit_type(unit) as u32,
            )),
            EE_UNITS_CU_SET99_HAS_TYPE => {
                let set = crate::app::unit_sets::ee_unit_sets_get(99);
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                i64::from(crate::app::unit_sets::ee_unit_set_contains(
                    unsafe { ref_at(set as usize) },
                    unit_type(unit) as u32,
                ))
            }
            EE_UNITS_CU_SET_CONTAINS_UNIT => i64::from(crate::app::unit_sets::ee_unit_set_contains(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::app::unit_sets::EeUnitSet>(a as usize) },
                unit_type(b as u64) as u32,
            )),
            EE_UNITS_CU_INSURANCE_COVERS => {
                let set = b as i32 as u32 as usize;
                i64::from(crate::app::unit_sets::ee_unit_sets_contains(set, unit_type(unit) as u32))
            }
            // the unit's transport class (`EEUnitClassOfKind<EE_CLASS_KIND_TRANSPORT>`)
            EE_UNITS_CU_TRANSPORT_CLASS => transport_class(unit) as i64,
            EE_UNITS_CU_TRANSPORT_DOMAINS => i64::from(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(class_fields(unit) as usize)
                }
                .mDomains,
            ),
            EE_UNITS_CU_TRANSPORT_UNLOAD_RANGE => i64::from(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(class_fields(unit) as usize)
                }
                .mUnloadRange
                .to_bits(),
            ),
            EE_UNITS_CU_TRANSPORT_HAS_ROOM => {
                let complex_a = crate::units::rec::with_units(|units| {
                    units.get_by_handle(a).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit))
                });
                i64::from(crate::units::ucn_noted::ee_units_ucn_has_room(transport_class(unit), unit, complex_a))
            }
            // the effects (world effects.rs)
            EE_UNITS_CU_DISBAND_EFFECT => {
                // kGraphicEffectDisbandUnitEmitter, kept by its unit
                unit_effect(unit, graphic_effect(188), true);
                0
            }
            EE_UNITS_CU_TELEPORT_IN_EFFECT => {
                // kGraphicEffectCalamityTeleportIn
                unit_effect(a, graphic_effect(180), false);
                0
            }
            EE_UNITS_CU_T_CAPTURE_IN_REACH => {
                let tag = with_unit(unit, |u| u.complex.mWeaponTagPoint as u64 as u32).unwrap_or(0);
                crate::combat::cg_query::ee_combat_capture_read_of(
                    0,
                    crate::combat::cg_query::EE_COMBAT_HR_IN_REACH,
                    unit,
                    a,
                    i32::from(b != 0),
                    c as u32,
                    tag,
                    0,
                );
                0
            }
            EE_UNITS_CU_S_CAPTURE_CAN_REACH | EE_UNITS_CU_S_CAPTURE_BORDERING => {
                let func = if op == EE_UNITS_CU_S_CAPTURE_CAN_REACH {
                    crate::combat::cg_query::EE_COMBAT_XR_CAN_REACH_UNIT
                } else {
                    crate::combat::cg_query::EE_COMBAT_XR_BORDERING
                };
                crate::combat::cg_query::ee_combat_capture_read_of(1, func, unit, a, b as i32, 0, 0, 0);
                0
            }
            EE_UNITS_CU_S_REFERENCE_OTHER | EE_UNITS_CU_REFERENCE => {
                unit_reference(a);
                0
            }
            EE_UNITS_CU_REFERENCE_THIS => {
                unit_reference(unit);
                0
            }
            EE_UNITS_CU_S_ZERO_REFERENCES => {
                set_arena_holders(unit, 0);
                0
            }
            EE_UNITS_CU_UNIT_REFERENCE_COUNT => reference_count(a) as u64 as i64,
            EE_UNITS_CU_S_SIGHT_ON_HERE => sight_here(unit, true),
            EE_UNITS_CU_PART_SIGHT_OFF => sight_here(a, false),
            EE_UNITS_CU_PART_SIGHT_ON => sight_here(a, true),
            EE_UNITS_CU_SIGHT_ON => sight(unit, b, c, true),
            EE_UNITS_CU_SIGHT_OFF => sight(unit, b, c, false),
            EE_UNITS_CU_OTHER_IS_FOUNDATION => is_foundation(a),
            EE_UNITS_CU_IS_FOUNDATION_NOW => is_foundation(unit),
            EE_UNITS_CU_S_RESET_COMPLEX => {
                crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_RESET, p(unit), 1, 0, 0);
                0
            }
            EE_UNITS_CU_S_RESET_UNIT => {
                crate::units::eu_more::game::ee_units_eu_more(EE_UNITS_EUM_DO_RESET, p(unit), null_mut(), 0, 0);
                0
            }
            EE_UNITS_CU_S_FREE_NODE => {
                crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_FREE_NODE, p(unit), 0, 0, 0);
                0
            }
            EE_UNITS_CU_ACTION_CHANGED => {
                crate::units::uck_kinds::game::ee_units_uck_call(
                    EE_UNITS_UCK_DO_ACTION_CHANGED,
                    p(class(unit)),
                    p(unit),
                    0,
                    0,
                    0,
                    0.0,
                );
                0
            }
            EE_UNITS_CU_UNIT_ACTION_CHANGED => {
                crate::units::uck_kinds::game::ee_units_uck_call(
                    EE_UNITS_UCK_DO_ACTION_CHANGED,
                    p(class(a)),
                    p(a),
                    0,
                    0,
                    0,
                    0.0,
                );
                0
            }
            EE_UNITS_CU_KILL_PART => {
                let flags = i64::from(b != 0);
                if mark_dying_is_complex(a) {
                    crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_KILL, p(a), flags, 0, 0);
                } else {
                    crate::units::eu_body::game::ee_units_eu_body(EE_UNITS_EU_DO_KILL, p(a), flags, 0, 0);
                }
                0
            }
            EE_UNITS_CU_KILL_UNIT => {
                if mark_dying_is_complex(a) {
                    crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_KILL, p(a), 0, 0, 0);
                } else {
                    crate::units::eu_body::game::ee_units_eu_body(EE_UNITS_EU_DO_KILL, p(a), 0, 0, 0);
                }
                0
            }
            EE_UNITS_CU_UNIT_KILL => {
                crate::units::eu_body::game::ee_units_eu_body(EE_UNITS_EU_DO_KILL, p(unit), b & 7, 0, 0);
                0
            }
            EE_UNITS_CU_SET_COMMAND => {
                let cmd = crate::ids::ActionHandle::from_u64(find_action(unit, b as i32));
                with_unit_mut(unit, |u| u.complex.mCommand = cmd);
                0
            }
            EE_UNITS_CU_UNIT_REMOVE => {
                let foundation = with_unit(unit, |u| u.complex.mIsFoundation).unwrap_or(false);
                crate::units::eu_more::game::ee_units_eu_more(
                    EE_UNITS_EUM_DO_REMOVE,
                    p(unit),
                    null_mut(),
                    i64::from(foundation),
                    0,
                );
                0
            }
            EE_UNITS_CU_UNIT_LOAD_MEDIA => {
                crate::units::eu_more::game::ee_units_eu_more(
                    EE_UNITS_EUM_DO_LOAD_MEDIA,
                    p(unit),
                    null_mut(),
                    i64::from(b != 0),
                    0,
                );
                0
            }
            EE_UNITS_CU_ADD_DEAD_STATISTIC => {
                crate::units::player_rest::game::ee_units_dead_unit_statistic(unit) as i64
            }
            EE_UNITS_CU_UNIT_DEAD_STATISTIC => crate::units::player_rest::game::ee_units_dead_unit_statistic(a) as i64,
            EE_UNITS_CU_REMOVE_CLOAK_EFFECT => {
                crate::units::uu_cloak::game::ee_units_ck_body(EE_UNITS_CK_DO_REMOVE_CLOAK_EFFECT, unit, 0, 0, 0);
                0
            }
            EE_UNITS_CU_UNIT_SET_PLANET => {
                let id = crate::units::uu_cloak::game::ee_units_ck_body(EE_UNITS_CK_DO_LAND_CONTINENT_OF, a, 0, 0, 0);
                with_unit_mut(a, |u| u.complex.mPlanetID = id as u16);
                0
            }
            EE_UNITS_CU_RANDOM_POINT_AHEAD => {
                let mut out = [0.0f32; 2];
                let r = crate::units::landing::ee_units_random_point_ahead(unit, &mut out);
                fl[0] = out[0];
                fl[1] = out[1];
                i64::from(r)
            }
            EE_UNITS_CU_UNIT_SET_TRANSFORMATION => {
                // SetTransformation(t, true): the transformation's x and y (its last column)
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let t = unsafe { ref_at::<[[f32; 4]; 4]>(b as usize) };
                crate::units::u12a_small::game::ee_units_cu_tiny(
                    EE_UNITS_CU_T_DO_SET_TRANSFORMATION,
                    p(a),
                    b as usize as *mut c_void,
                    1,
                    0,
                    t[0][3],
                    t[1][3],
                    0.0,
                );
                0
            }
            EE_UNITS_CU_PART_SET_AWAY => {
                let z = location(a)[2];
                crate::units::u12a_small::game::ee_units_cu_tiny(
                    EE_UNITS_CU_T_DO_SET_LOCATION,
                    p(a),
                    null_mut(),
                    1,
                    0,
                    -10000.0,
                    -10000.0,
                    z,
                );
                0
            }
            EE_UNITS_CU_IN_REACH_OF => crate::units::u12a_small::game::ee_units_cu_tiny(
                EE_UNITS_CU_T_DO_IS_IN_REACH,
                p(a),
                p(unit),
                0,
                0,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_CU_GET_POSITION => {
                let l = location(unit);
                fl[..3].copy_from_slice(&l);
                0
            }
            EE_UNITS_CU_DISTANCE_SQUARED_TO_TILE => {
                let m = with_unit(unit, |u| u.physical_model.location.m).unwrap_or([[0.0; 4]; 4]);
                let d = crate::units::u12a_small::game::cu_distance_squared_to_tile(&m, b as i32, c as i32);
                i64::from(d.to_bits())
            }
            // units round 20: the statements that called a former virtual or a one-call member
            EE_UNITS_CU_DEREFERENCE => {
                unit_dereference(a);
                0
            }
            EE_UNITS_CU_UNIT_CONTAINER_DEREFERENCE => {
                let container = crate::units::rec::with_units(|units| {
                    units.get_by_handle(a).map_or(0, |u| units.handle_of_opt(u.complex.mContainer))
                });
                unit_dereference(container);
                0
            }
            // `mHolder->ReleaseHeld(this)`
            EE_UNITS_CU_HOLDER_RELEASE => {
                let holder = crate::units::rec::with_units(|units| {
                    units.get_by_handle(unit).map_or(0, |u| units.handle_of_opt(u.complex.mHolder))
                });
                crate::units::cu_body::game::ee_units_cu_body(
                    EE_UNITS_CU_DO_RELEASE_HELD,
                    p(holder),
                    unit as i64,
                    0,
                    0,
                );
                0
            }
            // `UnloadCargoAt(index b, location a)`: the unloaded unit
            EE_UNITS_CU_UNLOAD_CARGO_AT | EE_UNITS_CU_UNLOAD_CARGO_AT_INDEX => {
                crate::units::cu_body::game::ee_units_cu_body(
                    EE_UNITS_CU_DO_UNLOAD_CARGO_AT,
                    p(unit),
                    b as u32 as i64,
                    a as i64,
                    0,
                )
            }
            EE_UNITS_CU_UNIT_FREE_NODE => {
                crate::world::game_hooks::rts_free_node(unit);
                0
            }
            EE_UNITS_CU_S_RESET => {
                crate::world::game_hooks::rts_reset(unit);
                0
            }
            EE_UNITS_CU_UNIT_COPY_FROM => {
                crate::units::eu_more::game::ee_units_eu_more(EE_UNITS_EUM_DO_COPY_FROM, p(unit), p(a), 0, 0);
                0
            }
            // `EEUnit::Init(class a (0: the unit's), player b)`
            EE_UNITS_CU_UNIT_INIT => {
                let class = if a != 0 { a } else { class(unit) };
                crate::units::eu_more::game::ee_units_eu_more(EE_UNITS_EUM_DO_INIT_COMPLEX, p(unit), p(class), 0, b);
                0
            }
            // EEUnit::GetChecksum's 0; the area-effect lists' items after their Clear: empty
            EE_UNITS_CU_UNIT_CHECKSUM | EE_UNITS_CU_AFFECTING_ITEMS_CLEAR | EE_UNITS_CU_AREA_EFFECTS_ITEMS_CLEAR => 0,
            // `SetNextFrame(b)`
            EE_UNITS_CU_SET_NEXT_FRAME => {
                with_unit_mut(unit, |u| {
                    if u.complex.mNextFrame != b as i32 {
                        u.complex.mNextFrame = b as i32;
                    }
                });
                0
            }
            // `GetPosition(mLastMapPosition)` of the unit or of its part `a`
            EE_UNITS_CU_KEEP_MAP_POSITION | EE_UNITS_CU_PART_KEEP_MAP_POSITION => {
                let u_handle = if op == EE_UNITS_CU_KEEP_MAP_POSITION { unit } else { a };
                with_unit_mut(u_handle, |u| {
                    let m = &u.physical_model.location.m;
                    u.complex.mLastMapPosition = ee_base::math::types::Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] };
                });
                0
            }
            EE_UNITS_CU_SHUTDOWN => i64::from(ee_base::util::system::ee_util_shutdown_in_progress()),
            // `ee_units_uck_sound(class, this, sound a, &f[0], &f[1], &f[2])`
            EE_UNITS_CU_SOUND_PARAMETERS => {
                let [v, pa, pi, ..] = fl;
                crate::units::uck_dispatch::game::ee_units_uck_sound(p(class(unit)), p(unit), p(a), v, pa, pi);
                0
            }
            // `UMFloor(b's float)`, `UMFloatToLong(b's float)` (ee_base um.rs: the same rounding)
            EE_UNITS_CU_UM_FLOOR => i64::from(ee_base::math::um::floor(f32::from_bits(b as u32))),
            EE_UNITS_CU_FLOAT_TO_LONG => i64::from(ee_base::math::um::lrintf(f32::from_bits(b as u32))),
            // cu_dump.rs's lines (`a` the dump's file)
            EE_UNITS_CU_DUMP_ACTION => {
                let t = crate::world::WorldRead::begin();
                let kind = crate::units::rec::unit_view(&t, unit).map_or(0, |u| u.command_type());
                // SAFETY: a live C string (host contract, unverified: census-laundering.md)
                let name_bytes =
                    unsafe { cstr_bytes_at(crate::units::script::ee_units_script_action_name(kind) as usize) };
                let line = format!(
                    "OUT OF SYNCH DUMP:  Action:             {}({})\n",
                    String::from_utf8_lossy(&name_bytes),
                    kind as u32 as i32
                );
                put(a, &line)
            }
            EE_UNITS_CU_DUMP_NO_GROUP => put(a, "OUT OF SYNCH DUMP:  This unit has no active group\n"),
            EE_UNITS_CU_DUMP_GOALS => put(a, "OUT OF SYNCH DUMP:  **************    GOALS        *************\n"),
            EE_UNITS_CU_DUMP_LOCATION => put(a, &format!("OUT OF SYNCH DUMP:  Goal Location (x): {}\n", f6(fl[0])?)),
            EE_UNITS_CU_DUMP_LOCATION_Y => put(a, &format!("OUT OF SYNCH DUMP:  Goal Location (y): {}\n", f6(fl[1])?)),
            EE_UNITS_CU_DUMP_LOCATION_Z => put(a, &format!("OUT OF SYNCH DUMP:  Goal Location (z): {}\n", f6(fl[2])?)),
            EE_UNITS_CU_DUMP_AUTO_WAYPOINT => put(a, "OUT OF SYNCH DUMP:  Location Goal Is An AutoWaypoint\n"),
            EE_UNITS_CU_DUMP_NOT_AUTO_WAYPOINT => put(a, "OUT OF SYNCH DUMP:  Location Goal Is Not An AutoWaypoint\n"),
            EE_UNITS_CU_DUMP_GOAL_STATE => {
                let goal = with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as usize)
                    .unwrap_or(0);
                let kind = crate::units::goal_obj::goal_kind_at(goal);
                put(a, &format!("OUT OF SYNCH DUMP:  Current Goal:\t{:6}\n", kind as i32))
            }
            EE_UNITS_CU_DUMP_AREA_HEADER => {
                put(a, "OUT OF SYNCH DUMP:  **************************** Unit Area Effects ********************\n\n")
            }
            EE_UNITS_CU_DUMP_AFFECTING_HEADER => put(
                a,
                "OUT OF SYNCH DUMP:  **************************** Unit Area Effects Affected By ********************\n",
            ),
            EE_UNITS_CU_DUMP_GENERATED_HEADER => put(
                a,
                "\nOUT OF SYNCH DUMP:  **************************** Unit Area Effects Generated ********************\n",
            ),
            // units round 21 (fork C): the statements whose callee is Rust (host_fwd.rs)
            _ => return crate::units::host_fwd::cu(op, unit, a, b, c, fl),
        })
    }
}
