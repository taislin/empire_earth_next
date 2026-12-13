use super::*;
use crate::units::uc_mock::Mock;

impl ClassHost for Mock {
    fn install_media(&mut self, class: u64, record: u64) -> [u32; EFFECTS] {
        self.class_media.push((class, record));
        self.class_effects
    }

    fn graphic_effect(&mut self, id: u32) -> u64 {
        u64::from(id)
    }

    fn classify(&mut self, class: u64) {
        self.classified.push(class);
    }
}

#[test]
fn the_constructor_references_each_effect_found_before_storing_it() {
    let mut h = Mock::default().answer(EE_UNITS_UC_RECORD_ATTRIBUTES, 2);
    h.class_effects[1] = 7;
    construct(&mut h, 1, 2, 1, 3);
    assert_eq!(h.args(EE_UNITS_UC_RESEARCH_SET).iter().map(|e| e.1).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(h.class_media, [(1, 2)]);
    assert_eq!(h.count(EE_UNITS_UC_SET_EFFECT), EFFECTS);
    let referenced = h.at(EE_UNITS_UC_EFFECT_REFERENCE);
    assert_eq!(h.log[referenced + 1], (EE_UNITS_UC_SET_EFFECT, 7, 1, 0));
    assert_eq!(h.args(EE_UNITS_UC_EFFECT_REFERENCE), [(7, 0, 0)]);
    assert_eq!(h.args(EE_UNITS_UC_SET_EFFECT)[1], (7, 1, 0));
    assert_eq!(h.count(EE_UNITS_UC_CLEAR_RELATED), 6);
    assert!(h.has(EE_UNITS_UC_CLEAR_AI_SCRIPT));
    assert!(!h.has(EE_UNITS_UC_LOS_WARNING));
    assert!(h.at(EE_UNITS_UC_CLASS_FILL) < h.at(EE_UNITS_UC_SET_CLASS_BEHAVIOR));
}

#[test]
fn the_fill_input_reads_the_animal_the_epoch_and_the_calamity_powers() {
    let mut h = Mock::default()
        .answer(EE_UNITS_UC_FIND_ANIMAL, 4)
        .answer(EE_UNITS_UC_ANIMAL_ID, 77)
        .answer(EE_UNITS_UC_RECORD_TECH_NODE, 5)
        .answer(EE_UNITS_UC_NODE_EPOCH, 9)
        .answer(EE_UNITS_UC_NUM_RESEARCH, 3)
        .sequence(EE_UNITS_UC_RESEARCH_TECH_NODE, &[6, 8, 9])
        .sequence(EE_UNITS_UC_NODE_KIND, &[1, 5])
        .answer(EE_UNITS_UC_SCRIPT_NAME_LENGTH, 4)
        .answer(EE_UNITS_UC_AI_SCRIPT, 66);
    construct(&mut h, 1, 2, 0, 0);
    assert_eq!(h.args(EE_UNITS_UC_ANIMAL_ID), [(4, 0, 0)]);
    assert_eq!(h.args(EE_UNITS_UC_NODE_EPOCH), [(5, 0, 0)]);
    assert!(h.at(EE_UNITS_UC_AI_SCRIPT) < h.at(EE_UNITS_UC_CLASS_FILL));
    // the search stops at the first calamity technology
    assert_eq!(h.count(EE_UNITS_UC_RESEARCH_TECH_NODE), 2);
    assert!(h.has(EE_UNITS_UC_SET_AI_SCRIPT));
}

#[test]
fn classes_are_built_by_category_and_linked() {
    let mut h = Mock::default()
        .answer(EE_UNITS_UC_DB_COUNT, 2)
        .answer(EE_UNITS_UC_RECORD_ENABLED, 1)
        .sequence(EE_UNITS_UC_DB_RECORD, &[10, 11, 10, 11, 10, 11])
        .sequence(EE_UNITS_UC_RECORD_TYPE, &[5, 900, 5, 900, 5, 5, 900, 900])
        .sequence(EE_UNITS_UC_RECORD_CATEGORY, &[2, 0x40])
        .answer(EE_UNITS_UC_NEW_CLASS, 20)
        .answer(EE_UNITS_UC_CLASS_AT, 20)
        .sequence(EE_UNITS_UC_RECORD_RELATED, &[0, 3]);
    create_unit_classes(&mut h);
    assert_eq!(h.count(EE_UNITS_UC_DB_LOAD), 1);
    assert!(!h.has(EE_UNITS_UC_VERIFY));
    assert_eq!(h.args(EE_UNITS_UC_TABLE_ASSIGN), [(0, 901, 0)]);
    // the building category's model 8; an unknown category registers no class
    assert_eq!(h.args(EE_UNITS_UC_NEW_CLASS), [(10, 8, 0)]);
    assert_eq!(h.args(EE_UNITS_UC_REGISTER_CLASS), [(20, 0, 0), (0, 0, 0)]);
    assert_eq!(h.count(EE_UNITS_UC_CLASS_DEREFERENCE), 1);
    assert_eq!(h.args(EE_UNITS_UC_SET_RELATED), [(20, 1, 3)]);
    assert_eq!(h.classified, [20, 20]);
    assert!(h.at(EE_UNITS_UC_DB_CLEAR) < h.at(EE_UNITS_UC_SORT_TYPES));
}

#[test]
fn class_creation_stops_before_allocating_when_the_db_read_fails() {
    for failure in [5710, 5713] {
        let mut h = Mock::default().answer(EE_UNITS_UC_DB_LOAD, failure);
        create_unit_classes(&mut h);
        assert_eq!(h.args(EE_UNITS_UC_VERIFY), [(0, 0, failure)]);
        assert!(!h.has(EE_UNITS_UC_TABLE_ASSIGN));
    }
}

#[test]
fn media_preserves_signed_buttons_sound_order_and_effect_slots() {
    use core::mem::offset_of;
    use ee_data::tables::DbUnitClass as D;

    let mut data = [0; ee_data::tables::EE_DATA_OBJECT_RECORD];
    for (offset, value) in [
        (offset_of!(D, mButton), -1i32),
        (offset_of!(D, mGraphic), 8),
        (offset_of!(D, mCreationSound), 10),
        (offset_of!(D, mAcknowledgeSound1), 11),
        (offset_of!(D, mAcknowledgeSound2), 12),
        (offset_of!(D, mSelectionSound1), 13),
        (offset_of!(D, mSelectionSound2), 14),
        (offset_of!(D, mDeathSound), 15),
        (offset_of!(D, mDeathEffect), 16),
        (offset_of!(D, mBloodStainEffect), 17),
    ] {
        data[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }
    let media = ClassMedia::decode(&data);
    assert_eq!((media.button, media.graphic), (-1, 8));
    assert_eq!((media.creation, media.acknowledge, media.selection, media.death), (10, [11, 12], [13, 14], 15));
    assert_eq!((media.effects[0], media.effects[EFFECTS - 1]), (16, 17));
}

#[test]
fn each_class_flag_comes_from_its_own_unit_set_and_clears_on_refresh() {
    use crate::app::unit_sets::{load_record_in, DbUnitSet};
    use crate::ids::ClassId;

    let mut world = crate::World::new();
    let id = ClassId::new(1);
    let handle = world.unit_classes_mut().insert(id, crate::world::UnitClass::new());
    let sets = [9, 0x38, 0x6e, 0x71, 0x81, 0x8a, 0x97, 0x96, 0x86];
    for index in 0..=0x97 {
        let mut bytes = [0; core::mem::size_of::<DbUnitSet>()];
        if let Some(i) = sets.iter().position(|&set| set == index) {
            let unit_type = i as i32 + 1;
            bytes[core::mem::offset_of!(DbUnitSet, mID)..][..4].copy_from_slice(&1_i32.to_le_bytes());
            bytes[core::mem::offset_of!(DbUnitSet, mUnitTypes)..][..4].copy_from_slice(&unit_type.to_le_bytes());
        }
        load_record_in(&mut world, &bytes);
    }
    for active in 0..=sets.len() {
        world.unit_classes_mut().get_mut(id).unwrap().fields.mUnitType = active as u32 + 1;
        apply_unit_sets(&mut world, handle).unwrap();
        let k = &world.class(id).unwrap().fields;
        let actual = [
            k.mIsWall,
            k.mIsCyber,
            k.mIsHorse,
            k.mIsHuman,
            k.mIsMedic,
            k.mIsFlare,
            k.mIsBoobyTrap,
            k.mIsParatrooperBomber,
            k.mSkipsLineOfFireCheck,
        ];
        assert_eq!(actual, std::array::from_fn(|i| i == active));
    }
    world.unit_classes_mut().set_slot(id, 0);
    assert_eq!(apply_unit_sets(&mut world, handle), None);
}
