//! `extern "C"` for the game's UI manager (`ui_manager.rs`). The host is `ee_screenscpp_ui_manager`
//! (`User Interface Thread/EEUIManager.cpp`) on the host's record of one call (the manager and the names).

use core::ffi::c_void;

use crate::screens::ui15a_direct;
use crate::screens::ui_manager;
use crate::screens::ui_objects::{self, EeScreensUiManagerFields};
use crate::screens::ui_thread::UiHost;

struct ManagerHost(*mut c_void);

impl UiHost for ManagerHost {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        if op == ui_manager::EE_SCREENS_UM_OP_FORMS {
            crate::screens::ui_objects_ffi::manager_forms();
            return 0;
        }
        // the cases that are Rust's over the C++ shims (ui_manager_calls.rs), else the C++ host
        if let Some(r) =
            crate::screens::ui_manager_calls::call(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, c)
        {
            return r;
        }
        match op {
            ui_manager::EE_SCREENS_UM_OP_MUSIC => {
                ui15a_direct::um_music(self.0);
                0
            }
            ui_manager::EE_SCREENS_UM_OP_CITIZENS => crate::screens::uit_lobby::world_long(
                ee_data::world_constants::EEWorldConstant::kWorldStartingCitizensDefault as u32,
            ),
            _ => {
                let _ = (b, c);
                0
            }
        }
    }
}

/// `EEUIManager`'s constructor's work after its base, on the host's call record `call`.
pub fn ee_screens_ui_manager_construct(call: *mut c_void) {
    ui_manager::construct(&mut ManagerHost(call));
}

/// Register the manager and initialize its members.
///
/// # Safety
/// `rec` is the live manager's record base.
pub unsafe fn ee_screens_ui_manager_new(rec: *mut EeScreensUiManagerFields) {
    // SAFETY: the contract
    unsafe { ui_objects::ee_screens_ui_manager_fields(rec) };
    let mut call = crate::screens::hud_fields::EeScreensManagerCallObjects { mManager: rec.cast() };
    ee_screens_ui_manager_construct(core::ptr::from_mut(&mut call).cast::<c_void>());
}

/// `EEUIManager::StartScenarioEditor` on the host's call record `call`.
pub fn ee_screens_ui_manager_start_editor(call: *mut c_void) {
    ui_manager::start_scenario_editor(&mut ManagerHost(call));
}

// ---- the UI thread's calls of other units' functions whose bodies are Rust (UI round 16: the shim list names these
// instead of a C++ shim calling the C++ forwarder)

/// `EEResetGraphicsValues()` (EERenderObject.cpp): the game's render objects posted, not all.
pub fn ee_screens_reset_graphics_values() {
    crate::gamecpp::render_object::ee_gamecpp_ro_post_render_objects(false);
}

/// `EEChangeGameScreen(width, height, flag)` (Empire Earth.cpp).
pub fn ee_screens_change_game_screen(width: u32, height: u32, flag: bool) {
    crate::gamecpp::startup::ee_gamecpp_startup_change_screen(width, height, flag);
}

/// `EEUpdateLandContinents()` (EECloakingUtilities.cpp: the units' cloak body).
#[cfg(not(test))]
pub fn ee_screens_update_land_continents() {
    use ee_sim::units::uu_cloak::game::ee_units_ck_body;
    // SAFETY: the units' cloak body's op with no arguments
    ee_units_ck_body(ee_sim::units::uu_cloak::EE_UNITS_CK_DO_UPDATE_LAND_CONTINENTS, 0, 0, 0, 0);
}
