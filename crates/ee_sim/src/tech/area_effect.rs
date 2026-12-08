//! The area effects (`Civilization Builder/EEAreaEffect.cpp`, `EEAreaEffectTemplate.cpp`, `EEAECloaking.cpp`,
//! `EEAEEconomy.cpp`, `EEAEHealing.cpp`, `EEAEMoraleFromBuildings.cpp`, `EEAEMoraleFromMilitaryHeroes.cpp` and the
//! inline kinds of `EEAEManager.cpp`; 0x27aa0b..0x27c8b9) as one record keyed by the template's kind.
//!
//! The eight C++ subclasses (healing, morale, calamity and conversion immunity, morale from buildings, morale from
//! military heroes, economy from units, cloaking) differed only in their slots' bodies; every slot is here, by kind:
//! [`strength`], [`level`], [`modify`], [`is_immunity`], [`covers`], [`applied_to`], [`removed_from`],
//! [`mark_dirty`], [`recount`], [`tick`]; the template's player and area tests ([`affects_player`],
//! [`affects_player_reversed`], [`is_within`]), its constructor and `Init` ([`template_reset`], [`template_init`]).
//! Every read or write of the world (units, players, the continents, the tech trees, hit points, cloaking, the
//! buildings around an effect) is a call to the host ([`AreaEffectHost`]), which the C++ (`EEAreaEffect.cpp`)
//! answers in one switch, in the original's order.

// the records keep the C++ member names; c_long is 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use crate::tech::ftol;
use crate::world::unit_class_fields::EeCxxGraphicEffect;
use crate::world::unit_fields::EeCxxComplexUnit;
use ee_base::math::types::Ge2DPoint;
use ee_base::math::um::lrintf;
use std::os::raw::c_char;

/// `kAreaEffectHealing` (ee/EEAreaEffectKindIDs.h).
pub const EE_AREA_EFFECT_HEALING: i32 = 1;
/// `kAreaEffectMorale`.
pub const EE_AREA_EFFECT_MORALE: i32 = 2;
/// `kAreaEffectCalamityImmunity`.
pub const EE_AREA_EFFECT_CALAMITY_IMMUNITY: i32 = 3;
/// `kAreaEffectConversionImmunity`.
pub const EE_AREA_EFFECT_CONVERSION_IMMUNITY: i32 = 4;
/// `kAreaEffectMoraleFromBuildings`.
pub const EE_AREA_EFFECT_MORALE_FROM_BUILDINGS: i32 = 5;
/// `kAreaEffectMoraleFromMilitaryHeroes`.
pub const EE_AREA_EFFECT_MORALE_FROM_MILITARY_HEROES: i32 = 6;
/// `kAreaEffectEconomyFromUnits`.
pub const EE_AREA_EFFECT_ECONOMY_FROM_UNITS: i32 = 7;
/// `kAreaEffectCloaking`.
pub const EE_AREA_EFFECT_CLOAKING: i32 = 8;

/// `Modify`'s value kinds: damage taken (the morale kinds), a gather amount (the economy), the cloaking strength.
pub const EE_AREA_EFFECT_MODIFY_DAMAGE: i32 = 1;
pub const EE_AREA_EFFECT_MODIFY_GATHER: i32 = 2;
pub const EE_AREA_EFFECT_MODIFY_CLOAK: i32 = 3;

/// `Relation`'s answer flags: the two ids name the same player object, the first is allied with the second, the
/// first is at war with the second (`mEnemies[other] != 0`).
pub const EE_AREA_EFFECT_SAME: i32 = 1;
pub const EE_AREA_EFFECT_ALLIED: i32 = 2;
pub const EE_AREA_EFFECT_AT_WAR: i32 = 4;

/// One area-effect template record of the area-effect table (`EEAreaEffectData`, ee/EEAreaEffectTemplate.h: 188
/// bytes, the same layout).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeAreaEffectData {
    pub mName: [c_char; 104],
    pub mID: i32,
    pub mKind: i32,
    pub mShape: i32,
    pub mGraphicEffect: i32,
    pub mUnitSet: i32,
    pub mMode: i32,
    pub mGraphicEffect18: i32,
    pub mMedia: i32,
    pub mMaxLevel: i32,
    pub mLevel: i32,
    pub mUnusedValue1: i32,
    pub mUnusedValue2: i32,
    pub mUnusedValue3: i32,
    pub mRadius: f32,
    pub mRed: f32,
    pub mGreen: f32,
    pub mBlue: f32,
    pub mAlpha: f32,
    pub mUnusedFloat: f32,
    pub mUnusedFlag1: bool,
    pub mUnusedFlag2: bool,
    pub mUnusedFlag3: bool,
    pub mUnusedFlag4: bool,
    pub mUnusedFlag5: bool,
    pub mPad: [u8; 3],
}

const _: () = assert!(std::mem::size_of::<EeAreaEffectData>() == 188);

impl Default for EeAreaEffectData {
    fn default() -> Self {
        Self {
            mName: [0; 104],
            mID: 0,
            mKind: 0,
            mShape: 0,
            mGraphicEffect: 0,
            mUnitSet: 0,
            mMode: 0,
            mGraphicEffect18: 0,
            mMedia: 0,
            mMaxLevel: 0,
            mLevel: 0,
            mUnusedValue1: 0,
            mUnusedValue2: 0,
            mUnusedValue3: 0,
            mRadius: 0.0,
            mRed: 0.0,
            mGreen: 0.0,
            mBlue: 0.0,
            mAlpha: 0.0,
            mUnusedFloat: 0.0,
            mUnusedFlag1: false,
            mUnusedFlag2: false,
            mUnusedFlag3: false,
            mUnusedFlag4: false,
            mUnusedFlag5: false,
            mPad: [0; 3],
        }
    }
}

/// A template's numbers (`EEAreaEffectTemplate`'s members under their C++ names; its graphic effects and media are
/// C++ members). The color (the original's `GEColor mColor`) is `mColorRed`, `mColorGreen`, `mColorBlue`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeAreaEffectTemplateFields {
    /// The kind (`EE_AREA_EFFECT_*`): which effect `CreateAreaEffect` makes.
    pub mKind: i32,
    /// The area's shape: 1 a square, 2 a circle.
    pub mShape: i32,
    /// The players it affects: 1 the owner, 2 its allies, 3 its enemies, 4 everyone.
    pub mMode: i32,
    /// The radius in tiles, scaled by the owner unit's area-effect scale (0 or less: everywhere).
    pub mRadius: f32,
    pub mColorAlpha: f32,
    pub mID: i32,
    /// The unit set it covers (`EEUnitSetManager`; 4: no continent test).
    pub mUnitSet: i32,
    /// The cloaking's strength; the morale from buildings' cap before the variant's bonus.
    pub mMaxLevel: i32,
    /// The healing's hit points per second, the morale's level.
    pub mLevel: i32,
    pub mL44: i32,
    pub mL48: i32,
    pub mL4C: i32,
    pub mRed: f32,
    pub mGreen: f32,
    pub mBlue: f32,
    pub mAlpha: f32,
    pub mF60: f32,
    pub mB64: bool,
    pub mB65: bool,
    pub mB66: bool,
    pub mB67: bool,
    pub mB68: bool,
    pub mColorRed: f32,
    pub mColorGreen: f32,
    pub mColorBlue: f32,
}

/// An area effect's members (`EEAreaEffect` and its kinds' members, by their C++ names).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeAreaEffectFields {
    /// The template's kind when the effect was made: the original's class.
    pub mKind: i32,
    /// The owner's player id.
    pub mPlayer: i32,
    /// The morale from buildings' cap (the template's maximum level plus the game variant's morale bonus).
    pub mMax: i32,
    /// The morale from buildings' count of buildings.
    pub mCount: i32,
    /// The morale from buildings' recount flag.
    pub mDirty: bool,
    /// The location (= 0, 0; `EEUnitAreaEffectList::MoveAndUpdate` assigns it).
    pub mLocation: Ge2DPoint,
    /// The template (referenced; `EEE2DMarchingIcons` reads its kind and icon count).
    pub mTemplate: *mut EeCxxAreaEffectTemplate,
    /// The owner unit (referenced; NULL until `SetUnit`).
    pub mUnit: *mut EeCxxComplexUnit,
}

impl Default for EeAreaEffectFields {
    fn default() -> Self {
        EeAreaEffectFields {
            mKind: 0,
            mPlayer: 0,
            mMax: 0,
            mCount: 0,
            mDirty: false,
            mLocation: Ge2DPoint::default(),
            mTemplate: core::ptr::null_mut(),
            mUnit: core::ptr::null_mut(),
        }
    }
}

/// `EEAreaEffectTemplate`, the C++ class the record's template points to: opaque to Rust, written `class
/// EEAreaEffectTemplate` in the generated header (rust/cbindgen.toml's renames, like `EeCxxComplexUnit`).
pub struct EeCxxAreaEffectTemplate {
    _opaque: [u8; 0],
}

/// `EEAreaEffect`, the class a list holds (opaque; `class EEAreaEffect` in the generated header).
pub struct EeCxxAreaEffect {
    _opaque: [u8; 0],
}

/// `EEMedia`, a template's sound media (opaque; `class EEMedia`).
pub struct EeCxxMedia {
    _opaque: [u8; 0],
}

/// The reference count of an area effect or a template, their first base (player/tech round 8: both are
/// Rust-owned objects, made and freed by ee_game's area_effect_store.rs; no vtable).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAreaEffectCount {
    pub mReferenceCount: u32,
}

/// A list of referenced area effects (a unit's own and affecting lists, the manager's active list; the original's
/// `UReferenceContainer<EEAreaEffect*>`): a Rust `Vec`'s parts, owned by ee_game's area_effect_store.rs. C++ reads
/// `mItems[i]` and `mCount`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeAreaEffectList {
    pub mItems: *mut *mut EeCxxAreaEffect,
    pub mCount: usize,
    pub mCapacity: usize,
}

/// The manager's templates by index (referenced; an empty slot is null): a Rust `Vec`'s parts, as
/// [`EeAreaEffectList`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeAreaEffectTemplateList {
    pub mItems: *mut *mut EeCxxAreaEffectTemplate,
    pub mCount: usize,
    pub mCapacity: usize,
}

impl Default for EeAreaEffectList {
    fn default() -> Self {
        EeAreaEffectList { mItems: core::ptr::null_mut(), mCount: 0, mCapacity: 0 }
    }
}

impl Default for EeAreaEffectTemplateList {
    fn default() -> Self {
        EeAreaEffectTemplateList { mItems: core::ptr::null_mut(), mCount: 0, mCapacity: 0 }
    }
}

/// A Rust-owned array of pointers in a record (a `Vec`'s parts).
macro_rules! pointer_array {
    ($t:ty, $item:ty) => {
        impl crate::world::unit_arrays::RawArray for $t {
            type T = *mut $item;
            fn parts(&mut self) -> (&mut *mut Self::T, &mut usize, &mut usize) {
                (&mut self.mItems, &mut self.mCount, &mut self.mCapacity)
            }
            fn data(&self) -> (*mut Self::T, usize) {
                (self.mItems, self.mCount)
            }
        }

        impl $t {
            /// The items (a copy of the pointers).
            pub fn items(&self) -> &[*mut $item] {
                crate::world::unit_arrays::RawArray::as_slice(self)
            }

            /// `f` on the array as a `Vec` (the record reads empty meanwhile), then the parts written back.
            pub fn with_vec<R>(&mut self, f: impl FnOnce(&mut Vec<*mut $item>) -> R) -> R {
                crate::world::unit_arrays::RawArray::with(self, f)
            }

            /// The array freed (its items must already be released).
            pub fn free(&mut self) {
                self.with_vec(|v| *v = Vec::new());
            }
        }

        // SAFETY: the C++ objects' lists, used on the thread that owns them (as the C++ vectors were)
        unsafe impl Send for $t {}
    };
}
pointer_array!(EeAreaEffectList, EeCxxAreaEffect);
pointer_array!(EeAreaEffectTemplateList, EeCxxAreaEffectTemplate);

/// A template's graphic effects (referenced) and sound media (`EEMedia::Get`; not referenced): were C++ members.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeAreaEffectTemplateLinks {
    /// +0x14 (`EEComplexUnit::GetEffect` hands it out, `ShowOn` plays it on a unit)
    pub mGraphicEffect: *mut EeCxxGraphicEffect,
    /// +0x18
    pub mGraphicEffect18: *mut EeCxxGraphicEffect,
    /// +0x1c
    pub mMedia: *mut EeCxxMedia,
}

impl Default for EeAreaEffectTemplateLinks {
    fn default() -> Self {
        EeAreaEffectTemplateLinks {
            mGraphicEffect: core::ptr::null_mut(),
            mGraphicEffect18: core::ptr::null_mut(),
            mMedia: core::ptr::null_mut(),
        }
    }
}

/// `EEAEManager`'s members (the game's `gAEManager`): the templates by index and the active effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAreaEffectManagerFields {
    pub mTemplates: EeAreaEffectTemplateList,
    pub mEffects: EeAreaEffectList,
}

/// Runs `f` on a live `EEAreaEffect` handle's fields and its template's `mMaxLevel`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn with_effect_mut<R>(effect: u64, f: impl FnOnce(&mut EeAreaEffectFields, i32) -> R) -> R {
    let fields = crate::world::unit_arrays::mut_at::<EeAreaEffectFields>(
        effect as usize + std::mem::offset_of!(crate::world::heads::AreaEffectHead, fields),
    );
    let max_level = if fields.mTemplate.is_null() {
        0
    } else {
        let tf = fields.mTemplate as usize + std::mem::offset_of!(crate::world::heads::AreaEffectTemplateHead, fields);
        crate::world::unit_arrays::ref_at::<EeAreaEffectTemplateFields>(tf).mMaxLevel
    };
    f(fields, max_level)
}

/// The host calls. "Target" is the unit the slot was given (the covered, ticked, cloaked unit), "owner" the
/// effect's own unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeAreaEffectOp {
    /// Whether the target's unit type is in unit set `a` (`gUnitSetManager.Contains`).
    TargetInSet = 0,
    /// Whether player `a`'s tech tree node of the target's class technology is of kind 4.
    TargetTechKind4 = 1,
    /// Players `a` and `b` (ids into the world's table): value the `EE_AREA_EFFECT_SAME/ALLIED/AT_WAR` flags.
    Relation = 2,
    /// Whether the target is built.
    TargetBuilt = 3,
    /// Whether the target can be healed (`IsRepairable`).
    TargetRepairable = 4,
    /// The target's position (x, y of its physical model's location).
    TargetPosition = 5,
    /// The continent of tile (`a`, `b`) for the ground paths: value.
    Continent = 6,
    /// ok when the target is a space dock or turret carried by a complex unit: value that unit's planet.
    TargetCarrierPlanet = 7,
    /// The target's hit points: value.
    TargetHitPoints = 8,
    /// The target's maximum hit points: value.
    TargetMaxHitPoints = 9,
    /// Whether a cinematic runs (the free camera flag).
    InCinematic = 10,
    /// The target's `SetHitPoints(a)`.
    TargetSetHitPoints = 11,
    /// The target's `SetCloakableChain(true)` (the cloaking's `AppliedTo`).
    TargetCloak = 12,
    /// The cloaking's `RemovedFrom` on the target (the camouflage power's test, the uncloak, the mini map).
    TargetUncloak = 13,
    /// ok when the effect has an owner unit: x its area-effect scale.
    OwnerScale = 14,
    /// The owner's hit points: value.
    OwnerHitPoints = 15,
    /// The owner's leadership: x.
    OwnerLeadership = 16,
    /// The owner class's garrison bonus: x.
    OwnerGarrisonBonus = 17,
    /// The owner player's living, built morale buildings in rectangle (`a` left, `b` top, `c` right, `d` bottom):
    /// shape `e` 1 those whose footprint meets it, else those whose tile is within `x` (squared) of tile (`f`, `g`):
    /// value their count.
    CountBuildings = 18,
}

/// One host call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeAreaEffectCall {
    pub op: EeAreaEffectOp,
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub d: i32,
    pub e: i32,
    pub f: i32,
    pub g: i32,
    pub x: f32,
}

impl EeAreaEffectCall {
    pub fn new(op: EeAreaEffectOp) -> Self {
        EeAreaEffectCall { op, a: 0, b: 0, c: 0, d: 0, e: 0, f: 0, g: 0, x: 0.0 }
    }
    fn ab(op: EeAreaEffectOp, a: i32, b: i32) -> Self {
        EeAreaEffectCall { a, b, ..Self::new(op) }
    }
}

/// The host's answer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeAreaEffectReply {
    pub ok: bool,
    pub value: i32,
    pub x: f32,
    pub y: f32,
}

/// The world, as the C++ answers an area effect's calls (a test host in the tests).
pub trait AreaEffectHost {
    fn call(&mut self, call: &EeAreaEffectCall) -> EeAreaEffectReply;
}

fn ask<H: AreaEffectHost>(h: &mut H, op: EeAreaEffectOp) -> EeAreaEffectReply {
    h.call(&EeAreaEffectCall::new(op))
}

/// Whether `kind` is one `CreateAreaEffect` makes an effect for (else it returns NULL).
pub fn known_kind(kind: i32) -> bool {
    (EE_AREA_EFFECT_HEALING..=EE_AREA_EFFECT_CLOAKING).contains(&kind)
}

/// The constructor of the kind's effect: the morale from buildings' cap and its first recount pending.
pub fn init(kind: i32, template_max_level: i32, morale_bonus: i32) -> EeAreaEffectFields {
    let mut e = EeAreaEffectFields { mKind: kind, ..EeAreaEffectFields::default() };
    if kind == EE_AREA_EFFECT_MORALE_FROM_BUILDINGS {
        e.mMax = template_max_level.wrapping_add(morale_bonus);
        e.mDirty = true;
    }
    e
}

/// Whether two effects of these kinds count as one in a unit's list (`EEUnitAreaEffectList::AddAreaEffect`: the
/// same kind, or both of the three morale kinds).
pub fn same_group(kind: i32, other: i32) -> bool {
    let morale = |k: i32| {
        k == EE_AREA_EFFECT_MORALE
            || k == EE_AREA_EFFECT_MORALE_FROM_BUILDINGS
            || k == EE_AREA_EFFECT_MORALE_FROM_MILITARY_HEROES
    };
    kind == other || (morale(kind) && morale(other))
}

/// The template's constructor 0x27c0f3 (its id is left as it was: 0 here; `Init` sets it).
pub fn template_reset() -> EeAreaEffectTemplateFields {
    EeAreaEffectTemplateFields {
        mKind: 0,
        mShape: 1,
        mMode: 2,
        mRadius: 1.0,
        mColorAlpha: 0.15,
        mID: 0,
        mUnitSet: -1,
        mMaxLevel: -1,
        mLevel: -1,
        mL44: -1,
        mL48: -1,
        mL4C: -1,
        mRed: -1.0,
        mGreen: -1.0,
        mBlue: -1.0,
        mAlpha: -1.0,
        mF60: -1.0,
        mB64: false,
        mB65: false,
        mB66: false,
        mB67: false,
        mB68: false,
        mColorRed: 1.0,
        mColorGreen: 1.0,
        mColorBlue: 1.0,
    }
}

/// `Init` 0x27c489's numbers from a record (the graphic effects and media are the C++'s).
pub fn template_init(t: &mut EeAreaEffectTemplateFields, d: &EeAreaEffectData) {
    t.mKind = d.mKind as i32;
    t.mID = d.mID as i32;
    t.mRadius = d.mRadius;
    t.mShape = d.mShape as i32;
    t.mMode = d.mMode as i32;
    t.mUnitSet = d.mUnitSet as i32;
    t.mMaxLevel = d.mMaxLevel as i32;
    t.mLevel = d.mLevel as i32;
    t.mL44 = d.mUnusedValue1 as i32;
    t.mL48 = d.mUnusedValue2 as i32;
    t.mL4C = d.mUnusedValue3 as i32;
    t.mRed = d.mRed;
    t.mGreen = d.mGreen;
    t.mBlue = d.mBlue;
    t.mAlpha = d.mAlpha;
    t.mF60 = d.mUnusedFloat;
    t.mB64 = d.mUnusedFlag1;
    t.mB65 = d.mUnusedFlag2;
    t.mB66 = d.mUnusedFlag3;
    t.mB67 = d.mUnusedFlag4;
    t.mB68 = d.mUnusedFlag5;
    t.mColorRed = t.mRed;
    t.mColorGreen = t.mGreen;
    t.mColorBlue = t.mBlue;
    t.mColorAlpha = t.mAlpha;
}

/// `AffectsPlayer` 0x27c1c5: player `other` counts for `player` under the template's mode (4 everyone, 1 itself, 2
/// its allies, 3 the players it is at war with).
pub fn affects_player<H: AreaEffectHost>(h: &mut H, t: &EeAreaEffectTemplateFields, player: i32, other: i32) -> bool {
    let r = h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::Relation, player, other)).value;
    let allied = r & EE_AREA_EFFECT_ALLIED != 0;
    match t.mMode {
        4 => true,
        1 => player == other,
        2 => allied,
        3 => r & EE_AREA_EFFECT_SAME == 0 && r & EE_AREA_EFFECT_AT_WAR != 0,
        _ => false,
    }
}

/// `AffectsPlayerReversed` 0x27c233: `other` falls outside the mode (1 the others, 2 the enemies, 3 the friends:
/// itself or not at war).
pub fn affects_player_reversed<H: AreaEffectHost>(
    h: &mut H,
    t: &EeAreaEffectTemplateFields,
    player: i32,
    other: i32,
) -> bool {
    let r = h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::Relation, player, other)).value;
    let friendly = r & EE_AREA_EFFECT_SAME != 0 || r & EE_AREA_EFFECT_AT_WAR == 0;
    match t.mMode {
        1 => player != other,
        2 => !friendly,
        3 => friendly,
        _ => false,
    }
}

/// `IsWithin` 0x27c334: `point` lies in the square or circle of `scale` times the radius around `center`, and on
/// `center`'s continent unless the unit set is 4 (a space dock or turret `target` carried by a unit also passes on
/// that unit's planet; `has_target`: the C++ passed a unit).
pub fn is_within<H: AreaEffectHost>(
    h: &mut H,
    t: &EeAreaEffectTemplateFields,
    center: Ge2DPoint,
    point: Ge2DPoint,
    scale: f32,
    has_target: bool,
) -> bool {
    let range = scale * t.mRadius;
    if t.mRadius <= 0.0 {
        return true;
    }
    if t.mShape == 1 {
        let dx = (center.x - point.x).abs();
        let dy = (center.y - point.y).abs();
        if dx > range || dy > range {
            return false;
        }
    } else if t.mShape != 2 || point.distance_to(center) > range {
        return false;
    }
    let mut result = true;
    if t.mUnitSet != 4 {
        let continent = h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::Continent, ftol(point.x), ftol(point.y))).value;
        if continent != 0 {
            let other = h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::Continent, ftol(center.x), ftol(center.y))).value;
            if continent != other {
                result = false;
                if has_target {
                    let r = ask(h, EeAreaEffectOp::TargetCarrierPlanet);
                    if r.ok {
                        result = continent == r.value;
                    }
                }
            }
        }
    }
    result
}

/// `GetScale` 0x27c0b7: the owner unit's area-effect scale, 1 without one.
pub fn scale<H: AreaEffectHost>(h: &mut H) -> f32 {
    let r = ask(h, EeAreaEffectOp::OwnerScale);
    if r.ok {
        r.x
    } else {
        1.0
    }
}

/// `GetRadius` 0x27c0a0: the template's radius times the scale.
pub fn radius<H: AreaEffectHost>(h: &mut H, t: &EeAreaEffectTemplateFields) -> f32 {
    let s = scale(h);
    t.mRadius * s
}

/// The economy's rate (`EEAEEconomyFromUnits::GetRate` 0x27ac9e): the garrison bonus as `min(max(0, b), 10)`.
fn economy_rate<H: AreaEffectHost>(h: &mut H) -> f32 {
    let b = ask(h, EeAreaEffectOp::OwnerGarrisonBonus).x;
    let low = if 0.0 > b { 0.0 } else { b };
    if low < 10.0 {
        low
    } else {
        10.0
    }
}

/// The morale kinds' level (slot +0x4c): the template's level, the counted buildings up to the cap, the hero's
/// leadership while it lives.
pub fn level<H: AreaEffectHost>(h: &mut H, e: &EeAreaEffectFields, t: &EeAreaEffectTemplateFields) -> i32 {
    match e.mKind {
        EE_AREA_EFFECT_MORALE_FROM_BUILDINGS => {
            if e.mCount < e.mMax {
                e.mCount
            } else {
                e.mMax
            }
        }
        EE_AREA_EFFECT_MORALE_FROM_MILITARY_HEROES => {
            if ask(h, EeAreaEffectOp::OwnerHitPoints).value > 0 {
                lrintf(ask(h, EeAreaEffectOp::OwnerLeadership).x) as i32
            } else {
                0
            }
        }
        _ => t.mLevel,
    }
}

/// `GetStrength` (slot +0x18): which of two effects of a kind a unit keeps.
pub fn strength<H: AreaEffectHost>(h: &mut H, e: &EeAreaEffectFields, t: &EeAreaEffectTemplateFields) -> i32 {
    match e.mKind {
        EE_AREA_EFFECT_HEALING => t.mLevel,
        EE_AREA_EFFECT_MORALE | EE_AREA_EFFECT_MORALE_FROM_BUILDINGS | EE_AREA_EFFECT_MORALE_FROM_MILITARY_HEROES => {
            level(h, e, t)
        }
        EE_AREA_EFFECT_ECONOMY_FROM_UNITS => ftol(economy_rate(h) * 10.0) as i32,
        EE_AREA_EFFECT_CLOAKING => t.mMaxLevel,
        _ => 0,
    }
}

/// `Modify` (slot +0x30): the morale kinds lessen damage taken by a tenth per level (0..10), the economy scales a
/// gather amount by its rate (0..10), the cloaking answers its strength; `None` when the kind leaves the value.
pub fn modify<H: AreaEffectHost>(
    h: &mut H,
    e: &EeAreaEffectFields,
    t: &EeAreaEffectTemplateFields,
    kind: i32,
    value: i32,
) -> Option<i32> {
    match e.mKind {
        EE_AREA_EFFECT_MORALE | EE_AREA_EFFECT_MORALE_FROM_BUILDINGS | EE_AREA_EFFECT_MORALE_FROM_MILITARY_HEROES
            if kind == EE_AREA_EFFECT_MODIFY_DAMAGE =>
        {
            let l = level(h, e, t);
            let capped = if l > 10 { 10 } else { l };
            let l = if 0 > capped { 0 } else { capped };
            Some(value.wrapping_sub(lrintf(value as f32 * (l as f32 / 10.0)) as i32))
        }
        EE_AREA_EFFECT_ECONOMY_FROM_UNITS if kind == EE_AREA_EFFECT_MODIFY_GATHER => {
            let rate = economy_rate(h);
            let capped = if rate > 10.0 { 10.0 } else { rate };
            let rate = if 0.0 > capped { 0.0 } else { capped };
            Some(lrintf(rate * value as f32) as i32)
        }
        EE_AREA_EFFECT_CLOAKING if kind == EE_AREA_EFFECT_MODIFY_CLOAK => Some(strength(h, e, t)),
        _ => None,
    }
}

/// `IsImmunity` (slot +0x20): the two immunities.
pub fn is_immunity(e: &EeAreaEffectFields) -> bool {
    e.mKind == EE_AREA_EFFECT_CALAMITY_IMMUNITY || e.mKind == EE_AREA_EFFECT_CONVERSION_IMMUNITY
}

/// The target's position as the area tests take it.
fn target_position<H: AreaEffectHost>(h: &mut H) -> Ge2DPoint {
    let r = ask(h, EeAreaEffectOp::TargetPosition);
    Ge2DPoint { x: r.x, y: r.y }
}

/// `CoversUnit` 0x27c28e (the base's `Covers`): the target is in the unit set, its owner `owner` is affected, it is
/// built, and it lies in the area around `point`.
fn covers_unit<H: AreaEffectHost>(
    h: &mut H,
    t: &EeAreaEffectTemplateFields,
    player: i32,
    owner: i32,
    point: Ge2DPoint,
    scale: f32,
) -> bool {
    if !h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::TargetInSet, t.mUnitSet as i32, 0)).ok
        || !affects_player(h, t, player, owner)
        || !ask(h, EeAreaEffectOp::TargetBuilt).ok
    {
        return false;
    }
    if t.mRadius > 0.0 {
        let center = target_position(h);
        is_within(h, t, center, point, scale, true)
    } else {
        true
    }
}

/// `Covers` (slot +0x08) for the target owned by player `owner`: the healing only repairable units, the cloaking
/// without the built test and not units whose technology is a kind-4 node of `player`'s tree.
pub fn covers<H: AreaEffectHost>(
    h: &mut H,
    e: &EeAreaEffectFields,
    t: &EeAreaEffectTemplateFields,
    player: i32,
    owner: i32,
    point: Ge2DPoint,
) -> bool {
    match e.mKind {
        EE_AREA_EFFECT_CLOAKING => {
            if !h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::TargetInSet, t.mUnitSet as i32, 0)).ok {
                return false;
            }
            if h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::TargetTechKind4, player, 0)).ok
                || !affects_player(h, t, player, owner)
            {
                return false;
            }
            if t.mRadius > 0.0 {
                let center = target_position(h);
                let s = scale(h);
                is_within(h, t, center, point, s, true)
            } else {
                true
            }
        }
        EE_AREA_EFFECT_HEALING => {
            if !ask(h, EeAreaEffectOp::TargetRepairable).ok {
                return false;
            }
            let s = scale(h);
            covers_unit(h, t, player, owner, point, s)
        }
        _ => {
            let s = scale(h);
            covers_unit(h, t, player, owner, point, s)
        }
    }
}

/// `AppliedTo` (slot +0x04): the cloaking makes the target cloakable.
pub fn applied_to<H: AreaEffectHost>(h: &mut H, e: &EeAreaEffectFields) {
    if e.mKind == EE_AREA_EFFECT_CLOAKING {
        ask(h, EeAreaEffectOp::TargetCloak);
    }
}

/// `RemovedFrom` (slot +0x38): the cloaking gives the target back its own cloakability.
pub fn removed_from<H: AreaEffectHost>(h: &mut H, e: &EeAreaEffectFields) {
    if e.mKind == EE_AREA_EFFECT_CLOAKING {
        ask(h, EeAreaEffectOp::TargetUncloak);
    }
}

/// `MarkDirty` (slot +0x3c): the morale from buildings recounts at its next `Recount`.
pub fn mark_dirty(e: &mut EeAreaEffectFields) {
    if e.mKind == EE_AREA_EFFECT_MORALE_FROM_BUILDINGS {
        e.mDirty = true;
    }
}

/// `Recount` 0x27b95b (slot +0x44; the morale from buildings): when flagged, the owner's buildings in the square or
/// circle around `location`, up to the cap.
pub fn recount<H: AreaEffectHost>(
    h: &mut H,
    e: &mut EeAreaEffectFields,
    t: &EeAreaEffectTemplateFields,
    location: Ge2DPoint,
) {
    if e.mKind != EE_AREA_EFFECT_MORALE_FROM_BUILDINGS {
        return;
    }
    let tile_x = ftol(location.x);
    let tile_y = ftol(location.y);
    let shape = t.mShape;
    let r = lrintf(radius(h, t));
    if !e.mDirty {
        return;
    }
    let dx = location.x - tile_x as f32;
    let dy = location.y - tile_y as f32;
    let (top, left, right, bottom) = if dx > 0.25 && dx < 0.75 && dy > 0.25 && dy < 0.75 {
        (tile_y.wrapping_sub(r), tile_x.wrapping_sub(r), r.wrapping_add(tile_x), tile_y.wrapping_add(r))
    } else {
        (
            tile_y.wrapping_sub(r),
            tile_x.wrapping_sub(r),
            r.wrapping_add(tile_x).wrapping_sub(1),
            tile_y.wrapping_add(r).wrapping_sub(1),
        )
    };
    let mut call = EeAreaEffectCall {
        a: left,
        b: top,
        c: right,
        d: bottom,
        e: shape as i32,
        ..EeAreaEffectCall::new(EeAreaEffectOp::CountBuildings)
    };
    if shape != 1 {
        let range = radius(h, t);
        call.f = tile_x;
        call.g = tile_y;
        call.x = range * range;
    }
    let mut count = h.call(&call).value as i32;
    let limited = if e.mMax < count { e.mMax } else { count };
    if limited < 0 {
        count = 0;
    } else if e.mMax < count {
        count = e.mMax;
    }
    e.mDirty = false;
    e.mCount = count;
}

/// `Tick` (slot +0x48; the healing 0x27ad56): a living target gains the level per second of `elapsed` (in ms; at
/// least 1), up to its maximum; nothing during a cinematic.
pub fn tick<H: AreaEffectHost>(h: &mut H, e: &EeAreaEffectFields, t: &EeAreaEffectTemplateFields, elapsed: f32) {
    if e.mKind != EE_AREA_EFFECT_HEALING {
        return;
    }
    let hit_points = ask(h, EeAreaEffectOp::TargetHitPoints).value;
    if hit_points <= 0 || ask(h, EeAreaEffectOp::InCinematic).ok {
        return;
    }
    let mut heal = lrintf(t.mLevel as f32 * (elapsed * 0.001));
    if heal <= 1 {
        heal = 1;
    }
    let mut hit_points = hit_points.wrapping_add(heal);
    let max = ask(h, EeAreaEffectOp::TargetMaxHitPoints).value;
    if hit_points >= max {
        hit_points = max;
    }
    h.call(&EeAreaEffectCall::ab(EeAreaEffectOp::TargetSetHitPoints, hit_points, 0));
}

/// `Checksum` 0x27c073 (slot +0x14): the location's coordinates as their bit patterns, the player and the owner
/// unit's id (0 without one), summed as `long`.
pub fn checksum(e: &EeAreaEffectFields, location: Ge2DPoint, unit_id: i32) -> i32 {
    let sum = (location.x.to_bits() as i32 as i32).wrapping_add(location.y.to_bits() as i32 as i32);
    e.mPlayer.wrapping_add(unit_id).wrapping_add(sum)
}

/// [`mark_dirty`].
pub fn ee_area_effect_mark_dirty(e: &mut EeAreaEffectFields) {
    mark_dirty(e);
}

#[cfg(test)]
#[path = "area_effect_tests.rs"]
mod tests;
