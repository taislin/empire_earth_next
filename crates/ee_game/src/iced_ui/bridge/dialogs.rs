//! Per-screen action dispatcher (`run_action`) for menus, dialogs, and delegating to specialized bridge adapters.

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};
#[cfg(not(test))]
use ee_ui::formobj::EeUiFormCall;

#[cfg(not(test))]
use super::super::mailbox::{mailbox, ScreenAction};
#[cfg(not(test))]
use super::super::{
    campaign_scenario, chat_input, civ_choice, custom_campaign, diplomacy, file_picker, settings,
    FORM_CAMPAIGN_SCENARIO, FORM_CIV_CHOICE, FORM_CUSTOM_CAMPAIGN,
};
#[cfg(not(test))]
use super::editor::{
    dispatch_editor_subscreens_action, dispatch_editor_triggers_action, dispatch_scenario_editor_action,
};
#[cfg(not(test))]
use super::hud::dispatch_hud_action;
#[cfg(not(test))]
use super::setup::{dispatch_campaign_editor_action, dispatch_civ_builder_action};

/// One screen action on `form` (the UI's lock held).
#[cfg(not(test))]
pub(super) fn run_action(form: Cpp, action: ScreenAction) {
    match action {
        ScreenAction::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::menus::dispatch(&mut host, &crate::screens::menus_ffi::MENUS, event);
        }
        ScreenAction::SetEditText { control, text } => {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.set_edit_text(control, text.as_bytes());
        }
        ScreenAction::Settings(act) => {
            use crate::screens::settings_form::{SettingsHost, EE_SCREENS_GAME_MASTER_VOLUME};
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            match act {
                settings::Action::Event(event) => {
                    crate::screens::settings_form_ffi::dispatch(&mut host, event);
                }
                settings::Action::SetCheckbox { control, checked } => host.set_checkbox(control, checked),
                settings::Action::CheckRadio { control } => host.check_radio(control),
                settings::Action::SetRange { control, value } => host.set_range(control, value),
                settings::Action::ComboSelect { control, line } => host.combo_select(control, line),
                settings::Action::SetSoundVolume(v) => {
                    let vol = v as u32 as f32 * 0.01f32;
                    host.call_with(EE_SCREENS_GAME_MASTER_VOLUME, vol.to_bits(), 0);
                }
            }
        }
        ScreenAction::LobbyEvent { control, event } => {
            let entity = direct::form_call(form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            crate::screens::lobby_form_ffi::dispatch(&mut host, event);
        }
        ScreenAction::LobbyCombo { control, selection, event } => {
            let entity = direct::form_call(form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            host.op(crate::screens::lobby_form::EE_SCREENS_OP_LE_TYPE_SELECT, control, 1, selection, 0);
            crate::screens::lobby_form_ffi::dispatch(&mut host, event);
        }
        ScreenAction::LobbyCheckbox { control, checked, event } => {
            let entity = direct::form_call(form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            host.op(crate::screens::settings_form::EE_SCREENS_OP_SET_CHECKBOX, control, checked as u32, 0, 0);
            crate::screens::lobby_form_ffi::dispatch(&mut host, event);
        }
        ScreenAction::SaveLoadEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::save_load_ffi::dispatch(&mut host, event);
        }
        ScreenAction::ListSelect { form: form_id, control, line } => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.op(file_picker::OP_FORM_LIST_SELECT, form_id, control, line, 0);
        }
        ScreenAction::PauseMenuEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_options_ffi::dispatch(&mut host, event);
        }
        ScreenAction::ChatEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::chat_ffi::dispatch(&mut host, event);
        }
        ScreenAction::PostGameEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::post_game_ffi::dispatch(&mut host, event);
        }
        ScreenAction::CivBuilder(act) => dispatch_civ_builder_action(form, act),
        ScreenAction::Hud(act) => dispatch_hud_action(form, act),
        ScreenAction::ScenarioIntroEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_screens_ffi::dispatch(&mut host, event);
        }
        ScreenAction::Diplomacy(act) => match act {
            diplomacy::Action::ToggleCheckbox { control, checked, event } => {
                let entity = direct::form_call(form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
                let mut host = crate::screens::menus_ffi::Form(form, entity);
                host.op(crate::screens::settings_form::EE_SCREENS_OP_SET_CHECKBOX, control, checked as u32, 0, 0);
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
            diplomacy::Action::TributeClick { control, event } => {
                let entity = direct::form_call(form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
                let mut host = crate::screens::menus_ffi::Form(form, entity);
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
            diplomacy::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
        },
        ScreenAction::ScenarioEditor(act) => dispatch_scenario_editor_action(form, act),
        ScreenAction::CustomCampaign(act) => match act {
            custom_campaign::Action::SelectCampaign(line) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.op(
                    file_picker::OP_FORM_LIST_SELECT,
                    FORM_CUSTOM_CAMPAIGN,
                    custom_campaign::CTL_CAMPAIGN_LIST,
                    line,
                    0,
                );
                crate::screens::custom_campaign::dispatch(&mut host, custom_campaign::EVENT_SELECT);
            }
            custom_campaign::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::custom_campaign::dispatch(&mut host, event);
            }
        },
        ScreenAction::CampaignScenario(act) => match act {
            campaign_scenario::Action::SelectScenario(line) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.op(
                    file_picker::OP_FORM_LIST_SELECT,
                    FORM_CAMPAIGN_SCENARIO,
                    campaign_scenario::CTL_SCENARIO_LIST,
                    line,
                    0,
                );
                crate::screens::scenario_screens_ffi::dispatch(&mut host, campaign_scenario::EVENT_SELECT_SCENARIO);
            }
            campaign_scenario::Action::SelectDifficulty(level) => {
                use crate::screens::settings_form::SettingsHost;
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.combo_select(campaign_scenario::CTL_DIFFICULTY_COMBO, level);
                crate::screens::scenario_screens_ffi::dispatch(&mut host, campaign_scenario::EVENT_DIFFICULTY);
            }
            campaign_scenario::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::scenario_screens_ffi::dispatch(&mut host, event);
            }
        },
        ScreenAction::CivChoice(act) => match act {
            civ_choice::Action::SelectCiv(line) => {
                use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_L_SELECT};
                let h = &mut crate::screens::civ_whole_ffi::Host;
                let list =
                    crate::screens::civ_whole::upgrade_list(h, FORM_CIV_CHOICE as i64, civ_choice::CTL_CIV_LIST as i64);
                if list != 0 {
                    h.v(EE_SCREENS_CBW_L_SELECT, list, line as i64, 0, 0);
                }
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::civ_choice_ffi::dispatch(&mut host, civ_choice::EVENT_SELECT);
            }
            civ_choice::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::civ_choice_ffi::dispatch(&mut host, event);
            }
        },
        ScreenAction::ChatInput(act) => match act {
            chat_input::Action::SetEditText(text) => {
                use crate::screens::menus::MenuHost;
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.set_edit_text(chat_input::CTL_EDIT, text.as_bytes());
            }
            chat_input::Action::SelectRecipient { control, event } => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.op(crate::screens::settings_form::EE_SCREENS_OP_CHECK_RADIO, control, 0, 0, 0);
                crate::screens::chat_ffi::dispatch(&mut host, event);
            }
            chat_input::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::chat_ffi::dispatch(&mut host, event);
            }
        },
        ScreenAction::PlaySound(path) => {
            mailbox(|m| {
                m.sound_cache.play_ui_sound(path);
            });
        }
        ScreenAction::EditorSubscreens(act) => dispatch_editor_subscreens_action(form, act),
        ScreenAction::CampaignEditor(act) => dispatch_campaign_editor_action(form, act),
        ScreenAction::EditorTriggers(act) => dispatch_editor_triggers_action(form, act),
        // dispatched before the UI's lock (dispatch_actions): the lobby's actions may run its modal loops
        ScreenAction::LanLobby(_)
        | ScreenAction::WonInternet(_)
        | ScreenAction::WonDialogs(_)
        | ScreenAction::WonStaging(_) => unreachable!("the lobby's actions are dispatched outside the UI lock"),
    }
}
