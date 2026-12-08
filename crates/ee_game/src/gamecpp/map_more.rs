//! The game map's remaining bodies in Rust (game core lane, round 11; was EEMap.cpp): the two constructors' bodies,
//! the terrain edits with their MAPC scopes (TEST ONLY), the sights with their TSGT scopes and MAPS records (TEST
//! ONLY), the cliff terrain's switch, the picks through a screen point, Load and Save over ee_units map_save.rs and
//! the save's C++ operations (`EEMapSaveOperation`, which RTSMap's Load and Save use too). Each C++ call or member is
//! a case of EEMap.cpp's `EECore11OpA3` ([`super::EeGameCpp`]'s round 11 lane A section); the methods forward here.
//!
//! Simulation code: the map's edits, sights and saves run in EE-SIM (the oracle, the captures' MAPC, MAPS, TSGT); the
//! picks only in a game with a window.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::fs::field_io::CppFileIo;
use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint};
use ee_sim::terrain::raise::{
    raise_terrain, terrain_location_on_line, terrain_raised_corners, terrain_tile_flat, terrain_tile_on_line, MapTiles,
};
use ee_sim::units::map_save::{
    ee_units_map_load, ee_units_map_save, EE_UNITS_MAP_SAVE_CLIFF_VALID, EE_UNITS_MAP_SAVE_CREATE,
    EE_UNITS_MAP_SAVE_FINISH, EE_UNITS_MAP_SAVE_FIRST_CLIFF, EE_UNITS_MAP_SAVE_LOAD_TILE, EE_UNITS_MAP_SAVE_MESH_LOAD,
    EE_UNITS_MAP_SAVE_MESH_SAVE, EE_UNITS_MAP_SAVE_PICK_DEFAULT, EE_UNITS_MAP_SAVE_SET_DEFAULT,
    EE_UNITS_MAP_SAVE_SET_TYPE, EE_UNITS_MAP_SAVE_SPACE, EE_UNITS_MAP_SAVE_TERRAIN_LOAD,
    EE_UNITS_MAP_SAVE_TERRAIN_TYPE, EE_UNITS_MAP_SAVE_TILE_SAVE, EE_UNITS_MAP_SAVE_VALID,
};
use ee_sim::units::player_save::EeUnitsPlayerSaveIo;

use super::rast::{mesh_of, terrain_of, terrain_of_mut};
use ee_sim::world::map_fields::{EeUnitsMapFields, EeUnitsRtsMapFields};

use crate::sight_capture::{ee_app_sight_enter, ee_app_sight_leave, EE_APP_SIGHT_CIRCLE};

use super::map::{
    ee_gamecpp_map_edit, ee_gamecpp_map_pick_default, ee_gamecpp_map_save_terrain_type, ee_gamecpp_map_screen_line,
    ee_gamecpp_map_sight, ee_gamecpp_map_sight_record, map_create_map, map_initialize, map_save_finish,
    map_save_set_default, map_save_tile, map_set_terrain_type,
};
use super::{ptr, P};

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use ee_sim::units::save_prim::game::ee_units_save_primitive;
}

/// The MAPC kinds (tools/sim_capture.py reads them as numbers).
const MX_MAPC_UPDATE_CLIFFS: u32 = 1;
const MX_MAPC_REMOVE_FLAT_CLIFFS: u32 = 2;
const MX_MAPC_PAINT_TERRAIN: u32 = 3;
const MX_MAPC_PAINT_TERRAIN_RECT: u32 = 4;
const MX_MAPC_UPDATE_WATER: u32 = 6;
const MX_MAPC_CREATE_MAP: u32 = 7;
const MX_MAPC_SET_CLIFF_TEXTURE: u32 = 8;
/// ee/EESightCapture.h's map kinds (static_assert'd in EEMap.cpp).
const MX_SIGHT_MAP_ADD: u32 = 8;
const MX_SIGHT_MAP_REMOVE: u32 = 9;
/// ee_app_map_edit's entries.
const MX_EDIT_WATER: u32 = 0;
const MX_EDIT_CLIFFS: u32 = 2;
const MX_EDIT_FLAT_CLIFFS: u32 = 3;
const MX_EDIT_PAINT: u32 = 4;
const MX_EDIT_PAINT_RECT: u32 = 5;

fn rts<'a>(m: P) -> &'a mut EeUnitsRtsMapFields {
    super::map::rts(m)
}

fn fields<'a>(m: P) -> &'a mut EeUnitsMapFields {
    super::map::fields(m)
}

// ---- the MAPC scope (was ee/EEAppCapture.h's EEAppMapScope: Enter at its start, Leave at its end)

enum MapMoreCmd<'a> {
    CaptureLeave(bool, P, Option<&'a ee_sim::terrain::TerrainField>, u32, &'a [i32; 6], &'a [i32; 4]),
    MeshNew(*mut c_void),
    MeshDestroy(*mut ee_render::ge::tmobj::EeGeTerrainMesh),
    #[cfg(not(test))]
    RtsMapConstruct(*mut c_void, f32),
    #[cfg(not(test))]
    RtsMapDestruct(*mut c_void),
    MapRef(P, &'a mut *const ee_sim::world::Map),
    CaptureSight(u32, u32, f32, f32, f32, bool, &'a ee_sim::terrain::TerrainField),
}

fn exec_mm(cmd: MapMoreCmd<'_>) -> *mut ee_render::ge::tmobj::EeGeTerrainMesh {
    // SAFETY: live map/terrain-mesh/capture objects owned by world or caller
    unsafe {
        match cmd {
            MapMoreCmd::CaptureLeave(outer, m, terrain, kind, args, rect) => {
                crate::app::map_capture::ee_app_capture_map_leave(
                    outer,
                    m as u64,
                    terrain,
                    kind,
                    args.as_ptr(),
                    rect.as_ptr(),
                );
                std::ptr::null_mut()
            }
            MapMoreCmd::MeshNew(mesh) => ee_render::ge::game_hosts::ee_ge_tm_game_new(mesh),
            MapMoreCmd::MeshDestroy(rust) => {
                ee_render::ge::tmobj::EeGeTerrainMesh::destroy(rust);
                std::ptr::null_mut()
            }
            #[cfg(not(test))]
            MapMoreCmd::RtsMapConstruct(map, slope) => {
                crate::rts::map::ee_rts_map_construct(map, slope);
                std::ptr::null_mut()
            }
            #[cfg(not(test))]
            MapMoreCmd::RtsMapDestruct(map) => {
                crate::rts::map::ee_rts_map_destruct(map);
                std::ptr::null_mut()
            }
            MapMoreCmd::MapRef(m, out) => {
                *out = core::ptr::from_ref(crate::rts::map::map_ref(m));
                std::ptr::null_mut()
            }
            MapMoreCmd::CaptureSight(op, id, x, y, r, shared, terrain) => {
                crate::app::map_capture::ee_app_capture_sight(op, id, x, y, r, shared, terrain);
                std::ptr::null_mut()
            }
        }
    }
}

/// An edit between its scope's hooks: the kind, its six arguments and the tile rectangle the hash reads.
fn scoped(m: P, kind: u32, args: [i32; 6], rect: [i32; 4], edit: impl FnOnce()) {
    let outer = crate::app::map_capture::ee_app_capture_map_enter();
    edit();
    let terrain = (m != 0).then(|| terrain_of(m));
    exec_mm(MapMoreCmd::CaptureLeave(outer, m, terrain, kind, &args, &rect));
}

fn edit(m: P, what: u32, a: [i32; 6]) {
    ee_gamecpp_map_edit(m as *mut c_void, what, a[0], a[1], a[2], a[3], a[4], a[5]);
}

/// EEMap::UpdateWater: the four tiles around a vertex re-typed, the vertex's colour set.
pub fn ee_gamecpp_mx_update_water(map: *mut c_void, x: i32, y: i32) {
    let m = map as P;
    let a = [x, y, 0, 0, 0, 0];
    scoped(m, MX_MAPC_UPDATE_WATER, a, [x - 1, x, y - 1, y], || edit(m, MX_EDIT_WATER, a));
}

/// EEMap::CreateMap: a new map of the size on the base terrain.
pub fn ee_gamecpp_mx_create_map(map: *mut c_void, width: i32, height: i32, players: u32) {
    let m = map as P;
    scoped(m, MX_MAPC_CREATE_MAP, [width, height, players as i32, 0, 0, 0], [1, 0, 0, 0], || {
        map_create_map(map as P, width, height, players)
    });
}

/// EEMap::PaintTerrainRect: a rectangle painted, its vertices recoloured.
pub fn ee_gamecpp_mx_paint_rect(
    map: *mut c_void,
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    terrain: i32,
    cliff: i32,
) {
    let m = map as P;
    let a = [left, right, top, bottom, terrain, cliff];
    scoped(m, MX_MAPC_PAINT_TERRAIN_RECT, a, [left, right, bottom, top], || edit(m, MX_EDIT_PAINT_RECT, a));
}

/// EEMap::PaintTerrain: a tile's terrain and the textures of it and its lower-left neighbours.
pub fn ee_gamecpp_mx_paint(map: *mut c_void, x: i32, y: i32, terrain: i32) {
    let m = map as P;
    let a = [x, y, terrain, 0, 0, 0];
    scoped(m, MX_MAPC_PAINT_TERRAIN, a, [x - 1, x, y - 1, y], || edit(m, MX_EDIT_PAINT, a));
}

/// EEMap::UpdateCliffs: the steep tiles of a rectangle made cliffs.
pub fn ee_gamecpp_mx_update_cliffs(map: *mut c_void, left: i32, right: i32, bottom: i32, top: i32) {
    let m = map as P;
    let a = [left, right, bottom, top, 0, 0];
    scoped(m, MX_MAPC_UPDATE_CLIFFS, a, [left - 1, right, bottom - 1, top], || edit(m, MX_EDIT_CLIFFS, a));
}

/// EEMap::RemoveFlatCliffs: the cliffs of a rectangle no longer steep back on the base terrain.
pub fn ee_gamecpp_mx_remove_flat_cliffs(map: *mut c_void, left: u32, right: u32, bottom: u32, top: u32) {
    let m = map as P;
    let (l, r, b, t) = (left as i32, right as i32, bottom as i32, top as i32);
    let a = [l, r, b, t, 0, 0];
    scoped(m, MX_MAPC_REMOVE_FLAT_CLIFFS, a, [l - 1, r, b - 1, t], || edit(m, MX_EDIT_FLAT_CLIFFS, a));
}

/// Whether a cliff terrain index names a cliff table (`GetNumCliffTerrains`, `sCliffTable`).
fn cliff_valid(index: u32) -> bool {
    index < super::db_media::cliff_count() && super::db_media::cliff_fields(index).is_some()
}

/// A cliff terrain to switch to: a bad one (a random map script without CliffTexture passes -1) is the first.
fn cliff_or_first(cliff: i32, valid: impl FnOnce(u32) -> bool, first: impl FnOnce() -> i32) -> i32 {
    if cliff < 0 || !valid(cliff as u32) {
        first()
    } else {
        cliff
    }
}

/// EEMap::SetCliffTexture: another cliff terrain, the cliffs re-detected over the whole map. Fixed: the original
/// indexed the cliff table at [-1] for a script without CliffTexture; as Load does with a bad saved index, it takes
/// the first cliff terrain.
pub fn ee_gamecpp_mx_set_cliff_texture(map: *mut c_void, cliff: i32) {
    let m = map as P;
    let cliff = cliff_or_first(cliff, cliff_valid, super::db_media::first_cliff_terrain);
    scoped(m, MX_MAPC_SET_CLIFF_TEXTURE, [cliff, 0, 0, 0, 0, 0], [1, 0, 0, 0], || {
        fields(m).mU19565C = cliff as u32;
        let size = rts(m).mSize;
        ee_gamecpp_mx_update_cliffs(map, 0, size, 0, size);
    });
}

/// EEMap::EEMap(): an empty map on the default terrain.
pub fn ee_gamecpp_mx_construct_empty(map: *mut c_void) {
    fields(map as P).mU195650 = super::db_media::default_terrain() as i32 as u32;
    map_initialize(map as P);
}

/// EEMap::EEMap(width, height, players, terrain): a new map filled with the terrain, on the first cliff terrain.
pub fn ee_gamecpp_mx_construct(map: *mut c_void, width: i32, height: i32, players: u32, terrain: i32) {
    let m = map as P;
    map_initialize(map as P);
    fields(m).mU195650 = terrain as u32;
    ee_gamecpp_mx_create_map(map, width, height, players);
    fields(m).mU19565C = super::db_media::first_cliff_terrain() as u32;
}

/// `GETerrainMesh` layout (`lle/GETerrainMesh.h`: single `URust<EeGeTerrainMesh>`).
#[repr(C)]
struct GeTerrainMeshObj {
    rust: *mut ee_render::ge::tmobj::EeGeTerrainMesh,
}

fn terrain_mesh_new() -> *mut c_void {
    let mesh = Box::into_raw(Box::new(GeTerrainMeshObj { rust: core::ptr::null_mut() }));
    super::records::ref_mut(mesh).rust = exec_mm(MapMoreCmd::MeshNew(mesh.cast()));
    mesh.cast()
}

fn terrain_mesh_delete(mesh: *mut c_void) {
    if !mesh.is_null() {
        let m = super::take_boxed::<GeTerrainMeshObj>(mesh as P);
        exec_mm(MapMoreCmd::MeshDestroy(m.rust));
    }
}

fn install_new_map() -> P {
    crate::sim_world::with_world_mut(|w| w.install_map(Box::new(ee_sim::world::Map::new(0.40824828f32)))) as usize
}

fn alloc_map_base() -> *mut c_void {
    let map = install_new_map() as *mut c_void;
    #[cfg(not(test))]
    exec_mm(MapMoreCmd::RtsMapConstruct(map, 0.40824828f32));
    crate::rts::map::map_mut(map as usize).set_terrain_mesh_handle(terrain_mesh_new() as usize);
    crate::rts::map::map_mut(map as usize).terrain = ee_sim::terrain::TerrainField::new();
    map
}

/// Allocates and constructs an empty `Map` owned by `ee_sim::World`.
pub fn map_new_empty() -> *mut c_void {
    let map = alloc_map_base();
    ee_gamecpp_mx_construct_empty(map);
    map
}

/// Allocates and constructs a `Map(width, height, players, terrain)` owned by `ee_sim::World`.
pub fn map_new(width: i32, height: i32, players: u32, terrain: i32) -> *mut c_void {
    let map = alloc_map_base();
    ee_gamecpp_mx_construct(map, width, height, players, terrain);
    map
}

/// Destroys and frees the `Map` owned by `ee_sim::World`.
///
/// # Safety
/// `map` is NULL or came from `map_new`/`map_new_empty` and is not used after.
pub fn map_delete(map: *mut c_void) {
    if map.is_null() {
        return;
    }
    super::map::map_destroy(map as P);
    #[cfg(not(test))]
    exec_mm(MapMoreCmd::RtsMapDestruct(map));
    let mesh = map_ref(map as usize).terrain_mesh_handle() as *mut c_void;
    terrain_mesh_delete(mesh);
    // the map itself, not whichever was installed last (a game state's and a world's live at once)
    let _ = crate::sim_world::with_world_mut(|w| w.remove_map(map as u64));
}

// ---- the sights (TSGT's EESightScope around the call, MAPS after it)

/// EEMap::AddSight (`add`) / RemoveSight: a player's own or shared sight of the tiles within a radius.
pub fn ee_gamecpp_mx_sight(
    map: *mut c_void,
    player: *mut c_void,
    x: f32,
    y: f32,
    radius: f32,
    shared: bool,
    add: bool,
) {
    let outer = ee_app_sight_enter(); // TSGT (TEST ONLY)
    ee_gamecpp_map_sight(map, player, x, y, radius, shared, add);
    let world = super::map::world_map();
    if ee_sim::app::capture::ee_app_capture_active() && world != 0 {
        // MAPS (TEST ONLY): the world map's
        // SAFETY: a live player's record
        let id = if player.is_null() { 0xffff_ffff } else { super::records::pl_rts_mut(player as P).mPlayerID as u32 };
        exec_mm(MapMoreCmd::CaptureSight((!add) as u32, id, x, y, radius, shared, terrain_of(world)));
    }
    if ee_app_sight_leave(outer) {
        let kind = if add { MX_SIGHT_MAP_ADD } else { MX_SIGHT_MAP_REMOVE };
        let args = [x, y, 0.0, 0.0, radius];
        ee_gamecpp_map_sight_record(EE_APP_SIGHT_CIRCLE, kind, player as u64, 0, -1, -1, shared as u32, args.as_ptr());
    }
}

// ---- the terrain edits' and picks' host (ee_sim terrain/raise.rs; scenario/RTS 5: was EEMap.cpp's EEMapRaiseOps)

fn host_has_tile(map: *mut c_void, x: u32, y: u32) -> bool {
    !host_tile(map, x, y).is_null()
}

/// The tile's height, then each of its units back on the ground (`UpdateTiles` 0x1225fa; `PlaceUnitOnGround`).
fn host_settle_tile(map: *mut c_void, x: u32, y: u32, height: f32) {
    let tile = host_tile(map, x, y) as *mut ee_sim::world::Tile;
    if tile.is_null() {
        return;
    }
    let tile_ref = super::records::ref_mut(tile);
    tile_ref.set_height(height);
    let units: Vec<u64> = tile_ref.units().to_vec();
    for unit in units {
        super::map::ee_gamecpp_map_place_on_ground(core::ptr::with_exposed_provenance_mut::<c_void>(unit as usize));
    }
}

fn host_update_water(map: *mut c_void, x: i32, y: i32) {
    ee_gamecpp_mx_update_water(map, x, y);
}

/// `GetTile(x, y)` (NULL off the map).
fn host_tile(map: *mut c_void, x: u32, y: u32) -> *mut c_void {
    super::map::map_tile(map as P, x as i64, y as i64) as *mut c_void
}

/// The map's tiles and water for ee_sim's terrain raise.
struct RaiseTiles(*mut c_void);

impl MapTiles for RaiseTiles {
    fn has_tile(&self, x: u32, y: u32) -> bool {
        host_has_tile(self.0, x, y)
    }
    fn settle_tile(&mut self, x: u32, y: u32, height: f32) {
        host_settle_tile(self.0, x, y, height)
    }
    fn update_water(&mut self, x: i32, y: i32) {
        host_update_water(self.0, x, y)
    }
}

/// RTSMap::GetNumRaisedCorners: the tile's corners at least 0.4 above its lowest one (0 off the map).
pub fn ee_gamecpp_map_raised_corners(map: *mut c_void, x: u32, y: u32) -> i32 {
    terrain_raised_corners(terrain_of(map as P), |tx, ty| host_has_tile(map, tx, ty), x, y)
}

/// RTSMap::IsTileFlat: the tile's corner heights differ by at most 0.7 times the map's scale (false off the map).
pub fn ee_gamecpp_map_tile_flat(map: *mut c_void, x: u32, y: u32) -> bool {
    terrain_tile_flat(terrain_of(map as P), |tx, ty| host_has_tile(map, tx, ty), rts(map as P).mF1955F4, x, y)
}

/// RTSMap::GetTileOnLine: the tile where the line meets the terrain (or the water surface, if asked, first) and its
/// coordinates; NULL if nothing is hit.
pub fn ee_gamecpp_map_tile_on_line(
    map: *mut c_void,
    line: *const Ge3DLine,
    x: *mut i32,
    y: *mut i32,
    water: bool,
) -> *mut c_void {
    let (tile, at) = terrain_tile_on_line(
        terrain_of(map as P),
        |tx, ty| host_tile(map, tx as u32, ty as u32) as usize,
        super::records::ref_of(line),
        water,
    );
    if let Some((ax, ay)) = at {
        *super::records::ref_mut(x) = ax;
        *super::records::ref_mut(y) = ay;
    }
    core::ptr::with_exposed_provenance_mut(tile)
}

/// RTSMap::GetLocationOnLine: as [`ee_gamecpp_map_tile_on_line`], the hit point stored.
pub fn ee_gamecpp_map_location_on_line(
    map: *mut c_void,
    line: *const Ge3DLine,
    out: *mut Ge3DPoint,
    water: bool,
) -> *mut c_void {
    let (tile, at) = terrain_location_on_line(
        terrain_of(map as P),
        |tx, ty| host_tile(map, tx as u32, ty as u32) as usize,
        super::records::ref_of(line),
        water,
    );
    if let Some(p) = at {
        *super::records::ref_mut(out) = p;
    }
    core::ptr::with_exposed_provenance_mut(tile)
}

/// RTSMap::Raise: a rectangle raised or smoothed, its edges spread, its normals and shorelines recomputed; the changed
/// rectangle back through the in/out bounds.
#[allow(clippy::too_many_arguments)]
pub fn ee_gamecpp_map_raise(
    map: *mut c_void,
    left: *mut i32,
    right: *mut i32,
    top: *mut i32,
    bottom: *mut i32,
    height: f32,
    slope: f32,
    edge_height: f32,
    edge_slope: f32,
    raise: bool,
) {
    let fields = super::records::ref_mut(rts(map as P));
    let (l, r, t, b) = (
        super::records::ref_mut(left),
        super::records::ref_mut(right),
        super::records::ref_mut(top),
        super::records::ref_mut(bottom),
    );
    let mut bounds = [*l, *r, *t, *b];
    raise_terrain(
        &mut RaiseTiles(map),
        terrain_of_mut(map as P),
        fields,
        &mut bounds,
        height,
        slope,
        edge_height,
        edge_slope,
        raise,
    );
    (*l, *r, *t, *b) = (bounds[0], bounds[1], bounds[2], bounds[3]);
}

// ---- the picks through a screen point

fn screen_line(at: *const Ge2DPoint) -> Ge3DLine {
    let mut line = Ge3DLine::default();
    ee_gamecpp_map_screen_line(at, &mut line);
    line
}

/// EEMap::PickScreenTile: the tile the ray through a screen point hits (optionally at the water surface).
pub fn ee_gamecpp_mx_pick_tile(
    map: *mut c_void,
    at: *const Ge2DPoint,
    x: *mut i32,
    y: *mut i32,
    water: bool,
) -> *mut c_void {
    let line = screen_line(at);
    ee_gamecpp_map_tile_on_line(map, &line, x, y, water)
}

/// EEMap::GetLocationAt: the tile and the point the ray through a screen point hits.
pub fn ee_gamecpp_mx_location_at(
    map: *mut c_void,
    at: *const Ge2DPoint,
    out: *mut Ge3DPoint,
    water: bool,
) -> *mut c_void {
    let line = screen_line(at);
    ee_gamecpp_map_location_on_line(map, &line, out, water)
}

// ---- Load and Save (ee_units map_save.rs over the records and the operations below)

/// ee/EEMap.h's `EEMapSaveContext` (the map; the default and the last terrain tables).
#[repr(C)]
pub struct EeGamecppMxSaveContext {
    map: P,
    file: P,
    major: u32,
    minor: u32,
    default: P,
    terrain: P,
}

fn context(map: P, file: P, major: u32, minor: u32) -> EeGamecppMxSaveContext {
    EeGamecppMxSaveContext { map, file, major, minor, default: 0, terrain: 0 }
}

/// EEMap::Load: the map, its base terrain, characteristics and cliff terrain.
pub fn ee_gamecpp_mx_load(map: *mut c_void, file: *mut c_void, major: u32, minor: u32) -> i32 {
    let m = map as P;
    let mut c = context(m, file as P, major, minor);
    // SAFETY: the context and the map's records for the call
    {
        ee_units_map_load(
            ptr(&mut c) as usize as *mut c_void,
            ee_gamecpp_mx_save_op,
            rts(m),
            fields(m),
            major as u32,
            minor as u32,
        ) as i32
    }
}

/// EEMap::Save: the map, its base terrain, characteristics and cliff terrain; the first error.
pub fn ee_gamecpp_mx_save(map: *mut c_void, file: *mut c_void, major: u32, minor: u32) -> i32 {
    let m = map as P;
    let mut c = context(m, file as P, major, minor);
    // SAFETY: as ee_gamecpp_mx_load
    ee_units_map_save(ptr(&mut c) as usize as *mut c_void, ee_gamecpp_mx_save_op, rts(m), fields(m)) as i32
}

/// `EEMapSaveOperation`: the C++ parts of the maps' Load and Save (the file's primitives, the tiles, the mesh and the
/// terrain tables); a tile's y in `index`, its x in `io.i`'s low 32 bits.
/// Safe wrapper around `crate::rts::map::map_ref` for live `Map` handles inside `gamecpp/`.
pub(crate) fn map_ref<'a>(m: P) -> &'a ee_sim::world::Map {
    let mut ptr = core::ptr::null();
    exec_mm(MapMoreCmd::MapRef(m, &mut ptr));
    super::records::ref_of(ptr)
}

pub fn ee_gamecpp_mx_save_op(
    ctx: ee_sim::units::player_save::SaveCtx,
    op: i32,
    index: u32,
    io: &mut EeUnitsPlayerSaveIo,
) -> i32 {
    let c = super::records::ref_mut(ctx.as_ptr::<EeGamecppMxSaveContext>());
    let map = c.map;
    let ee = map;
    let e = ee as *mut c_void;
    let file = c.file as *mut c_void;
    let x = io.i as u32 as i32;
    let y = index as i32;
    match op {
        EE_UNITS_MAP_SAVE_CREATE => {
            let r = rts(ee);
            let (w, hgt, n) = (r.mL195614, r.mL195610, r.mU19561C);
            super::map::rts_create(map, w, hgt, n, false);
            0
        }
        EE_UNITS_MAP_SAVE_LOAD_TILE => {
            let idx = if io.b != 0 {
                let tile = super::map::map_load_tile(e as P, c.major, c.minor, file as P, x, y) as u64;
                map_ref(map).array_index_of_handle(tile)
            } else {
                None
            };
            crate::rts::map::map_mut(map).set_grid_slot(x as usize, y as usize, idx);
            0
        }
        EE_UNITS_MAP_SAVE_MESH_LOAD => {
            let valid = super::records::ref_of(mesh_of(map)).valid_texture_sets();
            terrain_of_mut(map).load(&mut CppFileIo(ee_base::fs::CppFile(c.file as *mut c_void)), &valid)
        }
        EE_UNITS_MAP_SAVE_MESH_SAVE => {
            terrain_of(map).save(&mut CppFileIo(ee_base::fs::CppFile(c.file as *mut c_void)))
        }
        EE_UNITS_MAP_SAVE_TILE_SAVE => map_save_tile(e as P, file as P, x, y),
        EE_UNITS_MAP_SAVE_PICK_DEFAULT => ee_gamecpp_map_pick_default(e, &mut c.default, io.b),
        EE_UNITS_MAP_SAVE_VALID => {
            io.i = terrain_of(ee).is_valid_tile(x as u32, y as u32) as i64;
            0
        }
        EE_UNITS_MAP_SAVE_TERRAIN_TYPE => ee_gamecpp_map_save_terrain_type(e, &mut c.terrain, x, y, io),
        EE_UNITS_MAP_SAVE_SPACE => {
            io.i = terrain_of(ee).is_space_tile(x as u32, y as u32) as i64;
            0
        }
        EE_UNITS_MAP_SAVE_SET_TYPE => map_set_terrain_type(e as P, x, y, (io.i >> 32) as i32),
        EE_UNITS_MAP_SAVE_TERRAIN_LOAD => {
            let mesh = map_ref(ee).terrain_mesh_handle() as *mut c_void;
            super::db_media::ee_gamecpp_db_terrain_mesh(c.terrain as *mut c_void, mesh, true);
            0
        }
        EE_UNITS_MAP_SAVE_SET_DEFAULT => map_save_set_default(e as P, c.default, x, y),
        EE_UNITS_MAP_SAVE_CLIFF_VALID => {
            io.b = cliff_valid(io.i as u32) as u8;
            0
        }
        EE_UNITS_MAP_SAVE_FIRST_CLIFF => {
            io.i = super::db_media::first_cliff_terrain() as i64;
            0
        }
        EE_UNITS_MAP_SAVE_FINISH => map_save_finish(e as P),
        #[cfg(not(test))]
        _ => sys::ee_units_save_primitive(ee_sim::units::player_save::SaveCtx(c.file), op, io),
        #[cfg(test)]
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_cliff_terrain_is_the_first() {
        assert_eq!(cliff_or_first(-1, |_| panic!("not asked"), || 3), 3);
        assert_eq!(cliff_or_first(5, |_| false, || 3), 3);
        assert_eq!(cliff_or_first(5, |i| i == 5, || 3), 5);
    }

    #[test]
    fn the_save_context_is_the_cpp_one() {
        use std::mem::{offset_of, size_of};
        assert_eq!(offset_of!(EeGamecppMxSaveContext, major), 2 * size_of::<usize>());
        assert_eq!(offset_of!(EeGamecppMxSaveContext, default), 2 * size_of::<usize>() + 2 * size_of::<u32>());
        assert_eq!(size_of::<EeGamecppMxSaveContext>(), 4 * size_of::<usize>() + 2 * size_of::<u32>());
    }
}
