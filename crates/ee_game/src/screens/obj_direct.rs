//! UI input, game window and game object reads.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use ee_base::math::types::GeRectangle;

// ---- the game window (`gGameWindow`, a GEWindow: its only member is its Rust object)

/// The stored client size, or zero while the game window is absent.
pub(crate) fn window_size(height: bool) -> u32 {
    crate::gamecpp::game_window_size(height)
}

pub(crate) fn gb_window_width() -> f32 {
    window_size(false) as f32
}
pub(crate) fn gb_window_height() -> f32 {
    window_size(true) as f32
}
pub(crate) fn dlg_window_height() -> f32 {
    window_size(true) as f32
}
pub(crate) fn mm_window_width() -> u32 {
    window_size(false) as u32
}
pub(crate) fn mm_window_height() -> u32 {
    window_size(true) as u32
}
pub(crate) fn game_window_width() -> u32 {
    window_size(false) as u32
}
pub(crate) fn game_window_height() -> u32 {
    window_size(true) as u32
}
/// `gGameWindow`.
pub(crate) fn game_window() -> usize {
    crate::gamecpp::globals::get!(gGameWindow) as usize
}
/// `gGameWindow != NULL`.
pub(crate) fn ui_has_window() -> bool {
    game_window() != 0
}
/// `window->GetOSRepresentation()`.
pub(crate) fn game_window_os(w: usize) -> usize {
    if w == 0 || w != game_window() {
        return 0;
    }
    // The renderer receives this same opaque token at window creation. It is
    // invalidated by platform teardown, without borrowing the GE allocation.
    ee_base::plat_winit::exports::token() as usize
}

// ---- the main game form's (`R(rec)->mForm`)

pub(crate) fn mf_mouse_x(rec: &crate::screens::hud_direct::FormCallHead) -> f32 {
    super::uit_direct::sh_form_mouse(core::ptr::with_exposed_provenance_mut(super::uit_direct::call_form(rec))).0
}
pub(crate) fn mf_mouse_y(rec: &crate::screens::hud_direct::FormCallHead) -> f32 {
    super::uit_direct::sh_form_mouse(core::ptr::with_exposed_provenance_mut(super::uit_direct::call_form(rec))).1
}

/// `gScreenIndex`.
pub(crate) fn screen_index() -> u32 {
    crate::gamecpp::global_objects::with_pref(|p| p.mScreenID as u32)
}

/// The facing arrow's texture (the constructor's `LoadTexture("textures\\Unit Facing Arrow", sCUDescription)`:
/// 16 or 32 bits with alpha and MIP maps, no texture pack; then its stage: the texture's colour and alpha, bilinear
/// with point MIP filtering biased by -1, clamped): the renderer's texture's raw id (`AnimatedTextureId::to_raw`; 0
/// when its file is not found).
pub(crate) fn cu_load_texture() -> u64 {
    let pixel_depth = crate::gamecpp::global_objects::with_pref(|p| p.mTextureBitDepth as u32);
    let load = ee_render::gfx::raster::EeGfxTextureLoad {
        pixel_depth,
        mip_levels_to_drop: 0,
        frame_format: 0,
        volatility: 1,
        use_pack: false,
        has_alpha: true,
        mip_maps: true,
        alpha_mode: STAGE_OP_TEXTURE,
        color_mode: STAGE_OP_TEXTURE,
        min_filter: 1,
        mag_filter: 1,
        mip_filter: MIP_FILTER_POINT,
        mip_bias: -1.0,
        addressing: ADDRESSING_CLAMP,
    };
    crate::gamecpp::ro_models::load_animated("textures\\Unit Facing Arrow", &load).map_or(0, |t| t.to_raw())
}

// ---- gViewport (a Rust record in Rust's storage: global_objects.rs)

/// `gViewport.GetViewRectangle()`.
pub(crate) fn view_rect() -> GeRectangle {
    crate::gamecpp::rast::game_viewport_ref().view_rectangle
}

/// `gViewport.GetViewRectangle().Contains(GE2DPoint(x, y))`.
fn view_has(x: f32, y: f32) -> bool {
    let r = view_rect();
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

pub(crate) fn view_contains(x: f32, y: f32) -> bool {
    view_has(x, y)
}
pub(crate) fn uh_in_view(x: f32, y: f32) -> bool {
    view_has(x, y)
}
pub(crate) fn view_left() -> f32 {
    view_rect().left
}
pub(crate) fn view_top() -> f32 {
    view_rect().top
}
pub(crate) fn view_right() -> f32 {
    view_rect().right
}
pub(crate) fn view_bottom() -> f32 {
    view_rect().bottom
}

// ---- the game UI manager's forms (`EEUIManager`'s record: ui_objects.rs)

/// `gUIManager->GetMainGameForm()` (NULL before the manager).
fn main_form() -> usize {
    crate::screens::ui_objects::main_game_form() as usize
}

pub(crate) fn uim_main_form() -> usize {
    main_form()
}
/// `UMG(manager)->GetScenarioEditorForm()`.
pub(crate) fn um_editor_form(manager: usize) -> usize {
    super::ui_objects::manager_for(manager).map_or(0, |m| m.editor_form() as usize)
}
/// `gUIManager->GetMainGameForm()->mHotKeyMode`.
pub(crate) fn gv_hot_key_mode() -> u32 {
    let f = main_form();
    if f == 0 {
        return 0;
    }
    super::main_form_fields::with_fields(f, |r| r.mHotKeyMode as u32).unwrap_or_default()
}

// ---- the main game form's controls (`R(rec)->mForm->GetControl(...)`, the cursor read's form)

/// `kStageOpTexture`, `kMipFilterPoint`, `kAddressingClamp` (gestate.h).
const STAGE_OP_TEXTURE: u32 = 1;
const MIP_FILTER_POINT: u32 = 1;
const ADDRESSING_CLAMP: u32 = 0;

pub(crate) fn reference_arrow(model: ee_render::gfx::raster::EeGfxModel) {
    if !model.is_null() {
        let table = crate::gamecpp::ro_raster::ee_gamecpp_ro_raster();
        let mut x = table.list(false);
        x.model_reference(model);
        x.replay(table);
    }
}
pub(crate) fn release_arrow(model: ee_render::gfx::raster::EeGfxModel) {
    if !model.is_null() {
        let table = crate::gamecpp::ro_raster::ee_gamecpp_ro_raster();
        let mut x = table.list(false);
        x.model_dereference(model);
        x.replay(table);
    }
}
/// The main game form's events and actions released (its destructor's).
macro_rules! mfb_release {
    ($($name:ident: $field:ident),*) => {$(
        pub(crate) fn $name(form: usize) {
            drop(super::main_form_fields::with_objects(form, |r| core::mem::take(&mut r.$field)))
        }
    )*};
}
mfb_release!(
    mfb_scroll_dereference: mScroll,
    mfb_mouse_click_dereference: mMouseClick,
    mfb_lasso_dereference: mLasso,
    mfb_build_dereference: mBuild,
    mfb_calamity_dereference: mCalamity
);

// ---- LLE/UI round 13's calls (the game's only: the FFI implementation of `Cpp`)

#[cfg(not(test))]
pub(crate) use round13::*;

#[cfg(not(test))]
mod round13 {
    use super::*;

    use crate::screens::scratch::geometry;

    pub(crate) fn uh_point_x() -> f32 {
        geometry::UNIT_POINT.get().x
    }
    pub(crate) fn uh_point_y() -> f32 {
        geometry::UNIT_POINT.get().y
    }
    pub(crate) fn uh_point_reset() {
        geometry::UNIT_POINT.set(Default::default());
    }
    pub(crate) fn sh_line_start_x() -> f32 {
        geometry::SCREEN_LINE.get().start.x
    }
    pub(crate) fn sh_line_start_y() -> f32 {
        geometry::SCREEN_LINE.get().start.y
    }
    pub(crate) fn sh_line_start_z() -> f32 {
        geometry::SCREEN_LINE.get().start.z
    }
    pub(crate) fn sh_line_direction_x() -> f32 {
        geometry::SCREEN_LINE.get().direction.x
    }
    pub(crate) fn sh_line_direction_y() -> f32 {
        geometry::SCREEN_LINE.get().direction.y
    }
    pub(crate) fn sh_line_direction_z() -> f32 {
        geometry::SCREEN_LINE.get().direction.z
    }
    pub(crate) fn cur_set_shielded(shielded: bool) {
        geometry::CURSOR_SHIELDED.set(shielded);
    }
    pub(crate) fn cur_shielded() -> bool {
        geometry::CURSOR_SHIELDED.get()
    }
    /// `gRasterizer->GetViewport(gScreenIndex).GetViewRectangle().Contains(GE2DPoint(x, y))`.
    pub(crate) fn rasterizer_view_contains(x: f32, y: f32) -> bool {
        let r = crate::gamecpp::rast::rast_on(screen_index()).view_rectangle();
        x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
    }
    /// The same for `gMouse->mPosition`.
    pub(crate) fn cur_in_view() -> bool {
        let p = ee_render::gfx::input_views::mouse_position().unwrap_or_default();
        rasterizer_view_contains(p.x, p.y)
    }
    /// `gGameWindowWidth` / `gGameWindowHeight` (the preferences' members).
    pub(crate) fn game_size_width() -> u32 {
        crate::gamecpp::records::settings().mGameWindowWidth
    }
    pub(crate) fn game_size_height() -> u32 {
        crate::gamecpp::records::settings().mGameWindowHeight
    }

    pub(crate) fn md_point_reset() {
        geometry::MOUSE_POINT.set(Default::default());
    }
    pub(crate) fn md_point_x() -> f32 {
        geometry::MOUSE_POINT.get().x
    }
    pub(crate) fn md_point_y() -> f32 {
        geometry::MOUSE_POINT.get().y
    }
    pub(crate) fn md_point_z() -> f32 {
        geometry::MOUSE_POINT.get().z
    }
    pub(crate) fn md_in_range_set(value: bool) {
        geometry::MOUSE_IN_RANGE.set(value);
    }
    pub(crate) fn md_in_range() -> bool {
        geometry::MOUSE_IN_RANGE.get()
    }
    pub(crate) fn mf_tile_x(x: i64) {
        let [_, y] = geometry::WALL_TILE.get();
        geometry::WALL_TILE.set([x as i32, y]);
    }
    pub(crate) fn mf_tile_y(y: i64) {
        let [x, _] = geometry::WALL_TILE.get();
        geometry::WALL_TILE.set([x, y as i32]);
    }

    // ---- the keys, the settings, the window and the tables' plain reads (LLE/UI round 13)

    use ee_base::input::bindings::{pressed, UiKeyPress};

    pub(crate) fn sbt_shift() -> bool {
        pressed(UiKeyPress::Shift)
    }
    pub(crate) fn sleep(milliseconds: u32) {
        ee_base::plat_core::time::PlatSleep(milliseconds)
    }
    /// `ee_gamecpp_menu_width(gGameWindowWidth, gGameWindowHeight)`.
    pub(crate) fn menu_width() -> u32 {
        crate::gamecpp::posix_main::ee_gamecpp_menu_width(game_size_width() as u32, game_size_height() as u32) as u32
    }
    /// `gGamePreferences.mSettings.GetFullScreen()`.
    pub(crate) fn ui_full_screen() -> bool {
        crate::gamecpp::records::settings().mFullScreen
    }

    // ---- the units' releases (`EEUnit::Dereference()`: ee_sim's unit view; LLE/UI round 13)

    pub(crate) fn su_unit_release(unit: usize) {
        crate::gamecpp::unit_dereference(unit as _);
    }
    /// The cursor's target.
    pub(crate) fn cur_release(ctx: &crate::screens::hud_direct::EeScreensCursorRead) {
        let target = ctx.target;
        crate::gamecpp::unit_dereference(target as _);
    }
    /// Release the referenced unit only if its generation is still live.
    pub(crate) fn mf_picked_dereference(rec: &crate::screens::hud_direct::FormCallHead) {
        let picked = crate::gamecpp::records::unit_handle_opt(rec.o.mPicked);
        if picked != 0 {
            crate::gamecpp::unit_dereference(picked);
        }
    }
}
