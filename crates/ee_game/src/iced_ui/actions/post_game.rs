//! The post-game summary's actions (lane P3-4).

use super::ScreenAction;
use crate::iced_ui::post_game;

/// The post-game summary's action, run by `bridge::post_game::run_post_game_action` on the sender's form.
#[derive(Debug, PartialEq)]
pub(crate) enum PostGameAction {
    /// The summary's event (`screens::post_game_ffi::dispatch`).
    Event(u32),
}

impl PostGameAction {
    pub(super) fn plays_click_sound(&self) -> bool {
        matches!(self, PostGameAction::Event(_))
    }
}

pub(crate) fn post_game(screen: &mut post_game::PostGameScreen, message: post_game::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(PostGameAction::Event))
}
