//! The unit utilities' entry points (the C++ functions of EEFOFindNewTargetNearOldTarget.cpp forward here; their
//! names and signatures stay the C++ callers'). Vectors cross as their C++ objects (`std::vector<U2DPoint<long> >*`,
//! `std::vector<EEUnit*>*`), read and refilled through the host; units, classes, players, tiles and maps as their
//! objects' addresses. Each entry point a C++ utility forwards to notes its call (UUTL, uu_note.rs: the kind, the
//! inputs, the result, the outputs, in the C++ notes' order). Absent from a test binary.

#![cfg(not(test))]

use std::ffi::c_void;

use ee_base::math::types::Ge2DPoint;
use ee_base::math::types::GeTransformation;

use crate::units::uu;
use crate::units::uu_host::{set_tiles_handle, tiles_of_handle, units_of_handle, with_cpp_units, Game};
use crate::units::uu_note::Note;
use crate::units::uu_place;
use crate::units::uu_reads;
use crate::units::uu_spots;
use crate::units::uu_tiles::{self, Tile};
use crate::units::uu_world::{self, UuWorld};
use crate::world::UnitView;

/// A unit's view for a note's reads (the unit is the caller's live unit).
fn with_unit<R: Default>(unit: u64, f: impl FnOnce(UnitView<'_>) -> R) -> R {
    crate::units::uu_host::read(|t| crate::units::rec::unit_view(t, unit).map(f).unwrap_or_default())
}

/// A unit's tile and its class's size (`GetTileX()`, `GetTileY()`, `mUnitClass->mTileSize`).
fn foot_of(unit: u64) -> (i64, i64, i64) {
    with_unit(unit, |u| {
        let (x, y) = u.tile_xy();
        let size = u.class().map_or(0, |c| i64::from(c.unit_class().fields.mTileSize));
        (x, y, size)
    })
}

/// `EEGetSquareRing` (19; `square`: `EEGetSideTiles`, 20).
pub(crate) fn square_ring(x: i32, y: i32, width: i32, height: i32, square: bool) -> Vec<Tile> {
    let n = Note::begin(if square { 20 } else { 19 });
    n.i(x.into()).i(y.into()).i(width.into());
    if !square {
        n.i(height.into());
    }
    let tiles = uu_tiles::square_ring(x, y, width, height);
    n.t(&tiles);
    tiles
}

/// `EEGetSquareRingTiles` (33).
pub(crate) fn square_ring_tiles(x: i32, y: i32, radius: i32) -> Vec<Tile> {
    let n = Note::begin(33);
    n.i(x.into()).i(y.into()).i(radius.into());
    let tiles = uu_tiles::square_ring_tiles(x, y, radius);
    n.t(&tiles);
    tiles
}

/// `EEGetTilesInRadius` (35): appended to `tiles`.
pub fn tiles_in_radius(x: i32, y: i32, radius: u32, inclusive: bool, tiles: &mut Vec<Tile>) {
    let n = Note::begin(35);
    n.i(x.into()).i(y.into()).i(radius.into()).b(inclusive).t(tiles);
    uu_tiles::tiles_in_radius(x, y, radius, inclusive, tiles);
    n.t(tiles);
}

/// `EEGetTilesNearPoint` (34) (appended to `io`).
pub fn ee_units_uu_get_tiles_near_point(point: [f32; 3], distance: f32, io: u64) {
    let mut tiles = tiles_of_handle(io);
    tiles_near_point(point, distance, &mut tiles);
    set_tiles_handle(io, &tiles);
}

/// `EEGetTilesNearPoint` (34): appended to `tiles`.
pub fn tiles_near_point(p: [f32; 3], distance: f32, tiles: &mut Vec<Tile>) {
    let n = Note::begin(34);
    n.p(p).f(distance).t(tiles);
    uu_tiles::tiles_near_point(p[0], p[1], distance, tiles);
    n.t(tiles);
}

/// `EEDropDiagonalCorners` (`which` 0, 15) and `EEDropRepeatedTiles` (1, 46) on tile vector handle `io`.
pub(crate) fn drop_tiles_handle(which: i32, io: u64) {
    let n = Note::begin(if which == 0 { 15 } else { 46 });
    let mut tiles = tiles_of_handle(io);
    n.t(&tiles);
    if which == 0 {
        uu_tiles::drop_diagonal_corners(&mut tiles);
    } else {
        uu_tiles::drop_repeated_tiles(&mut tiles);
    }
    set_tiles_handle(io, &tiles);
    n.t(&tiles);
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
pub fn move_in_direction(x: f32, y: f32, direction: i32, distance: i32) -> [f32; 2] {
    let n = Note::begin(31);
    n.f(x).f(y).i(direction.into()).i(distance.into());
    let p = uu_tiles::move_in_direction(x, y, direction, distance);
    n.f(p[0]).f(p[1]);
    p
}

/// `EEGetTileDirection` (14).
pub fn ee_units_uu_tile_direction(x1: i32, y1: i32, x2: i32, y2: i32) -> i32 {
    let n = Note::begin(14);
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
pub fn ee_units_uu_is_corner_blocked(x1: i32, y1: i32, x2: i32, y2: i32) -> u8 {
    let n = Note::begin(23);
    n.i(x1.into()).i(y1.into()).i(x2.into()).i(y2.into());
    let r = uu::is_corner_blocked(&mut Game, x1, y1, x2, y2);
    n.b(r);
    u8::from(r)
}

/// `EEGetBlockRing` (21; `square`: `EEGetSquareBlockRing`, 22) on `tiles` (cleared unless `append`).
#[allow(clippy::too_many_arguments)]
pub fn block_ring(
    corners: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    tiles: &mut Vec<Tile>,
    append: bool,
    square: bool,
) {
    let n = Note::begin(if square { 22 } else { 21 });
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

/// [`block_ring`] on a C++ tile vector handle.
pub(crate) fn block_ring_handle(corners: i32, ring: [i32; 4], io: u64, append: bool, square: bool) {
    let mut tiles = tiles_of_handle(io);
    block_ring(corners, ring[0], ring[1], ring[2], ring[3], &mut tiles, append, square);
    set_tiles_handle(io, &tiles);
}

/// `EEGetRingCorners` (24; `square`: `EEGetCornerTiles`, 25).
pub(crate) fn ring_corners(corners: i32, x: i32, y: i32, width: i32, height: i32, square: bool) -> Vec<Tile> {
    let n = Note::begin(if square { 25 } else { 24 });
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

/// `EEGetUnitsOn` (`which` 0, 42: appended to `io`), `EEGetUnitsOnTiles` (1, not noted); the number found (all of
/// `io` for 1).
///
/// # Safety
/// `EEGetUnitsOn` (42): the units of `tiles` appended to `units`; their number.
pub fn units_on(tiles: &[Tile], units: &mut Vec<u64>) -> i32 {
    let n = Note::begin(42);
    n.t(tiles).us(units);
    let count = uu::units_on(&mut Game, tiles, units);
    n.i(count.into()).us(units);
    count
}

/// `EEGetUnitsOnTile` (41): the units on tile (x, y), and the count it answers.
pub fn units_on_tile(x: i32, y: i32) -> (i32, Vec<u64>) {
    let n = Note::begin(41);
    n.i(x.into()).i(y.into());
    let mut units = Vec::new();
    let count = uu::units_on(&mut Game, &[[x, y]], &mut units);
    n.i(count.into()).us(&units);
    (count, units)
}

/// `EEGetUnitsInRectangle` (38) into a Rust list (appended).
pub fn units_in_rectangle(left: f32, top: f32, right: f32, bottom: f32, units: &mut Vec<u64>) -> i32 {
    let n = Note::begin(38);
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
pub(crate) fn units_of_type_on_tiles(tiles: &[Tile], unit_type: i32, units: &mut Vec<u64>) -> i32 {
    let n = Note::begin(43);
    n.t(tiles).i(unit_type.into()).us(units);
    let count = uu::units_of_type_on_tiles(&mut Game, tiles, None, unit_type, units);
    n.i(count.into()).us(units);
    count
}

/// `EEGetTileUnitOfType` (39).
pub fn ee_units_uu_tile_unit_of_type(x: i32, y: i32, unit_type: u32) -> u64 {
    let n = Note::begin(39);
    n.i(x.into()).i(y.into()).i(unit_type.into());
    let r = uu::tile_unit_of_type(&mut Game, [x, y], unit_type, None);
    n.u(r);
    r
}

/// `EEGetPlayerUnitsOfType` (40) (appended to `io`); their number.
///
/// # Safety
/// `EEGetPlayerUnitsOfType` (40): appended to `units`; their number.
pub fn player_units_of_type(unit_type: i32, index: i32, units: &mut Vec<u64>) -> i32 {
    let n = Note::begin(40);
    n.i(unit_type.into()).i(index.into()).us(units);
    let count = uu::player_units_of_type(&mut Game, unit_type, index, units);
    n.i(count.into()).us(units);
    count
}

/// `EEGetFootprintTiles` (`which` 0, 36), `EEGetResourceSpots` (1, 44): into `io` as the C++ did.
///
/// # Safety
/// `EEGetFootprintTiles` (`which` 0, 36), `EEGetResourceSpots` (1, 44) on `tiles` (as the C++ did).
pub fn unit_tiles(which: i32, unit: u64, tiles: &mut Vec<Tile>) {
    let n = Note::begin(if which == 0 { 36 } else { 44 });
    n.u(unit).t(tiles);
    if which == 0 {
        uu::footprint_tiles(&mut Game, unit, tiles);
    } else {
        uu::resource_spots(&mut Game, unit, tiles);
    }
    n.t(tiles);
}

/// `EEGetFarmDropSites` (16) into an empty list: whether any, the sites.
pub fn farm_drop_sites(unit: u64) -> (bool, Vec<u64>) {
    let n = Note::begin(16);
    let mut units = Vec::new();
    n.u(unit).us(&units);
    let found = uu::farm_drop_sites(&mut Game, unit, &mut units);
    n.b(found).us(&units);
    (found, units)
}

/// `EEGetFarmDropSites` (16) (appended to unit vector handle `io`).
pub(crate) fn farm_drop_sites_handle(unit: u64, io: u64) -> bool {
    with_cpp_units(io, |units| {
        let n = Note::begin(16);
        n.u(unit).us(units);
        let found = uu::farm_drop_sites(&mut Game, unit, units);
        n.b(found).us(units);
        found
    })
}

/// `EEFindFreeFarm` (17): the farm's complex unit (0: none).
pub fn find_free_farm(unit: u64, free_only: bool, ring: &mut i32) -> u64 {
    let n = Note::begin(17);
    n.u(unit).i(i64::from(free_only)).i((*ring).into());
    let farm = uu::find_free_farm(&mut Game, unit, free_only, ring);
    let complex = with_unit(farm, |f| f.complex_unit_handle());
    n.u(complex).i((*ring).into());
    complex
}

/// `EEPickWallPieces`: one piece per tile into `out`.
pub fn ee_units_uu_pick_wall_pieces(map: u64, tiles: u64, out: &mut [i32]) {
    let pieces = uu::pick_wall_pieces(&mut Game, map, &tiles_of_handle(tiles));
    for (dst, &src) in out.iter_mut().zip(&pieces) {
        *dst = src;
    }
}

/// `EEGetTileUnitStanding` (11).
pub fn ee_units_uu_tile_unit_standing(unit: u64, player: u64, unit_type: i32, ignore_owner: u8) -> i32 {
    let n = Note::begin(11);
    n.u(unit).pl(player).i(unit_type.into()).i(ignore_owner.into());
    let r = uu::tile_unit_standing(&mut Game, unit, player, unit_type, ignore_owner != 0);
    // (the C++ returned it as a char)
    n.i(i64::from(r as i8));
    r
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
    let n = Note::begin(if standing == 2 { 2 } else { 3 });
    n.pl(player).i(unit_type.into()).b(ignore_owner);
    let mut units = Vec::new();
    let any = uu::tile_units_standing(&mut Game, player, unit_type, tile, ignore_owner, standing, &mut units);
    n.b(any).us(&units);
    (any, units)
}

/// `EEIsTileUnblocked` (50).
pub fn ee_units_uu_is_tile_unblocked(player: u64, unit_class: i32, tile: u64) -> u8 {
    let n = Note::begin(50);
    n.pl(player).i(unit_class.into());
    let r = uu::is_tile_unblocked(&mut Game, player, unit_class, tile);
    n.b(r);
    u8::from(r)
}

/// `EECanStandOn` (8).
pub fn ee_units_uu_can_stand_on(x: i32, y: i32, unit: u64) -> u8 {
    let n = Note::begin(8);
    n.i(x.into()).i(y.into()).u(unit);
    let r = uu::can_stand_on(&mut Game, [x, y], unit);
    n.b(r);
    u8::from(r)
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
    let n = Note::begin(4);
    n.u(unit).c(unit_class).i(x.into()).i(y.into()).i(size.into()).i(to_x.into()).i(to_y.into()).i(square.into());
    let mut p = *io;
    let found = uu::find_place_on_tile(&mut Game, unit, unit_class, x, y, size, to_x, to_y, square, &mut p);
    io[0] = p[0];
    io[1] = p[1];
    n.b(found).p(*io);
    found
}

/// `EEGetTilesAroundUnit` (5): the tiles around `target` (its tile and size) for `unit` (`out` replaced).
///
/// # Safety
/// `EEGetTilesAroundUnit` (5): the tiles around `target` (its tile and size) for `unit`.
pub(crate) fn tiles_around(unit: u64, target: u64, range: i32, corners: i32, virtual_call: bool) -> Vec<Tile> {
    let n = Note::begin(5);
    n.u(unit).u(target).i(range.into()).i(corners.into()).b(virtual_call);
    let (x, y, size) = foot_of(target);
    let tiles =
        uu::tiles_around(&mut Game, unit, target, x as i32, y as i32, size as i32, range, corners, virtual_call);
    n.t(&tiles);
    tiles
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
    let n = Note::begin(7);
    n.t(tiles).u(unit).u(container).b(ignore_blocked_line);
    let mut p = *io;
    let found = uu::pick_tile_near(&mut Game, tiles, unit, container, ignore_blocked_line, &mut p);
    io[0] = p[0];
    io[1] = p[1];
    n.b(found).p(*io);
    found
}

/// Safe `EEFindPlacement` (10) over Rust values.
pub(crate) fn find_placement_of(p: &crate::units::uc_produce::FindPlacement, m: &mut [[f32; 4]; 4]) -> bool {
    let n = Note::begin(10);
    n.p(p.point).u(p.unit).c(p.class).i(p.x.into()).i(p.y.into()).i(p.size.into()).i(p.rings.into());
    n.i(i64::from(p.flags[0])).i(i64::from(p.flags[1])).i(i64::from(p.flags[2])).i(i64::from(p.flags[3])).u(p.target);
    let mut t = GeTransformation { m: *m };
    let found = uu::find_placement(
        &mut Game, p.point, p.unit, p.class, p.x, p.y, p.size, p.rings, p.flags[0], p.flags[1], p.flags[2], p.flags[3],
        &mut t, p.target,
    );
    *m = t.m;
    n.b(found).m(&t.m);
    found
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
pub fn ee_units_uu_turn_away(direction: i32, spread: i32) -> i32 {
    let n = Note::begin(32);
    n.i(direction.into()).i(spread.into());
    let r = uu::turn_away(&mut Game, direction, spread);
    n.i(r.into());
    r
}

/// `EEJitterHeading` (48).
pub fn ee_units_uu_jitter_heading(angle: f32, min: f32, max: f32) -> f32 {
    let n = Note::begin(48);
    n.f(angle).f(min).f(max);
    let r = uu::jitter(&mut Game, angle, min, max);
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
pub(crate) fn can_place_unit_on_tile(req: PlaceTileCheck) -> (bool, Option<bool>) {
    let n = Note::begin(49);
    n.pl(req.player)
        .u(req.unit)
        .i(req.unit_type.into())
        .i(req.tile[0].into())
        .i(req.tile[1].into())
        .i(u8::from(req.skip_player_checks).into());
    n.i(i64::from(req.ignore_owner));
    let mut f = None;
    let ok = uu_place::can_place_unit_on_tile(
        &mut Game,
        req.player,
        req.unit,
        req.unit_type,
        req.tile[0],
        req.tile[1],
        req.skip_player_checks,
        req.ignore_owner,
        &mut f,
    );
    n.b(ok);
    (ok, f)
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

/// `EEBlockTakes` (12): [`ee_units_uu_block_takes`] for the unit's player (none for no unit).
pub fn ee_units_uu_unit_block_takes(
    unit: u64,
    unit_type: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    ignore_owner: i32,
) -> u8 {
    let n = Note::begin(12);
    n.u(unit).i(unit_type.into()).i(x.into()).i(y.into()).i(width.into()).i(height.into()).i(ignore_owner.into());
    let player = with_unit(unit, |u| u.player().map_or(0, |p| p.handle()));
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
pub fn dock_ship_placement(
    point: [f32; 3],
    unit_class: u64,
    unit: u64,
    face_point: bool,
    facing_only: bool,
    m: &mut [[f32; 4]; 4],
) -> bool {
    let n = Note::begin(9);
    n.p(point).c(unit_class).u(unit).i(i64::from(face_point)).i(i64::from(facing_only));
    let mut t = GeTransformation { m: *m };
    let found = uu_place::dock_ship_placement(&mut Game, point, unit_class, unit, face_point, facing_only, &mut t);
    *m = t.m;
    if n.on() {
        let yaw: f32 = with_unit(unit, |u| u.complex_unit().map_or(0.0, |c| c.complex_fields().mLaunchYaw));
        n.b(found).m(&t.m).f(yaw);
    }
    found
}

/// `EEFindOpenSpot` (0), `EEFindResourceSpot` (1, 27), `EEFindNextFreeTile` (2, 28), `EEGetWallSpot` (3, 29): `io`
/// (the location) gets the spot.
pub fn spot(which: i32, unit: u64, target: u64, io: &mut [f32; 3]) -> bool {
    if which == 0 {
        return uu_spots::find_open_spot(&mut Game, unit, target, io);
    }
    let n = Note::begin(26 + which as u32);
    n.u(unit).u(target);
    let found = match which {
        1 => uu_spots::find_resource_spot(&mut Game, unit, target, io),
        2 => uu_spots::find_next_free_tile(&mut Game, unit, target, io),
        _ => uu_spots::wall_spot(&mut Game, unit, target, io),
    };
    n.b(found).p(*io);
    found
}

/// `EEGetAttackPart`.
pub fn ee_units_uu_attack_part(unit: u64, target: u64) -> u64 {
    uu_spots::attack_part(&mut Game, unit, target)
}

// ---- round 2 (uu_world.rs) ----

/// `EEGetSeabedDepth` (`which` 0, 51) and `EEAdjustDiveDepth` (1, 52): the point's new height.
pub fn seabed(which: i32, unit: u64, at: [f32; 3]) -> f32 {
    let n = Note::begin(if which == 0 { 51 } else { 52 });
    n.u(unit).p(at);
    let z = if which == 0 {
        uu_world::seabed_depth(&mut Game, unit, at)
    } else {
        uu_world::adjust_dive_depth(&mut Game, unit, at)
    };
    n.p([at[0], at[1], z]);
    z
}

/// `EEGetUnitRadius` (`which` 0, 55: two complex units) and `EEGetAngleFromNorth` (1, 56: `from` and `to`).
pub fn ee_units_uu_angle(which: i32, unit: u64, other: u64, from: [f32; 3], to: [f32; 3]) -> f32 {
    let n = Note::begin(if which == 0 { 55 } else { 56 });
    let r = if which == 0 {
        n.u(unit).u(other);
        uu_world::unit_radius(&mut Game, unit, other)
    } else {
        n.p(from).p(to);
        uu_world::angle_from_north(from, to)
    };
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
pub fn ee_units_uu_footprint_visible(unit: u64, player: u64) -> u8 {
    let n = Note::begin(62);
    n.u(unit).pl(player);
    let r = uu_world::footprint_visible(&mut Game, unit, player);
    n.b(r);
    u8::from(r)
}

/// `EEGetEscapePoint` (18) (`io` left alone without attackers).
pub fn escape_point(unit: u64, io: &mut [f32; 2]) -> bool {
    let n = Note::begin(18);
    n.u(unit);
    let r = uu_world::escape_point(&mut Game, unit, io);
    n.b(r).f(io[0]).f(io[1]);
    r
}

/// `EEAddToFootprintTiles` (`which` 0, 66), `EERemoveFromFootprintTiles` (1, 67), `EEAddBuildingRegion` (2, 69),
/// `EERemoveBuildingRegion` (3, 70).
pub fn ee_units_uu_footprint(which: i32, unit: u64) {
    let n = Note::begin([66, 67, 69, 70][which.clamp(0, 3) as usize]);
    n.u(unit);
    let foot = if which != 3 && n.on() { Some(foot_of(unit)) } else { None };
    match which {
        0 | 1 => uu_world::footprint_link(&mut Game, unit, which == 0),
        _ => uu_world::building_region(&mut Game, unit, which == 2),
    }
    if let Some((x, y, size)) = foot {
        n.foot(x, y, size);
    }
}

/// `EEStepAsideFromSite` (71).
pub fn ee_units_uu_step_aside(unit: u64, class: u64, player: u64, x: i32, y: i32, force: u8) {
    let n = Note::begin(71);
    n.u(unit).c(class).pl(player).i(x.into()).i(y.into()).i(force.into());
    uu_world::step_aside_from_site(&mut Game, unit, class, player, [x, y], force != 0);
}

/// `EEBuildWall` (73).
///
/// # Safety
/// `group` is a live active group; `pieces` a live unit vector.
pub fn ee_units_uu_build_wall(group: u64, pieces: *const c_void) {
    let n = Note::begin(73);
    let pieces = units_of_handle(pieces as usize as u64);
    if n.on() {
        n.i(Game.group_len(group).into()).us(&pieces);
    }
    uu_world::build_wall(&mut Game, group, &pieces);
}

/// `EEPlanWall` (74) (the new pieces appended to `out`).
///
/// # Safety
/// `class` and `player` are live; `out` a live unit vector.
/// `EEPlanWall` (74) into a Rust `Vec<u64>`.
#[allow(clippy::too_many_arguments)]
pub fn plan_wall(
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    class: u64,
    player: u64,
    foundation: bool,
    skip_player_checks: bool,
    pieces: &mut Vec<u64>,
) {
    let n = Note::begin(74);
    n.f(start_x).f(start_y).f(end_x).f(end_y).c(class).pl(player).i(i64::from(foundation));
    n.i(i64::from(skip_player_checks)).us(pieces);
    uu_world::plan_wall(
        &mut Game,
        [start_x, start_y],
        [end_x, end_y],
        class,
        player,
        foundation,
        skip_player_checks,
        pieces,
    );
    n.us(pieces);
}

/// `EEPlanWall` (74) over a C++ unit vector handle.
pub(crate) fn plan_wall_handle(
    start: [f32; 2],
    end: [f32; 2],
    objs: [u64; 3],
    foundation: bool,
    skip_player_checks: bool,
) {
    let [class, player, out] = objs;
    with_cpp_units(out, |pieces| {
        plan_wall(start[0], start[1], end[0], end[1], class, player, foundation, skip_player_checks, pieces);
    });
}

/// `EEShapeWall` (76) (its raised corners unused but noted).
pub fn ee_units_uu_shape_wall(complex: u64, corner: i32, raised_corners: i32) {
    let n = Note::begin(76);
    n.u(complex).i(corner.into()).i(raised_corners.into());
    uu_world::shape_wall(&mut Game, complex, corner);
    if n.on() {
        n.m(&with_unit(complex, |u| u.transform()));
    }
}

/// `EEIsTileTopAbove` (77) (`wall`: the wall found, 0 for none).
pub fn tile_top_above(x: i32, y: i32, height: f32, bare: bool) -> (bool, u64) {
    let n = Note::begin(77);
    n.i(x.into()).i(y.into()).f(height).i(i64::from(bare));
    let (above, found) = uu_world::tile_top_above(&mut Game, x, y, height, bare);
    n.u(found).b(above);
    (above, found)
}

/// `EEIsLineBlocked` (78) (`wall` Some when a tile was asked, `last`: the last free tile).
pub fn line_blocked(x1: i32, y1: i32, x2: i32, y2: i32) -> (bool, Option<u64>, [i32; 2]) {
    let n = Note::begin(78);
    n.i(x1.into()).i(y1.into()).i(x2.into()).i(y2.into());
    let (blocked, found, last_x, last_y) = uu_world::line_blocked(&mut Game, x1, y1, x2, y2);
    n.b(blocked).i(last_x.into()).i(last_y.into());
    (blocked, found, [last_x, last_y])
}

/// `EEGetPathLengthTo` (80) (`tile` in and out).
pub fn path_length_to(unit: u64, tile: &mut [i32; 2], limit: u32, walls: bool) -> f32 {
    let n = Note::begin(80);
    n.u(unit).i(tile[0].into()).i(tile[1].into()).i(limit.into()).i(i64::from(walls));
    let r = uu_world::path_length_to(&mut Game, unit, tile, limit, walls);
    n.f(r).i(tile[0].into()).i(tile[1].into());
    r
}

/// `EEComputeSoundParameters` whole: returns `[volume, pan, pitch]`.
pub(crate) fn compute_sound(volume: f32, at: [f32; 3]) -> [f32; 3] {
    let view =
        uu_world::sound_view(|w, l, o| (crate::host::game().ee_units_uu_host_sound_view)(w, Some(l), Some(o)), at);
    let _n = Note::begin(82);
    uu_world::sound_parameters(&view, volume, at)
}

/// `EEComputeSoundParameters` whole: the camera's view of `location` (the reads, before the note), then the
/// note (82) and the arithmetic; returns `[volume, pan, pitch]`.
pub fn ee_units_uu_compute_sound(volume: f32, location: [f32; 3]) -> [f32; 3] {
    compute_sound(volume, location)
}

/// `EEGetDopplerPitch` (83)'s factor (`pitch` written unless silent or still).
pub fn doppler_pitch(
    unit: u64,
    volume: f32,
    velocity: f32,
    location: &[[f32; 4]; 4],
    camera: [f32; 3],
    pitch: &mut f32,
) {
    let n = Note::begin(83);
    n.u(unit).f(volume).f(*pitch);
    if let Some(p) = uu_world::doppler_pitch(volume, velocity, &GeTransformation { m: *location }, camera) {
        *pitch = p;
    }
    n.f(*pitch);
}

/// `EEGetDopplerPitch`'s factor without its note: the air animal's and the landable's sound parameters (their own
/// bodies in the original, never noted; round 8 made them call the shared Doppler pitch).
pub fn doppler_pitch_unnoted(volume: f32, velocity: f32, location: &[[f32; 4]; 4], camera: [f32; 3], pitch: &mut f32) {
    if let Some(p) = uu_world::doppler_pitch(volume, velocity, &GeTransformation { m: *location }, camera) {
        *pitch = p;
    }
}

/// `EEEditorCanPlace` (72).
pub fn editor_can_place(player: u64, unit_type: i32, at: [f32; 3], x: i32, y: i32) -> bool {
    let n = Note::begin(72);
    n.pl(player).i(unit_type.into()).p(at).i(x.into()).i(y.into());
    let r = uu_world::editor_can_place(&mut Game, player, unit_type, at, x, y);
    n.b(r);
    r
}

/// `EEDepositLoad` (84).
pub fn ee_units_uu_deposit_load(unit: u64, container: u64) {
    let n = Note::begin(84);
    if n.on() {
        let (amount, kind) = with_unit(unit, |u| (u.resource_amount(), u.resource_type() as i64));
        n.u(unit).u(container).i(amount).i(kind);
    }
    uu_world::deposit_load(&mut Game, unit, container);
}

// ---- round 3: the plain reads (uu_reads.rs) over the world views

/// A class's `IsLandBuilding()` (the dispatch table's bodies 1 and 3, EEUnitClassKinds.cpp).
fn land_building(category: u64) -> bool {
    use crate::units::cls_dispatch::{EE_UNITS_BODY_IS_LAND_BUILDING, EE_UNIT_CLASS_BODIES};
    category < 256 && matches!(EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_IS_LAND_BUILDING][category as usize], 1 | 3)
}

/// `EEIsUnitMovable`.
pub fn ee_units_uu_is_unit_movable(unit: u64) -> u8 {
    u8::from(with_unit(unit, |u| {
        let class = u.class().expect("a unit has a class");
        let speed: f32 = class.unit_class().fields.mMaxVelocity;
        uu_reads::is_unit_movable(u.hit_points(), class.category(), speed)
    }))
}

/// `EEGetResourceIndex`.
pub fn ee_units_uu_resource_index(unit: u64) -> i32 {
    with_unit(unit, |u| {
        let land = u.class().is_some_and(|c| land_building(c.category()));
        uu_reads::resource_index(u.resource_type(), u.has_tile_node(), land)
    })
}

/// `EEGetDistanceSquared`: the squared ground distance between two complex units.
pub fn ee_units_uu_distance_squared(unit: u64, other: u64) -> f32 {
    let a = with_unit(unit, |u| u.location());
    let b = with_unit(other, |u| u.location());
    Ge2DPoint { x: a[0], y: a[1] }.distance_to_squared(Ge2DPoint { x: b[0], y: b[1] })
}

/// `EEIsCloakedEnemyOf`.
pub fn ee_units_uu_cloaked_enemy(unit: u64, player: u64) -> u8 {
    crate::units::uu_host::player_read(player, |p| {
        u8::from(with_unit(unit, |u| {
            let on_map = u.has_tile_node();
            let (cloakable, cloaked) = u.complex_unit().map_or((false, false), |c| (c.cloakable(), c.cloaked()));
            let Some(owner) = u.player() else { return false };
            let same = owner.handle() == p.handle();
            uu_reads::is_cloaked_enemy(on_map, cloakable, cloaked, same, !same && owner.enemy(p.id() as usize) != 0)
        }))
    })
}

/// `EEGetLeadUnitID`: the id of the player's viewed unit, else its selected group's first unit, else -1.
pub fn ee_units_uu_lead_unit_id(player: u64) -> i64 {
    if player == 0 {
        return -1;
    }
    crate::units::uu_host::player_read(player, |p| {
        let first = p.selected_group().filter(|g| !g.is_empty()).map(|g| with_unit(g.unit_handle(0), |u| u.id()));
        let viewed = p.selected_viewed_unit_handle();
        uu_reads::lead_unit_id(first, (viewed != 0).then(|| with_unit(viewed, |u| u.id()))).map_or(-1, i64::from)
    })
}

/// `EEGetAimPoint` (63).
pub fn aim_point(unit: u64, target: [f32; 3]) -> [f32; 3] {
    let n = Note::begin(63);
    n.u(unit).p(target);
    let (position, range) = with_unit(unit, |u| (u.location(), u.stats().map_or(0.0, |s| s.range())));
    let p = uu_reads::aim_point(position, target, range);
    n.p(p);
    p
}

/// A unit's tile, id and class tile size (the collector's reads).
fn collector_unit(unit: u64) -> ([i32; 2], u32, i32) {
    let (x, y, size) = foot_of(unit);
    ([x as i32, y as i32], with_unit(unit, |u| u.id()), size as i32)
}

/// The units of the world map's unit regions under `rect` that `keep` holds for (the collector, unique).
pub fn collect_units(rect: uu_reads::TileRect, keep: impl FnMut(u64) -> bool, out: &mut Vec<u64>) -> i32 {
    crate::units::uu_host::with_regions(|regions| {
        uu_reads::units_in_rectangle(regions, rect, collector_unit, keep, out)
    })
    .unwrap_or(out.len() as i32)
}

/// `EEGetUnitsNear` (the units within `radius` of `center`).
pub fn units_near(center: [f32; 3], radius: f32) -> Vec<u64> {
    let mut out = Vec::new();
    collect_units(
        uu_reads::near_rect(center, radius),
        |u| uu_reads::in_circle(with_unit(u, |v| v.location()), center, radius),
        &mut out,
    );
    out
}

/// `EEGetUnitsInRadius`: the units around (x, y).
pub fn units_in_radius(x: f32, y: f32, radius: f32) -> Vec<u64> {
    let mut units = Vec::new();
    if let Some(rect) = uu_reads::radius_rect([x, y], radius) {
        collect_units(rect, |_| true, &mut units);
    }
    units
}

/// `EEUUGetIsUnitClassTargetable` (`can_target` 0) and `EECanTargetClass` (1): `attacker` may be 0, a null class is
/// never targetable.
pub fn ee_units_uu_targetable(attacker: u64, class: u64, can_target: u8) -> u8 {
    crate::units::uu_host::class_read(class, |c| {
        let flare: bool = c.unit_class().fields.mIsFlare;
        let mut i = crate::combat::leaves::EeCombatTargetableIn {
            attacker: i32::from(attacker != 0),
            category: c.category() as i32,
            unit_type: c.unit_type() as u32,
            family: c.family() as u32,
            can_be_attacked: i32::from(!flare),
            ..Default::default()
        };
        if attacker != 0 {
            with_unit(attacker, |a| {
                let ac = a.class().expect("an attacker has a class");
                let ammo: i32 = ac.unit_class().fields.mAmmoType;
                i.ammo_type = ammo;
                i.land_building = i32::from(land_building(ac.category()));
                i.computer = i32::from(a.player().is_some_and(|p| p.has_computer_player()));
            });
        }
        u8::from(if can_target != 0 {
            crate::combat::leaves::can_target_class(&i)
        } else {
            crate::combat::leaves::targetable(&i)
        })
    })
}
