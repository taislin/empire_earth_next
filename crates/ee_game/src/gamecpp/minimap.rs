//! The game's mini map object's own bodies in Rust (game core lane, round 9; was EEMiniMap.cpp): the dots of a
//! building image and of a unit, the Rust half's host (the local player's sight of the tiles, a tile's items, the
//! terrain colours: `EEMiniMapHostOp` whole), the constructor, the map's transformations, the unit layer, the redraws,
//! the recolour and the view trapezoid. The cells, their dots and pixels are ee_app minimap.rs (`crate::app`). Each
//! C++ call or member is a case of EEEffectHost.cpp's `EECore9OpB` chain (EEMiniMap.cpp's `EECore9OpB3`); the methods
//! forward here (`ee_gamecpp_minimap_*`).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::sync::Mutex;

#[cfg(not(test))]
use ee_base::math::types::GeRectangle;
use ee_base::math::types::GeVector;
use ee_render::ge::viewport::GeViewport;
#[cfg(not(test))]
use ee_render::gfx::effects::EeGfxColor;
use ee_render::gfx::ffi::ee_gfx_minimap_view;
use ee_sim::units::uu_ffi::ee_units_uu_cloaked_enemy;
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;

use crate::app::minimap::{EeAppMiniMap, EeAppMiniMapItem, MiniMapHost, TileSight};
#[cfg(not(test))]
use crate::app::world_capture::ee_app_capture_minimap_pixels;
#[cfg(not(test))]
use crate::rts::ge_direct as ge;
use crate::rts::minimap::EeRtsMiniMapFields;
#[cfg(not(test))]
use ee_render::dx7::surfobj::{
    ee_dx7sf_bytes_per_row, ee_dx7sf_clear, ee_dx7sf_copy_to, ee_dx7sf_lock, ee_dx7sf_memory, ee_dx7sf_unlock,
};
#[cfg(not(test))]
use ee_render::ge::texobj_tex::EeGeTexVal;
use ee_render::ge::texture_ffi::ee_ge_pack_color_float;
use ee_render::ge::tmobj::EeGeTerrainMesh;
use ee_sim::terrain::TerrainField;

use super::P;

// the constants (static_assert'd in EEMiniMap.cpp)
/// A class without a mini map colour.
const MM_NO_COLOR: i32 = 0x44;
/// `kUnitCategoryResource`, `kUnitTypeResForageBush`, `kUnitTypeAirport`.
const MM_CATEGORY_RESOURCE: u32 = 1;
const MM_TYPE_FORAGE_BUSH: u32 = 0x37;
const MM_TYPE_AIRPORT: u32 = 0x42;
/// `kResourceStone`, `kResourceGold`, `kResourceIron`.
const MM_RESOURCE_STONE: i32 = 4;
const MM_RESOURCE_GOLD: i32 = 5;
const MM_RESOURCE_IRON: i32 = 6;

/// The mini map's record (`EEMiniMap` is [`EeRtsMiniMapFields`] at offset 0: no vtable since the scenario/RTS lane's
/// round 5).
fn mini<'a>(mm: P) -> &'a mut EeRtsMiniMapFields {
    // SAFETY: a live mini map
    super::records::at_head_mut(mm, 0)
}

fn rust<'a>(mm: P) -> &'a mut EeAppMiniMap {
    // SAFETY: live mini map's Rust half
    super::records::at_head_mut(mini(mm).mRust as usize, 0)
}

/// A mini map lock entered (`Enter`) or left.
fn section(lock: *mut crate::rts::EeCxxTsSection, enter: bool) {
    let lock = lock as *const ee_base::ts::EeTsSection;
    // SAFETY: the mini map's live lock (an ee_base ts section)
    let sec = super::ts_section(lock as P);
    if enter {
        sec.enter(&ee_base::ts::PlatHost);
    } else {
        sec.leave(&ee_base::ts::PlatHost);
    }
}

fn class_fields<'a>(uc: P) -> &'a EeUnitsUnitClassFields {
    // SAFETY: a live unit class's record
    crate::gamecpp::records::uc(uc)
}

fn player_id(pl: P) -> u32 {
    // SAFETY: a live player's record
    crate::gamecpp::records::pl_rts_mut(pl).mPlayerID
}

fn pack_a4r4g4b4(c: ee_base::records::GeColor) -> u16 {
    ee_ge_pack_color_float(2, c.red, c.green, c.blue, 1.0) as u16
}

fn pack_table_color(idx: i32, table_col: u32) -> u16 {
    let mut c = [0.0f32; 3];
    ee_data::tables::ee_data_player_color(idx as u32 as usize, table_col, &mut c);
    ee_ge_pack_color_float(2, c[0], c[1], c[2], 1.0) as u16
}

fn pack_player_color_kind(pl: P, shade: bool) -> u16 {
    let o = super::pobj(pl);
    let c = if shade { o.mShadeColor } else { o.mColor };
    pack_a4r4g4b4(c)
}

fn pack_player_shade(pl: P) -> u16 {
    pack_player_color_kind(pl, true)
}

fn pack_player_color(pl: P) -> u16 {
    pack_player_color_kind(pl, false)
}

#[cfg(not(test))]
fn tex_surface(tex: *mut c_void) -> P {
    super::db_media::tex_get(tex as P, EeGeTexVal::Surface) as P
}

/// A resource whose dot hides the units' dots after it: a forage bush, iron, gold or stone.
fn hides_units(category: u32, unit_type: u32, resource: i32) -> bool {
    category == MM_CATEGORY_RESOURCE
        && (unit_type == MM_TYPE_FORAGE_BUSH
            || resource == MM_RESOURCE_IRON
            || resource == MM_RESOURCE_GOLD
            || resource == MM_RESOURCE_STONE)
}

/// A building image's dot: gaia's in its class colour, others' in the owner's shade; a resource heading the cell keeps
/// the units' dots after it (a wall's facing for its next three segments).
fn building_item(d: P, wall: bool) -> EeAppMiniMapItem {
    let unit = crate::gamecpp::records::dop::unit(d);
    let (class, cx) = crate::gamecpp::records::with_units(|units| {
        let u = units.get_by_handle(unit as u64).expect("live unit");
        (crate::gamecpp::records::class_handle(u.unit.mUnitClass), units.handle_of_opt(u.unit.mComplexUnit) as P)
    });
    let c = *class_fields(class);
    let mut item = EeAppMiniMapItem { shown: c.mMiniMapColor != MM_NO_COLOR, ..Default::default() };
    if item.shown {
        let pl = crate::gamecpp::records::dop::player(d);
        let id = player_id(pl);
        let color = if id == 0 { pack_table_color(c.mMiniMapColor, 2) } else { pack_player_shade(pl) };
        item.player = id as u16;
        item.color = color;
        item.flag = hides_units(c.mCategory, c.mUnitType, c.mResourceType) as i32;
    }
    item.tile_size = c.mTileSize;
    item.wall = wall;
    if wall {
        item.facing = crate::gamecpp::records::with_unit(cx, |u| u.complex.mFacing as i32);
    }
    item
}

/// A unit's dot (none for a class without a mini map colour or another player's foundation): gaia's in its class
/// colour, others' in the owner's.
fn unit_item(u: P) -> EeAppMiniMapItem {
    let (cls, resource, cx, tile_x, tile_y) = crate::gamecpp::records::with_units(|units| {
        let unit = units.get_by_handle(u as u64).expect("live unit");
        (
            crate::gamecpp::records::class_handle(unit.unit.mUnitClass),
            unit.unit.mResourceType as i32,
            units.handle_of_opt(unit.unit.mComplexUnit) as P,
            unit.rts.mTileX,
            unit.rts.mTileY,
        )
    });
    let c = *class_fields(cls);
    let pl = crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize;
    let mut item = EeAppMiniMapItem {
        shown: c.mMiniMapColor != MM_NO_COLOR
            && !(cx != 0
                && super::records::with_unit(cx, |u| u.complex.mIsFoundation)
                && pl != crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize),
        ..Default::default()
    };
    if item.shown {
        let id = player_id(pl);
        let color = if id == 0 { pack_table_color(c.mMiniMapColor, 1) } else { pack_player_color(pl) };
        item.player = id as u16;
        item.color = color;
        item.flag = hides_units(c.mCategory, c.mUnitType, resource) as i32;
    }
    item.tile_size = c.mTileSize;
    item.unit = true;
    item.x = tile_x;
    item.y = tile_y;
    item
}

/// Direct Rust [`MiniMapHost`] implementation for `EEMiniMap`.
struct MiniMapIoHost {
    /// the world's map (its terrain) and its terrain mesh (the colour table); 0 and null outside a game
    map: usize,
    mesh: *mut EeGeTerrainMesh,
}

impl MiniMapIoHost {
    fn new() -> Self {
        let map = super::map::world_map();
        let mesh = if map != 0 { super::rast::mesh_of(map).cast_mut() } else { std::ptr::null_mut() };
        Self { map, mesh }
    }

    fn terrain(&self) -> &'static TerrainField {
        super::rast::terrain_of(self.map)
    }
}

impl MiniMapHost for MiniMapIoHost {
    fn unit_shown(&mut self, x: i32, y: i32) -> bool {
        let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
        tile == 0 || super::map::tile_seen_by(tile, player) || super::globals::get!(gFreeCamera)
    }
    fn tile_sight(&mut self, x: i32, y: i32) -> Option<TileSight> {
        let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
        if tile == 0 {
            return None;
        }
        let seen = super::map::tile_seen_by(tile, player) || super::globals::get!(gFreeCamera);
        let visible = !seen && super::map::tile_visible_to(tile, player);
        // SAFETY: the player's record
        let sees_all = crate::gamecpp::records::pl_rts_mut(player).mSeesAll;
        let all = sees_all || super::globals::get!(gFreeCamera);
        let visibility = super::map::tile_visibility(tile, player_id(player) as usize);
        Some(TileSight { seen, visible, all, visibility })
    }
    fn tile_items(&mut self, x: i32, y: i32, out: &mut Vec<EeAppMiniMapItem>) {
        let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
        if tile == 0 {
            return;
        }
        for &d in super::map::tile_doppelgangers(tile) {
            if player == crate::gamecpp::records::dop::viewer(d)
                && (!crate::gamecpp::records::dop::is_complex(d) || crate::gamecpp::records::dop::tile(d) == tile)
            {
                let unit = crate::gamecpp::records::dop::unit(d);
                let cls = crate::gamecpp::records::unit_class(unit);
                let airport = class_fields(cls).mUnitType == MM_TYPE_AIRPORT;
                out.push(building_item(d, airport));
            }
        }
        let mut node = crate::gamecpp::gameops_direct::tile_units(tile, &[], &[]) as usize;
        while node != 0 {
            let unit = super::map::node_unit(node);
            let (hit_points, tx, ty) =
                crate::gamecpp::records::with_unit(unit, |u| (u.unit.mHitPoints, u.rts.mTileX, u.rts.mTileY));
            if hit_points != 0 && tx == x && ty == y && ee_units_uu_cloaked_enemy(unit as u64, player as u64) == 0 {
                out.push(unit_item(unit));
            }
            node = super::map::node_next(node);
        }
    }
    fn terrain_color(&mut self, id: u32) -> [f32; 3] {
        let c = super::db_media::terrain_color(id as i32);
        [c.red, c.green, c.blue]
    }
    fn valid_point(&mut self, x: u32, y: u32) -> bool {
        self.terrain().is_valid_point(x, y)
    }
    fn valid_tile(&mut self, x: u32, y: u32) -> bool {
        self.terrain().is_valid_tile(x, y)
    }
    fn texture_set(&mut self, x: u32, y: u32) -> u32 {
        self.terrain().tile(x, y).texture_set_id as u32
    }
    fn vertex_color(&mut self, x: u32, y: u32) -> [f32; 3] {
        // SAFETY: the world's map's live mesh
        super::records::at_head_mut::<ee_render::ge::tmobj::EeGeTerrainMesh>(self.mesh as P, 0).vertex_color(
            self.terrain(),
            x,
            y,
        )
    }
    fn normal(&mut self, x: u32, y: u32) -> GeVector {
        *self.terrain().point(x, y).normal.expect("a quantized normal")
    }
}

/// `gMiniMapLight`: the terrain light (each mini map's constructor sets it to (0, 1.5, 1) normalized).
static LIGHT: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

/// Frees an `EeAppMiniMap` allocated by [`ee_gamecpp_minimap_construct`].
#[cfg_attr(test, allow(dead_code))] // its callers, app_direct_ops, are not in the test build
pub(crate) fn free_rust(p: *mut EeAppMiniMap) {
    if !p.is_null() {
        drop(super::take_boxed::<EeAppMiniMap>(p as P));
    }
}

/// One of the Rust half's bodies (0 CountCellOff, 1 CountCellOn, 2 RedrawCell, 3 Redraw, 4 AddDoppelganger,
/// 5 RemoveDoppelganger, 6 MoveUnit).
fn call(mm: P, what: u32, item: Option<&EeAppMiniMapItem>, x: i32, y: i32, x2: i32, y2: i32) {
    let mut h = MiniMapIoHost::new();
    let m = rust(mm);
    match what {
        0 | 1 => m.count_cell(&mut h, x, y, what == 1),
        2 => m.redraw_cell(&mut h, x, y),
        3 => {
            m.width = x;
            m.height = y;
            m.redraw(&mut h);
        }
        4 | 5 => m.building(&mut h, item.expect("building item"), x, y, what == 4),
        _ => m.move_unit(&mut h, item.expect("unit item"), x, y, x2, y2),
    }
}

// ---- the methods

/// EEMiniMap's constructor's body: the Rust half, the map attached if given, the terrain light.
pub fn ee_gamecpp_minimap_construct(mm: *mut c_void, map: *mut c_void) {
    let mm = mm as P;
    let t = mini(mm);
    t.mRust = Box::into_raw(Box::default());
    t.mB12184 = false;
    t.mB12185 = false;
    if map.is_null() {
        t.mL12174 = std::ptr::null_mut();
        t.mL12178 = 0;
        t.mL1217C = 0;
        t.mL12180 = 0;
    } else {
        ee_gamecpp_minimap_set_map(mm as *mut c_void, map);
    }
    let mut light = GeVector { x: 0.0, y: 1.5, z: 1.0 };
    light.normalize();
    *LIGHT.lock().unwrap() = [light.x, light.y, light.z];
}

/// AddDoppelganger (4) and RemoveDoppelganger (5): a building image's dot (a wall's next three segments too).
pub fn ee_gamecpp_minimap_doppelganger(mm: *mut c_void, d: *mut c_void, x: i32, y: i32, wall: bool, add: bool) {
    let item = building_item(d as P, wall);
    call(mm as P, if add { 4 } else { 5 }, Some(&item), x, y, 0, 0);
}

/// MoveUnit: a unit's dot between cells (-10000: off the map).
pub fn ee_gamecpp_minimap_move_unit(mm: *mut c_void, unit: *mut c_void, ox: i32, oy: i32, x: i32, y: i32) {
    let item = unit_item(unit as P);
    call(mm as P, 6, Some(&item), ox, oy, x, y);
}

/// CountCellOff (0) and CountCellOn (1).
pub fn ee_gamecpp_minimap_count_cell(mm: *mut c_void, x: i32, y: i32, on: bool) {
    call(mm as P, on as u32, None, x, y, 0, 0);
}

#[cfg(not(test))]
enum MmSurfCmd {
    BlitUnit(P),
    LockUnit(P),
    ClearUnit(P),
    RedrawTerrain(P, i32, i32, i32, i32, GeVector),
}

#[cfg(not(test))]
fn exec_mm_surf(cmd: MmSurfCmd) {
    // SAFETY: live DX7 minimap surfaces and mini map's Rust half
    unsafe {
        match cmd {
            MmSurfCmd::BlitUnit(m) => {
                let r = GeRectangle { left: 0.0, right: 64.0, top: 0.0, bottom: 64.0 };
                let unit_sf = ge::sf(mini(m).mUnitSurface as usize);
                let dst = tex_surface(mini(m).mWorldTexture.cast());
                ee_dx7sf_unlock(unit_sf);
                ee_dx7sf_copy_to(
                    unit_sf,
                    dst as *mut c_void,
                    &r as *const GeRectangle as *const f32,
                    &r as *const GeRectangle as *const f32,
                    false,
                );
            }
            MmSurfCmd::LockUnit(m) => {
                let unit_sf = ge::sf(mini(m).mUnitSurface as usize);
                ee_dx7sf_lock(unit_sf);
                let pixels = ee_dx7sf_memory(unit_sf) as *mut u16;
                let per_row = (ee_dx7sf_bytes_per_row(unit_sf) as i32) >> 1;
                mini(m).mPixels = pixels;
                mini(m).mPixelsPerRow = per_row;
                let r = rust(m);
                r.pixels = pixels;
                r.pitch = per_row;
            }
            MmSurfCmd::ClearUnit(m) => {
                let unit_sf = ge::sf(mini(m).mUnitSurface as usize);
                let black = EeGfxColor { red: 0.0, green: 0.0, blue: 0.0 };
                ee_dx7sf_unlock(unit_sf);
                ee_dx7sf_clear(unit_sf, core::ptr::null(), &black as *const EeGfxColor as *const f32, 1.0);
            }
            MmSurfCmd::RedrawTerrain(m, left, right, bottom, top, light) => {
                let sf = ge::sf(tex_surface(mini(m).mTerrainTexture.cast()));
                let mut host = MiniMapIoHost::new();
                ee_dx7sf_lock(sf);
                let bits = ee_dx7sf_memory(sf) as *mut u16;
                let pitch = (ee_dx7sf_bytes_per_row(sf) as u32) >> 1;
                if top > bottom && right > left {
                    let slice = std::slice::from_raw_parts_mut(bits, pitch as usize * top as usize);
                    rust(m).redraw_pixels(&mut host, light, slice, pitch as usize, left, right, bottom, top);
                }
                ee_app_capture_minimap_pixels(left, right, bottom, top, bits, pitch); // MMPX (TEST ONLY)
                ee_dx7sf_unlock(sf);
            }
        }
    }
}

/// UpdateWorldTexture: the 64 x 64 unit layer copied into the world texture and locked again.
pub fn ee_gamecpp_minimap_update_world_texture(mm: *mut c_void) {
    #[cfg(not(test))]
    exec_mm_surf(MmSurfCmd::BlitUnit(mm as P));
    ee_gamecpp_minimap_lock_unit_layer(mm);
}

/// LockUnitLayer: the unit layer locked, its pixels to the Rust half.
pub fn ee_gamecpp_minimap_lock_unit_layer(mm: *mut c_void) {
    #[cfg(not(test))]
    exec_mm_surf(MmSurfCmd::LockUnit(mm as P));
    #[cfg(test)]
    let _ = mm;
}

/// SetMap: the map/pixel and map/cell transformations (rotated 45 degrees, centred), the map size of one pixel, the
/// mini map redrawn (ee_gfx minimap.rs).
pub fn ee_gamecpp_minimap_set_map(mm: *mut c_void, map: *mut c_void) {
    let m = mm as P;
    let mm_ = mini(m);
    mm_.mL12174 = map.cast();
    let r = *super::map::rts(map as P);
    let t = ee_render::gfx::minimap::transforms(r.mL195610 as i32, r.mL195614 as i32, r.mSize as i32);
    mm_.mMapToPixel = t.map_to_pixel;
    mm_.mPixelToMap = t.pixel_to_map;
    mm_.mMapToCell = t.map_to_cell;
    mm_.mCellToMap = t.cell_to_map;
    mm_.mL12178 = t.pixel_width as i32;
    mm_.mL1217C = t.pixel_height as i32;
    let r = rust(m);
    r.map_to_pixel = mm_.mMapToPixel;
    r.pixel_to_map = mm_.mPixelToMap;
    r.map_to_cell = mm_.mMapToCell;
    r.pixel_width = mm_.mL12178;
    r.pixel_height = mm_.mL1217C;
    #[cfg(not(test))]
    crate::screens::mini_map_calls::ffi::ee_screens_mm_update(m);
    ee_gamecpp_minimap_lock_unit_layer(mm);
}

/// Redraw: the unit layer and every dot cleared, every tile's sight and contents read again (ee_app minimap.rs).
pub fn ee_gamecpp_minimap_redraw(mm: *mut c_void) {
    let m = mm as P;
    let map = super::map::world_map();
    if map == 0 {
        return;
    }
    #[cfg(not(test))]
    exec_mm_surf(MmSurfCmd::ClearUnit(m));
    ee_gamecpp_minimap_lock_unit_layer(mm);
    let r = *super::map::rts(map);
    call(m, 3, None, r.mL195614, r.mL195610, 0, 0);
}

/// Recolor: every player's dots in their current colours (units in the player colour, buildings in the shade).
pub fn ee_gamecpp_minimap_recolor(mm: *mut c_void) {
    let mut units = [0u16; 17];
    let mut colors = [0u16; 17];
    let players = super::map::num_players() as u32;
    for i in 0..players as usize {
        units[i] = pack_player_color(crate::gamecpp::records::g_player(i));
        colors[i] = pack_player_shade(crate::gamecpp::records::g_player(i));
    }
    rust(mm as P).recolor(&units, &colors);
}

/// Refresh: the camera's view trapezoid on the mini map (ee_gfx minimap.rs).
pub fn ee_gamecpp_minimap_refresh(mm: *mut c_void) {
    let m = mm as P;
    let viewport = super::rast::game_viewport() as *const GeViewport;
    let orthographic = super::global_objects::with_pref(|p| p.mB5D6);
    let mm_ = mini(m);
    // SAFETY: the viewport and the mini map's map/pixel transformation
    let view = ee_gfx_minimap_view(super::records::at_head_mut(viewport as usize, 0), orthographic, &mm_.mMapToPixel);
    [mm_.mCorner0, mm_.mCorner1, mm_.mCorner2, mm_.mCorner3] = view.corners;
}

/// `RefreshView`: Refresh when a map is attached (were EEMiniMap.cpp's body and the camera host's case).
pub fn refresh_view(mm: *mut c_void) {
    if !mini(mm as P).mL12174.is_null() {
        ee_gamecpp_minimap_refresh(mm);
    }
}

/// `gMiniMap->mViewingPlayer = player`.
pub(crate) fn set_viewer(player: P) {
    mini(world() as P).mViewingPlayer = player as *mut _;
}

/// `gMiniMap`.
fn world() -> *mut c_void {
    super::globals::get!(gMiniMap) as *mut c_void
}

// ---- the screens' mini map calls (were EEScreens.cpp's and EEUserInterface.cpp's shims)

/// `gMiniMap`.
pub fn ee_screenscpp_mini_map() -> usize {
    world() as usize
}

/// `gMiniMap->Refresh()`.
pub fn ee_screenscpp_mini_map_refresh() {
    ee_gamecpp_minimap_refresh(world());
}

/// `gMiniMap->RedrawAll()`.
pub fn ee_screenscpp_mini_map_redraw_all() {
    ee_gamecpp_minimap_redraw_all(world());
}

/// `gMiniMap->Redraw()`.
pub fn ee_screenscpp_mini_map_redraw() {
    ee_gamecpp_minimap_redraw(world());
}

/// `gMiniMap->CountCellOn` / `CountCellOff` (the map host's COUNT_CELL).
pub fn count_cell(x: i32, y: i32, on: bool) {
    ee_gamecpp_minimap_count_cell(world(), x, y, on);
}

/// RedrawAll: every terrain pixel recomputed, the terrain texture flagged changed.
pub fn ee_gamecpp_minimap_redraw_all(mm: *mut c_void) {
    let m = mm as P;
    section(mini(m).mTerrainCriticalSection, true);
    ee_gamecpp_minimap_redraw_pixels(mm, 0, 0x80, 0, 0x80);
    mini(m).mB12184 = true;
    section(mini(m).mTerrainCriticalSection, false);
}

/// RedrawRect: the terrain pixels covering a map rectangle recomputed, the texture flagged changed.
pub fn ee_gamecpp_minimap_redraw_rect(mm: *mut c_void, left: i32, right: i32, bottom: i32, top: i32) {
    let m = mm as P;
    section(mini(m).mTerrainCriticalSection, true);
    let r = rust(m).pixel_rect(left, right, bottom, top);
    ee_gamecpp_minimap_redraw_pixels(mm, r[0], r[1], r[2], r[3]);
    mini(m).mB12184 = true;
    section(mini(m).mTerrainCriticalSection, false);
}

/// RedrawPixels: each pixel's terrain colour in a texture rectangle (ee_app minimap.rs), MMPX's record.
pub fn ee_gamecpp_minimap_redraw_pixels(mm: *mut c_void, left: i32, right: i32, bottom: i32, top: i32) {
    #[cfg(not(test))]
    {
        let m = mm as P;
        let l = *LIGHT.lock().unwrap();
        let light = GeVector { x: l[0], y: l[1], z: l[2] };
        exec_mm_surf(MmSurfCmd::RedrawTerrain(m, left, right, bottom, top, light));
    }
    #[cfg(test)]
    let _ = (mm, left, right, bottom, top);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resources_that_hide_the_units() {
        assert!(hides_units(1, 0x37, 0));
        assert!(hides_units(1, 0, 6));
        assert!(hides_units(1, 0, 4));
        assert!(!hides_units(1, 0, 2));
        assert!(!hides_units(2, 0x37, 6));
    }
}
