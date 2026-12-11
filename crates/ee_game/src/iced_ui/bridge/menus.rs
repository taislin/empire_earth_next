//! Screen open readers, per-frame pollers, the Splash host adapter, and the front-end menus' executor
//! (`run_menu_action`, lane P3-1).

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::actions::MenuAction;
#[cfg(not(test))]
use super::super::mailbox::{mailbox, OpenedTexts};
#[cfg(not(test))]
use super::super::{
    campaign, campaign_scenario, chat_input, chat_log, custom_campaign, diplomacy, file_picker, form_id_of, game_tools,
    main_menu, modal_dialog, pause_menu, post_game, save_game, scenario_intro, settings, single_player, splash, won,
    ScreenId,
};
#[cfg(not(test))]
use super::campaign_editor::read_campaign_editor_snapshot;
#[cfg(not(test))]
use super::dialogs::read_modal_dialog_snapshot;
#[cfg(not(test))]
use super::editor::{read_editor_subscreens_snapshot, read_editor_triggers_snapshot, read_scenario_editor_snapshot};
#[cfg(not(test))]
use super::hud::read_hud_snapshot;
#[cfg(not(test))]
use super::setup::{read_civ_builder_snapshot, read_civ_choice_snapshot, read_random_map_snapshot};

/// The texts (or snapshot) of `screen` as it opens, read from its toolkit form `form`.
#[cfg(not(test))]
pub(crate) fn read_opened(screen: ScreenId, form: Cpp) -> OpenedTexts {
    let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
    match screen {
        ScreenId::MainMenu => OpenedTexts::MainMenu(main_menu::Texts::read(&mut host)),
        ScreenId::SinglePlayer => OpenedTexts::SinglePlayer(single_player::Texts::read(&mut host)),
        ScreenId::Settings => OpenedTexts::Settings(Box::new(settings::Texts::read(
            &mut host,
            crate::screens::settings_form_ffi::is_in_game(),
        ))),
        ScreenId::RandomMap => OpenedTexts::RandomMap(Box::new(read_random_map_snapshot())),
        ScreenId::Campaign => {
            // (its open loaded the campaigns' descriptions into the menus' state)
            let menus = crate::screens::menus_ffi::MENUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
            OpenedTexts::Campaign(campaign::Texts::read(&mut host, &menus))
        }
        ScreenId::LoadSave => {
            let snap = file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::LoadGame);
            OpenedTexts::FilePicker(file_picker::FilePickerKind::LoadGame, snap)
        }
        ScreenId::InGameLoad => {
            let snap = file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::InGameLoad);
            OpenedTexts::FilePicker(file_picker::FilePickerKind::InGameLoad, snap)
        }
        ScreenId::ScenarioPicker => {
            let snap = file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::Scenario);
            OpenedTexts::FilePicker(file_picker::FilePickerKind::Scenario, snap)
        }
        ScreenId::PauseMenu => OpenedTexts::PauseMenu(pause_menu::Texts::read(&mut host)),
        ScreenId::ChatLog => OpenedTexts::ChatLog(chat_log::Texts::read(&mut host)),
        ScreenId::PostGame => OpenedTexts::PostGame(Box::new(post_game::Texts::read(&mut host))),
        ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad => {
            OpenedTexts::CivBuilder(Box::new(read_civ_builder_snapshot(form_id_of(form))))
        }
        ScreenId::Hud => {
            let snap = read_hud_snapshot(form);
            OpenedTexts::Hud(Box::new(snap))
        }
        ScreenId::SaveGame => {
            let snap = save_game::Snapshot::read(&mut host);
            OpenedTexts::SaveGame(snap)
        }
        ScreenId::GameTools => OpenedTexts::GameTools(game_tools::Texts::read(&mut host)),
        ScreenId::ScenarioIntro => {
            let mut snap = scenario_intro::Snapshot::read(&mut host);
            snap.backdrop = read_form_backdrop(form);
            OpenedTexts::ScenarioIntro(snap)
        }
        ScreenId::Diplomacy => {
            let snap = diplomacy::Snapshot::read(&mut host);
            OpenedTexts::Diplomacy(Box::new(snap))
        }
        ScreenId::ScenarioEditor => {
            let snap = read_scenario_editor_snapshot(form);
            OpenedTexts::ScenarioEditor(Box::new(snap))
        }
        ScreenId::CustomCampaign => {
            let snap = custom_campaign::Snapshot::read(&mut host);
            OpenedTexts::CustomCampaign(snap)
        }
        ScreenId::CampaignScenario => OpenedTexts::CampaignScenario(Box::new(read_campaign_scenario())),
        ScreenId::CivChoice => {
            let snap = read_civ_choice_snapshot(form);
            OpenedTexts::CivChoice(snap)
        }
        ScreenId::ChatInput => OpenedTexts::ChatInput(chat_input::Snapshot::read(&mut host)),
        ScreenId::Splash => {
            let snap = read_splash_snapshot(form);
            OpenedTexts::Splash(snap)
        }
        ScreenId::EditorSubscreens => {
            let snap = read_editor_subscreens_snapshot(form);
            OpenedTexts::EditorSubscreens(Box::new(snap))
        }
        ScreenId::CampaignEditor => {
            let snap = read_campaign_editor_snapshot(form);
            OpenedTexts::CampaignEditor(Box::new(snap))
        }
        ScreenId::EditorTriggers => {
            let snap = read_editor_triggers_snapshot(form);
            OpenedTexts::EditorTriggers(Box::new(snap))
        }
        ScreenId::LanLobby => {
            let snap = won::read_lan_lobby_snapshot();
            OpenedTexts::LanLobby(Box::new(snap))
        }
        ScreenId::WonInternet => {
            let snap = read_won_internet_snapshot_live();
            OpenedTexts::WonInternet(Box::new(snap))
        }
        ScreenId::WonDialogs => {
            let snap = won::read_won_dialogs_snapshot().unwrap_or_default();
            OpenedTexts::WonDialogs(Box::new(snap))
        }
        ScreenId::WonStaging => {
            let snap = won::read_won_staging_snapshot();
            OpenedTexts::WonStaging(Box::new(snap))
        }
        ScreenId::ModalDialog => OpenedTexts::ModalDialog(read_modal_dialog_snapshot(form)),
    }
}

/// A screen that stays up: its live state read again, handed to the graphics thread when it changed.
#[cfg(not(test))]
pub(crate) fn poll_screen(screen: ScreenId, form: Cpp) {
    if screen == ScreenId::RandomMap {
        let snap = read_random_map_snapshot();
        mailbox(|m| {
            if m.last_random_map.as_ref() != Some(&snap) {
                m.last_random_map = Some(snap.clone());
                m.updated_random_map = Some(Box::new(snap));
            }
        });
    } else if matches!(screen, ScreenId::LoadSave | ScreenId::InGameLoad | ScreenId::ScenarioPicker) {
        let kind = match screen {
            ScreenId::LoadSave => file_picker::FilePickerKind::LoadGame,
            ScreenId::InGameLoad => file_picker::FilePickerKind::InGameLoad,
            _ => file_picker::FilePickerKind::Scenario,
        };
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let snap = file_picker::Snapshot::read(&mut host, kind);
        mailbox(|m| {
            if m.last_file_picker.as_ref() != Some(&snap) {
                m.last_file_picker = Some(snap.clone());
                m.updated_file_picker = Some(snap);
            }
        });
    } else if screen.is_civ_builder() {
        let snap = read_civ_builder_snapshot(form_id_of(form));
        mailbox(|m| {
            if m.last_civ_builder.as_ref() != Some(&snap) {
                m.last_civ_builder = Some(snap.clone());
                m.updated_civ_builder = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::Hud {
        let snap = read_hud_snapshot(form);
        mailbox(|m| {
            if m.last_hud.as_ref() != Some(&snap) {
                m.last_hud = Some(snap.clone());
                m.updated_hud = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::SaveGame {
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let snap = save_game::Snapshot::read(&mut host);
        mailbox(|m| {
            if m.last_save_game.as_ref() != Some(&snap) {
                m.last_save_game = Some(snap.clone());
                m.updated_save_game = Some(snap);
            }
        });
    } else if screen == ScreenId::Diplomacy {
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let snap = diplomacy::Snapshot::read(&mut host);
        mailbox(|m| {
            if m.last_diplomacy.as_ref() != Some(&snap) {
                m.last_diplomacy = Some(snap.clone());
                m.updated_diplomacy = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::ScenarioEditor {
        let snap = read_scenario_editor_snapshot(form);
        mailbox(|m| {
            if m.last_scenario_editor.as_ref() != Some(&snap) {
                m.last_scenario_editor = Some(snap.clone());
                m.updated_scenario_editor = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::CustomCampaign {
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let snap = custom_campaign::Snapshot::read(&mut host);
        mailbox(|m| {
            if m.last_custom_campaign.as_ref() != Some(&snap) {
                m.last_custom_campaign = Some(snap.clone());
                m.updated_custom_campaign = Some(snap);
            }
        });
    } else if screen == ScreenId::CampaignScenario {
        let snap = read_campaign_scenario();
        mailbox(|m| {
            if m.last_campaign_scenario.as_ref() != Some(&snap) {
                m.last_campaign_scenario = Some(snap.clone());
                m.updated_campaign_scenario = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::CivChoice {
        let snap = read_civ_choice_snapshot(form);
        mailbox(|m| {
            if m.last_civ_choice.as_ref() != Some(&snap) {
                m.last_civ_choice = Some(snap.clone());
                m.updated_civ_choice = Some(snap);
            }
        });
    } else if screen == ScreenId::Splash {
        let snap = read_splash_snapshot(form);
        mailbox(|m| {
            if m.last_splash.as_ref() != Some(&snap) {
                m.last_splash = Some(snap.clone());
                m.updated_splash = Some(snap);
            }
        });
    } else if screen == ScreenId::EditorSubscreens {
        let snap = read_editor_subscreens_snapshot(form);
        mailbox(|m| {
            if m.last_editor_subscreens.as_ref() != Some(&snap) {
                m.last_editor_subscreens = Some(snap.clone());
                m.updated_editor_subscreens = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::CampaignEditor {
        let snap = read_campaign_editor_snapshot(form);
        mailbox(|m| {
            if m.last_campaign_editor.as_ref() != Some(&snap) {
                m.last_campaign_editor = Some(snap.clone());
                m.updated_campaign_editor = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::EditorTriggers {
        let snap = read_editor_triggers_snapshot(form);
        mailbox(|m| {
            if m.last_editor_triggers.as_ref() != Some(&snap) {
                m.last_editor_triggers = Some(snap.clone());
                m.updated_editor_triggers = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::LanLobby {
        let snap = won::read_lan_lobby_snapshot();
        mailbox(|m| {
            if m.last_lan_lobby.as_ref() != Some(&snap) {
                m.last_lan_lobby = Some(snap.clone());
                m.updated_lan_lobby = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::WonInternet {
        let snap = read_won_internet_snapshot_live();
        mailbox(|m| {
            if m.last_won_internet.as_ref() != Some(&snap) {
                m.last_won_internet = Some(snap.clone());
                m.updated_won_internet = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::WonDialogs {
        if let Some(snap) = won::read_won_dialogs_snapshot() {
            mailbox(|m| {
                if m.last_won_dialogs.as_ref() != Some(&snap) {
                    m.last_won_dialogs = Some(snap.clone());
                    m.updated_won_dialogs = Some(Box::new(snap));
                }
            });
        }
    } else if screen == ScreenId::WonStaging {
        let snap = won::read_won_staging_snapshot();
        mailbox(|m| {
            if m.last_won_staging.as_ref() != Some(&snap) {
                m.last_won_staging = Some(snap.clone());
                m.updated_won_staging = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::ModalDialog {
        let snap = read_modal_dialog_snapshot(form);
        mailbox(|m| {
            if m.last_modal_dialog.as_ref() != Some(&snap) {
                m.last_modal_dialog = Some(snap.clone());
                m.updated_modal_dialog = Some(snap);
            }
        });
    }
}

/// Whether the toolkit `form`'s control `control` is shown (its display mode 1).
#[cfg(not(test))]
pub(crate) fn control_shown(form: Cpp, control: u32) -> bool {
    let ctl = direct::control(form, control);
    !ctl.is_null() && direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false)
}

#[cfg(not(test))]
struct LiveSplashHost(Cpp);

#[cfg(not(test))]
impl splash::SplashUiHost for LiveSplashHost {
    fn label_text(&mut self, control: u32) -> String {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_text(ctl)).into_owned()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false)
    }

    fn status_bar(&mut self, control: u32) -> (i32, i32) {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return (0, 100);
        }
        let mut f = [0.0f32; 4];
        let cur = direct::status_call(ctl, ee_ui::statusobj::EeUiStatusBarCall::CurrentRangeValue, 0, 0, &mut f)
            .unwrap_or(0) as i32;
        let max =
            direct::status_call(ctl, ee_ui::statusobj::EeUiStatusBarCall::MaxRange, 0, 0, &mut f).unwrap_or(100) as i32;
        (cur, max)
    }

    fn bar_color(&mut self, control: u32) -> [u8; 3] {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return [0; 3];
        }
        let c = ee_ui::direct::status_bar_color(ctl).unwrap_or([0.0; 3]);
        c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
}

#[cfg(not(test))]
pub(in crate::iced_ui) fn read_splash_snapshot(form: Cpp) -> splash::Snapshot {
    splash::Snapshot::read(&mut LiveSplashHost(form))
}

/// The campaign scenario select screen's snapshot: the game's campaign and the screen's model (its scenario list and
/// its map backdrop; the screen is model-backed, so its host has no form).
#[cfg(not(test))]
fn read_campaign_scenario() -> campaign_scenario::Snapshot {
    let mut host = crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut());
    let mut snap = campaign_scenario::Snapshot::read(&mut host);
    snap.backdrop = super::super::with_nav_model(super::super::FORM_CAMPAIGN_SCENARIO, |m| m.backdrop()).flatten();
    snap
}

/// The live dynamic map/campaign backdrop (`id = -2`, `EEUIBMapBackground`) of `form`: the picture its
/// `LoadBackground` kept (decoded once from the toolkit's own image file, `backgrounds_calls::load_map`), while the
/// toolkit shows it (`mIsVisible && mBitmapCount > 0`). No file is read here.
#[cfg(not(test))]
fn read_form_backdrop(form: Cpp) -> Option<super::super::theme::MapBackdrop> {
    const BACKDROP_ID: u32 = 0xffff_fffe;
    let bg = direct::form_background_by_id(form, BACKDROP_ID);
    if bg.is_null() {
        return None;
    }
    direct::with_background(bg, |r| {
        if !(r.mIsVisible && r.mBitmapCount > 0) {
            return None;
        }
        r.mPicture.as_ref()?.downcast_ref::<super::super::theme::MapBackdrop>().cloned()
    })
    .flatten()
}

/// Reads the live WON Internet snapshot directly from `ee_won_lobby` logic state.
#[cfg(not(test))]
fn read_won_internet_snapshot_live() -> super::super::won_internet::Snapshot {
    won::read_won_internet_snapshot()
}

/// What the form of a model-backed screen did when the toolkit pushed it (its open event), now that it is pushed on
/// the screen stack (`nav_push`, on the pusher's UI lock): the main menu's open (the editor and the WON lobby
/// deleted; its labels and hot keys are its model's: `iced_ui::main_menu`), the single player screen's (the player
/// name into its box). The open event the menus set on such a form goes nowhere: there is no form.
#[cfg(not(test))]
pub(in crate::iced_ui) fn nav_opened(screen: ScreenId) {
    match screen {
        ScreenId::MainMenu => run_nav_event(crate::screens::menus::EE_SCREENS_MAIN_OPEN),
        // the player name into its box (the model's)
        ScreenId::SinglePlayer => run_nav_event(crate::screens::menus::EE_SCREENS_SP_OPEN),
        // the campaigns' descriptions loaded (the menus' state, which the screen shows on hover)
        ScreenId::Campaign => run_nav_event(crate::screens::menus::EE_SCREENS_PC_OPEN),
        // its controls' triggers, the campaign list filled and its first line chosen (the dialog's model's)
        ScreenId::CustomCampaign => {
            let mut host = crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut());
            crate::screens::custom_campaign::dispatch(&mut host, crate::screens::custom_campaign::EE_SCREENS_CC_OPEN);
        }
        // its lists' and difficulty box's events, the campaign's scenarios listed and the next one chosen, the
        // difficulty and the campaign's map (the screen's model's): the open event its openers set on form 33
        ScreenId::CampaignScenario => {
            let mut host = crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut());
            crate::screens::scenario_screens_ffi::dispatch(
                &mut host,
                crate::screens::scenario_screens::EE_SCREENS_CS_OPEN,
            );
        }
        _ => {}
    }
}

/// A menus' event run now (no form: the host reaches the manager without one).
#[cfg(not(test))]
fn run_nav_event(event: u32) {
    let mut host = crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut());
    crate::screens::menus::dispatch(&mut host, &crate::screens::menus_ffi::MENUS, event);
}

/// One front-end action on `form` (the UI's lock held; a null `form` for a model-backed screen: the host reaches the
/// manager without one).
#[cfg(not(test))]
pub(super) fn run_menu_action(form: Cpp, action: MenuAction) {
    use super::super::{FORM_CAMPAIGN_SCENARIO, FORM_CUSTOM_CAMPAIGN};
    match action {
        MenuAction::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::menus::dispatch(&mut host, &crate::screens::menus_ffi::MENUS, event);
        }
        MenuAction::MainGameEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_ffi::dispatch(&mut host, event);
        }
        MenuAction::SetEditText { control, text } => {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.set_edit_text(control, text.as_bytes());
        }
        MenuAction::Settings(act) => {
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
        MenuAction::SaveLoadEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::save_load_ffi::dispatch(&mut host, event);
        }
        MenuAction::TriggerFormControl(control) => {
            const TRIGGER_BUTTON_UP: isize = 0x3f0; // kControlTriggerButtonUp
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                direct::control_call(ctl, ee_ui::controlobj::EeUiControlCall::FireTrigger, TRIGGER_BUTTON_UP, 0);
            }
        }
        MenuAction::ListSelect { form: form_id, control, line } => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.op(file_picker::OP_FORM_LIST_SELECT, form_id, control, line, 0);
        }
        MenuAction::ScenarioIntroEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_screens_ffi::dispatch(&mut host, event);
        }
        MenuAction::CustomCampaign(act) => match act {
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
        MenuAction::CampaignScenario(act) => match act {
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
                use crate::screens::scenario_screens::ScenarioHost;
                use crate::screens::settings_form::EE_SCREENS_OP_COMBO_SELECT;
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                // (the box's selection on the screen's model, as the toolkit's box took it)
                host.call(
                    FORM_CAMPAIGN_SCENARIO,
                    EE_SCREENS_OP_COMBO_SELECT,
                    campaign_scenario::CTL_DIFFICULTY_COMBO,
                    level,
                    0,
                    0,
                );
                crate::screens::scenario_screens_ffi::dispatch(&mut host, campaign_scenario::EVENT_DIFFICULTY);
            }
            campaign_scenario::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::scenario_screens_ffi::dispatch(&mut host, event);
            }
        },
        MenuAction::ModalDialog(act) => match act {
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
    }
}
