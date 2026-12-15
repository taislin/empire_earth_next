//! The game's mini map object's own bodies in Rust (game core lane, round 9; was EEMiniMap.cpp): the dots of a
//! building image and of a unit, the Rust half's host (the local player's sight of the tiles, a tile's items, the
//! terrain colours: `EEMiniMapHostOp` whole), the constructor, the map's transformations, the unit layer, the redraws,
//! the recolour and the view trapezoid. The cells, their dots and pixels are ee_app minimap.rs (`crate::app`). Each
//! C++ call or member is a case of EEEffectHost.cpp's `EECore9OpB` chain (EEMiniMap.cpp's `EECore9OpB3`); the methods
//! forward here (`ee_gamecpp_minimap_*`).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use ee_base::math::types::GeVector;
use ee_render::gfx::ffi::ee_gfx_minimap_view;

use crate::app::minimap::{EeAppMiniMapItem, MiniMapHost, TileSight};
#[cfg(not(test))]
use crate::app::world_capture::ee_app_capture_minimap_pixels;
use crate::rts::minimap::{with_map, with_map_mut};
use ee_sim::app::minimap::{pack_a4r4g4b4, CellVisibility, Dot, Snapshot};
use ee_sim::terrain::TerrainField;
use ee_sim::units::obj_fields::DoppelgangerView;
use ee_sim::world::camera_targets::CameraTargets;

use super::P;

use super::records::PublishedWorld;

fn item(world: &ee_sim::World, handle: P, dot: Dot, player: P, cell: [i32; 2]) -> Option<Snapshot> {
    let unit = world.units().get_by_handle(handle as u64).expect("live mini map item");
    if matches!(dot, Dot::Unit)
        && (unit.unit.mHitPoints == 0
            || [unit.rts.mTileX, unit.rts.mTileY] != cell
            || ee_sim::units::uu_reads::cloaked_enemy_in(world, unit, player as u64))
    {
        return None;
    }
    Some(Snapshot::read(world, unit, dot).expect("live mini map item"))
}

fn tile_sight(visibility: u32, sees_all: bool, camera: &CameraTargets) -> TileSight {
    let all = sees_all || camera.free();
    let seen = all || visibility > 1;
    TileSight { seen, visible: !seen && visibility > 0, all, visibility }
}

/// Direct Rust [`MiniMapHost`] implementation for `EEMiniMap`.
struct MiniMapIoHost<'a> {
    owner: Option<&'static crate::sim_world::WorldCell>,
    camera: &'a CameraTargets,
    /// the world's map (its terrain, and its terrain render state's colour table); 0 outside a game
    map: P,
    player: P,
}

impl<'a> MiniMapIoHost<'a> {
    fn new(world: &PublishedWorld, camera: &'a CameraTargets) -> Self {
        // The tile walk cannot replace the world. Reacquire both handles on
        // each pass so a player change or a map reload takes effect together.
        Self { owner: world.owner, map: world.map, player: world.current(), camera }
    }

    fn terrain(&self) -> &TerrainField {
        super::rast::terrain_of(self.map)
    }
}

impl CellVisibility for MiniMapIoHost<'_> {
    fn unit_shown(&mut self, x: i32, y: i32) -> bool {
        let player = self.player;
        let tile = super::map::map_tile(self.map, i64::from(x), i64::from(y));
        tile == 0 || super::map::tile_seen_by(tile, player) || self.camera.free()
    }
}
impl MiniMapHost for MiniMapIoHost<'_> {
    fn tile_sight(&mut self, x: i32, y: i32) -> Option<TileSight> {
        let player = self.player;
        let tile = super::map::map_tile(self.map, i64::from(x), i64::from(y));
        if tile == 0 {
            return None;
        }
        let (visibility, sees_all) = super::map::player_tile_sight(tile, player);
        Some(tile_sight(visibility, sees_all, self.camera))
    }
    fn tile_items(&mut self, x: i32, y: i32, out: &mut Vec<EeAppMiniMapItem>) {
        let player = self.player;
        let tile = super::map::map_tile(self.map, i64::from(x), i64::from(y));
        if tile == 0 {
            return;
        }
        let images = super::map::tile_doppelgangers(tile);
        let mut units = super::map::tile_units(tile).peekable();
        if images.is_empty() && units.peek().is_none() {
            return;
        }
        let Some(owner) = self.owner else { return };
        // Keep remembered buildings first. Palette lookups run outside the arena borrow.
        let dots = owner.inspect(std::panic::Location::caller(), |world| {
            let buildings = images.into_iter().filter_map(|id| {
                let unit = DoppelgangerView::new(world, id)?.minimap_unit(tile as u64, player)?;
                item(world, unit, Dot::Building(None), player, [x, y])
            });
            let live = units.filter_map(|unit| item(world, unit, Dot::Unit, player, [x, y]));
            buildings.chain(live).collect::<Vec<_>>()
        });
        out.extend(dots.into_iter().map(Snapshot::finish));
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
        super::rast::render_terrain_of(self.map).vertex_color(self.terrain(), x, y)
    }
    fn normal(&mut self, x: u32, y: u32) -> GeVector {
        *self.terrain().point(x, y).normal.expect("a quantized normal")
    }
}

/// Every map uses the same normalized terrain light.
#[cfg(not(test))]
static LIGHT: std::sync::LazyLock<GeVector> = std::sync::LazyLock::new(|| {
    let mut light = GeVector { x: 0.0, y: 1.5, z: 1.0 };
    light.normalize();
    light
});

/// Publish all coordinate transforms together before the screen recomputes its bounds.
pub fn ee_gamecpp_minimap_set_map(map: P) {
    let r = *super::map::rts(map);
    let t = ee_render::gfx::minimap::transforms(r.mL195610 as i32, r.mL195614 as i32, r.mSize as i32);
    with_map_mut(|map, _| {
        map.has_map = true;
        let layers = &mut map.layers;
        layers.map_to_pixel = t.map_to_pixel;
        layers.pixel_to_map = t.pixel_to_map;
        layers.map_to_cell = t.map_to_cell;
        layers.pixel_width = t.pixel_width as i32;
        layers.pixel_height = t.pixel_height as i32;
    });
    #[cfg(not(test))]
    crate::screens::mini_map_calls::ffi::ee_screens_mm_update();
}

pub(crate) fn redraw_if_installed() {
    if crate::rts::minimap::installed() {
        ee_gamecpp_minimap_redraw();
    }
}

pub fn ee_gamecpp_minimap_redraw() {
    let world = PublishedWorld::capture();
    if world.map == 0 {
        return;
    }
    let r = *super::map::rts(world.map);
    with_map_mut(|map, shared| {
        let mut host = MiniMapIoHost::new(&world, &shared.camera);
        map.layers.width = r.mL195614;
        map.layers.height = r.mL195610;
        map.layers.redraw(&mut host);
    });
}

/// Recolor: every player's dots in their current colours (units in the player colour, buildings in the shade).
pub fn ee_gamecpp_minimap_recolor() {
    let mut units = [0u16; 17];
    let mut colors = [0u16; 17];
    let world = PublishedWorld::capture();
    for i in 0..world.count as usize {
        let player = super::pobj(world.at(i as i64));
        units[i] = pack_a4r4g4b4(player.mColor);
        colors[i] = pack_a4r4g4b4(player.mShadeColor);
    }
    with_map_mut(|map, _| map.layers.recolor(&units, &colors));
}

/// Refresh the camera trapezoid from one viewport and transform.
pub fn ee_gamecpp_minimap_refresh() {
    let orthographic = super::global_objects::with_pref(|p| p.mB5D6);
    with_map_mut(|map, _| {
        let view = ee_gfx_minimap_view(super::rast::game_viewport_ref(), orthographic, &map.layers.map_to_pixel);
        [map.mCorner0, map.mCorner1, map.mCorner2, map.mCorner3] = view.corners;
    });
}

pub fn refresh_view() {
    if with_map(|map| map.has_map).unwrap_or(false) {
        ee_gamecpp_minimap_refresh();
    }
}

pub fn ee_gamecpp_minimap_redraw_all() {
    redraw_pixels([0, 128, 0, 128]);
}

pub fn ee_gamecpp_minimap_redraw_rect(left: i32, right: i32, bottom: i32, top: i32) {
    if let Some(rect) = with_map(|map| map.layers.pixel_rect([left, right, bottom, top])) {
        redraw_pixels(rect);
    }
}

fn redraw_pixels(rect: [i32; 4]) {
    #[cfg(not(test))]
    with_map_mut(|map, shared| {
        let mut host = MiniMapIoHost::new(&PublishedWorld::capture(), &shared.camera);
        map.layers.redraw_pixels(&mut host, *LIGHT, rect, |bits, pitch| {
            ee_app_capture_minimap_pixels(&shared.recording, rect, bits, pitch);
        });
    });
    #[cfg(test)]
    let _ = rect;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_thresholds_and_camera_override_keep_the_original_word() {
        let camera = CameraTargets::default();
        for (word, all, seen, visible) in [
            (0, false, false, false),
            (1, false, false, true),
            (2, false, true, false),
            (0, true, true, false),
            (1, true, true, false),
            (7, true, true, false),
        ] {
            let expected = TileSight { seen, visible, all, visibility: word };
            camera.set_free(all);
            assert_eq!(tile_sight(word, false, &camera), expected);
            camera.set_free(false);
            assert_eq!(tile_sight(word, all, &camera), expected);
        }
    }
}
