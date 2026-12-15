//! The map's plain members as Rust records and its Load and Save in Rust (RUST_PLAN R5b.4, the twenty-eighth round):
//! `RTSMap`'s block `mF1955F4` (+0x1955f4 in the original) .. `mB195620` and `EEMap`'s `mMapCharacteristics`
//! (+0x19564c) .. `mChecksumCursor` are [`EeUnitsRtsMapFields`] and [`EeUnitsMapFields`], which the C++ classes derive
//! from (ee/EEMap.h; names, C++ types and order kept). `RTSMap::Load`/`Save` (the size, the player count, the tiles of
//! the map's diamond row by row, the terrain mesh) and `EEMap::Load`/`Save` (the base terrain, the re-typing of every
//! tile, the characteristics and the cliff terrain; the original's two era bodies as one sequence) are [`load`] and
//! [`save`] over the save stream and the active map's tile, terrain and mesh operations.

#![allow(non_snake_case)]

use crate::units::rec::MapSource;
use crate::units::save_prim::SaveIo;

/// A map transfer holds its own terrain selection. A mesh load or save
/// reports file status, while loading an absent tile clears its grid slot.
pub trait MapIo: SaveIo {
    fn create_map(&mut self);
    fn load_tile(&mut self, at: [i32; 2], present: bool);
    fn save_tile(&mut self, at: [i32; 2]) -> i32;
    fn load_mesh(&mut self) -> i32;
    fn save_mesh(&mut self) -> i32;
    fn choose_default(&mut self, base_loaded: bool);
    fn valid_tile(&self, at: [i32; 2]) -> bool;
    /// Select the tile's texture table for load_selected_terrain and return its type.
    fn select_terrain(&mut self, at: [i32; 2]) -> Option<i32>;
    fn space_tile(&self, at: [i32; 2]) -> bool;
    fn set_terrain_type(&mut self, at: [i32; 2], terrain_type: i32);
    fn load_selected_terrain(&mut self);
    fn apply_default(&mut self, at: [i32; 2]);
    fn valid_cliff(&self, id: u32) -> bool;
    fn first_cliff(&self) -> u32;
    fn finish_load(&mut self);
}

pub use crate::world::map_fields::{EeUnitsMapFields, EeUnitsRtsMapFields};

/// `kTerrainCliff`, `kTerrainSpace` (ee/EEMap.h)
const TERRAIN_CLIFF: i32 = crate::game_ids::EETerrainType::kTerrainCliff as i32;
const TERRAIN_SPACE: i32 = crate::game_ids::EETerrainType::kTerrainSpace as i32;

const OK: i32 = 0;

/// Access to a map's `RTSMap` and `EEMap` plain records without holding a lock across host calls.
pub trait MapRecords {
    fn read<R>(&self, f: impl FnOnce(&EeUnitsRtsMapFields, &EeUnitsMapFields) -> R) -> R;
    fn update<R>(&self, f: impl FnOnce(&mut EeUnitsRtsMapFields, &mut EeUnitsMapFields) -> R) -> R;
}

impl MapRecords for MapSource {
    fn read<R>(&self, f: impl FnOnce(&EeUnitsRtsMapFields, &EeUnitsMapFields) -> R) -> R {
        MapSource::read(*self, |_, map| f(&map.rts, &map.fields)).expect("map_save: map handle not registered in World")
    }

    fn update<R>(&self, f: impl FnOnce(&mut EeUnitsRtsMapFields, &mut EeUnitsMapFields) -> R) -> R {
        self.edit(|map| f(&mut map.rts, &mut map.fields)).expect("map_save: map handle not registered in World")
    }
}

macro_rules! read_rts {
    ($h:expr, $r:expr, $f:ident, $read:ident) => {{
        let mut v = $r.read(|rec, _| rec.$f);
        let result = $h.$read(&mut v);
        $r.update(|rec, _| rec.$f = v);
        result
    }};
}

macro_rules! read_map {
    ($h:expr, $r:expr, $f:ident, $read:ident) => {{
        let mut v = $r.read(|_, rec| rec.$f);
        let result = $h.$read(&mut v);
        $r.update(|_, rec| rec.$f = v);
        (result, v)
    }};
}

/// The map's diamond, row by row: for each row `y` of a `size`-wide map of height `height`, the first and last
/// column that hold a tile (`left <= x < right + 1`). The left edge shrinks to 0 then grows; the right edge grows to
/// `size - 1`, then shrinks (`Create`'s and `Load`'s walk).
pub fn diamond_rows(size: i32, height: i32) -> Vec<(i32, i32)> {
    let mut rows = Vec::with_capacity(size.max(0) as usize);
    let mut left_shrinking = true;
    let mut right_growing = true;
    let mut right = height;
    let mut left = right.wrapping_sub(1);
    for _ in 0..size {
        rows.push((left, right));
        if left_shrinking {
            if left != 0 {
                left -= 1;
            } else {
                left_shrinking = false;
            }
        } else {
            left += 1;
        }
        if right_growing {
            right += 1;
            if right == size {
                right_growing = false;
                right = size - 1;
            }
        } else {
            right -= 1;
        }
    }
    rows
}

/// `RTSMap::Load`: the width, height and player count, the map made again, its diamond's tiles loaded row by row (the
/// rest NULL), the terrain mesh; the first read error.
fn rts_load(h: &mut impl MapIo, r: &impl MapRecords) -> i32 {
    let mut result = read_rts!(h, r, mL195614, read_long);
    if result != OK {
        return result;
    }
    result = read_rts!(h, r, mL195610, read_long);
    if result != OK {
        return result;
    }
    result = read_rts!(h, r, mU19561C, read_ulong);
    if result != OK {
        return result;
    }
    h.create_map();
    let (size, height) = r.read(|rec, _| (rec.mSize, rec.mL195610));
    for (y, (left, right)) in diamond_rows(size, height).into_iter().enumerate() {
        for x in 0..size {
            h.load_tile([x, y as i32], x >= left && x < right.wrapping_add(1));
        }
    }
    h.load_mesh()
}

/// `RTSMap::Save`: the width, height and player count, every tile there is (row-major), the mesh; the first error.
fn rts_save(h: &mut impl MapIo, r: &impl MapRecords) -> i32 {
    let (width, height, players) = r.read(|rec, _| (rec.mL195614, rec.mL195610, rec.mU19561C));
    let mut result = h.write_long(width);
    if result == OK {
        result = h.write_long(height);
    }
    if result == OK {
        result = h.write_ulong(players);
    }
    if result != OK {
        return result;
    }
    let size = r.read(|rec, _| rec.mSize);
    'rows: for y in 0..size {
        for x in 0..size {
            result = h.save_tile([x, y]);
            if result != OK {
                break 'rows;
            }
        }
    }
    if result == OK {
        result = h.save_mesh();
    }
    result
}

/// `EEMap::Load`: the base's part and the base terrain (an unknown one becomes the default), every valid tile
/// re-typed by its terrain table (a cliff or no table: the default terrain; from 0.204 a space tile is space; a
/// table's media loaded), the characteristics, the cliff terrain (up to 0.203 not saved: the first; later an unusable
/// one becomes the first), the region tables and cliffs. The result: up to 0.203 the characteristics' read, later
/// the cliff terrain's.
fn load(h: &mut impl MapIo, r: &impl MapRecords, major: u32, minor: u32) -> i32 {
    let old = major == 0 && minor <= 0xcb;
    let loaded = rts_load(h, r) == OK && read_map!(h, r, mU195650, read_ulong).0 == OK;
    h.choose_default(loaded);
    let size = r.read(|rec, _| rec.mSize);
    for x in 0..size {
        for y in 0..size {
            let at = [x, y];
            if !h.valid_tile(at) {
                continue;
            }
            match h.select_terrain(at) {
                Some(kind) if kind != TERRAIN_CLIFF => {
                    let kind = if !old && h.space_tile(at) { TERRAIN_SPACE } else { kind };
                    h.set_terrain_type(at, kind);
                    h.load_selected_terrain();
                }
                _ => h.apply_default(at),
            }
        }
    }
    let (characteristics, _) = read_map!(h, r, mMapCharacteristics, read_ulong);
    let (result, use_default) = if old {
        (characteristics, true)
    } else {
        let (status, cliff) = read_map!(h, r, mU19565C, read_ulong);
        (status, !h.valid_cliff(cliff))
    };
    if use_default {
        let cliff = h.first_cliff();
        r.update(|_, rec| rec.mU19565C = cliff);
    }
    h.finish_load();
    result
}

/// `EEMap::Save`: the base's part, the base terrain, the characteristics and the cliff terrain; the first error.
fn save(h: &mut impl MapIo, r: &impl MapRecords) -> i32 {
    let mut result = rts_save(h, r);
    if result != OK {
        return result;
    }
    let (terrain, flags, cliff) = r.read(|_, rec| (rec.mU195650, rec.mMapCharacteristics, rec.mU19565C));
    result = h.write_ulong(terrain);
    if result != OK {
        return result;
    }
    result = h.write_ulong(flags);
    if result == OK {
        result = h.write_ulong(cliff);
    }
    result
}

pub fn ee_units_map_load(host: &mut impl MapIo, map_handle: u64, major: u32, minor: u32) -> i32 {
    load(host, &MapSource::Installed(map_handle), major, minor)
}
pub fn ee_units_map_save(host: &mut impl MapIo, map_handle: u64) -> i32 {
    save(host, &MapSource::Installed(map_handle))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::save_prim::Primitive;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    struct TestRecs {
        rts: Rc<RefCell<EeUnitsRtsMapFields>>,
        map: RefCell<EeUnitsMapFields>,
    }

    impl TestRecs {
        fn new(rts: EeUnitsRtsMapFields, map: EeUnitsMapFields) -> Self {
            Self { rts: Rc::new(RefCell::new(rts)), map: RefCell::new(map) }
        }
    }

    impl MapRecords for TestRecs {
        fn read<R>(&self, f: impl FnOnce(&EeUnitsRtsMapFields, &EeUnitsMapFields) -> R) -> R {
            f(&self.rts.borrow(), &self.map.borrow())
        }
        fn update<R>(&self, f: impl FnOnce(&mut EeUnitsRtsMapFields, &mut EeUnitsMapFields) -> R) -> R {
            f(&mut self.rts.borrow_mut(), &mut self.map.borrow_mut())
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Created,
        LoadMesh,
        SaveMesh,
        Choose(bool),
        Assign(i32, i32, i32),
        Media,
        Default(i32, i32),
        Finished,
    }
    #[derive(Default)]
    struct Map {
        words: Vec<i64>,
        at: usize,
        fail_read: Option<usize>,
        reads: usize,
        tiles: BTreeMap<(i32, i32), bool>,
        terrain: BTreeMap<(i32, i32), i32>,
        space: Vec<(i32, i32)>,
        fail_tile: Option<(i32, i32)>,
        log: Vec<Event>,
        rts: Option<Rc<RefCell<EeUnitsRtsMapFields>>>,
        cliff_valid: bool,
    }

    impl SaveIo for Map {
        fn transfer(&mut self, field: Primitive<'_>) -> i32 {
            match field {
                Primitive::ReadU32(_) | Primitive::ReadI32(_) => {
                    self.reads += 1;
                    if self.fail_read == Some(self.reads) {
                        return 3;
                    }
                    let word = self.words[self.at];
                    self.at += 1;
                    match field {
                        Primitive::ReadU32(v) => *v = word as u32,
                        Primitive::ReadI32(v) => *v = word as i32,
                        _ => unreachable!(),
                    }
                }
                Primitive::WriteU32(v) => self.words.push(i64::from(v)),
                Primitive::WriteI32(v) => self.words.push(i64::from(v)),
                _ => panic!("unexpected map field"),
            }
            0
        }
    }
    impl MapIo for Map {
        fn create_map(&mut self) {
            let mut rts = self.rts.as_ref().unwrap().borrow_mut();
            rts.mSize = rts.mL195614 + rts.mL195610;
            self.log.push(Event::Created);
        }
        fn load_tile(&mut self, [x, y]: [i32; 2], present: bool) {
            self.tiles.insert((x, y), present);
        }
        fn save_tile(&mut self, [x, y]: [i32; 2]) -> i32 {
            if self.fail_tile == Some((x, y)) {
                return 3;
            }
            if self.valid_tile([x, y]) {
                self.words.push(i64::from(x) * 100 + i64::from(y));
            }
            0
        }
        fn load_mesh(&mut self) -> i32 {
            self.log.push(Event::LoadMesh);
            0
        }
        fn save_mesh(&mut self) -> i32 {
            self.log.push(Event::SaveMesh);
            0
        }
        fn choose_default(&mut self, loaded: bool) {
            self.log.push(Event::Choose(loaded));
        }
        fn valid_tile(&self, [x, y]: [i32; 2]) -> bool {
            self.tiles.get(&(x, y)) == Some(&true)
        }
        fn select_terrain(&mut self, [x, y]: [i32; 2]) -> Option<i32> {
            self.terrain.get(&(x, y)).copied()
        }
        fn space_tile(&self, [x, y]: [i32; 2]) -> bool {
            self.space.contains(&(x, y))
        }
        fn set_terrain_type(&mut self, [x, y]: [i32; 2], terrain_type: i32) {
            self.log.push(Event::Assign(x, y, terrain_type));
        }
        fn load_selected_terrain(&mut self) {
            self.log.push(Event::Media);
        }
        fn apply_default(&mut self, [x, y]: [i32; 2]) {
            self.log.push(Event::Default(x, y));
        }
        fn valid_cliff(&self, _: u32) -> bool {
            self.cliff_valid
        }
        fn first_cliff(&self) -> u32 {
            77
        }
        fn finish_load(&mut self) {
            self.log.push(Event::Finished);
        }
    }
    #[test]
    fn saving_stops_at_the_first_bad_tile_before_the_mesh() {
        let recs = TestRecs::new(EeUnitsRtsMapFields { mSize: 2, ..Default::default() }, EeUnitsMapFields::default());
        let mut h = Map { fail_tile: Some((1, 0)), ..Default::default() };
        h.tiles.insert((0, 0), true);
        h.tiles.insert((0, 1), true);
        assert_eq!(save(&mut h, &recs), 3);
        assert_eq!(h.words.len(), 4);
        assert!(h.log.is_empty());
    }

    #[test]
    fn failed_cliff_read_validates_the_existing_value_and_finishes() {
        for (cliff_valid, expected) in [(true, 42), (false, 77)] {
            let recs =
                TestRecs::new(EeUnitsRtsMapFields::default(), EeUnitsMapFields { mU19565C: 42, ..Default::default() });
            let mut h = Map {
                words: vec![0, 0, 0, 5, 6],
                fail_read: Some(6),
                cliff_valid,
                rts: Some(Rc::clone(&recs.rts)),
                ..Default::default()
            };
            assert_eq!(load(&mut h, &recs, 0, 0xcc), 3);
            assert_eq!(recs.map.borrow().mU19565C, expected);
            assert_eq!(h.log.last(), Some(&Event::Finished));
        }
    }

    #[test]
    fn the_diamond() {
        // a 3 x 2 map: size 5, rows from the height
        assert_eq!(diamond_rows(5, 2), vec![(1, 2), (0, 3), (0, 4), (1, 4), (2, 3)]);
        assert_eq!(diamond_rows(0, 2), vec![]);
    }

    #[test]
    fn save_then_load() {
        let recs = TestRecs::new(
            EeUnitsRtsMapFields { mL195614: 3, mL195610: 2, mSize: 5, mU19561C: 4, ..Default::default() },
            EeUnitsMapFields { mU195650: 6, mMapCharacteristics: 0x11, mU19565C: 2, ..Default::default() },
        );
        let mut h = Map::default();
        for (y, (l, r)) in diamond_rows(5, 2).into_iter().enumerate() {
            for x in 0..5 {
                h.tiles.insert((x, y as i32), x >= l && x <= r);
            }
        }
        assert_eq!(save(&mut h, &recs), 0);
        // width, height, players, 17 tiles row-major, (mesh), base terrain, characteristics, cliff
        assert_eq!(&h.words[..4], &[3, 2, 4, 100]);
        assert_eq!(h.words.len(), 3 + 17 + 3);
        assert_eq!(h.log, vec![Event::SaveMesh]);
        let tiles = h.tiles.clone();
        let back = TestRecs::new(EeUnitsRtsMapFields::default(), EeUnitsMapFields::default());
        // the file without the tiles' own words (the tile loads read nothing here)
        let words: Vec<i64> = [&h.words[..3], &h.words[20..]].concat();
        let mut l = Map { words, cliff_valid: true, rts: Some(Rc::clone(&back.rts)), ..Default::default() };
        l.terrain.insert((1, 0), 4);
        l.terrain.insert((2, 1), TERRAIN_CLIFF);
        l.space.push((1, 0));
        assert_eq!(load(&mut l, &back, 0, 0x110), 0);
        assert_eq!(l.tiles, tiles);
        let back_rts = back.rts.borrow();
        let back_map = back.map.borrow();
        assert_eq!((back_rts.mL195614, back_rts.mL195610, back_rts.mU19561C, back_rts.mSize), (3, 2, 4, 5));
        assert_eq!(
            *back_map,
            EeUnitsMapFields { mU195650: 6, mMapCharacteristics: 0x11, mU19565C: 2, ..Default::default() }
        );
        // the valid tiles by column: (1, 0) space; (2, 1) a cliff: the default; the others no table: the default
        assert!(l.log.starts_with(&[Event::Created, Event::LoadMesh, Event::Choose(true)]));
        assert!(l.log.windows(2).any(|w| w == [Event::Assign(1, 0, TERRAIN_SPACE), Event::Media]));
        assert_eq!(l.log.iter().filter(|e| matches!(e, Event::Default(..))).count(), 16);
        assert!(l.log.contains(&Event::Default(2, 1)));
        assert_eq!(l.log.last(), Some(&Event::Finished));
    }

    #[test]
    fn the_old_saves_and_failures() {
        // up to 0.203: no space tiles, no cliff terrain saved (the first), the characteristics' result
        let recs =
            TestRecs::new(EeUnitsRtsMapFields::default(), EeUnitsMapFields { mU19565C: 5, ..Default::default() });
        let mut h = Map { words: vec![1, 1, 2, 9, 0x22], rts: Some(Rc::clone(&recs.rts)), ..Default::default() };
        // a 1 x 1 map: size 2, the diamond's tiles (0,0),(1,0)? rows (0, 1), (0, 1)
        h.space.push((0, 0));
        h.terrain.insert((0, 0), 4);
        assert_eq!(load(&mut h, &recs, 0, 0xcb), 0);
        assert_eq!(
            (recs.map.borrow().mU195650, recs.map.borrow().mMapCharacteristics, recs.map.borrow().mU19565C),
            (9, 0x22, 77)
        );
        assert!(h.log.contains(&Event::Assign(0, 0, 4)));
        // later: an unusable cliff terrain becomes the first; the cliff read's result is the load's
        let recs = TestRecs::new(EeUnitsRtsMapFields::default(), EeUnitsMapFields::default());
        let mut h = Map { words: vec![1, 1, 2, 9, 0x22, 40], rts: Some(Rc::clone(&recs.rts)), ..Default::default() };
        assert_eq!(load(&mut h, &recs, 0, 0xcc), 0);
        assert_eq!(recs.map.borrow().mU19565C, 77);
        // a failed base read: the default picked as not loaded, the tiles still re-typed, the reads go on
        let recs = TestRecs::new(EeUnitsRtsMapFields::default(), EeUnitsMapFields::default());
        let mut h = Map {
            words: vec![1, 1, 2, 0x22, 3],
            fail_read: Some(4),
            cliff_valid: true,
            rts: Some(Rc::clone(&recs.rts)),
            ..Default::default()
        };
        assert_eq!(load(&mut h, &recs, 0, 0x110), 0);
        assert!(h.log.contains(&Event::Choose(false)));
        assert_eq!((recs.map.borrow().mMapCharacteristics, recs.map.borrow().mU19565C), (0x22, 3));
        // a failed width read: nothing made
        let mut h = Map { words: vec![], fail_read: Some(1), ..Default::default() };
        let recs = TestRecs::new(EeUnitsRtsMapFields::default(), EeUnitsMapFields::default());
        assert_eq!(rts_load(&mut h, &recs), 3);
        assert!(h.log.is_empty());
    }
}
