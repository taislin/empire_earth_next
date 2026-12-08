//! The mini map control's host calls answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s one-statement shims
//! over a rectangle, the control's record (`EeScreensMiniMapFields`: the outline's lines and their drawn flags) and
//! the three bitmaps the control keeps in scratch slots (the map, the world, the flare: their Rust bitmaps). The
//! logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_render::ge::bmpobj::{
    ee_ge_bmp_getf, ee_ge_bmp_location, ee_ge_bmp_set_location, ee_ge_bmp_set_texture, ee_ge_bmp_set_xy_scale,
    ee_ge_bmp_texture, EeGeBitmap, EeGeBmpFloat,
};
use ee_render::ge::cppobj;

use crate::screens::hud_fields::EeScreensMiniMapFields as MmF;
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};
use crate::screens::uit_direct::with_rec;

/// The bitmap slots by the shims' number: the map's, the world's, the flare's (`GEBitmap*`, NULL until made).
const BITMAPS: [S; 3] = [S::kScratchMapBitmap, S::kScratchWorldBitmap, S::kScratchFlareBitmap];

fn slot(i: u32) -> *mut usize {
    // SAFETY: a plain pointer slot (the C++ makes it with no constructor too)
    unsafe {
        ee_screens_scratch(BITMAPS[i as usize], core::mem::size_of::<usize>(), core::mem::align_of::<usize>(), None)
            as *mut usize
    }
}

/// The bitmap `i`'s Rust object.
fn bitmap(i: u32) -> *mut EeGeBitmap {
    // SAFETY: the slot's live GEBitmap
    unsafe { cppobj::counted(*slot(i)) }
}

fn screen() -> u32 {
    crate::gamecpp::rast::screen_index()
}

// ---- a rectangle's edges

fn rect<'a>(r: usize) -> &'a GeRectangle {
    // SAFETY: the caller's live GERectangle
    unsafe { &*(r as *const GeRectangle) }
}
pub(crate) fn mm_rect_left(r: usize) -> f32 {
    rect(r).left
}
pub(crate) fn mm_rect_top(r: usize) -> f32 {
    rect(r).top
}
pub(crate) fn mm_rect_right(r: usize) -> f32 {
    rect(r).right
}
pub(crate) fn mm_rect_bottom(r: usize) -> f32 {
    rect(r).bottom
}

// ---- the outline's lines

pub(crate) fn mm_line_drawn(map: usize, line: u32) -> bool {
    with_rec!(map, MiniMap, MmF, |r| [r.mDrawLine0, r.mDrawLine1, r.mDrawLine2, r.mDrawLine3][line as usize])
}
fn set_line_point(map: usize, line: u32, end: u32, x: f32, y: f32) {
    let l = with_rec!(map, MiniMap, MmF, |r| r.mLines[line as usize] as usize);
    let p = Ge2DPoint { x, y };
    // SAFETY: the control's live GELine (its Rust primitive alone)
    unsafe { ee_render::ge::prim::ee_ge_prim_set_xy(cppobj::plain(l), end, &p) }
}
pub(crate) fn mm_line_start(map: usize, line: u32, x: f32, y: f32) {
    set_line_point(map, line, 0, x, y)
}
pub(crate) fn mm_line_end(map: usize, line: u32, x: f32, y: f32) {
    set_line_point(map, line, 1, x, y)
}

// ---- the bitmaps

pub(crate) fn mm_bitmap(i: u32) -> usize {
    // SAFETY: the plain slot
    unsafe { *slot(i) }
}
pub(crate) fn mm_bitmap_clear(i: u32) {
    // SAFETY: the plain slot
    unsafe { *slot(i) = 0 }
}
pub(crate) fn mm_bitmap_scale(i: u32, x: f32, y: f32) {
    // SAFETY: the slot's live bitmap
    unsafe { ee_ge_bmp_set_xy_scale(bitmap(i), x, y) }
}
pub(crate) fn mm_flare_texture() -> usize {
    // SAFETY: the flare's live bitmap
    unsafe { ee_ge_bmp_texture(bitmap(2), screen()) as usize }
}
pub(crate) fn mm_flare_texture_set(texture: usize) {
    // SAFETY: as mm_flare_texture
    unsafe { ee_ge_bmp_set_texture(bitmap(2), texture as *mut c_void, screen()) }
}
fn flare_location() -> Ge2DPoint {
    // SAFETY: as mm_flare_texture
    unsafe { *ee_ge_bmp_location(bitmap(2)) }
}
pub(crate) fn mm_flare_location_x() -> f32 {
    flare_location().x
}
pub(crate) fn mm_flare_location_y() -> f32 {
    flare_location().y
}
pub(crate) fn mm_flare_width() -> f32 {
    // SAFETY: as mm_flare_texture
    unsafe { ee_ge_bmp_getf(bitmap(2), EeGeBmpFloat::Width) }
}
pub(crate) fn mm_flare_at(x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    // SAFETY: as mm_flare_texture
    unsafe { ee_ge_bmp_set_location(bitmap(2), &p) }
}

// ---- the map's origin (`mOrigin`: the record's since UI round 14)

pub(crate) fn mm_set_origin(map: usize, x: f32, y: f32) {
    with_rec!(map, MiniMap, MmF, |r| r.mOrigin = Ge2DPoint { x, y })
}
pub(crate) fn mm_origin_x(map: usize) -> f32 {
    with_rec!(map, MiniMap, MmF, |r| r.mOrigin.x)
}
pub(crate) fn mm_origin_y(map: usize) -> f32 {
    with_rec!(map, MiniMap, MmF, |r| r.mOrigin.y)
}
/// `bitmap i->SetLocation(mOrigin)`.
pub(crate) fn mm_bitmap_at_origin(i: u32, map: usize) {
    let origin = with_rec!(map, MiniMap, MmF, |r| r.mOrigin);
    // SAFETY: the slot's live bitmap
    unsafe { ee_ge_bmp_set_location(bitmap(i), &origin) }
}

#[cfg(not(test))]
pub(crate) use round13::*;

#[cfg(not(test))]
mod round13 {
    use super::*;

    // ---- the bitmaps made, coloured, textured and drawn, and gMiniMap's record (LLE/UI round 13: the bitmaps are
    // Rust-made; `EEMiniMap`'s first base is its record, `EeRtsMiniMapFields`)

    use ee_render::ge::bmpobj::{ee_ge_bmp_quad, EeGeBmpQuadCall as Quad};

    use crate::rts::minimap::EeRtsMiniMapFields;

    pub(crate) fn mm_bitmap_new(i: u32) {
        // SAFETY: the plain slot
        unsafe { *slot(i) = crate::screens::obj_direct::bitmap_new() }
    }
    /// The flare's colour: red, or white (the blink colour, a scratch `GEColor` that kept its default) on the blink.
    pub(crate) fn mm_flare_color(blink: bool) {
        let rgb: [f32; 3] = if blink { [1.0, 1.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let c = &rgb as *const [f32; 3] as *const c_void;
        // SAFETY: the flare's live bitmap; the colour lives for the call
        unsafe { ee_ge_bmp_quad(bitmap(2), Quad::SetColors, c, c, c, c) }
    }
    /// `GetRasterizer()->Draw(bitmap, gScreenIndex)`.
    pub(crate) fn mm_draw_bitmap(map: usize, i: u32) -> i64 {
        let rasterizer = crate::screens::obj_direct::sh_rasterizer(map);
        // SAFETY: the plain slot
        let b = unsafe { *slot(i) };
        crate::gamecpp::rast::rast_of(rasterizer as *mut c_void, screen()).draw_bitmap(b) as i64
    }
    /// The world bitmap's texture coordinates over `extent` of its texture.
    pub(crate) fn mm_world_coordinates(extent: f32) {
        let uv: [[f32; 2]; 4] = [[0.0, 0.0], [extent, 0.0], [0.0, extent], [extent, extent]];
        let c = |i: usize| &uv[i] as *const [f32; 2] as *const c_void;
        // SAFETY: the world's live bitmap; the coordinates live for the call
        unsafe { ee_ge_bmp_quad(bitmap(1), Quad::SetUvs, c(0), c(1), c(2), c(3)) }
    }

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
    pub(crate) fn mm_terrain_texture_set(minimap: usize) {
        // SAFETY: the map's live bitmap; the minimap's texture
        unsafe { ee_ge_bmp_set_texture(bitmap(0), record(minimap).mTerrainTexture.cast(), screen()) }
    }
    pub(crate) fn mm_world_texture_set(minimap: usize) {
        // SAFETY: the world's live bitmap; the minimap's texture
        unsafe { ee_ge_bmp_set_texture(bitmap(1), record(minimap).mWorldTexture.cast(), screen()) }
    }
    fn corner(c: u32) -> Ge2DPoint {
        let m = game_minimap();
        [m.mCorner0, m.mCorner1, m.mCorner2, m.mCorner3][c as usize]
    }
    pub(crate) fn mm_corner_x(c: u32) -> f32 {
        corner(c).x
    }
    pub(crate) fn mm_corner_y(c: u32) -> f32 {
        corner(c).y
    }
    pub(crate) fn mm_map_to_pixel(row: u32, column: u32) -> f32 {
        game_minimap().mMapToPixel.m[row as usize][column as usize]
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
        let (sx, sy) = ee_render::gfx::minimap::map_scale(window_w, window_h, rect_w, rect_h);
        let inv_w = if rect_w > 0.0 { sx / rect_w } else { 1.0 / 128.0 };
        let inv_h = if rect_h > 0.0 { sy / rect_h } else { 1.0 / 128.0 };
        let pt = |p: Ge2DPoint| [p.x * inv_w, p.y * inv_h];
        let (c0, c1, c2, c3) = (pt(m.mCorner0), pt(m.mCorner1), pt(m.mCorner2), pt(m.mCorner3));
        let lines = [
            [c0[0], c0[1], c2[0], c2[1]],
            [c2[0], c2[1], c3[0], c3[1]],
            [c3[0], c3[1], c1[0], c1[1]],
            [c1[0], c1[1], c0[0], c0[1]],
        ];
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
