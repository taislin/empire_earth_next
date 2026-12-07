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
use ee_render::ge::tmobj::{
    ee_ge_tm_closest_tile_line, ee_ge_tm_closest_tile_point, ee_ge_tm_get, ee_ge_tm_is_valid, ee_ge_tm_mesh_z,
    ee_ge_tm_register_color_set_out, ee_ge_tm_register_texture_set_out, ee_ge_tm_set_color_table, ee_ge_tm_tile,
    ee_ge_tm_tile_edit, EeGeTerrainMesh, EeGeTmVal,
};
use ee_render::ge::tmobj::{ee_ge_tm_is_space_tile, ee_ge_tm_point, ee_ge_tm_point_edit};
use ee_render::gfx::effect_obj::{ee_gfx_effect_regions_free, ee_gfx_effect_regions_new};
use ee_sim::app::map::{self as app_map, tile_count, EeAppMapDims, MapHost, Terrain};
use ee_sim::combat::regions::{ee_combat_regions_free, ee_combat_regions_new};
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
use super::{cptr, h, hd, hf, hp, pa, position, ptr, Owned, O, P};

/// `kUnitTypeCameraObject` (static_assert'd in EEEffectHost.cpp).
const MP_TYPE_CAMERA_OBJECT: u32 = 0x167;
/// `kSlopeScale` (0x441cf8: GetTerrainPitch / GetTerrainRoll).
const MP_SLOPE_SCALE: f32 = -0.769_230_8;
/// The pitch's and roll's quarter turn.
const MP_QUARTER_TURN: f32 = 1.570_796_4;

fn map_mut<'a>(m: P) -> &'a mut ee_sim::world::Map {
    // SAFETY: a live `Map` owned by `World`
    unsafe { crate::rts::map::map_mut(m) }
}

fn rts<'a>(m: P) -> &'a mut EeUnitsRtsMapFields {
    &mut map_mut(m).rts
}

fn fields<'a>(m: P) -> &'a mut EeUnitsMapFields {
    &mut map_mut(m).fields
}

/// The map's unit regions freed (`ee_combat_regions_free(mUnitRegions)`; the pointer is set again after).
fn free_unit_regions(m: P) {
    let ptr = map_mut(m).unit_regions_handle() as *mut ee_sim::combat::regions::EeCombatUnitRegions;
    // SAFETY: the map's table (Rust's) or null
    unsafe { ee_combat_regions_free(ptr) };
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
    unsafe { PlayerView::of(&t, player as u64) }.is_some_and(|p| p.shared_los())
}

/// The map `m`'s records (`static_cast<EeUnitsRtsMapFields*>`, `<EeUnitsMapFields*>`).
pub(crate) fn map_rts(m: P) -> *mut EeUnitsRtsMapFields {
    // SAFETY: a live map
    let t = crate::gamecpp::records::world_read();
    unsafe { MapView::of(&t, m as u64) }.map_or(std::ptr::null_mut(), |v| v.rts().ptr() as *mut EeUnitsRtsMapFields)
}

pub(crate) fn map_fields(m: P) -> *mut EeUnitsMapFields {
    // SAFETY: as above
    let t = crate::gamecpp::records::world_read();
    unsafe { MapView::of(&t, m as u64) }.map_or(std::ptr::null_mut(), |v| v.fields().ptr() as *mut EeUnitsMapFields)
}

/// The map `m`'s `GetTile((unsigned long)x, (unsigned long)y)` (0: off the map).
pub(crate) fn map_tile(m: P, x: i64, y: i64) -> P {
    // SAFETY: as above
    let t = crate::gamecpp::records::world_read();
    unsafe { MapView::of(&t, m as u64) }
        .and_then(|v| v.tile(x as u32 as i64, y as u32 as i64))
        .map_or(0, |k| k.handle() as P)
}

/// The unit `unit`'s `GetUnitClass()` (0: none).
pub(crate) fn unit_class(unit: P) -> P {
    // SAFETY: a live unit
    let t = crate::gamecpp::records::world_read();
    unsafe { UnitView::of(&t, unit as u64) }.and_then(|u| u.class()).map_or(0, |k| k.handle() as P)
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
    // SAFETY: the live map
    unsafe {
        crate::rts::map::create_map(m, width, height, players, create_tiles)
    }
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
    // SAFETY: a live `Tile`
    unsafe { &*(t as *const ee_sim::world::Tile) }
}

pub(crate) fn tile_height(t: P) -> f32 {
    tile_ref(t).height()
}

pub(crate) fn tile_set_terrain_type(t: P, kind: i32) {
    // SAFETY: a live `Tile`
    unsafe { (*(t as *mut ee_sim::world::Tile)).set_terrain_type(kind as i32) };
}

/// The tile `t`'s `GetVisibility(player)`.
pub(crate) fn tile_visibility(t: P, player: usize) -> u32 {
    // SAFETY: a live tile
    let r = crate::gamecpp::records::world_read();
    unsafe { ee_sim::world::view::TileView::of(&r, t as u64) }.map_or(0, |k| k.visibility(player) as u32)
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
    let r = unsafe { &*super::records::pl_rts(player) };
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
    // SAFETY: live players' records
    unsafe {
        other == player
            || (*super::records::pl_saved(player)).mEnemies[(*super::records::pl_rts(other)).mPlayerID as usize] == 0
    }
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

/// Reserves `count` zeroed tiles with cleared per-tile visibility words on `Map`.
#[cfg(not(test))]
pub(crate) fn map_new_tiles(m: P, count: usize) {
    map_mut(m).reserve_tiles(count);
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
pub(crate) fn mesh_ground_point(mesh: *const EeGeTerrainMesh, at: &Ge3DPoint) -> Ge3DPoint {
    let (x, y) = (um::floor_unsigned(at.x) as u32, um::floor_unsigned(at.y) as u32);
    // SAFETY: a live map's mesh
    let z = unsafe {
        if ee_ge_tm_is_valid(mesh, x, y, true) {
            ee_ge_tm_mesh_z(mesh, at.x, at.y)
        } else {
            at.z
        }
    };
    Ge3DPoint { x: at.x, y: at.y, z }
}

/// The map's ground point under `at`.
pub(crate) fn ground_point(m: P, at: &Ge3DPoint) -> Ge3DPoint {
    mesh_ground_point(super::rast::mesh_of(m), at)
}

/// The world's map's ground point under `at` (`gWorld.mMap->GetGroundPoint`).
pub(crate) fn world_ground_point(at: &Ge3DPoint) -> Ge3DPoint {
    ground_point(super::map::world_map(), at)
}

/// The map's effect regions freed (`ee_gfx_effect_regions_free(mEffectRegions)`; the pointer is set again after).
fn free_effect_regions(m: P) {
    let ptr = map_mut(m).effect_regions_handle() as *mut ee_render::gfx::effect_obj::EeGfxEffectRegions;
    // SAFETY: the map's table (or null)
    unsafe { ee_gfx_effect_regions_free(ptr) };
}

/// The map's terrain mesh's Rust object (`mTerrainMesh->GetRust()`).
fn mesh(m: P) -> *mut EeGeTerrainMesh {
    super::rast::mesh_of(m) as *mut EeGeTerrainMesh
}

/// `mTerrainMesh->GetTextureSetID(x, y)`.
fn texture_set_id(m: P, x: u32, y: u32) -> u32 {
    // SAFETY: the map's mesh and a tile of it
    u32::from(unsafe { (*ee_ge_tm_tile(mesh(m), x, y)).texture_set_id })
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
    // SAFETY: the map's live mesh
    let space = unsafe { ee_ge_tm_get(mesh(m), EeGeTmVal::SpaceTileCount) > 0 };
    let rects: Vec<ee_render::ge::map_raise::EeGeAreaRect> = areas[..count]
        .iter()
        .map(|a| ee_render::ge::map_raise::EeGeAreaRect { bottom: a[0], left: a[1], right: a[2], top: a[3] })
        .collect();
    ee_render::ge::map_raise::area_outlines(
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
pub fn ee_gamecpp_map_destroy(map: *mut c_void) {
    let m = map as P;
    free_unit_regions(m);
    free_effect_regions(m);
    h(O::MpDeleteTiles, m, &[]);
    // SAFETY: the map's mesh
    let water = unsafe { ee_ge_tm_get(mesh(m), EeGeTmVal::GlobalWaterSetId) };
    terrain_mesh(m, water as i64, false);
    let n = (rts(m).mSize.wrapping_add(1)) as u32;
    for x in 0..n {
        for y in 0..n {
            // SAFETY: the map's mesh
            if unsafe { ee_ge_tm_is_valid(mesh(m), x, y, true) }
                && db_media::terrain_get(texture_set_id(m, x, y) as i32) != 0
            {
                terrain_mesh(m, texture_set_id(m, x, y) as i64, false);
            }
        }
    }
}

/// EEMap::CreateTile: the next reserved tile at the height.
pub fn ee_gamecpp_map_create_tile(map: *mut c_void, height: f32) -> *mut c_void {
    map_mut(map as P)
        .take_next_tile(height)
        .map_or(std::ptr::null_mut(), |(_, h)| core::ptr::with_exposed_provenance_mut::<c_void>(h as usize))
}

/// EEMap::ReserveTiles: the tiles and cleared per-tile visibility words, the old ones dropped.
pub fn ee_gamecpp_map_reserve_tiles(map: *mut c_void, count: u32) {
    map_mut(map as P).reserve_tiles(count as usize);
}

/// EEMap::SetPlayerCount: every tile's visibility words resized, the visibility kept.
pub fn ee_gamecpp_map_set_player_count(map: *mut c_void, players: u32) {
    map_mut(map as P).set_player_count(players as u32);
}

/// EEMap::GetTileCount (ee_app map.rs).
pub fn ee_gamecpp_map_tile_count(map: *mut c_void) -> u32 {
    tile_count(&dims(map as P))
}

/// EEMap::PlaceUnitOnGround: a placed unit dropped onto the ground at its position (camera objects excluded).
pub fn ee_gamecpp_map_place_on_ground(unit: *mut c_void) {
    let cx = unit as P;
    if crate::gamecpp::gameops_direct::un_tile_node(cx, &[], &[]) as usize == 0 {
        return;
    }
    // SAFETY: the class's record
    let kind = unsafe { (*crate::gamecpp::records::uc_fields(super::map::unit_class(cx))).mUnitType };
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
pub fn ee_gamecpp_map_create_map(map: *mut c_void, width: i32, height: i32, players: u32) {
    let m = map as P;
    rts_create(m, width, height, players, true);
    make_regions(m);
    ee_gamecpp_map_edit(map, 1, 0, 0, 0, 0, 0, 0);
}

/// The 3D line through a screen point from the near to the far clipping plane (EEMap::GetScreenLine).
fn screen_line(at: Ge2DPoint) -> Ge3DLine {
    let scale = 1.0 / hd(O::MpViewHalfWidth, 0, &[], &[]);
    let xc = hd(O::MpViewXCenter, 0, &[], &[]);
    let yc = hd(O::MpViewYCenter, 0, &[], &[]);
    let point = Ge3DPoint::new((at.x - xc) * scale, -((at.y - yc) * scale), 0.0);
    let far_point = Ge3DPoint::new(point.x, point.y, 1.0);
    let mut near = Ge3DPoint::default();
    let mut far = Ge3DPoint::default();
    if h(O::MpOrthographic, 0, &[]) == 0 {
        let front = hd(O::MpViewFrontClip, 0, &[], &[]);
        hf(O::MpDenormalizePerspective, 0, &[cptr(&point), ptr(&mut near)], &[front]);
        let rear = hd(O::MpViewRearClip, 0, &[], &[]);
        hf(O::MpDenormalizePerspective, 0, &[cptr(&far_point), ptr(&mut far)], &[rear]);
    } else {
        h(O::MpDenormalizeOrthographic, 0, &[cptr(&point), ptr(&mut near)]);
        h(O::MpDenormalizeOrthographic, 0, &[cptr(&far_point), ptr(&mut far)]);
    }
    let mut line = Ge3DLine::default();
    h(O::MpLineDefine, 0, &[ptr(&mut line), cptr(&near), cptr(&far)]);
    line
}

/// EEMap::GetScreenLine.
pub fn ee_gamecpp_map_screen_line(at: *const Ge2DPoint, out: *mut Ge3DLine) {
    // SAFETY: the caller's point and line
    unsafe { *out = screen_line(*at) };
}

/// EEMap::GetTileAt: the tile under a screen point and its coordinates (in orthographic view, where the ray meets z 0).
pub fn ee_gamecpp_map_tile_at(map: *mut c_void, at: *const Ge2DPoint, x: *mut i32, y: *mut i32) -> *mut c_void {
    let m = map as P;
    // SAFETY: the caller's point
    let line = screen_line(unsafe { *at });
    if h(O::MpOrthographic, 0, &[]) != 0 {
        let mut distance = 0f32;
        let mut point = Ge3DPoint::default();
        if hf(O::MpLineSolveForZ, 0, &[cptr(&line), ptr(&mut distance), ptr(&mut point)], &[0.0]) == 0 {
            point = line.start;
        }
        // SAFETY: the map's mesh, the caller's coordinates
        unsafe { ee_ge_tm_closest_tile_point(mesh(m), &point, x, y) };
    } else {
        // SAFETY: as above
        unsafe { ee_ge_tm_closest_tile_line(mesh(m), &line, x, y) };
    }
    // SAFETY: the caller's coordinates
    let (tx, ty) = unsafe { (*x, *y) };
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
    let z = super::rast::mesh_z(super::rast::mesh_of(m), px, py);
    // SAFETY: the caller's point
    unsafe { *out = Ge3DPoint::new(px, py, z) };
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
    unsafe { ee_app_capture_slope(kind, t, r) }; // MAPP (TEST ONLY)
    r
}

/// EEMap::GetTerrainPitch: from the ground heights 0.65 ahead of and behind the location.
pub fn ee_gamecpp_map_terrain_pitch(map: *mut c_void, t: *const GeTransformation) -> f32 {
    // SAFETY: the caller's transformation
    let t = unsafe { &*t };
    slope(map as P, t, GeVector::new(0.0, 0.65, 0.0), GeVector::new(0.0, -0.65, 0.0), 0)
}

/// EEMap::GetTerrainRoll: from the ground heights 0.65 to either side of the location.
pub fn ee_gamecpp_map_terrain_roll(map: *mut c_void, t: *const GeTransformation) -> f32 {
    // SAFETY: the caller's transformation
    let t = unsafe { &*t };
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
pub fn ee_gamecpp_map_initialize(map: *mut c_void) {
    let m = map as P;
    fields(m).mU195650 = 0;
    // the original seeded the map's URandom (mRandom) with TMGetTime(); nothing read it, so the member is gone and
    // only the clock's read is kept
    let _ = ee_base::time::ee_time_get();
    let map_obj = map_mut(m);
    map_obj.set_unit_regions_handle(0);
    map_obj.set_effect_regions_handle(0);
    map_obj.clear_tiles();
    map_obj.fields.mChecksumCursor = 0;
    ee_gamecpp_map_register_terrain_sets(map);
    fields(m).mMapCharacteristics = 0;
    // SAFETY: the map's mesh
    let water = unsafe { ee_ge_tm_get(mesh(m), EeGeTmVal::GlobalWaterSetId) };
    terrain_mesh(m, water as i64, true);
}

/// EEMap::SetTileTerrain: a tile's texture set, the new terrain's textures loaded (the old one's unloaded first).
pub fn ee_gamecpp_map_set_tile_terrain(map: *mut c_void, x: i32, y: i32, set: i32, unload: bool) {
    let m = map as P;
    if unload {
        terrain_mesh(m, texture_set_id(m, x as u32, y as u32) as i64, false);
    }
    terrain_mesh(m, set as i64, true);
    let id = h(O::MpTerrainTextureSet, 0, &[set as i64]) as u32;
    // SAFETY: the map's mesh
    unsafe { ee_ge_tm_tile_edit(mesh(m), x as u32, y as u32, 3, id) };
}

/// EEMap::LoadTile: the next tile from the saved game (saves up to 0.46 also carry its terrain).
pub fn ee_gamecpp_map_load_tile(
    map: *mut c_void,
    major: u32,
    minor: u32,
    file: *mut c_void,
    x: i32,
    y: i32,
) -> *mut c_void {
    let m = map as P;
    let next = fields(m).mNextTile;
    let tile = map_tile_at(m, next as i64);
    fields(m).mNextTile = next.wrapping_add(1);
    if major == 0 && minor <= 0x2e {
        let mut terrain: u32 = 0;
        let mut model: u32 = 0;
        h(O::MpFileReadUlong, file as P, &[ptr(&mut terrain)]);
        h(O::MpFileReadUlong, file as P, &[ptr(&mut model)]);
        let terrain = terrain as i32;
        if db_media::terrain_get(terrain as i32) != 0 {
            let set = h(O::MpTerrainTextureSet, 0, &[terrain as i64]) as i32;
            ee_gamecpp_map_set_tile_terrain(map, x, y, set, true);
        } else {
            ee_gamecpp_map_set_tile_terrain(map, x, y, fields(m).mU195650 as i32, true);
        }
    }
    super::tile::ee_gamecpp_tile_load(tile as *mut c_void, major, minor, file, rts(m).mU19561C);
    tile as *mut c_void
}

/// EEMap::DumpOutOfSynch: every tile's state to the out-of-sync dump file.
pub fn ee_gamecpp_map_dump(map: *mut c_void, file: *mut c_void) {
    let m = map as P;
    h(O::MpDumpTitle, file as P, &[]);
    let size = rts(m).mSize;
    for y in 0..size {
        for x in 0..size {
            let tile = super::map::map_tile(m, x as i64, y as i64);
            if tile == 0 {
                continue;
            }
            h(O::MpDumpTileTitle, file as P, &[x as i64, y as i64]);
            super::tile::ee_gamecpp_tile_dump(
                tile as *const std::ffi::c_void,
                file as *mut std::ffi::c_void,
                rts(m).mU19561C as u32,
            );
            h(O::MpDumpNewLine, file as P, &[]);
        }
    }
}

/// EEMap::RegisterTerrainSets: every terrain's texture set and every terrain type's colour set registered with the
/// terrain mesh, then the water state and the colour table.
pub fn ee_gamecpp_map_register_terrain_sets(map: *mut c_void) {
    let m = map as P;
    let mut colors: Vec<[f32; 3]> = Vec::new();
    let mut set: Vec<u32> = Vec::new();
    let mut water_set: u32 = 0;
    let mut id: u32 = 0;
    let terrains = db_media::terrains_len();
    for i in 0..terrains {
        let terrain = db_media::terrain_get(i as i32);
        if terrain != 0 {
            let textures = hp(O::MpNewTextureSet, terrain, &[]);
            // SAFETY: the map's mesh and the new texture set
            unsafe { ee_ge_tm_register_texture_set_out(mesh(m), textures as *mut c_void, &mut id) };
            if (crate::gamecpp::records::terrain(terrain).mIsWater as i64) != 0 {
                water_set = id;
            }
            h(O::MpTerrainAttach, terrain, &[pa(textures)]);
            h(O::MpTerrainSetTextureSet, terrain, &[id as i64]);
        } else {
            // SAFETY: the map's mesh
            unsafe { ee_ge_tm_register_texture_set_out(mesh(m), std::ptr::null_mut(), &mut id) };
        }
    }
    let types = h(O::MpTypeCount, 0, &[]) as u32;
    for j in 0..types {
        let kind = hp(O::MpTypeGet, 0, &[j as i64]);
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
        // SAFETY: the map's mesh and the set's colours
        unsafe { ee_ge_tm_register_color_set_out(mesh(m), set.as_ptr(), set.len(), &mut id) };
        super::records::terrain_type(kind).mColorSetID = id as i32;
    }
    let count = db_media::terrain_color_count();
    for c in 0..count {
        if db_media::terrain_color_exists(c) {
            let mut color = [0f32; 3];
            h(O::MpColorAt, 0, &[c as i64, ptr(&mut color)]);
            colors.push(color);
        }
    }
    let water = db_media::terrain_get(water_set as i32);
    let color_set = h(O::MpTypeColorSet, 0, &[(crate::gamecpp::records::terrain(water).mColorType as i64)]);
    let period = crate::gamecpp::records::terrain(water).mWaterAnimationPeriod as i64;
    let level = -(rts(m).mF1955F4 * (crate::gamecpp::records::terrain(water).mWaterDepth as f64 as f32));
    // SAFETY: the map's mesh and the colours
    unsafe {
        ee_render::ge::tmobj::EeGeTerrainMesh::set_global_water_state(
            mesh(m),
            water_set,
            color_set as u32,
            period as u32,
            level,
        );
        ee_ge_tm_set_color_table(mesh(m), colors.as_ptr(), colors.len());
    }
}

// ---- the save's compound operations (EEMapSaveOperation)

/// TILE_SAVE: the tile at (x, y), if any, saved.
pub fn ee_gamecpp_map_save_tile(map: *mut c_void, file: *mut c_void, x: i32, y: i32) -> i32 {
    let m = map as P;
    let size = rts(m).mSize;
    let tile = map_rts_tile(m, size.wrapping_mul(y).wrapping_add(x) as i64);
    if tile == 0 {
        return 0;
    }
    super::tile::ee_gamecpp_tile_save(tile as *mut c_void, file, rts(m).mU19561C) as i32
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
    unsafe { *default = d };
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
    // SAFETY: the save context's member and the caller's io
    unsafe {
        *terrain = t;
        (*io).b = (t != 0) as u8;
        (*io).i = kind;
    }
    0
}

/// SET_TYPE (and the map host's SET_TERRAIN_TYPE): the tile's terrain type.
pub fn ee_gamecpp_map_set_terrain_type(map: *mut c_void, x: i32, y: i32, kind: i32) -> i32 {
    let tile = map_tile(map as P, x as i64, y as i64);
    super::tile::ee_gamecpp_tile_set_terrain_type(tile as *mut c_void, kind, x, y, map);
    0
}

/// SET_DEFAULT: the tile on the default terrain (its texture set, then its type).
pub fn ee_gamecpp_map_save_set_default(map: *mut c_void, default: usize, x: i32, y: i32) -> i32 {
    let set = h(O::MpTerrainTextureSetOf, default, &[]) as i32;
    ee_gamecpp_map_set_tile_terrain(map, x, y, set, false);
    ee_gamecpp_map_set_terrain_type(map, x, y, (crate::gamecpp::records::terrain(default).mTerrainType as i64) as i32)
}

/// FINISH: fresh region tables, the cliffs over the whole map.
pub fn ee_gamecpp_map_save_finish(map: *mut c_void) -> i32 {
    let m = map as P;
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
    let mesh = super::rast::mesh_of(m);
    // SAFETY: the caller's arguments, the world's map
    unsafe {
        ee_app_sight_record(shape, kind, player, tile, index, tile_x, tile_y, value, args, m as u64, mesh as *const _)
    };
}

// ---- the map's host for ee_app map.rs (was EEMapHostOp, EEMapHost, EEMapEdit)

/// Direct Rust [`MapHost`] implementation for `EEMap`.
struct MapIoHost {
    map: P,
    player: P,
    mesh: *mut EeGeTerrainMesh,
    tiles: Option<Owned>,
}

impl MapIoHost {
    fn new(map: P, player: P) -> Self {
        Self { map, player, mesh: super::rast::mesh_of(map).cast_mut(), tiles: None }
    }
}

impl MapHost for MapIoHost {
    fn tile(&mut self, x: i32, y: i32) -> bool {
        super::map::map_tile(self.map, x as i64, y as i64) != 0
    }
    fn terrain_type(&mut self, x: i32, y: i32) -> i32 {
        h(O::FxTileTerrainType, super::map::map_tile(self.map, x as i64, y as i64), &[]) as i32
    }
    fn set_terrain_type(&mut self, x: i32, y: i32, terrain_type: i32) {
        ee_gamecpp_map_set_terrain_type(self.map as *mut c_void, x, y, terrain_type);
    }
    fn set_tile_terrain(&mut self, x: i32, y: i32, texture_set: i32, unload: bool) {
        ee_gamecpp_map_set_tile_terrain(self.map as *mut c_void, x, y, texture_set, unload);
    }
    fn terrain(&mut self, id: i32) -> Terrain {
        let t = db_media::terrain_get(id);
        Terrain {
            texture_set: h(O::MpTerrainTextureSetOf, t, &[]) as i32,
            terrain_type: (crate::gamecpp::records::terrain(t).mTerrainType as i64) as i32,
            color_type: (crate::gamecpp::records::terrain(t).mColorType as i64) as i32,
        }
    }
    fn color_set(&mut self, color_type: i32) -> u32 {
        h(O::MpTypeColorSet, 0, &[color_type as i64]) as u32
    }
    fn cliff(&mut self, id: i32) -> (i32, i32) {
        let cliff = db_media::cliff_fields(id as u32).unwrap_or_default();
        (cliff.mFirstTerrain, cliff.mLastTerrain)
    }
    fn tile_checksum(&mut self, x: i32, y: i32) -> i32 {
        let tile = super::map::map_tile(self.map, x as i64, y as i64);
        super::tile::ee_gamecpp_tile_checksum(tile as *const std::ffi::c_void, rts(self.map).mU19561C as u32)
    }
    fn z(&mut self, x: u32, y: u32) -> f32 {
        unsafe { (*ee_ge_tm_point(self.mesh, x, y)).z }
    }
    fn normal(&mut self, x: u32, y: u32) -> GeVector {
        unsafe { *(*ee_ge_tm_point(self.mesh, x, y)).normal }
    }
    fn texture_set(&mut self, x: u32, y: u32) -> u32 {
        unsafe { (*ee_ge_tm_tile(self.mesh, x, y)).texture_set_id as u32 }
    }
    fn valid_tile(&mut self, x: u32, y: u32) -> bool {
        unsafe { ee_ge_tm_is_valid(self.mesh, x, y, true) }
    }
    fn valid_point(&mut self, x: u32, y: u32) -> bool {
        unsafe { ee_ge_tm_is_valid(self.mesh, x, y, false) }
    }
    fn water_tile(&mut self, x: u32, y: u32) -> bool {
        unsafe { (*ee_ge_tm_tile(self.mesh, x, y)).water_info & 0x7f != 0 }
    }
    fn space_tile(&mut self, x: u32, y: u32) -> bool {
        unsafe { ee_ge_tm_is_space_tile(self.mesh, x, y) }
    }
    fn set_color_set(&mut self, x: u32, y: u32, set: u32) {
        unsafe { ee_ge_tm_point_edit(self.mesh, x, y, 2, set, 0.0) }
    }
    fn set_water_color_set(&mut self, x: u32, y: u32) {
        unsafe { ee_ge_tm_point_edit(self.mesh, x, y, 3, 0, 0.0) }
    }
    fn reference_tile(&mut self, x: u32, y: u32, on: bool) {
        unsafe { ee_ge_tm_tile_edit(self.mesh, x, y, if on { 0 } else { 1 }, 0) }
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
        let tiles = self.tiles.get_or_insert_with(|| Owned::new(O::MpTileVecNew, O::MpTileVecDelete)).0;
        let point: [f32; 3] = [x, y, 0.0];
        h(O::MpTileVecClear, tiles, &[]);
        ee_units_uu_get_tiles_near_point(point, radius, tiles as u64);
        let data = hp(O::MpTileVecData, tiles, &[]) as *const i32;
        let count = h(O::MpTileVecSize, tiles, &[]) as i32;
        for i in 0..count.max(0) as usize {
            // SAFETY: vector data holds `count` coordinate pairs
            unsafe { out.push((*data.add(2 * i), *data.add(2 * i + 1))) };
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
    let sum = app_map::compute_checksum(&mut host, &dm, unsafe { &mut (*super::map::map_fields(m)).mChecksumCursor });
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
