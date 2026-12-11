//! The post-game summary's executor (lane P3-4).

#[cfg(not(test))]
use ee_ui::direct::Cpp;

#[cfg(not(test))]
use super::super::actions::PostGameAction;

/// One post-game action on `form` (the UI's lock held).
#[cfg(not(test))]
pub(super) fn run_post_game_action(form: Cpp, action: PostGameAction) {
    match action {
        PostGameAction::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::post_game_ffi::dispatch(&mut host, event);
        }
    }
}
