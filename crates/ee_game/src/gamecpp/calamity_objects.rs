//! The calamity objects' own bodies (game core lane, round 7): EECalamity (its construction, release, reset, sounds,
//! units and out-of-sync dump; EECalamity.cpp 0xacb75..0xadcd9), EECalamityManager (the classes' load, the casts'
//! creation, the active list's start, update and stop; EECalamityManager.cpp 0xadf97..0xaebb7), EECalamityClass
//! (its media lists, Initialize, the run's parameters, Reset, the sound, the cast tests' entry, the volcano's random
//! location; EECalamityClass.cpp 0xadcd9..0xadf97), the contagion functors' Infect, Cure and Apply
//! (EEContagionManager.cpp) and the cast tests' host (EECalamityCast.cpp). The decisions were Rust already (ee_sim
//! tech calamity_class.rs, calamity_record.rs, contagion_functor.rs, calamity_cast.rs); these are the orders of the
//! C++ calls around them, each a case of EEGameOps.cpp.
//!
//! The capture records (CALT, CALW, CALS, CALU, CALK, CCAS, CONT) are written by the calls the C++ made, in its order.

// the C++'s own casts (`long` and `unsigned long` are 32-bit here, 64-bit on LP64), literals, products and
// loops, kept as written
#![allow(
    clippy::unnecessary_cast,
    clippy::excessive_precision,
    clippy::approx_constant,
    clippy::neg_multiply,
    clippy::assign_op_pattern,
    clippy::needless_range_loop,
    clippy::too_many_arguments
)]
// the C++'s own tests, kept as written
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::bool_comparison)]

use std::ffi::{c_void, CString};

use ee_base::math::types::Ge3DPoint;
use ee_base::math::um::{floor, um_cos};
use ee_sim::tech::calamity_cast::{EeCalamityCast, EeCalamityCastMode};
use ee_sim::tech::calamity_class::{
    self as cc, EeCalamityClassFields, EeCalamityClassMedia, EeCalamityData, EeCalamityReset,
};
use ee_sim::tech::calamity_record::EeCalamityFields;
use ee_sim::tech::calamity_update::{EeCalamityCall, EeCalamityOp, EeCalamityReply, EeCalamityState};
use ee_sim::tech::contagion_functor::EeContagionFunctorFields;
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

use super::{cptr, h, hf, pa, ptr, O, P};
use crate::gamecpp::calamity_capture as cap;

/// `kCalamityVolcano`, `kCalamitySpecialAttack`; the effect kind `kEffectDamaged`; the action `kActionIdle`.
const CAL_O_VOLCANO: i32 = 9;
const CAL_O_SPECIAL_ATTACK: i32 = 18;
const CAL_O_EFFECT_DAMAGED: i64 = 0x3e;
const CAL_O_ACTION_IDLE: i64 = 5000;
/// `kTerrainSpace` (EETerrainKinds).
const CAL_O_TERRAIN_SPACE: i32 = 0xc;

// ---- the records

fn cal<'a>(c: P) -> &'a mut EeCalamityFields {
    // SAFETY: a live calamity's record, used before the next C++ call
    unsafe { &mut *crate::gamecpp::records::cal_fields(c) }
}

fn klass<'a>(kl: P) -> &'a mut EeCalamityClassFields {
    // SAFETY: a live class's record, as cal
    unsafe { &mut *super::records::kl_fields(kl) }
}

fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's record, as cal
    unsafe { &mut *crate::gamecpp::records::un_rts(u) }
}

fn uf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::un_fields(u) }
}

fn cxf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::cx_fields(cx) }
}

fn ucf<'a>(uc: P) -> &'a EeUnitsUnitClassFields {
    // SAFETY: as rts
    unsafe { &*crate::gamecpp::records::uc_fields(uc) }
}

/// `EEContagionFunctor`, Rust-owned (game core round 25; was a C++ class over the record): its numbers, then its
/// effects (the fire's burning effect, referenced, or the mind control's effect; the area effect's target effect; its
/// hit effect).
#[repr(C)]
pub struct ContagionFunctor {
    pub fields: EeContagionFunctorFields,
    pub effects: [P; 3],
}

fn fobj<'a>(fu: P) -> &'a mut ContagionFunctor {
    // SAFETY: a live functor (made by `functor_new`), used before the next C++ call
    unsafe { &mut *(fu as *mut ContagionFunctor) }
}

pub(crate) fn functor<'a>(fu: P) -> &'a mut EeContagionFunctorFields {
    &mut fobj(fu).fields
}

/// The functor's effect `i` (0: `mEffect`, 1: `mEffect2`, 2: `mEffect3`).
pub(crate) fn functor_effect(fu: P, i: usize) -> P {
    fobj(fu).effects[i]
}

fn player_id(pl: P) -> u32 {
    // SAFETY: a live player's record
    unsafe { (*crate::gamecpp::records::pl_rts(pl)).mPlayerID }
}

fn enemy(pl: P, other: u32) -> u32 {
    // SAFETY: as player_id
    unsafe { (*crate::gamecpp::records::pl_saved(pl)).mEnemies[other as usize] }
}

fn complex(u: P) -> P {
    crate::gamecpp::records::complex_of(u)
}

fn unit_class(u: P) -> P {
    crate::gamecpp::records::unit_class(u)
}

fn unit_player(u: P) -> P {
    crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize
}

fn target(c: P) -> P {
    super::records::cal_links(c).mTargetUnit as P
}

fn caster(c: P) -> P {
    super::records::cal_links(c).mCasterUnit as P
}

/// The calamity's sound node member (`mSecondarySound` or `mSound`).
fn sound_slot<'a>(c: P, secondary: bool) -> &'a mut *mut ee_sim::world::unit_fields::EeCxxSoundInstance {
    let l = super::records::cal_links(c);
    if secondary {
        &mut l.mSecondarySound
    } else {
        &mut l.mSound
    }
}

fn class_of(c: P) -> P {
    super::records::cal_links(c).mClass as P
}

fn target_location(c: P) -> Ge3DPoint {
    super::records::cal_links(c).mTargetLocation
}

fn effect_handle<'a>(c: P) -> &'a mut u32 {
    &mut super::records::cal_links(c).mEffectHandle.mValue
}

fn effects(kl: P) -> [P; 4] {
    [
        klass(kl).mGraphicEffect1 as P,
        klass(kl).mGraphicEffect2 as P,
        klass(kl).mGraphicEffect3 as P,
        klass(kl).mGraphicEffect4 as P,
    ]
}

/// The calamity's player: its caster's, nature's without one.
fn owner(c: P) -> P {
    let cs = caster(c);
    if cs != 0 {
        unit_player(cs)
    } else {
        crate::gamecpp::records::g_player(0)
    }
}

fn is_none32(id: u32) -> bool {
    id as u32 == u32::MAX
}

/// A file's text (the out-of-sync dumps).
fn puts(file: P, text: &str) {
    let t = CString::new(text).expect("no NUL");
    crate::gamecpp::crt_fputs(file, t.as_ptr());
}

// ---- EECalamity

/// `new EECalamity(class, caster)` (`with_class`) or `new EECalamity()`: the object Rust-made as its head (game core
/// round 25: the C++ class is its three records), six effect generations, the tile zero, then the constructor's body.
pub fn calamity_new(kl: P, caster_unit: P, with_class: bool) -> P {
    use core::ptr::null_mut as null;
    use ee_sim::tech::calamity_record::{EeCalamityLinks, EeCalamityTail, EeCalamityTile};
    let head = Box::new(ee_sim::world::heads::CalamityHead {
        fields: EeCalamityFields::default(),
        links: EeCalamityLinks {
            mTargetUnit: null(),
            mCasterUnit: null(),
            mClass: null(),
            mSound: null(),
            mSecondarySound: null(),
            mEffectHandle: Default::default(),
            mRectangle: Default::default(),
            mTargetLocation: Default::default(),
            mShakeLocation: Default::default(),
        },
        tail: EeCalamityTail { mEffectGeneration: vec![0; 6], mTilePlaceHolder1: EeCalamityTile::default() },
    });
    let c = Box::into_raw(head) as P;
    ee_gamecpp_calamity_construct(c as *mut c_void, kl as *mut c_void, caster_unit as *mut c_void, with_class);
    c
}

/// `delete calamity`: the destructor's body, the object freed (Vecs dropped automatically).
pub fn ee_gamecpp_calamity_delete(c: *mut c_void) {
    if c.is_null() {
        return;
    }
    ee_gamecpp_calamity_destruct(c);
    // SAFETY: made by `calamity_new` (the head is the whole object), deleted once
    drop(unsafe { Box::from_raw(c as *mut ee_sim::world::heads::CalamityHead) });
}

/// `EECalamity(class, caster)` (`with_class`) and `EECalamity()`: no units or sounds, Reset; the class, the caster
/// (referenced), the class's media for the caster's player (nature without a caster).
pub fn ee_gamecpp_calamity_construct(c: *mut c_void, kl: *mut c_void, caster_unit: *mut c_void, with_class: bool) {
    let c = c as P;
    super::records::cal_links(c).mTargetUnit = core::ptr::null_mut();
    super::records::cal_links(c).mCasterUnit = core::ptr::null_mut();
    super::records::cal_links(c).mSound = core::ptr::null_mut();
    super::records::cal_links(c).mSecondarySound = core::ptr::null_mut();
    ee_gamecpp_calamity_reset(c as *mut c_void);
    if !with_class {
        return;
    }
    super::records::cal_links(c).mClass = kl as *mut _;
    ee_gamecpp_calamity_set_unit(c as *mut c_void, caster_unit, false);
    let player =
        if !caster_unit.is_null() { unit_player(caster_unit as P) } else { crate::gamecpp::records::g_player(0) };
    media_steps(class_of(c), cc::EE_CALAMITY_MEDIA_LOAD, player, true);
}

/// `~EECalamity`: the sounds stopped, the class's media unloaded unless it has a caster id but no caster unit, the
/// units released.
pub fn ee_gamecpp_calamity_destruct(c: *mut c_void) {
    let c = c as P;
    ee_gamecpp_calamity_stop_sound(c as *mut c_void, false);
    ee_gamecpp_calamity_stop_sound(c as *mut c_void, true);
    if is_none32(cal(c).mOriginatingUnitID) || caster(c) != 0 {
        media_steps(class_of(c), cc::EE_CALAMITY_MEDIA_UNLOAD, owner(c), false);
    }
    ee_gamecpp_calamity_reset(c as *mut c_void);
}

/// `StopSound` (`secondary` false) and `StopSecondarySound`: the sound stopped and released.
pub fn ee_gamecpp_calamity_stop_sound(c: *mut c_void, secondary: bool) {
    let c = c as P;
    let node = *sound_slot(c, secondary) as P;
    if node != 0 {
        crate::gamecpp::gameops_direct::sound_stop(node, &[0], &[]);
        ee_gamecpp_calamity_release_sound(c as *mut c_void, secondary);
    }
}

/// `ReleaseSound` and `ReleaseSecondarySound`: the sound released without stopping it.
pub fn ee_gamecpp_calamity_release_sound(c: *mut c_void, secondary: bool) {
    let c = c as P;
    let node = *sound_slot(c, secondary) as P;
    if node != 0 {
        crate::gamecpp::gameops_direct::node_dereference(node, &[], &[]);
    }
    *sound_slot(c, secondary) = core::ptr::null_mut();
}

/// `Reset`: no class, target or caster (both released), the sounds released, the effect generations and handle
/// zeroed, the numbers a new calamity's (ee_tech calamity_record.rs reset).
pub fn ee_gamecpp_calamity_reset(c: *mut c_void) {
    let c = c as P;
    super::records::cal_links(c).mClass = core::ptr::null_mut();
    if target(c) != 0 {
        super::app_direct::unit_dereference(target(c));
        super::records::cal_links(c).mTargetUnit = core::ptr::null_mut();
    }
    if caster(c) != 0 {
        super::app_direct::unit_dereference(caster(c));
        super::records::cal_links(c).mCasterUnit = core::ptr::null_mut();
    }
    for g in super::records::cal_tail(c).mEffectGeneration.iter_mut().take(6) {
        *g = 0;
    }
    ee_gamecpp_calamity_release_sound(c as *mut c_void, false);
    ee_gamecpp_calamity_release_sound(c as *mut c_void, true);
    *effect_handle(c) = 0;
    ee_sim::tech::calamity_record::reset(cal(c));
}

/// The C `%6.6f` (width 6, precision 6).
fn f6(x: f32) -> String {
    format!("{:6.6}", x as f64)
}

/// `DumpOutOfSynch`: the calamity's state in the out-of-sync dump.
pub fn ee_gamecpp_calamity_dump(c: *mut c_void, file: *mut c_void) {
    let (c, file) = (c as P, file as P);
    let f = *cal(c);
    let at = target_location(c);
    let tile = super::records::cal_tile(c);
    let class_enum = klass(class_of(c)).mClassEnum;
    let d = "OUT OF SYNCH DUMP:  Calamity";
    let b = |v: bool| (v == true) as i32;
    let mut s = format!("\n{d} Class is {class_enum}\n");
    s += &format!("{d} Target Location X: {}\n", f6(at.x));
    s += &format!("{d} Target Location Y: {}\n", f6(at.y));
    s += &format!("{d} Target Location Z: {}\n", f6(at.z));
    s += &format!("{d} Tile Int PlaceHolder1 X: {}\n", tile[0] as i32);
    s += &format!("{d} Tile Int PlaceHolder1 Y: {}\n", tile[1] as i32);
    s += &format!("{d} Integer PlaceHolder1 {}\n", f.mIntPlaceHolder1);
    s += &format!("{d} Integer PlaceHolder2 {}\n", f.mIntPlaceHolder2);
    s += &format!("{d} Target Unit ID #{:08x}\n", f.mTargetUnitID);
    s += &format!("{d} Caster Unit ID #{:08x}\n", f.mOriginatingUnitID);
    s += &format!("{d} Player Number {}\n", f.mPlayerNumber as i32);
    s += &format!("{d} Bool PlaceHolder 1 has a value of {}\n", b(f.mBoolPlaceHolder1));
    s += &format!("{d} Bool PlaceHolder 2 has a value of {}\n", b(f.mBoolPlaceHolder2));
    s += &format!("{d} Bool Initialized has a value of {}\n", b(f.mInitialized));
    s += &format!("{d} Bool HasTargetLocation has a value of {}\n", b(f.mHasTargetLocation));
    s += &format!("{d} Bool HasTargetUnit has a value of {}\n", b(f.mHasTargetUnit));
    s += &format!("{d} Float PlaceHolder 1 is {}\n", f6(f.mFloatPlaceHolder1));
    s += &format!("{d} Float PlaceHolder 2 is {}\n", f6(f.mFloatPlaceHolder2));
    s += &format!("{d} Height is {}\n", f6(f.mHeight));
    s += &format!("{d} Discrete Update Time is {}\n", f6(f.mDiscreteUpdateTime));
    s += &format!("{d} Time Elapsed Since Last Update is {}\n", f6(f.mTimeElapsedSinceLastUpdate));
    puts(file, &s);
}

/// `GetDiscreteUpdates`: the whole discrete update periods elapsed; the remainder kept.
pub fn ee_gamecpp_calamity_discrete_updates(c: *mut c_void) -> u32 {
    let f = cal(c as P);
    let d = ee_sim::tech::ffi::ee_calamity_discrete_updates(f.mTimeElapsedSinceLastUpdate, f.mDiscreteUpdateTime);
    cal(c as P).mTimeElapsedSinceLastUpdate = d.elapsed;
    d.updates as u32
}

/// `PlaySound`: the class's.
pub fn ee_gamecpp_calamity_play_sound(c: *mut c_void) {
    let c = c as P;
    if class_of(c) != 0 {
        ee_gamecpp_calamity_class_play_sound(class_of(c) as *mut c_void, c as *mut c_void);
    }
}

/// `SetCasterUnit` (`target` false) and `SetTargetUnit`: the reference and the unit's id moved to it (-1 when
/// cleared); a target also sets whether the calamity has one.
pub fn ee_gamecpp_calamity_set_unit(c: *mut c_void, u: *mut c_void, is_target: bool) {
    let (c, u) = (c as P, u as P);
    let slot = |c: P| {
        let l = super::records::cal_links(c);
        if is_target {
            &mut l.mTargetUnit
        } else {
            &mut l.mCasterUnit
        }
    };
    let old = *slot(c) as P;
    if old != 0 {
        super::app_direct::unit_dereference(old);
        if is_target {
            cal(c).mTargetUnitID = !0;
        } else {
            cal(c).mOriginatingUnitID = !0;
        }
    }
    *slot(c) = u as *mut _;
    if u != 0 {
        crate::gamecpp::unit_reference(u);
        let id = rts(u).mUnitID;
        if is_target {
            cal(c).mTargetUnitID = id;
        } else {
            cal(c).mOriginatingUnitID = id;
        }
    }
    if is_target {
        cal(c).mHasTargetUnit = target(c) != 0;
    }
}

/// `SetSound` (`secondary` false) and `SetSecondarySound`: the current one stopped, the new one kept referenced.
pub fn ee_gamecpp_calamity_set_sound(c: *mut c_void, node: *mut c_void, secondary: bool) {
    let (c, node) = (c as P, node as P);
    ee_gamecpp_calamity_stop_sound(c as *mut c_void, secondary);
    *sound_slot(c, secondary) = node as *mut _;
    if node != 0 {
        crate::gamecpp::gameops_direct::node_reference(node, &[], &[]);
    }
}

// ---- the world's contagion manager

/// `gWorld.GetContagionManager()->mRust` (the world's calamity helper's contagion manager; `mRust` is its only
/// member).
pub fn contagion_rust<'a>() -> &'a mut ee_sim::tech::contagion_store::EeContagionManager {
    let helper = super::records::world(super::records::g_world()).mCalamityHelper as P;
    super::persist_parts::pch(helper).contagion_manager()
}

/// `GetContagionHelper(id)` (NULL for none).
pub fn contagion_helper(id: i32) -> P {
    contagion_rust().helper_mut(id).map_or(0, |h| h as *mut ee_sim::tech::contagion_store::EeContagionHelper as P)
}

/// `CreateContagionHelper(functor, calamity, target)`: the new id.
pub fn contagion_create(functor: P, c: P, target: P) -> i32 {
    contagion_rust().create(&mut ee_sim::tech::contagion_store_ffi::CppWorld, functor as u64, c as u64, target as u64)
}

// ---- EECalamityManager

/// The manager (`USingleton<EECalamityManager>::GetInstance()`), as the C++ last handed it to Rust: the classes' load
/// at start-up and every tick's update pass it; 0 before the first, and after the shutdown deleted it.
static MANAGER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The calamity manager (0 if the C++ has not handed it over yet).
pub fn calamity_manager() -> P {
    MANAGER.load(std::sync::atomic::Ordering::Relaxed)
}

/// Returns the Rust-owned calamity manager, allocating it on first use (`USingleton<EECalamityManager>::GetInstance`).
pub fn calamity_manager_get_or_init() -> P {
    let cur = MANAGER.load(std::sync::atomic::Ordering::Relaxed);
    if cur != 0 {
        return cur;
    }
    let boxed = Box::new(ee_sim::tech::calamity_record::EeCalamityManagerFields::default());
    let ptr = Box::into_raw(boxed) as P;
    MANAGER.store(ptr, std::sync::atomic::Ordering::Relaxed);
    ptr
}

/// Destroys the Rust-owned calamity manager (`USingleton<EECalamityManager>::DestroyInstance`).
pub fn calamity_manager_destroy() {
    let ptr = MANAGER.swap(0, std::sync::atomic::Ordering::Relaxed);
    if ptr != 0 {
        // SAFETY: allocated by `calamity_manager_get_or_init`.
        unsafe { drop(Box::from_raw(ptr as *mut ee_sim::tech::calamity_record::EeCalamityManagerFields)) };
    }
}

/// The manager deleted (the shutdown's `USingleton<EECalamityManager>::DestroyInstance`).
pub fn calamity_manager_forget() {
    MANAGER.store(0, std::sync::atomic::Ordering::Relaxed);
}

fn keep_manager(m: P) {
    MANAGER.store(m, std::sync::atomic::Ordering::Relaxed);
}

/// The manager's record (`EeCalamityManagerFields`, its first base: the record is at its address).
pub fn mgr<'a>(m: P) -> &'a mut ee_sim::tech::calamity_record::EeCalamityManagerFields {
    // SAFETY: the live manager, used before the next C++ call
    unsafe { &mut *(m as *mut ee_sim::tech::calamity_record::EeCalamityManagerFields) }
}

fn classes(m: P) -> u32 {
    mgr(m).mCalamityClasses.len() as u32
}

fn class_at(m: P, i: usize) -> P {
    mgr(m).mCalamityClasses[i] as P
}

fn active(m: P) -> usize {
    mgr(m).mCalamities.len()
}

fn active_at(m: P, i: usize) -> P {
    mgr(m).mCalamities[i] as P
}

fn active_push(m: P, c: P) {
    mgr(m).mCalamities.push(c as *mut _);
}

/// `new EECalamityClass`: every number 0, no effect, sound or functor (the class is its record).
fn class_new() -> P {
    // SAFETY: an all-zero record is the C++ constructor's (`EeCalamityClassFields()`: numbers, bools, NULLs)
    Box::into_raw(Box::new(unsafe { std::mem::zeroed::<EeCalamityClassFields>() })) as P
}

/// `delete class` (none when NULL): the class's own releases (its media list's destroy steps), the object freed.
fn class_delete(kl: P) {
    if kl == 0 {
        return;
    }
    media_steps(kl, cc::EE_CALAMITY_MEDIA_DESTROY, 0, false);
    // SAFETY: made by `class_new`, deleted once (the manager's list is emptied after)
    drop(unsafe { Box::from_raw(kl as *mut EeCalamityClassFields) });
}

/// `GetCalamityClass`: the class of the enum, NULL out of range.
pub fn ee_gamecpp_calamity_class_of(m: *mut c_void, class_enum: u32) -> *mut c_void {
    let m = m as P;
    if class_enum < classes(m) {
        class_at(m, class_enum as usize) as *mut c_void
    } else {
        std::ptr::null_mut()
    }
}

/// The class of the enum if its base is `kind` (the original's GetCalamityClass<T> dynamic_cast).
fn class_of_kind(m: P, class_enum: u32, kind: u32) -> P {
    let kl = ee_gamecpp_calamity_class_of(m as *mut c_void, class_enum) as P;
    if kl != 0 && cc::ee_calamity_class_target_kind(klass(kl).mClassEnum as i32) == kind {
        kl
    } else {
        0
    }
}

/// A new calamity of the class cast by the caster (referenced), at the location, Reset (the bases' CreateCalamity:
/// 0xae578, 0xb6f21, 0xb70cc).
fn new_calamity(kl: P, caster_unit: P, at: Option<Ge3DPoint>, target_unit: P) -> P {
    let c = calamity_new(kl, caster_unit, true);
    if target_unit != 0 {
        ee_gamecpp_calamity_set_unit(c as *mut c_void, target_unit as *mut c_void, true);
        let (x, y) = (rts(target_unit).mTileX, rts(target_unit).mTileY);
        super::records::cal_links(c).mTargetLocation = Ge3DPoint::new(x as f32, y as f32, 0.0);
    } else if let Some(at) = at {
        super::records::cal_links(c).mTargetLocation = at;
    }
    ee_gamecpp_calamity_class_reset(kl as *mut c_void, c as *mut c_void);
    c
}

/// `DestroyCalamities`: every active calamity stopped (CALT) and deleted (asserting that all were).
pub fn ee_gamecpp_calamity_destroy_all(m: *mut c_void) {
    let m = m as P;
    let n = active(m);
    for i in 0..active(m) {
        let c = active_at(m, i);
        cap::ee_gamecpp_capture_calamity_start(class_of(c) as *mut c_void, c as *mut c_void, true);
        // CALT (TEST ONLY): Stop
    }
    // DeleteVectorContents: each deleted, the list emptied (its storage freed: a std::vector's clear kept it)
    let list: Vec<P> = (0..active(m)).map(|i| active_at(m, i)).collect();
    for &c in &list {
        ee_gamecpp_calamity_delete(c as *mut c_void);
    }
    mgr(m).mCalamities = Vec::new();
    crate::gamecpp::gameops_direct::verify(0, &[(list.len() == n) as i64, 77], &[]);
}

/// `LoadCalamityClasses`: the class records read, each record's class (when its kind has one) created and
/// initialized; the record count's read result.
pub fn ee_gamecpp_calamity_load_classes(m: *mut c_void, file: *mut c_void) -> i32 {
    let (m, file) = (m as P, file as P);
    keep_manager(m);
    let mut count: u32 = 0;
    crate::gamecpp::gameops_direct::file_open_read(file, &[], &[]);
    let mut result = crate::gamecpp::gameops_direct::file_read_u_long(file, &[ptr(&mut count)], &[]) as i32;
    if result == 0 {
        mgr(m).mCalamityClasses.resize(count as usize, std::ptr::null_mut());
        for i in 0..count {
            let mut read: u32 = 0;
            // SAFETY: an all-zero record is a valid EeCalamityData (numbers and bools)
            let mut data: EeCalamityData = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<EeCalamityData>() as i64;
            result = super::db_text::file_read(file, ptr(&mut data) as usize as *mut u8, size as u32, &mut read) as i32;
            // the class of the record's kind (none for kinds 1, 2, 5, 6, 11, 12, unknown ones or a negative id)
            let kl =
                if data.mID >= 0 && cc::ee_calamity_class_target_kind(data.mClassEnum) != cc::EE_CALAMITY_TARGET_NONE {
                    class_new()
                } else {
                    0
                };
            if kl != 0 {
                unsafe { ee_gamecpp_calamity_class_initialize(kl as *mut c_void, &data) };
            }
            mgr(m).mCalamityClasses[i as usize] = kl as *mut _;
        }
    }
    crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
    result
}

/// A capture record (EESimCaptureRecord: the payload's bytes, committed whole; TEST ONLY).
struct Record(u32, Vec<u8>);

impl Record {
    fn new(tag: &[u8; 4]) -> Record {
        Record(u32::from_le_bytes(*tag), Vec::new())
    }
    fn i32(mut self, v: i32) -> Record {
        self.1.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn u32(mut self, v: u32) -> Record {
        self.1.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn f32(mut self, v: f32) -> Record {
        self.1.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn commit(self) {
        ee_sim::app::capture::commit(self.0, &self.1);
    }
}

fn capture_active() -> bool {
    ee_sim::app::capture::ee_app_capture_active()
}

fn capture_cast(kind: i64, class_enum: u32, caster_id: u32, target_id: u32, x: i32, y: i32, player: u32, ok: bool) {
    if capture_active() {
        // TEST ONLY (ee/EETechCapture.h)
        ee_sim::tech::capture_rec::ee_tech_capture_calamity(
            kind as i32,
            class_enum as u32,
            caster_id as u32,
            target_id as u32,
            x as i32,
            y as i32,
            player as u32,
            ok,
        );
    }
}

/// `CreateGlobalCalamity` (`kind` 0), `CreateLocationCalamity` (1, at the tile), `CreateUnitCalamity` (2, on the
/// target): a calamity of the class for the caster and player started; false if the class, tile, target or caster
/// does not exist.
pub fn ee_gamecpp_calamity_create(
    m: *mut c_void,
    kind: i32,
    class_enum: u32,
    caster_id: u32,
    target_id: u32,
    x: i32,
    y: i32,
    player: u32,
) -> bool {
    let m = m as P;
    let mut result = false;
    match kind {
        0 => {
            let kl = class_of_kind(m, class_enum, cc::EE_CALAMITY_TARGET_GLOBAL);
            if kl != 0 {
                let caster_unit = crate::gamecpp::gameops_direct::world_unit(0, &[caster_id as i64], &[]) as usize;
                if caster_unit != 0 {
                    let c = new_calamity(kl, caster_unit, None, 0);
                    cal(c).mPlayerNumber = player;
                    ee_gamecpp_calamity_add(m as *mut c_void, c as *mut c_void);
                    result = true;
                }
            }
            capture_cast(0, class_enum, caster_id, 0, 0, 0, player, result);
        }
        1 => {
            let kl = class_of_kind(m, class_enum, cc::EE_CALAMITY_TARGET_LOCATION);
            if kl != 0 {
                let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
                let caster_unit = crate::gamecpp::gameops_direct::world_unit(0, &[caster_id as i64], &[]) as usize;
                if tile != 0 && (caster_unit != 0 || is_none32(caster_id)) {
                    let z = crate::gamecpp::gameops_direct::tile_height_f(tile, &[], &[]) as f32;
                    let at = Ge3DPoint::new(x as f32 + 0.5, y as f32 + 0.5, z);
                    let c = new_calamity(kl, caster_unit, Some(at), 0);
                    cal(c).mPlayerNumber = player;
                    ee_gamecpp_calamity_add(m as *mut c_void, c as *mut c_void);
                    result = true;
                }
            }
            capture_cast(1, class_enum, caster_id, 0, x, y, player, result);
        }
        _ => {
            let kl = class_of_kind(m, class_enum, cc::EE_CALAMITY_TARGET_UNIT);
            if kl != 0 {
                let target_unit = crate::gamecpp::gameops_direct::world_unit(0, &[target_id as i64], &[]) as usize;
                let caster_unit = crate::gamecpp::gameops_direct::world_unit(0, &[caster_id as i64], &[]) as usize;
                if target_unit != 0 && (caster_unit != 0 || is_none32(caster_id)) {
                    let c = new_calamity(kl, caster_unit, None, target_unit);
                    cal(c).mPlayerNumber = player;
                    ee_gamecpp_calamity_add(m as *mut c_void, c as *mut c_void);
                    result = true;
                }
            }
            capture_cast(2, class_enum, caster_id, target_id, 0, 0, player, result);
        }
    }
    result
}

/// `DumpOutOfSynch`: every active calamity in the out-of-sync dump.
pub fn ee_gamecpp_calamity_dump_all(m: *mut c_void, file: *mut c_void) {
    let (m, file) = (m as P, file as P);
    puts(file, "OUT OF SYNCH DUMP:  ************************** CALAMITY MANAGER DUMP **************************\n\n");
    for i in 0..active(m) {
        ee_gamecpp_calamity_dump(active_at(m, i) as *mut c_void, file as *mut c_void);
    }
}

/// `GetCalamityIndex` (`classes` false) and `GetCalamityClassIndex`: the object's index in the list (written only
/// when it is there); false if absent.
///
/// # Safety
/// `out` valid.
pub unsafe fn ee_gamecpp_calamity_index(m: *mut c_void, object: *mut c_void, in_classes: bool, out: *mut i32) -> bool {
    let m = m as P;
    let n = if in_classes { classes(m) as usize } else { active(m) };
    for i in 0..n {
        let o = if in_classes { class_at(m, i) } else { active_at(m, i) };
        if o == object as P {
            // SAFETY: the caller's contract
            unsafe { *out = i as i32 };
            return true;
        }
    }
    false
}

/// `GetCalamityType`: the class's target kind (written only when the class exists); false if it does not.
///
/// # Safety
/// `out` valid.
pub unsafe fn ee_gamecpp_calamity_type(m: *mut c_void, class_enum: u32, out: *mut i32) -> bool {
    let kl = ee_gamecpp_calamity_class_of(m, class_enum) as P;
    if kl == 0 {
        return false;
    }
    // SAFETY: the caller's contract
    unsafe { *out = cc::ee_calamity_class_target_kind(klass(kl).mClassEnum as i32) as i32 };
    true
}

/// `GetOutOfSynchChecksum`: the sum of the active calamities' (a long, wrapping).
pub fn ee_gamecpp_calamity_checksum_all(m: *mut c_void) -> i32 {
    let m = m as P;
    let mut sum: i32 = 0;
    for i in 0..active(m) {
        sum = sum.wrapping_add(ee_gamecpp_calamity_checksum(active_at(m, i) as *mut c_void));
    }
    sum
}

/// `EECalamity::GetOutOfSynchChecksum` (ee_tech calamity_record.rs checksum).
pub fn ee_gamecpp_calamity_checksum(c: *mut c_void) -> i32 {
    let c = c as P;
    let at = target_location(c);
    let tile = super::records::cal_tile(c);
    ee_sim::tech::calamity_record::checksum(cal(c), [at.x, at.y, at.z], tile)
}

/// `IsCalamityActive`: a calamity of the class is active.
pub fn ee_gamecpp_calamity_is_active(m: *mut c_void, class_enum: i32) -> bool {
    let m = m as P;
    (0..active(m)).any(|i| klass(class_of(active_at(m, i))).mClassEnum == class_enum)
}

/// `LoadMedia` (`load`) and `UnloadMedia` of the class of the enum for the player.
pub fn ee_gamecpp_calamity_class_media(m: *mut c_void, pl: *mut c_void, class_enum: u32, load: bool) {
    let m = m as P;
    if !(class_enum < classes(m)) {
        return;
    }
    let kl = class_at(m, class_enum as usize);
    if kl != 0 {
        if load {
            media_steps(kl, cc::EE_CALAMITY_MEDIA_LOAD, pl as P, false);
        } else {
            media_steps(kl, cc::EE_CALAMITY_MEDIA_UNLOAD, pl as P, false);
        }
    }
}

/// `Restore`: the loaded calamities (`list`, the calamity chunk's; nulls skipped) replace the active ones; saves
/// before 0.30 drop kinds 7, 8 and 10 (not deleted).
pub fn calamity_restore(major: u32, minor: u32, list: &[P]) {
    let m = calamity_manager();
    ee_gamecpp_calamity_destroy_all(m as *mut c_void);
    for &c in list {
        if c != 0 {
            let e = klass(class_of(c)).mClassEnum;
            if (e != 7 && e != 8 && e != 10) || major != 0 || minor >= 30 {
                active_push(m, c);
            }
        }
    }
}

/// `AddCalamity`: the calamity started (CALT, CALS) and kept active, or deleted when it does not start (CALK on
/// its start).
pub fn ee_gamecpp_calamity_add(m: *mut c_void, c: *mut c_void) {
    let (m, c) = (m as P, c as P);
    let started = cap::ee_gamecpp_capture_calamity_start(class_of(c) as *mut c_void, c as *mut c_void, false); // CALT (TEST ONLY): Start
    if capture_active() {
        // TEST ONLY (ee/EETechCapture.h)
        Record::new(b"CALS")
            .i32(klass(class_of(c)).mClassEnum as i32)
            .u32(cal(c).mPlayerNumber as u32)
            .f32(cal(c).mTimeAlive)
            .u32(started as u32)
            .commit();
    }
    if started {
        active_push(m, c);
        cap::ee_gamecpp_capture_calamity_save(c as *mut c_void, (active(m) as i64 - 1) as u32);
    // CALK (TEST ONLY): each calamity at its start
    } else {
        ee_gamecpp_calamity_delete(c as *mut c_void); // releases its caster/target references and the media its ctor loaded
    }
}

/// `DestroyCalamityClasses`: the active calamities destroyed, every class deleted (asserting that all were).
pub fn ee_gamecpp_calamity_destroy_classes(m: *mut c_void) {
    let m = m as P;
    let n = classes(m);
    ee_gamecpp_calamity_destroy_all(m as *mut c_void);
    let list: Vec<P> = (0..n as usize).map(|i| class_at(m, i)).collect();
    for &kl in &list {
        class_delete(kl);
    }
    mgr(m).mCalamityClasses = Vec::new();
    crate::gamecpp::gameops_direct::verify(0, &[(list.len() as u32 == n) as i64, 690], &[]);
}

/// `Update`: every player's earthquake-shaken flag cleared, each active calamity updated (CALW, CALU, CALK) and the
/// ones that report 7 (done) stopped (CALT) and deleted.
pub fn ee_gamecpp_calamity_update_all(m: *mut c_void, elapsed: f32) {
    let m = m as P;
    keep_manager(m);
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    // SAFETY: the world's mNumPlayers
    let n = crate::gamecpp::records::world_rts(world).mNumPlayers;
    for i in 1..n {
        let pl = crate::gamecpp::records::world_player(world, i as usize);
        // SAFETY: the live player's record
        unsafe { (*crate::gamecpp::records::pl_fields(pl)).mEarthquakeShaken = false };
    }
    let mut i = 0;
    while i < active(m) {
        let c = active_at(m, i);
        let before = cal(c).mTimeAlive;
        let update = cap::ee_gamecpp_capture_calamity_update(class_of(c) as *mut c_void, c as *mut c_void, elapsed); // CALW (TEST ONLY)
        if capture_active() {
            // TEST ONLY (ee/EETechCapture.h)
            Record::new(b"CALU")
                .i32(klass(class_of(c)).mClassEnum as i32)
                .u32(cal(c).mPlayerNumber as u32)
                .f32(before)
                .f32(elapsed)
                .f32(cal(c).mTimeAlive)
                .f32(klass(class_of(c)).mLifeTime)
                .i32(update as i32)
                .commit();
        }
        cap::ee_gamecpp_capture_calamity_aged(c as *mut c_void, i as u32, before); // CALK (TEST ONLY)
        if update == 7 {
            let c = active_at(m, i);
            cap::ee_gamecpp_capture_calamity_start(class_of(c) as *mut c_void, c as *mut c_void, true); // CALT (TEST ONLY): Stop
            ee_gamecpp_calamity_delete(c as *mut c_void);
            mgr(m).mCalamities.remove(i);
        } else {
            i += 1;
        }
    }
}

/// `EECreateCalamityUnit`: a unit of the class at the transformation for the player (-1: the calamity's); NULL if
/// the class does not exist.
/// (was the C++ function's body, called back through EEGameOps.cpp's `CalCreateUnit`)
pub(crate) fn create_unit(c: P, unit_class_index: i32, t: P, player: i32) -> P {
    let mut number = cal(c).mPlayerNumber as i32;
    if player != -1 {
        number = player;
    }
    let class = crate::tech_tree::objects::class_at(unit_class_index as i64);
    if class == 0 {
        return 0;
    }
    crate::gamecpp::gameops_direct::uc_create_unit_at(class, &[t as i64, number as i64], &[]) as usize
}

// ---- EECalamityClass

/// `gUnitPicker.PickUnit(gMouse->mPosition, 0)`: the unit under the mouse, referenced (0 if none).
#[cfg(not(test))]
fn pick_unit_at_mouse() -> P {
    let position = super::records::g_mouse_rts().mPosition;
    // SAFETY: the live picker and a readable point (two floats)
    unsafe {
        super::picker::ee_gamecpp_picker_pick(
            super::picker::unit_picker() as *mut c_void,
            core::ptr::addr_of!(position) as *const f32,
            0,
            true,
        ) as P
    }
}

/// The tests have no C++ objects: a call is a bug of the test.
#[cfg(test)]
fn pick_unit_at_mouse() -> P {
    panic!("no C++ picker in the tests")
}

/// `GetDefaultTarget`: a unit class's: the id of the unit under the mouse, -1 if none; -1 for the others.
pub fn ee_gamecpp_calamity_class_default_target(kl: *mut c_void) -> i32 {
    let kl = kl as P;
    let mut id: i32 = -1;
    if cc::ee_calamity_class_target_kind(klass(kl).mClassEnum as i32) != cc::EE_CALAMITY_TARGET_UNIT {
        return id;
    }
    let u = pick_unit_at_mouse();
    if u != 0 {
        id = rts(u).mUnitID as i32;
        super::app_direct::unit_dereference(u);
    }
    id
}

/// One of the class's media lists (ee_tech calamity_class.rs media_step) for LoadMedia, UnloadMedia or the dtor.
fn media_steps(kl: P, list: u32, pl: P, on_demand: bool) {
    let fx = effects(kl);
    let class_enum = klass(kl).mClassEnum as i32;
    let load = list == cc::EE_CALAMITY_MEDIA_LOAD;
    let mut i = 0;
    loop {
        let step = cc::ee_calamity_class_media_step(class_enum, list, i);
        i += 1;
        if step == cc::EE_CALAMITY_STEP_END {
            break;
        }
        let index = klass(kl).mUnitClassIndex as i64;
        if (cc::EE_CALAMITY_STEP_EFFECT1..cc::EE_CALAMITY_STEP_EFFECT1 + 4).contains(&step) {
            let e = fx[(step - cc::EE_CALAMITY_STEP_EFFECT1) as usize];
            if list == cc::EE_CALAMITY_MEDIA_DESTROY {
                if e != 0 {
                    h(O::FwGeffDeref, e, &[]);
                }
            } else if e != 0 && load {
                h(O::FwGeffLoad, e, &[on_demand as i64]);
            } else if e != 0 {
                h(O::FwGeffUnload, e, &[]);
            }
        } else if list == cc::EE_CALAMITY_MEDIA_DESTROY {
            if step == cc::EE_CALAMITY_STEP_FUNCTOR {
                functor_delete(klass(kl).mFunctor as P);
                klass(kl).mFunctor = std::ptr::null_mut();
            } else if step == cc::EE_CALAMITY_STEP_SAMPLE && klass(kl).mSound as P != 0 {
                crate::gamecpp::gameops_direct::sound_unload_sample(klass(kl).mSound as P, &[], &[]);
            }
        } else if step == cc::EE_CALAMITY_STEP_SOUND || step == cc::EE_CALAMITY_STEP_SECONDARY_SOUND {
            let k = klass(kl);
            let sound = (if step == cc::EE_CALAMITY_STEP_SOUND { k.mSound } else { k.mSecondarySound }) as P;
            if sound != 0 && load {
                h(O::FxSoundObjectLoad, sound, &[]);
            } else if sound != 0 {
                h(O::FxSoundObjectUnload, sound, &[]);
            }
        } else if step == cc::EE_CALAMITY_STEP_UNIT_MEDIA && load {
            if on_demand == true {
                crate::gamecpp::gameops_direct::pl_load_class_media(pl, &[index], &[]);
            }
            crate::preload::set_unit_class_media(pl, index);
        } else if step == cc::EE_CALAMITY_STEP_UNIT_MEDIA {
            h(O::PlUnloadClassMedia, pl, &[index]);
        } else if step == cc::EE_CALAMITY_STEP_UNIT_BUTTONS && load {
            h(O::PlLoadButtons, pl, &[index]);
        } else if step == cc::EE_CALAMITY_STEP_UNIT_BUTTONS {
            h(O::PlUnloadClassButtons, pl, &[index]);
        }
    }
}

/// `~EECalamityClass` (`list` 2), `LoadMedia` (0) and `UnloadMedia` (1): the class's media list in its order.
pub fn ee_gamecpp_calamity_class_media_list(kl: *mut c_void, list: u32, pl: *mut c_void, on_demand: bool) {
    media_steps(kl as P, list, pl as P, on_demand);
}

/// `GetMedia`: the class's effects (whether set, duration, size, delay) and sounds for the Rust tables.
fn media(kl: P) -> EeCalamityClassMedia {
    let mut m = EeCalamityClassMedia::default();
    for (i, &e) in effects(kl).iter().enumerate() {
        if e == 0 {
            continue;
        }
        m.present |= cc::EE_CALAMITY_MEDIA_EFFECT1 << i;
        m.duration[i] = super::calamity_capture::gfx_effect(e).mDuration as u32;
        m.size[i] = crate::gamecpp::gameops_direct::gfx_effect_size_f(e, &[], &[]) as f32;
        m.time1[i] = super::calamity_capture::gfx_effect(e).mTime1 as u32;
    }
    if klass(kl).mSound as P != 0 {
        m.present |= cc::EE_CALAMITY_MEDIA_SOUND;
    }
    if klass(kl).mSecondarySound as P != 0 {
        m.present |= cc::EE_CALAMITY_MEDIA_SECONDARY_SOUND;
    }
    m
}

/// `Initialize`: the common fields, the class's effects and sounds fetched as it fetched them, its numbers, its
/// contagion functor (ee_tech calamity_class.rs).
///
/// # Safety
/// `data` is the class's db record.
pub unsafe fn ee_gamecpp_calamity_class_initialize(kl: *mut c_void, data: *const EeCalamityData) {
    let kl = kl as P;
    // SAFETY: the caller's contract
    let d = unsafe { *data };
    cc::initialize_base(klass(kl), &d);
    let ids = [
        d.mGraphicEffectID1,
        d.mGraphicEffectID2,
        d.mGraphicEffectID3,
        d.mGraphicEffectID4,
        d.mSoundID,
        d.mSecondarySoundID,
    ];
    for (i, &id) in ids.iter().enumerate() {
        if !cc::ee_calamity_class_fetches(cc::ee_calamity_class_get_mode(d.mClassEnum, i as u32), id) {
            continue;
        }
        if i < 4 {
            let e = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[id as i64], &[]) as usize;
            let k = klass(kl);
            *[&mut k.mGraphicEffect1, &mut k.mGraphicEffect2, &mut k.mGraphicEffect3, &mut k.mGraphicEffect4][i] =
                e as *mut _;
            if e != 0 {
                h(O::FwGeffRef, e, &[]);
            }
        } else if i == 4 {
            klass(kl).mSound =
                crate::gamecpp::gameops_direct::sound_object_get(0, &[id as i64], &[]) as usize as *mut _;
        } else {
            klass(kl).mSecondarySound =
                crate::gamecpp::gameops_direct::sound_object_get(0, &[id as i64], &[]) as usize as *mut _;
        }
    }
    let m = media(kl);
    cc::fill(klass(kl), &d, &m);
    let kind = cc::ee_calamity_class_functor_kind(d.mClassEnum);
    if kind != cc::EE_CALAMITY_FUNCTOR_NONE {
        klass(kl).mFunctor = functor_new(kl, kind) as *mut _;
    }
}

/// `Start` (`which` 0), `Stop` (1), `Update` (2): the class's parameters and sounds (ee_tech calamity_class.rs run),
/// the run in Rust over the run's host (calamity_io.rs `CalHost`).
pub fn ee_gamecpp_calamity_class_run(kl: *mut c_void, c: *mut c_void, which: u32, elapsed: f32) -> i32 {
    let (kl, c) = (kl as P, c as P);
    let mut m = media(kl);
    if which == cc::EE_CALAMITY_RUN_UPDATE {
        let variant = options_variant();
        m.quake_damage_factor = crate::gamecpp::gameops_direct::variant_quake_factor_f(0, &[variant], &[]) as f32;
    }
    let run = cc::run(klass(kl), &m, which);
    if which == cc::EE_CALAMITY_RUN_STOP && !run.runs {
        return 0;
    }
    let sound = if run.sounds & cc::EE_CALAMITY_RUN_SOUND != 0 { klass(kl).mSound as P } else { 0 };
    let secondary =
        if run.sounds & cc::EE_CALAMITY_RUN_SECONDARY_SOUND != 0 { klass(kl).mSecondarySound as P } else { 0 };
    super::calamity_io::class_run(which, kl, c, &run.params, [sound, secondary], elapsed)
}

/// The world's game variant (`mGameOptions.mVariant`).
fn options_variant() -> i64 {
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    // SAFETY: the world's options record
    unsafe { (*crate::gamecpp::records::world_options_at(world)).mVariant as i64 }
}

/// `Reset` of a new calamity: its placeholders (ee_tech calamity_class.rs reset), the time warp's target tile, the
/// fire's and the plague's contagion helper on the target.
pub fn ee_gamecpp_calamity_class_reset(kl: *mut c_void, c: *mut c_void) {
    let (kl, c) = (kl as P, c as P);
    let mut r = EeCalamityReset::default();
    let t = target(c);
    r.has_target = t != 0;
    if r.has_target && complex(t) != 0 {
        let cx = complex(t);
        r.target_tile_x = rts(cx).mTileX;
        r.target_tile_y = rts(cx).mTileY;
        r.target_hit_points = uf(cx).mHitPoints;
    }
    let f = *cal(c);
    r.bool1 = f.mBoolPlaceHolder1;
    r.bool2 = f.mBoolPlaceHolder2;
    r.float1 = f.mFloatPlaceHolder1;
    r.int1 = f.mIntPlaceHolder1;
    r.int2 = f.mIntPlaceHolder2;
    let tile = super::records::cal_tile(c);
    r.tile_x = tile[0] as i32;
    r.tile_y = tile[1] as i32;
    cc::reset(klass(kl).mClassEnum, &mut r);
    let f = cal(c);
    f.mBoolPlaceHolder1 = r.bool1;
    f.mBoolPlaceHolder2 = r.bool2;
    f.mFloatPlaceHolder1 = r.float1;
    f.mIntPlaceHolder1 = r.int1;
    f.mIntPlaceHolder2 = r.int2;
    super::records::cal_tail(c).mTilePlaceHolder1 =
        ee_sim::tech::calamity_record::EeCalamityTile { mX: r.tile_x as u32, mY: r.tile_y as u32 };
    if r.create_helper {
        let id = contagion_create(klass(kl).mFunctor as P, c, t);
        cal(c).mIntPlaceHolder1 = id as i32;
    }
}

/// The Windows `max(a, b)`: `(a > b) ? a : b`.
fn wmax(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// `UpdateSound`: the calamity's main or secondary sound for its target location with the falloff; a volume other
/// than -1 replaces the computed one (clamped to 0..1).
pub fn ee_gamecpp_calamity_class_update_sound(
    c: *mut c_void,
    sound: *mut c_void,
    volume: f32,
    falloff: f32,
    primary: bool,
) {
    let (c, sound) = (c as P, sound as P);
    let at = target_location(c);
    let node = *sound_slot(c, !primary) as P;
    if node == 0 {
        return;
    }
    let (mut vol, mut pan, mut pitch) = (0f32, 0f32, 0f32);
    let base = crate::gamecpp::gameops_direct::so_volume_f(sound, &[], &[]) as f32;
    hf(O::FxComputeSound, 0, &[cptr(&at), ptr(&mut vol), ptr(&mut pan), ptr(&mut pitch)], &[base, falloff]);
    if volume != -1.0 {
        vol = if 1.0 < volume { 1.0 } else { wmax(0.0, volume) };
    }
    crate::gamecpp::gameops_direct::so_set_params(node, &[], &[vol, pan, pitch]);
}

/// `PlaySound`: the earthquake's, hurricane's and volcano's looping main sound, the meteor storm's once at the
/// target (ee_tech calamity_class.rs sound_mode); nothing for the others.
pub fn ee_gamecpp_calamity_class_play_sound(kl: *mut c_void, c: *mut c_void) {
    let (kl, c) = (kl as P, c as P);
    let mode = cc::ee_calamity_class_sound_mode(klass(kl).mClassEnum as i32);
    let sound = klass(kl).mSound as P;
    if mode == cc::EE_CALAMITY_PLAY_NODE {
        let node = crate::gamecpp::gameops_direct::so_play_node(
            sound,
            &[],
            &[crate::gamecpp::gameops_direct::so_volume_f(sound, &[], &[]) as f32, 0.0, 1.0],
        ) as P;
        ee_gamecpp_calamity_set_sound(c as *mut c_void, node as *mut c_void, false);
        let n = super::records::cal_links(c).mSound as P;
        if n != 0 {
            crate::gamecpp::gameops_direct::node_dereference(n, &[], &[]);
        }
    } else if mode == cc::EE_CALAMITY_PLAY_AT_TARGET {
        let at = target_location(c);
        let (mut vol, mut pan, mut pitch) = (0f32, 0f32, 0f32);
        crate::gamecpp::gameops_direct::so_calamity_params(
            0,
            &[cptr(&at), ptr(&mut vol), ptr(&mut pan), ptr(&mut pitch)],
            &[crate::gamecpp::gameops_direct::so_volume_f(sound, &[], &[]) as f32],
        );
        crate::gamecpp::gameops_direct::so_play_once(sound, &[], &[vol, pan, pitch]);
    }
}

/// `CanCastAt`: the rules of the class's base (Rust, ee_tech calamity_cast.rs), recorded by the CCAS scope.
///
/// # Safety
/// `at` is the location (three floats).
pub unsafe fn ee_gamecpp_calamity_class_can_cast(
    kl: *mut c_void,
    cx: *mut c_void,
    at: *const [f32; 3],
    x: u32,
    y: u32,
    check: bool,
    target_unit: *mut c_void,
) -> i32 {
    let kl = kl as P;
    let kind = cc::ee_calamity_class_target_kind(klass(kl).mClassEnum as i32);
    let mode = if kind == cc::EE_CALAMITY_TARGET_GLOBAL {
        EeCalamityCastMode::Global
    } else if kind == cc::EE_CALAMITY_TARGET_LOCATION {
        EeCalamityCastMode::Location
    } else if klass(kl).mClassEnum == CAL_O_SPECIAL_ATTACK {
        EeCalamityCastMode::SpecialAttack
    } else {
        EeCalamityCastMode::Unit
    };
    // CCAS (TEST ONLY): an outermost call's result recorded (the scope counts the nesting of the overrides' calls)
    let outermost = cap::ee_gamecpp_capture_can_cast_enter();
    let result = can_cast_at(kl, mode, cx as P, x, y, check, target_unit as P);
    // SAFETY: the caller's location
    let recorded = unsafe {
        cap::ee_gamecpp_capture_can_cast_record(outermost, kl as *mut c_void, cx, at, x, y, check, target_unit, result)
    };
    cap::ee_gamecpp_capture_can_cast_leave();
    recorded
}

/// `IsValidLocation` of a location class: the shared rule over the class's radius, water flag, map area, space
/// terrain and placed unit class.
pub fn ee_gamecpp_calamity_class_valid_location(kl: *mut c_void, cx: *mut c_void, x: u32, y: u32) -> bool {
    let kl = kl as P;
    let mut cast = cast_of(kl, cx as P, x, y);
    let unit_class_index = cc::cast_fields(klass(kl), &mut cast, CAL_O_TERRAIN_SPACE);
    valid_location(kl, &cast, cx as P, unit_class_index)
}

/// `EEContagionFunctor::CanInfect(unit)` (every kind's `CanInfectType`, the ICF-shared 0xb6c4d): the unit's class's
/// type is in the functor's unit set.
pub(crate) fn functor_can_infect(functor: P, unit: P) -> bool {
    use ee_sim::world::view::UnitView;
    // SAFETY: a live functor, whose record is its first base
    let set = unsafe { (*(functor as *const ee_sim::tech::contagion_functor::EeContagionFunctorFields)).mUnitSet };
    // SAFETY: a live unit, read on the simulation thread
    let t = crate::gamecpp::records::world_read();
    let kind = unsafe { UnitView::of(&t, unit as u64) }.and_then(|u| u.class()).map_or(0, |k| k.unit_type() as i32);
    ee_sim::app::unit_sets::ee_unit_sets_contains(set as usize, kind as u32)
}

/// `IsValidTarget` of a unit class: the fire's and the plague's functor decides (CanInfect), the others' the shared
/// rule.
pub fn ee_gamecpp_calamity_class_valid_target(kl: *mut c_void, cx: *mut c_void, target_unit: *mut c_void) -> bool {
    let kl = kl as P;
    if cc::ee_calamity_class_targets_by_functor(klass(kl).mClassEnum as i32) {
        return functor_can_infect(klass(kl).mFunctor as P, target_unit as P);
    }
    valid_target(kl, cx as P, target_unit as P)
}

/// `GetRandomLocation` (the volcano's): a random location of a map tile between the minimum and maximum radius
/// around the centre, at the tile's height.
///
/// # Safety
/// `center` and `out` are three floats each.
pub unsafe fn ee_gamecpp_calamity_class_random_location(kl: *mut c_void, center: &[f32; 3], out: &mut [f32; 3]) {
    let kl = kl as P;
    let (center, o) = (*center, *out);
    let center = Ge3DPoint::new(center[0], center[1], center[2]);
    let mut o = Ge3DPoint::new(o[0], o[1], o[2]);
    let mut tile;
    loop {
        let angle = crate::gamecpp::physics_random() * 6.2831855 - 3.1415927;
        let fraction = crate::gamecpp::physics_random();
        let cos = um_cos(angle);
        let sin = um_cos(1.5707964 - angle);
        let f = *klass(kl);
        let distance = (1.0 - fraction) * f.mMinimumRadius + fraction * f.mMaximumRadius;
        o.x = cos * distance;
        o.y = sin * distance;
        o.x += center.x;
        o.y += center.y;
        o.z += center.z;
        tile = crate::gamecpp::gameops_direct::map_tile(0, &[floor(o.x) as i64, floor(o.y) as i64], &[]) as usize;
        if tile != 0 {
            break;
        }
    }
    o.z = crate::gamecpp::gameops_direct::tile_height_f(tile, &[], &[]) as f32;
    *out = [o.x, o.y, o.z];
}

/// `Place`: the volcano makes units step aside from its site at the tile; nothing for the other classes.
pub fn ee_gamecpp_calamity_class_place(kl: *mut c_void, u: *mut c_void, x: u32, y: u32) {
    let kl = kl as P;
    if klass(kl).mClassEnum != CAL_O_VOLCANO {
        return;
    }
    let class = crate::tech_tree::objects::class_at(klass(kl).mUnitClassIndex as i64);
    ee_sim::units::uu_ffi::ee_units_uu_step_aside(
        0,
        class as u64,
        unit_player(u as P) as u64,
        x as i32 as i32,
        y as i32 as i32,
        1,
    );
}

// ---- the contagion functors

/// `new EEContagionFunctor(class, kind)`: the numbers from the class's record (ee_tech contagion_functor.rs init), the
/// effects each kind kept.
fn functor_new(kl: P, kind: u32) -> P {
    let fu =
        Box::into_raw(Box::new(ContagionFunctor { fields: EeContagionFunctorFields::default(), effects: [0; 3] })) as P;
    fobj(fu).fields = EeContagionFunctorFields::new(klass(kl), kind);
    let k = klass(kl);
    if kind == cc::EE_CALAMITY_FUNCTOR_FIRE {
        fobj(fu).effects[0] = k.mGraphicEffect2 as P;
        h(O::FwGeffRef, fobj(fu).effects[0], &[]);
    } else if kind == cc::EE_CALAMITY_FUNCTOR_MIND_CONTROL {
        fobj(fu).effects[0] = k.mGraphicEffect3 as P;
    } else if kind == cc::EE_CALAMITY_FUNCTOR_AREA {
        fobj(fu).effects[1] = k.mGraphicEffect2 as P;
        fobj(fu).effects[2] = k.mGraphicEffect3 as P;
    }
    fu
}

/// `delete functor` (none when NULL): the fire's burning effect released.
fn functor_delete(fu: P) {
    if fu == 0 {
        return;
    }
    if functor(fu).mKind == cc::EE_CALAMITY_FUNCTOR_FIRE {
        h(O::FwGeffDeref, functor_effect(fu, 0), &[]);
    }
    // SAFETY: made by `functor_new`, deleted once (the class's media list clears its pointer)
    drop(unsafe { Box::from_raw(fu as *mut ContagionFunctor) });
}

/// `Update`: the whole discrete update periods elapsed on the calamity for this update's damage.
pub fn ee_gamecpp_functor_update(fu: *mut c_void, elapsed: f32, c: *mut c_void) {
    let (fu, c) = (fu as P, c as P);
    cal(c).mDiscreteUpdateTime = functor(fu).discrete_time();
    cal(c).mTimeElapsedSinceLastUpdate += elapsed;
    functor(fu).mUpdates = ee_gamecpp_calamity_discrete_updates(c as *mut c_void);
}

fn contagion_event(op: i64, a: i64, b: i64) {
    cap::ee_gamecpp_capture_contagion_event(op as i32, a as i32, b as i32, 0.0, 0.0);
    // CONT (TEST ONLY)
}

/// `kContagionInfect`, `kContagionCure`, `kContagionDamage` (ee/EETechCapture.h).
const CONT_DAMAGE: i64 = 7;
const CONT_INFECT: i64 = 8;
const CONT_CURE: i64 = 9;

/// `Infect`: the kind's effect on a newly infected unit (the fire's burn, the leprosy's and plague's effects, the
/// area effect's target effect, the extra damage's morale, the mind control's hold).
pub fn ee_gamecpp_functor_infect(fu: *mut c_void, u: *mut c_void, c: *mut c_void) {
    let (fu, u, c) = (fu as P, u as P, c as P);
    contagion_event(CONT_INFECT, rts(u).mUnitID as i64, 0);
    let cx = complex(u);
    let kind = functor(fu).mKind;
    match kind {
        cc::EE_CALAMITY_FUNCTOR_FIRE => {
            // alight: the burning effect once, then burn percent of its maximum hit points as damage unless carried
            let max_hit_points =
                super::records::stats(ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(u).mStats))
                    .mMaxHitPoints as i32;
            let damage = ee_sim::tech::ffi::ee_contagion_fire_burn(functor(fu).mBurn as i32, max_hit_points);
            if cx != 0 {
                crate::gamecpp::gameops_direct::cx_set_is_deletable(cx, &[0], &[]);
            }
            if crate::gamecpp::records::cx(cx).mFireEffect.mValue == 0 {
                let mut handle = 0u32;
                crate::gamecpp::gameops_direct::eff_unit(
                    cx,
                    &[pa(functor_effect(fu, 0)), ptr(&mut handle), 0, 0, 0],
                    &[],
                );
                crate::gamecpp::records::cx(cx).mFireEffect.mValue = handle;
            }
            if cx == 0 || crate::gamecpp::gameops_direct::cx_outermost_carrier(cx, &[], &[]) as usize == cx {
                contagion_event(CONT_DAMAGE, rts(u).mUnitID as i64, damage as i64);
                let mode = functor(fu).mMode as i64;
                crate::gamecpp::gameops_direct::un_take_hit(
                    u,
                    &[pa(caster(c)), damage as i64, cal(c).mPlayerNumber as i64, mode],
                    &[],
                );
            }
        }
        cc::EE_CALAMITY_FUNCTOR_LEPROSY | cc::EE_CALAMITY_FUNCTOR_PLAGUE => {
            // the unit class's leprosy or plague effect; the plague keeps the unit from being deleted
            let links = crate::gamecpp::records::uc_links(unit_class(u));
            let e =
                if kind == cc::EE_CALAMITY_FUNCTOR_LEPROSY { links.mLeprosyEffect } else { links.mPlagueEffect }.raw();
            if e != 0 {
                crate::gamecpp::gameops_direct::eff_unit(u, &[pa(e), 0, 0, 0, 0], &[]);
            }
            if kind == cc::EE_CALAMITY_FUNCTOR_PLAGUE && cx != 0 {
                crate::gamecpp::gameops_direct::cx_set_is_deletable(cx, &[0], &[]);
            }
        }
        cc::EE_CALAMITY_FUNCTOR_AREA => {
            // the target effect at the calamity's target on the ground (at height 0 on water terrain types 1 and 10)
            let mut at = target_location(c);
            let tile =
                crate::gamecpp::gameops_direct::map_tile(0, &[floor(at.x) as i64, floor(at.y) as i64], &[]) as usize;
            let terrain = h(O::FxTileTerrainType, tile, &[]);
            if terrain != 1 && terrain != 10 {
                at.z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[at.x, at.y]) as f32;
            } else {
                at.z = 0.0;
            }
            let e = functor_effect(fu, 1);
            if e != 0 {
                crate::gamecpp::gameops_direct::eff_at(u, &[cptr(&at), pa(e), 0, 0], &[]);
            }
        }
        cc::EE_CALAMITY_FUNCTOR_EXTRA_DAMAGE => {
            // an enemy of the caster (any unit without a caster): its class's pulse cannon or battle cry effect, one
            // more negative morale
            let cs = caster(c);
            if cs != 0 {
                let (up, cp) = (unit_player(u), unit_player(cs));
                if up == cp || enemy(cp, player_id(up)) == 0 {
                    return;
                }
            }
            let links = crate::gamecpp::records::uc_links(unit_class(u));
            let e = if functor(fu).mFlag { links.mPulseCannonEffect } else { links.mBattleCryEffect }.raw();
            if e != 0 {
                crate::gamecpp::gameops_direct::eff_unit(u, &[pa(e), 0, 0, 0, 0], &[]);
            }
            let f = cxf(cx);
            f.mNegativeMorale = f.mNegativeMorale.wrapping_add(1);
        }
        cc::EE_CALAMITY_FUNCTOR_MIND_CONTROL => {
            // the effect on a caught unit, disabled (reason 0x1a) and halted
            let e = functor_effect(fu, 0);
            if e != 0 {
                crate::gamecpp::gameops_direct::eff_unit(u, &[pa(e), 0, 0, 0, 0], &[]);
            }
            crate::gamecpp::gameops_direct::cx_set_disabled(cx, &[1, 0x1a], &[]);
            crate::gamecpp::gameops_direct::cx_halt(cx, &[], &[]);
        }
        _ => {}
    }
}

/// `Cure`: the kind's effect undone (the fire put out, the plague's deletable flag, the extra damage's morale, the
/// mind control's release); nothing for the leprosy and the area effects.
pub fn ee_gamecpp_functor_cure(fu: *mut c_void, u: *mut c_void, c: *mut c_void) {
    let (fu, u) = (fu as P, u as P);
    let _ = c;
    let kind = functor(fu).mKind;
    if kind == cc::EE_CALAMITY_FUNCTOR_LEPROSY || kind == cc::EE_CALAMITY_FUNCTOR_AREA {
        return;
    }
    contagion_event(CONT_CURE, rts(u).mUnitID as i64, 0);
    let cx = complex(u);
    match kind {
        cc::EE_CALAMITY_FUNCTOR_FIRE => {
            // the fire put out: the deletable flag restored, the burning effect finished or removed
            if cx == 0 {
                return;
            }
            crate::gamecpp::gameops_direct::cx_set_is_deletable(cx, &[ucf(unit_class(u)).mIsDeletable as i64], &[]);
            let handle = crate::gamecpp::records::cx(cx).mFireEffect.mValue as i64;
            if handle == 0 {
                return;
            }
            let e = crate::gamecpp::gameops_direct::eff_get(0, &[handle], &[]) as usize;
            if e != 0 {
                if crate::gamecpp::gameops_direct::eff_kind_of(e, &[], &[]) == CAL_O_EFFECT_DAMAGED {
                    crate::gamecpp::gameops_direct::eff_finish_damaged(e, &[], &[]);
                // the damage controller (0x3e, on EEE2DRust)
                } else {
                    crate::gamecpp::gameops_direct::eff_destroy(0, &[handle], &[]);
                }
            }
            crate::gamecpp::records::cx(cx).mFireEffect.mValue = 0;
        }
        cc::EE_CALAMITY_FUNCTOR_PLAGUE => {
            if cx != 0 {
                crate::gamecpp::gameops_direct::cx_set_is_deletable(cx, &[ucf(unit_class(u)).mIsDeletable as i64], &[]);
            }
        }
        cc::EE_CALAMITY_FUNCTOR_EXTRA_DAMAGE => {
            let f = cxf(cx);
            f.mNegativeMorale = f.mNegativeMorale.wrapping_sub(1);
        }
        cc::EE_CALAMITY_FUNCTOR_MIND_CONTROL => {
            // re-enabled; a living one first loses its build targets, goals and orders and goes idle (handing the
            // unit back to its owner is not done here)
            if cx == 0 {
                return;
            }
            if uf(cx).mHitPoints > 0 {
                crate::gamecpp::gameops_direct::cx_clear_build_targets(cx, &[], &[]);
                let mut i: u32 = 0;
                while i < crate::gamecpp::gameops_direct::cx_num_goal_queues(cx, &[], &[]) as u32 {
                    crate::gamecpp::gameops_direct::cx_clear_goal_queue(cx, &[i as i64], &[]);
                    i += 1;
                }
                crate::gamecpp::gameops_direct::cx_clear_goals(cx, &[0], &[]);
                crate::gamecpp::gameops_direct::cx_set_disabled(cx, &[0, 0], &[]);
                crate::gamecpp::gameops_direct::cx_start_action(cx, &[CAL_O_ACTION_IDLE], &[]);
                crate::gamecpp::gameops_direct::uc_action_changed(unit_class(u), &[pa(cx)], &[]);
            } else {
                crate::gamecpp::gameops_direct::cx_set_disabled(cx, &[0, 0], &[]);
            }
        }
        _ => {}
    }
}

/// `Apply`: the unit damaged per elapsed period (ee_tech contagion_functor.rs apply_damage); the fire and the plague
/// keep it from being deleted (the fire before, unless it is carried; the plague after), the area effect shows its
/// hit effect.
pub fn ee_gamecpp_functor_apply(fu: *mut c_void, u: *mut c_void, elapsed: f32, c: *mut c_void) {
    let (fu, u, c) = (fu as P, u as P, c as P);
    let _ = elapsed;
    let cx = complex(u);
    let kind = functor(fu).mKind;
    if kind == cc::EE_CALAMITY_FUNCTOR_FIRE && cx != 0 {
        crate::gamecpp::gameops_direct::cx_set_is_deletable(cx, &[0], &[]);
    }
    let attack = if kind == cc::EE_CALAMITY_FUNCTOR_AREA {
        crate::gamecpp::gameops_direct::un_stats_attack_f(u, &[], &[]) as f32
    } else {
        0.0
    };
    let hit = functor(fu).apply_damage(uf(u).mHitPoints as i32, attack);
    if hit.hits
        && (kind != cc::EE_CALAMITY_FUNCTOR_FIRE
            || cx == 0
            || crate::gamecpp::gameops_direct::cx_outermost_carrier(cx, &[], &[]) as usize == cx)
    {
        let e = functor_effect(fu, 2);
        if kind == cc::EE_CALAMITY_FUNCTOR_AREA && e != 0 {
            crate::gamecpp::gameops_direct::eff_unit(u, &[pa(e), 0, 0, 0, 0], &[]);
        }
        contagion_event(CONT_DAMAGE, rts(u).mUnitID as i64, hit.damage as i64);
        let mode = functor(fu).mMode as i64;
        crate::gamecpp::gameops_direct::un_take_hit(
            u,
            &[pa(caster(c)), hit.damage as i64, cal(c).mPlayerNumber as i64, mode],
            &[],
        );
    }
    if kind == cc::EE_CALAMITY_FUNCTOR_PLAGUE && cx != 0 {
        crate::gamecpp::gameops_direct::cx_set_is_deletable(cx, &[0], &[]);
    }
}

// ---- the cast tests' host (was EECalamityCast.cpp's CastCall)

/// The cast tests' run: the class, the caster, the call's target, the unit with its id (TargetLookup), the
/// hurricane's and the volcano's unit class, the unit list of the last search.
struct CastHost {
    class: P,
    unit: P,
    target_unit: P,
    target: P,
    unit_class_index: i32,
    units: Vec<u64>,
}

/// `TileVisible` etc.: the cast's flags of the target (`EE_CALAMITY_TARGET_*` of calamity_cast.rs).
fn target_view(host: &CastHost) -> u32 {
    use ee_sim::tech::calamity_cast as k;
    let t = host.target_unit;
    let unit = host.unit;
    let cx = complex(t);
    let tp = unit_player(t);
    let mut flags = 0;
    if crate::gamecpp::gameops_direct::un_tile_node(t, &[], &[]) as usize != 0 {
        flags |= k::EE_CALAMITY_TARGET_ON_MAP;
    }
    if t == unit {
        flags |= k::EE_CALAMITY_TARGET_IS_CASTER;
    }
    if unit != 0 && tp == unit_player(unit) {
        flags |= k::EE_CALAMITY_TARGET_SAME_PLAYER;
    }
    if unit != 0 && enemy(unit_player(unit), player_id(unit_player(t))) != 0 {
        flags |= k::EE_CALAMITY_TARGET_ENEMY;
    }
    let unit_type = ucf(unit_class(t)).mUnitType as i64;
    if crate::gamecpp::gameops_direct::unit_set_contains(0, &[unit_type, klass(host.class).mUnitSet as i64], &[]) != 0 {
        flags |= k::EE_CALAMITY_TARGET_IN_SET;
    }
    if h(O::UnIsFoundation, t, &[]) != 0 {
        flags |= k::EE_CALAMITY_TARGET_FOUNDATION;
    }
    if cx != 0 && cxf(cx).mIsBuilt {
        flags |= k::EE_CALAMITY_TARGET_BUILT;
    }
    if cx != 0 && cxf(cx).mIsDisabled {
        flags |= k::EE_CALAMITY_TARGET_DISABLED;
    }
    if ucf(unit_class(t)).mUnitType == UNIT_TYPE_VOLCANO {
        flags |= k::EE_CALAMITY_TARGET_VOLCANO;
    }
    flags
}

/// `kUnitTypeVolcano`, `kUnitTypeHurricane`, `kUnitTypeAntiMatterStorm`, `kUnitTypeInf10RadioMan`.
const UNIT_TYPE_VOLCANO: u32 = 0x16e;
const UNIT_TYPE_HURRICANE: u32 = 0xb6;
const UNIT_TYPE_ANTI_MATTER_STORM: u32 = 0x294;
const UNIT_TYPE_RADIO_MAN: u32 = 0x2ef;

unsafe extern "C" fn cast_call(
    ctx: *mut c_void,
    _: *mut EeCalamityState,
    call: *const EeCalamityCall,
    reply: *mut EeCalamityReply,
) {
    // SAFETY: the run's host (ours) and the caller's call and reply
    let (host, c) = unsafe { (&mut *(ctx as *mut CastHost), *call) };
    let mut r = EeCalamityReply::default();
    let unit = host.unit;
    let (x, y) = (c.index as i32 as u32, c.index2 as i32 as u32);
    use EeCalamityOp as C;
    match c.op {
        // the handles the world views read through (calamity_views.rs: the caster's hit points and power, the tiles)
        C::CasterHandle => r.key = unit as u64,
        C::WorldHandle => r.key = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize as u64,
        C::CasterPlayerIndex => {
            let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
            r.value = crate::gamecpp::world::ee_gamecpp_world_player_index(
                world as *mut c_void,
                unit_player(unit) as *mut c_void,
            ) as i32;
        }
        C::TileVisible => {
            r.ok = h(
                O::FxTileVisibleTo,
                crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize,
                &[pa(unit_player(unit))],
            ) != 0
        }
        C::AreaEffect => {
            r.ok = crate::gamecpp::gameops_direct::ae_has2(0, &[3, x as i64, y as i64, c.value as i64], &[]) != 0
        }
        C::TargetLookup => {
            let id: u32 = if host.target_unit != 0 { rts(host.target_unit).mUnitID } else { !0 };
            host.target = crate::gamecpp::gameops_direct::world_unit(0, &[id as i64], &[]) as usize;
            r.ok = host.target != 0;
        }
        C::ValidLocation => {
            r.ok = ee_gamecpp_calamity_class_valid_location(
                host.class as *mut std::ffi::c_void,
                unit as *mut std::ffi::c_void,
                x as u32,
                y as u32,
            )
        }
        C::ValidTarget => {
            r.ok = ee_gamecpp_calamity_class_valid_target(
                host.class as *mut std::ffi::c_void,
                unit as *mut std::ffi::c_void,
                host.target as *mut std::ffi::c_void,
            )
        }
        C::TargetView => r.flags = target_view(host),
        C::AreaOnMap => {
            r.ok = crate::gamecpp::gameops_direct::map_area_on_map(0, &[x as i64, y as i64, c.value as u32 as i64], &[])
                != 0
        }
        C::ValidTile => r.ok = crate::gamecpp::gameops_direct::mesh_valid_tile(0, &[x as i64, y as i64], &[]) != 0,
        C::SpaceMap => r.ok = crate::gamecpp::gameops_direct::mesh_is_space_map(0, &[], &[]) != 0,
        C::CasterContinent => r.value = crate::gamecpp::gameops_direct::continent_of_unit(unit, &[], &[]) as i32,
        C::TileContinent => {
            r.value = crate::gamecpp::gameops_direct::continent_of_tile(0, &[x as i64, y as i64], &[]) as i32
        }
        C::TileBlocked => r.ok = crate::gamecpp::gameops_direct::world_tile_blocked(0, &[x as i64, y as i64], &[]) != 0,
        C::InnerSphere => {
            r.x = crate::gamecpp::gameops_direct::uc_inner_sphere_f(
                crate::tech_tree::objects::class_at(host.unit_class_index as i64),
                &[],
                &[],
            ) as f32
        }
        C::UnitsNear => {
            let at = [c.x, c.y, c.z];
            host.units = ee_sim::units::uu_ffi::units_near(at, c.w);
            r.value = host.units.len() as i32;
            r.id = host.units.len() as u32;
        }
        C::NearStorm => {
            let near = host.units[c.index as usize] as P;
            let t = ucf(unit_class(near)).mUnitType;
            r.ok = uf(near).mHitPoints > 0 && (t == UNIT_TYPE_HURRICANE || t == UNIT_TYPE_ANTI_MATTER_STORM);
        }
        C::TileSize => {
            r.value = ucf(crate::tech_tree::objects::class_at(host.unit_class_index as i64)).mTileSize as i32
        }
        C::EdgeTile => {
            r.ok = crate::gamecpp::gameops_direct::map_is_edge_tile(0, &[c.index as i64, c.index2 as i64], &[]) != 0
        }
        C::TileUnblocked => {
            let player = if unit != 0 { unit_player(unit) } else { crate::gamecpp::records::g_player(0) };
            let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
            r.ok = ee_sim::units::uu_ffi::ee_units_uu_is_tile_unblocked(
                player as u64,
                host.unit_class_index as i32,
                tile as u64,
            ) != 0;
        }
        C::CasterIsRadioMan => r.ok = ucf(unit_class(unit)).mUnitType == UNIT_TYPE_RADIO_MAN,
        C::TileFree => r.ok = crate::gamecpp::gameops_direct::tile_free(0, &[x as i64, y as i64], &[]) != 0,
        _ => {
            crate::gamecpp::gameops_direct::verify(0, &[0, 1], &[]);
        }
    }
    // SAFETY: the caller's reply
    unsafe { *reply = r };
}

fn cast_of(kl: P, cx: P, x: u32, y: u32) -> EeCalamityCast {
    let f = klass(kl);
    EeCalamityCast {
        mode: EeCalamityCastMode::Base,
        class_enum: f.mClassEnum as i32,
        x: x as u32,
        y: y as u32,
        has_caster: cx != 0,
        blocked_by_immunity: f.mIsBlockedByImmunity,
        cost: 0,
        radius: 0,
        area: 0,
        space_terrain: 0,
        check: false,
        over_water: false,
    }
}

fn make_cast_call(host: &mut CastHost) -> impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply + '_ {
    let ctx = core::ptr::from_mut(host).cast::<c_void>();
    move |state, call| {
        let mut reply = EeCalamityReply::default();
        // SAFETY: live CastHost and valid call/reply pointers for this call
        unsafe { cast_call(ctx, state, call, &mut reply) };
        reply
    }
}

/// `EECalamityCanCastAt`: CanCastAt as the override of `mode` runs it (0 allowed, 1 refused, 2 protected).
fn can_cast_at(kl: P, mode: EeCalamityCastMode, cx: P, x: u32, y: u32, check: bool, target_unit: P) -> i32 {
    let mut cast = cast_of(kl, cx, x, y);
    cast.mode = mode;
    cast.check = check;
    cast.cost = klass(kl).mCost as i64 as i32;
    let mut host = CastHost { class: kl, unit: cx, target_unit, target: 0, unit_class_index: 0, units: Vec::new() };
    ee_sim::tech::ffi::ee_calamity_can_cast_at(&cast, make_cast_call(&mut host))
}

fn valid_target(kl: P, cx: P, target_unit: P) -> bool {
    let cast = cast_of(kl, cx, 0, 0);
    let mut host =
        CastHost { class: kl, unit: cx, target_unit, target: target_unit, unit_class_index: 0, units: Vec::new() };
    ee_sim::tech::ffi::ee_calamity_valid_target(&cast, make_cast_call(&mut host))
}

fn valid_location(kl: P, cast: &EeCalamityCast, cx: P, unit_class_index: i32) -> bool {
    let mut host = CastHost { class: kl, unit: cx, target_unit: 0, target: 0, unit_class_index, units: Vec::new() };
    ee_sim::tech::ffi::ee_calamity_valid_location(cast, make_cast_call(&mut host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dump_formats_are_the_c_library_s() {
        assert_eq!(f6(1.5), "1.500000");
        assert_eq!(f6(-0.25), "-0.250000");
        assert_eq!(f6(12345.0), "12345.000000");
        assert_eq!(format!("{:08x}", 0x2a_u32), "0000002a");
        assert!(is_none32(!0));
        assert!(!is_none32(5));
        assert_eq!(wmax(f32::NAN, 0.0), 0.0);
    }

    #[test]
    fn the_capture_tags_are_little_endian_fourccs() {
        assert_eq!(u32::from_le_bytes(*b"CALS"), 0x534c4143);
        assert_eq!(CONT_CURE - CONT_INFECT, 1);
    }
}
