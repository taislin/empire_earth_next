//! Per-screen action dispatcher (`run_action`) for menus, dialogs, and delegating to specialized bridge adapters.

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::mailbox::{mailbox, ScreenAction};
#[cfg(not(test))]
use super::super::{
    campaign_scenario, chat_input, civ_choice, custom_campaign, diplomacy, file_picker, modal_dialog, settings,
    FORM_CAMPAIGN_SCENARIO, FORM_CUSTOM_CAMPAIGN,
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
            let entity = direct::form_control_by_id(form, control);
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            crate::screens::lobby_form_ffi::dispatch(&mut host, event);
        }
        ScreenAction::LobbyCombo { control, selection, event } => {
            let entity = direct::form_control_by_id(form, control);
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            host.op(crate::screens::lobby_form::EE_SCREENS_OP_LE_TYPE_SELECT, control, 1, selection, 0);
            crate::screens::lobby_form_ffi::dispatch(&mut host, event);
        }
        ScreenAction::LobbyCheckbox { control, checked, event } => {
            let entity = direct::form_control_by_id(form, control);
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            host.op(crate::screens::settings_form::EE_SCREENS_OP_SET_CHECKBOX, control, checked as u32, 0, 0);
            crate::screens::lobby_form_ffi::dispatch(&mut host, event);
        }
        ScreenAction::SaveLoadEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::save_load_ffi::dispatch(&mut host, event);
        }
        ScreenAction::TriggerFormControl(control) => {
            const TRIGGER_BUTTON_UP: isize = 0x3f0; // kControlTriggerButtonUp
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                direct::control_call(ctl, ee_ui::controlobj::EeUiControlCall::FireTrigger, TRIGGER_BUTTON_UP, 0);
            }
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
                let entity = direct::form_control_by_id(form, control);
                let mut host = crate::screens::menus_ffi::Form(form, entity);
                host.op(crate::screens::settings_form::EE_SCREENS_OP_SET_CHECKBOX, control, checked as u32, 0, 0);
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
            diplomacy::Action::TributeClick { control, event } => {
                let entity = direct::form_control_by_id(form, control);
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
                let ctl = direct::control(form, civ_choice::CTL_CIV_LIST);
                if !ctl.is_null() {
                    direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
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
        ScreenAction::ModalDialog(act) => match act {
            modal_dialog::Action::SetEditText(text) => {
                use crate::screens::menus::MenuHost;
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.set_edit_text(modal_dialog::CTL_EDIT, text.as_bytes());
            }
            modal_dialog::Action::TriggerButton(control) => {
                let ctl = direct::control(form, control);
                if !ctl.is_null() {
                    direct::button_virtual_up(ctl);
                }
            }
        },
        // dispatched before the UI's lock (dispatch_actions): the lobby's actions may run its modal loops
        ScreenAction::LanLobby(_)
        | ScreenAction::WonInternet(_)
        | ScreenAction::WonDialogs(_)
        | ScreenAction::WonStaging(_) => unreachable!("the lobby's actions are dispatched outside the UI lock"),
    }
}

/// Safe read-only adapter over a live `EEUIFError` shell form (`FORM_MODAL_DIALOG`).
#[cfg(not(test))]
struct LiveModalDialogHost(Cpp);

#[cfg(not(test))]
impl modal_dialog::ModalDialogHost for LiveModalDialogHost {
    fn label_text(&mut self) -> String {
        let ctl = direct::control(self.0, modal_dialog::CTL_LABEL);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_all_lines(ctl)).into_owned()
    }

    fn label_alignment(&mut self) -> u32 {
        let ctl = direct::control(self.0, modal_dialog::CTL_LABEL);
        if ctl.is_null() {
            return 1;
        }
        direct::label_call(ctl, ee_ui::labelobj::EeUiLabelCall::Alignment, 0, 0).unwrap_or(1) as u32
    }

    fn button_state(&mut self, control: u32) -> (bool, String) {
        use crate::screens::menus::MenuHost;
        // Exact string IDs set by `screens/dialog.rs::show` (`IDS_LOBBY_OK`, `IDS_LOBBY_CANCEL`, `IDS_YES`, `IDS_NO`).
        const IDS_LOBBY_CANCEL: u32 = 30225;
        const IDS_LOBBY_OK: u32 = 30228;
        const IDS_YES: u32 = 30288;
        const IDS_NO: u32 = 30289;

        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return (false, String::new());
        }
        let visible = direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false);
        let lbl = direct::button_text_label(ctl);
        let mut caption = if lbl.is_null() {
            String::new()
        } else {
            String::from_utf8_lossy(&crate::screens::hud_direct::label_text(lbl)).into_owned()
        };
        if visible && caption.is_empty() {
            let no_ctl = direct::control(self.0, modal_dialog::CTL_NO);
            let no_visible = !no_ctl.is_null() && direct::with_fields(no_ctl, |f| f.mDisplayMode == 1).unwrap_or(false);
            let str_id = match control {
                modal_dialog::CTL_OK => {
                    if no_visible {
                        IDS_YES
                    } else {
                        IDS_LOBBY_OK
                    }
                }
                modal_dialog::CTL_NO => IDS_NO,
                modal_dialog::CTL_CANCEL => IDS_LOBBY_CANCEL,
                _ => 0,
            };
            if str_id != 0 {
                let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
                caption = String::from_utf8_lossy(&host.string(str_id)).into_owned();
            }
        }
        (visible, caption)
    }

    fn edit_state(&mut self) -> (bool, String, bool) {
        let ctl = direct::control(self.0, modal_dialog::CTL_EDIT);
        if ctl.is_null() {
            return (false, String::new(), false);
        }
        let visible = direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false);
        let is_password = direct::edit_call(ctl, ee_ui::editobj::EeUiEditCall::IsPasswordBox, 0, 0).unwrap_or(0) != 0;
        let text = if visible {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
            String::from_utf8_lossy(&host.edit_text(modal_dialog::CTL_EDIT)).into_owned()
        } else {
            String::new()
        };
        (visible, text, is_password)
    }
}

/// Reads the live `EEUIFError` modal dialog snapshot from toolkit form `form`.
#[cfg(not(test))]
pub(crate) fn read_modal_dialog_snapshot(form: Cpp) -> modal_dialog::Snapshot {
    modal_dialog::Snapshot::read(&mut LiveModalDialogHost(form))
}
