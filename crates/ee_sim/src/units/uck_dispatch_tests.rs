use super::*;

#[test]
fn projection_preserves_ship_height_and_uses_the_seabed_only_when_needed() {
    let mut p = [1., 2., -3.];
    project_ground(4, 0, 0., &mut p, |_, _| unreachable!());
    assert_eq!(p[2], 0.);
    project_ground(0x20, 0, 9., &mut p, |_, _| unreachable!());
    assert_eq!(p[2], 9.);
    project_ground(0xa, 0, 0., &mut p, |_, _| 10.);
    assert_eq!(p[2], 10.);
    project_ground(0xa, 0, 0., &mut p, |_, _| 8.);
    assert_eq!(p[2], 10.);
}

#[test]
fn creation_and_sound_match_each_category() {
    use Creation::*;
    let creation_rows = [Base, Mining, Naval, Space, Building, Submerged];
    let sound_rows = [
        SoundKind::Base,
        SoundKind::Air,
        SoundKind::HelicopterPriest,
        SoundKind::Moving,
        SoundKind::LandPriest,
        SoundKind::Moving,
        SoundKind::Air,
    ];
    let mut class = crate::world::UnitClass::new();
    for (category, &kinds) in EE_UNIT_CLASS_KINDS.iter().enumerate() {
        class.fields.mCategory = category as _;
        assert_eq!(creation_for_class(&class), (class.as_handle(), creation(kinds)));
        assert_eq!(
            creation(kinds),
            creation_rows[[
                0, 0, 4, 0, 2, 0, 0, 0, 0, 0, 5, 0, 0, 0, 2, 0, 0, 0, 2, 4, 0, 2, 2, 0, 1, 4, 0, 5, 0, 0, 4, 0, 3, 0, 0
            ]
            .get(category)
            .copied()
            .unwrap_or(0) as usize]
        );
        assert_eq!(
            sound_kind(kinds),
            sound_rows[[
                0, 0, 0, 6, 0, 0, 0, 3, 0, 0, 0, 0, 0, 4, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 0, 3, 0, 5, 6
            ]
            .get(category)
            .copied()
            .unwrap_or(0) as usize]
        );
    }
}

#[test]
fn creation_matches_all_categories() {
    let bodies = [
        Initializer::Base,
        Initializer::AirAnimal,
        Initializer::Fortress,
        Initializer::Gate,
        Initializer::Helicopter,
        Initializer::HelicopterTransport,
        Initializer::SpaceBuilding,
        Initializer::SpaceTransport,
        Initializer::Building,
        Initializer::Land,
        Initializer::Landable,
        Initializer::Missile,
        Initializer::Naval,
        Initializer::Projectile,
        Initializer::Transport,
    ];
    for (cat, &kinds) in crate::units::kinds::EE_UNIT_CLASS_KINDS.iter().enumerate() {
        let expected = [
            0, 0, 8, 10, 12, 9, 0, 4, 9, 13, 0, 13, 11, 0, 0, 9, 14, 5, 14, 8, 11, 6, 0, 9, 8, 3, 4, 0, 1, 2, 8, 4, 6,
            7, 10,
        ]
        .get(cat)
        .copied()
        .unwrap_or(0) as usize;
        assert_eq!(initializer(kinds), bodies[expected], "category {cat}");
    }
}

#[test]
fn tile_membership_and_priest_media_follow_all_class_categories() {
    use TilePlacement::*;
    for (category, &kinds) in crate::units::kinds::EE_UNIT_CLASS_KINDS.iter().enumerate() {
        let added = [Base, Footprint, OwnTile, Ambient, Resource, Submerged];
        let removed = [Base, Footprint, OwnTile, Ambient];
        assert_eq!(
            tile_placement(kinds, true),
            added[[
                3, 4, 1, 2, 2, 0, 0, 2, 0, 0, 5, 0, 0, 0, 0, 0, 0, 2, 2, 1, 0, 1, 0, 0, 1, 1, 2, 5, 2, 1, 1, 2, 1, 2, 2
            ]
            .get(category)
            .copied()
            .unwrap_or(0) as usize]
        );
        assert_eq!(
            tile_placement(kinds, false),
            removed[[
                3, 3, 1, 2, 2, 0, 0, 2, 0, 0, 2, 0, 0, 0, 0, 0, 0, 2, 2, 1, 0, 1, 0, 0, 1, 1, 2, 2, 2, 1, 1, 2, 1, 2, 2
            ]
            .get(category)
            .copied()
            .unwrap_or(0) as usize]
        );
        assert_eq!(priest_media(kinds), matches!(category, 13 | 14 | 26 | 30));
    }
}
