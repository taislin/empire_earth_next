//! Unit utilities and UUTL captures. Wall plans and farm searches use Rust-owned
//! vectors. Each capture retains the original order of inputs, result and outputs.

#![cfg(not(test))]

use ee_base::math::types::Ge2DPoint;
use ee_base::math::types::GeTransformation;

use crate::units::uu::{self, PlacementReader};
use crate::units::uu_host::Game;
use crate::units::uu_note::{Note, Session};
use crate::units::uu_place;
use crate::units::uu_reads;
use crate::units::uu_spots;
use crate::units::uu_tiles::{self, Tile};
use crate::units::uu_world::{self, UuWorld};
use crate::world::game_hooks::GameWorld;
use crate::world::UnitView;

/// A unit's view for a note's reads (the unit is the caller's live unit).
fn with_unit_in<R: Default>(owner: &dyn GameWorld, unit: u64, f: impl FnOnce(&crate::World, UnitView<'_>) -> R) -> R {
    owner.inspect(|w| UnitView::from_world_handle(w, unit).map(|u| f(w, u)).unwrap_or_default())
}

fn note_in(owner: &dyn GameWorld, tag: u32) -> Note<'static> {
    Note::for_session(tag, Some(super::uu_cases::read_records_in(owner, |view| Session::from_world(view.0))))
}

/// `EEGetSquareRing` (19; `square`: `EEGetSideTiles`, 20).
pub(crate) fn square_ring(
    recording: Option<&crate::app::capture::Recording>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    square: bool,
) -> Vec<Tile> {
    let n = match recording {
        Some(source) => Note::for_session(if square { 20 } else { 19 }, Some(Session::borrowed(source))),
        None => Note::begin(if square { 20 } else { 19 }),
    };
    n.i(x.into()).i(y.into()).i(width.into());
    if !square {
        n.i(height.into());
    }
    let tiles = uu_tiles::square_ring(x, y, width, height);
    n.t(&tiles);
    tiles
}

/// `EEGetSquareRingTiles` (33).
pub(crate) fn square_ring_tiles(
    recording: Option<&crate::app::capture::Recording>,
    x: i32,
    y: i32,
    radius: i32,
) -> Vec<Tile> {
    let n = match recording {
        Some(source) => Note::for_session(33, Some(Session::borrowed(source))),
        None => Note::begin(33),
    };
    n.i(x.into()).i(y.into()).i(radius.into());
    let tiles = uu_tiles::square_ring_tiles(x, y, radius);
    n.t(&tiles);
    tiles
}

/// `EEGetTilesInRadius` (35): appended to `tiles`.
pub fn tiles_in_radius(
    recording: Option<&crate::app::capture::Recording>,
    x: i32,
    y: i32,
    radius: u32,
    inclusive: bool,
    tiles: &mut Vec<Tile>,
) {
    let n = match recording {
        Some(source) => Note::for_session(35, Some(Session::borrowed(source))),
        None => Note::begin(35),
    };
    n.i(x.into()).i(y.into()).i(radius.into()).b(inclusive).t(tiles);
    uu_tiles::tiles_in_radius(x, y, radius, inclusive, tiles);
    n.t(tiles);
}

/// `EEGetTilesNearPoint` (34): appended to `tiles`.
pub fn tiles_near_point_in(owner: &dyn GameWorld, p: [f32; 3], distance: f32, tiles: &mut Vec<Tile>) {
    let n = note_in(owner, 34);
    n.p(p).f(distance).t(tiles);
    uu_tiles::tiles_near_point(p[0], p[1], distance, tiles);
    n.t(tiles);
}

/// `EEGetTilesNearPoint` (34): appended to `tiles`.
pub fn tiles_near_point(p: [f32; 3], distance: f32, tiles: &mut Vec<Tile>) {
    tiles_near_point_in(&crate::astar::world_view::RegisteredWorld, p, distance, tiles);
}

/// `EEGetNextTile` (30).
pub fn tile_in_direction(x: i32, y: i32, direction: i32, distance: i32) -> [i32; 2] {
    let n = Note::begin(30);
    n.i(x.into()).i(y.into()).i(direction.into()).i(distance.into());
    let t = uu_tiles::tile_in_direction(x, y, direction, distance);
    n.i(t[0].into()).i(t[1].into());
    t
}

/// `EEMoveInDirection` (31).
pub fn move_in_direction(
    recording: &crate::app::capture::Recording,
    x: f32,
    y: f32,
    direction: i32,
    distance: i32,
) -> [f32; 2] {
    let n = Note::for_session(31, Some(Session::borrowed(recording)));
    n.f(x).f(y).i(direction.into()).i(distance.into());
    let p = uu_tiles::move_in_direction(x, y, direction, distance);
    n.f(p[0]).f(p[1]);
    p
}

/// `EEGetTileDirection` (14).
pub fn ee_units_uu_tile_direction(x1: i32, y1: i32, x2: i32, y2: i32) -> i32 {
    tile_direction(None, (x1, y1), (x2, y2))
}
pub(super) fn tile_direction(
    recording: Option<&crate::app::capture::Recording>,
    (x1, y1): (i32, i32),
    (x2, y2): (i32, i32),
) -> i32 {
    let n = match recording {
        Some(source) => Note::for_session(14, Some(Session::borrowed(source))),
        None => Note::begin(14),
    };
    n.i(x1.into()).i(y1.into()).i(x2.into()).i(y2.into());
    let r = uu_tiles::tile_direction(x1, y1, x2, y2);
    n.i(r.into());
    r
}

/// `EEGetSlotTile` (45).
pub fn slot_tile(x: i32, y: i32, direction: i32) -> [i32; 2] {
    let n = Note::begin(45);
    n.i(x.into()).i(y.into()).i(direction.into());
    let t = uu_tiles::slot_tile([x, y], direction);
    n.i(t[0].into()).i(t[1].into());
    t
}

/// `EEOrientWallPiece(transformation, corner, raised)`: the piece's frame set; a turning piece faces its yaw
/// (`SetOrientationYPR(yaw, 0, 0)`; the raised corners are unused, as in the original).
pub fn orient_wall_piece(t: &mut GeTransformation, corner: i32) -> i32 {
    let piece = uu_tiles::wall_piece(corner);
    if piece.turns != 0 {
        t.set_orientation(ee_base::math::transform::RotationOrder::Ypr, piece.yaw, 0.0, 0.0);
    }
    piece.frame_set
}

/// `EEIsCornerBlocked` (23).
pub fn is_corner_blocked_in(owner: &dyn GameWorld, [x1, y1]: Tile, [x2, y2]: Tile) -> bool {
    let (r, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::corner_blocked_in(reader, [x1, y1], [x2, y2]), Session::from_world(reader.0))
    });
    let n = Note::for_session(23, Some(session));
    n.i(x1.into()).i(y1.into()).i(x2.into()).i(y2.into());
    n.b(r);
    r
}

/// `EEIsCornerBlocked` (23).
pub fn ee_units_uu_is_corner_blocked(x1: i32, y1: i32, x2: i32, y2: i32) -> u8 {
    u8::from(is_corner_blocked_in(&crate::astar::world_view::RegisteredWorld, [x1, y1], [x2, y2]))
}

/// `EEGetBlockRing` (21; `square`: `EEGetSquareBlockRing`, 22) on `tiles` (cleared unless `append`).
#[allow(clippy::too_many_arguments)]
pub fn block_ring(
    recording: Option<&crate::app::capture::Recording>,
    corners: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    tiles: &mut Vec<Tile>,
    append: bool,
    square: bool,
) {
    let n = match recording {
        Some(source) => Note::for_session(if square { 22 } else { 21 }, Some(Session::borrowed(source))),
        None => Note::begin(if square { 22 } else { 21 }),
    };
    n.i(corners.into()).i(x.into()).i(y.into()).i(width.into());
    if !square {
        n.i(height.into());
    }
    n.b(append).t(tiles);
    if !append {
        tiles.clear();
    }
    uu::block_ring(&mut Game, corners, x, y, width, height, tiles, append);
    n.t(tiles);
}

/// `EEGetRingCorners` (24; `square`: `EEGetCornerTiles`, 25).
pub(crate) fn ring_corners(
    recording: Option<&crate::app::capture::Recording>,
    corners: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    square: bool,
) -> Vec<Tile> {
    let n = match recording {
        Some(source) => Note::for_session(if square { 25 } else { 24 }, Some(Session::borrowed(source))),
        None => Note::begin(if square { 25 } else { 24 }),
    };
    n.i(corners.into()).i(x.into()).i(y.into()).i(width.into());
    if !square {
        n.i(height.into());
    }
    let tiles = uu::ring_corners(&mut Game, corners, x, y, width, height);
    n.t(&tiles);
    tiles
}

/// `EEGetSortedRingTiles` (6), noted: the tiles.
pub(crate) fn sorted_ring_tiles(from: [f32; 3], x: i32, y: i32, size: i32, range: i32, corners: i32) -> Vec<Tile> {
    let n = Note::begin(6);
    n.p(from).i(x.into()).i(y.into()).i(size.into()).i(range.into()).i(corners.into());
    let tiles = uu::sorted_ring_tiles(&mut Game, from, x, y, size, range, corners);
    n.t(&tiles);
    tiles
}

/// These read-only utility searches cannot call out or alter the existing
/// prefix. Capture the inputs and result together after releasing the roster.
///
/// `EEGetUnitsOn` (42). Record the appended count and return the source
/// session's stream for callers that permute the result after capture.
pub fn units_on_in(
    owner: &dyn GameWorld,
    tiles: &[Tile],
    units: &mut Vec<u64>,
) -> std::sync::Arc<ee_base::random::RandomStream> {
    let before = units.len();
    let (count, random, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::units_on_in(reader, tiles, units), reader.0.shared.random.clone(), Session::from_world(reader.0))
    });
    let n = Note::for_session(42, Some(session));
    n.t(tiles).appended(units, before, count);
    random
}

pub fn units_on(tiles: &[Tile], units: &mut Vec<u64>) -> std::sync::Arc<ee_base::random::RandomStream> {
    units_on_in(&crate::astar::world_view::RegisteredWorld, tiles, units)
}

/// `EEGetUnitsOnTile` (41): the units on tile (x, y), and the count it answers.
pub fn units_on_tile_in(owner: &dyn GameWorld, [x, y]: Tile) -> (i32, Vec<u64>) {
    let mut units = Vec::new();
    let (count, recording) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::units_on_in(reader, &[[x, y]], &mut units), Session::from_world(reader.0))
    });
    let n = Note::for_session(41, Some(recording));
    n.i(x.into()).i(y.into()).i(count.into()).us(&units);
    (count, units)
}

/// `EEGetUnitsOnTile` (41): the units on tile (x, y), and the count it answers.
pub fn units_on_tile(x: i32, y: i32) -> (i32, Vec<u64>) {
    units_on_tile_in(&crate::astar::world_view::RegisteredWorld, [x, y])
}

/// `EEGetUnitsInRectangle` (38) into a Rust list (appended).
pub fn units_in_rectangle(
    recording: &crate::app::capture::Recording,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    units: &mut Vec<u64>,
) -> i32 {
    let n = Note::for_session(38, Some(Session::borrowed(recording)));
    n.f(left).f(top).f(right).f(bottom).us(units);
    let floor = ee_base::math::um::floor;
    let (r, b, l, t) = (floor(right), floor(bottom), floor(left), floor(top));
    let mut tiles = Vec::new();
    for x in l..=r {
        for y in t..=b {
            tiles.push([x, y]);
        }
    }
    let count = uu::units_on_tiles(&mut Game, &tiles, units);
    n.i(count.into()).us(units);
    count
}

/// `EEGetWallUnitsOfTypeOnTiles` (43): appended to `units`; their number.
pub(crate) fn units_of_type_on_tiles_in(
    owner: &dyn GameWorld,
    tiles: &[Tile],
    unit_type: i32,
    units: &mut Vec<u64>,
) -> i32 {
    let before = units.len();
    let (count, recording) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::units_of_type_on_tiles_in(reader, tiles, None, unit_type, units), Session::from_world(reader.0))
    });
    let n = Note::for_session(43, Some(recording));
    n.t(tiles).i(unit_type.into()).appended(units, before, count);
    count
}

pub(crate) fn units_of_type_on_tiles(tiles: &[Tile], unit_type: i32, units: &mut Vec<u64>) -> i32 {
    units_of_type_on_tiles_in(&crate::astar::world_view::RegisteredWorld, tiles, unit_type, units)
}

/// `EEGetTileUnitOfType` (39).
pub fn tile_unit_of_type_in(owner: &dyn GameWorld, [x, y]: Tile, unit_type: u32) -> u64 {
    let (r, recording) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::tile_unit_of_type_in(reader, [x, y], unit_type, None), Session::from_world(reader.0))
    });
    let n = Note::for_session(39, Some(recording));
    n.i(x.into()).i(y.into()).i(unit_type.into()).u(r);
    r
}

/// `EEGetTileUnitOfType` (39).
pub fn ee_units_uu_tile_unit_of_type(x: i32, y: i32, unit_type: u32) -> u64 {
    tile_unit_of_type_in(&crate::astar::world_view::RegisteredWorld, [x, y], unit_type)
}

/// `EEGetPlayerUnitsOfType` (40): appended to `units`; their number.
pub fn player_units_of_type_in(owner: &dyn GameWorld, unit_type: i32, index: i32, units: &mut Vec<u64>) -> i32 {
    let before = units.len();
    let (count, ids, recording) = super::uu_cases::read_records_in(owner, |reader| {
        let world = reader.0;
        let player = if let Some(view) = crate::world::WorldView::from_world(world) {
            view.player(index as usize)
        } else {
            usize::try_from(index)
                .ok()
                .and_then(crate::ids::PlayerId::from_index)
                .and_then(|id| crate::world::PlayerView::from_world(world, id))
        };
        let handles = player.into_iter().flat_map(|p| p.units_in(world)).map(|unit| unit.handle()).filter(|&h| h != 0);
        let count = uu::player_units_of_type_in(reader, handles, unit_type, units);
        let ids: Vec<u32> = units.iter().map(|&u| super::uu_note::unit_id_in(world, u) as u32).collect();
        (count, ids, Session::from_world(world))
    });
    let n = Note::for_session(40, Some(recording));
    if n.on() {
        n.i(unit_type.into()).i(index.into()).ids(ids[..before].iter().copied()).i(count.into()).ids(ids.into_iter());
    }
    count
}

/// `EEGetPlayerUnitsOfType` (40): appended to `units`; their number.
pub fn player_units_of_type(unit_type: i32, index: i32, units: &mut Vec<u64>) -> i32 {
    player_units_of_type_in(&crate::astar::world_view::RegisteredWorld, unit_type, index, units)
}

/// Use the utility's initial unit read for both its inputs and its replay id.
/// The note can call into diagnostics, so open it after releasing the records.
fn recorded_actor_in(owner: &dyn GameWorld, unit: u64) -> (uu::UuView, Session<'static>) {
    super::uu_cases::read_records_in(owner, |reader| {
        (uu::UuView(uu::unit_record(reader.0, unit)), Session::from_world(reader.0))
    })
}

pub fn footprint_tiles_in(owner: &dyn GameWorld, unit: u64, tiles: &mut Vec<Tile>) {
    let (record, recording) = recorded_actor_in(owner, unit);
    let n = Note::for_session(36, Some(recording));
    n.i(recorded_id(&record));
    n.t(tiles);
    uu::footprint_from(&mut Game, record, tiles);
    n.t(tiles);
}

pub fn footprint_tiles(unit: u64, tiles: &mut Vec<Tile>) {
    footprint_tiles_in(&crate::astar::world_view::RegisteredWorld, unit, tiles);
}

pub fn resource_spots_in(owner: &dyn GameWorld, unit: u64, tiles: &mut Vec<Tile>) {
    resource_spots_if_in(owner, unit, tiles, |_| true);
}

pub fn resource_spots(unit: u64, tiles: &mut Vec<Tile>) {
    resource_spots_in(&crate::astar::world_view::RegisteredWorld, unit, tiles);
}

/// A cancelled search emits no capture and consumes no random draw.
pub(super) fn resource_spots_if_in(
    owner: &dyn GameWorld,
    unit: u64,
    tiles: &mut Vec<Tile>,
    enabled: impl FnOnce(&crate::World) -> bool,
) -> bool {
    let Some((map, record, recording)) = super::uu_cases::read_records_in(owner, |reader| {
        enabled(reader.0).then(|| (reader.map_handle(), reader.record(unit), Session::from_world(reader.0)))
    }) else {
        return false;
    };
    let n = Note::for_session(44, Some(recording));
    n.i(recorded_id(&record)).t(tiles);
    uu::resource_spots(&mut Game, record, map, tiles);
    n.t(tiles);
    true
}

pub(super) fn resource_spots_if(unit: u64, tiles: &mut Vec<Tile>, enabled: impl FnOnce(&crate::World) -> bool) -> bool {
    resource_spots_if_in(&crate::astar::world_view::RegisteredWorld, unit, tiles, enabled)
}

/// `EEGetFarmDropSites` (16) into an empty list: whether any, the sites.
pub fn farm_drop_sites_in(owner: &dyn GameWorld, unit: u64) -> (bool, Vec<u64>) {
    let (record, recording) = recorded_actor_in(owner, unit);
    let n = Note::for_session(16, Some(recording));
    n.i(recorded_id(&record));
    let mut units = Vec::new();
    n.us(&units);
    let found = uu::farm_drop_sites(&mut Game, record, &mut units);
    n.b(found).us(&units);
    (found, units)
}

/// `EEGetFarmDropSites` (16) into an empty list: whether any, the sites.
pub fn farm_drop_sites(unit: u64) -> (bool, Vec<u64>) {
    farm_drop_sites_in(&crate::astar::world_view::RegisteredWorld, unit)
}

/// `EEFindFreeFarm` (17): the farm's complex unit (0: none).
pub fn find_free_farm_in(owner: &dyn GameWorld, unit: u64, free_only: bool, ring: &mut i32) -> u64 {
    let (record, recording) = recorded_actor_in(owner, unit);
    let n = Note::for_session(17, Some(recording));
    n.i(recorded_id(&record));
    n.i(i64::from(free_only)).i((*ring).into());
    let farm = uu::find_free_farm(&mut Game, record, free_only, ring);
    let complex = with_unit_in(owner, farm, |w, f| f.complex_unit_handle_in(w));
    n.u(complex).i((*ring).into());
    complex
}

/// `EEFindFreeFarm` (17): the farm's complex unit (0: none).
pub fn find_free_farm(unit: u64, free_only: bool, ring: &mut i32) -> u64 {
    find_free_farm_in(&crate::astar::world_view::RegisteredWorld, unit, free_only, ring)
}

/// `EEPickWallPieces`: one piece per tile into `out`.
pub fn ee_units_uu_pick_wall_pieces(map: u64, tiles: &[Tile], out: &mut [i32]) {
    let pieces = uu::pick_wall_pieces(&mut Game, map, tiles);
    for (dst, &src) in out.iter_mut().zip(&pieces) {
        *dst = src;
    }
}

/// `EEGetTileUnitStanding` (11).
pub fn tile_unit_standing_in(
    owner: &dyn GameWorld,
    (unit, player): (u64, u64),
    unit_type: i32,
    ignore_owner: bool,
) -> i32 {
    let ((record, overlap), recording) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::inspect_unit(reader.0, unit, Some(uu::Overlap::Class(unit_type))), Session::from_world(reader.0))
    });
    let unit = uu::UuView(record);
    let n = Note::for_session(11, Some(recording));
    n.i(recorded_id(&unit)).pl(player).i(unit_type.into()).i(u8::from(ignore_owner).into());
    let r = uu::standing_of(&mut Game, unit, overlap, player, ignore_owner);
    // (the C++ returned it as a char)
    n.i(i64::from(r as i8));
    r
}

/// `EEGetTileUnitStanding` (11).
pub fn ee_units_uu_tile_unit_standing(unit: u64, player: u64, unit_type: i32, ignore_owner: u8) -> i32 {
    tile_unit_standing_in(&crate::astar::world_view::RegisteredWorld, (unit, player), unit_type, ignore_owner != 0)
}

/// A tile handle can belong to the editor map even while an RTS map is active.
/// Capture the chain before any host checks. Preserve null nodes in the list.
fn standing_tile(world: &crate::World, handle: u64) -> (uu::TileOccupancy, Session<'static>) {
    let tile = world
        .map_for_tile(handle)
        .and_then(|map| map.tile_by_array_index(map.array_index_of_handle(handle)? as usize))
        .map(crate::world::TileView::from_tile);
    let occupancy = tile
        .map(|tile| {
            let units = tile.units_in(world).map(|u| u.map_or(0, |u| u.handle())).collect();
            uu::TileOccupancy { terrain: tile.terrain_type() as i32, units }
        })
        .unwrap_or_default();
    (occupancy, Session::from_world(world))
}

pub(crate) fn tile_units_standing_in(
    owner: &dyn GameWorld,
    (player, tile): (u64, u64),
    (unit_type, standing): (i32, i32),
    ignore_owner: bool,
) -> (bool, Vec<u64>) {
    let (occupancy, session) = super::uu_cases::read_records_in(owner, |reader| standing_tile(reader.0, tile));
    let n = Note::for_session(if standing == 2 { 2 } else { 3 }, Some(session));
    n.pl(player).i(unit_type.into()).b(ignore_owner);
    let mut units = Vec::new();
    let any = uu::collect_standing(&mut Game, player, unit_type, occupancy.units, ignore_owner, standing, &mut units);
    n.b(any).us(&units);
    (any, units)
}

/// `EEGetBlockingUnits` (`standing` 2, 2) and `EEGetMovableTileUnits` (1, 3): `out` replaced.
///
/// # Safety
/// `EEGetBlockingUnits` (`standing` 2, 2) and `EEGetMovableTileUnits` (1, 3): any, and the units.
pub(crate) fn tile_units_standing(
    player: u64,
    unit_type: i32,
    tile: u64,
    ignore_owner: bool,
    standing: i32,
) -> (bool, Vec<u64>) {
    tile_units_standing_in(
        &crate::astar::world_view::RegisteredWorld,
        (player, tile),
        (unit_type, standing),
        ignore_owner,
    )
}

/// `EEIsTileUnblocked` (50).
pub fn is_tile_unblocked_in(owner: &dyn GameWorld, (player, tile): (u64, u64), unit_class: i32) -> bool {
    let (occupancy, session) = super::uu_cases::read_records_in(owner, |reader| standing_tile(reader.0, tile));
    let n = Note::for_session(50, Some(session));
    n.pl(player).i(unit_class.into());
    let r = uu::is_tile_unblocked(&mut Game, player, unit_class, occupancy);
    n.b(r);
    r
}

/// `EEIsTileUnblocked` (50).
pub fn ee_units_uu_is_tile_unblocked(player: u64, unit_class: i32, tile: u64) -> u8 {
    u8::from(is_tile_unblocked_in(&crate::astar::world_view::RegisteredWorld, (player, tile), unit_class))
}

/// `EECanStandOn` (8).
pub fn can_stand_on_in(owner: &dyn GameWorld, [x, y]: Tile, unit: u64) -> bool {
    let ((record, tile), recording) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::standing_input(reader, [x, y], unit, None), Session::from_world(reader.0))
    });
    stand_check(recording, [x, y], unit, record, tile)
}

/// `EECanStandOn` (8).
pub fn ee_units_uu_can_stand_on(x: i32, y: i32, unit: u64) -> u8 {
    u8::from(can_stand_on_in(&crate::astar::world_view::RegisteredWorld, [x, y], unit))
}

fn recorded_id(record: &uu::UuView) -> i64 {
    if record.obj() == 0 {
        -2
    } else {
        i64::from(record.id())
    }
}

/// Only the actor and tile are sampled up front. Terrain checks may re-enter the game.
pub(super) fn stand_check(recording: Session<'static>, [x, y]: Tile, unit: u64, record: uu::UuView, tile: u64) -> bool {
    let n = Note::for_session(8, Some(recording));
    n.i(x.into()).i(y.into()).i(recorded_id(&record));
    let r = uu::stand_on_tile(&mut Game, [x, y], unit, record, tile);
    n.b(r);
    r
}

/// `EEFindPlaceOnTile` (4): `io` (the location) gets the spot's x and y (its z stays).
#[allow(clippy::too_many_arguments)]
pub fn find_place_on_tile_in(
    owner: &dyn GameWorld,
    (unit, unit_class): (u64, u64),
    [x, y]: Tile,
    size: i32,
    [to_x, to_y]: Tile,
    square: i32,
    io: &mut [f32; 3],
) -> bool {
    let (actor, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::PlacementActor::read(reader, unit, unit_class), Session::from_world(reader.0))
    });
    let n = Note::for_session(4, Some(session));
    let class_id = if unit_class == 0 { -2 } else { i64::from(actor.class.unit_type()) };
    n.i(actor.unit.as_ref().map_or(-2, recorded_id))
        .i(class_id)
        .i(x.into())
        .i(y.into())
        .i(size.into())
        .i(to_x.into())
        .i(to_y.into())
        .i(square.into());
    let mut p = *io;
    let found = uu::place_on_tile(&mut Game, actor, [x, y], size, [to_x, to_y], square, &mut p);
    io[0] = p[0];
    io[1] = p[1];
    n.b(found).p(*io);
    found
}

/// `EEFindPlaceOnTile` (4): `io` (the location) gets the spot's x and y (its z stays).
#[allow(clippy::too_many_arguments)]
pub fn find_place_on_tile(
    unit: u64,
    unit_class: u64,
    x: i32,
    y: i32,
    size: i32,
    to_x: i32,
    to_y: i32,
    square: i32,
    io: &mut [f32; 3],
) -> bool {
    find_place_on_tile_in(
        &crate::astar::world_view::RegisteredWorld,
        (unit, unit_class),
        [x, y],
        size,
        [to_x, to_y],
        square,
        io,
    )
}

pub(crate) fn tiles_around_in(
    owner: &dyn GameWorld,
    (unit, target): (u64, u64),
    (range, corners): (i32, i32),
    virtual_call: bool,
) -> Vec<Tile> {
    let (actor, destination, (x, y), size, recording) = super::uu_cases::read_records_in(owner, |reader| {
        let world = reader.0;
        let actor = UnitView::from_world_handle(world, unit).map_or(-2, |u| i64::from(u.id()));
        let dst = UnitView::from_world_handle(world, target);
        let id = dst.as_ref().map_or(-2, |u| i64::from(u.id()));
        let origin = dst.as_ref().map_or((0, 0), UnitView::tile_xy);
        let size = dst.and_then(|u| u.class_in(world)).map_or(0, |c| c.unit_class().fields.mTileSize);
        (actor, id, origin, size, Session::from_world(world))
    });
    let n = Note::for_session(5, Some(recording));
    n.i(actor).i(destination).i(range.into()).i(corners.into()).b(virtual_call);
    let tiles = uu::tiles_around(&mut Game, unit, target, x as i32, y as i32, size, range, corners, virtual_call);
    n.t(&tiles);
    tiles
}

/// `EEGetTilesAroundUnit` (5): the tiles around `target` (its tile and size) for `unit` (`out` replaced).
///
/// # Safety
/// `EEGetTilesAroundUnit` (5): the tiles around `target` (its tile and size) for `unit`.
pub(crate) fn tiles_around(unit: u64, target: u64, range: i32, corners: i32, virtual_call: bool) -> Vec<Tile> {
    tiles_around_in(&crate::astar::world_view::RegisteredWorld, (unit, target), (range, corners), virtual_call)
}

pub(crate) fn pick_tile_near_in(
    owner: &dyn GameWorld,
    tiles: &[Tile],
    (unit, container): (u64, u64),
    ignore_blocked_line: bool,
    io: &mut [f32; 3],
) -> bool {
    let (actors, session) = super::uu_cases::read_records_in(owner, |reader| {
        ((reader.record(unit), reader.record(container)), Session::from_world(reader.0))
    });
    let n = Note::for_session(7, Some(session));
    n.t(tiles).i(recorded_id(&actors.0)).i(recorded_id(&actors.1)).b(ignore_blocked_line);
    let mut p = *io;
    let found = uu::pick_near(&mut Game, tiles, unit, container, actors, ignore_blocked_line, &mut p);
    io[0] = p[0];
    io[1] = p[1];
    n.b(found).p(*io);
    found
}

/// `EEPickTileNear` (7): `io` as [`ee_units_uu_find_place_on_tile`]'s.
///
/// # Safety
/// `EEPickTileNear` (7): `io` (the location) gets the spot's x and y (its z stays).
pub(crate) fn pick_tile_near(
    tiles: &[Tile],
    unit: u64,
    container: u64,
    ignore_blocked_line: bool,
    io: &mut [f32; 3],
) -> bool {
    pick_tile_near_in(&crate::astar::world_view::RegisteredWorld, tiles, (unit, container), ignore_blocked_line, io)
}

/// Safe `EEFindPlacement` (10) over Rust values.
pub(crate) fn find_placement_of_in(
    owner: &dyn GameWorld,
    p: &crate::units::uc_produce::FindPlacement,
    m: &mut [[f32; 4]; 4],
) -> bool {
    let (search, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu::PlacementSearch::read(reader, *p), Session::from_world(reader.0))
    });
    let n = Note::for_session(10, Some(session));
    let class_id = if p.class == 0 { -2 } else { i64::from(search.class.unit_type()) };
    n.p(p.point).u(p.unit).i(class_id).i(p.x.into()).i(p.y.into()).i(p.size.into()).i(p.rings.into());
    n.i(i64::from(p.flags[0])).i(i64::from(p.flags[1])).i(i64::from(p.flags[2])).i(i64::from(p.flags[3])).u(p.target);
    let mut t = GeTransformation { m: *m };
    let found = uu::find_placement(&mut Game, search, &mut t);
    *m = t.m;
    n.b(found).m(&t.m);
    found
}

/// Safe `EEFindPlacement` (10) over Rust values.
pub(crate) fn find_placement_of(p: &crate::units::uc_produce::FindPlacement, m: &mut [[f32; 4]; 4]) -> bool {
    find_placement_of_in(&crate::astar::world_view::RegisteredWorld, p, m)
}

/// `EEFindPlacement` (10): `m` (a `GETransformation`'s matrix) is turned and moved to the place found.
#[allow(clippy::too_many_arguments)]
pub fn ee_units_uu_find_placement(
    point: [f32; 3],
    unit: u64,
    unit_class: u64,
    x: u32,
    y: u32,
    size: i32,
    rings: i32,
    corners: u8,
    include_center: u8,
    face_point: u8,
    linked: u8,
    m: &mut [[f32; 4]; 4],
    target: u64,
) -> u8 {
    let p = crate::units::uc_produce::FindPlacement {
        point,
        unit,
        class: unit_class,
        x,
        y,
        size,
        rings,
        flags: [corners != 0, include_center != 0, face_point != 0, linked != 0],
        target,
    };
    u8::from(find_placement_of(&p, m))
}

/// `EEGetNearestFootprintTile`: the squared distance and the tile.
pub fn nearest_footprint_tile(unit: u64, point: [f32; 3]) -> (f32, [i32; 2]) {
    uu::nearest_footprint_tile(&mut Game, unit, point)
}

/// `EETurnAway` (32).
pub fn ee_units_uu_turn_away(shared: &crate::world::game_hooks::SharedWorld, direction: i32, spread: i32) -> i32 {
    let n = Note::for_session(32, Some(Session::borrowed(&shared.recording)));
    n.i(direction.into()).i(spread.into());
    let r = uu::turn_away(&shared.random, direction, spread);
    n.i(r.into());
    r
}

/// `EEJitterHeading` (48).
pub fn ee_units_uu_jitter_heading(random: &ee_base::random::RandomStream, angle: f32, min: f32, max: f32) -> f32 {
    let n = Note::begin(48);
    n.f(angle).f(min).f(max);
    let r = uu::jitter(random, angle, min, max);
    n.f(r);
    r
}

/// Inputs for [`can_place_unit_on_tile`].
pub(crate) struct PlaceTileCheck {
    pub player: u64,
    pub unit: u64,
    pub unit_type: i32,
    pub tile: [i32; 2],
    pub skip_player_checks: bool,
    pub ignore_owner: bool,
}

/// `EECanPlaceUnitOnTile` (49): safe Rust entry point returning `(ok, blockers_flag)`.
pub(crate) fn can_place_unit_on_tile_in(owner: &dyn GameWorld, req: PlaceTileCheck) -> (bool, Option<bool>) {
    let (site, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu_place::PlacementSite::read(reader, req.unit_type, req.tile), Session::from_world(reader.0))
    });
    let n = Note::for_session(49, Some(session));
    n.pl(req.player)
        .u(req.unit)
        .i(req.unit_type.into())
        .i(req.tile[0].into())
        .i(req.tile[1].into())
        .i(u8::from(req.skip_player_checks).into());
    n.i(i64::from(req.ignore_owner));
    let mut f = None;
    let ok =
        uu_place::check_site(&mut Game, req.player, req.unit, site, req.skip_player_checks, req.ignore_owner, &mut f);
    n.b(ok);
    (ok, f)
}

/// `EECanPlaceUnitOnTile` (49): safe Rust entry point returning `(ok, blockers_flag)`.
pub(crate) fn can_place_unit_on_tile(req: PlaceTileCheck) -> (bool, Option<bool>) {
    can_place_unit_on_tile_in(&crate::astar::world_view::RegisteredWorld, req)
}

/// `EECanPlaceUnitOnTile` (49): `flag` written as the C++ wrote it (only when the tile's blockers were asked).
#[allow(clippy::too_many_arguments)]
pub fn ee_units_uu_can_place_unit_on_tile(
    player: u64,
    unit: u64,
    unit_type: i32,
    x: i32,
    y: i32,
    skip_player_checks: u8,
    ignore_owner: i32,
    flag: Option<&mut u8>,
) -> u8 {
    let (ok, f) = can_place_unit_on_tile(PlaceTileCheck {
        player,
        unit,
        unit_type,
        tile: [x, y],
        skip_player_checks: skip_player_checks != 0,
        ignore_owner: ignore_owner != 0,
    });
    if let (Some(f), Some(out)) = (f, flag) {
        *out = u8::from(f);
    }
    u8::from(ok)
}

/// `EEPlayerBlockTakes` (13).
pub fn ee_units_uu_block_takes(
    player: u64,
    unit_type: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    ignore_owner: i32,
) -> u8 {
    let n = Note::begin(13);
    n.pl(player).i(unit_type.into()).i(x.into()).i(y.into()).i(width.into()).i(height.into()).i(ignore_owner.into());
    let r = uu_place::block_takes(&mut Game, player, unit_type, x, y, width, height, ignore_owner != 0);
    n.b(r);
    u8::from(r)
}

/// `EEAdjustNavalPath` (1): with `smooth`, the kept points' indices (every point without `smooth`).
pub fn naval_path(unit: u64, path: &[[f32; 3]], smooth: bool) -> Vec<u32> {
    let n = Note::begin(1);
    n.u(unit).ps(path).i(i64::from(smooth));
    let out: Vec<u32> = if smooth {
        let xy: Vec<[f32; 2]> = path.iter().map(|p| [p[0], p[1]]).collect();
        uu_place::naval_path(&mut Game, unit, &xy)
    } else {
        (0..path.len() as u32).collect()
    };
    if n.on() {
        let new_path: Vec<[f32; 3]> = out.iter().map(|&i| path[i as usize]).collect();
        n.ps(&new_path);
    }
    out
}

/// `EEGetDockShipPlacement` (9): `m` (a `GETransformation`'s matrix) gets the place and yaw.
pub fn dock_ship_placement_in(
    owner: &dyn GameWorld,
    point: [f32; 3],
    (unit_class, unit): (u64, u64),
    (face_point, facing_only): (bool, bool),
    m: &mut [[f32; 4]; 4],
) -> bool {
    let (site, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu_place::DockSite::read(reader, unit_class, unit), Session::from_world(reader.0))
    });
    let n = Note::for_session(9, Some(session));
    let class_id = if unit_class == 0 { -2 } else { i64::from(site.class.unit_type()) };
    n.p(point).i(class_id).i(recorded_id(&site.actor)).i(i64::from(face_point)).i(i64::from(facing_only));
    let mut t = GeTransformation { m: *m };
    let found = uu_place::dock_ship_placement(&mut Game, point, site, face_point, facing_only, &mut t);
    *m = t.m;
    if n.on() {
        let yaw: f32 =
            with_unit_in(owner, unit, |w, u| u.complex_unit_in(w).map_or(0.0, |c| c.complex_fields().mLaunchYaw));
        n.b(found).m(&t.m).f(yaw);
    }
    found
}

/// `EEGetDockShipPlacement` (9): `m` (a `GETransformation`'s matrix) gets the place and yaw.
pub fn dock_ship_placement(
    point: [f32; 3],
    unit_class: u64,
    unit: u64,
    face_point: bool,
    facing_only: bool,
    m: &mut [[f32; 4]; 4],
) -> bool {
    dock_ship_placement_in(
        &crate::astar::world_view::RegisteredWorld,
        point,
        (unit_class, unit),
        (face_point, facing_only),
        m,
    )
}

pub fn find_resource_spot_in(owner: &dyn GameWorld, unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    let (record, session) = recorded_actor_in(owner, target);
    let n = Note::for_session(27, Some(session));
    n.u(unit).i(recorded_id(&record));
    let found = uu_spots::find_resource_spot(&mut Game, unit, target, record, io);
    n.b(found).p(*io);
    found
}

pub fn find_resource_spot(unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    find_resource_spot_in(&crate::astar::world_view::RegisteredWorld, unit, target, io)
}

pub fn find_next_free_tile_in(owner: &dyn GameWorld, unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    let n = note_in(owner, 28);
    n.u(unit).u(target);
    let found = uu_spots::find_next_free_tile(&mut Game, unit, target, io);
    n.b(found).p(*io);
    found
}

pub fn find_next_free_tile(unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    find_next_free_tile_in(&crate::astar::world_view::RegisteredWorld, unit, target, io)
}

pub fn wall_spot_in(owner: &dyn GameWorld, unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    let (record, session) = recorded_actor_in(owner, target);
    let n = Note::for_session(29, Some(session));
    n.u(unit).i(recorded_id(&record));
    let found = uu_spots::wall_spot(&mut Game, unit, target, record, io);
    n.b(found).p(*io);
    found
}

pub fn wall_spot(unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    wall_spot_in(&crate::astar::world_view::RegisteredWorld, unit, target, io)
}

/// `EEGetAttackPart`.
pub fn ee_units_uu_attack_part(unit: u64, target: u64) -> u64 {
    uu_spots::attack_part(&mut Game, unit, target)
}

// ---- round 2 (uu_world.rs) ----

pub fn seabed_depth_in(owner: &dyn GameWorld, unit: u64, at: [f32; 3]) -> f32 {
    let (map, session) =
        super::uu_cases::read_records_in(owner, |reader| (reader.map_handle(), Session::from_world(reader.0)));
    let n = Note::for_session(51, Some(session));
    n.u(unit).p(at);
    let z = uu_world::seabed_depth(&mut Game, unit, map, at);
    n.p([at[0], at[1], z]);
    z
}

pub fn seabed_depth(unit: u64, at: [f32; 3]) -> f32 {
    seabed_depth_in(&crate::astar::world_view::RegisteredWorld, unit, at)
}

pub fn adjust_dive_depth_in(owner: &dyn GameWorld, unit: u64, at: [f32; 3]) -> f32 {
    let (map, session) =
        super::uu_cases::read_records_in(owner, |reader| (reader.map_handle(), Session::from_world(reader.0)));
    let n = Note::for_session(52, Some(session));
    n.u(unit).p(at);
    let z = uu_world::adjust_dive_depth(&mut Game, unit, map, at);
    n.p([at[0], at[1], z]);
    z
}

pub fn adjust_dive_depth(unit: u64, at: [f32; 3]) -> f32 {
    adjust_dive_depth_in(&crate::astar::world_view::RegisteredWorld, unit, at)
}

pub(crate) fn unit_tiles_in(owner: &dyn GameWorld, unit: u64, margin: f32) -> Vec<Tile> {
    let (record, recording, session) = super::uu_cases::read_records_in(owner, |reader| {
        (reader.record(unit), reader.0.shared.recording.clone(), Session::from_world(reader.0))
    });
    let n = Note::for_session(53, Some(session));
    let mut tiles = Vec::new();
    n.i(recorded_id(&record)).f(margin).t(&tiles);
    let capture = crate::units::uu_line::CombatCapture::new(&recording);
    uu_world::unit_tiles_from(&mut Game, unit, record, &capture, &mut tiles, margin);
    n.t(&tiles);
    tiles
}

pub(crate) fn unit_tiles(unit: u64, margin: f32) -> Vec<Tile> {
    unit_tiles_in(&crate::astar::world_view::RegisteredWorld, unit, margin)
}

pub fn unit_radius_in(owner: &dyn GameWorld, unit: u64, other: u64) -> f32 {
    let (actor, origin, other_id, transform, session) = super::uu_cases::read_records_in(owner, |reader| {
        let from = reader.record(other);
        let actor = reader.record(unit);
        (actor, from.0.location, recorded_id(&from), reader.transform(actor.0.complex), Session::from_world(reader.0))
    });
    let n = Note::for_session(55, Some(session));
    n.i(recorded_id(&actor)).i(other_id);
    let r = uu_world::unit_radius(&actor, origin, transform);
    n.f(r);
    r
}

pub fn unit_radius(unit: u64, other: u64) -> f32 {
    unit_radius_in(&crate::astar::world_view::RegisteredWorld, unit, other)
}

pub fn angle_from_north(from: [f32; 3], to: [f32; 3]) -> f32 {
    let n = Note::begin(56);
    n.p(from).p(to);
    let r = uu_world::angle_from_north(from, to);
    n.f(r);
    r
}

/// `EEGetHeadingBetween` (57): the ground heading from `from` to `to` (`UMArcTan2(-dx, dy)`).
pub fn heading_between(from: [f32; 3], to: [f32; 3]) -> f32 {
    let n = Note::begin(57);
    n.p(from).p(to);
    let r = uu_world::heading_between(from, to);
    n.f(r);
    r
}

/// `EEIsWithinReach` (`at` None, 60) and `EEIsWithinReachOf` (61).
pub fn within_reach(unit: u64, target: u64, at: Option<[f32; 3]>) -> bool {
    let n = Note::begin(if at.is_none() { 60 } else { 61 });
    if let Some(p) = at {
        n.p(p);
    }
    n.u(unit).u(target);
    let r = uu_world::within_reach(&mut Game, unit, target, at);
    n.b(r);
    r
}

/// `EEIsFootprintVisibleTo` (62).
pub fn footprint_visible_in(owner: &dyn GameWorld, unit: u64, player: u64) -> bool {
    let (map, record, session) = super::uu_cases::read_records_in(owner, |reader| {
        (reader.map_handle(), reader.record(unit), Session::from_world(reader.0))
    });
    let n = Note::for_session(62, Some(session));
    n.i(recorded_id(&record)).pl(player);
    let r = uu_world::footprint_visible(&mut Game, record, map, player);
    n.b(r);
    r
}

/// `EEIsFootprintVisibleTo` (62).
pub fn ee_units_uu_footprint_visible(unit: u64, player: u64) -> u8 {
    u8::from(footprint_visible_in(&crate::astar::world_view::RegisteredWorld, unit, player))
}

/// `EEGetEscapePoint` (18) (`io` left alone without attackers).
pub fn escape_point_in(owner: &dyn GameWorld, unit: u64, io: &mut [f32; 2]) -> bool {
    let (record, session) = recorded_actor_in(owner, unit);
    let n = Note::for_session(18, Some(session));
    n.i(recorded_id(&record));
    let r = uu_world::escape_point(&mut Game, unit, record.0.complex, io);
    n.b(r).f(io[0]).f(io[1]);
    r
}

/// `EEGetEscapePoint` (18) (`io` left alone without attackers).
pub fn escape_point(unit: u64, io: &mut [f32; 2]) -> bool {
    escape_point_in(&crate::astar::world_view::RegisteredWorld, unit, io)
}

fn note_footprint(note: &Note, record: &uu::UuView) {
    if let Some(class) = record.0.class_fields.as_ref() {
        note.foot(record.tile_x().into(), record.tile_y().into(), class.mTileSize.into());
    }
}

pub fn footprint_link_in(owner: &dyn GameWorld, unit: u64, add: bool) {
    let (record, session) = recorded_actor_in(owner, unit);
    let n = Note::for_session(if add { 66 } else { 67 }, Some(session));
    n.i(recorded_id(&record));
    uu_world::footprint_link(&mut Game, unit, record, add);
    note_footprint(&n, &record);
}

pub fn footprint_link(unit: u64, add: bool) {
    footprint_link_in(&crate::astar::world_view::RegisteredWorld, unit, add);
}

pub fn building_region_in(owner: &dyn GameWorld, unit: u64, add: bool) {
    let (record, session) = recorded_actor_in(owner, unit);
    let n = Note::for_session(if add { 69 } else { 70 }, Some(session));
    n.i(recorded_id(&record));
    uu_world::building_region(&mut Game, unit, record, add);
    if add {
        note_footprint(&n, &record);
    }
}

pub fn building_region(unit: u64, add: bool) {
    building_region_in(&crate::astar::world_view::RegisteredWorld, unit, add);
}

/// `EEStepAsideFromSite` (71).
pub fn ee_units_uu_step_aside(unit: u64, class: u64, player: u64, x: i32, y: i32, force: u8) {
    let n = Note::begin(71);
    n.u(unit).c(class).pl(player).i(x.into()).i(y.into()).i(force.into());
    uu_world::step_aside_from_site(&mut Game, unit, class, player, [x, y], force != 0);
}

/// `EEBuildWall` (73).
pub fn build_wall(group: u64, pieces: &[u64]) {
    let n = Note::begin(73);
    if n.on() {
        n.i(Game.group_len(group).into()).us(pieces);
    }
    uu_world::build_wall(&mut Game, group, pieces);
}

/// `EEPlanWall` (74) appends new pieces to the supplied plan.
pub fn plan_wall_in(
    owner: &dyn GameWorld,
    ([start_x, start_y], [end_x, end_y]): ([f32; 2], [f32; 2]),
    (class, player): (u64, u64),
    placement: uu_world::WallPlacement<'_>,
    skip_player_checks: bool,
    pieces: &mut Vec<u64>,
) {
    let foundation = matches!(placement, uu_world::WallPlacement::Foundation);
    let (wall, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu_world::WallClass::read(reader, class), Session::from_world(reader.0))
    });
    let n = Note::for_session(74, Some(session));
    n.f(start_x).f(start_y).f(end_x).f(end_y).i(wall.record_type()).pl(player).i(i64::from(foundation));
    n.i(i64::from(skip_player_checks)).us(pieces);
    uu_world::plan_wall(
        &mut Game,
        [start_x, start_y],
        [end_x, end_y],
        wall,
        player,
        placement,
        skip_player_checks,
        pieces,
    );
    n.us(pieces);
}

/// `EEPlanWall` (74) appends new pieces to the supplied plan.
#[allow(clippy::too_many_arguments)]
pub fn plan_wall(
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    class: u64,
    player: u64,
    placement: uu_world::WallPlacement<'_>,
    skip_player_checks: bool,
    pieces: &mut Vec<u64>,
) {
    plan_wall_in(
        &crate::astar::world_view::RegisteredWorld,
        ([start_x, start_y], [end_x, end_y]),
        (class, player),
        placement,
        skip_player_checks,
        pieces,
    );
}

/// `EEShapeWall` (76) (its raised corners unused but noted).
pub fn shape_wall_in(owner: &dyn GameWorld, complex: u64, (corner, raised_corners): (i32, i32)) {
    let (transform, id, session) = super::uu_cases::read_records_in(owner, |reader| {
        let actor = UnitView::from_world_handle(reader.0, complex);
        let id = actor.as_ref().map_or(-2, |u| i64::from(u.id()));
        let transform = GeTransformation { m: actor.map(|u| u.transform_in(reader.0)).unwrap_or_default() };
        (transform, id, Session::from_world(reader.0))
    });
    let n = Note::for_session(76, Some(session));
    n.i(id).i(corner.into()).i(raised_corners.into());
    uu_world::shape_wall(&mut Game, complex, corner, transform);
    if n.on() {
        n.m(&with_unit_in(owner, complex, |w, u| u.transform_in(w)));
    }
}

/// `EEShapeWall` (76) (its raised corners unused but noted).
pub fn ee_units_uu_shape_wall(complex: u64, corner: i32, raised_corners: i32) {
    shape_wall_in(&crate::astar::world_view::RegisteredWorld, complex, (corner, raised_corners));
}

/// `EEIsTileTopAbove` (77) (`wall`: the wall found, 0 for none).
pub fn tile_top_above_in(owner: &dyn GameWorld, [x, y]: Tile, height: f32, bare: bool) -> (bool, u64) {
    let (tile, session) = super::uu_cases::read_records_in(owner, |reader| {
        let map = reader.map_handle();
        (reader.tile_handle(map, [x, y]), Session::from_world(reader.0))
    });
    let n = Note::for_session(77, Some(session));
    n.i(x.into()).i(y.into()).f(height).i(i64::from(bare));
    let (above, found) = uu_world::top_above(&mut Game, tile, height, bare);
    n.u(found).b(above);
    (above, found)
}

/// `EEIsTileTopAbove` (77) (`wall`: the wall found, 0 for none).
pub fn tile_top_above(x: i32, y: i32, height: f32, bare: bool) -> (bool, u64) {
    tile_top_above_in(&crate::astar::world_view::RegisteredWorld, [x, y], height, bare)
}

/// `EEIsLineBlocked` (78) (`wall` Some when a tile was asked, `last`: the last free tile).
pub fn line_blocked_in(owner: &dyn GameWorld, [x1, y1]: Tile, [x2, y2]: Tile) -> (bool, Option<u64>, [i32; 2]) {
    let (endpoints, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu_world::LineEndpoints::read(reader, [x1, y1], [x2, y2]), Session::from_world(reader.0))
    });
    let n = Note::for_session(78, Some(session));
    n.i(x1.into()).i(y1.into()).i(x2.into()).i(y2.into());
    let (blocked, found, last_x, last_y) = uu_world::check_line(&mut Game, endpoints);
    n.b(blocked).i(last_x.into()).i(last_y.into());
    (blocked, found, [last_x, last_y])
}

/// `EEIsLineBlocked` (78) (`wall` Some when a tile was asked, `last`: the last free tile).
pub fn line_blocked(x1: i32, y1: i32, x2: i32, y2: i32) -> (bool, Option<u64>, [i32; 2]) {
    line_blocked_in(&crate::astar::world_view::RegisteredWorld, [x1, y1], [x2, y2])
}

/// `EEGetPathLengthTo` (80) (`tile` in and out).
pub fn path_length_to_in(owner: &dyn GameWorld, unit: u64, tile: &mut [i32; 2], limit: u32, walls: bool) -> f32 {
    let (record, session) = recorded_actor_in(owner, unit);
    let n = Note::for_session(80, Some(session));
    n.i(recorded_id(&record)).i(tile[0].into()).i(tile[1].into()).i(limit.into()).i(i64::from(walls));
    let r = uu_world::path_length_to(&mut Game, unit, [record.tile_x(), record.tile_y()], tile, limit, walls);
    n.f(r).i(tile[0].into()).i(tile[1].into());
    r
}

/// `EEGetPathLengthTo` (80) (`tile` in and out).
pub fn path_length_to(unit: u64, tile: &mut [i32; 2], limit: u32, walls: bool) -> f32 {
    path_length_to_in(&crate::astar::world_view::RegisteredWorld, unit, tile, limit, walls)
}

/// `EEComputeSoundParameters` whole: returns `[volume, pan, pitch]`.
pub(crate) fn compute_sound_in(owner: &dyn GameWorld, volume: f32, at: [f32; 3]) -> [f32; 3] {
    let (camera, assets) = super::uu_cases::read_records_in(owner, |view| {
        (super::uu_host::sound_camera(view.0, Some(at)), view.0.shared.clone())
    });
    let view = uu_world::sound_view(camera, || uu_world::project_sound(&assets.camera, at));
    let _n = Note::for_session(82, Some(Session::borrowed(&assets.recording)));
    uu_world::sound_parameters(&view, volume, at)
}

/// `EEComputeSoundParameters` whole: returns `[volume, pan, pitch]`.
pub(crate) fn compute_sound(volume: f32, at: [f32; 3]) -> [f32; 3] {
    compute_sound_in(&crate::astar::world_view::RegisteredWorld, volume, at)
}

/// `EEComputeSoundParameters` whole: the camera's view of `location` (the reads, before the note), then the
/// note (82) and the arithmetic; returns `[volume, pan, pitch]`.
pub fn ee_units_uu_compute_sound(volume: f32, location: [f32; 3]) -> [f32; 3] {
    compute_sound(volume, location)
}

/// A Doppler sample is captured from one arena, including the identity sent
/// to the UUTL stream. Aircraft without their own UUTL entry still compute a
/// factor with a zero camera if there is no published viewer.
pub(super) fn doppler_pitch_in(owner: &dyn GameWorld, unit: u64, volume: f32, pitch: &mut f32, noted: bool) {
    let sample = super::uu_cases::read_records_in(owner, |view| {
        let world = view.0;
        let camera = super::uu_host::sound_camera(world, None);
        if noted && camera.is_none() {
            return None;
        }
        let source = world.units().get_by_handle(unit);
        let motion = source
            .and_then(|u| world.units().get(u.unit.mComplexUnit?))
            .map(|c| (c.complex.mVelocity, c.physical_model.location.m));
        let (velocity, location) =
            if noted { motion.expect("a unit's complex unit") } else { motion.unwrap_or_default() };
        let id = source.map_or(-2, |u| i64::from(u.rts.mUnitID));
        Some((camera.unwrap_or_default(), velocity, location, id, noted.then(|| Session::from_world(world))))
    });
    let Some((camera, velocity, location, id, session)) = sample else { return };
    let n = Note::for_session(83, session);
    n.i(id).f(volume).f(*pitch);
    if let Some(p) = uu_world::doppler_pitch(volume, velocity, &GeTransformation { m: location }, camera) {
        *pitch = p;
    }
    n.f(*pitch);
}

pub(super) fn doppler_pitch(unit: u64, volume: f32, pitch: &mut f32, noted: bool) {
    doppler_pitch_in(&crate::astar::world_view::RegisteredWorld, unit, volume, pitch, noted);
}

/// `EEEditorCanPlace` (72).
pub fn editor_can_place_in(owner: &dyn GameWorld, player: u64, unit_type: i32, at: [f32; 3], [x, y]: Tile) -> bool {
    let (site, session) = super::uu_cases::read_records_in(owner, |reader| {
        (uu_place::PlacementSite::read(reader, unit_type, [x, y]), Session::from_world(reader.0))
    });
    let n = Note::for_session(72, Some(session));
    n.pl(player).i(unit_type.into()).p(at).i(x.into()).i(y.into());
    let r = uu_world::editor_can_place(&mut Game, player, at, site);
    n.b(r);
    r
}

/// `EEEditorCanPlace` (72).
pub fn editor_can_place(player: u64, unit_type: i32, at: [f32; 3], x: i32, y: i32) -> bool {
    editor_can_place_in(&crate::astar::world_view::RegisteredWorld, player, unit_type, at, [x, y])
}

/// `EEDepositLoad` (84).
pub fn deposit_load_in(owner: &dyn GameWorld, unit: u64, container: u64) {
    let (load, recording) = recorded_actor_in(owner, unit);
    let n = Note::for_session(84, Some(recording));
    n.i(recorded_id(&load));
    n.u(container).i(i64::from(load.resource_amount())).i(i64::from(load.resource_type()));
    uu_world::deposit_load(&mut Game, unit, container, load);
}

/// `EEDepositLoad` (84).
pub fn ee_units_uu_deposit_load(unit: u64, container: u64) {
    deposit_load_in(&crate::astar::world_view::RegisteredWorld, unit, container);
}

// ---- round 3: the plain reads (uu_reads.rs) over the world views

/// `EEIsUnitMovable`.
pub fn is_unit_movable_in(owner: &dyn GameWorld, unit: u64) -> bool {
    with_unit_in(owner, unit, |w, u| {
        let class = u.class_in(w).expect("a unit has a class");
        let speed: f32 = class.unit_class().fields.mMaxVelocity;
        uu_reads::is_unit_movable(u.hit_points(), class.category(), speed)
    })
}

/// `EEIsUnitMovable`.
pub fn ee_units_uu_is_unit_movable(unit: u64) -> u8 {
    u8::from(is_unit_movable_in(&crate::astar::world_view::RegisteredWorld, unit))
}

/// `EEGetDistanceSquared`: the squared ground distance between two complex units.
pub fn distance_squared_in(owner: &dyn GameWorld, unit: u64, other: u64) -> f32 {
    let [a, b] = super::uu_cases::read_records_in(owner, |reader| {
        [unit, other]
            .map(|handle| UnitView::from_world_handle(reader.0, handle).map_or([0.0; 3], |u| u.location_in(reader.0)))
    });
    Ge2DPoint { x: a[0], y: a[1] }.distance_to_squared(Ge2DPoint { x: b[0], y: b[1] })
}

/// `EEGetDistanceSquared`: the squared ground distance between two complex units.
pub fn ee_units_uu_distance_squared(unit: u64, other: u64) -> f32 {
    distance_squared_in(&crate::astar::world_view::RegisteredWorld, unit, other)
}

/// `EEGetLeadUnitID`: the id of the player's viewed unit, else its selected group's first unit, else -1.
pub fn lead_unit_id_in(owner: &dyn GameWorld, player: u64) -> i64 {
    if player == 0 {
        return -1;
    }
    owner.inspect(|w| {
        let Some(p) = w.player_by_handle(player) else { return 0 };
        let unit_id = |handle| w.units().get_by_handle(handle).map_or(0, |u| u.rts.mUnitID);
        let first = w
            .groups()
            .get_raw(p.objects.mSelectedGroup.raw() as u64)
            .and_then(|g| g.units.first())
            .map(|&u| unit_id(u));
        let viewed = p.objects.mSelectedViewedUnit.raw() as u64;
        uu_reads::lead_unit_id(first, (viewed != 0).then(|| unit_id(viewed))).map_or(-1, i64::from)
    })
}

/// `EEGetLeadUnitID`: the id of the player's viewed unit, else its selected group's first unit, else -1.
pub fn ee_units_uu_lead_unit_id(player: u64) -> i64 {
    lead_unit_id_in(&crate::astar::world_view::RegisteredWorld, player)
}

/// `EEGetAimPoint` (63).
pub fn aim_point_in(owner: &dyn GameWorld, unit: u64, target: [f32; 3]) -> [f32; 3] {
    let ((id, position, range), recording) = super::uu_cases::read_records_in(owner, |reader| {
        let world = reader.0;
        let input = UnitView::from_world_handle(world, unit).map_or((-2, [0.0; 3], 0.0), |u| {
            (i64::from(u.id()), u.location_in(world), u.stats().map_or(0.0, |s| s.range()))
        });
        (input, Session::from_world(world))
    });
    let n = Note::for_session(63, Some(recording));
    n.i(id).p(target);
    let p = uu_reads::aim_point(position, target, range);
    n.p(p);
    p
}

/// `EEGetAimPoint` (63).
pub fn aim_point(unit: u64, target: [f32; 3]) -> [f32; 3] {
    aim_point_in(&crate::astar::world_view::RegisteredWorld, unit, target)
}

/// Collect from the published map. Keep all predicates local to this
/// traversal so a filter cannot reenter the world while a region is borrowed.
pub(crate) enum RegionFilter<'a> {
    All,
    Alive,
    Near([f32; 3], f32),
    Morale { slot: usize, area: &'a crate::tech::area_effect::BuildingSearch, types: &'a [i32] },
}

pub(crate) fn collect_matching_in(
    owner: &dyn GameWorld,
    rect: uu_reads::TileRect,
    filter: RegionFilter<'_>,
    out: &mut Vec<u64>,
) -> i32 {
    owner
        .inspect(|world| {
            let map = super::rec::MapSource::Published.select(world)?;
            let Some(regions) = map.unit_regions_ref() else { return Some(out.len() as i32) };
            let owner = match &filter {
                RegionFilter::Morale { slot, .. } => super::player_units::Roster::Slot(*slot).resolve(world),
                _ => 0,
            };
            let footprint = |handle| {
                let Some(u) = world.units().get_by_handle(handle) else { return Default::default() };
                let size = u.unit.mUnitClass.and_then(|class| world.class(class)).map_or(0, |c| c.fields.mTileSize);
                ([u.rts.mTileX, u.rts.mTileY], u.rts.mUnitID, size)
            };
            let keep = |handle| {
                let unit = || UnitView::from_world_handle(world, handle);
                match &filter {
                    RegionFilter::All => true,
                    RegionFilter::Alive => unit().is_some_and(|u| u.hit_points() as i32 > 0),
                    RegionFilter::Near(center, radius) => {
                        uu_reads::in_circle(unit().map_or([0.; 3], |u| u.location_in(world)), *center, *radius)
                    }
                    RegionFilter::Morale { area, types, .. } => unit().is_some_and(|u| {
                        let Some(class) = u.class_in(world) else { return false };
                        u.player_in(world).map_or(0, |p| p.handle()) == owner
                            && u.hit_points() as i32 > 0
                            && u.is_built()
                            && area.includes(u.tile_xy(), class.tile_size())
                            && types.contains(&(class.unit_type() as i32))
                    }),
                }
            };
            Some(uu_reads::units_in_rectangle(regions, rect, footprint, keep, out))
        })
        .unwrap_or(out.len() as i32)
}

pub(crate) fn collect_matching(rect: uu_reads::TileRect, filter: RegionFilter<'_>, out: &mut Vec<u64>) -> i32 {
    collect_matching_in(&crate::astar::world_view::RegisteredWorld, rect, filter, out)
}

pub fn collect_units_in(owner: &dyn GameWorld, rect: uu_reads::TileRect, out: &mut Vec<u64>) -> i32 {
    collect_matching_in(owner, rect, RegionFilter::All, out)
}

pub fn collect_units(rect: uu_reads::TileRect, out: &mut Vec<u64>) -> i32 {
    collect_units_in(&crate::astar::world_view::RegisteredWorld, rect, out)
}

/// `EEGetUnitsNear` (the units within `radius` of `center`).
pub fn units_near_in(owner: &dyn GameWorld, center: [f32; 3], radius: f32) -> Vec<u64> {
    let mut out = Vec::new();
    collect_matching_in(owner, uu_reads::near_rect(center, radius), RegionFilter::Near(center, radius), &mut out);
    out
}

/// `EEGetUnitsNear` (the units within `radius` of `center`).
pub fn units_near(center: [f32; 3], radius: f32) -> Vec<u64> {
    units_near_in(&crate::astar::world_view::RegisteredWorld, center, radius)
}

/// `EEGetUnitsInRadius`: the units around (x, y).
pub fn units_in_radius_in(owner: &dyn GameWorld, [x, y]: [f32; 2], radius: f32) -> Vec<u64> {
    let mut units = Vec::new();
    if let Some(rect) = uu_reads::radius_rect([x, y], radius) {
        collect_units_in(owner, rect, &mut units);
    }
    units
}

/// `EEGetUnitsInRadius`: the units around (x, y).
pub fn units_in_radius(x: f32, y: f32, radius: f32) -> Vec<u64> {
    units_in_radius_in(&crate::astar::world_view::RegisteredWorld, [x, y], radius)
}

/// `EEUUGetIsUnitClassTargetable` (`can_target` 0) and `EECanTargetClass` (1): `attacker` may be 0, a null class is
/// never targetable.
pub fn ee_units_uu_targetable(attacker: u64, class: u64, can_target: u8) -> u8 {
    let input = crate::units::uu_host::class_read(class, |c| {
        Some(if attacker == 0 {
            crate::units::uh_body::target_class(c)
        } else {
            crate::units::unit_queries::UnitQueries { unit: attacker, class }
                .inspect_target(|target| crate::units::uh_body::targetable_input(target.world, attacker, c))
        })
    });
    let Some(input) = input else { return 0 };
    u8::from(if can_target != 0 {
        crate::combat::leaves::can_target_class(&input)
    } else {
        crate::combat::leaves::targetable(&input)
    })
}
