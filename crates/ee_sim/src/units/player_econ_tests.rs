use super::*;
use crate::units::player_save::EeUnitsPlayerSaved;
use crate::world::player_fields::EeUnitsPlayerFields;

/// A player whose every node costs 10 of each resource.
#[derive(Default)]
struct Host {
    calls: Vec<&'static str>,
}

impl PlayerHost for Host {
    fn class(&mut self, _: i64) -> Option<crate::units::player::Class> {
        None
    }
    fn node(&mut self, tech: i32) -> u64 {
        self.calls.push("node");
        (i64::from(tech) + 1000) as u64
    }
    fn cost(&mut self, _: u64, _: i32, _: i32) -> i32 {
        self.calls.push("cost");
        10
    }
    fn scale_cost(&mut self, cost: i32) -> i32 {
        self.calls.push("scale");
        cost
    }
    fn available(&mut self, _: u64) -> bool {
        self.calls.push("available");
        false
    }
    fn civ_power(&mut self, _: i32) -> bool {
        self.calls.push("power");
        false
    }
    fn node_info(&mut self, _: u64) -> crate::units::player::Node {
        self.calls.push("info");
        Default::default()
    }
    fn take(&mut self, _: i32, _: i32) {
        self.calls.push("take");
    }
    fn add(&mut self, _: i32, _: i32) {
        self.calls.push("add");
    }
}

#[derive(Default)]
struct Econ {
    on: bool,
    session: EconCapture,
    records: Vec<Vec<i32>>,
}

impl EconHost for Econ {
    fn enter_decision(&mut self) -> bool {
        self.session.enter()
    }
    fn leave_decision(&mut self) {
        self.session.leave();
    }
    fn capturing(&mut self) -> bool {
        self.on && self.session.on_tick_thread()
    }
    fn commit(&mut self, record: &[i32]) {
        self.records.push(record.to_vec());
    }
    fn node_id(&mut self, node: u64) -> i32 {
        if node == 0 {
            -1
        } else {
            node as i32 - 1000
        }
    }
    fn class_type(&mut self, class: u64) -> u32 {
        class as u32 * 2
    }
    fn unit_max_hit_points(&mut self, _: u64) -> u32 {
        200
    }
    fn unit_technology(&mut self, _: u64) -> i32 {
        7
    }
    fn unit_type(&mut self, unit: u64) -> u32 {
        unit as u32 + 1
    }
    fn reason_text(&mut self, _: &mut EeUWideStringObj, _: Option<Rejection>) -> i32 {
        12
    }
    fn player_record(&mut self) -> (i32, [i32; 5], i32) {
        (3, [1, 2, 3, 4, 5], 9)
    }
}

fn with_player(f: impl FnOnce(&mut Player<Host>)) {
    let saved = std::rc::Rc::new(std::cell::RefCell::new(EeUnitsPlayerSaved {
        mResourceCaps: [0, 0, 100, 100, 100, 100, 100],
        ..Default::default()
    }));
    let fields = std::rc::Rc::new(std::cell::RefCell::new(EeUnitsPlayerFields {
        mNumHeroes: 42,
        mNumHeroesInProduction: 7,
        ..Default::default()
    }));
    let mut h = Host::default();
    let mut p = Player { h: &mut h, backing: crate::units::player::PlayerBacking::Test { saved, fields, stats: None } };
    f(&mut p);
}

#[test]
fn the_outermost_decision_on_the_ticks_thread_records_its_fields() {
    with_player(|p| {
        let mut e = Econ { on: true, ..Default::default() };
        e.session.note_tick();
        assert!((Economy { p, e: &mut e }).can_afford(1005, (4, 1)));
        assert_eq!(e.records, vec![vec![2, 3, 5, 4, 1, 1, -1, 1, 2, 3, 4, 5, 9]]);
        // the hero count asks player_units.rs
        assert_eq!(Economy { p, e: &mut e }.heroes(true, false), 42);
        assert_eq!(e.records[1], vec![21, 3, 1, 0, 42, -1, 1, 2, 3, 4, 5, 9]);
    });
}

#[test]
fn a_nested_decision_and_an_idle_capture_record_nothing() {
    with_player(|p| {
        let mut e = Econ::default();
        e.session.note_tick();
        Economy { p, e: &mut e }.total_population(false, false);
        assert!(e.records.is_empty());
        e.on = true;
        {
            let outer = Decision::new(&mut e);
            for _ in 0..2 {
                Economy { p, e: outer.host }.total_population(false, false);
            }
        }
        assert!(e.records.is_empty());
        Economy { p, e: &mut e }.total_population(false, false);
        assert_eq!(e.records.len(), 1);
    });
}

#[test]
fn another_thread_does_not_record() {
    with_player(|p| {
        let mut e = Econ { on: true, ..Default::default() };
        std::thread::scope(|scope| {
            scope.spawn(|| e.session.note_tick()).join().unwrap();
        });
        Economy { p, e: &mut e }.total_population(false, false);
        assert!(e.records.is_empty());
    });
}

#[test]
fn repair_scales_by_the_hit_points_and_a_classless_payment_records_minus_one() {
    with_player(|p| {
        let mut e = Econ { on: true, ..Default::default() };
        e.session.note_tick();
        // 100 of 200 hit points at a cost of 10 each: affordable
        assert!((Economy { p, e: &mut e }).can_repair((5, 8), 100));
        assert_eq!(&e.records[0][..6], &[18, 3, 6, 9, 100, 1]);
        assert!(p.h.calls.contains(&"node"));
        let calls = p.h.calls.len();
        Economy { p, e: &mut e }.pay_improvement(0, 3);
        assert_eq!(&e.records[1][..5], &[7, 3, -1, 3, 0]);
        assert_eq!(p.h.calls.len(), calls, "no class: nothing paid");
    });
}

#[test]
fn the_reason_text_is_measured_for_the_three_text_decisions() {
    with_player(|p| {
        let mut e = Econ { on: true, ..Default::default() };
        e.session.note_tick();
        Economy { p, e: &mut e }.can_improve(1, 2, Some(&mut EeUWideStringObj::null()));
        let r = &e.records[0];
        assert_eq!(r[2..5], [1, 2, 1]);
        assert_eq!(r[6], 12);
    });
}

#[test]
fn a_decision_retains_its_recording_when_the_player_changes_worlds() {
    use std::sync::Arc;

    let mut first = crate::World::new();
    let mut second = crate::World::new();
    let slot = crate::ids::PlayerId::new(1).unwrap();
    let player = Box::new(crate::world::Player::new());
    assert!(player.recording().is_none());
    let handle = first.register_unplaced_player(player);
    let owner = first.player_by_handle(handle).unwrap().recording().unwrap().clone();
    assert!(Arc::ptr_eq(&owner, &first.shared.recording));
    first.install_player_from_handle(slot, handle);
    assert!(Arc::ptr_eq(&owner, first.player(slot).unwrap().recording().unwrap()));
    second.set_player(slot, first.take_player(slot).unwrap());
    let next = second.player(slot).unwrap().recording().unwrap();
    assert!(Arc::ptr_eq(next, &second.shared.recording));
    assert!(!Arc::ptr_eq(next, &owner));
}

#[test]
fn recordings_on_one_thread_have_independent_tick_and_decision_ownership() {
    with_player(|p| {
        let mut first = Econ { on: true, ..Default::default() };
        let mut second = Econ { on: true, ..Default::default() };
        first.session.note_tick();
        let scope = Decision::new(&mut first);
        Economy { p, e: &mut second }.heroes(false, false);
        assert!(second.records.is_empty());
        second.session.note_tick();
        Economy { p, e: &mut second }.heroes(false, false);
        assert_eq!(second.records.len(), 1);
        Economy { p, e: scope.host }.heroes(false, false);
        assert!(scope.host.records.is_empty());
    });
}

#[test]
fn overlapping_threads_own_separate_outer_scopes_and_only_the_latest_tick_records() {
    let mut e = Econ { on: true, ..Default::default() };
    e.session.note_tick();
    let outer = Decision::new(&mut e);
    std::thread::scope(|scope| {
        let host = &mut *outer.host;
        scope
            .spawn(move || {
                host.session.note_tick();
                with_player(|p| {
                    Economy { p, e: host }.heroes(false, false);
                });
            })
            .join()
            .unwrap();
    });
    assert_eq!(outer.host.records.len(), 1);
    outer.record(Trace::Population, &[0, 0], 42, None);
    assert_eq!(e.records.len(), 1);
}

#[test]
fn a_refund_captures_the_exact_fraction_after_crediting_all_five_resources() {
    with_player(|p| {
        let mut e = Econ { on: true, ..Default::default() };
        e.session.note_tick();
        Economy { p, e: &mut e }.refund(1005, -1, 0.75);
        assert_eq!(p.h.calls.iter().filter(|&&c| c == "add").count(), 5);
        assert_eq!(e.records, [vec![8, 3, 5, -1, 0x3f400000, 0, -1, 1, 2, 3, 4, 5, 9]]);
    });
}
