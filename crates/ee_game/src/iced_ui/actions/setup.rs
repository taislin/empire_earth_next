//! Game setup's actions (lane P3-2): the random map, the civilization builder and the civilization choice.

use super::ScreenAction;
use crate::iced_ui::{civ_builder, civ_choice, random_map};

/// A setup screen's action, run by `bridge::setup::run_setup_action` on the sender's form.
#[derive(Debug, PartialEq)]
pub(crate) enum SetupAction {
    LobbyEvent {
        control: u32,
        event: u32,
    },
    LobbyCombo {
        control: u32,
        selection: u32,
        event: u32,
    },
    LobbyCheckbox {
        control: u32,
        checked: bool,
        event: u32,
    },
    /// The fixture's act on a control of the lobby's form (its model's): picked, checked or clicked, its event run.
    LobbyAct {
        control: u32,
        act: crate::screens::lobby_model::LobbyAct,
    },
    CivBuilder(civ_builder::Action),
    CivChoice(civ_choice::Action),
}

impl SetupAction {
    pub(super) fn plays_click_sound(&self) -> bool {
        matches!(self, SetupAction::LobbyEvent { .. } | SetupAction::CivChoice(civ_choice::Action::Event(_)))
    }
}

pub(crate) fn random_map(screen: &mut random_map::RandomMap, message: random_map::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(|a| match a {
        random_map::Action::LobbyEvent { control, event } => SetupAction::LobbyEvent { control, event },
        random_map::Action::LobbyCombo { control, selection, event } => {
            SetupAction::LobbyCombo { control, selection, event }
        }
        random_map::Action::LobbyCheckbox { control, checked, event } => {
            SetupAction::LobbyCheckbox { control, checked, event }
        }
    }))
}

/// The builder's actions (its scroll bars' moves among them: the model's lists' first lines shown).
pub(crate) fn civ_builder(
    screen: &mut civ_builder::CivBuilderScreen,
    message: civ_builder::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(SetupAction::CivBuilder))
}

pub(crate) fn civ_choice(screen: &mut civ_choice::CivChoiceScreen, message: civ_choice::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(SetupAction::CivChoice))
}
