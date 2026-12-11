//! The in-game screens' actions (lane P3-3): the HUD, the pause menu, the chat log and input, diplomacy.

use super::ScreenAction;
use crate::iced_ui::{chat_input, chat_log, diplomacy, hud, pause_menu};

/// An in-game screen's action, run by `bridge::hud::run_in_game_action` on the sender's form.
#[derive(Debug, PartialEq)]
pub(crate) enum InGameAction {
    /// The pause menu's event (`screens::main_game_options_ffi::dispatch`).
    PauseMenuEvent(u32),
    /// The chat log's event (`screens::chat_ffi::dispatch`).
    ChatEvent(u32),
    Hud(hud::Action),
    Diplomacy(diplomacy::Action),
    ChatInput(chat_input::Action),
}

impl InGameAction {
    pub(super) fn plays_click_sound(&self) -> bool {
        matches!(
            self,
            InGameAction::Hud(
                hud::Action::MainGameEvent(_) | hud::Action::OptionsEvent(_) | hud::Action::TriggerControl { .. },
            ) | InGameAction::PauseMenuEvent(_)
                | InGameAction::ChatEvent(_)
                | InGameAction::Diplomacy(diplomacy::Action::Event(_) | diplomacy::Action::TributeClick { .. })
                | InGameAction::ChatInput(chat_input::Action::Event(_))
        )
    }
}

pub(crate) fn pause_menu(screen: &mut pause_menu::PauseMenu, message: pause_menu::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(InGameAction::PauseMenuEvent))
}

pub(crate) fn chat_log(screen: &mut chat_log::ChatLogDialog, message: chat_log::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(InGameAction::ChatEvent))
}

pub(crate) fn hud(screen: &mut hud::HudScreen, message: hud::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(InGameAction::Hud))
}

pub(crate) fn diplomacy(screen: &mut diplomacy::DiplomacyDialog, message: diplomacy::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(InGameAction::Diplomacy))
}

pub(crate) fn chat_input(screen: &mut chat_input::ChatInputDialog, message: chat_input::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(InGameAction::ChatInput))
}
