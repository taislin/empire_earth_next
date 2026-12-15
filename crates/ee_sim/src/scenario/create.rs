//! The Create Units effect (`EESMEffect::CreateUnits`): how many units an object's effect makes and for whom. A
//! dynamic object, or one with no units that does not pick on the map, creates a random count (its minimum to its
//! maximum) of a picked class for one chosen owner each; otherwise each of its units is copied once for the first
//! existing unit's player. Placing and finishing each unit (`FindPlacement`, `CreateUnit` or a wall, the flight,
//! power and attribute set-up, the sound) stays the C++'s, one write per unit (`Host::create_unit`).

#![allow(clippy::unnecessary_cast)]

use crate::scenario::condition::choose_player_recorded;
use crate::scenario::fields::EeScenarioObjectFields;
use crate::scenario::host::ScenarioRead;
use crate::scenario::host::*;

/// `EESMEffect::CreateUnits` over object `object` (not NULL) with its numbers `f` (read on entry, as the original
/// read them; its units are read live): whether it created units (the C++ then makes them the object's).
pub fn create_units<H: Host>(h: &mut H, object: i32, f: &EeScenarioObjectFields) -> bool {
    let create = !f.mIsSelectOnMap && (h.read(ScenarioRead::ObjectUnitCount(object)) <= 0 || f.mIsDynamic);
    let count: u32 = if create {
        h.read(ScenarioRead::Random(f.mMinCount as i32, f.mMaxCount as i32)) as i32 as u32
    } else {
        h.read(ScenarioRead::ObjectUnitCount(object)) as u32
    };
    let mut i: u32 = 0;
    while i < count {
        let players: Vec<i32> = if create {
            choose_player_recorded(h, f.mOwner as i32, true, true).1
        } else {
            // the first existing unit's player
            let mut first = Vec::new();
            let mut j: u32 = 0;
            while j < count {
                let unit = h.read(ScenarioRead::ObjectUnitAt(object, j as i32)) as i32;
                j += 1;
                if h.object_unit(unit).is_some() {
                    first.push(h.read(ScenarioRead::UnitPlayer(unit)) as i32);
                    break;
                }
            }
            first
        };
        for &player in &players {
            if h.read(ScenarioRead::PlayerExists(player)) == 0 {
                continue;
            }
            let unit_type;
            if create {
                unit_type = h.read(ScenarioRead::ObjectPick(object)) as i32;
                if unit_type < 0 || h.read(ScenarioRead::ClassExists(unit_type)) == 0 {
                    continue;
                }
            } else {
                let unit = h.read(ScenarioRead::ObjectUnitAt(object, i as i32)) as i32;
                if !h.object_unit(unit).is_some_and(|u| u.alive) {
                    continue;
                }
                unit_type = h.read(ScenarioRead::UnitClassType(unit)) as i32;
            }
            h.create_unit(player, unit_type, create, i);
        }
        i += 1;
    }
    create
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Units by id: (flags, class type, player); the object's list; players 1..=3 exist; the log of the draws, picks
    /// and writes.
    struct World {
        units: Vec<(Option<bool>, i64, i64)>,
        list: Vec<i32>,
        picks: Vec<i64>,
        log: Vec<String>,
    }

    impl Host for World {
        fn object_unit(&mut self, id: i32) -> Option<ObjectUnit> {
            self.units.get(id.max(0) as usize)?.0.map(|alive| ObjectUnit { alive, ..Default::default() })
        }
        fn read(&mut self, op: ScenarioRead) -> i64 {
            let u = |a: i32| self.units.get(a.max(0) as usize).copied().unwrap_or((None, 0, 0));
            match op {
                ScenarioRead::ObjectUnitCount(_a) => self.list.len() as i64,
                ScenarioRead::ObjectUnitAt(_a, b) => self.list[b as usize] as i64,
                ScenarioRead::Random(a, b) => {
                    self.log.push(format!("random {a} {b}"));
                    b as i64
                }
                ScenarioRead::NumPlayers => 4,
                ScenarioRead::PlayerExists(a) => (1..=3).contains(&a) as i64,
                ScenarioRead::PlayerHuman(a) => (a == 1) as i64,
                ScenarioRead::PlayerComputer(a) => (a >= 2) as i64,
                ScenarioRead::CaptureSeed => -1,
                ScenarioRead::ObjectPick(_a) => self.picks.remove(0),
                ScenarioRead::ClassExists(a) => (a != 9) as i64,
                ScenarioRead::UnitClassType(a) => u(a).1,
                ScenarioRead::UnitPlayer(a) => u(a).2,
                _ => panic!("read {op:?}"),
            }
        }
        fn create_unit(&mut self, player: i32, unit_type: i32, create: bool, index: u32) {
            self.log.push(format!("unit {player} {unit_type} {} {index}", i32::from(create)));
        }
    }

    fn world() -> World {
        World {
            units: vec![(None, 0, 0), (Some(true), 20, 2), (Some(false), 21, 3), (Some(true), 22, 3)],
            list: vec![],
            picks: vec![],
            log: vec![],
        }
    }

    #[test]
    fn an_empty_object_creates_a_random_count_for_the_chosen_owner() {
        let mut w = world();
        w.picks = vec![5, -1, 9];
        // owner 9: player 3; the draw answers the maximum
        let f = EeScenarioObjectFields { mOwner: 9, mMinCount: 1, mMaxCount: 3, ..Default::default() };
        assert!(create_units(&mut w, 4, &f));
        // no class (-1) and a class missing from the table (9) make nothing
        assert_eq!(w.log, ["random 1 3", "unit 3 5 1 0"]);
        // a missing owner makes nothing either
        let mut w = world();
        let f = EeScenarioObjectFields { mOwner: 11, mMinCount: 2, mMaxCount: 2, ..Default::default() };
        assert!(create_units(&mut w, 4, &f));
        assert_eq!(w.log, ["random 2 2"]);
    }

    #[test]
    fn an_object_containing_units_copies_the_living_ones_for_the_first_units_player() {
        let mut w = world();
        // unit 0 is gone, unit 2 dead: the player is unit 1's (2); units 1 and 3 copied
        w.list = vec![0, 1, 2, 3];
        let f = EeScenarioObjectFields { mIsSelectOnMap: true, mIsDynamic: true, ..Default::default() };
        assert!(!create_units(&mut w, 4, &f));
        assert_eq!(w.log, ["unit 2 20 0 1", "unit 2 22 0 3"]);
        // a static object with units that does not pick on the map copies too; a dynamic one creates
        let mut w = world();
        w.list = vec![3];
        assert!(!create_units(&mut w, 4, &EeScenarioObjectFields::default()));
        assert_eq!(w.log, ["unit 3 22 0 0"]);
        let mut w = world();
        w.list = vec![3];
        w.picks = vec![7];
        let f =
            EeScenarioObjectFields { mIsDynamic: true, mOwner: 8, mMinCount: 1, mMaxCount: 1, ..Default::default() };
        assert!(create_units(&mut w, 4, &f));
        assert_eq!(w.log, ["random 1 1", "unit 2 7 1 0"]);
    }
}
