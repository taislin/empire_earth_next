use super::*;

#[test]
fn priest_update_uses_the_live_foundation_and_freezes_the_original_frame() {
    let world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    let mut class = crate::world::UnitClass::new();
    class.fields.mCategory = 0x1e;
    unit.rts.mUnitID = 83;
    for (foundation, hp, physics, expected) in [
        (true, 1, 1, Update::None),
        (true, 1, 2, Update::Priest),
        (true, 0, 0, Update::Priest),
        (false, 1, 0, Update::Priest),
    ] {
        unit.physical_model.frame = 0xffff_fffb;
        unit.unit.mHitPoints = hp;
        unit.complex.mIsFoundation = foundation;
        unit.complex.mCurrentPhysicsAction = physics;
        let step = ClassUpdate::read(&world, &unit, &class);
        unit.physical_model.frame = 1;
        assert_eq!(step.update, expected);
        assert_eq!(step.class, class.as_handle());
        assert_eq!((step.target.unit, step.target.id, step.target.frame), (unit.as_handle(), 83, 0xffff_fffb));
    }
}

#[test]
fn building_update_reads_its_own_calamities_after_dispatch() {
    let world = crate::World::new();
    let other = crate::World::new();
    let unit = Box::new(crate::world::Unit::new(true));
    let mut class = crate::world::UnitClass::new();
    class.fields.mCategory = 2;
    let step = ClassUpdate::read(&world, &unit, &class);
    assert_eq!(step.update, Update::Sequence(UpdateSequence::Building));
    other.shared.environment.calamities.add_active(9, 0x17);
    assert!(!step.calamities.is_active(0x17));
    world.shared.environment.calamities.add_active(7, 0x17);
    assert!(step.calamities.is_active(0x17));
    world.shared.environment.calamities.remove_active(0);
    assert!(!step.calamities.is_active(0x17));
}

#[test]
fn class_effects_keep_derived_class_exceptions() {
    use Effect::*;
    let effects = [
        None, None, Dock, Catalina, Naval, Land, Naval, None, Land, Projectile, None, Projectile, Trail, Naval, Naval,
        Land, Naval, None, Naval, Dock, Naval, Naval, Naval, Land, Dock, Dock, None, Naval, None, None, Dock, None,
        None, Naval, None,
    ];
    for (category, &kinds) in EE_UNIT_CLASS_KINDS.iter().enumerate() {
        assert_eq!(effect_for(kinds), effects.get(category).copied().unwrap_or(Effect::None));
    }
}

#[test]
fn arrival_and_room_use_the_most_specific_transport() {
    let arrival_for = |k| arrival_for(k, |animal| animal, || unreachable!());
    assert_eq!(arrival_for(class_kinds_of(0x1c)), Arrival::Decided(true));
    assert_eq!(arrival_for(class_kinds_of(3)), Arrival::Decided(false));
    assert_eq!(arrival_for(class_kinds_of(0x12)), Arrival::Transport);
    assert_eq!(arrival_for(EE_CLASS_KIND_NAVAL), Arrival::Naval);
    assert!(room_for(EE_CLASS_KIND_LAND_TRANSPORT, || unreachable!()));
    assert!(!room_for(class_kinds_of(0x1d), || false));
    assert!(room_for(class_kinds_of(0x1d), || true));
    assert!(!room_for(EE_CLASS_KIND_LAND, || unreachable!()));
}

#[test]
fn action_and_update_match_original_class_priorities() {
    let actions = [
        Action::Sequence(ActionSequence::Base),
        Action::Sequence(ActionSequence::Base),
        Action::Sequence(ActionSequence::Building),
        Action::Sequence(ActionSequence::Airplane),
        Action::Sequence(ActionSequence::Naval),
        Action::Sequence(ActionSequence::Land),
        Action::Sequence(ActionSequence::Citizen),
        Action::Sequence(ActionSequence::Helicopter),
        Action::Sequence(ActionSequence::Land),
        Action::Projectile,
        Action::Sequence(ActionSequence::SubmergedNaval),
        Action::Projectile,
        Action::Missile,
        Action::Sequence(ActionSequence::BasicPriest),
        Action::Sequence(ActionSequence::BasicPriest),
        Action::Sequence(ActionSequence::Land),
        Action::Sequence(ActionSequence::Base),
        Action::Sequence(ActionSequence::HelicopterTransport),
        Action::Sequence(ActionSequence::Base),
        Action::Sequence(ActionSequence::Building),
        Action::Missile,
        Action::Sequence(ActionSequence::Building),
        Action::Sequence(ActionSequence::Citizen),
        Action::Sequence(ActionSequence::Land),
        Action::Sequence(ActionSequence::MiningBuilding),
        Action::Sequence(ActionSequence::Gate),
        Action::Sequence(ActionSequence::HelicopterPriest),
        Action::Sequence(ActionSequence::SubmergedNaval),
        Action::Sequence(ActionSequence::AirAnimal),
        Action::Sequence(ActionSequence::Base),
        Action::Sequence(ActionSequence::BuildingPriest),
        Action::Sequence(ActionSequence::Spaceship),
        Action::Sequence(ActionSequence::Building),
        Action::Sequence(ActionSequence::Base),
        Action::Sequence(ActionSequence::PlanetSpaceship),
    ];
    let updates = [
        Update::Sequence(UpdateSequence::Ambient),
        Update::None,
        Update::Sequence(UpdateSequence::Building),
        Update::Sequence(UpdateSequence::Landable),
        Update::Sequence(UpdateSequence::Naval),
        Update::Sequence(UpdateSequence::Land),
        Update::Sequence(UpdateSequence::LandCitizen),
        Update::Sequence(UpdateSequence::Helicopter),
        Update::Sequence(UpdateSequence::Land),
        Update::Projectile,
        Update::Sequence(UpdateSequence::SubmergedNaval),
        Update::Bomb,
        Update::Missile,
        Update::Sequence(UpdateSequence::BasicPriest),
        Update::Sequence(UpdateSequence::BasicPriest),
        Update::Sequence(UpdateSequence::Land),
        Update::Sequence(UpdateSequence::LandTransport),
        Update::Sequence(UpdateSequence::HelicopterTransport),
        Update::Sequence(UpdateSequence::Transport),
        Update::Sequence(UpdateSequence::Building),
        Update::Torpedo,
        Update::Sequence(UpdateSequence::NavalBuilding),
        Update::Sequence(UpdateSequence::NavalCitizen),
        Update::Sequence(UpdateSequence::Land),
        Update::Sequence(UpdateSequence::MiningBuilding),
        Update::Sequence(UpdateSequence::Gate),
        Update::Sequence(UpdateSequence::BasicPriest),
        Update::Sequence(UpdateSequence::SubmergedNaval),
        Update::Sequence(UpdateSequence::AirAnimal),
        Update::Sequence(UpdateSequence::Fortress),
        Update::Priest,
        Update::Sequence(UpdateSequence::Spaceship),
        Update::Sequence(UpdateSequence::SpaceBuilding),
        Update::Sequence(UpdateSequence::Transport),
        Update::Sequence(UpdateSequence::Landable),
    ];
    for (i, &k) in EE_UNIT_CLASS_KINDS.iter().enumerate() {
        assert_eq!(&action_for(k), actions.get(i).unwrap_or(&Action::Sequence(ActionSequence::Base)));
        assert_eq!(&update_for(k), updates.get(i).unwrap_or(&Update::None));
    }
}

#[test]
fn unclassified_units_use_the_base_action_without_a_frame_update() {
    for mask in [0, 1 << 63] {
        assert_eq!(action_for(mask), Action::Sequence(ActionSequence::Base));
        assert_eq!(update_for(mask), Update::None);
    }
}
