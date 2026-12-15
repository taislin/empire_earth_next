//! The game map's own bodies in Rust (game core lane, round 9; was EEMap.cpp): the destructor's frees and terrain
//! unloads, the tile array and its visibility words, the region tables, the screen line and the tile under a screen
//! point, the ground's pitch and roll, the terrain sets' registration, the tile terrain, the saved tiles, the
//! out-of-sync dump, the save's and the map host's compound operations, the sight capture's tile index. Each C++
//! call or member is a case of EEEffectHost.cpp's `EECore9OpB` ([`super::EeGameCpp`]'s lane B section); the C++
//! methods forward here (`ee_gamecpp_map_*`).
//!
//! Simulation code (RUST_PLAN 2.1): the pitch and roll are the C++'s float operations in its order (the inline
//! `GETransformation::Apply`, `UMArcCos`).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint, GeVector};
use ee_base::math::um;
use ee_render::gfx::effect_obj::{ee_gfx_effect_regions_free, ee_gfx_effect_regions_new};
use ee_render::renderer::terrain_state::{TerrainRender, TerrainTextureSet, TextureSetId};
use ee_sim::app::map::{self as app_map, tile_count, EeAppMapDims, MapHost, Terrain};
use ee_sim::terrain::TerrainField;
use ee_sim::world::map_fields::{EeUnitsMapFields, EeUnitsRtsMapFields};

use crate::app::world_capture::ee_app_capture_map_checksum;

use super::db_media;
use super::{fwrite_bytes, P};

fn map_mut<'a>(m: P) -> &'a mut ee_sim::world::Map {
    // SAFETY: a live `Map` owned by `World`
    crate::rts::map::map_mut(m)
}

pub(crate) fn rts<'a>(m: P) -> &'a mut EeUnitsRtsMapFields {
    &mut map_mut(m).rts
}

pub(crate) fn fields<'a>(m: P) -> &'a mut EeUnitsMapFields {
    &mut map_mut(m).fields
}

/// The map's unit regions cleared.
fn free_unit_regions(m: P) {
    map_mut(m).clear_unit_regions();
}

/// `gWorld.mMap` (0 before the world has one), from the world views.
pub(crate) fn world_map() -> P {
    super::records::PublishedWorld::capture().map
}

/// `gWorld.mNumPlayers`.
pub(crate) fn num_players() -> i64 {
    i64::from(super::records::PublishedWorld::capture().count)
}

/// `gWorld.mPlayers[gWorld.mCurrentPlayer]` (0: none).
pub(crate) fn local_player() -> P {
    super::records::PublishedWorld::capture().current()
}

#[cfg(test)]
use ee_sim::terrain::ground::is_edge_tile;

/// The map `m`'s `GetTile((unsigned long)x, (unsigned long)y)` (0: off the map).
pub(crate) fn map_tile(m: P, x: i64, y: i64) -> P {
    if m == 0 {
        return 0;
    }
    crate::rts::map::map(m).tile(i64::from(x as u32), i64::from(y as u32)).map_or(0, |tile| tile.as_handle() as P)
}

/// Look the tile up by coordinates on each editor operation. Neither a raw
/// address nor a borrow can survive a map replacement between statements.
#[cfg(not(test))]
pub(crate) fn editor_tile_at<T>(x: i32, y: i32, apply: impl FnOnce(&mut ee_sim::world::Tile) -> T) -> Option<T> {
    let map = world_map();
    if map == 0 {
        return None;
    }
    map_mut(map).tile_mut(i64::from(x), i64::from(y)).map(apply)
}

/// `RTSMap::Create` (rts map.rs; the engine half of the map, folded into EEMap): the tile table and the flat mesh.
pub(crate) fn rts_create(m: P, width: i32, height: i32, players: u32, create_tiles: bool) {
    crate::rts::map::create(map_mut(m), width, height, players, create_tiles);
}

/// `gWorld.GetUnit(id)` (0: none).
pub(crate) fn world_unit(id: i64) -> P {
    crate::rts::world::g_world_unit(id as u32) as P
}

pub(crate) fn map_tile_at(m: P, i: i64) -> P {
    map_mut(m).tile_by_array_index(i as usize).map_or(0, |t| t.as_handle() as P)
}

pub(crate) fn map_rts_tile(m: P, i: i64) -> P {
    map_mut(m).tile_by_grid_index(i as usize).map_or(0, |t| t.as_handle() as P)
}

fn tile_ref<'a>(t: P) -> &'a ee_sim::world::Tile {
    super::records::at_head_mut(t, 0)
}

pub(crate) fn tile_height(t: P) -> f32 {
    tile_ref(t).height()
}

pub(crate) fn tile_set_terrain_type(t: P, kind: i32) {
    super::records::at_head_mut::<ee_sim::world::Tile>(t, 0).set_terrain_type(kind as i32);
}

/// The tile `t`'s `GetVisibility(player)`.
pub(crate) fn tile_visibility(t: P, player: usize) -> u32 {
    if t == 0 {
        return 0;
    }
    tile_ref(t).visibility(player)
}

/// Snapshot before processing a unit, which can itself update the tile list.
pub(crate) fn tile_units(tile: P) -> impl Iterator<Item = P> {
    let handles = if tile == 0 { Vec::new() } else { tile_ref(tile).unit_snapshot() };
    handles.into_iter().map(|unit| unit as P)
}

pub(crate) fn tile_has_units(tile: P) -> bool {
    tile != 0 && !tile_ref(tile).is_units_empty()
}

/// `tile->mTerrainType`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn tile_terrain_type(t: P) -> i32 {
    tile_ref(t).terrain_type() as i32
}

/// Keep the visibility word and its player's override together when a caller
/// needs both thresholds. A visibility of one is visible but not explored.
pub(crate) fn player_tile_sight(tile: P, player: P) -> (u32, bool) {
    let (id, all) = {
        let r = super::records::pl_rts_mut(player);
        (r.mPlayerID as usize, r.mSeesAll)
    };
    (tile_visibility(tile, id), all)
}

/// `tile->IsVisibleTo(player)`: the player sees the tile now (its visibility above 0) or sees everything.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn tile_visible_to(t: P, player: P) -> bool {
    let (visibility, sees_all) = player_tile_sight(t, player);
    visibility > 0 || sees_all
}

/// `player->IsAlly(other)`: the same player, or not its enemy.
pub(crate) fn player_is_ally(player: P, other: P) -> bool {
    other == player
        || super::records::pl_saved_mut(player).mEnemies[super::records::pl_rts_mut(other).mPlayerID as usize] == 0
}

/// `tile->IsSeenBy(player)`: the player explored the tile (its visibility above 1) or sees everything.
pub(crate) fn tile_seen_by(t: P, player: P) -> bool {
    let (visibility, sees_all) = player_tile_sight(t, player);
    visibility > 1 || sees_all
}

/// `tile->mDoppelgangers`: the doppelgangers seen on the tile.
pub(crate) fn tile_doppelgangers(t: P) -> Vec<ee_sim::ids::DoppelgangerId> {
    if t == 0 {
        return Vec::new();
    }
    tile_ref(t).doppelgangers().to_vec()
}

/// Clears every tile's unit list and drops the tile buffer on `Map`.
#[cfg(not(test))]
pub(crate) fn map_delete_tiles(m: P) {
    map_mut(m).clear_tiles();
}

/// `UMCeilUnsigned`: rounded to nearest, then up when below the value.
fn ceil_unsigned(value: f32) -> u32 {
    let mut r = um::lrintf(value) as u32;
    if (r as f32) < value {
        r = r.wrapping_add(1);
    }
    r
}

/// The map's ground point under `at`.
pub(crate) fn ground_point(m: P, at: &Ge3DPoint) -> Ge3DPoint {
    ee_sim::terrain::ground::ground_point(super::rast::terrain_of(m), at)
}

/// The world's map's ground point under `at` (`gWorld.mMap->GetGroundPoint`).
pub(crate) fn world_ground_point(at: &Ge3DPoint) -> Ge3DPoint {
    ground_point(super::map::world_map(), at)
}

/// The map's effect regions freed (`ee_gfx_effect_regions_free(mEffectRegions)`; the pointer is set again after).
fn free_effect_regions(m: P) {
    let ptr = map_mut(m).effect_regions_handle() as *mut ee_render::gfx::effect_obj::EeGfxEffectRegions;
    // SAFETY: the map owns these effect regions and replaces the handle after release.
    unsafe { ee_gfx_effect_regions_free(ptr) };
}

/// `mTerrainMesh->GetTextureSetID(x, y)`.
fn texture_set_id(m: P, x: u32, y: u32) -> u32 {
    u32::from(super::rast::terrain_of(m).tile(x, y).texture_set_id)
}

/// `EETerrainTable::Get(id)->Load(*mTerrainMesh)` (`Unload` when not `load`).
pub(crate) fn terrain_mesh(m: P, id: i64, load: bool) {
    let render = super::rast::render_terrain_of_mut(m);
    super::db_media::ee_gamecpp_db_terrain_mesh(db_media::terrain_get(id as i32) as *mut c_void, render, load);
}

/// The unit and effect region tables made again for the map's size.
fn make_regions(m: P) {
    let size = rts(m).mSize;
    free_unit_regions(m);
    free_effect_regions(m);
    let effect_reg = ee_gfx_effect_regions_new(ceil_unsigned(size as f32 / 10.0) as u32, 10) as usize;
    let map = map_mut(m);
    map.init_unit_regions(ceil_unsigned(size as f32 / 3.0) as u32, 3);
    map.set_effect_regions_handle(effect_reg);
}

/// The map's dimensions for ee_app map.rs.
fn dims(m: P) -> EeAppMapDims {
    let (r, f) = (rts(m), fields(m));
    EeAppMapDims {
        size: r.mSize,
        l195610: r.mL195610,
        l195614: r.mL195614,
        f1955f4: r.mF1955F4,
        base_terrain: f.mU195650 as i32,
        cliff_terrain: f.mU19565C as i32,
        players: r.mU19561C,
    }
}

/// EEMap::~EEMap: the region tables and tiles freed, the terrain textures unloaded.
pub fn map_destroy(m: P) {
    if world_map() == m {
        crate::rts::frame::clear_dynamic_meshes();
    }
    free_unit_regions(m);
    free_effect_regions(m);
    #[cfg(not(test))]
    map_delete_tiles(m);
    let water = super::rast::render_terrain_of(m).global_water_set().0;
    terrain_mesh(m, water as i64, false);
    let n = (rts(m).mSize.wrapping_add(1)) as u32;
    for x in 0..n {
        for y in 0..n {
            if super::rast::terrain_of(m).is_valid_tile(x, y)
                && db_media::terrain_get(texture_set_id(m, x, y) as i32) != 0
            {
                terrain_mesh(m, texture_set_id(m, x, y) as i64, false);
            }
        }
    }
}

/// EEMap::SetPlayerCount: every tile's visibility words resized, the visibility kept.
pub fn map_set_player_count(m: P, players: u32) {
    map_mut(m).set_player_count(players as u32);
}

/// EEMap::GetTileCount (ee_app map.rs).
pub fn map_tile_count(m: P) -> u32 {
    tile_count(&dims(m))
}

/// EEMap::CreateMap's body (after its capture scope): the base map, fresh region tables, every tile on the base
/// terrain (ee_app map.rs).
pub fn map_create_map(m: P, width: i32, height: i32, players: u32) {
    rts_create(m, width, height, players, true);
    make_regions(m);
    ee_gamecpp_map_edit(m as *mut c_void, 1, 0, 0, 0, 0, 0, 0);
}

/// The 3D line through a screen point from the near to the far clipping plane (EEMap::GetScreenLine).
fn screen_line(at: Ge2DPoint) -> Ge3DLine {
    let scale = 1.0 / super::rast::game_viewport_ref().half_width;
    let xc = super::rast::game_viewport_ref().x_center;
    let yc = super::rast::game_viewport_ref().y_center;
    let point = Ge3DPoint::new((at.x - xc) * scale, -((at.y - yc) * scale), 0.0);
    let far_point = Ge3DPoint::new(point.x, point.y, 1.0);
    let ortho = super::global_objects::with_pref(|p| p.mB5D6);
    // SAFETY: live game viewport
    let vp = super::rast::game_viewport_ref();
    let (near, far) = if !ortho {
        let front = super::rast::game_viewport_ref().front_clipping_distance;
        let rear = super::rast::game_viewport_ref().rear_clipping_distance;
        (vp.denormalize_perspective_point(point, front), vp.denormalize_perspective_point(far_point, rear))
    } else {
        (vp.denormalize_orthographic_point(point), vp.denormalize_orthographic_point(far_point))
    };
    Ge3DLine { start: near, direction: GeVector::new(far.x - near.x, far.y - near.y, far.z - near.z) }
}

/// EEMap::GetScreenLine.
pub fn ee_gamecpp_map_screen_line(at: *const Ge2DPoint, out: *mut Ge3DLine) {
    // SAFETY: the caller's point and line
    *super::records::at_head_mut(out as usize, 0) =
        screen_line(*super::records::at_head_mut::<Ge2DPoint>(at as usize, 0));
}

/// EEMap::GetTileAt: the tile under a screen point and its coordinates (in orthographic view, where the ray meets z 0).
pub fn ee_gamecpp_map_tile_at(map: *mut c_void, at: *const Ge2DPoint, x: *mut i32, y: *mut i32) -> *mut c_void {
    let m = map as P;
    // SAFETY: `at`, `x`, and `y` are valid caller pointers
    let line = screen_line(*super::records::ref_of(at));
    let (tx, ty) = if super::global_objects::with_pref(|p| p.mB5D6) {
        let point = line.solve_for_z_point(0.0).map_or(line.start, |(_, pt)| pt);
        super::rast::terrain_of(m).closest_tile_to_point(point)
    } else {
        super::rast::terrain_of(m).closest_tile_to_line(&line)
    };
    *super::records::ref_mut(x) = tx;
    *super::records::ref_mut(y) = ty;
    super::map::map_tile(m, tx as i64, ty as i64) as *mut c_void
}

/// Prepare the same published map used for visibility, then remove players
/// from the doppelganger manager in slot order within the original capture.
pub fn prepare_save() {
    use ee_sim::app::sight_capture::Sight;
    crate::sim_world::WorldScope::with_current(|scope| {
        let world = scope.view().expect("save world");
        ee_sim::app::sight_capture::whole(
            scope.token(),
            ee_sim::app::sight_capture::map_recording(Some(world)).as_deref(),
            Sight::PrepareSave,
            0,
            || {
                ee_sim::units::tile_sight_host::prepare_save(scope.token());
                for i in 1..world.map().expect("save map").player_count() as usize {
                    let player = world.player(i).map_or(0, |p| p.handle());
                    ee_sim::units::dm_body::unregister_player(
                        &mut ee_sim::units::dm_body::game::Game::for_owner(
                            scope.owner.unwrap_or_else(crate::sim_world::cell),
                        ),
                        player,
                    );
                }
            },
        );
    });
}

/// EEMap::Initialize: empty (no tiles or region tables), its random generator seeded, the terrain sets registered.
pub(super) fn map_initialize(map: &mut ee_sim::world::Map) {
    map.fields.mU195650 = 0;
    // The original seeded the map's unused random generator with TMGetTime().
    let _ = ee_base::time::ee_time_get();
    map.clear_unit_regions();
    map.set_effect_regions_handle(0);
    map.clear_tiles();
    map.fields.mChecksumCursor = 0;
    map_register_terrain_sets(map);
    map.fields.mMapCharacteristics = 0;
    let render: &mut TerrainRender = map.render.get_mut().expect("a map's terrain render state");
    let water = render.global_water_set().0;
    db_media::ee_gamecpp_db_terrain_mesh(db_media::terrain_get(water as i32) as *mut c_void, render, true);
}

/// EEMap::SetTileTerrain: a tile's texture set, the new terrain's textures loaded (the old one's unloaded first).
fn map_set_tile_terrain(m: P, x: i32, y: i32, set: i32, unload: bool) {
    if unload {
        terrain_mesh(m, texture_set_id(m, x as u32, y as u32) as i64, false);
    }
    terrain_mesh(m, set as i64, true);
    let id = db_media::terrain_texture_set_id(db_media::terrain_get(set)) as u32;
    super::rast::terrain_of_mut(m).set_texture_set(x as u32, y as u32, id as u8);
}

/// EEMap::LoadTile: the next tile from the saved game (saves up to 0.46 also carry its terrain).
pub fn map_load_tile(m: P, major: u32, minor: u32, file: P, x: i32, y: i32) -> P {
    let next = fields(m).mNextTile;
    let tile = map_tile_at(m, next as i64);
    fields(m).mNextTile = next.wrapping_add(1);
    if major == 0 && minor <= 0x2e {
        let mut terrain: u32 = 0;
        let mut model: u32 = 0;
        let mut f = ee_base::fs::CppFile(file as *mut c_void);
        ee_base::fs::FsFile::read_u32(&mut f, &mut terrain);
        ee_base::fs::FsFile::read_u32(&mut f, &mut model);
        let terrain = terrain as i32;
        let t_ptr = db_media::terrain_get(terrain);
        if t_ptr != 0 {
            let set = db_media::terrain_texture_set_id(t_ptr);
            map_set_tile_terrain(m, x, y, set, true);
        } else {
            map_set_tile_terrain(m, x, y, fields(m).mU195650 as i32, true);
        }
    }
    super::tile::tile_load(tile, major, minor, file, rts(m).mU19561C);
    tile
}

/// EEMap::DumpOutOfSynch: every tile's state to the out-of-sync dump file.
pub fn map_dump(owner: &dyn ee_sim::world::game_hooks::GameWorld, m: P, file: P) {
    fwrite_bytes(
        file,
        b"OUT OF SYNCH DUMP: ************************************************* MAP *********************************\n\n",
    );
    let size = rts(m).mSize;
    for y in 0..size {
        for x in 0..size {
            let tile = super::map::map_tile(m, x as i64, y as i64);
            if tile == 0 {
                continue;
            }
            let title = format!("Tile X({}), Y({})\n", x, y);
            fwrite_bytes(file, title.as_bytes());
            super::tile::tile_dump(owner, tile, file, rts(m).mU19561C as u32);
            fwrite_bytes(file, b"\n");
        }
    }
}

/// EEMap::RegisterTerrainSets: every terrain's texture set and every terrain type's colour set registered with the
/// terrain mesh, then the water state and the colour table.
fn map_register_terrain_sets(map: &mut ee_sim::world::Map) {
    let mut colors: Vec<[f32; 3]> = Vec::new();
    let mut set: Vec<u32> = Vec::new();
    let mut water_set = TextureSetId(0);
    let terrains = db_media::terrains_len();
    let render: &mut TerrainRender = map.render.get_mut().expect("a map's terrain render state");
    for i in 0..terrains {
        let terrain = db_media::terrain_get(i as i32);
        let textures = (terrain != 0).then(|| {
            let tf = crate::gamecpp::records::terrain(terrain);
            TerrainTextureSet::new(tf.mColumns as u32, tf.mRows as u32, tf.mTextureTileCoverage as u32)
        });
        let id = render.register_texture_set(textures);
        if let Some(set) = render.texture_set_mut(id) {
            if crate::gamecpp::records::terrain(terrain).mIsWater {
                water_set = id;
            }
            db_media::ee_gamecpp_db_terrain_attach(terrain as *mut c_void, set);
            db_media::terrain_set_texture_set_id(terrain, id.0 as i32);
        }
    }
    let types = ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::TerrainTypes) as u32;
    for j in 0..types {
        let kind = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::TerrainTypes, j as usize) as P;
        if kind == 0 {
            continue;
        }
        set.clear();
        let (first, last) = (
            (crate::gamecpp::records::terrain_type(kind).mFirstColor as i64) as u32,
            (crate::gamecpp::records::terrain_type(kind).mLastColor as i64) as i32,
        );
        let mut k = first;
        while (k as i32) <= last {
            set.push(k);
            k = k.wrapping_add(1);
        }
        let id = map.terrain.register_color_set(&set).0;
        super::records::terrain_type(kind).mColorSetID = id as i32;
    }
    let count = db_media::terrain_color_count();
    for c in 0..count {
        if db_media::terrain_color_exists(c) {
            colors.push(db_media::terrain_color_at(c));
        }
    }
    let water = db_media::terrain_get(water_set.0 as i32);
    if water != 0 {
        let color_type = crate::gamecpp::records::terrain(water).mColorType;
        let color_set = terrain_type_color_set(color_type);
        let period = crate::gamecpp::records::terrain(water).mWaterAnimationPeriod as i64;
        let level = -(map.rts.mF1955F4 * (crate::gamecpp::records::terrain(water).mWaterDepth as f64 as f32));
        render.set_global_water_state(&mut map.terrain, water_set, color_set as u32, period as u32, level);
    }
    render.set_color_table(&colors);
}

// ---- the save's compound operations (EEMapSaveOperation)

/// TILE_SAVE: the tile at (x, y), if any, saved.
pub(super) fn map_save_tile(owner: &crate::sim_world::WorldCell, m: P, file: P, x: i32, y: i32) -> i32 {
    let size = rts(m).mSize;
    let tile = map_rts_tile(m, size.wrapping_mul(y).wrapping_add(x) as i64);
    if tile == 0 {
        return 0;
    }
    super::tile::tile_save(owner, tile, file, rts(m).mU19561C) as i32
}

/// Resolve the saved terrain or select the configured default.
pub(super) fn pick_default_terrain(m: P, saved: bool) -> P {
    if saved {
        if db_media::terrain_get(fields(m).mU195650 as i32) == 0 {
            fields(m).mU195650 = db_media::default_terrain() as i32 as u32;
        }
        db_media::terrain_get(fields(m).mU195650 as i32)
    } else {
        let t = db_media::default_terrain() as i32;
        if t != -1 {
            db_media::terrain_get(t)
        } else {
            0
        }
    }
}

/// The tile's texture table and its terrain type, if available.
pub(super) fn tile_terrain(m: P, x: i32, y: i32) -> Option<(P, i32)> {
    let table = db_media::terrain_get(texture_set_id(m, x as u32, y as u32) as i32);
    (table != 0).then(|| (table, crate::gamecpp::records::terrain(table).mTerrainType))
}

/// SET_TYPE (and the map host's SET_TERRAIN_TYPE): the tile's terrain type.
pub fn map_set_terrain_type(m: P, x: i32, y: i32, kind: i32) -> i32 {
    let tile = map_tile(m, x as i64, y as i64);
    super::tile::tile_set_terrain_type(tile, kind, x, y, m);
    0
}

/// SET_DEFAULT: the tile on the default terrain (its texture set, then its type).
pub fn map_save_set_default(m: P, default: usize, x: i32, y: i32) -> i32 {
    let set = db_media::terrain_texture_set_id(default);
    map_set_tile_terrain(m, x, y, set, false);
    map_set_terrain_type(m, x, y, (crate::gamecpp::records::terrain(default).mTerrainType as i64) as i32)
}

/// FINISH: fresh region tables, the cliffs over the whole map.
pub fn map_save_finish(m: P) -> i32 {
    make_regions(m);
    let size = rts(m).mSize as i64;
    super::map_more::ee_gamecpp_mx_update_cliffs(m as *mut c_void, 0, size as i32, 0, size as i32);
    0
}

// ---- the map's host for ee_app map.rs (was EEMapHostOp, EEMapHost, EEMapEdit)

fn terrain_type_color_set(color_type: i32) -> i64 {
    let t =
        ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::TerrainTypes, color_type as u32 as usize) as P;
    if t == 0 {
        0
    } else {
        super::records::terrain_type(t).mColorSetID as i64
    }
}

/// Direct Rust [`MapHost`] implementation for `EEMap`.
struct MapIoHost<'a> {
    owner: Option<&'a dyn ee_sim::world::game_hooks::GameWorld>,
    map: P,
}
impl MapIoHost<'_> {
    /// The map's terrain.
    fn field<'a>(&self) -> &'a mut TerrainField {
        super::rast::terrain_of_mut(self.map)
    }
}

impl MapHost for MapIoHost<'_> {
    fn tile(&mut self, x: i32, y: i32) -> bool {
        super::map::map_tile(self.map, x as i64, y as i64) != 0
    }
    fn terrain_type(&mut self, x: i32, y: i32) -> i32 {
        super::map::tile_terrain_type(super::map::map_tile(self.map, x as i64, y as i64)) as i32
    }
    fn set_terrain_type(&mut self, x: i32, y: i32, terrain_type: i32) {
        map_set_terrain_type(self.map, x, y, terrain_type);
    }
    fn set_tile_terrain(&mut self, x: i32, y: i32, texture_set: i32, unload: bool) {
        map_set_tile_terrain(self.map, x, y, texture_set, unload);
    }
    fn terrain(&mut self, id: i32) -> Terrain {
        let t = db_media::terrain_get(id);
        if t == 0 {
            return Terrain { texture_set: 0, terrain_type: 0, color_type: 0 };
        }
        Terrain {
            texture_set: db_media::terrain_texture_set_id(t),
            terrain_type: (crate::gamecpp::records::terrain(t).mTerrainType as i64) as i32,
            color_type: (crate::gamecpp::records::terrain(t).mColorType as i64) as i32,
        }
    }
    fn color_set(&mut self, color_type: i32) -> u32 {
        terrain_type_color_set(color_type) as u32
    }
    fn cliff(&mut self, id: i32) -> (i32, i32) {
        let cliff = db_media::cliff_fields(id as u32).unwrap_or_default();
        (cliff.mFirstTerrain, cliff.mLastTerrain)
    }
    fn tile_checksum(&mut self, x: i32, y: i32) -> i32 {
        let tile = super::map::map_tile(self.map, x as i64, y as i64);
        super::tile::tile_checksum(
            self.owner.expect("map checksum requires a world owner"),
            tile,
            rts(self.map).mU19561C as u32,
        )
    }
    fn z(&mut self, x: u32, y: u32) -> f32 {
        self.field().z(x, y)
    }
    fn normal(&mut self, x: u32, y: u32) -> GeVector {
        *self.field().point(x, y).normal.expect("a quantized normal")
    }
    fn texture_set(&mut self, x: u32, y: u32) -> u32 {
        self.field().tile(x, y).texture_set_id as u32
    }
    fn valid_tile(&mut self, x: u32, y: u32) -> bool {
        self.field().is_valid_tile(x, y)
    }
    fn valid_point(&mut self, x: u32, y: u32) -> bool {
        self.field().is_valid_point(x, y)
    }
    fn space_tile(&mut self, x: u32, y: u32) -> bool {
        self.field().is_space_tile(x, y)
    }
    fn set_color_set(&mut self, x: u32, y: u32, set: u32) {
        self.field().set_color_set(x, y, ee_sim::terrain::ColorSetId(set))
    }
    fn set_water_color_set(&mut self, x: u32, y: u32) {
        self.field().set_water_color_set(x, y)
    }
}

/// One of the map's edits (0 the water, 1 the base terrain's fill, 2 the cliffs, 3 the flat cliffs, 4 a tile's
/// paint, 5 a rectangle's, 6 cliff color sets).
#[allow(clippy::too_many_arguments)]
pub fn ee_gamecpp_map_edit(map: *mut c_void, what: u32, a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) {
    let m = map as P;
    let dm = dims(m);
    let mut host = MapIoHost { owner: None, map: m };
    match what {
        0 => app_map::update_water(&mut host, &dm, a, b),
        1 => app_map::fill_base_terrain(&mut host, &dm),
        2 => app_map::update_cliffs(&mut host, &dm, a, b, c, d),
        3 => app_map::remove_flat_cliffs(&mut host, &dm, a as u32, b as u32, c as u32, d as u32),
        4 => app_map::paint_terrain(&mut host, &dm, a, b, c),
        5 => app_map::paint_terrain_rect(&mut host, &dm, a, b, c, d, e, f),
        _ => app_map::set_cliff_color_sets(&mut host, &dm, a, b, c, d, e),
    }
}

/// EEMap::ComputeChecksum: the next 64 x 64 window's tile and corner-height checksums, the window advanced (MAPK).
pub fn ee_gamecpp_map_checksum(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    recording: &ee_sim::app::capture::Recording,
    map: *mut c_void,
) -> i32 {
    let m = map as P;
    let before = fields(m).mChecksumCursor;
    let dm = dims(m);
    let mut host = MapIoHost { owner: Some(owner), map: m };
    // SAFETY: the map's record (read and written by the checksum in place)
    let sum = app_map::compute_checksum(&mut host, &dm, &mut fields(m).mChecksumCursor);
    ee_app_capture_map_checksum(recording, before, sum, fields(m).mChecksumCursor); // MAPK (TEST ONLY)
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_diagonals_are_map_edges() {
        let map = EeUnitsRtsMapFields { mL195608: 4, mL19560C: 12, mL195610: 4, ..Default::default() };
        for (x, y) in [(2, 2), (6, 6), (2, 6), (6, 2)] {
            assert!(is_edge_tile(&map, x, y));
        }
        assert!(!is_edge_tile(&map, 4, 4));
        assert!(!is_edge_tile(&map, 0, 0));
    }

    #[test]
    fn two_players_share_a_visibility_word() {
        assert_eq!(ee_sim::world::map::words_per_tile(1), 1);
        assert_eq!(ee_sim::world::map::words_per_tile(2), 1);
        assert_eq!(ee_sim::world::map::words_per_tile(3), 2);
        assert_eq!(ee_sim::world::map::words_per_tile(8), 4);
    }

    #[test]
    fn the_ceiling_rounds_up_below_the_value() {
        assert_eq!(ceil_unsigned(64.0 / 3.0), 22);
        assert_eq!(ceil_unsigned(30.0 / 10.0), 3);
        assert_eq!(ceil_unsigned(0.0), 0);
    }
}
