//! `EEAirTrafficControl`'s Load (0x54f75c) and Save (0x54fead) over the Rust state (atc.rs [`EeUnitsAtc`]) and the
//! file's primitives (player_save.rs's host, `EESavePrimitive`).
//!
//! Kept quirks: the airports cleared without their references (a load starts from a new player's empty control);
//! an airport's id stored whatever its read returned; an airport kept once its item count was read even when one
//! of its items failed (the loop ends there); an item's kind carried from the item before when its read fails (the
//! item is dropped); kind 1 a landing, any other a takeoff; the cargo totals read into their old values; the save's
//! item count the landings plus the takeoffs, the landings first. A loaded unit is its saved id (the original's
//! `reinterpret_cast`) until `RepairPointers`.

#![allow(clippy::unnecessary_cast)]

use crate::units::atc::{EeUnitsAtc, Item, Slot, Unit};
use crate::units::save_prim::SaveIo;

const OK: i32 = 0;

/// `EEAirTrafficControl::Load`: the airports with their queued planes (unit ids), then the cargo totals; the first
/// read error.
pub fn load<H: SaveIo + ?Sized>(a: &mut EeUnitsAtc, h: &mut H) -> i32 {
    let mut item = Item::new(std::ptr::null_mut(), 0);
    let mut slots: u32 = 0;
    let mut items: u32 = 0;
    let mut id: u32 = 0;
    a.slots.clear();
    let mut result = h.read_ulong(&mut slots);
    if result != OK {
        return result;
    }
    let mut i: u32 = 0;
    while i < slots && result == OK {
        result = h.read_ulong(&mut id);
        let mut slot = Slot::new(id as usize as Unit);
        if result == OK {
            result = h.read_ulong(&mut items);
            if result == OK {
                let mut j: u32 = 0;
                while j < items && result == OK {
                    result = h.read_ulong(&mut id);
                    item.unit = crate::units::player_objects::UnitPtrHandle::from_raw(id as usize);
                    if result == OK {
                        result = h.read_ulong(&mut item.kind);
                        if result == OK {
                            if item.kind == 1 {
                                slot.landing.push_back(item);
                            } else {
                                slot.takeoff.push_back(item);
                            }
                        }
                    }
                    j += 1;
                }
                a.slots.push(slot);
            }
        }
        i += 1;
    }
    if result != OK {
        return result;
    }
    result = h.read_long(&mut a.max_cargo);
    if result == OK {
        result = h.read_long(&mut a.used_cargo);
    }
    result
}

struct SavedSlot {
    airport: u32,
    requests: Vec<(u32, u32)>,
}

/// Resolve the owner, control and all unit IDs before any file operations.
/// No live unit handles are needed when the archive writer runs.
pub(super) struct Snapshot {
    slots: Vec<SavedSlot>,
    max_cargo: i32,
    used_cargo: i32,
}

pub(super) struct AirTraffic(pub usize);

impl super::player::PlayerQuery for AirTraffic {
    type Output = Snapshot;
    fn read(self, world: &crate::World, player: u64) -> Snapshot {
        let id =
            world.player_by_handle(player).and_then(|p| p.objects.mAirTraffic[self.0]).expect("player air traffic");
        let control = world.atcs().get(id).expect("live air traffic");
        Snapshot::capture(control, |u| super::rec::unit_in(world, u as u64).map_or(0, |u| u.rts.mUnitID as u32))
    }
}

impl Snapshot {
    fn capture(control: &EeUnitsAtc, ids: impl Fn(Unit) -> u32) -> Self {
        let slots = control
            .slots
            .iter()
            .map(|slot| SavedSlot {
                airport: ids(slot.airport_ptr()),
                requests: slot
                    .landing
                    .iter()
                    .chain(slot.takeoff.iter())
                    .map(|item| (ids(item.unit_ptr()), item.kind))
                    .collect(),
            })
            .collect();
        Self { slots, max_cargo: control.max_cargo, used_cargo: control.used_cargo }
    }

    /// Airports in slot order, landings before takeoffs, cargo totals last.
    pub(super) fn save(&self, h: &mut impl SaveIo) -> i32 {
        let mut result = h.write_ulong(self.slots.len() as u32);
        for slot in &self.slots {
            if result != OK {
                return result;
            }
            result = h.write_ulong(slot.airport);
            if result != OK {
                return result;
            }
            result = h.write_ulong(slot.requests.len() as u32);
            for &(unit, kind) in &slot.requests {
                if result != OK {
                    return result;
                }
                result = h.write_ulong(unit);
                if result != OK {
                    return result;
                }
                result = h.write_ulong(kind);
            }
        }
        if result == OK {
            result = h.write_long(self.max_cargo);
        }
        if result == OK {
            result = h.write_long(self.used_cargo);
        }
        result
    }
}

// ---- FFI

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::save_prim::Primitive;
    use std::collections::VecDeque;

    /// A file of numbers; a failing read or write by count.
    #[derive(Default)]
    struct File {
        words: VecDeque<i64>,
        reads: usize,
        writes: usize,
        fail_read: Option<usize>,
        fail_write: Option<usize>,
    }

    impl SaveIo for File {
        fn transfer(&mut self, field: Primitive<'_>) -> i32 {
            use Primitive::*;
            match field {
                WriteU32(_) | WriteI32(_) => {
                    self.writes += 1;
                    if self.fail_write == Some(self.writes) {
                        return 4;
                    }
                    self.words.push_back(match field {
                        WriteU32(v) => i64::from(v),
                        WriteI32(v) => i64::from(v),
                        _ => unreachable!(),
                    });
                }
                ReadU32(_) | ReadI32(_) => {
                    self.reads += 1;
                    if self.fail_read == Some(self.reads) {
                        return 2;
                    }
                    let Some(v) = self.words.pop_front() else { return 2 };
                    match field {
                        ReadU32(out) => *out = v as u32,
                        ReadI32(out) => *out = v as i32,
                        _ => unreachable!(),
                    }
                }
                _ => panic!("unexpected field {field:?}"),
            }
            0
        }
    }
    fn u(id: usize) -> Unit {
        id as Unit
    }

    fn slot(airport: usize, landing: &[(usize, u32)], takeoff: &[(usize, u32)]) -> Slot {
        let mut s = Slot::new(u(airport));
        s.landing = landing.iter().map(|&(id, kind)| Item::new(u(id), kind)).collect();
        s.takeoff = takeoff.iter().map(|&(id, kind)| Item::new(u(id), kind)).collect();
        s
    }

    fn sample() -> EeUnitsAtc {
        EeUnitsAtc {
            slots: vec![
                slot(0x0300_0010, &[(0x0300_0021, 1), (0x0300_0022, 1)], &[(0x0300_0023, 2)]),
                slot(0x0300_0030, &[], &[]),
            ],
            max_cargo: 40,
            used_cargo: 12,
        }
    }

    /// A test unit is its own id.
    fn ids(unit: Unit) -> u32 {
        unit as usize as u32
    }

    #[test]
    fn snapshot_resolves_live_units_and_survives_world_teardown() {
        use crate::units::player::PlayerQuery;
        let mut world = crate::World::new();
        let [airport, plane] = [41, 72].map(|id| {
            let mut u = Box::new(crate::world::unit::Unit::new(true));
            u.rts.mUnitID = id;
            world.units_mut().insert(u, false).1 as usize
        });
        let control = world.atcs_mut().insert(EeUnitsAtc {
            slots: vec![slot(airport, &[(plane, 1)], &[(0, 2)])],
            max_cargo: 14,
            used_cargo: 2,
        });
        let mut p = Box::new(crate::world::Player::new());
        p.objects.mAirTraffic[0] = Some(control);
        let player = world.register_unplaced_player(p);
        let snapshot = AirTraffic(0).read(&world, player);
        drop(world);
        let mut f = File::default();
        assert_eq!(snapshot.save(&mut f), OK);
        assert_eq!(f.words, [1, 41, 2, 72, 1, 0, 2, 14, 2]);
    }

    #[test]
    fn save_writes_the_original_layout_and_load_reads_it_back() {
        let mut f = File::default();
        assert_eq!(Snapshot::capture(&sample(), ids).save(&mut f), OK);
        let words: Vec<i64> = f.words.iter().copied().collect();
        assert_eq!(
            words,
            vec![2, 0x0300_0010, 3, 0x0300_0021, 1, 0x0300_0022, 1, 0x0300_0023, 2, 0x0300_0030, 0, 40, 12]
        );
        let mut b = EeUnitsAtc { slots: vec![slot(1, &[], &[])], ..Default::default() };
        assert_eq!(load(&mut b, &mut f), OK);
        assert_eq!(b, sample());
    }

    #[test]
    fn a_failed_item_keeps_its_airport_and_ends_the_load() {
        let mut f = File::default();
        Snapshot::capture(&sample(), ids).save(&mut f);
        let words = f.words.clone();
        // reads: slots, id, items, unit 1, kind 1, unit 2 (fails)
        let mut b = EeUnitsAtc::default();
        assert_eq!(load(&mut b, &mut File { words: words.clone(), fail_read: Some(6), ..Default::default() }), 2);
        assert_eq!(b.slots, vec![slot(0x0300_0010, &[(0x0300_0021, 1)], &[])]);
        assert_eq!((b.max_cargo, b.used_cargo), (0, 0));
        // a failed slot count: nothing but the clear
        let mut c = EeUnitsAtc { slots: vec![slot(5, &[], &[])], ..Default::default() };
        assert_eq!(load(&mut c, &mut File { words: words.clone(), fail_read: Some(1), ..Default::default() }), 2);
        assert!(c.slots.is_empty());
        // the used cargo's read fails: the maximum is in, the used total keeps its old value
        let mut d = EeUnitsAtc { used_cargo: 7, ..Default::default() };
        assert_eq!(load(&mut d, &mut File { words, fail_read: Some(13), ..Default::default() }), 2);
        assert_eq!((d.max_cargo, d.used_cargo), (40, 7));
    }

    #[test]
    fn a_failed_kind_read_drops_the_item() {
        // one airport, two items; the second item's kind read (the 7th read) fails
        let words: VecDeque<i64> = [1, 0x10, 2, 0x21, 1, 0x22].into_iter().collect();
        let mut a = EeUnitsAtc::default();
        assert_eq!(load(&mut a, &mut File { words, fail_read: Some(7), ..Default::default() }), 2);
        assert_eq!(a.slots, vec![slot(0x10, &[(0x21, 1)], &[])]);
    }

    #[test]
    fn a_failed_write_stops_the_save() {
        let mut f = File { fail_write: Some(2), ..Default::default() };
        assert_eq!(Snapshot::capture(&sample(), ids).save(&mut f), 4);
        assert_eq!(f.writes, 2);
        assert_eq!(f.words.len(), 1);
    }
}
