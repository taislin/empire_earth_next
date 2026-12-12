//! The front-end menus' and shells' actions (lane P3-1): the main menu, single player, settings, the campaign
//! picker, custom campaign, campaign scenario, scenario intro, the file pickers, save game, splash and the modal
//! dialog; and the game tools' (the pilot, P3-0), whose buttons are menu events.

use super::ScreenAction;
use crate::iced_ui::{
    campaign, campaign_scenario, custom_campaign, file_picker, main_menu, modal_dialog, save_game, scenario_intro,
    settings, single_player, splash,
};

/// A front-end screen's action, run by `bridge::menus::run_menu_action` on the sender's form.
#[derive(Debug, PartialEq)]
pub(crate) enum MenuAction {
    /// A menu event (`screens::menus::dispatch`).
    Event(u32),
    /// A main game form's event a model-backed screen's hot key sends (the main menu's media dump:
    /// `screens::main_game::dispatch`).
    MainGameEvent(u32),
    SetEditText {
        control: u32,
        text: String,
    },
    Settings(settings::Action),
    /// A load or save screen's event (`screens::save_load_ffi::dispatch`).
    SaveLoadEvent(u32),
    /// A button of the model-backed screen pressed (`iced_ui::nav_press`: the event its opener hung on it, else its
    /// form's factory's).
    Press(u32),
    ListSelect {
        form: u32,
        control: u32,
        line: u32,
    },
    /// The scenario intro's event (`screens::scenario_screens_ffi::dispatch`).
    ScenarioIntroEvent(u32),
    CustomCampaign(custom_campaign::Action),
    CampaignScenario(campaign_scenario::Action),
    ModalDialog(modal_dialog::Action),
}

impl MenuAction {
    pub(super) fn plays_click_sound(&self) -> bool {
        if let Self::Settings(action) = self {
            return action.plays_click_sound();
        }
        matches!(
            self,
            MenuAction::Event(_)
                | MenuAction::SaveLoadEvent(_)
                | MenuAction::ListSelect { form: save_game::FORM_SAVE_GAME, .. }
                | MenuAction::Press(_)
                | MenuAction::ScenarioIntroEvent(_)
                | MenuAction::CustomCampaign(custom_campaign::Action::Event(_))
                | MenuAction::CampaignScenario(campaign_scenario::Action::Event(_))
                | MenuAction::ModalDialog(modal_dialog::Action::TriggerButton(_))
        )
    }
}

pub(crate) fn main_menu(screen: &mut main_menu::MainMenu, message: main_menu::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(MenuAction::Event))
}

pub(crate) fn single_player(
    screen: &mut single_player::SinglePlayer,
    message: single_player::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(|a| match a {
        single_player::Action::Event(event) => MenuAction::Event(event),
        single_player::Action::SetEditText { control, text } => MenuAction::SetEditText { control, text },
    }))
}

pub(crate) fn settings(screen: &mut settings::SettingsScreen, message: settings::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(MenuAction::Settings))
}

pub(crate) fn campaign(screen: &mut campaign::CampaignPicker, message: campaign::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(MenuAction::Event))
}

pub(crate) fn file_picker(screen: &mut file_picker::FilePicker, message: file_picker::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(|a| match a {
        file_picker::Action::SelectLine { form, control, line } => MenuAction::ListSelect { form, control, line },
        file_picker::Action::Press(control) => MenuAction::Press(control),
    }))
}

pub(crate) fn save_game(screen: &mut save_game::SaveGameDialog, message: save_game::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(|a| match a {
        save_game::Action::SetEditText { control, text } => MenuAction::SetEditText { control, text },
        save_game::Action::SelectLine { form, control, line } => MenuAction::ListSelect { form, control, line },
        save_game::Action::Event(event) => MenuAction::SaveLoadEvent(event),
    }))
}

pub(crate) fn scenario_intro(
    screen: &mut scenario_intro::ScenarioIntroDialog,
    message: scenario_intro::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(MenuAction::ScenarioIntroEvent))
}

pub(crate) fn custom_campaign(
    screen: &mut custom_campaign::CustomCampaignDialog,
    message: custom_campaign::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(MenuAction::CustomCampaign))
}

pub(crate) fn campaign_scenario(
    screen: &mut campaign_scenario::CampaignScenarioScreen,
    message: campaign_scenario::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).map(MenuAction::CampaignScenario))
}

pub(crate) fn splash(screen: &mut splash::SplashScreen, message: splash::Message) -> Vec<ScreenAction> {
    screen.update(message);
    Vec::new()
}

pub(crate) fn modal_dialog(
    screen: &mut modal_dialog::ModalDialogScreen,
    message: modal_dialog::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(MenuAction::ModalDialog))
}
