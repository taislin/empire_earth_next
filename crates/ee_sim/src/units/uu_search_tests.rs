use super::*;
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
enum Event {
    Class(u64),
    Id,
    Neighbors(u64),
    Complex(u64),
    CheckIgnored,
    Ignored(u64, u64, bool),
    Ignore(u64, u64),
    Retarget(u64, u64, u64),
    Screen(u64, u64, u64),
}
#[derive(Default)]
struct Mock {
    log: Vec<Event>,
    stats: EeCombatSearchIn,
    candidate: Candidate,
    candidate_reads: usize,
    complex: HashMap<u64, u64>,
    has_ignored: bool,
    gather: Option<(u64, u64)>,
    kind_six: Option<(u64, u64)>,
    reach: Vec<(u64, [i32; 2])>,
    targetable: Vec<(u64, u64)>,
    capture: Option<std::sync::Arc<crate::app::capture::Recording>>,
    records: Vec<Record>,
}

impl SrHost for Mock {
    fn stats(&mut self, _unit: u64) -> EeCombatSearchIn {
        self.stats
    }
    fn candidate(&mut self, unit: u64, t: u64, technology: TechnologyOwner) -> Candidate {
        self.candidate_reads += 1;
        let kind_six = match technology {
            TechnologyOwner::Skip => false,
            TechnologyOwner::Target => self.kind_six == Some((t, t)),
            TechnologyOwner::Observer => self.kind_six == Some((unit, t)),
        };
        Candidate { kind_six, ..self.candidate }
    }
    fn neighbors(&mut self, unit: u64) -> [u64; 2] {
        self.log.push(Event::Neighbors(unit));
        [7, 8]
    }
    fn dummy_head(&mut self, _unit: u64) -> bool {
        false
    }
    fn complex(&mut self, unit: u64) -> u64 {
        self.log.push(Event::Complex(unit));
        self.complex.get(&unit).copied().unwrap_or_default()
    }
    fn id(&mut self, unit: u64) -> i32 {
        self.log.push(Event::Id);
        unit as i32 * 10
    }
    fn class(&mut self, unit: u64) -> u64 {
        self.log.push(Event::Class(unit));
        unit
    }
    fn attacked_by(&mut self, _uni_t: u64, _t: u64) -> bool {
        false
    }
    fn foundation(&mut self, _t: u64) -> bool {
        panic!()
    }
    fn seen(&mut self, _uni_t: u64, _t: u64) -> bool {
        false
    }
    fn other_continent(&mut self, _uni_t: u64, _t: u64) -> bool {
        false
    }
    fn part_left_out(&mut self, _t: u64, _complex: u64) -> bool {
        false
    }
    fn priest(&mut self, _class: u64) -> bool {
        false
    }
    fn can_convert(&mut self, _uni_t: u64, _t: u64) -> bool {
        false
    }
    fn can_attack_class(&mut self, _unit: u64, _class: u64) -> bool {
        false
    }
    fn has_ignored(&mut self, _unit: u64) -> bool {
        self.log.push(Event::CheckIgnored);
        self.has_ignored
    }
    fn ignored(&mut self, unit: u64, t: u64, check_location: bool) -> bool {
        self.log.push(Event::Ignored(unit, t, check_location));
        false
    }
    fn ignore(&mut self, unit: u64, t: u64) {
        self.log.push(Event::Ignore(unit, t))
    }
    fn pursuing(&mut self, t: u64, unit: u64, include_gather: bool) -> bool {
        self.gather == Some((t, unit)) && include_gather
    }
    fn retarget(&mut self, unit: u64, goal: u64, t: u64) {
        self.log.push(Event::Retarget(unit, goal, t))
    }
    fn distance_squared(&mut self, unit: u64, t: u64, x: f32, y: f32) -> f32 {
        assert_eq!((unit, t, x, y), (UNIT, 5, 1., 2.));
        2.5
    }
    fn attack_factor(&mut self, _uni_t: u64, _t: u64) -> f32 {
        0.
    }

    fn line_blocked(&mut self, _unit: u64, _target: u64, _line: &mut EeUnitsSrLine) -> bool {
        false
    }
    fn reachable(&mut self, _unit: u64, target: u64, tile: &mut [i32; 2]) -> bool {
        self.reach.push((target, *tile));
        *tile = [10, 21];
        true
    }
    fn footprint_tile(&mut self, _unit: u64, _target: u64, tile: &mut [i32; 2]) {
        *tile = [3, 4];
    }
    fn screen_unit(&mut self, unit: u64, screen: u64, candidate: u64) -> bool {
        self.log.push(Event::Screen(unit, screen, candidate));
        false
    }
    fn can_target(&mut self, unit: u64, target: u64) -> bool {
        let class = self.class(target);
        self.targetable.push((unit, class));
        true
    }
    fn targeting_table(&mut self) -> [i32; 30] {
        [7; 30]
    }
    fn begin_record(&self, tag: u32) -> Option<Record> {
        Some(Record::for_recording(tag, self.capture.clone()?))
    }
    fn commit(&mut self, record: &Record) {
        self.records.push(record.clone());
    }
}

const UNIT: u64 = 100;

fn words(r: &Record) -> Vec<i32> {
    r.data.chunks(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[test]
fn tags_are_first_letter_low() {
    assert_eq!(TAG_CBST, 0x5453_4243);
    assert_eq!(TAG_CBSL & 0xff, u32::from(b'C'));
    assert_eq!(TAG_CBPU >> 24, u32::from(b'U'));
    assert_eq!(TAG_CBFT, u32::from_le_bytes(*b"CBFT"));
}

#[test]
fn region_candidates_require_a_live_enemy_that_is_not_disabled() {
    for (enemy, hp, disabled, expected) in
        [(true, 10, true, false), (false, 10, false, false), (true, 0, false, false), (true, 10, false, true)]
    {
        let mut m = Mock { candidate: Candidate { enemy, hp, disabled, ..Default::default() }, ..Default::default() };
        assert_eq!(search(&mut m, Kind::Regions, UNIT).candidate(5), expected);
    }
}

#[test]
fn protected_disabled_units_and_sight_without_stats() {
    let mut world = crate::World::new();
    let mut target = Box::new(crate::world::Unit::new(true));
    target.complex.mIsDisabled = true;
    target.complex.mSight = 1.25;
    target.complex.mDisabledReason = 0x1a;
    let (id, t) = world.units_mut().insert(target, true);
    assert_eq!(search_stats(&world, world.units().get(id).unwrap(), None).reach, 1.25);
    assert!(!candidate(&world, world.units().get(id).unwrap(), world.units().get_by_handle(t)).disabled);
    world.units_mut().get_mut(id).unwrap().complex.mDisabledReason = 0x1c;
    assert!(!candidate(&world, world.units().get(id).unwrap(), world.units().get_by_handle(t)).disabled);
    world.units_mut().get_mut(id).unwrap().complex.mDisabledReason = 0;
    assert!(candidate(&world, world.units().get(id).unwrap(), world.units().get_by_handle(t)).disabled);
}

#[test]
fn region_and_list_priests_read_different_classes() {
    let mut m = Mock::default();
    let mut s = search(&mut m, Kind::Regions, UNIT);
    s.priest(5);
    assert_eq!(m.log[0], Event::Class(5));
    let mut m = Mock::default();
    let mut s = search(&mut m, Kind::AlongList, UNIT);
    s.priest(5);
    assert_eq!(m.log[0], Event::Class(UNIT));
}

#[test]
fn list_tests_guard_a_missing_complex_unit() {
    let mut m = Mock::default();
    let mut s = search(&mut m, Kind::AlongList, UNIT);
    assert!(!s.foundation(5));
    assert!(!s.attacks_unit(5));
    assert!(!s.pursues(5));
    assert!(m.log.iter().all(|c| *c == Event::Complex(5)));
    // the ignored list's size first
    let mut m = Mock::default();
    let mut s = search(&mut m, Kind::AlongList, UNIT);
    assert!(!s.ignored(5));
    assert_eq!(m.log, [Event::CheckIgnored]);
}

#[test]
fn list_tech_kind_and_pursues() {
    let mut m = Mock { kind_six: Some((5, 5)), gather: Some((55, UNIT)), ..Default::default() };
    m.complex.insert(5, 55);
    let mut s = search(&mut m, Kind::AlongList, UNIT);
    assert!(s.list_target(5).kind_six);
    assert!(!s.list_target(6).kind_six);
    let mut s = search(&mut m, Kind::Pursuer, UNIT);
    assert!(!s.attacks_unit(5));
    assert!(s.pursues(5));
    let mut t = NewTarget { h: &mut m, screen: 0, unit: UNIT, ignore_argument: 0 };
    assert!(!t.check_target(5, false).kind_six);
    t.h.kind_six = Some((UNIT, 5));
    assert!(t.check_target(5, false).kind_six);
    assert!(!t.check_target(5, true).kind_six);
}

#[test]
fn callbacks_marshal_their_outputs() {
    let mut m = Mock::default();
    m.complex.insert(5, 55);
    let mut s = search(&mut m, Kind::AlongList, UNIT);
    assert_eq!(s.hit_distance_squared(5, 1.0, 2.0), 2.5);
    assert_eq!(s.footprint_tile(5), (3, 4));
    s.reachable(5);
    s.reachable(5);
    s.ignore(5);
    // the list search's reach tile is one, kept across calls; the ignore takes the complex unit
    assert_eq!(m.reach, [(55, [0, 0]), (55, [10, 21])]);
    assert_eq!(*m.log.last().unwrap(), Event::Ignore(UNIT, 55));
    let mut m = Mock::default();
    let mut s = search(&mut m, Kind::Regions, UNIT);
    s.ignore(5);
    assert_eq!(s.list_links(5), [7, 8]);
    assert_eq!(m.log, [Event::Ignore(UNIT, 5), Event::Neighbors(5)]);
}

#[test]
fn search_target_records_cbst() {
    let mut m = Mock { capture: Some(Default::default()), ..Default::default() };
    m.stats.range = 4.0;
    m.stats.melee = 1;
    m.stats.tick_random = 9;
    let stats = m.stats;
    let regions = crate::combat::regions::EeCombatUnitRegions::new(1, 16);
    let best = search_target(&mut m, UNIT, [1, 2, 3, 4], [5, 6], Some(&regions), stats, 0.5, &mut |i, r, calls| {
        assert!(std::ptr::eq(r.unwrap(), &regions));
        assert_eq!((i.left, i.bottom, i.region_size, i.range, i.table[0]), (1, 4, 16, 4.0, 7));
        calls.trace(7, EE_COMBAT_SEARCH_TRACE_BEST, 33);
        EeCombatSearchOut { best: 7, score: 33, done: 1 }
    });
    assert_eq!(best, 7);
    let r = &m.records[0];
    assert_eq!(r.tag, TAG_CBST);
    let w = words(r);
    assert_eq!(w[0], 1000);
    assert_eq!((w[1], w[2], f32::from_bits(w[3] as u32)), (5, 6, 0.5));
    assert_eq!(&w[4..8], &[1, 2, 3, 4]);
    assert_eq!((w[8], w[9], w[10]), (1, 9, 1));
    assert_eq!(&w[11..14], &[70, EE_COMBAT_SEARCH_TRACE_BEST, 33]);
    assert_eq!(&w[14..], &[70, 33, 1]);
}

#[test]
fn no_record_and_no_trace_without_the_capture() {
    let mut m = Mock::default();
    search_along_list(&mut m, UNIT, 1, 2, 1.0, &mut |_i, _r, calls| {
        calls.trace(7, 0, 0);
        EeCombatSearchOut::default()
    });
    assert!(m.records.is_empty());
    assert!(!m.log.contains(&Event::Id));
}

#[test]
fn along_list_records_the_scaled_range() {
    let mut m = Mock { capture: Some(Default::default()), ..Default::default() };
    m.stats.range = 4.0;
    search_along_list(&mut m, UNIT, 1, 2, 0.5, &mut |_i, _r, _calls| EeCombatSearchOut::default());
    let w = words(&m.records[0]);
    assert_eq!(f32::from_bits(w[3] as u32), 2.0);
    assert_eq!(&w[4..], &[0, -1, 0]);
}

#[test]
fn pursuer_returns_its_complex_unit() {
    let mut m = Mock { capture: Some(Default::default()), ..Default::default() };
    m.stats.unit_x = 3;
    m.complex.insert(8, 88);
    let p = pursuer_of(&mut m, UNIT, &mut |u, x, y, calls| {
        assert_eq!((u, x, y), (UNIT, 3, 0));
        calls.trace(8, 4, 99);
        8
    });
    assert_eq!(p, 88);
    let w = words(&m.records[0]);
    assert_eq!(w, vec![1000, 3, 0, 1, 880, 4, 880]);
}

#[test]
fn find_new_target_retargets_the_choice() {
    let mut m = Mock { capture: Some(Default::default()), ..Default::default() };
    m.candidate.enemy = true;
    m.candidate.disabled = true;
    let found = find_new_target(&mut m, 40, 41, UNIT, (10, 20), 3, false, 1, &mut |i, calls| {
        assert_eq!((i.left, i.top, i.right, i.bottom), (7, 17, 13, 23));
        assert!(!calls.check_target(2, false).enemy);
        assert!(!calls.screen(5));
        (vec![1, 2], Some(1))
    });
    assert!(found);
    assert!(m.log.contains(&Event::Screen(UNIT, 40, 5)));
    assert!(m.log.contains(&Event::Retarget(UNIT, 41, 2)));
    let w = words(&m.records[0]);
    assert_eq!(w, vec![1000, 10, 20, 3, 0, 1, 2, 10, 20, 1, 20]);
    let mut m = Mock::default();
    assert!(!find_new_target(&mut m, 40, 41, UNIT, (0, 0), 1, true, 0, &mut |_i, _c| (vec![], None)));
    assert!(!m.log.iter().any(|e| matches!(e, Event::Retarget(..))));
}

#[test]
fn new_target_ignored_passes_the_argument() {
    let mut m = Mock { has_ignored: true, ..Default::default() };
    let mut t = NewTarget { h: &mut m, screen: 0, unit: UNIT, ignore_argument: 5 };
    t.ignored(9);
    assert_eq!(m.log[1], Event::Ignored(UNIT, 9, true));
}

#[test]
fn new_target_reads_enemy_and_disabled_together_without_filtering_hp() {
    for (enemy, disabled, expected) in [(false, false, false), (true, true, false), (true, false, true)] {
        let mut m = Mock { candidate: Candidate { enemy, disabled, ..Default::default() }, ..Default::default() };
        let mut t = NewTarget { h: &mut m, screen: 0, unit: UNIT, ignore_argument: 0 };
        assert_eq!(t.check_target(5, false).enemy, expected);
        assert_eq!(m.candidate_reads, 1);
    }
}

#[test]
fn nested_search_keeps_each_trace_with_its_source() {
    use crate::app::capture::tests::recorded_as;
    use crate::combat::capture::records;
    let bytes = recorded_as("search-list", |owner| {
        let mut outer = Mock { capture: Some(owner.clone()), ..Default::default() };
        search_along_list(&mut outer, UNIT, 1, 2, 1., &mut |_, _, calls| {
            calls.trace(7, 1, 2);
            let nested = recorded_as("search-pursuer", |other| {
                let mut inner = Mock { capture: Some(other.clone()), ..Default::default() };
                pursuer_of(&mut inner, UNIT, &mut |_, _, _, _| 0);
                inner.records[0].commit();
            });
            let rows = records(&nested).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].tag, TAG_CBPU);
            EeCombatSearchOut::default()
        });
        outer.records[0].commit();
    });
    let rows = records(&bytes).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].tag, TAG_CBSL);
    assert_eq!(&rows[0].payload[16..20], &1i32.to_le_bytes());
}
