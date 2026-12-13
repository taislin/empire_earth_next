//! The calamity classes' own data and the per-class virtuals around their Rust `Start`/`Stop`/`Update`
//! (`src/Empire Earth/Calamities/EECalamityClass.cpp`; the twenty `EECC*` classes are gone, their world steps are the
//! host's, `EECalamityUpdate.cpp`).
//!
//! Every class's numbers are one record, [`EeCalamityClassFields`], that `EECalamityClass` derives from: the base
//! members with their C++ names and types, then the union of the subclasses' numbers (each name is one class's
//! member, or the same member of several classes; the area effects' and the leprosy's radius in tiles is
//! `mRadiusTiles`, the teleport's float damage share `mDamageShare`, the functors' constructor arguments the classes
//! kept in locals `mSpreadTime` and `mFunctorFlag`). The class's effect, sound and functor pointers stay C++ members
//! of the base (`mGraphicEffect1..4`, `mSound`, `mSecondarySound`, `mFunctor`).
//!
//! What each class did in its own overrides is a table by its enum (`mClassEnum`, the `EECalamityEnum`):
//! - [`get_mode`]: how `Initialize` fetched each effect and sound (unconditionally, when the id is not 0, when it is
//!   above 0), [`fill`]: the numbers `Initialize` computed from the db record and the effects;
//! - [`media_step`]: `LoadMedia`'s, `UnloadMedia`'s and the destructor's steps in each class's order;
//! - [`sound_mode`]: `PlaySound`; [`functor_kind`]: the contagion functor `Initialize` made; [`target_kind`]: the
//!   base class the manager makes for the kind (the subclasses are gone: their world steps are EECalamityUpdate.cpp's);
//! - [`run`]: the parameters and sounds `Start`, `Stop` and `Update` handed to the Rust bodies;
//! - [`reset`]: `Reset(calamity)`; [`cast_fields`] and [`targets_by_functor`]: `IsValidLocation` and `IsValidTarget`.
//!
//! Arithmetic as the C++ (RUST_PLAN 2.1): the `unsigned long` sums wrap, the conversions to `float` round to nearest,
//! `UMFloatToLong` is the UCRT's `lrintf`.

// the records keep the C++ member names; c_long/c_ulong are 32 bits on Windows: the casts are needed elsewhere
#![allow(non_snake_case, clippy::unnecessary_cast)]

use crate::tech::calamity_start::EE_CALAMITY_POSITIVE;
use crate::tech::calamity_update::{
    kind, EeCalamityParams, EE_CALAMITY_BLOCKED_BY_IMMUNITY, EE_CALAMITY_EFFECT1, EE_CALAMITY_EFFECT2,
    EE_CALAMITY_SECONDARY_SOUND, EE_CALAMITY_SOUND,
};
use crate::world::unit_class_fields::{EeCxxGraphicEffect, EeCxxSoundObject};

/// One record of `db\dbcalamity.dat` as `EECalamityManager::LoadCalamityClasses` reads it (`EECalamityData`, the C++
/// name of this record; 236 bytes on every target). Gap-free, from the file itself (36 records of 0xec bytes): the
/// name, then floats, ids and flags. Field names are provisional unless a reader names them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeCalamityData {
    /// +0x00 ("Undefined", "Global Warming", ... "Special Location")
    pub mLabel: [u8; 100],
    /// +0x64 (line of sight: the bonus)
    pub mFloatParam1: f32,
    /// +0x68 (plague: functor argument)
    pub mFloatParam2: f32,
    /// +0x6c (earthquake Initialize 0xb0765)
    pub mQuakeMinimumStrength: f32,
    /// +0x70 (earthquake Initialize)
    pub mQuakeStrength: f32,
    /// +0x74 (0 in every record)
    pub mUnused1: f32,
    /// +0x78 -> EECalamityClass +0x1c (rounded)
    pub mRange: f32,
    /// +0x7c (128..: the record's id)
    pub mUnusedDatabaseID: i32,
    /// +0x80 -> +0x18 (an enum, as the class member it fills)
    pub mID: i32,
    /// +0x84 -> +0x08
    pub mClassEnum: i32,
    /// +0x88
    pub mUnusedTargetKind: i32,
    /// +0x8c -> +0x04 (as float)
    pub mLifeTime: i32,
    /// +0x90 (1 in every record)
    pub mUnused2: i32,
    /// +0x94 EEGraphicEffect table index (area effects: +0x28)
    pub mGraphicEffectID1: i32,
    /// +0x98 (area effects: +0x2c)
    pub mGraphicEffectID2: i32,
    /// +0x9c (mind control: +0x30)
    pub mGraphicEffectID3: i32,
    /// +0xa0 (time warp: +0x34)
    pub mGraphicEffectID4: i32,
    /// +0xa4 (0 in every record)
    pub mUnused3: i32,
    /// +0xa8 (0)
    pub mUnused4: i32,
    /// +0xac (0)
    pub mUnused5: i32,
    /// +0xb0 (drop object: the unit class to drop)
    pub mUnitClassIndex: i32,
    /// +0xb4 (area effects: +0x44)
    pub mIntParam1: i32,
    /// +0xb8 (area effects: +0x3c)
    pub mIntParam2: i32,
    /// +0xbc (area effects: functor argument)
    pub mIntParam3: i32,
    /// +0xc0 (fire: functor argument)
    pub mIntParam4: i32,
    /// +0xc4 (earthquake Initialize)
    pub mIntParam5: i32,
    /// +0xc8 (hurricane: the map area its location needs)
    pub mIntParam6: i32,
    /// +0xcc (1 in 31 of 36 records)
    pub mUnused6: bool,
    /// +0xcd (extra damage: functor argument)
    pub mBoolParam1: bool,
    /// +0xce (0 in every record)
    pub mUnused7: bool,
    /// +0xcf (0)
    pub mUnused8: bool,
    /// +0xd0 -> +0x26
    pub mIsCastByAllSelected: bool,
    /// +0xd1 -> +0x25
    pub mIsBlockedByImmunity: bool,
    /// +0xd4 EESoundObject table index (area effects: +0x34)
    pub mSoundID: i32,
    /// +0xd8 (plague: its second sound)
    pub mSecondarySoundID: i32,
    /// +0xdc -> +0x20
    pub mCost: i32,
    /// +0xe0 -> +0x10
    pub mUnitSet: u32,
    /// +0xe4 -> +0x14
    pub mNameID: i32,
    /// +0xe8 -> +0x24
    pub mUnusedClassFlag: bool,
}

const _: () = assert!(core::mem::size_of::<EeCalamityData>() == 236);

impl EeCalamityData {
    /// Decode a little-endian database record without copying padding or
    /// constructing an invalid Rust boolean from a noncanonical flag.
    pub fn from_db_bytes(bytes: &[u8; std::mem::size_of::<Self>()]) -> Self {
        use std::mem::offset_of;
        let word = |at: usize| bytes[at..at + 4].try_into().unwrap();
        Self {
            mLabel: std::array::from_fn(|i| bytes[offset_of!(Self, mLabel) + i]),
            mFloatParam1: f32::from_le_bytes(word(offset_of!(Self, mFloatParam1))),
            mFloatParam2: f32::from_le_bytes(word(offset_of!(Self, mFloatParam2))),
            mQuakeMinimumStrength: f32::from_le_bytes(word(offset_of!(Self, mQuakeMinimumStrength))),
            mQuakeStrength: f32::from_le_bytes(word(offset_of!(Self, mQuakeStrength))),
            mUnused1: f32::from_le_bytes(word(offset_of!(Self, mUnused1))),
            mRange: f32::from_le_bytes(word(offset_of!(Self, mRange))),
            mUnusedDatabaseID: i32::from_le_bytes(word(offset_of!(Self, mUnusedDatabaseID))),
            mID: i32::from_le_bytes(word(offset_of!(Self, mID))),
            mClassEnum: i32::from_le_bytes(word(offset_of!(Self, mClassEnum))),
            mUnusedTargetKind: i32::from_le_bytes(word(offset_of!(Self, mUnusedTargetKind))),
            mLifeTime: i32::from_le_bytes(word(offset_of!(Self, mLifeTime))),
            mUnused2: i32::from_le_bytes(word(offset_of!(Self, mUnused2))),
            mGraphicEffectID1: i32::from_le_bytes(word(offset_of!(Self, mGraphicEffectID1))),
            mGraphicEffectID2: i32::from_le_bytes(word(offset_of!(Self, mGraphicEffectID2))),
            mGraphicEffectID3: i32::from_le_bytes(word(offset_of!(Self, mGraphicEffectID3))),
            mGraphicEffectID4: i32::from_le_bytes(word(offset_of!(Self, mGraphicEffectID4))),
            mUnused3: i32::from_le_bytes(word(offset_of!(Self, mUnused3))),
            mUnused4: i32::from_le_bytes(word(offset_of!(Self, mUnused4))),
            mUnused5: i32::from_le_bytes(word(offset_of!(Self, mUnused5))),
            mUnitClassIndex: i32::from_le_bytes(word(offset_of!(Self, mUnitClassIndex))),
            mIntParam1: i32::from_le_bytes(word(offset_of!(Self, mIntParam1))),
            mIntParam2: i32::from_le_bytes(word(offset_of!(Self, mIntParam2))),
            mIntParam3: i32::from_le_bytes(word(offset_of!(Self, mIntParam3))),
            mIntParam4: i32::from_le_bytes(word(offset_of!(Self, mIntParam4))),
            mIntParam5: i32::from_le_bytes(word(offset_of!(Self, mIntParam5))),
            mIntParam6: i32::from_le_bytes(word(offset_of!(Self, mIntParam6))),
            mUnused6: bytes[offset_of!(Self, mUnused6)] != 0,
            mBoolParam1: bytes[offset_of!(Self, mBoolParam1)] != 0,
            mUnused7: bytes[offset_of!(Self, mUnused7)] != 0,
            mUnused8: bytes[offset_of!(Self, mUnused8)] != 0,
            mIsCastByAllSelected: bytes[offset_of!(Self, mIsCastByAllSelected)] != 0,
            mIsBlockedByImmunity: bytes[offset_of!(Self, mIsBlockedByImmunity)] != 0,
            mSoundID: i32::from_le_bytes(word(offset_of!(Self, mSoundID))),
            mSecondarySoundID: i32::from_le_bytes(word(offset_of!(Self, mSecondarySoundID))),
            mCost: i32::from_le_bytes(word(offset_of!(Self, mCost))),
            mUnitSet: u32::from_le_bytes(word(offset_of!(Self, mUnitSet))),
            mNameID: i32::from_le_bytes(word(offset_of!(Self, mNameID))),
            mUnusedClassFlag: bytes[offset_of!(Self, mUnusedClassFlag)] != 0,
        }
    }
}

#[test]
fn database_flags_and_words_do_not_depend_on_padding() {
    let mut bytes = [0; std::mem::size_of::<EeCalamityData>()];
    bytes[128..132].copy_from_slice(&(-27i32).to_le_bytes());
    bytes[std::mem::offset_of!(EeCalamityData, mBoolParam1)] = 255;
    bytes[std::mem::offset_of!(EeCalamityData, mSoundID) - 1] = 47;
    let record = EeCalamityData::from_db_bytes(&bytes);
    assert_eq!(record.mID, -27);
    assert!(record.mBoolParam1);
    assert!(!record.mIsBlockedByImmunity);
    assert_eq!(record.mSoundID, 0);
}

impl Default for EeCalamityData {
    fn default() -> Self {
        Self {
            mLabel: [0; 100],
            mFloatParam1: 0.0,
            mFloatParam2: 0.0,
            mQuakeMinimumStrength: 0.0,
            mQuakeStrength: 0.0,
            mUnused1: 0.0,
            mRange: 0.0,
            mUnusedDatabaseID: 0,
            mID: 0,
            mClassEnum: 0,
            mUnusedTargetKind: 0,
            mLifeTime: 0,
            mUnused2: 0,
            mGraphicEffectID1: 0,
            mGraphicEffectID2: 0,
            mGraphicEffectID3: 0,
            mGraphicEffectID4: 0,
            mUnused3: 0,
            mUnused4: 0,
            mUnused5: 0,
            mUnitClassIndex: 0,
            mIntParam1: 0,
            mIntParam2: 0,
            mIntParam3: 0,
            mIntParam4: 0,
            mIntParam5: 0,
            mIntParam6: 0,
            mUnused6: false,
            mBoolParam1: false,
            mUnused7: false,
            mUnused8: false,
            mIsCastByAllSelected: false,
            mIsBlockedByImmunity: false,
            mSoundID: 0,
            mSecondarySoundID: 0,
            mCost: 0,
            mUnitSet: 0,
            mNameID: 0,
            mUnusedClassFlag: false,
        }
    }
}

/// A calamity class's numbers (`EECalamityClass` derives from it). The base members first, in their order; then
/// (units round 15) its effects, sounds and contagion functor (owned), each set as its class's Initialize set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeCalamityClassFields {
    pub mLifeTime: f32,
    pub mClassEnum: i32,
    /// Each class's calamity flag bit (set on the units it holds).
    pub mClassFlags: u32,
    pub mUnitSet: u32,
    pub mNameID: i32,
    /// The record's id (`EECalamityKind`).
    pub mID: i32,
    pub mRange: i32,
    pub mCost: i32,
    pub mB24: bool,
    pub mIsBlockedByImmunity: bool,
    pub mIsCastByAllSelected: bool,
    pub mOverWater: bool,
    pub mPositive: bool,
    pub mFunctorFlag: bool,
    /// The earthquake's, the hurricane's, the leprosy's, the plague's and the fire's damage.
    pub mDamage: i32,
    /// The earthquake's and the hurricane's tick time.
    pub mTickTime: i32,
    pub mShake: i32,
    pub mCrackCount: i32,
    pub mArea: i32,
    /// The hurricane's, the volcano's, the meteor storm's and the drop object's unit class.
    pub mUnitClassIndex: i32,
    /// The time warp's and the teleport's `EEFindPlacement` range.
    pub mPlacementRange: i32,
    pub mDepartTime: i32,
    pub mAwayTime: i32,
    pub mHoldTime: i32,
    /// The morale's effect duration.
    pub mEffectDuration: i32,
    /// The area effects' and the leprosy's first effect's duration.
    pub mEffect1Duration: u32,
    pub mEffect2Time: i32,
    pub mEffectTime2: u32,
    pub mEffectTime3: u32,
    /// The area effects' and the leprosy's radius in tiles (their `mRadius`).
    pub mRadiusTiles: u32,
    /// The area effect's damage factor.
    pub mDamageFactor: i32,
    pub mBurn: i32,
    /// The functors' spread, update or damage time (a local of the classes' `Initialize`).
    pub mSpreadTime: i32,
    pub mL3C: i32,
    pub mL40: i32,
    pub mL48: i32,
    /// The teleport's share of the caster's hit points (its `mDamageFactor`).
    pub mDamageShare: f32,
    pub mDuration: f32,
    /// The earthquake's, the hurricane's, the fire's, the meteor storm's (and the plague functor's) radius.
    pub mRadius: f32,
    pub mShakeInterval: f32,
    pub mVolume: f32,
    pub mQuakeVolume: f32,
    pub mMinimumFactor: f32,
    pub mQuakeMinimumFactor: f32,
    pub mSpeed: f32,
    pub mSourceSpeed: f32,
    pub mFalloff: f32,
    /// The fire's (and the plague functor's) chance.
    pub mChance: f32,
    pub mMaximumRadius: f32,
    pub mMinimumRadius: f32,
    pub mMinimumInterval: f32,
    pub mMaximumInterval: f32,
    pub mSightBonus: f32,
    /// the record's effects +0x94..+0xa0
    pub mGraphicEffect1: *mut EeCxxGraphicEffect,
    pub mGraphicEffect2: *mut EeCxxGraphicEffect,
    pub mGraphicEffect3: *mut EeCxxGraphicEffect,
    pub mGraphicEffect4: *mut EeCxxGraphicEffect,
    /// the record's sounds +0xd4, +0xd8
    pub mSound: *mut EeCxxSoundObject,
    pub mSecondarySound: *mut EeCxxSoundObject,
    pub mFunctor: *mut EeCxxContagionFunctor,
}

impl Default for EeCalamityClassFields {
    fn default() -> Self {
        Self {
            mLifeTime: 0.0,
            mClassEnum: 0,
            mClassFlags: 0,
            mUnitSet: 0,
            mNameID: 0,
            mID: 0,
            mRange: 0,
            mCost: 0,
            mB24: false,
            mIsBlockedByImmunity: false,
            mIsCastByAllSelected: false,
            mOverWater: false,
            mPositive: false,
            mFunctorFlag: false,
            mDamage: 0,
            mTickTime: 0,
            mShake: 0,
            mCrackCount: 0,
            mArea: 0,
            mUnitClassIndex: 0,
            mPlacementRange: 0,
            mDepartTime: 0,
            mAwayTime: 0,
            mHoldTime: 0,
            mEffectDuration: 0,
            mEffect1Duration: 0,
            mEffect2Time: 0,
            mEffectTime2: 0,
            mEffectTime3: 0,
            mRadiusTiles: 0,
            mDamageFactor: 0,
            mBurn: 0,
            mSpreadTime: 0,
            mL3C: 0,
            mL40: 0,
            mL48: 0,
            mDamageShare: 0.0,
            mDuration: 0.0,
            mRadius: 0.0,
            mShakeInterval: 0.0,
            mVolume: 0.0,
            mQuakeVolume: 0.0,
            mMinimumFactor: 0.0,
            mQuakeMinimumFactor: 0.0,
            mSpeed: 0.0,
            mSourceSpeed: 0.0,
            mFalloff: 0.0,
            mChance: 0.0,
            mMaximumRadius: 0.0,
            mMinimumRadius: 0.0,
            mMinimumInterval: 0.0,
            mMaximumInterval: 0.0,
            mSightBonus: 0.0,
            mGraphicEffect1: std::ptr::null_mut(),
            mGraphicEffect2: std::ptr::null_mut(),
            mGraphicEffect3: std::ptr::null_mut(),
            mGraphicEffect4: std::ptr::null_mut(),
            mSound: std::ptr::null_mut(),
            mSecondarySound: std::ptr::null_mut(),
            mFunctor: std::ptr::null_mut(),
        }
    }
}

/// `EEContagionFunctor` (opaque; rust/cbindgen.toml's rename)
pub struct EeCxxContagionFunctor {
    _opaque: [u8; 0],
}

/// What the C++ knows of the class's effects and sounds when it asks: which are set
/// (`EE_CALAMITY_MEDIA_EFFECT1 << i`, `EE_CALAMITY_MEDIA_SOUND`, `EE_CALAMITY_MEDIA_SECONDARY_SOUND`), each
/// effect's `mDuration`, `GetSize()` and `mTime1`, and the game variant's earthquake damage factor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCalamityClassMedia {
    pub present: u32,
    pub duration: [u32; 4],
    pub size: [f32; 4],
    pub time1: [u32; 4],
    pub quake_damage_factor: f32,
}

/// [`EeCalamityClassMedia::present`]: effect 1 (effect `i` is this shifted by `i - 1`).
pub const EE_CALAMITY_MEDIA_EFFECT1: u32 = 1;
/// [`EeCalamityClassMedia::present`]: the sound.
pub const EE_CALAMITY_MEDIA_SOUND: u32 = 16;
/// [`EeCalamityClassMedia::present`]: the secondary sound.
pub const EE_CALAMITY_MEDIA_SECONDARY_SOUND: u32 = 32;

impl EeCalamityClassMedia {
    fn has(&self, effect: usize) -> bool {
        self.present & (EE_CALAMITY_MEDIA_EFFECT1 << (effect - 1)) != 0
    }
}

/// How `Initialize` fetched a slot ([`get_mode`]).
pub const EE_CALAMITY_GET_NONE: u32 = 0;
/// `Get(id)` whatever the id (`Get(0)` is the table's first entry).
pub const EE_CALAMITY_GET_ALWAYS: u32 = 1;
/// `if (id != 0)`.
pub const EE_CALAMITY_GET_NONZERO: u32 = 2;
/// `if (id > 0)`.
pub const EE_CALAMITY_GET_POSITIVE: u32 = 3;

/// The slots of [`get_mode`]: effects 1-4 are 0-3, the sound 4, the secondary sound 5.
const NONE: u32 = EE_CALAMITY_GET_NONE;
const ALWAYS: u32 = EE_CALAMITY_GET_ALWAYS;
const NONZERO: u32 = EE_CALAMITY_GET_NONZERO;
const POSITIVE: u32 = EE_CALAMITY_GET_POSITIVE;

/// How the class's `Initialize` fetched slot `slot` (effects 1-4 as 0-3, the sound 4, the secondary sound 5). An
/// effect it fetched it referenced (the C++ references a non-null one; the classes that referenced without a test
/// would have crashed on a null one).
pub fn get_mode(class_enum: i32, slot: u32) -> u32 {
    let modes: [u32; 6] = match class_enum {
        kind::AREA_EFFECT => [NONZERO, NONZERO, NONZERO, NONE, NONZERO, NONE],
        kind::AE_EXTRA_DAMAGE => [POSITIVE, POSITIVE, NONE, NONE, ALWAYS, NONE],
        kind::AE_MIND_CONTROL => [POSITIVE, POSITIVE, POSITIVE, NONE, ALWAYS, NONE],
        kind::CLOAKING => [NONZERO, NONE, NONE, NONE, NONZERO, NONE],
        kind::DROP_OBJECT => [NONZERO, NONZERO, NONZERO, NONE, NONZERO, NONE],
        kind::EARTHQUAKE => [ALWAYS, ALWAYS, NONE, NONE, ALWAYS, NONE],
        kind::FIRE => [POSITIVE, ALWAYS, NONE, NONE, ALWAYS, NONE],
        kind::HURRICANE => [NONZERO, NONZERO, NONZERO, NONE, ALWAYS, NONE],
        kind::LEPROSY => [ALWAYS, NONE, NONE, NONE, ALWAYS, NONE],
        kind::LOGIC_BOMB => [NONZERO, NONZERO, NONZERO, NONE, NONZERO, NONE],
        kind::METEOR_STORM => [NONE, NONE, NONE, NONE, ALWAYS, NONE],
        kind::MORALE => [POSITIVE, NONE, NONE, NONE, ALWAYS, ALWAYS],
        kind::PLAGUE => [ALWAYS, NONE, NONE, NONE, ALWAYS, ALWAYS],
        kind::TELEPORT => [POSITIVE, POSITIVE, NONE, NONE, ALWAYS, ALWAYS],
        kind::TIME_WARP => [NONZERO, NONZERO, NONZERO, NONZERO, ALWAYS, ALWAYS],
        kind::VOLCANO => [ALWAYS, ALWAYS, ALWAYS, NONE, ALWAYS, NONE],
        _ => [NONE; 6],
    };
    modes.get(slot as usize).copied().unwrap_or(NONE)
}

/// Whether a slot of mode `mode` is fetched for the record's id `id`.
pub fn fetches(mode: u32, id: i32) -> bool {
    match mode {
        EE_CALAMITY_GET_ALWAYS => true,
        EE_CALAMITY_GET_NONZERO => id != 0,
        EE_CALAMITY_GET_POSITIVE => id > 0,
        _ => false,
    }
}

/// The calamity flag each class's constructor set (`mClassFlags`; the units its contagion holds carry it).
pub fn class_flags(class_enum: i32) -> u32 {
    match class_enum {
        kind::PLAGUE => 1,
        kind::LEPROSY => 2,
        kind::FIRE | kind::SPECIAL_ATTACK => 4,
        kind::AE_EXTRA_DAMAGE => 0x40,
        kind::AE_MIND_CONTROL => 0x80,
        _ => 0,
    }
}

/// `EECalamityClass::Initialize`'s common fields (the base's own `Initialize`), and the class's flag.
pub fn initialize_base(out: &mut EeCalamityClassFields, data: &EeCalamityData) {
    out.mClassEnum = data.mClassEnum as i32;
    out.mLifeTime = data.mLifeTime as f32;
    out.mUnitSet = data.mUnitSet as u32;
    out.mCost = data.mCost as i32;
    out.mRange = ee_base::math::um::lrintf(data.mRange) as i32;
    out.mIsBlockedByImmunity = data.mIsBlockedByImmunity;
    out.mIsCastByAllSelected = data.mIsCastByAllSelected;
    out.mB24 = data.mUnusedClassFlag;
    out.mNameID = data.mNameID as i32;
    out.mID = data.mID as i32;
    out.mClassFlags = class_flags(data.mClassEnum);
}

/// The numbers each class's `Initialize` set after the base's, from the record and its fetched effects (`media`).
/// An effect the class read without a test reads as 0 when it is missing (the original would have crashed).
pub fn fill(out: &mut EeCalamityClassFields, data: &EeCalamityData, media: &EeCalamityClassMedia) {
    let duration = |i: usize| media.duration[i - 1];
    match data.mClassEnum {
        kind::AREA_EFFECT => {
            out.mRadiusTiles = data.mIntParam1 as u32;
            out.mDamageFactor = data.mIntParam2 as i32;
            out.mSpreadTime = data.mIntParam3 as i32;
            out.mEffect1Duration = if media.has(1) { duration(1) as u32 } else { 600 };
        }
        kind::AE_EXTRA_DAMAGE | kind::AE_MIND_CONTROL => {
            out.mRadiusTiles = data.mIntParam1 as u32;
            out.mEffect1Duration = if media.has(1) { duration(1) as u32 } else { 0 };
            if media.has(2) {
                out.mEffect2Time = if data.mClassEnum == kind::AE_EXTRA_DAMAGE {
                    (duration(2) as u32).wrapping_add(out.mEffect1Duration) as i32
                } else {
                    out.mEffect1Duration as i32
                };
            }
            out.mFunctorFlag = data.mBoolParam1;
        }
        kind::CLOAKING => {
            if media.has(1) {
                out.mLifeTime = duration(1) as u32 as f32;
            }
        }
        kind::DROP_OBJECT => out.mUnitClassIndex = data.mUnitClassIndex as i32,
        kind::EARTHQUAKE => {
            out.mRadius = media.size[0];
            out.mMinimumFactor = data.mFloatParam1;
            out.mVolume = data.mFloatParam2;
            out.mQuakeMinimumFactor = data.mQuakeMinimumStrength;
            out.mQuakeVolume = data.mQuakeStrength;
            out.mSourceSpeed = duration(2) as u32 as f32 * 0.01f32;
            out.mFalloff = 1.0f32 / data.mIntParam1 as f32;
            out.mDamage = data.mIntParam2 as i32;
            out.mShake = data.mIntParam3 as i32;
            out.mShakeInterval = 1.0f32 / data.mIntParam4 as f32;
            out.mTickTime = data.mIntParam5 as i32;
            out.mCrackCount = data.mIntParam6 as i32;
            out.mDuration = duration(1) as u32 as f32 * 0.001f32;
            out.mSpeed = out.mRadius / out.mDuration;
        }
        kind::FIRE => {
            out.mBurn = data.mIntParam2 as i32;
            out.mDamage = data.mIntParam3 as i32;
            out.mSpreadTime = data.mIntParam4 as i32;
            out.mRadius = data.mFloatParam1;
            out.mChance = data.mFloatParam2;
        }
        kind::HURRICANE => {
            out.mDamage = data.mIntParam1 as i32;
            out.mArea = data.mIntParam6 as i32;
            out.mTickTime = data.mIntParam2 as i32;
            out.mRadius = data.mFloatParam1;
            out.mUnitClassIndex = data.mUnitClassIndex as i32;
            out.mOverWater = data.mBoolParam1;
        }
        kind::LEPROSY => {
            out.mRadiusTiles = data.mIntParam1 as u32;
            out.mDamage = data.mIntParam2 as i32;
            out.mSpreadTime = data.mIntParam3 as i32;
            out.mEffect1Duration = duration(1) as u32;
        }
        kind::LINE_OF_SIGHT => out.mSightBonus = data.mFloatParam1,
        kind::LOGIC_BOMB => {
            out.mEffectTime2 = if media.has(1) { duration(1) as u32 } else { 600 };
            if media.has(2) {
                out.mEffectTime3 = (duration(2) as u32).wrapping_add(out.mEffectTime2);
            }
        }
        kind::METEOR_STORM => {
            out.mLifeTime = data.mLifeTime as f32;
            out.mUnitClassIndex = data.mUnitClassIndex as i32;
            out.mRadius = data.mFloatParam1;
            out.mMinimumInterval = data.mIntParam2 as f32;
            out.mMaximumInterval = data.mIntParam3 as f32;
        }
        kind::MORALE => {
            if media.has(1) {
                out.mEffectDuration = duration(1) as i32;
            }
            out.mPositive = data.mBoolParam1;
        }
        kind::PLAGUE => {
            out.mDamage = data.mIntParam1 as i32;
            out.mRadius = data.mFloatParam1;
            out.mSpreadTime = data.mIntParam2 as i32;
            out.mChance = data.mFloatParam2;
        }
        kind::TELEPORT => {
            out.mDamageShare = data.mFloatParam1;
            out.mPlacementRange = data.mIntParam1 as i32;
            out.mHoldTime = if media.has(1) { duration(1) as i32 } else { 2000 };
        }
        kind::TIME_WARP => {
            out.mPlacementRange = data.mIntParam1 as i32;
            if media.has(1) {
                out.mDepartTime = duration(1) as i32;
            }
            out.mAwayTime = if media.has(2) { duration(2) as i32 } else { 3000 };
        }
        kind::VOLCANO => {
            out.mLifeTime = (duration(1) as u32).wrapping_add(media.time1[0] as u32) as f32;
            out.mL48 = data.mIntParam6 as i32;
            out.mUnitClassIndex = data.mUnitClassIndex as i32;
            out.mL3C = data.mIntParam2 as i32;
            out.mL40 = data.mIntParam3 as i32;
            out.mMinimumRadius = data.mIntParam4 as f32;
            out.mMaximumRadius = data.mIntParam5 as f32;
        }
        _ => {}
    }
}

/// The contagion functor `Initialize` made ([`functor_kind`]).
pub const EE_CALAMITY_FUNCTOR_NONE: u32 = 0;
/// `EEAreaEffectFunctor(effect 2, effect 3, mDamageFactor, mSpreadTime, unit set, mode)`.
pub const EE_CALAMITY_FUNCTOR_AREA: u32 = 1;
/// `EEAEExtraDamageFunctor(unit set, mode, mFunctorFlag)`.
pub const EE_CALAMITY_FUNCTOR_EXTRA_DAMAGE: u32 = 2;
/// `EEAEMindControlFunctor(effect 3, unit set, mode)`.
pub const EE_CALAMITY_FUNCTOR_MIND_CONTROL: u32 = 3;
/// `EEFireFunctor(effect 2, mBurn, mRadius, mChance, mDamage, mSpreadTime, unit set, mode)`.
pub const EE_CALAMITY_FUNCTOR_FIRE: u32 = 4;
/// `EELeprosyFunctor(mDamage, mSpreadTime, unit set, mode)`.
pub const EE_CALAMITY_FUNCTOR_LEPROSY: u32 = 5;
/// `EEPlagueFunctor(mRadius, mChance, mDamage, mSpreadTime, unit set, mode)`.
pub const EE_CALAMITY_FUNCTOR_PLAGUE: u32 = 6;

/// The functor the class's `Initialize` made last (its mode: 2 when the class is blocked by immunity, else 3).
pub fn functor_kind(class_enum: i32) -> u32 {
    match class_enum {
        kind::AREA_EFFECT => EE_CALAMITY_FUNCTOR_AREA,
        kind::AE_EXTRA_DAMAGE => EE_CALAMITY_FUNCTOR_EXTRA_DAMAGE,
        kind::AE_MIND_CONTROL => EE_CALAMITY_FUNCTOR_MIND_CONTROL,
        kind::FIRE => EE_CALAMITY_FUNCTOR_FIRE,
        kind::LEPROSY => EE_CALAMITY_FUNCTOR_LEPROSY,
        kind::PLAGUE => EE_CALAMITY_FUNCTOR_PLAGUE,
        _ => EE_CALAMITY_FUNCTOR_NONE,
    }
}

/// What a class is cast at ([`target_kind`]; its `GetTargetKind`): no class of the kind.
pub const EE_CALAMITY_TARGET_NONE: u32 = 0;
/// `EEGlobalCalamityClass` (1): nothing (the cloaking, the line of sight).
pub const EE_CALAMITY_TARGET_GLOBAL: u32 = 1;
/// `EELocationCalamityClass` (2): a tile.
pub const EE_CALAMITY_TARGET_LOCATION: u32 = 2;
/// `EEUnitCalamityClass` (3): a unit.
pub const EE_CALAMITY_TARGET_UNIT: u32 = 3;

/// The base `EECalamityManager::LoadCalamityClasses` makes for a record's kind (the base each `EECC*` class derived
/// from); none for kinds 1, 2, 5, 6, 11, 12 and unknown ones.
pub fn target_kind(class_enum: i32) -> u32 {
    match class_enum {
        kind::CLOAKING | kind::LINE_OF_SIGHT => EE_CALAMITY_TARGET_GLOBAL,
        kind::EARTHQUAKE
        | kind::HURRICANE
        | kind::LEPROSY
        | kind::VOLCANO
        | kind::TELEPORT
        | kind::AREA_EFFECT
        | kind::AE_EXTRA_DAMAGE
        | kind::AE_MIND_CONTROL
        | kind::METEOR_STORM
        | kind::SPECIAL_LOCATION => EE_CALAMITY_TARGET_LOCATION,
        kind::PLAGUE
        | kind::FIRE
        | kind::MORALE
        | kind::TIME_WARP
        | kind::SPECIAL_ATTACK
        | kind::CONSCRIPTION
        | kind::LOGIC_BOMB
        | kind::DROP_OBJECT => EE_CALAMITY_TARGET_UNIT,
        _ => EE_CALAMITY_TARGET_NONE,
    }
}

/// The step lists of [`media_step`]: `LoadMedia(player, on demand)`.
pub const EE_CALAMITY_MEDIA_LOAD: u32 = 0;
/// `UnloadMedia(player)`.
pub const EE_CALAMITY_MEDIA_UNLOAD: u32 = 1;
/// The class's destructor.
pub const EE_CALAMITY_MEDIA_DESTROY: u32 = 2;

/// A step ([`media_step`]) after the last one.
pub const EE_CALAMITY_STEP_END: u32 = 0;
/// Effect 1..4 (`EE_CALAMITY_STEP_EFFECT1 + i - 1`): `Load(on demand)`, `Unload()` or `Dereference()` when it is
/// set.
pub const EE_CALAMITY_STEP_EFFECT1: u32 = 1;
/// The sound: `LoadMedia()` or `UnloadMedia()` when it is set.
pub const EE_CALAMITY_STEP_SOUND: u32 = 5;
/// The secondary sound, as the sound.
pub const EE_CALAMITY_STEP_SECONDARY_SOUND: u32 = 6;
/// The unit class `mUnitClassIndex`'s media: loaded when on demand and its media mask set to 0x7f, or unloaded.
pub const EE_CALAMITY_STEP_UNIT_MEDIA: u32 = 7;
/// The unit class `mUnitClassIndex`'s buttons: loaded or unloaded.
pub const EE_CALAMITY_STEP_UNIT_BUTTONS: u32 = 8;
/// The sound manager's `Unload` of the sound's sample (the volcano's destructor).
pub const EE_CALAMITY_STEP_SAMPLE: u32 = 9;
/// `delete mFunctor`.
pub const EE_CALAMITY_STEP_FUNCTOR: u32 = 10;

const E1: u32 = EE_CALAMITY_STEP_EFFECT1;
const E2: u32 = EE_CALAMITY_STEP_EFFECT1 + 1;
const E3: u32 = EE_CALAMITY_STEP_EFFECT1 + 2;
const E4: u32 = EE_CALAMITY_STEP_EFFECT1 + 3;
const S1: u32 = EE_CALAMITY_STEP_SOUND;
const S2: u32 = EE_CALAMITY_STEP_SECONDARY_SOUND;
const UM: u32 = EE_CALAMITY_STEP_UNIT_MEDIA;
const UB: u32 = EE_CALAMITY_STEP_UNIT_BUTTONS;
const SM: u32 = EE_CALAMITY_STEP_SAMPLE;
const FN: u32 = EE_CALAMITY_STEP_FUNCTOR;

fn media_steps(class_enum: i32, list: u32) -> &'static [u32] {
    let (load, unload, destroy): (&'static [u32], &'static [u32], &'static [u32]) = match class_enum {
        kind::AREA_EFFECT | kind::AE_EXTRA_DAMAGE | kind::AE_MIND_CONTROL => {
            (&[E1, E2, E3, S1], &[E1, E2, E3, S1], &[E2, E1, E3, FN])
        }
        kind::CLOAKING => (&[E1, S1], &[E1, S1], &[E1]),
        kind::DROP_OBJECT | kind::LOGIC_BOMB => (&[E1, E2, E3, S1], &[E1, E2, E3, S1], &[E1, E2, E3]),
        kind::EARTHQUAKE => (&[E2, E1, S1], &[E2, E1, S1], &[E2, E1]),
        kind::FIRE => (&[E1, E2, S1], &[E1, E2, S1], &[FN, E1, E2]),
        kind::HURRICANE => (&[E2, E3, S1, UM, UB], &[E2, E3, S1, UM, UB], &[E2, E3, E1]),
        kind::LEPROSY => (&[E1, S1], &[E1, S1], &[E1, FN]),
        kind::METEOR_STORM => (&[S1, UM], &[S1, UM], &[]),
        kind::MORALE => (&[E1, S1, S2], &[E1, S1, S2], &[E1]),
        kind::PLAGUE => (&[E1, S1, S2], &[E1, S1, S2], &[E1, FN]),
        kind::TELEPORT => (&[E2, E1, S1, S2], &[E2, E1, S1, S2], &[E1, E2]),
        kind::TIME_WARP => (&[E1, E2, E3, E4, S1, S2], &[E1, E2, E3, E4, S1, S2], &[E1, E2, E3, E4]),
        kind::VOLCANO => (&[E1, E2, E3, E4, S1, UM, UB], &[E1, E2, E3, E4, S1, UM, UB], &[SM, E1, E2, E3, E4]),
        _ => (&[], &[], &[]),
    };
    match list {
        EE_CALAMITY_MEDIA_LOAD => load,
        EE_CALAMITY_MEDIA_UNLOAD => unload,
        EE_CALAMITY_MEDIA_DESTROY => destroy,
        _ => &[],
    }
}

/// Step `index` of the class's list `list` (`EE_CALAMITY_MEDIA_*`), in the class's own order;
/// [`EE_CALAMITY_STEP_END`] past the last.
pub fn media_step(class_enum: i32, list: u32, index: u32) -> u32 {
    media_steps(class_enum, list).get(index as usize).copied().unwrap_or(EE_CALAMITY_STEP_END)
}

/// `PlaySound(calamity)`: nothing.
pub const EE_CALAMITY_PLAY_NONE: u32 = 0;
/// The class's sound as the calamity's referenced main sound, from the start (`SetSound(PlayAndReturnReferencedNode
/// (sample, volume, 0, 1, looping))`).
pub const EE_CALAMITY_PLAY_NODE: u32 = 1;
/// The class's sound once at the target location (`EEComputeSoundParameters` with the calamities' falloff).
pub const EE_CALAMITY_PLAY_AT_TARGET: u32 = 2;

/// What the class's `PlaySound` did.
pub fn sound_mode(class_enum: i32) -> u32 {
    match class_enum {
        kind::EARTHQUAKE | kind::HURRICANE | kind::VOLCANO => EE_CALAMITY_PLAY_NODE,
        kind::METEOR_STORM => EE_CALAMITY_PLAY_AT_TARGET,
        _ => EE_CALAMITY_PLAY_NONE,
    }
}

/// [`run`]'s `which`: `Start`.
pub const EE_CALAMITY_RUN_START: u32 = 0;
/// `Stop`.
pub const EE_CALAMITY_RUN_STOP: u32 = 1;
/// `Update`.
pub const EE_CALAMITY_RUN_UPDATE: u32 = 2;

/// [`EeCalamityClassRun::sounds`]: the run gets the class's sound.
pub const EE_CALAMITY_RUN_SOUND: u32 = 1;
/// [`EeCalamityClassRun::sounds`]: the run gets the class's secondary sound.
pub const EE_CALAMITY_RUN_SECONDARY_SOUND: u32 = 2;

/// What one of the class's `Start`, `Stop` or `Update` hands its Rust body: the parameters, which of the class's
/// sounds (`EE_CALAMITY_RUN_*`), and whether it runs at all (the classes whose `Stop` was empty).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCalamityClassRun {
    pub params: EeCalamityParams,
    pub sounds: u32,
    pub runs: bool,
}

fn run_sounds(class_enum: i32) -> u32 {
    match class_enum {
        kind::MORALE | kind::TELEPORT | kind::TIME_WARP => EE_CALAMITY_RUN_SOUND | EE_CALAMITY_RUN_SECONDARY_SOUND,
        kind::CONSCRIPTION
        | kind::LINE_OF_SIGHT
        | kind::METEOR_STORM
        | kind::PLAGUE
        | kind::SPECIAL_ATTACK
        | kind::SPECIAL_LOCATION => 0,
        _ => EE_CALAMITY_RUN_SOUND,
    }
}

/// The class's `Start` (`which` 0), `Stop` (1) or `Update` (2): `EECalamityBaseParams` over the sounds it passed,
/// then its own parameters.
pub fn run(fields: &EeCalamityClassFields, media: &EeCalamityClassMedia, which: u32) -> EeCalamityClassRun {
    let class_enum = fields.mClassEnum as i32;
    let mut sounds = run_sounds(class_enum);
    if media.present & EE_CALAMITY_MEDIA_SOUND == 0 {
        sounds &= !EE_CALAMITY_RUN_SOUND;
    }
    if media.present & EE_CALAMITY_MEDIA_SECONDARY_SOUND == 0 {
        sounds &= !EE_CALAMITY_RUN_SECONDARY_SOUND;
    }
    let mut p = EeCalamityParams {
        class_enum,
        lifetime: fields.mLifeTime,
        flags: (if fields.mIsBlockedByImmunity { EE_CALAMITY_BLOCKED_BY_IMMUNITY } else { 0 })
            | (if sounds & EE_CALAMITY_RUN_SOUND != 0 { EE_CALAMITY_SOUND } else { 0 })
            | (if sounds & EE_CALAMITY_RUN_SECONDARY_SOUND != 0 { EE_CALAMITY_SECONDARY_SOUND } else { 0 }),
        ..EeCalamityParams::default()
    };
    let effect1 = if media.has(1) { EE_CALAMITY_EFFECT1 } else { 0 };
    let effect2 = if media.has(2) { EE_CALAMITY_EFFECT2 } else { 0 };
    let mut runs = true;
    if which == EE_CALAMITY_RUN_UPDATE {
        match class_enum {
            kind::AREA_EFFECT | kind::LEPROSY => p.area_delay = fields.mEffect1Duration as u32,
            kind::AE_EXTRA_DAMAGE | kind::AE_MIND_CONTROL => {
                p.flags |= effect2;
                p.area_delay = fields.mEffect1Duration as u32;
                p.area_time2 = fields.mEffect2Time as i32;
            }
            kind::EARTHQUAKE => {
                p.quake_damage = fields.mDamage as i32;
                p.quake_tick_time = fields.mTickTime as i32;
                p.quake_shake = fields.mShake as i32;
                p.quake_duration = fields.mDuration;
                p.quake_radius = fields.mRadius;
                p.quake_shake_interval = fields.mShakeInterval;
                p.quake_volume = fields.mVolume;
                p.quake_quake_volume = fields.mQuakeVolume;
                p.quake_minimum_factor = fields.mMinimumFactor;
                p.quake_quake_minimum_factor = fields.mQuakeMinimumFactor;
                p.quake_speed = fields.mSpeed;
                p.quake_falloff = fields.mFalloff;
                p.quake_damage_factor = media.quake_damage_factor;
            }
            kind::HURRICANE => {
                if media.has(1) {
                    p.flags |= EE_CALAMITY_EFFECT1;
                    p.storm_delay = media.duration[0];
                }
                p.storm_damage = fields.mDamage as i32;
                p.storm_tick_time = fields.mTickTime as u32;
                p.storm_radius = fields.mRadius;
            }
            kind::LOGIC_BOMB => {
                p.flags |= effect2;
                p.bomb_time2 = fields.mEffectTime2 as u32;
                p.bomb_time3 = fields.mEffectTime3 as u32;
            }
            kind::METEOR_STORM => {
                p.meteor_minimum_interval = fields.mMinimumInterval;
                p.meteor_maximum_interval = fields.mMaximumInterval;
            }
            kind::MORALE => p.morale_delay = fields.mEffectDuration as i32,
            kind::TELEPORT => p.teleport_hold_time = fields.mHoldTime as i32,
            kind::TIME_WARP => {
                p.warp_depart_time = fields.mDepartTime as i32;
                p.warp_away_time = fields.mAwayTime as i32;
            }
            kind::VOLCANO => p.volcano_delay = media.time1[0],
            _ => {}
        }
    } else {
        match class_enum {
            kind::AREA_EFFECT
            | kind::AE_EXTRA_DAMAGE
            | kind::AE_MIND_CONTROL
            | kind::DROP_OBJECT
            | kind::FIRE
            | kind::LOGIC_BOMB
            | kind::TIME_WARP => p.flags |= effect1,
            kind::EARTHQUAKE => p.quake_source_speed = fields.mSourceSpeed,
            kind::HURRICANE => {
                p.start_size = media.size[1];
                p.flags |= effect1;
            }
            kind::LINE_OF_SIGHT => p.sight_bonus = fields.mSightBonus,
            kind::MORALE => {
                p.flags |= effect1;
                if fields.mPositive {
                    p.flags |= EE_CALAMITY_POSITIVE;
                }
            }
            kind::VOLCANO => p.start_size = media.size[0],
            _ => {}
        }
        if which == EE_CALAMITY_RUN_STOP {
            runs = !matches!(
                class_enum,
                kind::CONSCRIPTION | kind::METEOR_STORM | kind::SPECIAL_ATTACK | kind::SPECIAL_LOCATION
            );
        }
    }
    EeCalamityClassRun { params: p, sounds, runs }
}

/// The calamity's members a class's `Reset(calamity)` reads and sets, in and out, and the target unit's view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCalamityReset {
    /// In: the calamity has a target unit; its tile (x -10000 off the map) and hit points.
    pub has_target: bool,
    pub target_tile_x: i32,
    pub target_tile_y: i32,
    pub target_hit_points: i32,
    /// In and out: the calamity's placeholders and remembered tile.
    pub bool1: bool,
    pub bool2: bool,
    pub float1: f32,
    pub int1: i32,
    pub int2: i32,
    pub tile_x: i32,
    pub tile_y: i32,
    /// Out: `int1` is to be a new contagion helper of the class's functor for the calamity and its target.
    pub create_helper: bool,
}

/// `Reset(calamity)` of the class.
pub fn reset(class_enum: i32, r: &mut EeCalamityReset) {
    match class_enum {
        kind::AE_EXTRA_DAMAGE | kind::AE_MIND_CONTROL | kind::TELEPORT => {
            r.bool1 = false;
            r.bool2 = false;
        }
        kind::EARTHQUAKE => r.float1 = 0.0,
        kind::FIRE | kind::PLAGUE => r.create_helper = true,
        kind::HURRICANE => r.int1 = 0,
        kind::LEPROSY | kind::MORALE => r.bool1 = false,
        kind::TIME_WARP => {
            if r.has_target {
                if r.target_tile_x != -10000 && r.target_hit_points > 0 {
                    r.tile_x = r.target_tile_x;
                    r.tile_y = r.target_tile_y;
                    r.bool1 = false;
                    r.bool2 = false;
                } else {
                    r.int2 = -1;
                    r.bool1 = true;
                    r.bool2 = true;
                }
            }
            r.float1 = 0.0;
        }
        _ => {}
    }
}

/// Whether the unit class's `IsValidTarget` asked its functor (`CanInfect`) instead of the shared rule.
pub fn targets_by_functor(class_enum: i32) -> bool {
    matches!(class_enum, kind::FIRE | kind::PLAGUE)
}

/// The location class's own fields of its `IsValidLocation` question (`EeCalamityCast`): the radius in tiles, the
/// hurricane's water flag and map area, the meteor storm's space terrain (`space_terrain`, the C++'s
/// `kTerrainSpace`); and the unit class it places (the hurricane's and the volcano's, else 0).
pub fn cast_fields(
    fields: &EeCalamityClassFields,
    cast: &mut crate::tech::calamity_cast::EeCalamityCast,
    space_terrain: i32,
) -> i32 {
    match fields.mClassEnum as i32 {
        kind::AREA_EFFECT | kind::AE_EXTRA_DAMAGE | kind::AE_MIND_CONTROL | kind::LEPROSY => {
            cast.radius = fields.mRadiusTiles as u32;
            0
        }
        kind::HURRICANE => {
            cast.over_water = fields.mOverWater;
            cast.area = fields.mArea as i32;
            fields.mUnitClassIndex
        }
        kind::METEOR_STORM => {
            cast.space_terrain = space_terrain;
            0
        }
        kind::VOLCANO => fields.mUnitClassIndex,
        _ => 0,
    }
}

// ---- the C ABI (`EECalamityClass.cpp`) -----------------------------------------------------------------------------
// SAFETY (every function below): the caller passes valid, aligned pointers for the documented reads and writes; the
// records are copied in and out, so no reference into C++ memory lives past the call.

/// [`get_mode`].
pub fn ee_calamity_class_get_mode(class_enum: i32, slot: u32) -> u32 {
    get_mode(class_enum, slot)
}

/// [`fetches`].
pub fn ee_calamity_class_fetches(mode: u32, id: i32) -> bool {
    fetches(mode, id)
}

/// [`functor_kind`].
pub fn ee_calamity_class_functor_kind(class_enum: i32) -> u32 {
    functor_kind(class_enum)
}

/// [`target_kind`].
pub fn ee_calamity_class_target_kind(class_enum: i32) -> u32 {
    target_kind(class_enum)
}

/// [`media_step`].
pub fn ee_calamity_class_media_step(class_enum: i32, list: u32, index: u32) -> u32 {
    media_step(class_enum, list, index)
}

/// [`sound_mode`].
pub fn ee_calamity_class_sound_mode(class_enum: i32) -> u32 {
    sound_mode(class_enum)
}

/// [`targets_by_functor`].
pub fn ee_calamity_class_targets_by_functor(class_enum: i32) -> bool {
    targets_by_functor(class_enum)
}

#[cfg(test)]
#[path = "calamity_class_tests.rs"]
mod tests;
