//! TEST ONLY: the calamity lane's capture records (was EECalamityCapture.cpp; ee/EECalamityCapture.h;
//! tools/sim_capture.py --profile calamity): CALI, each calamity class's members; CALK, a calamity's and the
//! contagion manager's save, load and checksums. Reads the world (through EEGameOps.cpp's cases); writes nothing to
//! it but the copies it loads and deletes.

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

use crate::gamecpp::pobj;
use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_sim::tech::calamity_class::{self as cc, EeCalamityClassFields};
use ee_sim::tech::contagion_functor::EeContagionFunctorFields;
use ee_sim::tech::contagion_store::{EeContagionHelper, EeContagionManager};
use ee_sim::tech::contagion_store_ffi::CppWorld;

use super::{h, hp, O, P};

/// A record (EESimCaptureRecord): the payload's bytes, committed whole.
#[derive(Default)]
pub(crate) struct Record(Vec<u8>);

impl Record {
    pub(crate) fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    /// The payload so far.
    #[cfg(test)]
    pub(crate) fn payload(&self) -> &[u8] {
        &self.0
    }
    pub(crate) fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    pub(crate) fn commit(self, tag: &[u8; 4]) {
        self.commit_tag(u32::from_le_bytes(*tag));
    }
    /// The record under a tag's number (EECaptureTag's value).
    pub(crate) fn commit_tag(self, tag: u32) {
        ee_sim::app::capture::commit(tag, &self.0);
    }
}

fn active() -> bool {
    ee_sim::app::capture::ee_app_capture_active()
}

fn klass<'a>(kl: P) -> &'a EeCalamityClassFields {
    // SAFETY: a live class's record, read before the next C++ call
    unsafe { &*super::records::kl_fields(kl) }
}

fn effect(r: &mut Record, e: P) {
    if e == 0 {
        r.i32(-1);
        return;
    }
    r.i32(ee_render::gfx::geffect_table::ee_gfx_geffect_index_of(e as *const c_void) as i32);
    r.u32(gfx_effect(e).mDuration as u32);
    r.f32(crate::gamecpp::gameops_direct::gfx_effect_size_f(e, &[], &[]) as f32);
    r.u32(gfx_effect(e).mTime1 as u32);
}

fn sound(r: &mut Record, s: P) {
    if s == 0 {
        r.i32(-1);
        return;
    }
    r.i32(crate::preload_media::sound_object_index(s) as i32);
}

fn effect_index(e: P) -> i32 {
    if e == 0 {
        -1
    } else {
        ee_render::gfx::geffect_table::ee_gfx_geffect_index_of(e as *const c_void) as i32
    }
}

/// The record each of the six functor classes wrote (its tag: 1 fire, 2 leprosy, 3 plague, 4 area, 5 extra damage,
/// 6 mind control).
fn functor(r: &mut Record, fu: P) {
    const TAGS: [u32; 7] = [7, 4, 5, 6, 1, 2, 3]; // by EE_CALAMITY_FUNCTOR_*
    if fu == 0 {
        r.u32(0);
        return;
    }
    let f: EeContagionFunctorFields = *super::calamity_objects::functor(fu);
    r.u32(TAGS[f.mKind as usize]);
    match f.mKind {
        // the extra damage's and the mind control's own field, then the area effects' base (the C++ switch's break)
        cc::EE_CALAMITY_FUNCTOR_EXTRA_DAMAGE => r.u32(f.mFlag as u32),
        cc::EE_CALAMITY_FUNCTOR_MIND_CONTROL => r.i32(effect_index(super::calamity_objects::functor_effect(fu, 0))),
        _ => {}
    }
    match f.mKind {
        cc::EE_CALAMITY_FUNCTOR_FIRE => {
            r.i32(effect_index(super::calamity_objects::functor_effect(fu, 0)));
            r.f32(f.mRadius);
            r.f32(f.mChance);
            r.i32(f.mBurn as i32);
            r.i32(f.mDamage as i32);
            r.u32(f.mSpreadTime as u32);
            r.u32(f.mUnitSet as u32);
            r.i32(f.mMode as i32);
        }
        cc::EE_CALAMITY_FUNCTOR_LEPROSY => {
            r.i32(f.mDamage as i32);
            r.u32(f.mSpreadTime as u32);
            r.u32(f.mUnitSet as u32);
            r.i32(f.mMode as i32);
        }
        cc::EE_CALAMITY_FUNCTOR_PLAGUE => {
            r.f32(f.mRadius);
            r.f32(f.mChance);
            r.i32(f.mDamage as i32);
            r.u32(f.mSpreadTime as u32);
            r.u32(f.mUnitSet as u32);
            r.i32(f.mMode as i32);
        }
        _ => {
            // the area effects' base
            r.i32(effect_index(super::calamity_objects::functor_effect(fu, 1)));
            r.i32(effect_index(super::calamity_objects::functor_effect(fu, 2)));
            r.i32(f.mDamage as i32);
            r.i32(f.mSpreadTime as i32 as i32);
            r.u32(f.mUnitSet as u32);
            r.i32(f.mMode as i32);
        }
    }
}

/// The media slots in one order for every class: effects 1-4, the sound and the secondary sound (a class without
/// a slot: -1), then the functor. `slots`: which of effects 1-4, sound, secondary sound, functor the class has.
fn media(r: &mut Record, kl: P, slots: [bool; 7]) {
    let k = klass(kl);
    let effects = [k.mGraphicEffect1, k.mGraphicEffect2, k.mGraphicEffect3, k.mGraphicEffect4];
    for (i, e) in effects.iter().enumerate() {
        effect(r, if slots[i] { *e as P } else { 0 });
    }
    sound(r, if slots[4] { klass(kl).mSound as P } else { 0 });
    sound(r, if slots[5] { klass(kl).mSecondarySound as P } else { 0 });
    functor(r, if slots[6] { klass(kl).mFunctor as P } else { 0 });
}

const T: bool = true;
const F: bool = false;

/// Each class's own members (the base's, by the class's enum).
fn class_record(r: &mut Record, kl: P) {
    let p = *klass(kl);
    match p.mClassEnum as i32 {
        3 => {
            // the earthquake
            media(r, kl, [T, T, F, F, T, F, F]);
            r.i32(p.mDamage as i32);
            r.i32(p.mTickTime as i32);
            r.i32(p.mShake as i32);
            r.i32(p.mCrackCount as i32);
            for v in [p.mDuration, p.mRadius, p.mShakeInterval, p.mVolume, p.mQuakeVolume] {
                r.f32(v);
            }
            for v in [p.mMinimumFactor, p.mQuakeMinimumFactor, p.mSpeed, p.mSourceSpeed, p.mFalloff] {
                r.f32(v);
            }
        }
        4 => {
            // the hurricane
            media(r, kl, [T, T, T, F, T, F, F]);
            r.i32(p.mDamage as i32);
            r.u32(p.mTickTime as u32);
            r.i32(p.mArea as i32);
            r.i32(p.mUnitClassIndex as i32);
            r.f32(p.mRadius);
            r.u32(p.mOverWater as u32);
        }
        7 => {
            // the plague
            media(r, kl, [T, F, F, F, T, T, T]);
            r.i32(p.mDamage as i32);
        }
        8 => {
            // the leprosy
            media(r, kl, [T, F, F, F, T, F, T]);
            r.i32(p.mDamage as i32);
            r.u32(p.mEffect1Duration as u32);
            r.u32(p.mRadiusTiles as u32);
        }
        9 => {
            // the volcano
            media(r, kl, [T, T, T, T, T, F, F]);
            r.i32(p.mL3C as i32);
            r.i32(p.mL40 as i32);
            r.i32(p.mUnitClassIndex as i32);
            r.i32(p.mL48 as i32);
            r.f32(p.mMaximumRadius);
            r.f32(p.mMinimumRadius);
        }
        10 => {
            // the fire
            media(r, kl, [T, T, F, F, T, F, T]);
            r.i32(p.mBurn as i32);
            r.i32(p.mDamage as i32);
            r.f32(p.mRadius);
            r.f32(p.mChance);
        }
        13 => {
            // the morale
            media(r, kl, [T, F, F, F, T, T, F]);
            r.i32(p.mEffectDuration as i32);
            r.u32(p.mPositive as u32);
        }
        14 => {
            // the time warp
            media(r, kl, [T, T, T, T, T, T, F]);
            r.i32(p.mPlacementRange as i32);
            r.i32(if klass(kl).mGraphicEffect1 as P != 0 { p.mDepartTime as i32 } else { 0 }); // (not set without the first effect)
            r.i32(p.mAwayTime as i32);
        }
        15 => {
            // the teleport
            media(r, kl, [T, T, F, F, T, T, F]);
            r.f32(p.mDamageShare);
            r.i32(p.mPlacementRange as i32);
            r.i32(p.mHoldTime as i32);
        }
        16 | 17 | 19 => {
            // the area effects (the extra damage's and the mind control's second effect time)
            media(r, kl, [T, T, T, F, T, F, T]);
            r.i32(p.mDamageFactor as i32);
            r.u32(p.mEffect1Duration as u32);
            r.u32(p.mRadiusTiles as u32);
            r.i32(if p.mClassEnum as i32 == 16 { 0 } else { p.mEffect2Time as i32 });
        }
        21 => {
            // the logic bomb
            media(r, kl, [T, T, T, F, T, F, F]);
            r.u32(p.mEffectTime2 as u32);
            r.u32(p.mEffectTime3 as u32);
        }
        22 => {
            // the drop object
            media(r, kl, [T, T, T, F, T, F, F]);
            r.i32(p.mUnitClassIndex as i32);
        }
        23 => media(r, kl, [T, F, F, F, T, F, F]), // the cloaking
        24 => {
            // the meteor storm
            media(r, kl, [F, F, F, F, T, F, F]);
            r.f32(p.mMinimumInterval);
            r.f32(p.mMaximumInterval);
            r.f32(p.mRadius);
            r.i32(p.mUnitClassIndex as i32);
        }
        25 => {
            // the line of sight
            media(r, kl, [F; 7]);
            r.f32(p.mSightBonus);
        }
        _ => media(r, kl, [F; 7]), // special attack, conscription, location
    }
}

/// CALI: every calamity class's members (EECalamityCaptureClasses).
pub fn ee_gamecpp_capture_calamity_classes() {
    if !active() {
        return;
    }
    let m = super::calamity_objects::calamity_manager();
    if m == 0 {
        return;
    }
    let n = super::calamity_objects::mgr(m).mCalamityClasses.len() as u32;
    for i in 0..n {
        let kl = super::calamity_objects::ee_gamecpp_calamity_class_of(m as *mut c_void, i) as P;
        let mut r = Record::default();
        r.u32(i as u32);
        r.u32((kl != 0) as u32);
        if kl != 0 {
            let c = *klass(kl);
            r.f32(c.mLifeTime);
            r.i32(c.mClassEnum as i32);
            r.u32(c.mClassFlags as u32);
            r.u32(c.mUnitSet as u32);
            r.i32(c.mNameID as i32);
            r.i32(c.mID as i32);
            r.i32(c.mRange as i32);
            r.i32(c.mCost as i32);
            r.u32(c.mB24 as u32 | (c.mIsBlockedByImmunity as u32) << 1 | (c.mIsCastByAllSelected as u32) << 2);
            r.i32(cc::ee_calamity_class_target_kind(c.mClassEnum as i32) as i32);
            r.i32(klass(kl).mCost as i64 as i32);
            r.u32(klass(kl).mUnitSet as i64 as u32);
            r.u32((klass(kl).mFunctor as P != 0) as u32);
            class_record(&mut r, kl);
        }
        r.commit(b"CALI");
    }
}

/// The file's bytes so far: their length and the bytes.
fn file_bytes(r: &mut Record, file: P) {
    let mut length: i32 = 0; // GetPosition's out value
    ee_base::fs::CppFile(file as *mut _).position(&mut length);
    r.u32(length as u32);
    if length > 0 {
        let data = hp(O::FxMemoryData, file, &[]) as *const u8;
        // SAFETY: the memory file's buffer holds at least its position's bytes
        r.0.extend_from_slice(unsafe { std::slice::from_raw_parts(data, length as usize) });
    }
}

/// A calamity's numeric state as its Load leaves it (no pointers).
fn loaded_state(r: &mut Record, k: P) {
    // SAFETY: the calamity's GERectangle and GE3DPoint members, its record
    let (rect, at, shake, f) = unsafe {
        (
            super::records::cal_links(k).mRectangle,
            super::records::cal_links(k).mTargetLocation,
            super::records::cal_links(k).mShakeLocation,
            *crate::gamecpp::records::cal_fields(k),
        )
    };
    for v in [rect.left, rect.top, rect.right, rect.bottom, at.x, at.y, at.z, shake.x, shake.y, shake.z] {
        r.f32(v);
    }
    let generations = super::records::cal_tail(k).mEffectGeneration.clone();
    r.u32(generations.len() as u32);
    for g in generations {
        r.i32(g as i32);
    }
    r.u32(f.mTargetUnitID as u32);
    let kl = super::records::cal_links(k).mClass as P;
    r.i32(if kl != 0 { klass(kl).mClassEnum as i32 } else { -1 });
    for v in [f.mEpicenterFactor, f.mFloatPlaceHolder1, f.mFloatPlaceHolder2, f.mHeight] {
        r.f32(v);
    }
    r.i32(f.mIntPlaceHolder1 as i32);
    r.i32(f.mIntPlaceHolder2 as i32);
    r.f32(f.mTimeAlive);
    r.u32(f.mOriginatingUnitID as u32);
    r.u32(f.mPlayerNumber as u32);
    r.f32(f.mDiscreteUpdateTime);
    r.f32(f.mTimeElapsedSinceLastUpdate);
    let (tile, handle) = (super::records::cal_tile(k), super::records::cal_links(k).mEffectHandle.mValue);
    r.u32(tile[0] as u32);
    r.u32(tile[1] as u32);
    r.u32(handle);
    r.u32(
        f.mBoolPlaceHolder1 as u32
            | (f.mBoolPlaceHolder2 as u32) << 1
            | (f.mInitialized as u32) << 2
            | (f.mHasTargetLocation as u32) << 3
            | (f.mHasTargetUnit as u32) << 4,
    );
    let held = !super::records::cal_links(k).mTargetUnit.is_null()
        || !super::records::cal_links(k).mCasterUnit.is_null()
        || !super::records::cal_links(k).mSound.is_null()
        || !super::records::cal_links(k).mSecondarySound.is_null();
    r.u32(held as u32);
}

/// CALK kind 0: a calamity's checksum, its save, a copy loaded from it and the copy's checksum
/// (EECalamityCaptureSave).
pub fn ee_gamecpp_capture_calamity_save(k: *mut c_void, index: u32) {
    let k = k as P;
    if !active() {
        return;
    }
    let mut r = Record::default();
    r.u32(0);
    r.u32(index as u32);
    r.i32(klass(super::records::cal_links(k).mClass as P).mClassEnum as i32);
    r.u32(super::calamity_objects::ee_gamecpp_calamity_checksum(k as *mut c_void) as u32);
    let file = hp(O::MemFileNew, 0, &[1000, 1, 1]);
    // SAFETY: the live calamity and memory file
    r.i32(unsafe { super::calamity_io::ee_gamecpp_calamity_io(k as *mut c_void, file as *mut c_void, false) } as i32);
    file_bytes(&mut r, file);
    h(O::MemFileRewind, file, &[]);
    let copy = super::calamity_objects::calamity_new(0, 0, false);
    // SAFETY: as above
    r.i32(unsafe { super::calamity_io::ee_gamecpp_calamity_io(copy as *mut c_void, file as *mut c_void, true) } as i32);
    loaded_state(&mut r, copy);
    r.u32(super::calamity_objects::ee_gamecpp_calamity_checksum(copy as *mut c_void) as u32);
    // SAFETY: the copy's record
    unsafe { (*crate::gamecpp::records::cal_fields(copy)).mOriginatingUnitID = 0 }; // (no caster unit and an id: the destructor leaves the class's media alone)
    super::calamity_objects::ee_gamecpp_calamity_delete(copy as *mut c_void);
    r.commit(b"CALK");
    h(O::MemFileDelete, file, &[]);
}

/// CALK kind 1: the contagion manager's checksums, its save and a copy loaded from it (EECalamityCaptureContagionSave).
pub fn ee_gamecpp_capture_contagion_save() {
    if !active() {
        return;
    }
    let minor = super::global_objects::kSaveGameMinorVersion;
    let m = super::calamity_objects::contagion_rust();
    let mut r = Record::default();
    r.u32(1);
    r.u32(m.checksum(&mut CppWorld) as u32);
    r.u32(m.helpers().len() as u32);
    for helper in m.helpers() {
        r.u32(helper.checksum(&mut CppWorld) as u32);
    }
    let file = hp(O::MemFileNew, 0, &[1000, 1, 1]);
    r.i32(m.save(&mut CppWorld, file as u64, true) as i32);
    file_bytes(&mut r, file);
    h(O::MemFileRewind, file, &[]);
    let mut copy = EeContagionManager::default();
    r.i32(copy.load(&mut CppWorld, file as u64, 0, minor, true) as i32);
    r.i32(copy.next_id as i32);
    r.u32(copy.helpers().len() as u32);
    for (helper, &index) in copy.helpers().zip(&copy.calamity_indexes) {
        let f = helper.fields;
        r.u32(index as u32);
        r.i32(f.mHelperID as i32);
        r.f32(f.mTimeSinceLastSpread);
        r.f32(f.mTimeSinceLastUpdate);
        r.u32(helper.unit_ids.len() as u32);
        for &id in &helper.unit_ids {
            r.u32(id as u32);
        }
        r.u32(helper.units.len() as u32);
    }
    // a helper loaded at the oldest version's layout (no update timer) from the first helper's bytes
    if let Some(first) = m.helpers_mut().next() {
        let helper_file = hp(O::MemFileNew, 0, &[1000, 1, 1]);
        r.i32(first.save(&mut CppWorld, helper_file as u64) as i32);
        h(O::MemFileRewind, helper_file, &[]);
        let mut old = EeContagionHelper::default();
        r.i32(old.load(&mut CppWorld, helper_file as u64, 0, 0xe6) as i32);
        r.i32(old.fields.mHelperID as i32);
        r.f32(old.fields.mTimeSinceLastSpread);
        r.f32(old.fields.mTimeSinceLastUpdate);
        r.u32(old.unit_ids.len() as u32);
        h(O::MemFileDelete, helper_file, &[]);
    }
    copy.delete_helpers(&mut CppWorld);
    r.commit(b"CALK");
    h(O::MemFileDelete, file, &[]);
}

/// CALK of every active calamity, then the contagion manager's (EECalamityCaptureSaves).
pub fn ee_gamecpp_capture_calamity_saves() {
    if !active() {
        return;
    }
    let m = super::calamity_objects::calamity_manager();
    if m == 0 {
        return;
    }
    let list = super::calamity_objects::mgr(m).mCalamities.clone();
    for (i, c) in list.into_iter().enumerate() {
        ee_gamecpp_capture_calamity_save(c as *mut c_void, i as u32);
    }
    ee_gamecpp_capture_contagion_save();
}

/// CALK every five seconds of a calamity's life (its time alive crossing a multiple of 5000).
pub fn ee_gamecpp_capture_calamity_aged(k: *mut c_void, index: u32, before: f32) {
    // SAFETY: the live calamity's record
    let alive = unsafe { (*crate::gamecpp::records::cal_fields(k as P)).mTimeAlive };
    if !active() || (before / 5000.0) as i32 == (alive / 5000.0) as i32 {
        return;
    }
    ee_gamecpp_capture_calamity_save(k, index);
    ee_gamecpp_capture_contagion_save();
}

// ---- the calamity records of the runs (was EETechCapture.cpp's calamity part): CALW, CCAS, CALT, CONT

/// The event lists the hooks collect while a run's record is open (the physics thread's; a run inside a run's
/// collects into the outer one, as the C++'s file statics did).
struct Events {
    bytes: Vec<u8>,
    count: u32,
    collecting: i64,
}

impl Events {
    const fn new() -> Events {
        Events { bytes: Vec::new(), count: 0, collecting: 0 }
    }
    fn clear(&mut self) {
        self.bytes.clear();
        self.count = 0;
    }
    fn push(&mut self, op: i32, a: i32, b: i32, c: f32, d: f32) {
        for v in [op as i32, a as i32, b as i32] {
            self.bytes.extend_from_slice(&v.to_le_bytes());
        }
        self.bytes.extend_from_slice(&c.to_le_bytes());
        self.bytes.extend_from_slice(&d.to_le_bytes());
        self.count += 1;
    }
    /// The record's tail: the event count and the events; the list cleared.
    fn drain_into(&mut self, r: &mut Record) {
        r.u32(self.count);
        r.0.extend_from_slice(&self.bytes);
        self.clear();
    }
}

static UPDATE_EVENTS: std::sync::Mutex<Events> = std::sync::Mutex::new(Events::new());
static START_EVENTS: std::sync::Mutex<Events> = std::sync::Mutex::new(Events::new());
static CONTAGION_EVENTS: std::sync::Mutex<Events> = std::sync::Mutex::new(Events::new());
static CAN_CAST_DEPTH: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn events(list: &std::sync::Mutex<Events>) -> std::sync::MutexGuard<'_, Events> {
    list.lock().unwrap_or_else(|e| e.into_inner())
}

fn unit_id(u: P) -> u32 {
    if u != 0 {
        // SAFETY: a live unit's record
        unsafe { (*crate::gamecpp::records::un_rts(u)).mUnitID as u32 }
    } else {
        0xffff_ffff
    }
}

/// The calamity's numeric state (no pointers: whether the units are set, and their ids).
fn calamity_state(r: &mut Record, k: P) {
    // SAFETY: the calamity's members
    let (f, at, shake, tile, handle) = unsafe {
        (
            *crate::gamecpp::records::cal_fields(k),
            super::records::cal_links(k).mTargetLocation,
            super::records::cal_links(k).mShakeLocation,
            super::records::cal_tile(k),
            super::records::cal_links(k).mEffectHandle.mValue,
        )
    };
    let (target, caster) =
        (super::records::cal_links(k).mTargetUnit as P, (super::records::cal_links(k).mCasterUnit as P));
    r.f32(f.mTimeAlive);
    r.f32(f.mFloatPlaceHolder1);
    r.f32(f.mFloatPlaceHolder2);
    r.i32(f.mIntPlaceHolder1 as i32);
    r.i32(f.mIntPlaceHolder2 as i32);
    r.u32(
        f.mBoolPlaceHolder1 as u32
            | (f.mBoolPlaceHolder2 as u32) << 1
            | (f.mInitialized as u32) << 2
            | (f.mHasTargetLocation as u32) << 3
            | (f.mHasTargetUnit as u32) << 4
            | ((target != 0) as u32) << 5
            | ((caster != 0) as u32) << 6,
    );
    for v in [at.x, at.y, at.z, shake.x, shake.y, shake.z] {
        r.f32(v);
    }
    r.u32(handle);
    for v in [f.mEpicenterFactor, f.mHeight, f.mDiscreteUpdateTime, f.mTimeElapsedSinceLastUpdate] {
        r.f32(v);
    }
    r.i32(tile[0] as i32 as i32);
    r.i32(tile[1] as i32 as i32);
    r.u32(unit_id(target));
    r.u32(unit_id(caster));
    r.u32(f.mPlayerNumber as u32);
}

/// EECalamityCaptureEventHook: a world call of the update being recorded.
pub fn ee_gamecpp_capture_calamity_event(op: i32, a: i32, b: i32, c: f32, d: f32) {
    let mut e = events(&UPDATE_EVENTS);
    if e.collecting == 0 {
        return;
    }
    e.push(op, a, b, c, d);
}

/// EECalamityCaptureUpdate: the class's Update of the calamity and, capturing, its CALW record.
pub fn ee_gamecpp_capture_calamity_update(kl: *mut c_void, k: *mut c_void, elapsed: f32) -> i32 {
    let (kl, k) = (kl as P, k as P);
    if !active() {
        return super::calamity_objects::ee_gamecpp_calamity_class_run(
            kl as *mut c_void,
            k as *mut c_void,
            cc::EE_CALAMITY_RUN_UPDATE,
            elapsed,
        );
    }
    let mut r = Record::default();
    r.i32(klass(kl).mClassEnum as i32);
    calamity_state(&mut r, k);
    r.f32(elapsed);
    {
        let mut e = events(&UPDATE_EVENTS);
        e.clear();
        e.collecting += 1;
    }
    let result = super::calamity_objects::ee_gamecpp_calamity_class_run(
        kl as *mut c_void,
        k as *mut c_void,
        cc::EE_CALAMITY_RUN_UPDATE,
        elapsed,
    );
    events(&UPDATE_EVENTS).collecting -= 1;
    calamity_state(&mut r, k);
    r.i32(result as i32);
    events(&UPDATE_EVENTS).drain_into(&mut r);
    r.commit(b"CALW");
    result
}

/// EECalamityCanCastEnter: whether the scope is the outermost.
pub fn ee_gamecpp_capture_can_cast_enter() -> bool {
    CAN_CAST_DEPTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0
}

/// EECalamityCanCastLeave.
pub fn ee_gamecpp_capture_can_cast_leave() {
    CAN_CAST_DEPTH.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
}

#[allow(clippy::too_many_arguments)]
fn can_cast_record(kind: i32, kl: P, cx: P, at: Ge3DPoint, x: u32, y: u32, check: bool, target: P, result: i32) {
    let mut r = Record::default();
    r.i32(kind);
    r.i32(klass(kl).mClassEnum as i32);
    r.u32(unit_id(cx));
    for v in [at.x, at.y, at.z] {
        r.f32(v);
    }
    r.u32(x as u32);
    r.u32(y as u32);
    r.u32(check as u32);
    r.u32(unit_id(target));
    r.i32(result as i32);
    r.commit(b"CCAS");
}

/// EECalamityCanCastScope::Record: an outermost CanCastAt's CCAS record (kind 0); the result.
///
/// # Safety
/// `at` is three floats.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_gamecpp_capture_can_cast_record(
    outermost: bool,
    kl: *mut c_void,
    cx: *mut c_void,
    at: *const [f32; 3],
    x: u32,
    y: u32,
    check: bool,
    target: *mut c_void,
    result: i32,
) -> i32 {
    if outermost && active() {
        // SAFETY: the caller's contract
        let p = unsafe { *at };
        can_cast_record(0, kl as P, cx as P, Ge3DPoint::new(p[0], p[1], p[2]), x, y, check, target as P, result);
    }
    result
}

/// The player's `skip`-th living unit with a complex unit.
fn living_unit(pl: P, skip: i64) -> P {
    let mut skip = skip;
    let mut u = pobj(pl).mFirstUnit.raw();
    while u != 0 {
        // SAFETY: a live unit's record
        let alive = unsafe { (*crate::gamecpp::records::un_fields(u)).mHitPoints } > 0;
        if crate::gamecpp::records::un(u).mComplexUnit.is_some() && alive {
            if skip == 0 {
                return u;
            }
            skip -= 1;
        }
        u = crate::gamecpp::records::unit_next(u);
    }
    0
}

/// CCAS kind 1: the sweep (every five game minutes): each class cast by each player's first living unit at six
/// points with four targets, checked and (for the first target at the first two points) unchecked; nature's cast for
/// the global classes.
pub fn ee_gamecpp_capture_calamity_sweep() {
    let m = super::calamity_objects::calamity_manager();
    if m == 0 {
        return;
    }
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    // SAFETY: the world's mNumPlayers
    let n = crate::gamecpp::records::world_rts(world).mNumPlayers;
    // SAFETY: the live world's map's record
    let size = unsafe { (*super::map::map_rts(super::records::world_rts(world).mMap as P)).mSize };
    let tile = |u: P| {
        // SAFETY: a live unit's record
        let t = unsafe { *crate::gamecpp::records::un_rts(u) };
        (t.mTileX, t.mTileY)
    };
    for row in 0..super::calamity_objects::mgr(m).mCalamityClasses.len() as u32 {
        let kl = super::calamity_objects::ee_gamecpp_calamity_class_of(m as *mut c_void, row) as P;
        if kl == 0 {
            continue;
        }
        for p in 1..n {
            let pl = crate::gamecpp::records::world_player(world, p as usize);
            let other = crate::gamecpp::records::world_player(world, if p + 1 < n { p + 1 } else { 1 } as usize);
            if pl == 0 || other == 0 {
                continue;
            }
            let caster = living_unit(pl, 0);
            if caster == 0 {
                continue;
            }
            let targets = [0, living_unit(other, 0), caster, living_unit(pl, 1)];
            let far = living_unit(other, 3);
            let (cx, cy) = tile(caster);
            let t1 = if targets[1] != 0 { tile(targets[1]) } else { (size / 2, size / 2) };
            let ft = if far != 0 { tile(far) } else { (1, size / 2) };
            let points: [(i32, i32); 6] =
                [(cx, cy), t1, (size / 2, size / 2), (cx + 3, cy - 2), ft, (size + 5, size + 5)];
            for (i, &(px, py)) in points.iter().enumerate() {
                for (t, &target) in targets.iter().enumerate() {
                    let (x, y) = (px as u32, py as u32);
                    let at = Ge3DPoint::new(x as i32 as f32 + 0.5, y as i32 as f32 + 0.5, 0.0);
                    let unit = crate::gamecpp::records::complex_of(caster);
                    let cast = |unit: P, check: bool, target: P| {
                        // SAFETY: the live class, unit and target; `at` three floats
                        unsafe {
                            super::calamity_objects::ee_gamecpp_calamity_class_can_cast(
                                kl as *mut c_void,
                                unit as *mut c_void,
                                &at as *const Ge3DPoint as *const [f32; 3],
                                x,
                                y,
                                check,
                                target as *mut c_void,
                            )
                        }
                    };
                    let result = cast(unit, true, target);
                    can_cast_record(1, kl, unit, at, x, y, true, target, result);
                    if t == 1 && i < 2 {
                        let result = cast(unit, false, target);
                        can_cast_record(1, kl, unit, at, x, y, false, target, result);
                    }
                    // nature's cast (no caster): only the classes cast at no location or unit read no caster
                    if t == 0 && cc::ee_calamity_class_target_kind(klass(kl).mClassEnum as i32) == 1 {
                        let result = cast(0, true, 0);
                        can_cast_record(1, kl, 0, at, x, y, true, 0, result);
                    }
                }
            }
        }
    }
}

/// What a start or stop changes on a unit (none: its id 0xffffffff).
fn unit_state(r: &mut Record, u: P) {
    r.u32(unit_id(u));
    if u == 0 {
        return;
    }
    // SAFETY: a live unit's record
    r.i32(unsafe { (*crate::gamecpp::records::un_fields(u)).mHitPoints } as i32);
    let cx = crate::gamecpp::records::complex_of(u);
    r.u32((cx != 0) as u32);
    if cx == 0 {
        return;
    }
    // SAFETY: a live complex unit's record
    let f = unsafe { &*crate::gamecpp::records::cx_fields(cx) };
    r.u32(f.mIsDisabled as u32 | (f.mIsTinted as u32) << 1 | (f.mIsDeletable as u32) << 2);
    r.u32(f.mDisabledReason as u32);
    r.f32(f.mSight);
    r.i32(f.mPositiveMorale as i32);
    r.i32(f.mNegativeMorale as i32);
    r.u32(f.mCloaked as u32);
    r.u32(f.mCalamityFlags as u32);
    r.u32(crate::gamecpp::records::cx(cx).mFireEffect.mValue);
    r.u32(f.mNumAreaEffects as u32);
}

fn start_state(r: &mut Record, k: P) {
    calamity_state(r, k);
    let rect = super::records::cal_links(k).mRectangle;
    for v in [rect.left, rect.top, rect.right, rect.bottom] {
        r.f32(v);
    }
    r.u32(
        (!super::records::cal_links(k).mSound.is_null()) as u32
            | ((!super::records::cal_links(k).mSecondarySound.is_null()) as u32) << 1,
    );
    unit_state(r, super::records::cal_links(k).mTargetUnit as P);
    unit_state(r, super::records::cal_links(k).mCasterUnit as P);
    let m = super::calamity_objects::contagion_rust();
    r.u32(m.helpers().len() as u32);
    r.i32(m.next_id as i32);
    let effects = !super::records::g_fields().mEffectManager.is_null();
    // the effect manager's only member, its Rust manager
    // SAFETY: the live effect manager's first word
    let fx = || unsafe {
        *(super::records::g_fields().mEffectManager as *const *const ee_render::gfx::ffi_manager::EeGfxEffectManager)
    };
    r.u32(if effects { ee_render::gfx::ffi_manager::ee_gfx_manager_count(fx(), false) } else { 0 });
    r.u32(if effects { ee_render::gfx::ffi_manager::ee_gfx_manager_count(fx(), true) } else { 0 });
}

/// EECalamityCaptureStartEventHook: a world call of the start or stop being recorded.
pub fn ee_gamecpp_capture_start_event(op: i32, a: i32, b: i32, c: f32, d: f32) {
    let mut e = events(&START_EVENTS);
    if e.collecting == 0 {
        return;
    }
    e.push(op, a, b, c, d);
}

/// EECalamityCaptureStartPoint: an effect's location (z as the int's bits; kCalamityStartEffect).
pub fn ee_gamecpp_capture_start_point(which: i32, x: f32, y: f32, z: f32) {
    let mut e = events(&START_EVENTS);
    if e.collecting == 0 {
        return;
    }
    e.push(1, which, z.to_bits() as i32 as i32, x, y);
}

/// EECalamityCaptureStart (`stop` false) and EECalamityCaptureStop: the class's Start or Stop and, capturing (and
/// not inside another one's record), its CALT record.
pub fn ee_gamecpp_capture_calamity_start(kl: *mut c_void, k: *mut c_void, stop: bool) -> bool {
    let (kl, k) = (kl as P, k as P);
    let run = |kl: P, k: P| -> bool {
        if stop {
            super::calamity_objects::ee_gamecpp_calamity_class_run(
                kl as *mut c_void,
                k as *mut c_void,
                cc::EE_CALAMITY_RUN_STOP,
                0.0,
            );
            false
        } else {
            super::calamity_objects::ee_gamecpp_calamity_class_run(
                kl as *mut c_void,
                k as *mut c_void,
                cc::EE_CALAMITY_RUN_START,
                0.0,
            ) != 0
        }
    };
    if !active() || events(&START_EVENTS).collecting != 0 {
        return run(kl, k);
    }
    let mut r = Record::default();
    r.i32(stop as i32);
    r.i32(klass(kl).mClassEnum as i32);
    start_state(&mut r, k);
    {
        let mut e = events(&START_EVENTS);
        e.clear();
        e.collecting += 1;
    }
    let result = run(kl, k);
    events(&START_EVENTS).collecting -= 1;
    start_state(&mut r, k);
    r.i32(result as i32);
    events(&START_EVENTS).drain_into(&mut r);
    r.commit(b"CALT");
    result
}

/// `EEContagionHelperUpdate`: the helper's update, blocked by immunity as its calamity's class says.
pub(crate) fn helper_update(helper: &mut EeContagionHelper, elapsed: f32) {
    let blocked = klass(super::records::cal_links(helper_calamity(helper)).mClass as P).mIsBlockedByImmunity;
    let params = super::calamity_objects::functor(helper.functor as P).params(blocked);
    helper.update(&mut CppWorld, &params, elapsed);
}

fn helper_calamity(helper: &EeContagionHelper) -> P {
    helper.calamity as P
}

fn helper_state(r: &mut Record, helper: &EeContagionHelper) {
    // SAFETY: a live helper's calamity and units
    unsafe {
        let f = helper.fields;
        let k = helper_calamity(helper);
        r.i32(f.mHelperID as i32);
        r.f32(f.mTimeSinceLastSpread);
        r.f32(f.mTimeSinceLastUpdate);
        let kf = if k != 0 { Some(*crate::gamecpp::records::cal_fields(k)) } else { None };
        r.f32(kf.map_or(0.0, |f| f.mTimeElapsedSinceLastUpdate));
        r.f32(kf.map_or(0.0, |f| f.mDiscreteUpdateTime));
        r.u32(helper.units.len() as u32);
        for &u in &helper.units {
            let u = u as P;
            r.u32(unit_id(u));
            r.i32((*crate::gamecpp::records::un_fields(u)).mHitPoints as i32);
            let cx = crate::gamecpp::records::complex_of(u);
            r.u32(if cx != 0 { (*crate::gamecpp::records::cx_fields(cx)).mCalamityFlags as u32 } else { 0xffff_ffff });
        }
    }
}

/// EECalamityCaptureContagionEventHook: a world call of the helper update being recorded.
pub fn ee_gamecpp_capture_contagion_event(op: i32, a: i32, b: i32, c: f32, d: f32) {
    let mut e = events(&CONTAGION_EVENTS);
    if e.collecting == 0 {
        return;
    }
    e.push(op, a, b, c, d);
}

/// EECalamityCaptureContagion: the helper's Update and, capturing (and not inside another one's record), its CONT
/// record.
pub fn ee_gamecpp_capture_contagion(helper: *mut c_void, elapsed: f32) {
    // SAFETY: the world's manager's live helper, by address (calamity.rs `HelperUpdate`)
    let hl = unsafe { &mut *(helper as *mut EeContagionHelper) };
    if !active() || events(&CONTAGION_EVENTS).collecting != 0 {
        helper_update(hl, elapsed);
        return;
    }
    let mut r = Record::default();
    let k = helper_calamity(hl);
    r.i32(if k != 0 { klass(super::records::cal_links(k).mClass as P).mClassEnum as i32 } else { -1 });
    helper_state(&mut r, hl);
    r.f32(elapsed);
    {
        let mut e = events(&CONTAGION_EVENTS);
        e.clear();
        e.collecting += 1;
    }
    helper_update(hl, elapsed);
    events(&CONTAGION_EVENTS).collecting -= 1;
    helper_state(&mut r, hl);
    events(&CONTAGION_EVENTS).drain_into(&mut r);
    r.commit(b"CONT");
}

/// EETechCaptureCastCalamities (EE-SIM --calamities): at the k-th call, every class whose row is k modulo 8 cast by
/// each computer player's first living unit on (or at, or for) the next player's (CALI first, CALK each time).
pub fn ee_gamecpp_capture_cast_calamities(call: i32) {
    if call == 0 {
        ee_gamecpp_capture_calamity_classes(); // CALI (ee/EECalamityCapture.h)
    }
    ee_gamecpp_capture_calamity_saves(); // CALK
    let m = super::calamity_objects::calamity_manager();
    if m == 0 {
        return;
    }
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    // SAFETY: the world's mNumPlayers
    let n = crate::gamecpp::records::world_rts(world).mNumPlayers;
    let first_living = |pl: P| living_unit(pl, 0);
    for row in 0..64 as u32 {
        if (row % 8) as i32 != call % 8 {
            continue;
        }
        let kl = super::calamity_objects::ee_gamecpp_calamity_class_of(m as *mut c_void, row) as P;
        if kl == 0 {
            continue;
        }
        let kind = cc::ee_calamity_class_target_kind(klass(kl).mClassEnum as i32);
        for p in 2..n {
            let pl = crate::gamecpp::records::world_player(world, p as usize);
            let other = crate::gamecpp::records::world_player(world, if p + 1 < n { p + 1 } else { 2 } as usize);
            if pl == 0 || other == 0 {
                continue;
            }
            let (caster, target) = (first_living(pl), first_living(other));
            if caster == 0 || target == 0 {
                continue;
            }
            // SAFETY: the live player's record
            let player = unsafe { (*crate::gamecpp::records::pl_rts(pl)).mPlayerID };
            let cid = unit_id(caster) as u32;
            let create = super::calamity_objects::ee_gamecpp_calamity_create;
            if kind == 3 {
                create(m as *mut c_void, 2, row, cid, unit_id(target) as u32, 0, 0, player);
            } else if kind == 2 {
                // SAFETY: a live unit's record
                let t = unsafe { *crate::gamecpp::records::un_rts(target) };
                create(m as *mut c_void, 1, row, cid, 0, t.mTileX, t.mTileY, player);
            } else if kind == 1 {
                create(m as *mut c_void, 0, row, cid, 0, 0, 0, player);
            }
        }
    }
}

/// A graphic effect's record (`EEGraphicEffect`: ee_render effect_reads.rs, the layout registered before `main`).
pub(super) fn gfx_effect(e: P) -> &'static ee_data::tables::EeDataGraphicEffectFields {
    ee_render::gfx::effect_reads::GraphicEffect(e).fields()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_its_fields_little_endian() {
        let mut r = Record::default();
        r.u32(1);
        r.i32(-1);
        r.f32(1.0);
        assert_eq!(r.0, [1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0x80, 0x3f]);
    }
}
