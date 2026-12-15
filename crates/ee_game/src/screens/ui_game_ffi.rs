//! Game starts and the UI loop run against the original queue owner.

use core::ffi::c_void;

use crate::screens::ui_game;
use crate::screens::ui_thread::UiHost;

pub(super) struct GameHost<'a>(pub(super) &'a super::ui_objects::EeScreensUserInterfaceFields);

impl ui_game::GameLoader for GameHost<'_> {
    fn post_load(&mut self, skip_media: bool, clear_world: bool) {
        self.0.session.preload.load_game(skip_media, clear_world);
    }
}

impl ui_game::CivilizationBuilder for GameHost<'_> {
    fn edit_civilization(&mut self) {
        super::civ_whole::edit_civilization(
            &mut super::civ_host::Host::for_owner(self.0.owner),
            &self.0.session.camera,
        );
    }
    fn create_civilization(&mut self, civ: usize, reload: bool) {
        super::civ_whole::create_civilization(
            &mut super::civ_host::Host::for_owner(self.0.owner),
            &self.0.session.camera,
            civ,
            reload,
        );
    }
}

impl ui_game::UiQueue for GameHost<'_> {
    fn update_camera(&mut self, seconds: f32) {
        crate::gamecpp::with_world_read_lock(|| {
            crate::gamecpp::camera_host::update(self.0.owner, &self.0.session, seconds)
        });
    }

    fn free_camera(&mut self) -> bool {
        self.0.session.camera.free()
    }

    fn update_interface(&mut self) {
        self.0.session.clock.set_presentation_ms(ee_base::time::ee_time_get());
        super::ui_calls_ffi::ee_screens_ui_update_interface(self.0.owner, &self.0.session);
    }

    fn dispatch(&mut self, message: ee_base::ts::EeTsPosted) {
        self.0.session.clock.set_presentation_ms(ee_base::time::ee_time_get());
        super::ui_thread_ffi::ee_screens_ui_message(self.0, message);
    }

    fn receive(&mut self) -> Option<ee_base::ts::EeTsPosted> {
        let (result, message) = self.0.mThread.as_ref()?.receive(&ee_base::ts::PlatHost, &ee_base::ts::SCHEDULER);
        if result != ee_base::ts::EE_TS_OK {
            return None;
        }
        message
    }
}

impl UiHost for GameHost<'_> {
    fn op(&mut self, op: u32, a: i64, b: i64, _c: i64) -> i64 {
        if op == ui_game::EE_SCREENS_UG_OP_COLLECT_COMPUTERS {
            self.0
                .owner
                .update(std::panic::Location::caller(), ee_sim::ai::next_game::schedule::collect_computer_players);
            return 0;
        }
        if op == ui_game::EE_SCREENS_UG_OP_CONTINENTS {
            crate::gamecpp::app_direct::continents_clear(self.0.owner, crate::gamecpp::records::g_rts().mMap as usize);
            crate::gamecpp::app_direct::continents_build_regions(
                self.0.owner,
                crate::gamecpp::records::g_rts().mMap as usize,
            );
            return 0;
        }
        if op == ui_game::EE_SCREENS_UG_OP_LAND_CONTINENTS {
            crate::gamecpp::world::update_land_continents(self.0.owner);
            return 0;
        }
        if op == ui_game::EE_SCREENS_UG_OP_WORLD_CLEAR {
            crate::gamecpp::world::clear_g_world(self.0.owner);
            return 0;
        }
        if op == ui_game::EE_SCREENS_UG_OP_STATE_CLEAR {
            crate::gamecpp::sim_calls::game_state_clear(self.0.owner);
            return 0;
        }
        let ui = core::ptr::from_ref(self.0).cast_mut().cast::<c_void>();
        if let Some(r) = crate::screens::ui_objects_ffi::ui_game(ui, op, a) {
            return r;
        }
        if let Some(r) = crate::screens::hud_views::ui_game(op, a, b) {
            return r;
        }
        if let Some(r) = crate::screens::ui_calls::ui_game(&mut crate::screens::game_cpp::Ffi, ui as usize, op, a, b) {
            return r;
        }
        crate::screens::ui_game_calls::ui_game(&mut crate::screens::game_cpp::Ffi, ui as usize, op, a, b)
    }
}

/// `EEUserInterface::Run` on the UI object `ui`: the UI thread's loop until it quits.
pub fn ee_screens_ui_run(ui: *mut c_void) -> i64 {
    let Some(owner) = super::ui_objects::UI.matching(ui.cast()) else { return 0 };
    ui_game::run(&mut GameHost(&owner))
}

/// Refresh the active game's waiting status under the UI frame lock.
pub fn ee_screens_ui_show_lag_status(player: u32, lagging: bool) {
    let _frame = crate::frame::FrameGuard::hold();
    let current = super::world_stack::current_form_ptr();
    let main_game = !current.is_null() && current == super::world_stack::form_by_id(crate::iced_ui::FORM_MAIN_GAME);
    let lobby = !main_game && crate::iced_ui::nav_top_form() == Some(crate::iced_ui::FORM_RANDOM_MAP);
    let status = ui_game::lag_status(main_game, lobby, player, lagging);
    let mut host = crate::screens::menus_ffi::Form(core::ptr::null_mut(), core::ptr::null_mut());
    ui_game::publish_lag_status(&mut host, status);
}
