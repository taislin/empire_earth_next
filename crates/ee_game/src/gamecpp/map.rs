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

use ee_base::math::ffi::ee_ge_um_arccos;
use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint, GeTransformation, GeVector};
use ee_base::math::um;
use ee_render::ge::tmobj::{ee_ge_tm_register_texture_set_out, EeGeTerrainMesh, EeGeTmVal};
use ee_render::gfx::effect_obj::{ee_gfx_effect_regions_free, ee_gfx_effect_regions_new};
use ee_sim::app::map::{self as app_map, tile_count, EeAppMapDims, MapHost, Terrain};
use ee_sim::combat::regions::{ee_combat_regions_free, ee_combat_regions_new};
use ee_sim::terrain::TerrainField;
#[cfg(not(test))]
use ee_sim::units::cu_more::EE_UNITS_CUM_DO_PLACE_ON_GROUND;
use ee_sim::units::player_save::EeUnitsPlayerSaveIo;
use ee_sim::units::uu_ffi::ee_units_uu_get_tiles_near_point;
use ee_sim::world::map_fields::{EeMapTileRun, EeUnitsMapFields, EeUnitsRtsMapFields};
use ee_sim::world::view::{MapView, PlayerView, UnitView, WorldView};

use crate::app::world_capture::{ee_app_capture_map_checksum, ee_app_capture_slope};
use crate::sight_capture::ee_app_sight_record;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use ee_sim::units::cu_more::game::ee_units_cu_more;
    pub(crate) use ee_sim::units::dm_body::game::ee_units_dm_body;
}

use super::db_media;
use super::{fwrite_bytes, position, ptr, PtrVec, P};

/// `kUnitTypeCameraObject` (static_assert'd in EEEffectHost.cpp).
const MP_TYPE_CAMERA_OBJECT: u32 = 0x167;
/// `kSlopeScale` (0x441cf8: GetTerrainPitch / GetTerrainRoll).
const MP_SLOPE_SCALE: f32 = -0.769_230_8;
/// The pitch's and roll's quarter turn.
const MP_QUARTER_TURN: f32 = 1.570_796_4;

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

enum MapCmd<'a> {
    FreeCombatRegions(*mut ee_sim::combat::regions::EeCombatUnitRegions),
    #[cfg(not(test))]
    CreateMap(P, i32, i32, u32, bool),
    FreeEffectRegions(*mut ee_render::gfx::effect_obj::EeGfxEffectRegions),
    CaptureSlope(u32, &'a GeTransformation, f32),
    RegisterTextureSet(*mut EeGeTerrainMesh, *mut c_void, &'a mut u32),
    WaterAndColors(*mut EeGeTerrainMesh, &'a mut ee_sim::terrain::TerrainField, u32, u32, u32, f32, &'a [[f32; 3]]),
    SightRecord(u32, u32, u64, u64, i32, i32, i32, u32, *const f32, u64, &'a ee_sim::terrain::TerrainField),
}

fn exec_map(cmd: MapCmd<'_>) {
    // SAFETY: live map, terrain mesh, and region objects owned by the world or caller
    unsafe {
        match cmd {
            MapCmd::FreeCombatRegions(ptr) => ee_combat_regions_free(ptr),
            #[cfg(not(test))]
            MapCmd::CreateMap(m, w, h, players, tiles) => crate::rts::map::create_map(m, w, h, players, tiles),
            MapCmd::FreeEffectRegions(ptr) => ee_gfx_effect_regions_free(ptr),
            MapCmd::CaptureSlope(kind, t, r) => ee_app_capture_slope(kind, t, r),
            MapCmd::RegisterTextureSet(mesh, textures, id) => {
                let _ = ee_ge_tm_register_texture_set_out(mesh, textures, id);
            }
            MapCmd::WaterAndColors(mesh, terrain, water_set, color_set, period, level, colors) => {
                ee_render::ge::tmobj::EeGeTerrainMesh::set_global_water_state(
                    mesh, terrain, water_set, color_set, period, level,
                );
                (*mesh).set_color_table(colors);
            }
            MapCmd::SightRecord(shape, kind, player, tile, index, tx, ty, value, args, m, terrain) => {
                ee_app_sight_record(shape, kind, player, tile, index, tx, ty, value, args, m, terrain);
            }
        }
    }
}

/// The map's unit regions freed (`ee_combat_regions_free(mUnitRegions)`; the pointer is set again after).
fn free_unit_regions(m: P) {
    let ptr = map_mut(m).unit_regions_handle() as *mut ee_sim::combat::regions::EeCombatUnitRegions;
    exec_map(MapCmd::FreeCombatRegions(ptr));
}

/// `gWorld.mMap` (0 before the world has one), from the world views.
pub(crate) fn world_map() -> P {
    // SAFETY: a read of the world's member (the C++'s read of it, from whichever thread read it)
    let t = crate::gamecpp::records::world_read();
    WorldView::global(&t).and_then(|w| w.map()).map_or(0, |m| m.handle() as P)
}

/// `gWorld.mNumPlayers`.
pub(crate) fn num_players() -> i64 {
    // SAFETY: as above
    let t = crate::gamecpp::records::world_read();
    WorldView::global(&t).map_or(0, |w| w.num_players() as i64)
}

/// `gWorld.mPlayers[gWorld.mCurrentPlayer]` (0: none).
pub(crate) fn local_player() -> P {
    // SAFETY: as above
    let t = crate::gamecpp::records::world_read();
    WorldView::global(&t).and_then(|w| w.current_player()).map_or(0, |p| p.handle() as P)
}

/// The player `player`'s `mSharedLOS`.
pub(crate) fn shared_los(player: P) -> bool {
    // SAFETY: a live player
    let t = crate::gamecpp::records::world_read();
    { PlayerView::of(&t, player as u64) }.is_some_and(|p| p.shared_los())
}

/// The map `m`'s records (`static_cast<EeUnitsRtsMapFields*>`, `<EeUnitsMapFields*>`).
pub(crate) fn map_rts(m: P) -> *mut EeUnitsRtsMapFields {
    // SAFETY: a live map
    let t = crate::gamecpp::records::world_read();
    { MapView::of(&t, m as u64) }.map_or(std::ptr::null_mut(), |v| v.rts().ptr() as *mut EeUnitsRtsMapFields)
}

/// The map `m`'s `GetTile((unsigned long)x, (unsigned long)y)` (0: off the map).
pub(crate) fn map_tile(m: P, x: i64, y: i64) -> P {
    // SAFETY: as above
    let t = crate::gamecpp::records::world_read();
    { MapView::of(&t, m as u64) }.and_then(|v| v.tile(x as u32 as i64, y as u32 as i64)).map_or(0, |k| k.handle() as P)
}

/// The unit `unit`'s `GetUnitClass()` (0: none).
pub(crate) fn unit_class(unit: P) -> P {
    // SAFETY: a live unit
    let t = crate::gamecpp::records::world_read();
    { UnitView::of(&t, unit as u64) }.and_then(|u| u.class()).map_or(0, |k| k.handle() as P)
}

/// A tile's unit cursor's current unit and next cursor (snapshot cursor over `Tile::units`).
pub(crate) fn node_unit(node: P) -> P {
    ee_sim::world::map::tile_cursor::unit(node as u64) as P
}

pub(crate) fn node_next(node: P) -> P {
    ee_sim::world::map::tile_cursor::next(node as u64) as P
}

/// `RTSMap::Create` (rts map.rs; the engine half of the map, folded into EEMap): the tile table and the flat mesh.
pub(crate) fn rts_create(m: P, width: i32, height: i32, players: u32, create_tiles: bool) {
    #[cfg(not(test))]
    exec_map(MapCmd::CreateMap(m, width, height, players, create_tiles));
    #[cfg(test)]
    {
        let _ = (m, width, height, players, create_tiles);
    }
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
    // SAFETY: a live tile
    let r = crate::gamecpp::records::world_read();
    { ee_sim::world::view::TileView::of(&r, t as u64) }.map_or(0, |k| k.visibility(player) as u32)
}

/// `tile->mUnits`: snapshot cursor over the tile's unit list (0: empty).
pub(crate) fn tile_first_node(t: P) -> P {
    if t == 0 {
        return 0;
    }
    ee_sim::world::map::tile_cursor::first(tile_ref(t)) as P
}

/// `tile->mTerrainType`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn tile_terrain_type(t: P) -> i32 {
    tile_ref(t).terrain_type() as i32
}

#[cfg_attr(test, allow(dead_code))]
fn player_vis(player: P) -> (usize, bool) {
    // SAFETY: a live player's record
    let r = &*super::records::pl_rts_mut(player);
    (r.mPlayerID as usize, r.mSeesAll)
}

/// `tile->IsVisibleTo(player)`: the player sees the tile now (its visibility above 0) or sees everything.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn tile_visible_to(t: P, player: P) -> bool {
    let (id, sees_all) = player_vis(player);
    tile_visibility(t, id) > 0 || sees_all
}

/// `player->IsAlly(other)`: the same player, or not its enemy.
pub(crate) fn player_is_ally(player: P, other: P) -> bool {
    other == player
        || super::records::pl_saved_mut(player).mEnemies[super::records::pl_rts_mut(other).mPlayerID as usize] == 0
}

/// `tile->IsSeenBy(player)`: the player explored the tile (its visibility above 1) or sees everything.
pub(crate) fn tile_seen_by(t: P, player: P) -> bool {
    let (id, sees_all) = player_vis(player);
    tile_visibility(t, id) > 1 || sees_all
}

/// `tile->mDoppelgangers`: the doppelgangers seen on the tile.
pub(crate) fn tile_doppelgangers<'a>(t: P) -> &'a [P] {
    if t == 0 {
        return &[];
    }
    tile_ref(t).doppelgangers()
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

/// The inline `GETransformation::Apply(const GEVector&, GEVector&)`, in its order of terms.
fn apply_vector(t: &GeTransformation, v: GeVector) -> GeVector {
    let m = &t.m;
    GeVector {
        x: v.z * m[0][2] + v.y * m[0][1] + v.x * m[0][0],
        y: v.x * m[1][0] + v.z * m[1][2] + v.y * m[1][1],
        z: v.x * m[2][0] + v.z * m[2][2] + v.y * m[2][1],
    }
}

/// `EEMap::GetGroundPoint` over the map's mesh: x and y kept, z the mesh's height there on a valid tile (the tile
/// under the point's floor), the point's own z off the map.
pub(crate) fn terrain_ground_point(terrain: &TerrainField, at: &Ge3DPoint) -> Ge3DPoint {
    let (x, y) = (um::floor_unsigned(at.x) as u32, um::floor_unsigned(at.y) as u32);
    let z = if terrain.is_valid_tile(x, y) { terrain.mesh_z(at.x, at.y) } else { at.z };
    Ge3DPoint { x: at.x, y: at.y, z }
}

/// The map's ground point under `at`.
pub(crate) fn ground_point(m: P, at: &Ge3DPoint) -> Ge3DPoint {
    terrain_ground_point(super::rast::terrain_of(m), at)
}

/// The world's map's ground point under `at` (`gWorld.mMap->GetGroundPoint`).
pub(crate) fn world_ground_point(at: &Ge3DPoint) -> Ge3DPoint {
    ground_point(super::map::world_map(), at)
}

/// The map's effect regions freed (`ee_gfx_effect_regions_free(mEffectRegions)`; the pointer is set again after).
fn free_effect_regions(m: P) {
    let ptr = map_mut(m).effect_regions_handle() as *mut ee_render::gfx::effect_obj::EeGfxEffectRegions;
    exec_map(MapCmd::FreeEffectRegions(ptr));
}

/// The map's terrain mesh's Rust object (`mTerrainMesh->GetRust()`).
fn mesh(m: P) -> *mut EeGeTerrainMesh {
    super::rast::mesh_of(m) as *mut EeGeTerrainMesh
}

#[derive(Clone, Copy)]
struct MeshRef(*mut EeGeTerrainMesh);

impl MeshRef {
    fn get(self, val: EeGeTmVal) -> u32 {
        // SAFETY: live terrain mesh
        super::rast::mesh_get(self.0, val) as u32
    }
}

/// `mTerrainMesh->GetTextureSetID(x, y)`.
fn texture_set_id(m: P, x: u32, y: u32) -> u32 {
    u32::from(super::rast::terrain_of(m).tile(x, y).texture_set_id)
}

/// `EETerrainTable::Get(id)->Load(*mTerrainMesh)` (`Unload` when not `load`).
pub(crate) fn terrain_mesh(m: P, id: i64, load: bool) {
    let tm = map_mut(m).terrain_mesh_handle() as *mut c_void;
    super::db_media::ee_gamecpp_db_terrain_mesh(db_media::terrain_get(id as i32) as *mut c_void, tm, load);
}

/// The unit and effect region tables made again for the map's size.
fn make_regions(m: P) {
    let size = rts(m).mSize;
    free_unit_regions(m);
    free_effect_regions(m);
    let unit_reg = ee_combat_regions_new(ceil_unsigned(size as f32 / 3.0) as u32, 3) as usize;
    let effect_reg = ee_gfx_effect_regions_new(ceil_unsigned(size as f32 / 10.0) as u32, 10) as usize;
    let map = map_mut(m);
    map.set_unit_regions_handle(unit_reg);
    map.set_effect_regions_handle(effect_reg);
}

/// `ClearU1955DC` (0x1225ef): the continent outlines' runs emptied (EESelectedGroup::ShowSelectionAreas).
pub fn ee_gamecpp_map_clear_runs(map: *mut c_void) {
    map_mut(map as P).tile_runs.clear();
}

/// `BuildAreaOutlines` (0x123e36): the runs emptied, then every edge of the `count` areas (`U2DRectangle<long>`s)
/// not covered by another area of the same continent, split on space maps into the runs on the continent
/// (ee_ge map_raise.rs area_outlines).
///
/// # Safety
/// `areas` and `continents` hold `count` entries.
pub fn ee_gamecpp_map_area_outlines(areas: &[[i32; 4]], continents: &[u16]) {
    let m = world_map();
    let count = areas.len().min(continents.len());
    map_mut(m).tile_runs.clear();
    if count == 0 {
        return;
    }
    let space = super::rast::terrain_of(m).is_space_map();
    let rects: Vec<ee_sim::terrain::raise::EeGeAreaRect> = areas[..count]
        .iter()
        .map(|a| ee_sim::terrain::raise::EeGeAreaRect { bottom: a[0], left: a[1], right: a[2], top: a[3] })
        .collect();
    ee_sim::terrain::raise::area_outlines(
        &rects,
        &continents[..count],
        space,
        &mut |x, y| ee_sim::astar::world_view::registered().region_id(x, y, 4),
        &mut |r| map_mut(m).tile_runs.push(EeMapTileRun { mStartX: r[0], mStartY: r[1], mEndX: r[2], mEndY: r[3] }),
    );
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
    // SAFETY: the map's mesh
    let water = MeshRef(mesh(m)).get(EeGeTmVal::GlobalWaterSetId);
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

/// EEMap::CreateTile: the next reserved tile at the height.
pub fn map_create_tile(m: P, height: f32) -> P {
    map_mut(m).take_next_tile(height).map_or(0, |(_, h)| h as P)
}

/// EEMap::ReserveTiles: the tiles and cleared per-tile visibility words, the old ones dropped.
pub fn map_reserve_tiles(m: P, count: u32) {
    map_mut(m).reserve_tiles(count as usize);
}

/// EEMap::SetPlayerCount: every tile's visibility words resized, the visibility kept.
pub fn map_set_player_count(m: P, players: u32) {
    map_mut(m).set_player_count(players as u32);
}

/// EEMap::GetTileCount (ee_app map.rs).
pub fn map_tile_count(m: P) -> u32 {
    tile_count(&dims(m))
}

/// EEMap::PlaceUnitOnGround: a placed unit dropped onto the ground at its position (camera objects excluded).
pub fn ee_gamecpp_map_place_on_ground(unit: *mut c_void) {
    let cx = unit as P;
    if crate::gamecpp::gameops_direct::un_tile_node(cx, &[], &[]) as usize == 0 {
        return;
    }
    // SAFETY: the class's record
    let kind = crate::gamecpp::records::uc_mut(super::map::unit_class(cx)).mUnitType;
    if kind != MP_TYPE_CAMERA_OBJECT {
        let mut t = GeTransformation::IDENTITY;
        crate::gamecpp::gameops_direct::cx_location(cx, &[ptr(&mut t)], &[]);
        let at = position(&t);
        // `EEComplexUnit::PlaceOnGround` at the point (ee_units cu_more.rs)
        #[cfg(not(test))]
        sys::ee_units_cu_more(
            EE_UNITS_CUM_DO_PLACE_ON_GROUND,
            unit as usize as u64,
            0,
            0,
            0,
            at.x,
            at.y,
            at.z,
            None,
            None,
        );
        #[cfg(test)]
        let _ = at;
    }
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

/// EEMap::GetTileLocation: the ground point at a tile's centre; false without the tile.
pub fn ee_gamecpp_map_tile_location(map: *mut c_void, x: i32, y: i32, out: *mut Ge3DPoint) -> bool {
    let m = map as P;
    if super::map::map_tile(m, x as i64, y as i64) == 0 {
        return false;
    }
    let px = x as f32 + 0.5;
    let py = y as f32 + 0.5;
    let z = super::rast::terrain_of(m).mesh_z(px, py);
    // SAFETY: the caller's point
    *super::records::at_head_mut(out as usize, 0) = Ge3DPoint::new(px, py, z);
    true
}

/// The ground's slope under a location along `offset` (0.65 ahead and behind, or to either side).
fn slope(m: P, t: &GeTransformation, offset: GeVector, back: GeVector, kind: u32) -> f32 {
    let mut front = position(t);
    let mut behind = front;
    let d = apply_vector(t, offset);
    front = Ge3DPoint::new(front.x + d.x, front.y + d.y, front.z + d.z);
    let front_ground = ground_point(m, &front);
    let d = apply_vector(t, back);
    behind = Ge3DPoint::new(behind.x + d.x, behind.y + d.y, behind.z + d.z);
    let back_ground = ground_point(m, &behind);
    let r = ee_ge_um_arccos((front_ground.z - back_ground.z) * MP_SLOPE_SCALE) - MP_QUARTER_TURN;
    // SAFETY: the location is the caller's
    exec_map(MapCmd::CaptureSlope(kind, t, r)); // MAPP (TEST ONLY)
    r
}

/// EEMap::GetTerrainPitch: from the ground heights 0.65 ahead of and behind the location.
pub fn ee_gamecpp_map_terrain_pitch(map: *mut c_void, t: *const GeTransformation) -> f32 {
    // SAFETY: the caller's transformation
    let t = super::records::at_head_mut(t as usize, 0);
    slope(map as P, t, GeVector::new(0.0, 0.65, 0.0), GeVector::new(0.0, -0.65, 0.0), 0)
}

/// EEMap::GetTerrainRoll: from the ground heights 0.65 to either side of the location.
pub fn ee_gamecpp_map_terrain_roll(map: *mut c_void, t: *const GeTransformation) -> f32 {
    // SAFETY: the caller's transformation
    let t = super::records::at_head_mut(t as usize, 0);
    slope(map as P, t, GeVector::new(0.65, 0.0, 0.0), GeVector::new(-0.65, 0.0, 0.0), 1)
}

/// EEMap::FogSeen (`pass` 0: what the player saw becomes explored), ExploreUnseen (1: the unexplored becomes explored)
/// and PrepareSave (2: the explored but unseen becomes unexplored for every player but 0, who then leave the
/// doppelganger manager): the whole map's sight pass (ee_units tile_sight.rs) in its capture scope.
pub fn ee_gamecpp_map_sight_pass(map: *mut c_void, pass: u32, player: *mut c_void) {
    // kSightFogSeen, kSightExploreUnseen, kSightPrepareSave (ee/EESightCapture.h; EEMap.cpp checks them)
    const KINDS: [u32; 3] = [15, 16, 17];
    crate::sight_capture::ee_app_sight_open_whole(KINDS[pass as usize], player);
    let world = crate::gamecpp::records::g_world() as u64;
    ee_sim::units::tile_sight_host::ee_units_tile_sight_map(world, map as u64, pass, player as u64);
    if pass == 2 {
        for i in 1..rts(map as P).mU19561C as usize {
            let player = crate::gamecpp::records::g_player(i) as *mut c_void;
            // SAFETY: a live player of the world, on the simulation thread
            #[cfg(not(test))]
            sys::ee_units_dm_body(ee_sim::units::dm_body::EE_UNITS_DM_DO_UNREGISTER_PLAYER, player, 0, 0, 0);
            #[cfg(test)]
            let _ = player;
        }
    }
    crate::sight_capture::ee_app_sight_close();
}

/// EEMap::Initialize: empty (no tiles or region tables), its random generator seeded, the terrain sets registered.
pub fn map_initialize(m: P) {
    fields(m).mU195650 = 0;
    // the original seeded the map's URandom (mRandom) with TMGetTime(); nothing read it, so the member is gone and
    // only the clock's read is kept
    let _ = ee_base::time::ee_time_get();
    let map_obj = map_mut(m);
    map_obj.set_unit_regions_handle(0);
    map_obj.set_effect_regions_handle(0);
    map_obj.clear_tiles();
    map_obj.fields.mChecksumCursor = 0;
    map_register_terrain_sets(m);
    fields(m).mMapCharacteristics = 0;
    // SAFETY: the map's mesh
    let water = MeshRef(mesh(m)).get(EeGeTmVal::GlobalWaterSetId);
    terrain_mesh(m, water as i64, true);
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
pub fn map_dump(m: P, file: P) {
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
            super::tile::tile_dump(tile, file, rts(m).mU19561C as u32);
            fwrite_bytes(file, b"\n");
        }
    }
}

/// EEMap::RegisterTerrainSets: every terrain's texture set and every terrain type's colour set registered with the
/// terrain mesh, then the water state and the colour table.
fn map_register_terrain_sets(m: P) {
    let mut colors: Vec<[f32; 3]> = Vec::new();
    let mut set: Vec<u32> = Vec::new();
    let mut water_set: u32 = 0;
    let mut id: u32 = 0;
    let terrains = db_media::terrains_len();
    for i in 0..terrains {
        let terrain = db_media::terrain_get(i as i32);
        let textures = if terrain != 0 {
            let tf = crate::gamecpp::records::terrain(terrain);
            ee_render::ge::game_hosts::tset_make(tf.mColumns as u32, tf.mRows as u32, tf.mTextureTileCoverage as u32)
        } else {
            std::ptr::null_mut()
        };
        // SAFETY: the map's mesh and the new texture set (or null)
        exec_map(MapCmd::RegisterTextureSet(mesh(m), textures, &mut id));
        if terrain != 0 {
            if crate::gamecpp::records::terrain(terrain).mIsWater {
                water_set = id;
            }
            db_media::ee_gamecpp_db_terrain_attach(terrain as *mut c_void, textures);
            db_media::terrain_set_texture_set_id(terrain, id as i32);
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
        id = super::rast::terrain_of_mut(m).register_color_set(&set).0;
        super::records::terrain_type(kind).mColorSetID = id as i32;
    }
    let count = db_media::terrain_color_count();
    for c in 0..count {
        if db_media::terrain_color_exists(c) {
            colors.push(db_media::terrain_color_at(c));
        }
    }
    let water = db_media::terrain_get(water_set as i32);
    let color_type = crate::gamecpp::records::terrain(water).mColorType;
    let color_set = terrain_type_color_set(color_type);
    let period = crate::gamecpp::records::terrain(water).mWaterAnimationPeriod as i64;
    let level = -(rts(m).mF1955F4 * (crate::gamecpp::records::terrain(water).mWaterDepth as f64 as f32));
    // SAFETY: the map's mesh and the colours
    exec_map(MapCmd::WaterAndColors(
        mesh(m),
        super::rast::terrain_of_mut(m),
        water_set,
        color_set as u32,
        period as u32,
        level,
        &colors,
    ));
}

// ---- the save's compound operations (EEMapSaveOperation)

/// TILE_SAVE: the tile at (x, y), if any, saved.
pub fn map_save_tile(m: P, file: P, x: i32, y: i32) -> i32 {
    let size = rts(m).mSize;
    let tile = map_rts_tile(m, size.wrapping_mul(y).wrapping_add(x) as i64);
    if tile == 0 {
        return 0;
    }
    super::tile::tile_save(tile, file, rts(m).mU19561C) as i32
}

/// PICK_DEFAULT: the load's default terrain (the map's base terrain when saved, made valid; else the default).
pub fn ee_gamecpp_map_pick_default(map: *mut c_void, default: *mut usize, saved: u8) -> i32 {
    let m = map as P;
    let d = if saved != 0 {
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
    };
    // SAFETY: the save context's member
    *super::records::at_head_mut(default as usize, 0) = d;
    0
}

/// TERRAIN_TYPE: the tile's terrain table (kept for TERRAIN_LOAD), whether there is one and its type.
pub fn ee_gamecpp_map_save_terrain_type(
    map: *mut c_void,
    terrain: *mut usize,
    x: i32,
    y: i32,
    io: *mut EeUnitsPlayerSaveIo,
) -> i32 {
    let m = map as P;
    let t = db_media::terrain_get(texture_set_id(m, x as u32, y as u32) as i32);
    let kind = if t != 0 { crate::gamecpp::records::terrain(t).mTerrainType as i64 } else { 0 };
    *super::records::ref_mut(terrain) = t;
    let io_ref = super::records::ref_mut(io);
    io_ref.b = (t != 0) as u8;
    io_ref.i = kind;
    0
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

// ---- TSGT (TEST ONLY)

/// The sight capture's record for the world's map, with the tile's index in the map's tile array (-1: not one of
/// them).
pub fn ee_gamecpp_map_sight_record(
    shape: u32,
    kind: u32,
    player: u64,
    tile: u64,
    tile_x: i32,
    tile_y: i32,
    value: u32,
    args: *const f32,
) {
    let m = super::map::world_map();
    if m == 0 {
        return;
    }
    let index = map_mut(m).array_index_of_handle(tile).map_or(-1, |i| i as i32);
    let terrain = super::rast::terrain_of(m);
    // SAFETY: the caller's arguments, the world's map
    exec_map(MapCmd::SightRecord(shape, kind, player, tile, index, tile_x, tile_y, value, args, m as u64, terrain));
}

// ---- the map's host for ee_app map.rs (was EEMapHostOp, EEMapHost, EEMapEdit)

fn terrain_type_color_set(color_type: i32) -> i64 {
    let t =
        ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::TerrainTypes, color_type as u32 as usize) as P;
    super::records::terrain_type(t).mColorSetID as i64
}

/// Direct Rust [`MapHost`] implementation for `EEMap`.
struct MapIoHost {
    map: P,
    player: P,
    tiles: PtrVec<[i32; 2]>,
}

impl MapIoHost {
    fn new(map: P, player: P) -> Self {
        Self { map, player, tiles: PtrVec::new() }
    }

    /// The map's terrain.
    fn field<'a>(&self) -> &'a mut TerrainField {
        super::rast::terrain_of_mut(self.map)
    }
}

impl MapHost for MapIoHost {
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
        super::tile::tile_checksum(tile, rts(self.map).mU19561C as u32)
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
    fn water_tile(&mut self, x: u32, y: u32) -> bool {
        self.field().is_water_tile(x, y)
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
    fn reference_tile(&mut self, x: u32, y: u32, on: bool) {
        if on {
            self.field().reference_tile(x, y)
        } else {
            self.field().dereference_tile(x, y)
        }
    }
    fn sight_enabled(&mut self) -> bool {
        crate::gamecpp::globals::get!(gSightUpdatesEnabled)
    }
    fn local_sees(&mut self, shared: bool) -> bool {
        let local = super::map::local_player();
        local == self.player
            || (shared
                && ee_sim::world::player_fields::allied_with(local as u64, self.player as u64)
                && (super::map::shared_los(local) as i64) != 0
                && (super::map::shared_los(self.player) as i64) != 0)
    }
    fn tiles_near(&mut self, x: f32, y: f32, radius: f32, out: &mut Vec<(i32, i32)>) {
        let point: [f32; 3] = [x, y, 0.0];
        self.tiles.clear();
        ee_units_uu_get_tiles_near_point(point, radius, core::ptr::from_mut(&mut self.tiles) as usize as u64);
        for &[tx, ty] in self.tiles.as_slice() {
            out.push((tx, ty));
        }
    }
    fn sight_at(&mut self, x: i32, y: i32, add: bool, shared: bool) {
        use ee_sim::units::tile_sight_host as ts;
        let scope = if shared && add {
            ts::EE_UNITS_SIGHT_PLAYER_ADD_SHARED
        } else if shared {
            ts::EE_UNITS_SIGHT_PLAYER_REMOVE_SHARED
        } else if add {
            ts::EE_UNITS_SIGHT_PLAYER_ADD_OWN
        } else {
            ts::EE_UNITS_SIGHT_PLAYER_REMOVE_OWN
        };
        ts::player_sight_at(scope, self.player as u64, x as i64, y as i64);
    }
    fn count_cell(&mut self, x: i32, y: i32, on: bool) {
        super::minimap::count_cell(x, y, on);
    }
}

/// One of the map's edits (0 the water, 1 the base terrain's fill, 2 the cliffs, 3 the flat cliffs, 4 a tile's
/// paint, 5 a rectangle's, 6 cliff color sets).
#[allow(clippy::too_many_arguments)]
pub fn ee_gamecpp_map_edit(map: *mut c_void, what: u32, a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) {
    let m = map as P;
    let dm = dims(m);
    let mut host = MapIoHost::new(m, 0);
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

/// EEMap::AddSight / RemoveSight's body (between their capture scopes): a player's own or shared sight of the
/// mesh-flagged tiles within a radius (ee_app map.rs).
pub fn ee_gamecpp_map_sight(
    map: *mut c_void,
    player: *mut c_void,
    x: f32,
    y: f32,
    radius: f32,
    shared: bool,
    add: bool,
) {
    let mut host = MapIoHost::new(map as P, player as P);
    app_map::sight(&mut host, x, y, radius, shared, add);
}

/// EEMap::ComputeChecksum: the next 64 x 64 window's tile and corner-height checksums, the window advanced (MAPK).
pub fn ee_gamecpp_map_checksum(map: *mut c_void) -> i32 {
    let m = map as P;
    let before = fields(m).mChecksumCursor;
    let dm = dims(m);
    let mut host = MapIoHost::new(m, 0);
    // SAFETY: the map's record (read and written by the checksum in place)
    let sum = app_map::compute_checksum(&mut host, &dm, &mut fields(m).mChecksumCursor);
    ee_app_capture_map_checksum(before, sum, fields(m).mChecksumCursor); // MAPK (TEST ONLY)
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_inline_apply_rotates_a_vector() {
        let t = GeTransformation::IDENTITY;
        assert_eq!(apply_vector(&t, GeVector::new(1.0, 2.0, 3.0)), GeVector::new(1.0, 2.0, 3.0));
    }
}
