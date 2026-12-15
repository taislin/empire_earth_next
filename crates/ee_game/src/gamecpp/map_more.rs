//! The map's constructors, captured terrain edits, cliff switch, screen picks, load and save.
//! Nearby sight and its TSGT and MAPS captures live in ee_sim.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::fs::field_io::CppFileIo;
use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint};
use ee_sim::terrain::raise::{raise_terrain, terrain_location_on_line, terrain_tile_on_line, MapTiles};
use ee_sim::units::map_save::{ee_units_map_load, ee_units_map_save, MapIo};

use super::rast::{terrain_of, terrain_of_mut};
use ee_sim::world::map_fields::{EeUnitsMapFields, EeUnitsRtsMapFields};

use super::map::{
    ee_gamecpp_map_edit, ee_gamecpp_map_screen_line, map_create_map, map_initialize, map_save_finish,
    map_save_set_default, map_save_tile, map_set_terrain_type,
};
use super::P;

/// The MAPC kinds (tools/sim_capture.py reads them as numbers).
const MX_MAPC_UPDATE_CLIFFS: u32 = 1;
const MX_MAPC_REMOVE_FLAT_CLIFFS: u32 = 2;
const MX_MAPC_PAINT_TERRAIN: u32 = 3;
const MX_MAPC_PAINT_TERRAIN_RECT: u32 = 4;
const MX_MAPC_UPDATE_WATER: u32 = 6;
const MX_MAPC_CREATE_MAP: u32 = 7;
const MX_MAPC_SET_CLIFF_TEXTURE: u32 = 8;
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

/// An edit between its scope's hooks: the kind, its six arguments and the tile rectangle the hash reads.
fn scoped(m: P, kind: u32, args: [i32; 6], rect: [i32; 4], edit: impl FnOnce()) {
    let outer = crate::app::map_capture::ee_app_capture_map_enter();
    edit();
    let map = (m != 0).then(|| crate::rts::map::map(m));
    crate::app::map_capture::capture_map_leave(outer, map, kind, args, rect);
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

/// Set up the base terrain and render resources before publishing the map.
/// The grid constructor requires an installed handle for its terrain edits.
fn alloc_map_base(
    owner: &crate::sim_world::WorldCell,
    terrain: Option<i32>,
) -> (*mut c_void, std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>) {
    let mut map = crate::rts::map::new_map(0.40824828f32);
    super::rast::attach_render_terrain(&mut map);
    // MAPC and MMPX captures pin the visual seed even when the variable is empty.
    let seed = if std::env::var_os("EE_SIM_CAPTURE").is_some() { 1 } else { ee_base::time::ee_time_get() };
    map.terrain = ee_sim::terrain::TerrainField::new(seed);
    // The empty constructor sets the default before Initialize resets it.
    // The grid constructor installs its explicit terrain after Initialize.
    if terrain.is_none() {
        map.fields.mU195650 = super::db_media::default_terrain() as u32;
    }
    map_initialize(&mut map);
    if let Some(terrain) = terrain {
        map.fields.mU195650 = terrain as u32;
    }
    owner.update(std::panic::Location::caller(), |w| (w.install_map(map) as *mut c_void, w.shared.clone()))
}

/// Allocates and constructs an empty `Map` owned by `owner`'s `ee_sim::World`.
pub fn map_new_empty(owner: &crate::sim_world::WorldCell) -> *mut c_void {
    alloc_map_base(owner, None).0
}

/// Allocates and constructs a `Map(width, height, players, terrain)` owned by `owner`'s `ee_sim::World`.
pub fn map_new(
    owner: &crate::sim_world::WorldCell,
    width: i32,
    height: i32,
    players: u32,
    terrain: i32,
) -> (*mut c_void, std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>) {
    let (map, session) = alloc_map_base(owner, Some(terrain));
    ee_gamecpp_mx_create_map(map, width, height, players);
    fields(map as P).mU19565C = super::db_media::first_cliff_terrain() as u32;
    (map, session)
}

/// Destroys and frees the `Map` owned by `owner`'s `ee_sim::World`.
///
/// # Safety
/// `map` is NULL or came from `map_new`/`map_new_empty` on `owner` and is not used after.
pub fn map_delete(owner: &crate::sim_world::WorldCell, map: *mut c_void) {
    if map.is_null() {
        return;
    }
    super::map::map_destroy(map as P);
    // the terrain's render state (its texture sets, then its frame's textures released)
    crate::rts::map::map_mut(map as usize).render.clear();
    // the map itself, not whichever was installed last (a game state's and a world's live at once)
    let _ = owner.update(std::panic::Location::caller(), |w| w.remove_map(map as u64));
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
        ee_sim::units::cu_more::game::place_unit_on_ground(unit);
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

struct MapTransfer {
    owner: &'static crate::sim_world::WorldCell,
    ctx: EeGamecppMxSaveContext,
}

fn context(owner: &'static crate::sim_world::WorldCell, map: P, file: P, major: u32, minor: u32) -> MapTransfer {
    MapTransfer { owner, ctx: EeGamecppMxSaveContext { map, file, major, minor, default: 0, terrain: 0 } }
}

/// EEMap::Load: the map, its base terrain, characteristics and cliff terrain.
pub fn ee_gamecpp_mx_load(
    owner: &'static crate::sim_world::WorldCell,
    map: *mut c_void,
    file: *mut c_void,
    major: u32,
    minor: u32,
) -> i32 {
    let m = map as P;
    let mut c = context(owner, m, file as P, major, minor);
    ee_units_map_load(&mut c, m as u64, major as u32, minor as u32) as i32
}

/// EEMap::Save: the map, its base terrain, characteristics and cliff terrain; the first error.
pub fn ee_gamecpp_mx_save(
    owner: &'static crate::sim_world::WorldCell,
    map: *mut c_void,
    file: *mut c_void,
    major: u32,
    minor: u32,
) -> i32 {
    let m = map as P;
    let mut c = context(owner, m, file as P, major, minor);
    ee_units_map_save(&mut c, m as u64) as i32
}

impl ee_sim::units::save_prim::SaveIo for MapTransfer {
    fn transfer(&mut self, field: ee_sim::units::save_prim::Primitive<'_>) -> i32 {
        ee_sim::units::player_save::SaveCtx(self.ctx.file).transfer(field)
    }
}
impl MapIo for MapTransfer {
    fn create_map(&mut self) {
        let r = rts(self.ctx.map);
        let (width, height, players) = (r.mL195614, r.mL195610, r.mU19561C);
        super::map::rts_create(self.ctx.map, width, height, players, false);
    }
    fn load_tile(&mut self, [x, y]: [i32; 2], present: bool) {
        let idx = if present {
            let tile = super::map::map_load_tile(self.ctx.map, self.ctx.major, self.ctx.minor, self.ctx.file, x, y);
            crate::rts::map::map(self.ctx.map).array_index_of_handle(tile as u64)
        } else {
            None
        };
        crate::rts::map::map_mut(self.ctx.map).set_grid_slot(x as usize, y as usize, idx);
    }
    fn save_tile(&mut self, [x, y]: [i32; 2]) -> i32 {
        map_save_tile(self.owner, self.ctx.map, self.ctx.file, x, y)
    }
    fn load_mesh(&mut self) -> i32 {
        let valid = super::rast::render_terrain_of(self.ctx.map).valid_texture_sets();
        terrain_of_mut(self.ctx.map).load(&mut CppFileIo(ee_base::fs::CppFile(self.ctx.file as *mut c_void)), &valid)
    }
    fn save_mesh(&mut self) -> i32 {
        terrain_of(self.ctx.map).save(&mut CppFileIo(ee_base::fs::CppFile(self.ctx.file as *mut c_void)))
    }
    fn choose_default(&mut self, saved: bool) {
        self.ctx.default = super::map::pick_default_terrain(self.ctx.map, saved);
    }
    fn valid_tile(&self, [x, y]: [i32; 2]) -> bool {
        terrain_of(self.ctx.map).is_valid_tile(x as u32, y as u32)
    }
    fn select_terrain(&mut self, [x, y]: [i32; 2]) -> Option<i32> {
        let table = super::map::tile_terrain(self.ctx.map, x, y);
        self.ctx.terrain = table.map_or(0, |(id, _)| id);
        table.map(|(_, kind)| kind)
    }
    fn space_tile(&self, [x, y]: [i32; 2]) -> bool {
        terrain_of(self.ctx.map).is_space_tile(x as u32, y as u32)
    }
    fn set_terrain_type(&mut self, [x, y]: [i32; 2], terrain_type: i32) {
        map_set_terrain_type(self.ctx.map, x, y, terrain_type);
    }
    fn load_selected_terrain(&mut self) {
        let render = super::rast::render_terrain_of_mut(self.ctx.map);
        super::db_media::ee_gamecpp_db_terrain_mesh(self.ctx.terrain as *mut c_void, render, true);
    }
    fn apply_default(&mut self, [x, y]: [i32; 2]) {
        map_save_set_default(self.ctx.map, self.ctx.default, x, y);
    }
    fn valid_cliff(&self, id: u32) -> bool {
        cliff_valid(id)
    }
    fn first_cliff(&self) -> u32 {
        super::db_media::first_cliff_terrain() as u32
    }
    fn finish_load(&mut self) {
        map_save_finish(self.ctx.map);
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
