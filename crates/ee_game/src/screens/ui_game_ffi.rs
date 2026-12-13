//! `extern "C"` for the UI thread's game starts and its loop (`ui_game.rs`). The host is Rust's (`ui_game_calls.rs`
//! last) over the shims of `User Interface Thread/EEUserInterface.cpp`, on the UI object.

use core::ffi::c_void;

use crate::screens::ui_game;
use crate::screens::ui_thread::UiHost;

struct GameHost(*mut c_void);

impl ui_game::UiQueue for GameHost {
    fn receive(&mut self) -> Option<[i64; 3]> {
        let ui = crate::screens::ui_objects::ui()?;
        let (result, message) = ui.mThread.as_ref()?.receive(&ee_base::ts::PlatHost, &ee_base::ts::SCHEDULER);
        if result != ee_base::ts::EE_TS_OK {
            return None;
        }
        message.map(|m| [i64::from(m.message), m.parameter1 as i64, m.parameter2 as i64])
    }
}

impl UiHost for GameHost {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        if let Some(r) = crate::screens::ui_objects_ffi::ui_game(self.0, op, a, b, c) {
            return r;
        }
        if let Some(r) = crate::screens::hud_views::ui_game(op, a, b) {
            return r;
        }
        if let Some(r) =
            crate::screens::ui_calls::ui_game(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b)
        {
            return r;
        }
        crate::screens::ui_game_calls::ui_game(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b)
    }
}

/// `EEUserInterface::TestScenario` on the UI object `ui`.
pub fn ee_screens_ui_test_scenario(ui: *mut c_void) {
    ui_game::test_scenario(&mut GameHost(ui));
}

/// `EEUserInterface::SaveAndTestScenario` on the UI object `ui`.
pub fn ee_screens_ui_save_and_test_scenario(ui: *mut c_void) {
    ui_game::save_and_test_scenario(&mut GameHost(ui));
}

/// `EEUserInterface::LoadSavedGame(file)` on the UI object `ui` (`file` an `FSFile*`, deleted).
pub fn ee_screens_ui_load_saved_game(ui: *mut c_void, file: *mut c_void) {
    ui_game::load_saved_game(&mut GameHost(ui), file as i64);
}

/// `EEUserInterface::Run` on the UI object `ui`: the UI thread's loop until it quits.
pub fn ee_screens_ui_run(ui: *mut c_void) -> i64 {
    ui_game::run(&mut GameHost(ui))
}

/// `EEUserInterface`'s member `which` (`EE_SCREENS_UG_DO_*`: `LeaveMap`, `CancelGame`, `CloseScenarioEditor`,
/// `EnterScenarioEditor`, `StartLoadingFromEditor`, `RestartGame`, `ShowCivilizationBuilder`) with its arguments on
/// the UI object `ui`.
pub fn ee_screens_ui_member(ui: *mut c_void, which: u32, a: i64, b: i64, c: i64) {
    let host = &mut GameHost(ui);
    if which == ui_game::EE_SCREENS_UG_DO_ENTER_EDITOR {
        ui_game::enter_editor_request(host, a != 0);
    } else {
        ui_game::member(host, which, a, b, c);
    }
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
