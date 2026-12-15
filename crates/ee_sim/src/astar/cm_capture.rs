//! TEST ONLY (docs/RUST_PLAN.md R5b.1, tools/sim_capture.py): CNTQ, one record per outermost call of the continent
//! manager's queries and changes (a u32 kind, the inputs, the result: an area as its serial and type, 0xffffffff
//! and -1 for none; a change ends with the FNV-1a 64 of the whole state CNTR records), and CNTN, every
//! `GetTilesNextTo`'s inputs and outputs. Was EEAIContinentManager.cpp's `EEContinentQueryCapture`; only the outermost
//! query of each simulation world owns a record.

#![allow(clippy::unnecessary_cast)]

use crate::app::capture::Recording;
use std::cell::RefCell;
use std::sync::{atomic::Ordering, Arc};

use crate::app::capture_record::Record;
use crate::astar::cm::EeAStarCmRecord;
use crate::astar::cm_io;

/// "CNTQ", "CNTN"
pub(crate) const CNTQ: u32 = 0x5154_4e43;
pub(crate) const CNTN: u32 = 0x4e54_4e43;

/// Wire values written as the first word of each CNTQ record.
#[derive(Clone, Copy)]
#[repr(u32)]
pub(super) enum Kind {
    ConnectedIds = 1,
    AdjacentIds = 2,
    HasShoreTile = 3,
    InSameContinent = 4,
    InSameArea = 5,
    CanGetTo = 6,
    ChokePointAt = 7,
    ChokePoints = 8,
    ContinentCenter = 9,
    ContinentTiles = 10,
    ForestAt = 11,
    HillAt = 12,
    ConnectedForUnit = 13,
    Connected = 14,
    LargestContinent = 15,
    PathAreaAt = 16,
    Continent = 17,
    SubSectorAt = 18,
    RandomArea = 19,
    RandomContinent = 20,
    NextToArea = 21,
    RepairPathArea = 22,
    RemoveForestTile = 23,
    UpdateWallUnit = 24,
}

/// The outermost active query owns the record through nested calls.
pub struct Query {
    record: Option<(Arc<Recording>, RefCell<Record>)>,
}

impl Query {
    pub(super) fn new(manager: &EeAStarCmRecord, kind: Kind) -> Query {
        Self::begin(manager.tables().recording.as_ref(), kind)
    }

    pub(super) fn in_world(world: &crate::World, kind: Kind) -> Query {
        Self::begin(Some(&world.shared.recording), kind)
    }

    fn begin(owner: Option<&Arc<Recording>>, kind: Kind) -> Query {
        let record = owner
            .filter(|stream| stream.active() && !stream.continent_query.swap(true, Ordering::Relaxed))
            .map(|stream| {
                let mut record = Record::for_recording(CNTQ, stream.clone());
                record.u32(kind as u32);
                (stream.clone(), RefCell::new(record))
            });
        Query { record }
    }
    /// Whether it records (the outermost query, the capture on).
    pub fn on(&self) -> bool {
        self.record.is_some()
    }
    pub fn i(&self, v: i64) {
        if let Some((_, record)) = &self.record {
            record.borrow_mut().i32(v as i32);
        }
    }
    pub fn tile(&self, x: i64, y: i64) {
        self.i(x);
        self.i(y);
    }
    /// An area as its serial and type, -1 -1 for none.
    pub fn area(&self, h: u64) {
        if !self.on() {
            return;
        }
        if h == 0 {
            self.i(-1);
            self.i(-1);
        } else if let Some((serial, area_type)) = crate::astar::objects::with_area(h, |a, _| (a.serial, a.area_type)) {
            self.i(serial as i64);
            self.i(area_type as i64);
        }
    }
    pub(super) fn area_in(&self, world: &crate::World, h: u64) {
        if !self.on() {
            return;
        }
        if h == 0 {
            self.i(-1);
            self.i(-1);
        } else if let Some(base) = crate::astar::objects::area_ref_in(world.areas(), world.towns(), h) {
            self.i(i64::from(base.area.serial));
            self.i(i64::from(base.area.area_type));
        }
    }
    pub fn shorts(&self, v: &[u16]) {
        self.i(v.len() as i64);
        for &s in v {
            self.i(s as i64);
        }
    }
    pub fn points(&self, v: &[(i32, i32)]) {
        self.i(v.len() as i64);
        for &(x, y) in v {
            self.tile(x as i64, y as i64);
        }
    }
    pub fn areas(&self, v: &[u64]) {
        self.i(v.len() as i64);
        for &h in v {
            self.area(h);
        }
    }
    /// A change's end: the state's digest (CNTR's).
    pub fn state(&self, r: &EeAStarCmRecord) {
        if self.on() {
            let d = cm_io::capture_digest(r);
            self.i(d as i64);
            self.i((d >> 32) as i64);
        }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        if let Some((owner, record)) = self.record.take() {
            owner.continent_query.store(false, Ordering::Relaxed);
            record.into_inner().commit();
        }
    }
}

/// CNTN: a `GetTilesNextTo` call's inputs and outputs.
pub fn next_to(manager: &EeAStarCmRecord, x: i32, y: i32, id: u16, result: bool, tiles: &[(i32, i32)]) {
    let Some(owner) = manager.tables().recording.as_ref().filter(|owner| owner.active()) else { return };
    let mut r = Record::for_recording(CNTN, owner.clone());
    r.i32(x as i32);
    r.i32(y as i32);
    r.u32(id as u32);
    r.u32(result as u32);
    r.u32(tiles.len() as u32);
    for &(tx, ty) in tiles {
        r.i32(tx as i32);
        r.i32(ty as i32);
    }
    r.commit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_outermost_query_owns_a_record() {
        use crate::app::capture::{record_bytes, tests::recorded};
        let bytes = recorded(|owner| {
            let mut manager = EeAStarCmRecord::new();
            manager.tables_mut().recording = Some(owner.clone());
            {
                let q = Query::new(&manager, Kind::Continent);
                q.tile(1, 2);
                {
                    let inner = Query::new(&manager, Kind::PathAreaAt);
                    assert!(!inner.on());
                    inner.i(7);
                }
                assert!(!Query::new(&manager, Kind::PathAreaAt).on());
                q.i(-1);
            }
            assert!(!owner.continent_query.load(Ordering::Relaxed));
        });
        let payload: Vec<u8> = [17u32, 1, 2, u32::MAX].into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(bytes, record_bytes(CNTQ, &payload));
    }

    #[test]
    fn movement_and_wall_queries_keep_their_wire_numbers() {
        use crate::app::capture::{record_bytes, tests::recorded};
        let bytes = recorded(|owner| {
            let mut manager = EeAStarCmRecord::new();
            manager.tables_mut().recording = Some(owner.clone());
            for kind in [Kind::CanGetTo, Kind::ConnectedForUnit, Kind::UpdateWallUnit] {
                let query = Query::new(&manager, kind);
                query.tile(-1, 7);
            }
        });
        let expected: Vec<_> = [6_u32, 13, 24]
            .into_iter()
            .flat_map(|kind| {
                let payload: Vec<_> = [kind, u32::MAX, 7].into_iter().flat_map(u32::to_le_bytes).collect();
                record_bytes(CNTQ, &payload)
            })
            .collect();
        assert_eq!(bytes, expected);
    }
}
