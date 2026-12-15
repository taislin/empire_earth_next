use super::*;
use crate::units::cu_records::{ClassField, Link, Query, Trace};
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, c, f), its answer from `answers` keyed by (op, a, b) (0 else);
/// `sequences` answer each ask of (op, a, b) in turn.
#[derive(Default)]
struct Mock {
    templates: Vec<usize>,
    contacts_taken: Vec<u64>,
    log: Vec<(Trace, u64, i64, i64, [f32; 4])>,
    answers: BTreeMap<(Trace, u64, i64), i64>,
    sequences: BTreeMap<(Trace, u64, i64), Vec<i64>>,
}

impl Mock {
    fn answer(mut self, op: Trace, a: u64, b: i64, value: i64) -> Self {
        self.answers.insert((op, a, b), value);
        self
    }
    fn sequence(mut self, op: Trace, a: u64, b: i64, values: &[i64]) -> Self {
        self.sequences.insert((op, a, b), values.to_vec());
        self
    }
    fn count(&self, op: Trace) -> usize {
        self.log.iter().filter(|e| e.0 == op).count()
    }
    fn asked(&self, op: Trace, a: u64, b: i64) -> bool {
        self.log.iter().any(|e| e.0 == op && e.1 == a && e.2 == b)
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
}

impl CuHost for Mock {
    fn effect_origin(&mut self, _: u64) -> Option<[f32; 2]> {
        Some([2.0, -0.5])
    }
    fn affecting_effects(&mut self, _: u64) -> Option<crate::tech::area_records::AreaLinks> {
        Some(crate::tech::area_records::AreaLinks {
            records: Default::default(),
            items: (1..=3).filter_map(crate::ids::AreaEffectHandle::from_raw).collect(),
        })
    }
    fn affecting_template(
        &mut self,
        _records: &crate::tech::area_records::AreaRecords,
        effect: crate::ids::AreaEffectHandle,
    ) -> (i32, Option<crate::ids::AreaGraphicHandle>) {
        self.templates.push(effect.raw());
        let (kind, graphic) = [(1, 42), (3, 0), (3, 99)][effect.raw() - 1];
        (kind, crate::ids::AreaGraphicHandle::from_raw(graphic))
    }

    fn take_contacts(&mut self, unit: u64) -> Vec<u64> {
        self.contacts_taken.push(unit);
        Vec::new()
    }

    fn record(&mut self, op: Trace, _unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
        self.log.push((op, a, b, c, *f));
        if let Some(values) = self.sequences.get_mut(&(op, a, b)) {
            if !values.is_empty() {
                return values.remove(0);
            }
        }
        *self.answers.get(&(op, a, b)).unwrap_or(&0)
    }
}

const U: u64 = 1;

#[test]
fn the_condition_target_is_kept_while_it_attacks_in_reach() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::LastAttacker), 0, 0, 20)
        .answer(Trace::AttackGoalOf, 20, 0, 21)
        .answer(Trace::AttackTargetIsThis, 21, 0, 1)
        .answer(Trace::InReachOf, 20, 0, 1);
    assert_eq!(condition_target(&mut h, U), 20);
    assert_eq!(h.count(Trace::LineFromBlocked), 1);
    // out of reach: forgotten
    let mut h = Mock::default()
        .sequence(Trace::Read(Query::LastAttacker), 0, 0, &[20, 20, 0])
        .answer(Trace::AttackGoalOf, 20, 0, 21)
        .answer(Trace::AttackTargetIsThis, 21, 0, 1);
    assert_eq!(condition_target(&mut h, U), 0);
    assert!(h.asked(Trace::Dereference, 20, 0));
    assert_eq!(h.count(Trace::Link(Link::LastAttacker)), 1);
}

#[test]
fn a_ground_attack_covering_the_unit_keeps_its_attacker() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::LastAttacker), 0, 0, 20)
        .answer(Trace::GroundGoalOf, 20, 0, 22)
        .answer(Trace::LocationX, 0, 0, bits(3.0))
        .answer(Trace::LocationY, 0, 0, bits(4.0))
        .answer(Trace::PeerFloat(FloatField::AreaEffect), 20, 0, bits(5.0));
    assert_eq!(condition_target(&mut h, U), 20);
}

#[test]
fn replace_unit_swaps_the_cargo_and_the_part() {
    let (old, new) = (30u64, 31u64);
    let mut h = Mock::default()
        .answer(Trace::Read(Query::CargoCount), 0, 0, 2)
        .answer(Trace::Read(Query::Cargo(0)), 0, 1, old as i64)
        .answer(Trace::Peer(Query::Container), new, 0, 40)
        .answer(Trace::Read(Query::PreviousPart), 0, 0, old as i64);
    replace_unit(&mut h, U, old, new);
    assert!(h.asked(Trace::CargoDereferenceAt, 0, 1));
    assert!(h.asked(Trace::Link(Link::CargoAt(0)), new, 1));
    assert!(h.asked(Trace::Dereference, 40, 0));
    assert_eq!(h.count(Trace::ReferenceUnit), 1);
    assert!(h.asked(Trace::LinkPartTo, new, 0));
    assert_eq!(h.count(Trace::DeactivateThis), 1);
}

#[test]
fn replace_units_skips_empty_swaps_and_stops_if_a_goal_changes() {
    let mut h = Mock::default()
        .answer(Trace::GoalQueueCount, 0, 0, 1)
        .answer(Trace::QueueGoalCount, 0, 0, 1)
        .answer(Trace::QueueGoalAt, 0, 0, 42)
        .sequence(Trace::GoalChanged, 42, 0, &[0, 1]);
    replace_units(&mut h, U, &[]);
    assert!(h.log.is_empty());
    let pairs = [(0, 10), (u64::MAX, 20), (30, 40)];
    replace_units(&mut h, U, &pairs);
    let replaced: Vec<_> =
        h.log.iter().filter(|e| e.0 == Trace::GoalReplace).map(|e| (e.2 as u64, e.3 as u64)).collect();
    assert_eq!(replaced, pairs[..2]);
}

#[test]
fn replace_units_renames_the_build_targets_once_using_the_first_match() {
    let mut h = Mock::default()
        .sequence(Trace::Read(Query::TargetCount), 0, 0, &[2, 1, 0])
        .sequence(Trace::Read(Query::BuildTarget(0)), 0, 0, &[60, 61])
        .answer(Trace::Peer(Query::Valid), 60, 0, 1)
        .answer(Trace::Peer(Query::Valid), 61, 0, 1);
    replace_units(&mut h, U, &[(60, 70), (60, 71), (70, 72)]);
    let added: Vec<u64> = h.log.iter().filter(|e| e.0 == Trace::AddBuildTargetUnit).map(|e| e.1).collect();
    assert_eq!(added, [70, 61]);
}

#[test]
fn the_sight_moves_or_is_added_and_removed() {
    let mut h = Mock::default().answer(Trace::SightReady, 0, 0, 1).answer(Trace::Read(Query::HitPoints), 0, 0, 5);
    sight_moved(&mut h, U, 2, 3, 4, 5);
    let m = h.log.iter().find(|e| e.0 == Trace::MoveSightCircle).unwrap();
    assert_eq!(m.4, [2.5, 3.5, 4.5, 5.5]);
    let mut h = Mock::default().answer(Trace::SightReady, 0, 0, 1);
    sight_moved(&mut h, U, OFF_MAP, OFF_MAP, 4, 5);
    assert_eq!(h.ops(), [Trace::Read(Query::Class(ClassField::TileSize)), Trace::SightReady, Trace::SightOn]);
    // a dead unit: on at the new tile, off at the old
    let mut h = Mock::default().answer(Trace::SightReady, 0, 0, 1);
    sight_moved(&mut h, U, 2, 3, 4, 5);
    assert_eq!(&h.ops()[2..], [Trace::Read(Query::HitPoints), Trace::SightOn, Trace::SightOff]);
}

#[test]
fn a_closed_gate_lets_only_friends_and_trojans_pass() {
    use crate::ids::{ActionHandle, ClassId, PlayerId};
    use crate::world::{Player, Unit, UnitClass};
    let command = Box::new(crate::units::script::Action::new(ACTION_CLOSED as u32));
    let mut world = crate::World::new();
    let mut add = |index: u8| {
        let player = PlayerId::new(index).unwrap();
        let mut owner = Box::new(Player::new());
        owner.rts.mPlayerID = u32::from(index);
        owner.saved.mEnemies[2] = 1;
        world.set_player(player, owner);
        let class = ClassId::new(u16::from(index));
        world.unit_classes_mut().insert(class, UnitClass::new());
        let mut record = Box::new(Unit::new(true));
        record.rts.mPlayer = Some(player);
        record.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        record.unit.mUnitClass = Some(class);
        record.unit.mHitPoints = 10;
        let (id, handle) = world.units_mut().insert(record, true);
        (id, handle, class)
    };
    let (gate, friend, gate_class) = add(1);
    let (_, enemy, other_class) = add(2);
    world.class_mut(gate_class).unwrap().fields.mCategory = CATEGORY_GATE as u32;
    let owner = world.units_mut().get_mut(gate).unwrap();
    owner.complex.mCommand = ActionHandle::from_raw(std::ptr::from_ref(command.as_ref()) as usize);
    let pass = |world: &crate::World, other| {
        is_passable_by(world, world.units().get(gate).unwrap(), world.class(gate_class), other)
    };
    assert!(pass(&world, friend));
    assert!(!pass(&world, enemy));
    assert!(!pass(&world, 0));
    world.class_mut(other_class).unwrap().fields.mUnitType = UNIT_TYPE_X04_TROJAN_HORSE as u32;
    assert!(pass(&world, enemy));
    world.units_mut().get_mut(gate).unwrap().complex.mIsLocked = true;
    assert!(!pass(&world, friend));
    assert!(pass(&world, enemy));
    world.units_mut().get_mut(gate).unwrap().complex.mIsDisabled = true;
    assert!(!pass(&world, enemy));
    world.units_mut().get_mut(gate).unwrap().complex.mDisabledReason = 0x1a;
    assert!(pass(&world, enemy));
    let class = world.class_mut(gate_class).unwrap();
    class.fields.mCategory = 0;
    class.fields.mBlocksTile = true;
    assert!(!pass(&world, friend));
    world.units_mut().get_mut(gate).unwrap().complex.mIsFoundation = true;
    assert!(pass(&world, friend));
}

#[test]
fn the_reach_of_a_ranged_unit_is_its_range_on_its_continent() {
    let mut h = Mock::default().answer(Trace::ReadFloat(FloatField::Range), 0, 0, bits(3.0)).answer(
        Trace::DistanceSquaredToTile,
        0,
        4,
        bits(9.0),
    );
    assert!(can_reach_tile(&mut h, U, 4, 4));
    let mut h = Mock::default().answer(Trace::ReadFloat(FloatField::Range), 0, 0, bits(3.0)).answer(
        Trace::DistanceSquaredToTile,
        0,
        4,
        bits(9.5),
    );
    assert!(!can_reach_tile(&mut h, U, 4, 4));
    // a ballistic unit needs its pitch
    let mut h = Mock::default()
        .answer(Trace::Read(Query::ProjectileClass), 0, 0, 80)
        .answer(Trace::Read(Query::SelectedClass(0, ClassField::Category)), 80, 0, CATEGORY_BOMB)
        .answer(Trace::BallisticPitch, 0, 0, 1);
    assert!(can_reach_tile(&mut h, U, 4, 4));
    assert!(h.log.iter().any(|e| e.0 == Trace::LineBlocked && e.1 != 0 && e.2 == 4));
}

#[test]
fn an_air_unit_is_on_another_continent_when_it_cannot_get_there() {
    let mut h = Mock::default().answer(Trace::Read(Query::Class(ClassField::Domains)), 0, 0, MOVEMENT_AIR);
    assert!(is_on_other_continent(&mut h, U, 1, 2));
    let mut h = Mock::default().answer(Trace::IsSpaceMap, 0, 0, 1).answer(Trace::ContinentNonSpace, 0, 0, 3).answer(
        Trace::TileContinentNonSpace,
        0,
        1,
        4,
    );
    assert!(is_on_other_continent(&mut h, U, 1, 2));
}

#[test]
fn a_large_unit_looks_for_a_tile_of_its_kind() {
    let mut h = Mock::default()
        .answer(Trace::Peer(Query::Class(ClassField::TileSize)), U, 0, 2)
        .answer(Trace::Peer(Query::TileX), U, 0, 10)
        .answer(Trace::Peer(Query::TileY), U, 0, 10)
        .answer(Trace::Read(Query::TileX), 0, 0, 10)
        .answer(Trace::Read(Query::TileY), 0, 0, 10)
        .answer(Trace::MapSize, 0, 0, 100)
        .answer(Trace::MapSize, 0, 1, 100)
        .answer(Trace::ContinentId, 0, 10, 7)
        .answer(Trace::ContinentById, 0, 7, 90)
        .answer(Trace::ContinentCategory, 90, 0, 1);
    // the first tile of x 10 (y from 9) on a land continent
    assert_eq!(find_area_tile(&mut h, U, true, 1), (10, 9));
    // a one-tile unit keeps its tile
    let mut h = Mock::default().answer(Trace::Peer(Query::TileX), U, 0, 3).answer(Trace::Peer(Query::TileY), U, 0, 4);
    assert_eq!(find_area_tile(&mut h, U, true, 1), (3, 4));
}

#[test]
fn the_nearest_town_is_the_containing_one_or_the_closest() {
    use crate::astar::cm::EeAStarCmTable;
    use crate::astar::hull::EeHullPoint;
    use crate::astar::objects::{free_object, new_object, with_area};
    use crate::units::host::GameHost;

    let town = |x| {
        let t = new_object(EeAStarCmTable::RectangleAreas);
        let p = EeHullPoint::new;
        with_area(t, |area, _| area.set_hull(&[p(x, 0), p(x + 4, 0), p(x + 4, 4), p(x, 4)])).unwrap();
        t
    };
    let towns = [town(1), town(9), town(15)];
    let mut h =
        Mock::default().answer(Trace::Read(Query::TownCount), 0, 0, 3).answer(Trace::Read(Query::TileY), 0, 0, 2);
    for (i, t) in towns.iter().enumerate() {
        h = h.answer(Trace::Read(Query::TownAt(0)), 0, i as i64, *t as i64);
    }
    for (x, expected) in [(8, 1), (11, 1), (7, 0), (17, 2)] {
        h = h.answer(Trace::Read(Query::TileX), 0, 0, x);
        assert_eq!(find_nearest_town(&mut h, U), towns[expected]);
        assert_eq!(find_nearest_town_with_capture(&mut h, U, GameHost::for_sweep(()).town_capture), towns[expected]);
    }
    for t in towns {
        free_object(t);
    }
}

#[test]
fn a_move_refreshes_the_contacts_and_the_swim_animation() {
    let mut h = Mock::default()
        .answer(Trace::FloorCoordinate, 0, bits(3.5), 3)
        .answer(Trace::Read(Query::Collidable), 0, 0, 1)
        .answer(Trace::HasSwimAnimation, 0, 0, 1)
        .answer(Trace::Read(Query::Animation), 0, 0, ANIMATION_WALK);
    move_to_location(&mut h, U, 3.5, 0.0, true);
    assert!(h.asked(Trace::MoveToUpdate, 1, 3));
    assert_eq!(h.contacts_taken, [U]);
    assert!(h.asked(Trace::SetAnimationState, 0, ANIMATION_SWIM));
}

#[test]
fn growth_scales_the_model_and_keeps_a_minimum_radius() {
    let mut h = Mock::default()
        .answer(Trace::ReadFloat(FloatField::Scale), 0, 0, bits(2.0))
        .answer(Trace::ReadFloat(FloatField::InnerSphere), 0, 0, bits(0.5))
        .answer(Trace::ReadFloat(FloatField::Growth), 0, 0, bits(0.05))
        .answer(Trace::ReadFloat(FloatField::Radius), 0, 0, bits(0.025));
    set_growth(&mut h, U, 0.05);
    assert!(h.asked(Trace::SetModelScale, 0, bits(2.0 * 0.05)));
    assert!(h.asked(Trace::SetCollisionRadius, 0, bits(0.5 * 0.05)));
    assert!(h.asked(Trace::SetCollisionRadius, 0, bits(0.05)));
    let mut h = Mock::default().answer(Trace::ReadFloat(FloatField::Growth), 0, 0, bits(1.0));
    set_growth(&mut h, U, 1.0);
    assert_eq!(h.count(Trace::SetGrowth), 0);
}

#[test]
fn the_squadron_goals_are_cloned_past_the_first() {
    let mut h = Mock::default().answer(Trace::GoalClone, 9, 0, 10).answer(Trace::QueuedGoal, 0, 2, 1);
    queue_squadron_goals(&mut h, U, 9, false);
    assert!(h.asked(Trace::SetGoal, 9, 0));
    assert!(h.asked(Trace::QueueGoal, 10, 2));
    assert_eq!(h.count(Trace::GoalClone), 2);
    let mut h = Mock::default().answer(Trace::HasParatroopers, 0, 0, 1);
    set_squadron_goals(&mut h, U, 9, true);
    assert_eq!(h.count(Trace::ClearGoalQueue), 4);
    assert_eq!(h.count(Trace::GoalClone), 4);
}

#[test]
fn the_area_effects_use_the_largest_radius() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Built), 0, 0, 1)
        .answer(Trace::Read(Query::PlayerId), 0, 0, 3)
        .sequence(Trace::GeneratedCount, 0, 0, &[2, 2, 2, 2])
        .answer(Trace::AreaEffectRadius, 0, 0, bits(4.0))
        .answer(Trace::AreaEffectRadius, 0, 1, bits(6.0));
    assert_eq!(
        collection(&mut h, U),
        Some(area_collect::Collection {
            source: U,
            radius: 6.,
            point: ee_base::math::types::Ge2DPoint { x: 2., y: -0.5 },
            player: 3,
        })
    );
}

#[test]
fn the_build_queue_pops_past_invalid_units() {
    let mut h = Mock::default()
        .sequence(Trace::Read(Query::TargetCount), 0, 0, &[2, 1])
        .sequence(Trace::Read(Query::BuildTarget(0)), 0, 0, &[60, 61])
        .answer(Trace::Peer(Query::Valid), 61, 0, 1);
    assert_eq!(pop_build_target(&mut h, U), 61);
    assert_eq!(h.count(Trace::Dereference), 2);
}

#[test]
fn fanaticism_costs_hit_points_but_leaves_one() {
    let mut h =
        Mock::default().answer(Trace::FanaticismCost, 0, 0, bits(0.99)).answer(Trace::Read(Query::HitPoints), 0, 0, 50);
    go_fanatic(&mut h, U);
    assert!(h.asked(Trace::SetHitPoints, 0, 1));
    let mut h =
        Mock::default().answer(Trace::FanaticismCost, 0, 0, bits(0.5)).answer(Trace::Read(Query::HitPoints), 0, 0, 50);
    go_fanatic(&mut h, U);
    assert!(h.asked(Trace::SetHitPoints, 0, 25));
    assert!(h.asked(Trace::SetTinted, 0, 1));
}

#[test]
fn links_move_their_references() {
    let mut h = Mock::default().answer(Trace::Read(Query::Blocking), 0, 0, 5);
    set_link(&mut h, U, 6, Query::Blocking, Link::BlockingUnit);
    assert_eq!(
        h.ops(),
        [
            Trace::Read(Query::Blocking),
            Trace::Dereference,
            Trace::Link(Link::BlockingUnit),
            Trace::Link(Link::BlockingUnit),
            Trace::ReferenceOther
        ]
    );
    let mut h = Mock::default().answer(Trace::Read(Query::Holder), 0, 0, 6);
    set_holder(&mut h, U, 6);
    assert_eq!(h.log.len(), 1);
    let mut h = Mock::default().answer(Trace::Read(Query::FindHeld(0)), 7, 0, 2);
    assert!(release_held(&mut h, U, 7));
    assert!(h.asked(Trace::SetRemoveHeld, 0, 2));
}

#[test]
fn a_high_shot_uses_the_last_timer_and_does_not_write_to_a_replacement() {
    use crate::combat::world::ReloadSource;
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mReloadTime = 1250;
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    unit.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
    unit.complex.mReloadTimer = 1;
    let (key, handle) = world.units_mut().insert(unit, false);
    assert!(Reload::prepare(UnitStep::new(&mut world, handle, false), ReloadSource::Expired, || panic!(
        "early table read"
    ))
    .is_none());
    world.units_mut().get_mut(key).unwrap().complex.mReloadTimer = 0;
    let first =
        Reload::prepare(UnitStep::new(&mut world, handle, false), ReloadSource::Expired, || (0.5, 1.5)).unwrap();
    assert_eq!(first.time, 1250);
    Change::ReloadTimer { owner: first.owner, timer: 1001 }.apply(&mut world, handle);
    let second =
        Reload::prepare(UnitStep::new(&mut world, handle, false), ReloadSource::HighShot, || panic!("cached")).unwrap();
    assert_eq!(second.time, 1502);
    world.units_mut().remove(key);
    let (replacement, next) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    Change::ReloadTimer { owner: second.owner, timer: 888 }.apply(&mut world, next);
    assert_eq!(world.units().get(replacement).unwrap().complex.mReloadTimer, 0);
}

#[test]
fn the_reload_range_is_read_once() {
    let mut world = crate::World::new();
    assert_eq!(world.reload_range, None);
    world.shared.random.set_seed(37);
    let expected = ee_base::random::RandomStream::default();
    expected.set_seed(37);
    let mut h = Mock::default()
        .answer(Trace::ReloadRange, 0, 0, bits(0.5))
        .answer(Trace::ReloadRange, 0, 1, bits(1.5))
        .answer(Trace::FloatToLong, 0, bits((expected.generate() + 0.5) * 100.0), 200)
        .answer(Trace::FloatToLong, 0, bits((expected.generate() + 0.5) * 100.0), 201);
    for _ in 0..2 {
        Reload::prepare(
            crate::units::step::UnitStep::new(&mut world, U, false),
            crate::combat::world::ReloadSource::Goal(100),
            || h.reload_range(U),
        )
        .unwrap()
        .draw(&mut h, U);
    }
    assert_eq!(h.count(Trace::ReloadRange), 2);
    assert_eq!(h.count(Trace::SetReloadTimer), 2);
    assert!(h.asked(Trace::SetReloadTimer, 0, 200));
    assert!(h.asked(Trace::SetReloadTimer, 0, 201));
    assert_eq!(world.shared.random.seed(), expected.seed());
}

#[test]
fn absent_effect_is_distinct_from_an_invisible_matching_effect() {
    let mut h = Mock::default();
    assert_eq!(get_effect(&mut h, U, 2), None);
    assert_eq!(get_effect(&mut h, U, 1), Some(42));
    assert_eq!(get_effect(&mut h, U, 3), Some(0));
    assert_eq!(h.templates, [1, 2, 3, 1, 1, 2]);
}

#[test]
fn clearing_contacts_survives_recursive_releases_on_both_sides() {
    use crate::world::unit::Unit;
    struct Contacts {
        units: BTreeMap<u64, Unit>,
        released: Vec<(u64, u64)>,
    }

    impl CuHost for Contacts {
        fn take_contacts(&mut self, unit: u64) -> Vec<u64> {
            self.units.get_mut(&unit).unwrap().take_contacts()
        }

        fn record(&mut self, op: Trace, unit: u64, other: u64, _: i64, _: i64, _: &mut [f32; 4]) -> i64 {
            match op {
                Trace::SetRemoveContact => return i64::from(self.units.get_mut(&unit).unwrap().remove_contact(other)),
                Trace::Dereference => {
                    self.released.push((unit, other));
                    if self.released.len() == 1 {
                        // The reciprocal release re-enters this unit and then clears a pending peer.
                        clear_contacts(self, U);
                        clear_contacts(self, 3);
                        self.units.get_mut(&U).unwrap().add_contact_head(4);
                    }
                }
                _ => panic!("unexpected contact operation {op:?}"),
            }
            0
        }
    }

    let mut h = Contacts { units: (1..=4).map(|id| (id, Unit::new(true))).collect(), released: Vec::new() };
    for peer in [3, 2] {
        h.units.get_mut(&U).unwrap().add_contact_head(peer);
        h.units.get_mut(&peer).unwrap().add_contact_head(U);
    }
    clear_contacts(&mut h, U);
    assert_eq!(h.released, [(2, U), (3, U), (U, 2), (U, 3)]);
    assert!(h.units[&2].contacts().is_empty());
    assert!(h.units[&3].contacts().is_empty());
    assert_eq!(h.units[&U].contacts(), &[4]);
    // A one-sided contact only releases its own reference.
    clear_contacts(&mut h, U);
    assert_eq!(&h.released[4..], &[(U, 4)]);
}

#[test]
fn detaching_contacts_unlinks_only_the_first_peer_before_releases() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut insert = || world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (id, handle) = insert();
    let (a, first) = insert();
    let (b, next) = insert();
    for (key, peer) in [(b, next), (a, first)] {
        world.units_mut().get_mut(id).unwrap().add_contact_head(peer);
        world.units_mut().get_mut(key).unwrap().add_contact_head(handle);
    }
    world.units_mut().get_mut(id).unwrap().add_contact_head(0);
    // It is allocated but not linked in a player ID bucket. A stale
    // saved contact must leave both sides intact for the normal drain.
    assert!(UnitStep::new(&mut world, handle, false).detach_loaded_contacts(42).is_none());
    let batch = UnitStep::new(&mut world, handle, false).detach_contacts().unwrap();
    assert_eq!((batch.first, batch.reciprocal), (first, true));
    assert_eq!(batch.pending.as_slice(), &[next]);
    assert!(world.units().get(a).unwrap().contacts().is_empty());
    assert_eq!(world.units().get(b).unwrap().contacts(), &[handle]);
    assert!(UnitStep::new(&mut world, handle, false).detach_contacts().is_none());
}

#[test]
fn production_reset_releases_before_removal_and_checks_again() {
    let mut h = Mock::default().sequence(Trace::Read(Query::TargetCount), 0, 0, &[2, 1, 0]);
    clear_production(&mut h, U);
    assert_eq!(
        h.ops(),
        [
            Trace::SetClearQueue,
            Trace::Read(Query::TargetCount),
            Trace::CitizenFrontDereference,
            Trace::SetRemoveTarget,
            Trace::Read(Query::TargetCount),
            Trace::CitizenFrontDereference,
            Trace::SetRemoveTarget,
            Trace::Read(Query::TargetCount),
            Trace::SetClearShiftQueued
        ]
    );
}

#[test]
fn build_target_drain_preserves_production_unless_reset_and_skips_retired_links() {
    use crate::units::step::UnitStep;
    let mut w = crate::World::new();
    let (target, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let mut builder = Box::new(crate::world::Unit::new(true));
    builder.complex.mBuildQueue.push(Default::default());
    builder.complex.mCitizenBuildQueue.extend([Some(target), Some(target)]);
    builder.complex.mHasShiftQueuedBuild = true;
    let (id, b) = w.units_mut().insert(builder, true);
    assert_eq!(UnitStep::new(&mut w, b, false).build_queue(BuildQueueStep::Start), Some(handle));
    let cx = &w.units().get(id).unwrap().complex;
    assert_eq!(cx.mBuildQueue.len(), 1);
    assert_eq!(cx.mCitizenBuildQueue.len(), 2);
    assert!(cx.mHasShiftQueuedBuild);
    w.units_mut().remove(target);
    assert_eq!(UnitStep::new(&mut w, b, false).build_queue(BuildQueueStep::RemoveFront), Some(0));
    assert_eq!(UnitStep::new(&mut w, b, false).build_queue(BuildQueueStep::RemoveFront), None);
    assert!(!w.units().get(id).unwrap().complex.mHasShiftQueuedBuild);
    assert_eq!(UnitStep::new(&mut w, b, false).build_queue(BuildQueueStep::ResetProduction), None);
    assert!(w.units().get(id).unwrap().complex.mBuildQueue.is_empty());
}

#[test]
fn borrowed_growth_caps_a_small_sphere_but_preserves_nan_and_missing_spheres() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let key = crate::ids::ClassId::new(1);
    let mut class = crate::world::UnitClass::new();
    class.fields.mInnerCollisionSphere = 0.25;
    world.unit_classes_mut().insert(key, class);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mCollisionRadius = 3.;
    let (id, handle) = world.units_mut().insert(unit, true);
    UnitStep::new(&mut world, handle, false).grow(0.1);
    assert_eq!(world.units().get(id).unwrap().complex.mCollisionRadius, 3.);
    world.units_mut().get_mut(id).unwrap().unit.mUnitClass = Some(key);
    UnitStep::new(&mut world, handle, false).grow(0.1);
    assert_eq!(world.units().get(id).unwrap().complex.mCollisionRadius, 0.05);
    UnitStep::new(&mut world, handle, false).grow(f32::NAN);
    assert!(world.units().get(id).unwrap().complex.mCollisionRadius.is_nan());
    UnitStep::new(&mut world, handle, false).grow(1.25);
    let cx = &world.units().get(id).unwrap().complex;
    assert_eq!((cx.mGrowth, cx.mCollisionRadius), (1.25, 0.25));
}

#[test]
fn held_units_recheck_the_slot_after_clearing_a_reciprocal_link() {
    use crate::world::Unit;
    let mut w = crate::World::new();
    let mut insert = || w.units_mut().insert(Box::new(Unit::new(true)), true);
    let (owner, _) = insert();
    let (a, first) = insert();
    let (b, last) = insert();
    let (c, replacement) = insert();
    let cx = &mut w.units_mut().get_mut(owner).unwrap().complex;
    cx.mHeldUnits = vec![Some(a), None, Some(b)];
    cx.mFireEffect.mValue = 23;
    w.units_mut().get_mut(b).unwrap().complex.mHolder = Some(owner);
    let pending = HeldRelease::next(&mut w, owner, usize::MAX, true).unwrap();
    assert_eq!((pending.index, pending.target, pending.reciprocal), (2, last, Some(b)));
    w.units_mut().get_mut(owner).unwrap().complex.mHeldUnits[2] = Some(c);
    assert_eq!(pending.clear_holder(&mut w), replacement);
    assert!(w.units().get(b).unwrap().complex.mHolder.is_none());
    let pending = HeldRelease::next(&mut w, owner, pending.index, true).unwrap();
    assert_eq!((pending.index, pending.target, pending.reciprocal), (0, first, None));
    assert_eq!(w.units().get(owner).unwrap().complex.mFireEffect.mValue, 23);
    assert!(HeldRelease::next(&mut w, owner, pending.index, true).is_none());
    let cx = &w.units().get(owner).unwrap().complex;
    assert!(cx.mHeldUnits.is_empty());
    assert_eq!(cx.mFireEffect.mValue, 0);
}

#[test]
fn a_replacement_unit_in_the_same_slot_is_never_released() {
    use crate::world::Unit;
    let mut w = crate::World::new();
    let (owner, _) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    let (held, _) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    w.units_mut().get_mut(owner).unwrap().complex.mHeldUnits.push(Some(held));
    w.units_mut().get_mut(held).unwrap().complex.mHolder = Some(owner);
    let pending = HeldRelease::next(&mut w, owner, usize::MAX, false).unwrap();
    w.units_mut().remove(held);
    let mut u = Box::new(Unit::new(true));
    u.complex.mHolder = Some(owner);
    let (next, _) = w.units_mut().insert(u, true);
    assert_ne!(next, held);
    assert_eq!(pending.clear_holder(&mut w), 0);
    assert_eq!(w.units().get(next).unwrap().complex.mHolder, Some(owner));
    w.units_mut().remove(owner);
    let mut replacement = Box::new(Unit::new(true));
    replacement.complex.mHeldUnits = vec![Some(next)];
    let (id, _) = w.units_mut().insert(replacement, true);
    assert!(HeldRelease::next(&mut w, owner, 0, true).is_none());
    assert_eq!(w.units().get(id).unwrap().complex.mHeldUnits, [Some(next)]);
}

#[test]
fn nearest_town_reads_the_owners_hulls_in_order_and_preserves_missing_areas() {
    use super::super::{cu_records::RecordQuery, player_lists::PlayerList};
    use crate::astar::{area_ops::GeometryCapture, hull::EeHullPoint};
    let mut world = crate::World::new();
    let id = crate::ids::PlayerId::new(1).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.rts.mPlayerID = 1;
    let mut town = |x| {
        let handle = world.towns_mut().alloc_town(player.as_handle()).1;
        let p = EeHullPoint::new;
        world.towns_mut().get_mut(handle).unwrap().area.area.set_hull(&[p(x, 0), p(x + 4, 0), p(x + 4, 4), p(x, 4)]);
        handle
    };
    let (first, second) = (town(1), town(9));
    player.lists = Some(Box::default());
    player.lists.as_mut().unwrap()[PlayerList::Towns].extend([first, second, 999]);
    world.set_player(id, player);
    let mut source = Box::new(crate::world::Unit::new(true));
    source.rts.mPlayer = Some(id);
    let (key, handle) = world.units_mut().insert(source, true);
    for (x, y, expected) in [(7, 2, first), (8, 2, second), (11, 2, second), (0, 0, 999)] {
        let unit = world.units_mut().get_mut(key).unwrap();
        unit.rts.mTileX = x;
        unit.rts.mTileY = y;
        for capture in [GeometryCapture::Suppressed, GeometryCapture::TopLevel] {
            assert_eq!(NearestTown(capture).resolve(&world, handle), expected);
        }
    }
}

#[test]
fn popping_targets_observes_stale_links_and_does_not_clear_the_shift_flag() {
    use super::super::step::UnitStep;
    let mut world = crate::World::new();
    let (dead, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (live, target) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(live).unwrap().rts.mIsValid = true;
    let mut builder = Box::new(crate::world::Unit::new(true));
    builder.complex.mCitizenBuildQueue.extend([Some(dead), Some(live)]);
    builder.complex.mHasShiftQueuedBuild = true;
    let (key, source) = world.units_mut().insert(builder, true);
    world.units_mut().remove(dead);
    assert_eq!(UnitStep::new(&mut world, source, false).pop_target(), Some((0, false)));
    assert_eq!(UnitStep::new(&mut world, source, false).pop_target(), Some((target, true)));
    assert_eq!(UnitStep::new(&mut world, source, false).pop_target(), None);
    assert!(world.units().get(key).unwrap().complex.mHasShiftQueuedBuild);
}

#[test]
fn effect_rebuild_uses_the_current_upgrade_after_each_installation() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mAreaEffectTemplates = [-1, 4, 1, 2];
    let first = world.register_upgrade(stats);
    let mut source = Box::new(crate::world::Unit::new(true));
    source.unit.mStats = crate::ids::StatsHandle::from_raw(first as usize);
    source.complex.mNumAreaEffects = 99;
    let (id, unit) = world.units_mut().insert(source, true);
    let mut slots = 0..4;
    assert_eq!(next_effect(UnitStep::new(&mut world, unit, false), &mut slots).unwrap().index, 4);
    assert_eq!(world.units().get(id).unwrap().complex.mNumAreaEffects, 0);
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mAreaEffectTemplates = [10, 11, 0, 9];
    let replacement = world.register_upgrade(stats);
    world.units_mut().get_mut(id).unwrap().unit.mStats = crate::ids::StatsHandle::from_raw(replacement as usize);
    assert_eq!(next_effect(UnitStep::new(&mut world, unit, false), &mut slots).unwrap().index, 9);
    assert_eq!(world.units().get(id).unwrap().complex.mNumAreaEffects, 1);
    assert!(next_effect(UnitStep::new(&mut world, unit, false), &mut slots).is_none());
    assert_eq!(world.units().get(id).unwrap().complex.mNumAreaEffects, 2);
}

#[test]
fn effect_count_updates_follow_each_install_before_resuming_the_scan() {
    let mut host = Mock::default().answer(Trace::StatsAreaTemplate, 0, 2, 8);
    make_area_effects(&mut host, U);
    assert_eq!(
        host.ops(),
        [
            Trace::ClearGenerated,
            Trace::SetResetEffectCount,
            Trace::StatsAreaTemplate,
            Trace::StatsAreaTemplate,
            Trace::StatsAreaTemplate,
            Trace::CreateAreaEffect,
            Trace::AddGeneratedEffect,
            Trace::EffectDereference,
            Trace::SetCountEffect,
            Trace::StatsAreaTemplate,
        ]
    );
}

#[test]
fn attached_graphics_use_distinct_empty_handles() {
    use crate::world::effects::EffectHandle;
    let mut unit = crate::world::Unit::new(true);
    for (value, fire, other) in [
        (0, None, Some(EffectHandle(0))),
        (u32::MAX, Some(EffectHandle(u32::MAX)), None),
        (17, Some(EffectHandle(17)), Some(EffectHandle(17))),
    ] {
        unit.complex.mHealEffect.mValue = value;
        unit.complex.mConversionEffect.mValue = value;
        unit.complex.mFireEffect.mValue = value;
        assert_eq!(AttachedEffect::Heal.handle(&unit), other);
        assert_eq!(AttachedEffect::Conversion.handle(&unit), other);
        assert_eq!(AttachedEffect::Fire.handle(&unit), fire);
    }
}
