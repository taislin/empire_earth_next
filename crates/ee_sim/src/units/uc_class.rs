//! Class construction and registration. Resolve media from a single database row and
//! apply unit-set flags after related classes have been linked. Effects are still
//! referenced individually in constructor order before being stored.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::kinds::EE_UNIT_CLASS_KINDS;
use crate::units::uc_body::*;
use crate::units::uc_create::*;
use crate::units::uc_media::*;
use crate::units::unit_class_fields::EeUnitsUnitClassFillIn;

// ---- the statements (600..699)
/// `class->mPhysicsModel = ` model `a`
pub const EE_UNITS_UC_SET_PHYSICS_MODEL: i32 = 600;
/// the record's `mNumAttributes`
pub const EE_UNITS_UC_RECORD_ATTRIBUTES: i32 = 601;
/// `class->mResearchTechnologies.resize(b)`
pub const EE_UNITS_UC_RESEARCH_RESIZE: i32 = 602;
/// `class->mResearchTechnologies[b] = record->mAttributes[b]`
pub const EE_UNITS_UC_RESEARCH_SET: i32 = 603;
/// `record->mLineOfSight > kMaxLineOfSight`
pub const EE_UNITS_UC_LOS_TOO_FAR: i32 = 610;
/// `ESDebugOut(` the line of sight's warning `)`
pub const EE_UNITS_UC_LOS_WARNING: i32 = 611;
/// `class->mAIScriptName.Copy(record->mAIScriptName, ...)`
pub const EE_UNITS_UC_COPY_SCRIPT_NAME: i32 = 612;
/// `class->mName.Copy(record->mName, ...)`
pub const EE_UNITS_UC_COPY_NAME: i32 = 613;
/// `EEAnimal::Find(record->mUnitType)`
pub const EE_UNITS_UC_FIND_ANIMAL: i32 = 614;
/// animal `a`'s `mAnimalID`
pub const EE_UNITS_UC_ANIMAL_ID: i32 = 615;
/// `gTechTree.Get(record->mTechnology)`
pub const EE_UNITS_UC_RECORD_TECH_NODE: i32 = 616;
/// node `a`'s `mEpoch`
pub const EE_UNITS_UC_NODE_EPOCH: i32 = 617;
/// `class->GetNumResearchTechnologies()`
pub const EE_UNITS_UC_NUM_RESEARCH: i32 = 618;
/// `gTechTree.Get(class->mResearchTechnologies[b])`
pub const EE_UNITS_UC_RESEARCH_TECH_NODE: i32 = 619;
/// `class->mImprovements = ` the record's upgrade table
pub const EE_UNITS_UC_SET_IMPROVEMENTS: i32 = 620;
/// effect `a`'s `Reference()`
pub const EE_UNITS_UC_EFFECT_REFERENCE: i32 = 622;
/// the class's effect `b` (the constructor's order) `=` effect `a`
pub const EE_UNITS_UC_SET_EFFECT: i32 = 623;
/// `class->mAIScriptName.GetLength()`
pub const EE_UNITS_UC_SCRIPT_NAME_LENGTH: i32 = 624;
/// `class->mAIScript = EEUnitAction::GetScript(class->mAIScriptName)`
pub const EE_UNITS_UC_SET_AI_SCRIPT: i32 = 625;
/// `class->mAIScript`
pub const EE_UNITS_UC_AI_SCRIPT: i32 = 626;
/// `ee_units_unit_class_fill(static_cast<EeUnitsUnitClassFields*>(class), record, the fill input at a)`
pub const EE_UNITS_UC_CLASS_FILL: i32 = 627;
/// `class->mBehavior = EEUnitBehavior::sTable[record->mBehavior]`
pub const EE_UNITS_UC_SET_CLASS_BEHAVIOR: i32 = 628;
/// Load the compiled objects table. A nonzero result is the failing verification line.
pub const EE_UNITS_UC_DB_LOAD: i32 = 643;
/// `ESVERIFY_AT(b != 0, c)`
pub const EE_UNITS_UC_VERIFY: i32 = 641;
/// `gDatabaseObjects.GetCount()`
pub const EE_UNITS_UC_DB_COUNT: i32 = 645;
/// `gDatabaseObjects.GetEntry(b)->mRecord`
pub const EE_UNITS_UC_DB_RECORD: i32 = 646;
/// record `a`'s `mIsEnabled`
pub const EE_UNITS_UC_RECORD_ENABLED: i32 = 647;
/// record `a`'s `mUnitType`
pub const EE_UNITS_UC_RECORD_TYPE: i32 = 648;
/// record `a`'s `mCategory`
pub const EE_UNITS_UC_RECORD_CATEGORY: i32 = 649;
/// `gUnitClassTable.assign(b, NULL)`
pub const EE_UNITS_UC_TABLE_ASSIGN: i32 = 650;
/// `new EEUnitClass(b >= 0, record a, b >= 0 ? gPhysicsModels[b] : NULL)`
pub const EE_UNITS_UC_NEW_CLASS: i32 = 651;
/// `EEUnitClass::RegisterUnitClass(class a)`
pub const EE_UNITS_UC_REGISTER_CLASS: i32 = 652;
/// record `a`'s related type `b` (projectile, scaffolding, death, death spawn, packed, remains)
pub const EE_UNITS_UC_RECORD_RELATED: i32 = 653;
/// class `a`'s related class `b` `= gUnitClassTable[c]`
pub const EE_UNITS_UC_SET_RELATED: i32 = 654;
/// class `a`'s related class `b`'s `Reference()`
pub const EE_UNITS_UC_REFERENCE_RELATED: i32 = 655;
/// `gDatabaseObjects.Clear()`
pub const EE_UNITS_UC_DB_CLEAR: i32 = 666;
/// `std::sort(EEUnitClass::sUnitTypes, EEUnitClassNameLess())`
pub const EE_UNITS_UC_SORT_TYPES: i32 = 667;

// ---- the bodies
pub const EE_UNITS_UC_DO_CONSTRUCT: i32 = 100;
pub const EE_UNITS_UC_DO_CREATE_UNIT_CLASSES: i32 = 101;

/// The class's effects (the constructor's order)
const EFFECTS: usize = crate::world::unit_class_fields::EE_UNIT_CLASS_EFFECTS;
/// The related classes (projectile, scaffolding, death, death spawn, packed, remains)
const RELATED: i64 = 6;
const CATEGORIES: u64 = 0x23;
/// `keseOK`
const OK: i64 = 0;

/// Each category's physics model (an index into gPhysicsModels; -1: an ambient or resource class, which is not
/// complex and has none): the EEUC* constructors' arguments (the land 0, airplane 1, helicopter 2, naval 4,
/// submerged naval 5, projectile 6, missile 7, building 8, sea animal 9, air animal 10 and space 11 models).
const MODEL_BY_CATEGORY: [i8; 0x23] = [
    -1, -1, 8, 1, 4, 0, 0, 2, 0, 6, 5, 6, 7, 0, 4, 0, // ambient .. land 15
    0, 2, 4, 8, 7, 4, 4, 0, 0, 8, 2, 9, 10, 8, 8, 11, // land transport .. spaceship
    11, 11, 1, // space building, space transport, planet spaceship
];

/// Class-only operations that need the class table or media catalogs.
pub trait ClassHost: UcHost {
    /// Install the button, model and sounds. Return the record's effect IDs for later lookup.
    fn install_media(&mut self, class: u64, record: u64) -> [u32; EFFECTS];
    fn graphic_effect(&mut self, id: u32) -> u64;
    fn classify(&mut self, class: u64);
}

/// IDs read from the dbobjects record before consulting any media host.
#[derive(Debug, Default)]
struct ClassMedia {
    button: i32,
    graphic: u32,
    creation: u32,
    acknowledge: [u32; 2],
    selection: [u32; 2],
    death: u32,
    effects: [u32; EFFECTS],
}

impl ClassMedia {
    fn decode(bytes: &[u8; ee_data::tables::EE_DATA_OBJECT_RECORD]) -> Self {
        use core::mem::offset_of;
        use ee_data::tables::DbUnitClass as D;
        const OFFSETS: [usize; 29] = [
            offset_of!(D, mDeathEffect),
            offset_of!(D, mDamageEffect),
            offset_of!(D, mHealEffect),
            offset_of!(D, mUnusedFireTrailEffect),
            offset_of!(D, mTrailEffect),
            offset_of!(D, mMuzzleFlashEffect),
            offset_of!(D, mRippleEffect),
            offset_of!(D, mSplashEffect),
            offset_of!(D, mImpactSparksEffect),
            offset_of!(D, mImpactBloodEffect),
            offset_of!(D, mAttachedEffect),
            offset_of!(D, mUnusedEffect1),
            offset_of!(D, mCreationEffect),
            offset_of!(D, mUnusedEffect2),
            offset_of!(D, mUnusedEffect3),
            offset_of!(D, mUnusedEffect4),
            offset_of!(D, mUnusedEffect5),
            offset_of!(D, mUnusedEffect6),
            offset_of!(D, mSpecialAttackEffect),
            offset_of!(D, mUnusedEffect7),
            offset_of!(D, mShotEffect),
            offset_of!(D, mLeprosyEffect),
            offset_of!(D, mPlagueEffect),
            offset_of!(D, mPulseCannonEffect),
            offset_of!(D, mMoraleEffect),
            offset_of!(D, mBattleCryEffect),
            offset_of!(D, mShellHoleEffect),
            offset_of!(D, mUnusedEffect8),
            offset_of!(D, mBloodStainEffect),
        ];
        let id = |offset: usize| u32::from_ne_bytes(bytes[offset..offset + 4].try_into().unwrap());
        Self {
            button: id(offset_of!(D, mButton)) as i32,
            graphic: id(offset_of!(D, mGraphic)),
            creation: id(offset_of!(D, mCreationSound)),
            acknowledge: [id(offset_of!(D, mAcknowledgeSound1)), id(offset_of!(D, mAcknowledgeSound2))],
            selection: [id(offset_of!(D, mSelectionSound1)), id(offset_of!(D, mSelectionSound2))],
            death: id(offset_of!(D, mDeathSound)),
            effects: OFFSETS.map(id),
        }
    }
}

/// Read all nine memberships before mutating the class. Membership can itself
/// consult the unit-class table to test a family's inclusion.
fn apply_unit_sets(world: &mut crate::World, class: u64) -> Option<()> {
    let id = world.unit_classes().id_of_handle(class)?;
    let ty = world.class(id)?.fields.mUnitType;
    let [wall, cyber, horse, human, medic, flare, trap, bomber, skips] =
        [9, 0x38, 0x6e, 0x71, 0x81, 0x8a, 0x97, 0x96, 0x86]
            .map(|set| crate::app::unit_sets::contains_in(world, set, ty));
    let k = &mut world.unit_classes_mut().get_mut(id)?.fields;
    k.mIsWall = wall;
    k.mIsCyber = cyber;
    k.mIsHorse = horse;
    k.mIsHuman = human;
    k.mIsMedic = medic;
    k.mIsFlare = flare;
    k.mIsBoobyTrap = trap;
    k.mIsParatrooperBomber = bomber;
    k.mSkipsLineOfFireCheck = skips;
    Some(())
}

/// `EEUnitClass::EEUnitClass(is complex, record, physics model)`: the class's media, effects, related classes and
/// AI script around the plain fields' fill, in the original's order.
pub fn construct<H: ClassHost + ?Sized>(h: &mut H, class: u64, record: u64, is_complex: i32, model: u64) {
    let mut s = S { h, class, unit: record };
    s.a(EE_UNITS_UC_SET_PHYSICS_MODEL, model);
    let n = s.s(EE_UNITS_UC_RECORD_ATTRIBUTES) as u32;
    s.b(EE_UNITS_UC_RESEARCH_RESIZE, i64::from(n));
    for i in 0..n {
        s.b(EE_UNITS_UC_RESEARCH_SET, i64::from(i));
    }
    s.b(EE_UNITS_UC_SET_MEDIA_LOADED, 0);
    let effects = s.h.install_media(class, record);
    if s.s(EE_UNITS_UC_LOS_TOO_FAR) != 0 {
        s.s(EE_UNITS_UC_LOS_WARNING);
    }
    s.s(EE_UNITS_UC_COPY_SCRIPT_NAME);
    s.s(EE_UNITS_UC_COPY_NAME);
    let mut input = EeUnitsUnitClassFillIn { is_complex, ..Default::default() };
    let mut animal = None;
    s.h.uc_typed(crate::units::uc_body::UcTypedOp::AnimalId { class, record, out: &mut animal });
    input.has_animal = animal.is_some();
    input.animal_id = animal.unwrap_or_default();
    let node = s.s(EE_UNITS_UC_RECORD_TECH_NODE) as u64;
    input.has_tech_node = node != 0;
    input.tech_epoch = if node != 0 { s.a(EE_UNITS_UC_NODE_EPOCH, node) as i32 } else { 0 };
    let mut j: u32 = 0;
    while j < s.s(EE_UNITS_UC_NUM_RESEARCH) as u32 && !input.has_calamity_powers {
        let technology = s.b(EE_UNITS_UC_RESEARCH_TECH_NODE, i64::from(j)) as u64;
        input.has_calamity_powers = technology != 0 && s.a(EE_UNITS_UC_NODE_KIND, technology) as i32 == 5;
        j += 1;
    }
    s.s(EE_UNITS_UC_SET_IMPROVEMENTS);
    // each effect referenced as it is found
    for (i, id) in effects.into_iter().enumerate() {
        let effect = s.h.graphic_effect(id);
        if effect != 0 {
            s.a(EE_UNITS_UC_EFFECT_REFERENCE, effect);
        }
        s.ab(EE_UNITS_UC_SET_EFFECT, effect, i as i64);
    }
    for i in 0..RELATED {
        s.b(EE_UNITS_UC_CLEAR_RELATED, i);
    }
    if s.s(EE_UNITS_UC_SCRIPT_NAME_LENGTH) as i32 > 0 {
        s.s(EE_UNITS_UC_SET_AI_SCRIPT);
    } else {
        s.s(EE_UNITS_UC_CLEAR_AI_SCRIPT);
    }
    input.ai_script = s.s(EE_UNITS_UC_AI_SCRIPT) as u64;
    s.h.uc_typed(UcTypedOp::ClassFill { class: s.class, record: s.unit, input: &input });
    s.s(EE_UNITS_UC_SET_CLASS_BEHAVIOR);
}

/// `EEUnitClass::CreateUnitClasses()`: every unit class built from dbobjects by category (one class-table slot per
/// unit type), the related classes linked, the unit-set flags set, the unit types sorted by name.
pub fn create_unit_classes<H: ClassHost + ?Sized>(h: &mut H) {
    let mut s = S { h, class: 0, unit: 0 };
    let status = s.s(EE_UNITS_UC_DB_LOAD);
    if status != OK {
        s.bc(EE_UNITS_UC_VERIFY, 0, status);
        return;
    }
    // one class slot per unit type: as many as dbobjects has records, or the highest unit type + 1
    let mut slots = s.s(EE_UNITS_UC_DB_COUNT) as u32;
    let mut r: u32 = 0;
    while r < s.s(EE_UNITS_UC_DB_COUNT) as u32 {
        let record = s.b(EE_UNITS_UC_DB_RECORD, i64::from(r)) as u64;
        let kind = s.a(EE_UNITS_UC_RECORD_TYPE, record) as i32;
        if s.a(EE_UNITS_UC_RECORD_ENABLED, record) != 0 && kind >= 0 && kind as u32 >= slots {
            slots = (kind as u32).wrapping_add(1);
        }
        r += 1;
    }
    s.b(EE_UNITS_UC_TABLE_ASSIGN, i64::from(slots));
    let count = s.s(EE_UNITS_UC_DB_COUNT) as u32;
    for i in 0..count {
        let record = s.b(EE_UNITS_UC_DB_RECORD, i64::from(i)) as u64;
        if s.a(EE_UNITS_UC_RECORD_ENABLED, record) == 0 || s.a(EE_UNITS_UC_RECORD_TYPE, record) as i32 == -1 {
            continue;
        }
        // one EEUnitClass per record, of its category's kind, with that kind's physics model
        let category = s.a(EE_UNITS_UC_RECORD_CATEGORY, record) as u32 as u64;
        let mut new_class = 0u64;
        if category < CATEGORIES && EE_UNIT_CLASS_KINDS[category as usize] != 0 {
            let model = MODEL_BY_CATEGORY[category as usize];
            new_class = s.ab(EE_UNITS_UC_NEW_CLASS, record, i64::from(model)) as u64;
        }
        s.a(EE_UNITS_UC_REGISTER_CLASS, new_class);
        if new_class != 0 {
            s.a(EE_UNITS_UC_CLASS_DEREFERENCE, new_class);
        }
    }
    // each class's related classes, from its own record
    for i in 0..count {
        let record = s.b(EE_UNITS_UC_DB_RECORD, i64::from(i)) as u64;
        if s.a(EE_UNITS_UC_RECORD_ENABLED, record) == 0 || (s.a(EE_UNITS_UC_RECORD_TYPE, record) as i32) < 0 {
            continue;
        }
        let kind = s.a(EE_UNITS_UC_RECORD_TYPE, record);
        let c = s.b(EE_UNITS_UC_CLASS_AT, kind) as u64;
        if c == 0 {
            continue;
        }
        for k in 0..RELATED {
            let related = s.ab(EE_UNITS_UC_RECORD_RELATED, record, k) as i32;
            if related > 0 {
                s.abc(EE_UNITS_UC_SET_RELATED, c, k, i64::from(related));
                s.ab(EE_UNITS_UC_REFERENCE_RELATED, c, k);
            }
        }
        s.h.classify(c);
    }
    s.s(EE_UNITS_UC_DB_CLEAR);
    s.s(EE_UNITS_UC_SORT_TYPES);
}

impl<H: UcHost + ?Sized> S<'_, H> {
    fn bc(&mut self, op: i32, b: i64, c: i64) -> i64 {
        self.h.uc(op, self.class, self.unit, 0, b, c, &mut [0.0; 4])
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::uc_body::game::uc_host;
    use std::os::raw::c_void;

    #[derive(Default)]
    struct GameK {
        pub(crate) scratch: crate::units::uc_scratch_view::Scratch,
    }

    impl ClassHost for GameK {
        fn install_media(&mut self, class: u64, record: u64) -> [u32; EFFECTS] {
            use crate::world::unit_class_fields::{ButtonHandle, GraphicObjectHandle, SoundObjectHandle};
            let bytes = ee_data::tables::object_bytes_by_addr(record as usize).expect("live dbobjects class record");
            let media = ClassMedia::decode(&bytes);
            let host = crate::host::game();
            let sound = |id| SoundObjectHandle::from_ptr((host.ee_units_snd_get)(id).cast());
            // These are catalog lookups only. Complete them before borrowing the pending class.
            let button = ButtonHandle::from_ptr((host.ee_units_btn_get)(media.button).cast());
            let model = GraphicObjectHandle::from_ptr((host.ee_units_media_get)(media.graphic).cast());
            let creation = sound(media.creation);
            let acknowledge = media.acknowledge.map(sound);
            let selection = media.selection.map(sound);
            let death = sound(media.death);
            crate::world::game_hooks::with_world_mut(|world| {
                let Some(class) = world.unit_classes_mut().by_handle_mut(class) else { return };
                let links = &mut class.links;
                links.mButton = button;
                links.mModel = model;
                links.mCreationSound = creation;
                links.mAcknowledgeSounds = acknowledge;
                links.mSelectionSounds = selection;
                links.mDeathSound = death;
            });
            media.effects
        }

        fn graphic_effect(&mut self, id: u32) -> u64 {
            crate::world::effects::effects().graphic_effect(id)
        }

        fn classify(&mut self, class: u64) {
            use crate::units::{cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, uck_dispatch::game::run_dispatch};
            crate::world::game_hooks::with_world_mut(|world| apply_unit_sets(world, class));
            let land = run_dispatch(EE_UNITS_BODY_IS_LAND_BUILDING, (class, 0), (0, 0, 0), None) != 0;
            crate::world::game_hooks::with_world_mut(|world| {
                if let Some(class) = world.unit_classes_mut().by_handle_mut(class) {
                    class.fields.mIsLandBuildingClass = land;
                }
            });
        }
    }

    impl UcHost for GameK {
        #[allow(clippy::too_many_arguments)]
        fn uc(&mut self, op: i32, class: u64, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
            if let Some(v) = crate::units::tech_cases::uc(op, unit, a) {
                return v;
            }
            if let Some(v) = crate::units::uc_view::uc_view(
                &mut self.scratch,
                crate::units::uc_view::Kind::Class,
                op,
                class,
                unit,
                a,
                b,
                c,
                f,
            ) {
                return v;
            }
            // SAFETY: the body runs inside the C++ member that handed over its live class (and record)
            uc_host(op, [class, unit, a], [b, c], f)
        }
        fn uc_typed(&mut self, op: UcTypedOp<'_>) -> i64 {
            crate::units::uc_scratch_view::run_typed(&mut self.scratch, op)
        }
    }

    /// The class's constructor body (`EE_UNITS_UC_DO_CONSTRUCT`: `record` the `EEUnitClassRecord`, `b` is-complex,
    /// `model` the physics model) or `CreateUnitClasses` (`EE_UNITS_UC_DO_CREATE_UNIT_CLASSES`).
    ///
    /// # Safety
    /// `class` is the `EEUnitClass` under construction (or NULL), `record` its live record, on the main thread.
    pub fn ee_units_uc_class(what: i32, class: *mut c_void, record: *mut c_void, b: i64, model: *mut c_void) {
        let (class, record) = (class as usize as u64, record as usize as u64);
        match what {
            EE_UNITS_UC_DO_CONSTRUCT => {
                construct(&mut GameK::default(), class, record, b as i32, model as usize as u64)
            }
            EE_UNITS_UC_DO_CREATE_UNIT_CLASSES => create_unit_classes(&mut GameK::default()),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "uc_class_tests.rs"]
mod tests;
