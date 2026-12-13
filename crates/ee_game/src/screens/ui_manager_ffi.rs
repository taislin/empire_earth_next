//! Game manager initialization and editor setup.
use crate::screens::game_cpp::Ffi;
use crate::screens::ui15a_direct;
use crate::screens::ui_manager;
use crate::screens::ui_manager_calls::ManagerCall;
use crate::screens::ui_objects::{self, EeScreensUiManagerFields};
use crate::screens::ui_thread::UiHost;

impl UiHost for ManagerCall {
    fn op(&mut self, op: u32, a: i64, _b: i64, _c: i64) -> i64 {
        match op {
            ui_manager::EE_SCREENS_UM_OP_FORMS => crate::screens::ui_objects_ffi::manager_forms(),
            ui_manager::EE_SCREENS_UM_OP_MUSIC => ui15a_direct::um_music(),
            ui_manager::EE_SCREENS_UM_OP_CITIZENS => {
                return crate::screens::uit_lobby::world_long(
                    ee_data::world_constants::EEWorldConstant::kWorldStartingCitizensDefault as u32,
                )
            }
            _ => return self.dispatch(&mut Ffi, op, a).unwrap_or_default(),
        }
        0
    }
}

impl ui_manager::EditorHost for ManagerCall {
    fn set_player(&mut self, player: ui_manager::EditorPlayer) {
        self.install_player(&mut Ffi, player);
    }
}

/// Publish the record before constructor callbacks can look it up.
pub(super) fn new_manager() -> *mut EeScreensUiManagerFields {
    let rec = ui_objects::new_manager();
    ui_manager::construct(&mut ManagerCall::new(rec as usize));
    rec
}

pub(crate) fn start_editor(manager: usize) {
    ui_manager::start_scenario_editor(&mut ManagerCall::new(manager));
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
