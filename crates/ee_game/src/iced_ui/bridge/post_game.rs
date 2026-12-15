//! The post-game summary's executor (lane P3-4).

#[cfg(not(test))]
use super::super::actions::PostGameAction;

/// One post-game action (the UI's lock held).
#[cfg(not(test))]
pub(super) fn run_post_game_action(action: PostGameAction) {
    match action {
        PostGameAction::Event(event) => {
            crate::screens::post_game_ffi::dispatch(event);
        }
    }
}
