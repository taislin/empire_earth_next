use super::*;
use crate::units::uc_mock::Mock;

#[test]
fn a_simple_unit_is_created_on_its_tile_and_queued() {
    let mut h = Mock::default().allocating(70);
    let made = create_at_point(&mut h, 1, 50, [3.5, 4.5, 0.0], 3, 4, 9, 0.0);
    assert_eq!(made, 70);
    assert_eq!(h.creation_reads, [(0, 1)]);
    assert_eq!(h.allocations, [(1, 50, Placement::Tile([3, 4]))]);
    assert_eq!(
        h.notices,
        [
            CreationEvent::SimpleCreated(70),
            CreationEvent::Pending { player: 50, unit: 70, place_after: None },
            CreationEvent::Count { unlisted: None },
            CreationEvent::Release(70)
        ]
    );
}

#[test]
fn a_complex_unit_is_grounded_turned_and_levelled_on_the_map() {
    let mut h = Mock::default().complex(1).pitch().allocating(80);
    h.grounded = Some([3.5, 4.5, 2.25]);
    h.projected = Some([3.5, 4.5, 2.]);
    h.leveled = Some(2.5);
    let made = create_at_point(&mut h, 1, 50, [3.5, 4.5, 0.0], 3, 4, 9, 1.0);
    assert_eq!(made, 80);
    assert_eq!(h.pitch_maps, [9]);
    assert!(h.roll_maps.is_empty());
    assert_eq!(h.levels, [2.25]);
    let Placement::Complex { matrix, .. } = h.allocations[0].2 else { panic!() };
    assert_eq!(matrix[2][3], 2.5);
    assert_eq!(h.notices[0], CreationEvent::ComplexCreated(80));
}

#[test]
fn base_create_unit_faces_pi_and_lists_the_shot() {
    let mut h = Mock::default().complex(1).allocating(80).unit_type(UNIT_TYPE_AIRPORT).domains(1);
    h.creation.attached_effect = 5;
    let made = base_create_unit(&mut h, 1, 3, 4, 2, false, 0);
    assert_eq!(made, 80);
    assert_eq!(h.projections[0][..2], [3.5, 4.5]);
    assert_eq!(h.orientation(80).yaw, YAW_PI);
    assert_eq!(h.planet_units, [80]);
    assert!(h.notices.contains(&CreationEvent::Runways { unit: 80, player: 0, foundation: false }));
    assert!(h.notices.contains(&CreationEvent::Attach { unit: 80, effect: 5, keep: false }));
    assert!(h.notices.ends_with(&[CreationEvent::Count { unlisted: Some(80) }, CreationEvent::Release(80)]));
}

#[test]
fn base_create_unit_at_floors_the_point_and_keeps_the_foundation_unloaded() {
    let mut m = GeTransformation::IDENTITY.m;
    m[0][3] = -0.5;
    m[1][3] = 7.25;
    let mut h = Mock::default().complex(0).allocating(70);
    base_create_unit_at(&mut h, 1, m, 2, true, 0);
    assert_eq!(h.allocations[0].2, Placement::Tile([-1, 7]));
    assert!(!h.notices.iter().any(|e| matches!(
        e,
        CreationEvent::ClassMedia { buttons: false, .. } | CreationEvent::Count { unlisted: Some(_) }
    )));
    assert!(h.notices.contains(&CreationEvent::UnitMedia { unit: 70, foundation: true }));
}

#[test]
fn replant_farm_plants_the_eight_plots_around_the_unit() {
    let mut h = Mock::default().tile_size(2).with_coords(10, 20);
    h.farm = Some(0x2a);
    h.takes = true;
    replant_farm(&mut h, 2, 3);
    // the 3x3 grid from (8, 22) by steps of 2; the centre plot (10, 20) is skipped
    assert_eq!(h.spawn_tiles.len(), 8);
    assert_eq!(h.spawn_tiles[0].2, [8, 22]);
    assert_eq!(h.spawn_tiles[0].1, 0);
    assert_eq!(h.moves[0].1, [8, 22]);
    assert!(!h.edits.iter().any(|(_, _, e)| matches!(e, UnitEdit::Transform(_))));
}

#[test]
fn replant_farm_stops_when_the_player_cannot_produce() {
    let mut h = Mock::default().tile_size(1);
    h.takes = true;
    replant_farm(&mut h, 2, 3);
    assert!(h.spawn_tiles.is_empty());
}

#[test]
fn a_wall_farm_turns_its_pieces() {
    let mut h = Mock::default().tile_size(1);
    h.farm = Some(UNIT_TYPE_ROBOTIC_FARM);
    h.takes = true;
    replant_farm(&mut h, 2, 3);
    // the corner pieces (0, 2, 6, 8) are animated; the centre (4) is the unit's own tile
    assert_eq!(h.animations.iter().map(|a| a.1).collect::<Vec<_>>(), [0xb; 4]);
    assert_eq!(h.edits.iter().filter(|(_, _, e)| matches!(e, UnitEdit::Transform(_))).count(), 8);
}

#[test]
fn remains_rise_to_a_minimum_height() {
    let mut h = Mock { remains: 40, human: true, placement: true, ..Default::default() };
    create_remains_unit(&mut h, 1, 2);
    assert_eq!(h.placements[0].flags, [false, false, false, false]);
    assert_eq!(h.placements[0].target, 2);
    assert_eq!(h.spawn_points.len(), 1);
    let (class, creator, m, _) = h.spawn_points[0];
    assert_eq!((class, creator, m[2][3]), (40, 0, 0.3));
}

#[test]
fn a_shot_is_created_where_the_launch_puts_it_and_armed() {
    let mut h = Mock::default().with_tile(1).allocating(90).with_complex(91);
    h.projectile = 30;
    h.attack_goal = 92;
    h.creation.creation_effect = 1;
    h.velocity = 2.5;
    launch_shot(&mut h, 1, 2, 60, [5.0, 6.0, 0.0], 0);
    assert_eq!(h.launch_tags, [TAG_CBLS]);
    assert!(h.notices.contains(&CreationEvent::Attach { unit: 90, effect: 1, keep: false }));
    assert_eq!(h.assigned, [(91, 92)]);
    assert!(h.edits.iter().any(|(_, _, e)| matches!(e, UnitEdit::Velocity(2.5))));
    assert!(h.edits[..h.launches[0].0]
        .iter()
        .any(|&(_, target, edit)| target == 91 && matches!(edit, UnitEdit::Height(_))));
    assert_eq!(h.launches[0].1, 30);
    assert!(h.projections_to_tile.is_empty());
}

#[test]
fn a_carried_cargo_is_launched_instead_of_a_new_shot() {
    let mut h = Mock::default().with_complex(77);
    h.class_by_unit.insert(77, 33);
    h.velocity = 2.5;
    launch_shot(&mut h, 1, 2, 0, [5.0, 6.0, 0.0], 77);
    assert!(!h.projections_to_tile.is_empty());
    assert!(h.spawn_tiles.is_empty());
    assert_eq!(h.launches[0].1, 33);
    assert_eq!(h.attacks.len(), 1);
    assert_eq!(h.assigned, [(77, 77)]);
    assert_eq!(h.owners, [(77, 2)]);
}

#[test]
fn without_a_turret_part_the_turret_launch_is_a_plain_shot() {
    let mut h = Mock::default().with_tile(1);
    h.velocity = 2.5;
    launch_from_turret(&mut h, 1, 2, 0, [1.0, 2.0, 0.0]);
    assert_eq!(h.tag_reads, [2]);
    assert_eq!(h.launch_tags, [TAG_CBLS]);
}

#[test]
fn the_turret_launch_fires_from_the_part() {
    let mut h = Mock::default().allocating(90);
    h.turret = Some(2);
    h.velocity = 2.5;
    launch_from_turret(&mut h, 1, 2, 0, [1.0, 2.0, 0.0]);
    assert_eq!(h.spawn_points[0].1, 2);
    assert_eq!(h.turret_reads, [2]);
    assert_eq!(h.launch_tags, [TAG_CBLT]);
    assert!(h.notices.is_empty());
    assert!(h.edits.iter().any(|(_, _, e)| matches!(e, UnitEdit::Velocity(2.5))));
}

#[test]
fn a_dying_unit_spawns_plays_and_stops() {
    let mut h = Mock { sound_params: [0.5, 0.25, 1.], ..Default::default() };
    h.death_audio = 7;
    h.creation.death_effect = 8;
    unit_died(&mut h, 1, 2);
    assert_eq!(h.death_calls, [(1, 2)]);
    assert!(h.notices.contains(&CreationEvent::Attach { unit: 2, effect: 8, keep: false }));
    assert_eq!(h.sounds_played, [(7, [0.5, 0.25, 1.])]);
    assert_eq!(h.animations, [(2, 4)]);
    assert_eq!(h.path_drops, [(2, h.log.len(), h.edits.len())]);
}

#[test]
fn an_icbm_dies_silently() {
    let mut h = Mock::default().unit_type(i64::from(UNIT_TYPE_CP_ICBM));
    h.wall = true;
    h.death_audio = 7;
    h.creation.death_effect = 8;
    unit_died(&mut h, 1, 2);
    assert!(h.sounds_played.is_empty() && h.notices.is_empty());
    assert!(h.animations.is_empty());
}

#[test]
fn a_safe_location_is_sought_by_computer_players_only() {
    let mut h = Mock { escape: Some([1.0, 2.0]), ..Default::default() };
    find_safe_location(&mut h, 2);
    assert!(h.start_actions.is_empty() && h.path_drops.is_empty());
    let mut h = Mock { computer: true, ..Default::default() };
    h.new_goal_2d = 44;
    h.escape = Some([1.0, 2.0]);
    find_safe_location(&mut h, 2);
    assert_eq!(h.start_actions[0].1, ACTION_PREPARE_TO_MOVE);
    assert_eq!(h.assigned, [(2, 44)]);
}

#[test]
fn a_goalless_unit_walks_to_its_tile_centre() {
    let mut h = Mock::default().with_coords(4, 5).at_height(1.5);
    move_to_tile_centre(&mut h, 2);
    assert_eq!(h.locations_3d[0], [4.5, 5.5, 1.5]);
    h.flying = Some(10.0);
    move_to_tile_centre(&mut h, 2);
    assert_eq!(h.locations_3d[1], [4.5, 5.5, 10.0]);
}

#[test]
fn a_unit_with_a_goal_steps_toward_its_tile_centre() {
    let mut h = Mock::default().with_goal(3).with_coords(4, 5).with_physical([4.5, 4.0, 0.0]);
    move_to_tile_centre(&mut h, 2);
    assert_eq!(h.orientation(2).yaw, 0.0);
    assert_eq!(h.tile_updates, [(2, 1, [4.5, 6.25, 0.0])]);
}

#[test]
fn a_created_unit_is_set_up_in_order() {
    let mut h = Mock::default();
    base_unit_created(&mut h, 1, 2);
    assert_eq!(h.restored, [2]);
    assert_eq!(h.class_actions, [(1, 2, 0, 4)]);
    assert_eq!(h.start_actions[0].1, ACTION_IDLE);
    assert_eq!(
        h.edits,
        [
            (0, 2, UnitEdit::HealDelayFrom(1)),
            (0, 2, UnitEdit::RememberMaxHitPoints),
            (0, 2, UnitEdit::Velocity(0.)),
            (0, 2, UnitEdit::LoadoutFrom(1))
        ]
    );
}

#[test]
fn a_farm_placement_preserves_signed_tile_coordinates() {
    let mut h = Mock::default().tile_size(2).with_coords(-9998, 5);
    h.farm = Some(0x2a);
    h.takes = true;
    replant_farm(&mut h, 2, 3);
    assert_eq!(h.spawn_tiles[0].2, [-10000, 7]);
}

#[test]
fn the_launch_tags_are_ee_combat_tags() {
    // EE_COMBAT_TAG(a, b, c, d) = a | b << 8 | c << 16 | d << 24
    assert_eq!(TAG_CBLS, 0x534c_4243);
    assert_eq!(TAG_CBLT, 0x544c_4243);
}

#[test]
fn transform_chains_are_owned_by_each_launch() {
    let identity = flatten(&GeTransformation::IDENTITY);
    let mut lift = identity;
    lift[11] = 2.0;
    let mut mock =
        Mock { launch_tag: Some(TagChain { point: [0.0, 0.0, 3.0], transforms: vec![lift] }), ..Default::default() };
    let mut first = EeCombatLaunchIn { location: identity, point_count: 1, scale: 1.0, ..Default::default() };
    let result = chained_launch(&mut mock, 1, &mut first, 0, TAG_CBLS, Default::default());
    assert_eq!(result.launch[11], 5.0);
    assert_eq!(first.chain, 1);
    let mut second = EeCombatLaunchIn { location: identity, scale: 1.0, ..Default::default() };
    let result = chained_launch(&mut mock, 1, &mut second, -1, TAG_CBLS, Default::default());
    assert_eq!(result.launch[11], 0.5);
    assert_eq!(second.chain, 0);
}

#[test]
fn tag_offset_applies_child_before_parent() {
    let mut child = GeTransformation::IDENTITY;
    child.m[0][3] = 3.0;
    let mut parent = GeTransformation::IDENTITY;
    parent.m[0][0] = 2.0;
    let chain = TagChain { point: [1.0, -2.0, 5.0], transforms: vec![flatten(&child), flatten(&parent)] };
    assert_eq!(chain.offset(), Ge3DPoint::new(8.0, -2.0, 5.0));
}

#[test]
fn counting_an_unlisted_unit_publishes_it_in_the_same_world() {
    let mut w = crate::World::new();
    let class = w.unit_classes_mut().insert(crate::ids::ClassId::new(2), crate::world::UnitClass::new());
    let (id, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
    w.units_mut().get_mut(id).unwrap().rts.mUnitID = u32::MAX;
    count_unit(&mut w, class, None);
    assert!(!w.units().get(id).unwrap().rts.mInUnitStore);
    count_unit(&mut w, class, Some(unit));
    assert!(w.units().get(id).unwrap().rts.mInUnitStore);
    assert_eq!(w.unit_classes().by_handle(class).unwrap().fields.mNumUnits, 2);
    w.with_unit_store_ctx(|s, _| assert_eq!(s.unlisted_objects(), [unit]));
}

#[test]
fn remains_resolve_the_original_class_size_and_live_players_kind() {
    use crate::ids::{ClassId, PlayerId};
    use crate::units::player_kind::EeUnitsPlayerKindTag;
    use crate::world::{player::Player, Unit, UnitClass};
    let mut w = crate::World::new();
    let source = ClassId::new(4);
    let target = ClassId::new(5);
    let mut class = UnitClass::new();
    class.links.mRemainsClass = Some(target);
    class.fields.mTileSize = 3;
    let handle = w.unit_classes_mut().insert(source, class);
    let id = PlayerId::new(1).unwrap();
    let mut player = Box::new(Player::new());
    player.kind.mKind = EeUnitsPlayerKindTag::Human;
    w.set_player(id, player);
    let mut u = Box::new(Unit::new(true));
    u.rts.mPlayer = Some(id);
    u.rts.mTileX = -1;
    u.rts.mTileY = 5;
    u.physical_model.location.m[0][3] = 3.75;
    let (_, unit) = w.units_mut().insert(u, true);
    let query = crate::units::unit_queries::UnitQueries { class: handle, unit };
    assert!(query.resolve(&w).dispatch().unwrap().remains().is_none());
    let other = w.unit_classes_mut().insert(target, UnitClass::new());
    let site = query.resolve(&w).dispatch().unwrap().remains().unwrap();
    assert_eq!((site.class, site.tile, site.size), (other, [-1, 5], 3));
    assert_eq!(site.transform.m[0][3], 3.75);
    assert!(site.human);
    let no_unit = crate::units::unit_queries::UnitQueries { class: handle, unit: 0 };
    let missing = no_unit.resolve(&w).dispatch().unwrap().remains().unwrap();
    assert!(!missing.human);
    assert_eq!(missing.tile, [0; 2]);
    assert_eq!(missing.transform.m, GeTransformation::IDENTITY.m);
}

#[test]
fn shot_resolves_launcher_projectile_and_source_separately_then_rechecks_special() {
    use crate::ids::{ClassId, PlayerId, StatsHandle};
    use crate::units::step::UnitStep;
    use crate::world::{Player, Unit, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let owner = PlayerId::new(1).unwrap();
    let mut player = Box::new(Player::new());
    player.rts.mPlayerID = 4;
    world.set_player(owner, player);
    let fallback = world.unit_classes_mut().insert(ClassId::new(0), UnitClass::new());
    let source = ClassId::new(4);
    let mut base = UnitClass::new();
    base.fields.mUnitType = UNIT_TYPE_SP15_CAPITAL_SHIP;
    world.unit_classes_mut().insert(source, base);
    let bomb = ClassId::new(5);
    let mut warhead = UnitClass::new();
    warhead.fields.mCategory = CATEGORY_BOMB as u32;
    let projectile = world.unit_classes_mut().insert(bomb, warhead);
    let mut launcher = UnitClass::new();
    launcher.fields.mCategory = CATEGORY_BUILDING as u32;
    launcher.fields.mHasSpecialAttack = true;
    launcher.links.mProjectileClass = Some(bomb);
    let class = world.unit_classes_mut().insert(ClassId::new(6), launcher);
    let mut stats = UnitClassUpgrade::new(Some(source));
    stats.fields.mScale = 0.75;
    let mut unit = Box::new(Unit::new(true));
    unit.rts.mPlayer = Some(owner);
    unit.unit.mUnitClass = Some(source);
    unit.unit.mStats = StatsHandle::from_u64(world.register_upgrade(stats));
    unit.complex.mWeaponTagPoint = 3;
    unit.physical_model.location.m[1][3] = 3.25;
    let (key, handle) = world.units_mut().insert(unit, true);
    let shot = UnitStep::new(&mut world, handle, false).shot(class);
    assert_eq!(shot.projectile, projectile);
    assert_eq!(shot.unit_type, UNIT_TYPE_SP15_CAPITAL_SHIP);
    assert!(shot.has_special && shot.bomb && shot.building && !shot.special);
    assert_eq!((shot.scale, shot.tag, shot.location.m[1][3]), (0.75, 3, 3.25));
    assert_eq!(UnitStep::new(&mut world, handle, false).special_shot(true), SpecialShot::Ordinary);
    world.units_mut().get_mut(key).unwrap().complex.mIsSpecialAttack = true;
    assert_eq!(UnitStep::new(&mut world, handle, false).special_shot(false), SpecialShot::Special);
    assert_eq!(
        UnitStep::new(&mut world, handle, false).special_shot(true),
        SpecialShot::Flaming { class: fallback, player: 4 }
    );
    let power = crate::tech_consts::EECivPowerID::kCivPowerFlamingArrows as i32;
    let index = (power - crate::tech::civ::POWER_FIRST) as usize;
    world.tech_mut().civ_mut().powers.resize(index + 1, Default::default());
    world.tech_mut().civ_mut().powers[index] =
        crate::tech::civ::EeTechCivPower { mID: power, mUnitType: 5, ..Default::default() };
    assert_eq!(
        UnitStep::new(&mut world, handle, false).special_shot(true),
        SpecialShot::Flaming { class: projectile, player: 4 }
    );
}

#[test]
fn death_spawn_takes_the_containers_position_but_the_dying_units_owner() {
    use crate::ids::{ClassId, PlayerId};
    use crate::world::{Player, Unit, UnitClass};
    let mut world = crate::World::new();
    let mut source = UnitClass::new();
    source.links.mDeathSpawnClass = Some(ClassId::new(3));
    let class = world.unit_classes_mut().insert(ClassId::new(2), source);
    let id = PlayerId::new(1).unwrap();
    let mut player = Box::new(Player::new());
    player.rts.mPlayerID = 6;
    world.set_player(id, player);
    let mut container = Box::new(Unit::new(true));
    container.rts.mTileX = 42;
    container.physical_model.location.m[1][3] = 18.0;
    let (carrier, _) = world.units_mut().insert(container, true);
    let mut unit = Box::new(Unit::new(true));
    unit.rts.mPlayer = Some(id);
    unit.rts.mTileX = -4;
    unit.complex.mContainer = Some(carrier);
    let (_, u) = world.units_mut().insert(unit, true);
    let query = crate::units::unit_queries::UnitQueries { class, unit: u };
    assert!(query.resolve(&world).dispatch().unwrap().spawn().is_none());
    let target = world.unit_classes_mut().insert(ClassId::new(3), UnitClass::new());
    let spawned = query.resolve(&world).dispatch().unwrap().spawn().unwrap();
    assert_eq!((spawned.class, spawned.tile[0], spawned.position[1], spawned.owner), (target, 42, 18., Some(6)));
    world.units_mut().remove(carrier);
    world.units_mut().insert(Box::new(Unit::new(true)), true);
    assert_eq!(query.resolve(&world).dispatch().unwrap().spawn().unwrap().tile[0], -4);
}

#[test]
fn pending_and_placement_own_distinct_holders_in_the_creation_world() {
    let mut w = crate::World::new();
    let id = crate::ids::PlayerId::new(1).unwrap();
    let mut p = Box::new(crate::world::Player::new());
    p.lists = Some(Box::default());
    w.set_player(id, p);
    let player = w.player_handle(id);
    let (key, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (other, second) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let start = w.units().holders(key).unwrap();
    let before = w.units().holders(other).unwrap();
    add_pending(&mut w, player, unit, None);
    add_pending(&mut w, player, second, Some(0));
    assert_eq!(w.units().holders(key), Some(start + 1));
    assert_eq!(w.units().holders(other), Some(before + 2));
    assert_eq!(w.active_lists.placements, [(second, 0)]);
    let lists = w.player(id).unwrap().lists.as_deref().unwrap();
    assert_eq!(lists[crate::units::player_lists::PlayerList::Pending], [unit, second]);
}
