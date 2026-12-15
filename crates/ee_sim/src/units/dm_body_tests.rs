use super::*;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Bind(u64),
    Value,
    Coordinate,
    Flag,
    New(bool),
    Loaded(u64, (i64, i64)),
    Repair(u64),
    Dispose(u64, bool),
}
#[derive(Default)]
struct World {
    units: BTreeMap<u64, Vec<u64>>,
    sources: BTreeMap<u64, Source>,
    reads: std::cell::Cell<usize>,
    scopes: std::cell::Cell<usize>,
    log: Vec<Event>,
    added: Vec<(u64, u64, bool)>,
    removed: Vec<(u64, [i32; 2], bool)>,
    tiles: BTreeMap<u64, Vec<u64>>,
    dops: BTreeMap<u64, Image>,
    viewer: Viewer,
    visible: Option<(u64, i64)>,
    next: u64,
    size: i64,
    wonder: bool,
}
/// tile (x, y)'s handle
fn tile(x: i64, y: i64) -> u64 {
    1000 + (x as u64) * 100 + y as u64
}

impl ImageManager for World {
    fn map_tile(&mut self, x: i32, y: i32) -> u64 {
        self.tile_at(x, y)
    }
    fn create_image(&mut self, ImageSource { unit, player }: ImageSource) -> u64 {
        let info = self.read(|v| v.source(unit));
        let d = self.allocate(info.complex != 0 || info.size > 1);
        let image = self.dops.get_mut(&d).unwrap();
        image.player = player;
        image.unit = unit;
        image.size = self.sources[&unit].size;
        d
    }
    fn load_image(&mut self, image: u64, version: (i64, i64)) {
        self.log.push(Event::Loaded(image, version))
    }
    fn read_flag(&mut self) -> (i64, bool) {
        self.log.push(Event::Flag);
        (0, true)
    }
    fn allocate(&mut self, complex: bool) -> u64 {
        self.log.push(Event::New(complex));
        self.next += 1;
        let d = 500 + self.next;
        self.dops.insert(d, Image { complex, ..Default::default() });
        d
    }
    fn queue_repair(&mut self, d: u64, tile: u64) {
        self.log.push(Event::Repair(d));
        self.dops.get_mut(&d).unwrap().tile = tile;
    }
    fn land_building(&self, _: u64) -> bool {
        false
    }
    fn wonder(&self, _: u64) -> bool {
        self.wonder
    }
    fn seen_by(&self, _: u64, _: u64) -> bool {
        false
    }
    fn foundation(&self, _: u64) -> bool {
        false
    }
    fn add_marker(&mut self, image: u64, unit: u64, wall: bool) {
        self.added.push((image, unit, wall));
    }
    fn remove_marker(&mut self, image: u64, at: [i32; 2], wall: bool) {
        self.removed.push((image, at, wall));
    }
}
impl Records for World {
    fn tile_at(&self, x: i32, y: i32) -> u64 {
        let handle = tile(i64::from(x), i64::from(y));
        if self.tiles.contains_key(&handle) {
            handle
        } else {
            0
        }
    }
    fn snapshot_units(&self, tile: u64) -> Vec<u64> {
        self.units.get(&tile).cloned().unwrap_or_default()
    }
    fn image(&self, d: u64) -> Image {
        self.dops[&d]
    }
    fn source(&self, u: u64) -> Source {
        self.reads.set(self.reads.get() + 1);
        self.sources.get(&u).copied().unwrap_or_default()
    }
    fn viewer(&self, _: u64) -> Viewer {
        self.viewer
    }
    fn player_at(&self, index: i64) -> u64 {
        if index == 3 {
            PLAYER
        } else {
            0
        }
    }
    fn slot(&self, t: u64, index: usize) -> Option<u64> {
        self.tiles.get(&t)?.get(index).copied()
    }
    fn visibility(&self, t: u64, p: i64) -> i64 {
        if self.visible == Some((t, p)) {
            2
        } else {
            0
        }
    }
    fn map_size(&self) -> i64 {
        self.size
    }
}
impl DmHost for World {
    type View = Self;
    fn read<R>(&self, f: impl FnOnce(&Self) -> R) -> R {
        self.scopes.set(self.scopes.get() + 1);
        f(self)
    }
    fn set_file(&mut self, file: u64) -> i64 {
        self.log.push(Event::Bind(file));
        if file == 0 {
            9
        } else {
            0
        }
    }
    fn read_coordinate(&mut self) -> (i64, i32) {
        self.log.push(Event::Coordinate);
        (0, 0)
    }
    fn read_value(&mut self) -> u32 {
        self.log.push(Event::Value);
        0
    }
    fn link(&mut self, t: u64, d: u64, add: bool) {
        let list = self.tiles.get_mut(&t).unwrap();
        if add {
            list.push(d)
        } else {
            list.retain(|&v| v != d)
        }
    }
    fn dispose(&mut self, d: u64) {
        self.log.push(Event::Dispose(d, self.dops.remove(&d).unwrap().complex))
    }
}

impl World {
    fn with_tiles(n: i64) -> Self {
        let mut w = World { size: n, ..Default::default() };
        for x in 0..n {
            for y in 0..n {
                w.tiles.insert(tile(x, y), Vec::new());
            }
        }
        w
    }
}
const PLAYER: u64 = 7;

#[test]
fn a_doppelganger_covers_its_square_and_an_airports_runways() {
    let mut w = World::with_tiles(12);
    w.dops.insert(600, Image { player: PLAYER, unit: 40, kind: UNIT_TYPE_AIRPORT, size: 2, ..Default::default() });
    tiles(&mut w, 600, 1, 1, true, true);
    // 2 x 2 at (1, 1), then 3 runway squares up y
    let covered = w.tiles.values().filter(|v| v.contains(&600)).count();
    assert_eq!(covered, 16);
    assert!(w.tiles[&tile(2, 8)].contains(&600));
    tiles(&mut w, 600, 1, 1, true, false);
    assert_eq!(w.tiles.values().filter(|v| v.contains(&600)).count(), 0);
}

#[test]
fn the_finds_match_player_and_unit() {
    let mut w = World::with_tiles(2);
    w.dops.insert(600, Image { player: PLAYER, unit: 40, size: 1, ..Default::default() });
    w.tiles.get_mut(&tile(0, 0)).unwrap().push(600);

    assert!(has_doppelganger_of(&mut w, tile(0, 0), 40, 3));
    assert!(!has_doppelganger_of(&mut w, tile(0, 0), 41, 3));
    assert!(!has_doppelganger_of(&mut w, 0, 40, 3));
    assert!(has_doppelganger(&w, tile(0, 0), 40));
    assert_eq!(get_doppelganger(&w, tile(0, 0), 40, 3), Some(600));
    assert_eq!(get_doppelganger(&w, tile(0, 0), 40, 4), None);
}

#[test]
fn a_shown_tile_frees_the_players_doppelgangers_only() {
    let mut w = World::with_tiles(3);
    w.viewer.current = true;
    w.dops.insert(600, Image { player: PLAYER, unit: 40, size: 1, ..Default::default() });
    w.dops.insert(601, Image { player: PLAYER, unit: 41, size: 1, complex: true, at: (1, 1), ..Default::default() });
    w.dops.insert(602, Image { player: 8, unit: 42, size: 1, ..Default::default() });
    w.tiles.get_mut(&tile(1, 1)).unwrap().extend([600, 602, 601]);
    tile_shown(&mut w, tile(1, 1), 1, 1, PLAYER);
    assert_eq!(w.tiles[&tile(1, 1)], [602]);
    assert_eq!(w.log, [Event::Dispose(600, false), Event::Dispose(601, true)]);
    assert_eq!(w.removed.iter().map(|(d, _, wall)| (*d, *wall)).collect::<Vec<_>>(), [(600, false), (601, false)]);
}

#[test]
fn a_hidden_tile_remembers_a_resource_out_of_sight() {
    let unit = 40;
    let t = tile(1, 1);
    let mut w = World::with_tiles(3);
    w.viewer.id = 2;
    w.viewer.current = true;
    w.sources.insert(
        unit,
        Source { tile: t, category: CATEGORY_RESOURCE, scaled: true, size: 1, at: (1, 1), ..Default::default() },
    );
    w.units.insert(t, vec![unit]);
    tile_hidden(&mut w, t, PLAYER);
    assert_eq!(w.tiles[&t].len(), 1);
    let d = w.tiles[&t][0];
    assert_eq!(w.dops[&d].player, PLAYER);
    assert_eq!(w.added, [(d, unit, false)]);
    // seen (visibility 2): nothing
    let mut w2 = World::with_tiles(3);
    w2.viewer.id = 2;
    w2.visible = Some((t, 2));
    w2.units.insert(t, vec![unit]);
    tile_hidden(&mut w2, t, PLAYER);
    assert_eq!(w2.reads.get(), 0);
}

#[test]
fn visibility_on_the_last_tile_of_a_footprint_uses_the_same_read_scope() {
    let mut w = World::with_tiles(4);
    w.viewer.id = 2;
    w.sources.insert(40, Source { size: 3, at: (1, 1), ..Default::default() });
    w.visible = Some((tile(3, 3), 2));
    assert!(!is_out_of_sight(&mut w, 40, PLAYER));
    assert_eq!(w.scopes.get(), 2);
}

#[test]
fn a_cloaked_or_wonder_unit_is_never_out_of_sight() {
    let unit = 40;
    let mut w = World::with_tiles(3);
    w.sources.insert(unit, Source { complex: unit, cloaked: true, ..Default::default() });
    assert!(!is_out_of_sight(&mut w, unit, PLAYER));
    w.sources.get_mut(&unit).unwrap().cloaked = false;
    w.wonder = true;
    assert!(!is_out_of_sight(&mut w, unit, PLAYER));
    w.wonder = false;
    assert!(is_out_of_sight(&mut w, unit, PLAYER));
    w.sources.get_mut(&unit).unwrap().at = (5, 0);
    assert!(!is_out_of_sight(&mut w, unit, PLAYER));
}

#[test]
fn an_old_record_is_skipped_by_its_eras_reads() {
    use Event::*;
    for minor in [0x18, 0x20, 0x26, 0x27, 0x64, 0x65, 0x80, 0xbc] {
        let mut w = World::default();
        assert_eq!(load(&mut w, 9, 0, minor, 44), 0);
        let mut expected = vec![Bind(9), Value, Coordinate, Coordinate, Coordinate, Value];
        if minor <= 0x64 {
            expected.push(Flag)
        }
        if minor >= 0x27 {
            expected.extend([Value, Value])
        }
        assert_eq!(w.log, expected);
    }
    let mut w = World::default();
    let d = load(&mut w, 9, 0, 0x118, 44);
    assert_eq!(w.dops[&d].tile, 44);
    assert_eq!(d, 501);
    assert_eq!(w.log, [Bind(9), Flag, New(true), Loaded(d, (0, 0x118)), Repair(d)]);
}

#[test]
fn unregistering_frees_the_players_doppelgangers_everywhere() {
    let mut w = World::with_tiles(2);
    w.dops.insert(600, Image { player: PLAYER, unit: 40, size: 1, ..Default::default() });
    w.dops.insert(601, Image { player: 8, unit: 41, size: 1, ..Default::default() });
    w.tiles.get_mut(&tile(1, 0)).unwrap().extend([600, 601]);
    unregister_player(&mut w, PLAYER);
    assert_eq!(w.tiles[&tile(1, 0)], [601]);
    assert_eq!(w.log, [Event::Dispose(600, false)]);
}

#[test]
fn interleaved_loads_keep_their_own_file_positions_and_last_fields() {
    use ee_base::fs::field_io::{BufferIo, END_OF_FILE};

    let mut outer = DmFile::new(BufferIo::reader(vec![2, 0x78, 0x56, 0x34, 0xf2, 0xfe, 0xff, 0xff, 0xff]));
    let mut inner = DmFile::new(BufferIo::reader(vec![0, 7, 0, 0, 0]));
    assert_eq!(outer.read_flag(), 0);
    assert_eq!(outer.read_value(), 0);
    assert_eq!(inner.read_flag(), 0);
    assert_eq!(inner.read_value(), 0);
    assert_eq!(outer.read_coordinate(), 0);
    assert_eq!(inner.read_coordinate(), END_OF_FILE);

    assert_eq!((outer.flag, outer.value, outer.coordinate), (2, 0xf2345678, -2));
    assert_eq!((inner.flag, inner.value, inner.coordinate), (0, 7, 0));
    assert_eq!((outer.file.position, inner.file.position), (9, 5));
}

#[test]
fn save_fields_use_one_byte_for_the_flag_and_four_for_each_id() {
    use ee_base::fs::field_io::{BufferIo, FAILED};

    let mut out = DmFile::new(BufferIo { write_limit: 9, ..BufferIo::writer() });
    assert_eq!(out.write_flag(true), 0);
    assert_eq!(out.write_id(0x12345678), 0);
    assert_eq!(out.write_id(u32::MAX), 0);
    assert_eq!(out.write_flag(false), FAILED);
    assert_eq!(out.file.bytes, [1, 0x78, 0x56, 0x34, 0x12, 0xff, 0xff, 0xff, 0xff]);
}

#[test]
fn failed_file_binding_stops_before_reading_or_allocating() {
    let mut w = World::default();
    assert_eq!(load(&mut w, 0, 1, 0, 44), 0);
    assert_eq!(w.log, [Event::Bind(0)]);
}
