//! Minimap geometry and access to the live terrain, world and camera state.
use ee_base::math::types::GeRectangle;

#[cfg(not(test))]
pub(crate) use round13::*;

#[cfg(not(test))]
mod round13 {
    use crate::rts::minimap::with_map;

    pub(crate) fn signal_flare() -> Option<[f32; 2]> {
        let (active, matrix, point) = with_map(|m| {
            let matrix = crate::screens::mini_map_calls::MM_ENTRIES
                .map(|(row, col)| m.layers.map_to_pixel.m[row as usize][col as usize]);
            (m.mB12185, matrix, [m.mU1216C.x, m.mU1216C.y])
        })?;
        crate::screens::mini_map::signal_point(active, crate::screens::uit_globals::mm_free_camera(), &matrix, point)
    }

    pub(crate) fn mm_pixel_to_map(row: u32, column: u32) -> f32 {
        with_map(|m| m.layers.pixel_to_map.m[row as usize][column as usize]).expect("minimap is initialized")
    }

    pub(crate) fn mm_set_transformation() {
        let matrix = with_map(|m| m.layers.pixel_to_map).expect("minimap is initialized");
        crate::gamecpp::global_objects::set_minimap_transformation(matrix);
    }

    pub(crate) fn mm_update_map_to_pixel(row: u32, column: u32) -> f32 {
        with_map(|m| m.layers.map_to_pixel.m[row as usize][column as usize]).expect("minimap is initialized")
    }

    /// `(width, height, rgba_pixels, camera_trapezoid_lines)` captured from `EEMiniMap`.
    pub(crate) type MinimapCapture = (u32, u32, Vec<u8>, [[f32; 4]; 4]);

    /// Reads the live CPU minimap pixels (128 x 128 RGBA8) and 4 normalized camera viewport trapezoid lines
    /// `[[x0, y0, x1, y1]; 4]` for the iced HUD minimap seam (until Renderer R3.8 supplies a GPU texture).
    pub(crate) fn minimap_snapshot(window_w: u32, window_h: u32, rect_w: f32, rect_h: f32) -> Option<MinimapCapture> {
        with_map(|m| {
            let pixels = m.layers.composite_rgba();
            let lines = crate::screens::mini_map::camera_outline(
                [m.mCorner0, m.mCorner1, m.mCorner2, m.mCorner3].map(|p| [p.x, p.y]),
                window_w,
                window_h,
                rect_w,
                rect_h,
            );
            (128, 128, pixels, lines)
        })
    }
}

/// The mini map's bounds (`EEUIMiniMap::sBounds` of old: the last update's, read by the next).
static BOUNDS: std::sync::Mutex<GeRectangle> =
    std::sync::Mutex::new(GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 });
/// `EEUIMiniMap::sBounds` edge (0=left, 1=top, 2=right, 3=bottom).
pub(crate) fn mm_bounds_edge(edge: u32) -> f32 {
    let b = *BOUNDS.lock().unwrap_or_else(|e| e.into_inner());
    match edge {
        0 => b.left,
        1 => b.top,
        2 => b.right,
        _ => b.bottom,
    }
}
pub(crate) fn mm_set_bounds(left: f32, top: f32, right: f32, bottom: f32) {
    *BOUNDS.lock().unwrap_or_else(|e| e.into_inner()) = GeRectangle { left, top, right, bottom };
}
