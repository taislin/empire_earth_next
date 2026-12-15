//! Class construction and registration. Resolve media from a single database row and
//! apply unit-set flags after related classes have been linked. Effects are still
//! referenced individually in constructor order before being stored.

use crate::units::kinds::EE_UNIT_CLASS_KINDS;
use crate::units::unit_class_fields::EeUnitsUnitClassFillIn;
use crate::world::UnitClassTable;
use core::mem::offset_of;
use ee_data::tables::DbUnitClass as D;

/// Read a registered dbobjects row by value. Its address identifies a byte
/// buffer, whose alignment is not guaranteed to match `DbUnitClass`.
struct ClassRow([u8; ee_data::tables::EE_DATA_OBJECT_RECORD]);

impl ClassRow {
    #[cfg(not(test))]
    fn get(handle: u64) -> Option<Self> {
        ee_data::tables::object_bytes_by_addr(handle as usize).map(Self)
    }

    fn name(&self) -> &[u8] {
        let start = offset_of!(D, mName);
        &self.0[start..start + 100]
    }

    fn script(&self) -> &[u8] {
        let start = offset_of!(D, mAIScriptName);
        &self.0[start..start + 52]
    }

    /// Match the class name copy's NUL termination and UTF-8 substitution.
    fn script_name(&self) -> std::borrow::Cow<'_, str> {
        let bytes = self.script().split(|&b| b == 0).next().unwrap_or_default();
        String::from_utf8_lossy(bytes)
    }

    fn technology(&self) -> i32 {
        self.integer(offset_of!(D, mTechnology))
    }

    fn research(&self, index: usize) -> Option<i32> {
        if index >= 200 {
            return None;
        }
        let off = offset_of!(D, mAttributes) + index * 4;
        Some(self.integer(off))
    }
}

/// The class's effects (the constructor's order)
const EFFECTS: usize = crate::world::unit_class_fields::EE_UNIT_CLASS_EFFECTS;
/// The related classes (projectile, scaffolding, death, death spawn, packed, remains)
const RELATED: usize = 6;
/// Each category's physics model (an index into gPhysicsModels; -1: an ambient or resource class, which is not
/// complex and has none): the EEUC* constructors' arguments (the land 0, airplane 1, helicopter 2, naval 4,
/// submerged naval 5, projectile 6, missile 7, building 8, sea animal 9, air animal 10 and space 11 models).
const MODEL_BY_CATEGORY: [i8; 0x23] = [
    -1, -1, 8, 1, 4, 0, 0, 2, 0, 6, 5, 6, 7, 0, 4, 0, // ambient .. land 15
    0, 2, 4, 8, 7, 4, 4, 0, 0, 8, 2, 9, 10, 8, 8, 11, // land transport .. spaceship
    11, 11, 1, // space building, space transport, planet spaceship
];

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
fn apply_unit_sets(classes: &mut UnitClassTable, class: u64) -> Option<()> {
    let id = classes.id_of_handle(class)?;
    let ty = classes.get(id)?.fields.mUnitType;
    let [wall, cyber, horse, human, medic, flare, trap, bomber, skips] =
        [9, 0x38, 0x6e, 0x71, 0x81, 0x8a, 0x97, 0x96, 0x86].map(classes.set_membership(ty));
    let k = &mut classes.get_mut(id)?.fields;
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

struct ClassSpec {
    row: ClassRow,
    kind: i32,
    category: usize,
    related: [i32; RELATED],
}

impl ClassRow {
    fn integer(&self, offset: usize) -> i32 {
        i32::from_le_bytes(self.0[offset..offset + 4].try_into().unwrap())
    }

    fn enabled(self) -> Option<ClassSpec> {
        let kind = self.integer(offset_of!(D, mUnitType));
        if self.0[offset_of!(D, mIsEnabled)] == 0 || kind < 0 {
            return None;
        }
        let category = self.integer(offset_of!(D, mCategory)) as usize;
        let related = [
            offset_of!(D, mProjectileType),
            offset_of!(D, mScaffoldingType),
            offset_of!(D, mDeathType),
            offset_of!(D, mDeathSpawnType),
            offset_of!(D, mPackedType),
            offset_of!(D, mRemainsType),
        ]
        .map(|offset| self.integer(offset));
        Some(ClassSpec { row: self, kind, category, related })
    }

    fn technologies(&self) -> impl ExactSizeIterator<Item = i32> + '_ {
        let count = self.integer(offset_of!(D, mNumAttributes)).clamp(0, 200);
        (0..count as usize).map(|i| self.research(i).expect("bounded research index"))
    }

    fn initialize(&self, class: &mut crate::world::UnitClass) {
        class.set_name_bytes(self.name());
        class.set_ai_script_name_bytes(self.script());
        class.resize_research(self.technologies().len());
        for (i, tech) in self.technologies().enumerate() {
            class.set_research(i, tech)
        }
    }

    fn fill_input(
        &self,
        complex: bool,
        animal: Option<i32>,
        epoch: Option<i32>,
        is_calamity: impl FnMut(i32) -> bool,
    ) -> EeUnitsUnitClassFillIn {
        EeUnitsUnitClassFillIn {
            is_complex: i32::from(complex),
            has_animal: animal.is_some(),
            animal_id: animal.unwrap_or_default(),
            has_tech_node: epoch.is_some(),
            tech_epoch: epoch.unwrap_or_default(),
            has_calamity_powers: self.technologies().any(is_calamity),
            has_patrol_action: false,
        }
    }
}

impl ClassSpec {
    fn model(&self) -> Option<i8> {
        let model = *MODEL_BY_CATEGORY.get(self.category)?;
        (EE_UNIT_CLASS_KINDS[self.category] != 0).then_some(model)
    }

    // Forward references become valid only after every pending class is published.
    fn link(&self, classes: &mut UnitClassTable) -> Option<u64> {
        let handle = classes.handle_at(self.kind as usize)?;
        let targets = self.related.map(|kind| {
            if kind <= 0 {
                return None;
            }
            classes.id_of_handle(classes.handle_at(kind as usize)?)
        });
        let class = classes.by_handle_mut(handle)?;
        for (i, id) in targets.into_iter().enumerate() {
            class.set_related(i, id)
        }
        let category = class.fields.mCategory as usize;
        class.fields.mIsLandBuildingClass = crate::units::cls_dispatch::is_land_building(category);
        Some(handle)
    }
}

fn slot_count(count: usize, specs: &[ClassSpec]) -> usize {
    specs.iter().fold(count, |n, s| n.max(s.kind as usize + 1))
}

fn retained_effects(
    ids: [u32; EFFECTS],
    mut lookup: impl FnMut(u32) -> u64,
    mut retain: impl FnMut(usize),
) -> [usize; EFFECTS] {
    ids.map(|id| {
        let handle = lookup(id) as usize;
        if handle != 0 {
            retain(handle)
        }
        handle
    })
}

/// A cache miss retains this row's inputs across script I/O. No World
/// reference escapes and we retain each effect exactly once per row.
pub struct Pending<'a> {
    row: &'a ClassRow,
    name: std::borrow::Cow<'a, str>,
    links: crate::world::unit_class_fields::EeUnitsUnitClassLinks,
    tree: crate::ids::TechTreeId,
    animal: Option<i32>,
    epoch: Option<i32>,
    complex: bool,
}

impl Pending<'_> {
    /// Return the pending row only when it needs an external script.
    fn publish(mut self, world: &mut crate::World, loaded: Option<Box<crate::units::script::Script>>) -> Option<Self> {
        self.links.mBehavior =
            crate::world::unit_fields::behavior_id_from_index(self.row.integer(offset_of!(D, mBehavior)) as usize);
        let mut has_patrol_action = false;
        if !self.name.is_empty() {
            let Some(script) = world.scripts.get_or_publish(self.name.as_bytes(), loaded) else {
                return Some(self);
            };
            self.links.mAIScript =
                crate::world::unit_class_fields::AiScriptHandle::from_raw(std::ptr::from_ref(script) as usize);
            has_patrol_action = crate::units::unit_class_fields::has_patrol_action(script);
        }
        let tech = world.tech();
        let mut input = self.row.fill_input(self.complex, self.animal, self.epoch, |id| {
            tech.tree_get(self.tree, id).and_then(|node| tech.node_data(node)).is_some_and(|d| d.fields.mKind == 5)
        });
        input.has_patrol_action = has_patrol_action;
        let fields = crate::units::unit_class_fields::fill_from_bytes(&self.row.0, &input);
        let table = world.unit_classes_mut();
        let handle = table.alloc_pending();
        let class = table.by_handle_mut(handle).expect("pending class");
        self.row.initialize(class);
        class.fields = fields;
        class.links = self.links;
        table.register_pending(handle);
        None
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::script::{prepare_script, ScriptSource};
    use crate::world::unit_class_fields::{
        ButtonHandle, GraphicEffectHandle, GraphicObjectHandle, PhysicsModelHandle, SoundObjectHandle,
        UpgradeDataHandle,
    };

    impl<'a> Pending<'a> {
        fn prepare(world: &mut crate::World, spec: &'a ClassSpec, model_id: i8) -> Self {
            let row = &spec.row;
            let physics =
                if model_id >= 0 { crate::units::pm::ee_units_pm_model(i32::from(model_id)) as usize } else { 0 };
            let media = ClassMedia::decode(&row.0);
            let animal = ee_data::db_tables::find_animal_id(spec.kind);
            let tree = world.tech_mut().global_tree();
            let tech = world.tech();
            let epoch = tech.tree_get(tree, row.technology()).map(|node| tech.fields(node).mEpoch);
            let upgrade = ee_data::tables::ee_data_list_get(
                ee_data::tables::EeDataList::Upgrades,
                row.integer(offset_of!(D, mUpgradeTableIndex)) as usize,
            );
            let sound = |id| SoundObjectHandle::from_raw(world.shared.sounds.handle(id));
            let mut links = crate::world::unit_class_fields::EeUnitsUnitClassLinks {
                mButton: ButtonHandle::from_index(media.button),
                mModel: GraphicObjectHandle::from_media_index(media.graphic),
                mCreationSound: sound(media.creation),
                mAcknowledgeSounds: media.acknowledge.map(sound),
                mSelectionSounds: media.selection.map(sound),
                mDeathSound: sound(media.death),
                mPhysicsModel: PhysicsModelHandle::from_raw(physics),
                mImprovements: UpgradeDataHandle::from_ptr(upgrade.cast()),
                ..Default::default()
            };
            let catalog = &world.shared.graphic_effects;
            let effects = retained_effects(media.effects, |id| catalog.get(id) as u64, |h| catalog.retain(h));
            for (i, effect) in effects.into_iter().enumerate() {
                *links.effect_slot(i) = GraphicEffectHandle::from_raw(effect);
            }
            Self { row, name: row.script_name(), links, tree, animal, epoch, complex: model_id >= 0 }
        }
    }

    /// A script cache miss suspends publication at its exact class. The
    /// resumed transaction installs the script before advancing the row.
    pub struct LoadClasses<'a> {
        specs: &'a [ClassSpec],
        remaining: std::slice::Iter<'a, ClassSpec>,
        slots: Option<usize>,
        resume: Option<(Pending<'a>, Box<crate::units::script::Script>)>,
        sort: bool,
    }

    impl<'a> LoadClasses<'a> {
        pub fn apply_in(&mut self, world: &mut crate::World) -> Option<Pending<'a>> {
            if let Some(count) = self.slots.take() {
                world.unit_classes_mut().assign_slots(count);
            }
            if let Some((pending, script)) = self.resume.take() {
                assert!(pending.publish(world, Some(script)).is_none(), "linked script satisfies a cache miss");
            }
            for spec in self.remaining.by_ref() {
                let Some(model) = spec.model() else { continue };
                if let Some(pending) = Pending::prepare(world, spec, model).publish(world, None) {
                    return Some(pending);
                }
            }
            let classes = world.unit_classes_mut();
            for spec in self.specs {
                if let Some(handle) = spec.link(classes) {
                    apply_unit_sets(classes, handle);
                }
            }
            if self.sort {
                classes.sort_types_by_resource_name();
            }
            crate::tech::nodes::build_class_info(world);
            None
        }
    }

    pub fn load_classes(
        mut publish: impl for<'a> FnMut(&mut LoadClasses<'a>) -> Option<Pending<'a>>,
        objects: Result<(), u32>,
        scripts: &mut impl ScriptSource,
    ) {
        // If verification is ignored, keep the previous classes and still
        // build the global tree's media index, as the startup caller did.
        let count = match objects {
            Ok(()) => ee_data::tables::ee_data_objects_count() as usize,
            Err(line) => {
                ee_base::error::verify("EEUnitClass.cpp", line, "verify");
                0
            }
        };
        let specs: Vec<_> = (0..count)
            .filter_map(|i| ClassRow::get(ee_data::tables::ee_data_objects_get(i) as u64)?.enabled())
            .collect();
        let mut load = LoadClasses {
            specs: &specs,
            remaining: specs.iter(),
            slots: objects.ok().map(|()| slot_count(count, &specs)),
            resume: None,
            sort: objects.is_ok(),
        };
        while let Some(pending) = publish(&mut load) {
            let script = prepare_script(pending.name.as_bytes(), scripts);
            load.resume = Some((pending, script));
        }
        if objects.is_ok() {
            ee_data::tables::ee_data_objects_clear();
        }
    }
}

#[cfg(test)]
#[path = "uc_class_tests.rs"]
mod tests;
