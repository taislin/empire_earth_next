//! TEST ONLY (docs/RUST_PLAN.md R5b.1, tools/sim_capture.py): CNTQ, one record per outermost call of the continent
//! manager's queries and changes (a u32 kind, the inputs, the result: an area as its serial and type, 0xffffffff
//! and -1 for none; a change ends with the FNV-1a 64 of the whole state CNTR records), and CNTN, every
//! `GetTilesNextTo`'s inputs and outputs. Was EEAIContinentManager.cpp's `EEContinentQueryCapture`; only the outermost
//! query of each simulation world owns a record.

#![allow(clippy::unnecessary_cast)]

use crate::astar::world_view::write_world;
use std::cell::RefCell;

use crate::app::capture_record::Record;
use crate::astar::cm::EeAStarCmRecord;
use crate::astar::cm_io;

/// "CNTQ", "CNTN"
pub(crate) const CNTQ: u32 = 0x5154_4e43;
pub(crate) const CNTN: u32 = 0x4e54_4e43;

// the query kinds (the C++'s enum, in its order; 6 CanGetTo, 13 AreConnectedForUnit and 24 UpdateWallUnit are the
// C++'s)
pub(crate) const Q_CONNECTED_IDS: u32 = 1;
pub(crate) const Q_ADJACENT_IDS: u32 = 2;
pub(crate) const Q_HAS_SHORE_TILE: u32 = 3;
pub(crate) const Q_IN_SAME_CONTINENT: u32 = 4;
pub(crate) const Q_IN_SAME_AREA: u32 = 5;
pub(crate) const Q_CHOKE_POINT_AT: u32 = 7;
pub(crate) const Q_CHOKE_POINTS: u32 = 8;
pub(crate) const Q_CONTINENT_CENTER: u32 = 9;
pub(crate) const Q_CONTINENT_TILES: u32 = 10;
pub(crate) const Q_FOREST_AT: u32 = 11;
pub(crate) const Q_HILL_AT: u32 = 12;
pub(crate) const Q_CONNECTED: u32 = 14;
pub(crate) const Q_LARGEST_CONTINENT: u32 = 15;
pub(crate) const Q_PATH_AREA_AT: u32 = 16;
pub(crate) const Q_CONTINENT: u32 = 17;
pub(crate) const Q_SUB_SECTOR_AT: u32 = 18;
pub(crate) const Q_RANDOM_AREA: u32 = 19;
pub(crate) const Q_RANDOM_CONTINENT: u32 = 20;
pub(crate) const Q_NEXT_TO_AREA: u32 = 21;
pub(crate) const Q_REPAIR_PATH_AREA: u32 = 22;
pub(crate) const Q_REMOVE_FOREST_TILE: u32 = 23;

/// The outermost active query owns the record through nested calls.
pub struct Query {
    record: Option<RefCell<Record>>,
}

impl Query {
    pub fn new(kind: u32) -> Query {
        let Some(record) = Record::begin(CNTQ) else { return Query { record: None } };
        Self::begin(kind, record)
    }

    fn begin(kind: u32, mut r: Record) -> Query {
        let nested = write_world(|world| std::mem::replace(&mut world.cm_capturing, true));
        let record = (!nested).then(|| {
            r.u32(kind);
            RefCell::new(r)
        });
        Query { record }
    }
    /// Whether it records (the outermost query, the capture on).
    pub fn on(&self) -> bool {
        self.record.is_some()
    }
    pub fn i(&self, v: i64) {
        if let Some(record) = &self.record {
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
        if let Some(record) = self.record.take() {
            write_world(|world| world.cm_capturing = false);
            record.into_inner().commit();
        }
    }
}

/// CNTN: a `GetTilesNextTo` call's inputs and outputs.
pub fn next_to(x: i32, y: i32, id: u16, result: bool, tiles: &[(i32, i32)]) {
    let Some(mut r) = Record::begin(CNTN) else { return };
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
        {
            let q = Query::begin(Q_CONTINENT, Record::new(CNTQ));
            q.tile(1, 2);
            {
                let inner = Query::begin(Q_PATH_AREA_AT, Record::new(CNTQ));
                assert!(!inner.on());
                inner.i(7);
            }
            assert!(!Query::begin(Q_PATH_AREA_AT, Record::new(CNTQ)).on());
            q.i(-1);
            let mut expected = Record::new(CNTQ);
            expected.u32(Q_CONTINENT);
            expected.i32(1);
            expected.i32(2);
            expected.i32(-1);
            assert_eq!(q.record.as_ref().unwrap().borrow().data, expected.data);
        }
        assert!(!crate::astar::world_view::read_world(|world| world.cm_capturing));
    }
}
