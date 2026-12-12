//! UI input, game window and game object reads.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use ee_base::math::types::GeRectangle;
use ee_render::ge::cppobj;
use ee_render::ge::smallobj::{ee_ge_win_os, ee_ge_win_size, EeGeWin};

use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch};
use crate::screens::uit_direct::with_rec;

// ---- the game window (`gGameWindow`, a GEWindow: its only member is its Rust object)

fn window() -> *mut EeGeWin {
    // SAFETY: the global is the game window or NULL
    unsafe { cppobj::plain::<EeGeWin>(crate::gamecpp::globals::get!(gGameWindow) as usize) }
}

/// `gGameWindow->GetWidth()` (`height` false) / `GetHeight()`, 0 before the window.
pub(crate) fn window_size(height: bool) -> u32 {
    let w = window();
    if w.is_null() {
        return 0;
    }
    // SAFETY: the live window
    unsafe { ee_ge_win_size(w, height) }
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
    // SAFETY: a GEWindow* or NULL
    let p = unsafe { cppobj::plain::<EeGeWin>(w) };
    if p.is_null() {
        return 0;
    }
    // SAFETY: a live window
    unsafe { ee_ge_win_os(p) as usize }
}

// ---- the main game form's (`R(rec)->mForm`)

pub(crate) fn mf_mouse_x(rec: usize) -> f32 {
    super::uit_direct::sh_form_mouse(core::ptr::with_exposed_provenance_mut(super::uit_direct::call_form(rec))).0
}
pub(crate) fn mf_mouse_y(rec: usize) -> f32 {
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
    // SAFETY: the global's storage holds the live GEViewport (its record is `GeViewport`)
    unsafe {
        let v = core::ptr::addr_of!(crate::gamecpp::global_objects::gViewport)
            as *const ee_render::geval::viewport::GeViewport;
        (*v).view_rectangle
    }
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

use crate::screens::main_form_fields::EeScreensMainFormFields as MfF;
use crate::screens::ui_objects::EeScreensUiManagerFields as UmF;

/// `gUIManager->GetMainGameForm()` (NULL before the manager).
fn main_form() -> usize {
    crate::screens::ui_objects::main_game_form() as usize
}

pub(crate) fn uim_main_form() -> usize {
    main_form()
}
/// `UMG(manager)->GetScenarioEditorForm()`.
pub(crate) fn um_editor_form(manager: usize) -> usize {
    with_rec!(manager, UiManager, UmF, |r| r.mScenarioEditorForm) as usize
}
/// `gUIManager->GetMainGameForm()->mHotKeyMode`.
pub(crate) fn gv_hot_key_mode() -> u32 {
    let f = main_form();
    if f == 0 {
        return 0;
    }
    with_rec!(f, MainForm, MfF, |r| r.mHotKeyMode) as u32
}

// ---- the main game form's controls (`R(rec)->mForm->GetControl(...)`, the cursor read's form)

/// `kStageOpTexture`, `kMipFilterPoint`, `kAddressingClamp` (gestate.h).
const STAGE_OP_TEXTURE: u32 = 1;
const MIP_FILTER_POINT: u32 = 1;
const ADDRESSING_CLAMP: u32 = 0;

/// A plain scratch value `EEScratch<T>(slot)` (zeros until a shim writes it).
fn scratch<T: Copy>(slot: EeScreensScratch) -> T {
    // SAFETY: the slot's storage, sized and aligned for `T`, a plain type (no constructor: zeros are its value)
    unsafe { *(ee_screens_scratch(slot, core::mem::size_of::<T>(), core::mem::align_of::<T>(), None) as *const T) }
}

// ---- the counted objects (LLE/UI round 12): `UReferenceCounter`'s `Reference()` and `Dereference()` are Rust's
// (ee_base util refcount.rs: the count, then the delete by the object's kind), so the shims that called them on a
// bitmap, font, surface, path, event or action are these, over the object or the record field that holds it

/// `object->Reference()` of a counted object.
pub(crate) fn ref_reference(object: usize) {
    // SAFETY: a live counted object (the shim's contract)
    unsafe { cppobj::reference(object) }
}
/// `object->Dereference()` of a counted object (`UReferenceCounter`'s: not a texture's or a model's own).
pub(crate) fn ref_release(object: usize) {
    // SAFETY: a live counted object the caller holds a reference to
    unsafe { cppobj::release(object) }
}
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
            ref_release(with_rec!(form, MainFormObjects, crate::screens::main_form_fields::EeScreensMainFormObjects, |r| r.$field) as usize)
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

    // ---- the scratch values the C++ shims kept between calls, read and written here (LLE/UI round 13)

    /// A plain scratch slot's storage (`&EEScratch<T>(slot)`; zeros until written).
    fn scratch_mut<'a, T: Copy>(slot: EeScreensScratch) -> &'a mut T {
        // SAFETY: the slot's storage, sized and aligned for `T`, a plain type; the UI thread's
        unsafe {
            &mut *(ee_screens_scratch(slot, core::mem::size_of::<T>(), core::mem::align_of::<T>(), None) as *mut T)
        }
    }
    /// The unit hack's point (a `GE3DPoint`).
    pub(crate) fn uh_point_x() -> f32 {
        scratch::<[f32; 3]>(EeScreensScratch::kScratchUHPoint)[0]
    }
    pub(crate) fn uh_point_y() -> f32 {
        scratch::<[f32; 3]>(EeScreensScratch::kScratchUHPoint)[1]
    }
    pub(crate) fn uh_point_reset() {
        *scratch_mut::<[f32; 3]>(EeScreensScratch::kScratchUHPoint) = [0.0; 3];
    }
    /// The shells' screen line (a `GE3DLine`: the start, the direction).
    fn sh_line() -> [f32; 6] {
        scratch::<[f32; 6]>(EeScreensScratch::kScratchShLine)
    }
    pub(crate) fn sh_line_start_x() -> f32 {
        sh_line()[0]
    }
    pub(crate) fn sh_line_start_y() -> f32 {
        sh_line()[1]
    }
    pub(crate) fn sh_line_start_z() -> f32 {
        sh_line()[2]
    }
    pub(crate) fn sh_line_direction_x() -> f32 {
        sh_line()[3]
    }
    pub(crate) fn sh_line_direction_y() -> f32 {
        sh_line()[4]
    }
    pub(crate) fn sh_line_direction_z() -> f32 {
        sh_line()[5]
    }
    pub(crate) fn cur_set_shielded(shielded: bool) {
        *scratch_mut::<bool>(EeScreensScratch::kScratchCurShielded) = shielded;
    }
    pub(crate) fn cur_shielded() -> bool {
        scratch::<bool>(EeScreensScratch::kScratchCurShielded)
    }
    /// `gRasterizer->GetViewport(gScreenIndex).GetViewRectangle().Contains(GE2DPoint(x, y))`.
    pub(crate) fn rasterizer_view_contains(x: f32, y: f32) -> bool {
        let v = crate::gamecpp::rast::rast_on(screen_index()).viewport();
        // SAFETY: the live rasterizer's screen viewport
        let r = unsafe { (*v).view_rectangle };
        x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
    }
    /// The same for `gMouse->mPosition`.
    pub(crate) fn cur_in_view() -> bool {
        let mut p = ee_base::math::types::Ge2DPoint { x: 0.0, y: 0.0 };
        crate::rts::ge_direct::mouse_position(crate::gamecpp::globals::get!(gMouse) as usize, &mut p);
        rasterizer_view_contains(p.x, p.y)
    }
    /// `gGameWindowWidth` / `gGameWindowHeight` (the preferences' members).
    pub(crate) fn game_size_width() -> u32 {
        // SAFETY: the reference global's settings member
        unsafe { *(crate::gamecpp::global_objects::gGameWindowWidth.0 as *const u32) as u32 }
    }
    pub(crate) fn game_size_height() -> u32 {
        // SAFETY: as game_size_width
        unsafe { *(crate::gamecpp::global_objects::gGameWindowHeight.0 as *const u32) as u32 }
    }

    pub(crate) fn mb_file_clear() {
        *scratch_mut::<usize>(EeScreensScratch::kScratchMBFile) = 0;
    }
    pub(crate) fn mb_file() -> bool {
        scratch::<usize>(EeScreensScratch::kScratchMBFile) != 0
    }
    // ---- more scratch values: the mouse modes' point, tile and range flag, the layout's parent rectangle, the texture
    // descriptions the command units' arrow and the mini map load with (LLE/UI round 13)

    /// The mouse modes' point (a `GE3DPoint`).
    fn with_md_point<R>(f: impl FnOnce(&mut [f32; 3]) -> R) -> R {
        f(scratch_mut::<[f32; 3]>(EeScreensScratch::kScratchMFPoint))
    }
    pub(crate) fn md_point_reset() {
        with_md_point(|p| *p = [0.0; 3]);
    }
    pub(crate) fn md_point_x() -> f32 {
        with_md_point(|p| p[0])
    }
    pub(crate) fn md_point_y() -> f32 {
        with_md_point(|p| p[1])
    }
    pub(crate) fn md_point_z() -> f32 {
        with_md_point(|p| p[2])
    }
    pub(crate) fn md_in_range_set(value: bool) {
        *scratch_mut::<bool>(EeScreensScratch::kScratchMFInRange) = value;
    }
    pub(crate) fn md_in_range() -> bool {
        scratch::<bool>(EeScreensScratch::kScratchMFInRange)
    }
    /// The wall placement's tile (an `EETileCoordinate`, two `long`s).
    pub(crate) fn mf_tile_x(x: i64) {
        scratch_mut::<[i32; 2]>(EeScreensScratch::kScratchMFTile)[0] = x as i32;
    }
    pub(crate) fn mf_tile_y(y: i64) {
        scratch_mut::<[i32; 2]>(EeScreensScratch::kScratchMFTile)[1] = y as i32;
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
    pub(crate) fn cur_release(ctx: usize) {
        // SAFETY: the cursor's live read record
        let target = unsafe { (*(ctx as *const crate::screens::hud_direct::EeScreensCursorRead)).target };
        crate::gamecpp::unit_dereference(target as _);
    }
    /// The form call's picked unit (`EEUIFMGFormCall`'s first base is its record).
    pub(crate) fn mf_picked_dereference(rec: usize) {
        // SAFETY: the live form call
        let picked = unsafe { (*(rec as *const crate::screens::hud_direct::EeScreensFormCallObjects)).mPicked };
        crate::gamecpp::unit_dereference(picked as _);
    }
}
