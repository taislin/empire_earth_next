//! Minimap control state and input handling.

use ee_base::math::types::{Ge2DPoint, GeRectangle};

use crate::screens::actions::MinimapAction;
use crate::screens::game_cpp::Cpp;
use crate::screens::mini_map::*;

/// A transformation's 2D entries (m00 m01 m03 m10 m11 m13), as `EEUIMiniMapMatrix` took them.
pub(super) const MM_ENTRIES: [(u32, u32); 6] = [(0, 0), (0, 1), (0, 3), (1, 0), (1, 1), (1, 3)];

fn scaled_point(c: &mut impl Cpp, mouse: Ge2DPoint, origin: Ge2DPoint, scale: (f32, f32), press: bool) -> Ge2DPoint {
    let bounds = GeRectangle {
        left: c.mm_bounds_edge(0),
        top: c.mm_bounds_edge(1),
        right: c.mm_bounds_edge(2),
        bottom: c.mm_bounds_edge(3),
    };
    if press {
        ee_render::gfx::minimap::press_point_scaled(mouse, origin, scale, &bounds)
    } else {
        ee_render::gfx::minimap::center_point_scaled(mouse, origin, scale, &bounds)
    }
}

/// A camera jump and an order use the game's minimap coordinates. A flare uses a world tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HudTarget {
    Queued(MinimapAction),
    Flare { x: i64, y: i64 },
}

/// The HUD supplies a normalized point relative to the visible control. Never read back the form's
/// mouse, recheck its capture or poll the keyboard after the event was queued.
pub(crate) fn hud_target(
    c: &mut impl Cpp,
    map: &ee_sim::app::minimap_state::MiniMap,
    event: ee_iced::MinimapEvent,
    size_fraction: (f32, f32),
    border: f32,
) -> Option<HudTarget> {
    let (width, height) = (c.mm_window_width(), c.mm_window_height());
    let (w, h) = (size_fraction.0 * width as f32, size_fraction.1 * height as f32);
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() && event.u.is_finite() && event.v.is_finite()) {
        return None;
    }
    let local = Ge2DPoint { x: event.u.clamp(0.0, 1.0) * w, y: event.v.clamp(0.0, 1.0) * h };
    let order = event.button == ee_iced::MinimapButton::Right;
    if !order && c.mm_pointer() == FLARE_POINTER {
        if event.drag {
            return None;
        }
        // Read all six coefficients from one projection and release the map before querying the tile.
        let matrix =
            map.visit(|m| MM_ENTRIES.map(|(row, column)| m.layers.pixel_to_map.m[row as usize][column as usize]))?;
        let (x, y) = flare_tile(&matrix, [local.x, local.y]);
        return c.mm_tile_exists(x, y).then_some(HudTarget::Flare { x, y });
    }
    let scale = ee_render::gfx::minimap::map_scale(width, height, w, h);
    let point = scaled_point(c, local, Ge2DPoint { x: border, y: border }, scale, order);
    Some(HudTarget::Queued(if order {
        let modifiers = u32::from(event.shift) | (u32::from(event.ctrl) << 1) | (u32::from(event.alt) << 2);
        MinimapAction::Order { point, modifiers }
    } else {
        MinimapAction::Camera(point)
    }))
}

/// Compute the bounds from the same map sample as the inverse transform.
fn update_bounds(mut map: EeScreensMiniMapUpdate, matrix: &ee_base::math::types::GeTransformation) -> [f32; 4] {
    map.map_to_pixel = MM_ENTRIES.map(|(row, column)| matrix.m[row as usize][column as usize]);
    update(&mut map);
    map.bounds
}

#[cfg(not(test))]
pub(crate) mod ffi {
    pub fn ee_screens_mm_update() {
        let Some((matrix, inverse)) = crate::rts::minimap::with_map(|m| (m.layers.map_to_pixel, m.layers.pixel_to_map))
        else {
            return;
        };
        let [left, top, right, bottom] = super::update_bounds(crate::screens::uit_direct::map_dimensions(), &matrix);
        crate::screens::mm_direct::mm_set_bounds(left, top, right, bottom);
        crate::gamecpp::global_objects::set_minimap_transformation(inverse);
    }
}

#[cfg(test)]
#[path = "mini_map_calls_tests.rs"]
mod tests;
