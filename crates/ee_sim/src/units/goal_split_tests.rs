use super::*;
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, the first ints), its answer from `answers` (0 by default).
#[derive(Default)]
struct Mock {
    log: Vec<(GoalOp, u64, u64, [i64; 4])>,
    answers: BTreeMap<(GoalOp, u64), i64>,
    reads: BTreeMap<(u64, u8), i64>,
    positions: BTreeMap<u64, [f32; 3]>,
    deposits: Vec<(u64, u64)>,
    float_answer: f32,
    load: Option<Deposit>,
    rate: GatherTime,
}

impl Mock {
    fn answer(mut self, op: GoalOp, a: u64, value: i64) -> Self {
        self.answers.insert((op, a), value);
        self
    }
    fn with_read(mut self, unit: u64, what: UnitRead, value: i64) -> Self {
        self.reads.insert((unit, what as u8), value);
        self
    }
    fn ops(&self) -> Vec<GoalOp> {
        self.log.iter().map(|e| e.0).collect()
    }
}

impl GoalSplitHost for Mock {
    fn raw(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
        self.log.push((op, a, b, [io.i[0], io.i[1], io.i[2], io.i[3]]));
        match op {
            GoalOp::SoundParameters => {
                io.f[0] = self.float_answer;
            }
            GoalOp::FindRendezvous => {
                assert_eq!(io.list, [31, 11, 31]);
                io.i[2] += 10;
            }
            GoalOp::TransportUnloadTiles => {
                io.i[2] = (io.i[2] as i32 + 10) as i64;
            }
            GoalOp::CalamityClassOf => {
                io.i[1..6].copy_from_slice(&[2, 75, 12, 1, 25]);
            }
            GoalOp::AreaRandomPoint => {
                io.i[0] = 7;
                io.i[1] = 8;
            }
            _ => {}
        }
        *self.answers.get(&(op, a)).unwrap_or(&0)
    }
    fn read(&mut self, unit: u64, what: UnitRead) -> i64 {
        *self.reads.get(&(unit, what as u8)).unwrap_or(&0)
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        *self.positions.get(&unit).unwrap_or(&[0.0; 3])
    }
    fn deposit_load(&mut self, unit: u64, container: u64) {
        self.deposits.push((unit, container));
    }
    fn deposit(&mut self, unit: u64, container: u64) -> Option<Deposit> {
        assert_eq!((unit, container), (2, 9));
        self.load
    }
    fn gather_time(&mut self, unit: u64, resource: u64) -> i32 {
        assert_eq!((unit, resource), (2, 9));
        self.rate.scaled(|variant| {
            assert_eq!(variant, 4);
            self.float_answer
        })
    }
}

fn io_ints(ints: &[i64]) -> EeUnitsGoalIo {
    let mut io = EeUnitsGoalIo::default();
    io.i[..ints.len()].copy_from_slice(ints);
    io
}

#[test]
fn a_plain_operation_is_not_split() {
    let mut h = Mock::default();
    assert_eq!(split(&mut h, GoalOp::DropPath, 1, 0, &mut EeUnitsGoalIo::default()), None);
    assert!(h.log.is_empty());
}

#[test]
fn start_action_changes_the_action_unless_asked_not_to() {
    let mut h = Mock::default();
    split(&mut h, GoalOp::StartAction, 5, 0, &mut io_ints(&[6000, 0]));
    assert_eq!(h.ops(), [GoalOp::BeginAction, GoalOp::ActionChanged]);
    assert_eq!(h.log[0].3[0], 6000);
    let mut h = Mock::default();
    split(&mut h, GoalOp::StartAction, 5, 0, &mut io_ints(&[6000, 1]));
    assert_eq!(h.ops(), [GoalOp::BeginAction]);
}

#[test]
fn find_unit_picks_the_requested_kind() {
    let mut h = Mock::default().answer(GoalOp::FindComplex, 9, 99);
    assert_eq!(split(&mut h, GoalOp::FindUnit, 9, 1, &mut EeUnitsGoalIo::default()), Some(99));
    split(&mut h, GoalOp::FindUnit, 9, 0, &mut EeUnitsGoalIo::default());
    assert_eq!(h.ops(), [GoalOp::FindComplex, GoalOp::FindPlain]);
}

#[test]
fn tell_group_only_with_a_group() {
    let mut h = Mock::default();
    split(&mut h, GoalOp::TellGroup, 3, 0, &mut EeUnitsGoalIo::default());
    assert!(h.log.is_empty());
    let mut h = Mock::default().with_read(3, UnitRead::ActiveGroup, 77);
    split(&mut h, GoalOp::TellGroup, 3, 0, &mut EeUnitsGoalIo::default());
    assert_eq!(h.ops(), [GoalOp::NotifyGroup]);
}

#[test]
fn appends_to_the_live_text_buffer_when_present() {
    let mut sentinel = 0u8;
    let inner = EeUnitsGoalHost {
        context: EeUnitsGoalContext { text: std::ptr::from_mut(&mut sentinel).cast(), ..Default::default() },
        op: |s| {
            let GoalService::AppendText { buffer, text } = s else { panic!("expected text") };
            assert_ne!(buffer, 0);
            assert_eq!(text, "debug");
            0
        },
    };
    inner.append("debug");
    assert!(inner.context.dump.borrow().is_empty());
}

#[test]
fn the_calamity_class_of_a_technology() {
    let mut h = Mock::default();
    let mut io = io_ints(&[12]);
    assert_eq!(split(&mut h, GoalOp::CalamityClass, 4, 0, &mut io), Some(0));
    assert_eq!(h.ops(), [GoalOp::PlayerTech]);
    let mut h = Mock::default().answer(GoalOp::PlayerTech, 4, 40).answer(GoalOp::NodeCalamity, 40, 23).answer(
        GoalOp::CalamityClassOf,
        0,
        230,
    );
    assert_eq!(split(&mut h, GoalOp::CalamityClass, 4, 0, &mut io), Some(230));
    assert_eq!(&io.i[..6], &[23, 2, 75, 12, 1, 25]);
    assert_eq!(h.log.len(), 3);
    assert_eq!(h.log[2].3[0], 23);
}

#[test]
fn create_calamity_by_target_kind() {
    let mut h = Mock::default().with_read(4, UnitRead::Id, 0x104).with_read(6, UnitRead::Id, 0x206).answer(
        GoalOp::UnitPlayerId,
        8,
        3,
    );
    split(&mut h, GoalOp::CreateCalamity, 4, 6, &mut io_ints(&[3, 17, 0, 0, 8]));
    split(&mut h, GoalOp::CreateCalamity, 4, 6, &mut io_ints(&[2, 17, 30, 31, 8]));
    split(&mut h, GoalOp::CreateCalamity, 4, 6, &mut io_ints(&[1, 17, 0, 0, 8]));
    assert_eq!(h.log[1], (GoalOp::CreateUnitCalamity, 0, 0, [17, 0x104, 0x206, 3]));
    assert_eq!(h.log[3], (GoalOp::CreateLocationCalamity, 0, 0, [17, 0x104, 30, 31]));
    assert_eq!(h.log[5], (GoalOp::CreateGlobalCalamity, 0, 0, [17, 0x104, 0, 3]));
}

#[test]
fn contact_range_hands_the_squared_distance() {
    let mut h = Mock::default();
    h.positions.insert(1, [1.0, 2.0, 3.0]);
    h.positions.insert(2, [4.0, 6.0, 3.0]);
    struct Spy(Mock, f32);
    impl GoalSplitHost for Spy {
        fn raw(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
            self.1 = io.f[0];
            self.0.raw(op, a, b, io)
        }
        fn read(&mut self, unit: u64, what: UnitRead) -> i64 {
            self.0.read(unit, what)
        }
        fn position(&mut self, unit: u64) -> [f32; 3] {
            self.0.position(unit)
        }
        fn deposit_load(&mut self, unit: u64, container: u64) {
            self.0.deposit_load(unit, container)
        }
        fn deposit(&mut self, unit: u64, container: u64) -> Option<Deposit> {
            self.0.deposit(unit, container)
        }
        fn gather_time(&mut self, unit: u64, resource: u64) -> i32 {
            self.0.gather_time(unit, resource)
        }
    }
    let mut s = Spy(h, 0.0);
    split(&mut s, GoalOp::ContactRange, 1, 2, &mut EeUnitsGoalIo::default());
    assert_eq!(s.1, 25.0);
    assert_eq!(s.0.ops(), [GoalOp::InContactRange]);
}

#[test]
fn the_explore_goals_reads() {
    let mut h = Mock::default().answer(GoalOp::PathAreaAt, 2, 50).answer(GoalOp::AreaLeft, 50, 9);
    let mut io = EeUnitsGoalIo::default();
    assert_eq!(split(&mut h, GoalOp::PathAreaBounds, 2, 0, &mut io), Some(1));
    assert_eq!(io.i[2], 9);
    // Off-map and edge tiles never reach the visibility query.
    let mut edge = Mock::default();
    assert_eq!(split(&mut edge, GoalOp::TileScreen, 2, 0, &mut io_ints(&[3, 4])), Some(1));
    assert_eq!(edge.ops(), [GoalOp::InteriorTile]);
    // a visible tile is screened; a hidden one only for a flier off a space map
    let mut h = Mock::default().answer(GoalOp::InteriorTile, 0, 70).answer(GoalOp::TileVisible, 2, 1);
    assert_eq!(split(&mut h, GoalOp::TileScreen, 2, 0, &mut io_ints(&[3, 4])), Some(1));
    let mut h = Mock::default().answer(GoalOp::InteriorTile, 0, 70).answer(GoalOp::ClassDomains, 2, 1);
    assert_eq!(split(&mut h, GoalOp::TileScreen, 2, 0, &mut io_ints(&[3, 4])), Some(1));
    assert_eq!(h.ops().last(), Some(&GoalOp::SpaceMap));
    // a ground unit's point on its continent, a flier's on a random one (the draw)
    let mut h = Mock::default().answer(GoalOp::ContinentAt, 2, 80);
    let mut io = EeUnitsGoalIo::default();
    assert_eq!(split(&mut h, GoalOp::ContinentPoint, 2, 0, &mut io), Some(1));
    assert_eq!((io.i[0], io.i[1]), (7, 8));
    let mut h = Mock::default().answer(GoalOp::ClassDomains, 2, 1);
    assert_eq!(split(&mut h, GoalOp::ContinentPoint, 2, 0, &mut io), Some(0));
    assert!(h.ops().contains(&GoalOp::RandomContinent));
}

#[test]
fn the_unload_tiles_go_through_the_buffer() {
    let mut h = Mock::default().answer(GoalOp::IsTransport, 2, 1);
    let mut io = io_ints(&[1, 2, 3, 4, 5, 6, 7, 8]);
    split(&mut h, GoalOp::FindUnloadTiles, 2, 0, &mut io);
    assert_eq!(io.i, [1, 2, 13, 4, 5, 6, 7, 8]);

    let mut h = Mock::default();
    split(&mut h, GoalOp::FindUnloadTiles, 2, 0, &mut io);
    assert_eq!(h.ops(), [GoalOp::IsTransport, GoalOp::AirplaneUnloadTiles]);
    let mut io = EeUnitsGoalIo { list: vec![31, 11, 31], ..Default::default() };
    let mut h = Mock::default();
    split(&mut h, GoalOp::Rendezvous, 2, 0, &mut io);
    assert_eq!(io.i[2], 10);
    assert_eq!(h.ops(), [GoalOp::FindRendezvous]);
    // the transport base's rendezvous: the unit's own tile twice
    let mut h = Mock::default().with_read(2, UnitRead::TileX, 11).with_read(2, UnitRead::TileY, 12);
    let mut io = io_ints(&[0, 0, 0, 0, 1]);
    split(&mut h, GoalOp::Rendezvous, 2, 0, &mut io);
    assert_eq!(&io.i[..4], &[11, 12, 11, 12]);
    assert!(h.log.is_empty());
}

#[test]
fn sounds_play_with_the_units_parameters() {
    let mut h = Mock::default().answer(GoalOp::SoundGet, 0, 33);
    split(&mut h, GoalOp::UnloadSound, 2, 0, &mut io_ints(&[0]));
    assert_eq!(h.log[0].3[0], 0x184);
    assert_eq!(h.ops(), [GoalOp::SoundGet, GoalOp::SoundParameters, GoalOp::SoundPlay]);
    let mut h = Mock::default().answer(GoalOp::SpaceUnloadSound, 0, 498);
    split(&mut h, GoalOp::UnloadSound, 2, 0, &mut io_ints(&[1]));
    assert_eq!(h.ops(), [GoalOp::SpaceUnloadSound, GoalOp::SoundGet]);
    assert_eq!(h.log[1].3[0], 498);
}

#[test]
fn the_garrison_upgrade() {
    let mut h = Mock::default().answer(GoalOp::TechTreeGet, 2, 40).answer(GoalOp::NodeNewClass, 40, 15).answer(
        GoalOp::ClassTable,
        0,
        150,
    );
    let mut io = io_ints(&[9]);
    split(&mut h, GoalOp::GarrisonUpgrade, 2, 0, &mut io);
    assert_eq!(&io.i[..3], &[1, 15, 0]);
    assert_eq!(
        h.ops(),
        [
            GoalOp::TechTreeGet,
            GoalOp::NodeNewClass,
            GoalOp::ClassTable,
            GoalOp::ClassTechnology,
            GoalOp::TechTreeGet,
            GoalOp::NodeAvailable
        ]
    );
}

#[test]
fn a_deposit_needs_a_load_the_container_takes() {
    let mut world = crate::World::new();
    let mut carrier = Box::new(crate::world::Unit::new(true));
    carrier.unit.mResourceType = 3;
    let (id, source) = world.units_mut().insert(carrier, false);
    let (dest, container) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    for (amount, kind, allowed) in [(0, 1, false), (-1, 3, false), (5, 4, false), (5, 1, true), (5, 3, true)] {
        world.units_mut().get_mut(id).unwrap().unit.mResourceAmount = amount;
        world.units_mut().get_mut(dest).unwrap().unit.mResourceType = kind;
        let mut h = Mock { load: Deposit::read(&world, source, container), ..Default::default() };
        split(&mut h, GoalOp::Deposit, 2, 9, &mut EeUnitsGoalIo::default());
        if allowed {
            assert_eq!(h.deposits, [(2, 9)])
        } else {
            assert!(h.deposits.is_empty())
        }
    }
    assert!(Deposit::read(&world, source, 0).is_none());
}

#[test]
fn completing_a_building() {
    let mut h = Mock::default()
        .answer(GoalOp::UnitPlayer, 2, 60)
        .answer(GoalOp::PlayerHasTech, 60, 1)
        .answer(GoalOp::ClassUnitType, 9, 0x2fe)
        .answer(GoalOp::PlayerTechAvailable, 60, 1)
        .answer(GoalOp::CurrentPlayer, 0, 60)
        .answer(GoalOp::CreationSound, 9, 5);
    split(&mut h, GoalOp::CompleteBuilding, 2, 9, &mut io_ints(&[1]));
    assert_eq!(
        h.ops(),
        [
            GoalOp::UnitPlayer,
            GoalOp::PlayerHasTech,
            GoalOp::ResearchClass,
            GoalOp::CheckButtons,
            GoalOp::SetBuilt,
            GoalOp::ClassUnitType,
            GoalOp::PlayerTechAvailable,
            GoalOp::SpaceWall,
            GoalOp::CurrentPlayer,
            GoalOp::CreationSound,
            GoalOp::PlaySample,
            GoalOp::RefreshGroup
        ]
    );
    assert_eq!(h.log[6].3[0], 15013);
}

#[test]
fn the_parts_loops() {
    let mut h = Mock::default().answer(GoalOp::NextPart, 2, 3).answer(GoalOp::NextPart, 3, 4);
    split(&mut h, GoalOp::FillParts, 2, 0, &mut EeUnitsGoalIo::default());
    let filled: Vec<u64> = h.log.iter().filter(|e| e.0 == GoalOp::FullHitPoints).map(|e| e.1).collect();
    assert_eq!(filled, [3, 4]);
    let mut h =
        Mock::default().answer(GoalOp::NextPart, 2, 3).answer(GoalOp::UnitPlayer, 2, 1).answer(GoalOp::SoundGet, 0, 8);
    split(&mut h, GoalOp::FoundationStarted, 2, 9, &mut io_ints(&[1]));
    assert_eq!(
        h.ops(),
        [
            GoalOp::UnitPlayer,
            GoalOp::CurrentPlayer,
            GoalOp::WonderChat,
            GoalOp::SoundGet,
            GoalOp::SoundPlayPlain,
            GoalOp::LoadClassMedia,
            GoalOp::LoadMedia,
            GoalOp::PostUnloadClass,
            GoalOp::NextPart,
            GoalOp::SetHitPoints,
            GoalOp::LoadClassMedia,
            GoalOp::LoadMedia,
            GoalOp::PostUnloadClass,
            GoalOp::PartFinished,
            GoalOp::NextPart,
            GoalOp::PartFinished
        ]
    );
    assert_eq!((h.log[10].1, h.log[10].2), (3, 3));
}

#[test]
fn cancelling_a_foundation_refunds_five_resources() {
    let mut h = Mock::default().answer(GoalOp::ScaledCost, 9, 25);
    split(&mut h, GoalOp::CancelFoundation, 2, 9, &mut io_ints(&[40]));
    assert_eq!(h.log.len(), 11);
    assert_eq!(h.log[1], (GoalOp::ScaledCost, 9, 40, [2, 0, 0, 0]));
    assert_eq!(h.log[10], (GoalOp::AddResource, 9, 0, [6, 25, 0, 0]));
}

#[test]
fn the_storage_search_clears_a_computers_selection() {
    let mut h = Mock::default()
        .with_read(2, UnitRead::CommandType, i64::from(ACTION_FIND_NEW_STORAGE))
        .answer(GoalOp::ComputerPlayer, 2, 50)
        .answer(GoalOp::CpActiveGroup, 50, 51)
        .answer(GoalOp::GroupNumUnits, 51, 2);
    split(&mut h, GoalOp::StorageSearch, 2, 0, &mut EeUnitsGoalIo::default());
    assert_eq!(
        h.ops(),
        [
            GoalOp::ReleaseFire,
            GoalOp::IsHuman,
            GoalOp::ComputerPlayer,
            GoalOp::CpActiveGroup,
            GoalOp::GroupNumUnits,
            GoalOp::GroupClear,
            GoalOp::CitizenFindStorage
        ]
    );
    assert_eq!(h.log[6].3[0], 1);
}

#[test]
fn the_hunt_and_the_gathering() {
    let mut h = Mock::default().with_read(9, UnitRead::HitPoints, 10);
    assert_eq!(split(&mut h, GoalOp::Hunt, 2, 9, &mut io_ints(&[1])), Some(0));
    let mut h = h.answer(GoalOp::FindAction, 2, 1);
    assert_eq!(split(&mut h, GoalOp::Hunt, 2, 9, &mut io_ints(&[1])), Some(1));
    assert_eq!(&h.ops()[1..], [GoalOp::FindAction, GoalOp::SetAttackGoal, GoalOp::BeginAction, GoalOp::ActionChanged]);
    let mut h = Mock::default();
    split(&mut h, GoalOp::TakeOne, 9, 2, &mut EeUnitsGoalIo::default());
    assert_eq!(h.log, [(GoalOp::DepleteOne, 9, 0, [0; 4]), (GoalOp::CreditGatherer, 2, 9, [0; 4])]);
    // the work timer: the variant's factor for all but stone
    let mut h = Mock { float_answer: 1.5, rate: GatherTime { ticks: 3, variant: Some(4) }, ..Default::default() };
    split(&mut h, GoalOp::WorkTimer, 2, 9, &mut EeUnitsGoalIo::default());
    assert_eq!(h.log, [(GoalOp::SetWorkTimer, 2, 0, [4, 0, 0, 0])]);
    h.log.clear();
    h.rate.variant = None;
    split(&mut h, GoalOp::WorkTimer, 2, 9, &mut EeUnitsGoalIo::default());
    assert_eq!(h.log, [(GoalOp::SetWorkTimer, 2, 0, [3, 0, 0, 0])]);
}

#[test]
fn a_resource_without_a_rate_still_controls_variant_scaling() {
    let mut world = crate::World::new();
    let mut resource = Box::new(crate::world::Unit::new(false));
    resource.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
    resource.unit.mResourceType = RESOURCE_STONE as u32;
    let (id, handle) = world.units_mut().insert(resource, false);
    let stone = GatherTime::read(&world, 0, handle);
    assert_eq!(stone.variant, None);
    assert_eq!(stone.scaled(|_| unreachable!()), 0);
    assert_eq!(stone.ticks, 0);
    world.units_mut().get_mut(id).unwrap().unit.mResourceType = u32::MAX;
    let unknown = GatherTime::read(&world, 0, handle);
    assert_eq!(unknown.variant, Some(0));
    assert_eq!(unknown.ticks, 0);
}

#[test]
fn unrestricted_flight_skips_the_kind_lookup_and_space_fighters_always_sample() {
    assert!(!local_continent(MOVEMENT_AIR, false, || panic!("unexpected lookup")));
    assert!(local_continent(MOVEMENT_AIR, true, || 0));
    assert!(!local_continent(MOVEMENT_AIR, true, || UNIT_TYPE_SP15_SPACE_FIGHTER));
    assert!(!local_continent(0, false, || UNIT_TYPE_SP15_SPACE_FIGHTER));
}
