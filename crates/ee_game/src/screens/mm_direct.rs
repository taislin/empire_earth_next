//! Minimap geometry and access to the live terrain, world and camera state.
use ee_base::math::types::GeRectangle;

#[cfg(not(test))]
pub(crate) use round13::*;

#[cfg(not(test))]
mod round13 {
    use crate::rts::minimap::EeRtsMiniMapFields;

    /// An `EEMiniMap*`'s record (its first base).
    fn record<'a>(minimap: usize) -> &'a EeRtsMiniMapFields {
        // SAFETY: a live EEMiniMap
        unsafe { &*(minimap as *const EeRtsMiniMapFields) }
    }
    /// `gMiniMap`'s typed record, if initialized.
    fn try_game_minimap<'a>() -> Option<&'a EeRtsMiniMapFields> {
        let gm = crate::gamecpp::globals::get!(gMiniMap).cast::<EeRtsMiniMapFields>();
        (!gm.is_null()).then(|| crate::gamecpp::records::ref_of(gm))
    }
    /// `gMiniMap`'s record.
    fn game_minimap<'a>() -> &'a EeRtsMiniMapFields {
        try_game_minimap().expect("gMiniMap is initialized")
    }
    pub(crate) fn signal_flare() -> Option<[f32; 2]> {
        let m = try_game_minimap()?;
        let matrix =
            crate::screens::mini_map_calls::MM_ENTRIES.map(|(row, col)| m.mMapToPixel.m[row as usize][col as usize]);
        crate::screens::mini_map::signal_point(
            m.mB12185,
            crate::screens::uit_globals::mm_free_camera(),
            &matrix,
            [m.mU1216C.x, m.mU1216C.y],
        )
    }
    pub(crate) fn mm_pixel_to_map(row: u32, column: u32) -> f32 {
        game_minimap().mPixelToMap.m[row as usize][column as usize]
    }
    pub(crate) fn mm_update_map_to_pixel(minimap: usize, row: u32, column: u32) -> f32 {
        record(minimap).mMapToPixel.m[row as usize][column as usize]
    }
    fn terrain_section() -> *const ee_base::ts::EeTsSection {
        game_minimap().mTerrainCriticalSection as *const ee_base::ts::EeTsSection
    }
    pub(crate) fn mm_terrain_enter() {
        // SAFETY: gMiniMap's live section (a Rust section)
        unsafe { ee_base::ts::ee_ts_section_enter(terrain_section()) }
    }
    pub(crate) fn mm_terrain_leave() {
        // SAFETY: as mm_terrain_enter
        unsafe { ee_base::ts::ee_ts_section_leave(terrain_section()) }
    }

    /// `(width, height, rgba_pixels, camera_trapezoid_lines)` captured from `EEMiniMap`.
    pub(crate) type MinimapCapture = (u32, u32, Vec<u8>, [[f32; 4]; 4]);

    /// Reads the live CPU minimap pixels (128 x 128 RGBA8) and 4 normalized camera viewport trapezoid lines
    /// `[[x0, y0, x1, y1]; 4]` for the iced HUD minimap seam (until Renderer R3.8 supplies a GPU texture).
    pub(crate) fn minimap_snapshot(window_w: u32, window_h: u32, rect_w: f32, rect_h: f32) -> Option<MinimapCapture> {
        let m = try_game_minimap()?;
        if m.mRust.is_null() {
            return None;
        }
        struct TerrainSectionGuard(bool);
        impl Drop for TerrainSectionGuard {
            fn drop(&mut self) {
                if self.0 {
                    mm_terrain_leave();
                }
            }
        }
        let locked = !m.mTerrainCriticalSection.is_null();
        if locked {
            mm_terrain_enter();
        }
        let _section_guard = TerrainSectionGuard(locked);
        let app_mm = crate::gamecpp::records::ref_of(m.mRust);
        let pixels = app_mm.composite_rgba();
        let lines = crate::screens::mini_map::camera_outline(
            [m.mCorner0, m.mCorner1, m.mCorner2, m.mCorner3].map(|p| [p.x, p.y]),
            window_w,
            window_h,
            rect_w,
            rect_h,
        );
        Some((128, 128, pixels, lines))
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
