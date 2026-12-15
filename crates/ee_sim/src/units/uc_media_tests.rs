use super::*;

#[test]
fn media_snapshot_owns_the_registering_world_and_rechecks_slots_for_unload() {
    use super::super::player::PlayerQuery;
    use crate::ids::ClassId;
    use crate::world::UnitClass;
    let mut w = crate::World::new();
    let other = crate::World::new();
    let mut class = UnitClass::new();
    class.links.mModel = GraphicObjectHandle::from_raw(91);
    let slot = ClassId::new(4);
    let handle = w.unit_classes_mut().insert(slot, class);
    let (owner, links) = ClassSource::Handle(handle).read(&w, 0).unwrap();
    assert!(std::sync::Arc::ptr_eq(&owner, &w.shared));
    assert!(!std::sync::Arc::ptr_eq(&owner, &other.shared));
    w.unit_classes_mut().insert(slot, UnitClass::new());
    assert_eq!(links.mModel.raw(), 91);
    assert!(ClassSource::Slot(4).read(&w, 0).unwrap().1.mModel.is_null());
    assert!(ClassSource::Slot(usize::MAX).read(&w, 0).is_none());
}

#[test]
fn class_media_visits_present_assets_in_order_for_load_and_unload() {
    let sound = SoundObjectHandle::from_raw;
    let links = EeUnitsUnitClassLinks {
        mAcknowledgeSounds: [sound(5), sound(0)],
        mSelectionSounds: [sound(0), sound(6)],
        mDeathSound: sound(9),
        mModel: GraphicObjectHandle::from_raw(7),
        mButton: ButtonHandle::from_raw(8),
        ..Default::default()
    };
    for load in [true, false] {
        let mut log = vec![];
        assets(&links, load, |asset, loading| log.push((asset, loading)));
        assert_eq!(
            log,
            [
                (Asset::Sound(sound(5)), load),
                (Asset::Sound(sound(6)), load),
                (Asset::Sound(sound(9)), load),
                (Asset::Model(links.mModel), load),
                (Asset::Button(links.mButton), load)
            ]
        );
    }
}

#[test]
fn buttons_skip_missing_nodes_and_load_calamities_even_for_computers() {
    let button = ButtonHandle::from_raw(40);
    for human in [true, false] {
        let mut log = vec![];
        let mut commands = vec![];
        research_assets(
            &[8, 9],
            [1, 2, 0x32, 7, 0, 0, 0, 0, 0],
            |id| (id == 9).then_some((button, Some(12))),
            || human,
            |asset| log.push(asset),
            |command| commands.push(command),
        );
        if human {
            assert_eq!(log, [ResearchAsset::Button(button), ResearchAsset::Calamity(12)]);
            assert_eq!(commands, [2, 7]);
        } else {
            assert_eq!(log, [ResearchAsset::Calamity(12)]);
            assert!(commands.is_empty());
        }
    }
}

#[test]
fn an_airport_marks_its_runways_and_flags_then_related_classes_and_effects() {
    let mut log = vec![];
    let mut visited = vec![];
    dependencies(
        0x42,
        true,
        |index| matches!(index, 0 | 4).then_some(0x99),
        (0..EE_UNIT_CLASS_EFFECTS).map(|index| {
            visited.push(index);
            if index == 1 {
                4
            } else {
                0
            }
        }),
        |dep, load| {
            assert!(load);
            log.push(dep)
        },
    );
    assert_eq!(visited, (0..29).collect::<Vec<_>>());
    assert_eq!(
        log,
        [
            Dependency::Unit(0xf0),
            Dependency::Graphic(0xd4),
            Dependency::Graphic(0xd5),
            Dependency::Graphic(0xd6),
            Dependency::Graphic(0xf5),
            Dependency::Unit(0x99),
            Dependency::Effect(4)
        ]
    );
}

#[test]
fn unloading_a_granary_unloads_its_farms() {
    for kind in [0x34, 0x2ba] {
        let mut log = vec![];
        dependencies(kind, false, |_| None, [], |dep, load| log.push((dep, load)));
        assert_eq!(log, [(Dependency::Unit(0x2a), false)]);
    }
}

#[test]
fn upgrade_media_detaches_research_order_and_retains_commands_without_a_tree() {
    use crate::ids::{ClassId, PlayerId};
    use crate::world::{Player, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let tree = world.tech_mut().new_tree();
    let mut player = Box::new(Player::new());
    player.objects.mTechnologies = Some(tree);
    let handle = player.as_handle();
    world.set_player(PlayerId::new(2).unwrap(), player);
    let id = ClassId::new(8);
    let mut class = UnitClass::new();
    class.fields.mCategory = 0xd;
    class.fields.mCommands[0] = 26;
    class.resize_research(2);
    class.set_research(0, 9);
    class.set_research(1, 3);
    let upgrade = UnitClassUpgrade::new(Some(id));
    assert!(ClassMedia::resolve(&world, &upgrade, handle, true).is_none());
    let class = world.unit_classes_mut().insert(id, class);
    let Some(ClassMedia::Priest { class: base }) = ClassMedia::resolve(&world, &upgrade, handle, false) else {
        panic!()
    };
    assert_eq!(base, class);
    let Some(ClassMedia::Buttons { tree: selected, research, commands }) =
        ClassMedia::resolve(&world, &upgrade, handle, true)
    else {
        panic!()
    };
    world.unit_classes_mut().by_handle_mut(class).unwrap().set_research(0, 11);
    assert_eq!(selected, Some(tree));
    assert_eq!(research, [9, 3]);
    assert_eq!(commands[0], 26);
    let Some(ClassMedia::Buttons { tree, research, commands }) = ClassMedia::resolve(&world, &upgrade, 0, true) else {
        panic!()
    };
    assert!(tree.is_none() && research.is_empty());
    assert_eq!(commands[0], 26);
}

#[test]
fn priest_media_rechecks_the_original_class_after_conversion_graphics() {
    use super::super::player::PlayerQuery;
    use crate::ids::{ClassId, StatsHandle};
    use crate::world::{UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let id = ClassId::new(3);
    let mut class = UnitClass::new();
    class.fields.mCategory = 0xd;
    let original = world.unit_classes_mut().insert(id, class);
    let handle = StatsHandle::from_u64(world.register_upgrade(UnitClassUpgrade::new(Some(id)))).unwrap();
    let query = || ClassAssets::Upgrade { handle, buttons: false };
    let Some(ClassMedia::Priest { class }) = query().read(&world, 0) else { panic!() };
    assert_eq!(class, original);
    let live = world.unit_classes_mut().by_handle_mut(class).unwrap();
    live.links.mProjectileClass = Some(ClassId::new(7));
    live.fields.mUnitType = 23;
    let Some(ClassMedia::Base(base)) = (ClassAssets::AfterPriest { class }).read(&world, 0) else { panic!() };
    assert_eq!(base.unit_type, 23);
    assert_eq!(base.related[0], Some(ClassId::new(7)));
    assert!(base.effects.is_empty());
    world.unit_classes_mut().insert(id, UnitClass::new());
    assert!((ClassAssets::AfterPriest { class }).read(&world, 0).is_none());
    let Some(ClassMedia::Base(normal)) = query().read(&world, 0) else { panic!() };
    assert_eq!(normal.related[0], None);
}
