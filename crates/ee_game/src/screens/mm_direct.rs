//! Minimap geometry and access to the live terrain, world and camera state.
use ee_base::math::types::GeRectangle;

#[cfg(not(test))]
pub(crate) use round13::*;

#[cfg(not(test))]
mod round13 {
    /// `(width, height, rgba_pixels, camera_trapezoid_lines)` captured from `EEMiniMap`.
    pub(crate) type MinimapCapture = (u32, u32, Vec<u8>, [[f32; 4]; 4]);

    /// CPU compositing and the camera outline use the same map as the UI flare.
    pub(crate) fn minimap_snapshot(
        m: &crate::rts::minimap::EeRtsMiniMapFields,
        window_w: u32,
        window_h: u32,
        rect_w: f32,
        rect_h: f32,
    ) -> MinimapCapture {
        let pixels = m.layers.composite_rgba();
        let lines = crate::screens::mini_map::camera_outline(
            [m.mCorner0, m.mCorner1, m.mCorner2, m.mCorner3].map(|p| [p.x, p.y]),
            window_w,
            window_h,
            rect_w,
            rect_h,
        );
        (128, 128, pixels, lines)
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
