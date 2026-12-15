//! Record the outermost sight operation on each thread after the visibility
//! and terrain updates. MAPS is independent and always precedes TSGT.
//! Only the active thread set lives in the writer. Arguments and the
//! recording owner stay with the operation, including through reentry.

use super::capture;
use super::capture_record::{tag, Fnv, Payload};
use crate::terrain::TerrainField;
use crate::world::{MapView, TileView, WorldRead, WorldView};
use std::collections::HashSet;
use std::sync::Mutex;
use std::thread::{current, ThreadId};

/// The replay wire format uses these numbers for the original sight operations.
#[repr(u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Sight {
    TileAdd = 1,
    TileRemove = 2,
    SharedAdd = 4,
    SharedRemove = 5,
    OwnAdd = 6,
    OwnRemove = 7,
    MapAdd = 8,
    MapRemove = 9,
    CircleAdd = 10,
    CircleRemove = 11,
    RingAdd = 12,
    RingRemove = 13,
    CircleMove = 14,
    FogSeen = 15,
    ExploreUnseen = 16,
    PrepareSave = 17,
    Reveal = 18,
    Snapshot = 19,
}

use Sight::*;

#[derive(Default)]
pub(super) struct Scopes(Mutex<HashSet<ThreadId>>);

struct Outer<'a>(&'a Scopes, ThreadId);

impl Scopes {
    fn enter(&self) -> Option<Outer<'_>> {
        let id = current().id();
        if self.0.lock().unwrap().insert(id) {
            Some(Outer(self, id))
        } else {
            None
        }
    }
}

impl Drop for Outer<'_> {
    fn drop(&mut self) {
        let Self(scopes, id) = self;
        scopes.0.lock().unwrap().remove(id);
    }
}

/// The tiles from floor(c) - reach to floor(c) + reach on both axes (left, right, bottom, top): `Around`
fn around(x: f32, y: f32, radius: f32, clamp: i64) -> [i64; 4] {
    let mut reach: i64 = 0;
    if (0.0..100000.0).contains(&radius) {
        reach = radius.ceil() as i32 as i64;
    }
    if clamp >= 0 && reach > clamp {
        reach = clamp;
    }
    reach += 1;
    let cx = if x > -100000.0 && x < 100000.0 { x.floor() as i32 as i64 } else { 0 };
    let cy = if y > -100000.0 && y < 100000.0 { y.floor() as i32 as i64 } else { 0 };
    [cx - reach, cx + reach, cy - reach, cy + reach]
}

/// The rectangle the scope recorded: a circle's or step's reach (the circles clamp their radius to 32 tiles, the map's
/// sight does not), {0, -1, 0, -1} for a tile's call, {1, 0, 1, 0} for the whole map (left > right: the whole map)
fn rect(kind: Sight, args: &[f32; 5]) -> [i64; 4] {
    match kind {
        TileAdd | TileRemove | SharedAdd | SharedRemove | OwnAdd | OwnRemove => [0, -1, 0, -1],
        MapAdd | MapRemove | CircleAdd | CircleRemove | RingAdd | RingRemove | CircleMove => {
            let clamp = if kind == MapAdd || kind == MapRemove { -1 } else { 32 };
            let mut r = around(args[0], args[1], args[4], clamp);
            if kind == RingAdd || kind == RingRemove || kind == CircleMove {
                let o = around(args[2], args[3], args[4], clamp);
                r = [r[0].min(o[0]), r[1].max(o[1]), r[2].min(o[2]), r[3].max(o[3])];
            }
            r
        }
        FogSeen | ExploreUnseen | PrepareSave | Reveal | Snapshot => [1, 0, 1, 0],
    }
}

/// A tile's visibility words into the hash
fn tile_words(h: &mut Fnv, tile: TileView, words: usize) {
    for w in 0..words {
        h.u32(tile.visibility_word(w).unwrap_or(0));
    }
}

/// `RectHash`: every tile of the rectangle (clipped to the map), in row order
fn rect_hash(map: MapView, terrain: &TerrainField, rect: [i64; 4]) -> (u64, u32) {
    let mut h = Fnv::default();
    let mut tiles = 0u32;
    let size = map.size();
    let [mut left, mut right, mut bottom, mut top] = rect;
    if left > right {
        left = 0;
        right = size - 1;
        bottom = 0;
        top = size - 1;
    }
    left = left.max(0);
    bottom = bottom.max(0);
    right = right.min(size - 1);
    top = top.min(size - 1);
    let words = map.visibility_words();
    for y in bottom..=top {
        for x in left..=right {
            tiles += 1;
            let Some(tile) = map.tile(x, y).filter(|t| t.has_visibility()) else {
                h.u32(0xfffffff1);
                continue;
            };
            tile_words(&mut h, tile, words);
            let (cx, cy) = (x as i32 as u32, y as i32 as u32);
            if terrain.is_valid_tile(cx, cy) {
                h.u16(terrain.tile(cx, cy).reference_count);
            } else {
                h.u32(0xfffffff2);
            }
        }
    }
    (h.0, tiles)
}

#[derive(Clone, Copy)]
pub(crate) struct Scope {
    kind: Sight,
    player: u64,
    tile: u64,
    at: [i32; 2],
    value: u32,
    args: [f32; 5],
}

/// Clone only the live writer. A sight operation can reenter map code.
pub fn map_recording(view: Option<WorldView<'_>>) -> Option<std::sync::Arc<capture::Recording>> {
    let display = view?.map()?.as_map().sight_display.as_ref()?;
    display.recording.active().then(|| display.recording.clone())
}

pub fn whole(token: &WorldRead, owner: Option<&capture::Recording>, kind: Sight, player: u64, run: impl FnOnce()) {
    Scope { kind, player, tile: 0, at: [-1, -1], value: 0, args: [0.; 5] }.run(token, owner, run)
}

/// Captures refer to the active map only once the game publishes it.
/// A different editor map can remain installed during game testing.
fn published_map<'a>(view: Option<WorldView<'_>>, active: &'a crate::world::Map) -> Option<MapView<'a>> {
    (view?.rts().get().mMap.addr() as u64 == active.as_handle()).then(|| MapView::from_map(active))
}

impl Scope {
    pub(crate) fn near(player: u64, [x, y]: [f32; 2], radius: f32, shared: bool, add: bool) -> Self {
        let kind = if add { MapAdd } else { MapRemove };
        Self { value: u32::from(shared), ..Self::circle(kind, player, [x, y, 0., 0., radius]) }
    }
    pub(crate) fn tile(kind: Sight, player: u64, tile: u64, at: [i32; 2]) -> Self {
        Self { kind, player, tile, at, value: 0, args: [0.; 5] }
    }
    pub(crate) fn circle(kind: Sight, player: u64, args: [f32; 5]) -> Self {
        Self { kind, player, tile: 0, at: [-1, -1], value: 0, args }
    }
    pub(crate) fn run(self, token: &WorldRead, owner: Option<&capture::Recording>, run: impl FnOnce()) {
        let Some(owner) = owner.filter(|r| r.active()) else { return run() };
        let outer = owner.sight.enter();
        run();
        let maps = matches!(self.kind, MapAdd | MapRemove);
        if outer.is_none() && !maps {
            return;
        }
        // The game may have staged a newer map during the callbacks. Resolve
        // the initiating publication against the same writer and active map,
        // and release the arena before committing either record.
        let Some(view) = token.view() else { return };
        let Some((map_record, sight)) = token.inspect(|world| {
            if !std::ptr::eq(owner, world.shared.recording.as_ref()) {
                return None;
            }
            let map = published_map(Some(view), world.map()?)?;
            let player = world.player_by_handle(self.player).map_or(u32::MAX, |p| p.rts.mPlayerID);
            let map_record = maps.then(|| capture_map(map, player, self.args, self.value != 0, self.kind == MapRemove));
            let sight = outer.is_some().then(|| self.capture_sight(map, player));
            Some((map_record, sight))
        }) else {
            return;
        };
        if let Some(r) = map_record {
            owner.commit(tag(b"MAPS"), &r.0);
        }
        if let Some(r) = sight {
            owner.commit(tag(b"TSGT"), &r.0);
        }
    }

    fn capture_sight(self, map: MapView, player: u32) -> Payload {
        let Self { kind, tile, at: [tile_x, tile_y], value, args, .. } = self;
        let terrain = &map.as_map().terrain;
        let rect = rect(kind, &args);
        let (hash, tiles, index) =
            if matches!(kind, TileAdd | TileRemove | SharedAdd | SharedRemove | OwnAdd | OwnRemove) {
                let mut h = Fnv::default();
                let index = map.as_map().array_index_of_handle(tile);
                let tile_index = index.map_or(-1, |i| i as i32);
                match index
                    .and_then(|i| map.as_map().tile_by_array_index(i as usize))
                    .map(TileView::from_tile)
                    .filter(|t| t.has_visibility())
                {
                    Some(t) => {
                        tile_words(&mut h, t, map.visibility_words());
                        (h.0, 1, tile_index)
                    }
                    None => (h.0, 0, tile_index),
                }
            } else {
                let (h, n) = rect_hash(map, terrain, rect);
                (h, n, -1)
            };

        let mut r = Payload::default();
        r.u32(kind as u32).u32(player).u32(value).i32(index).i32(tile_x).i32(tile_y);
        for a in args {
            r.f32(a);
        }
        for side in rect {
            r.i32(side as i32);
        }
        r.u32(tiles).hash64(hash);

        r
    }
}

fn capture_map(map: MapView, player: u32, [x, y, _, _, radius]: [f32; 5], shared: bool, remove: bool) -> Payload {
    let terrain = &map.as_map().terrain;
    let kind = u32::from(remove);
    let mut tiles = Vec::new();
    crate::units::uu_tiles::tiles_near_point(x, y, radius, &mut tiles);
    let words = map.visibility_words();
    let mut h = Fnv::default();
    for &[tx, ty] in &tiles {
        h.i32(tx);
        h.i32(ty);
        let Some(tile) = map.tile(tx as i64, ty as i64) else { continue };
        for w in 0..words {
            h.u32(tile.visibility_word(w).unwrap_or(0));
        }
        if terrain.is_valid_tile(tx as u32, ty as u32) {
            h.u16(terrain.tile(tx as u32, ty as u32).reference_count);
        }
    }
    let mut r = Payload::default();
    r.u32(kind).u32(player).f32(x).f32(y).f32(radius).u32(shared as u32).u32(tiles.len() as u32).hash64(h.0);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpublished_sight_still_runs_nested_updates_without_emitting_records() {
        let mut updates = 0;
        let data = capture::tests::recorded(|recording| {
            let token = WorldRead::unpublished();
            whole(&token, Some(recording), Snapshot, 0, || {
                updates += 1;
                Scope::near(0, [1., 1.], 2., false, true).run(&token, Some(recording), || updates += 1);
            });
            assert!(recording.sight.enter().is_some());
        });
        assert_eq!(updates, 2);
        assert!(data.is_empty());
    }

    #[test]
    fn sight_waits_for_publication_of_the_active_map() {
        use crate::world::view_tests::FakeWorld;
        let mut header = FakeWorld::default();
        let mut world = crate::World::new();
        let mut old = Box::new(crate::world::Map::new(1.0));
        let mut active = Box::new(crate::world::Map::new(2.0));
        let old_ptr = std::ptr::from_mut(old.as_mut()).cast();
        let active_ptr = std::ptr::from_mut(active.as_mut()).cast();
        world.install_map(old);
        world.install_map(active);
        assert!(published_map(None, world.map().unwrap()).is_none());
        for (published, expect_sight) in [(std::ptr::null_mut(), false), (old_ptr, false), (active_ptr, true)] {
            header.rts.mMap = published;
            let map = published_map(Some(WorldView::fixture(&header)), world.map().unwrap());
            assert_eq!(map.is_some(), expect_sight);
        }
    }

    #[test]
    fn sight_hash_only_reads_tiles_owned_by_the_map() {
        let mut map = crate::world::Map::new(1.0);
        map.rts.mSize = 4;
        map.rts.mU19561C = 4;
        map.reserve_tiles(16);
        map.reset_grid(16);
        let (idx, handle) = map.take_next_tile(2.5).unwrap();
        map.set_grid_slot(1, 2, Some(idx));
        map.set_player_count(8);
        let map = MapView::from_map(&map);
        for (tile, index, count) in [(handle, 0i32, 1u32), (0, -1, 0), (u64::MAX, -1, 0)] {
            let data = Scope::tile(TileAdd, 0, tile, [1, 2]).capture_sight(map, 3).0;
            assert_eq!(&data[4..8], &3u32.to_le_bytes());
            assert_eq!(&data[12..16], &index.to_le_bytes());
            assert_eq!(&data[60..64], &count.to_le_bytes());
        }
    }

    #[test]
    fn the_scopes_nest_and_only_the_outermost_is_outer() {
        let scopes = Scopes::default();
        let first = scopes.enter().unwrap();
        assert!(scopes.enter().is_none());
        let tile = Scope::tile(TileAdd, 0, 0, [2, 3]);
        assert_eq!((tile.kind, tile.at), (TileAdd, [2, 3]));
        drop(first);
        assert!(scopes.enter().is_some());
        let add = Scope::near(4, [1., 2.], 3., true, true);
        assert_eq!((add.kind, add.player, add.args, add.value), (MapAdd, 4, [1., 2., 0., 0., 3.], 1));
        let remove = Scope::near(4, [1., 2.], 3., false, false);
        assert_eq!((remove.kind, remove.args, remove.value), (MapRemove, add.args, 0));
    }

    #[test]
    fn rects_as_the_scope_made_them() {
        assert_eq!(rect(TileAdd, &[0.0; 5]), [0, -1, 0, -1]);
        assert_eq!(rect(Snapshot, &[0.0; 5]), [1, 0, 1, 0]);
        // a circle of radius 2.5 at (10.2, 3.9): reach ceil(2.5) + 1 = 4
        assert_eq!(rect(CircleAdd, &[10.2, 3.9, 0.0, 0.0, 2.5]), [6, 14, -1, 7]);
        // the circles clamp the reach to 32 tiles, the map's sight does not
        assert_eq!(rect(CircleAdd, &[0.0, 0.0, 0.0, 0.0, 50.0]), [-33, 33, -33, 33]);
        assert_eq!(rect(MapAdd, &[0.0, 0.0, 0.0, 0.0, 50.0]), [-51, 51, -51, 51]);
        // a step covers both ends
        assert_eq!(rect(CircleMove, &[0.5, 0.5, 5.5, -2.5, 1.0]), [-2, 7, -5, 2]);
        // a radius out of range reaches one tile; a centre out of range is at 0
        assert_eq!(around(1e9, -1e9, -1.0, 32), [-1, 1, -1, 1]);
        assert_eq!(around(f32::NAN, 2.0, f32::NAN, -1), [-1, 1, 1, 3]);
    }

    #[test]
    fn concurrent_scopes_do_not_suppress_other_threads() {
        let scopes = Scopes::default();
        let first = scopes.enter().unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                let _other = scopes.enter().unwrap();
                assert!(scopes.enter().is_none());
            })
            .join()
            .unwrap()
        });
        assert!(scopes.enter().is_none());
        drop(first);
        assert!(scopes.enter().is_some());
    }
}
