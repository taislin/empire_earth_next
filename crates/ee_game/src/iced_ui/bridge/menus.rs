//! Screen open readers, per-frame pollers, the Splash host adapter, and the front-end menus' executor
//! (`run_menu_action`, lane P3-1).

#[cfg(not(test))]
use super::super::actions::MenuAction;
#[cfg(not(test))]
use super::super::mailbox::{mailbox, OpenedTexts};
#[cfg(not(test))]
use super::super::{
    campaign, campaign_scenario, chat_input, chat_log, custom_campaign, diplomacy, file_picker, game_tools, main_menu,
    pause_menu, post_game, save_game, scenario_intro, settings, single_player, splash, won, ScreenId,
};
#[cfg(not(test))]
use super::campaign_editor::read_campaign_editor_snapshot;
#[cfg(not(test))]
use super::editor::{read_editor_subscreens_snapshot, read_editor_triggers_snapshot, read_scenario_editor_snapshot};
#[cfg(not(test))]
use super::hud::read_hud_snapshot;
#[cfg(not(test))]
use super::setup::{read_civ_builder_snapshot, read_civ_choice_snapshot, read_random_map_snapshot};

/// Read the opening screen model.
#[cfg(not(test))]
pub(crate) fn read_opened(screen: ScreenId) -> OpenedTexts {
    let mut host = crate::screens::menus_ffi::Form::model();
    match screen {
        ScreenId::MainMenu => OpenedTexts::MainMenu(main_menu::Texts::read(&mut host)),
        ScreenId::SinglePlayer => OpenedTexts::SinglePlayer(single_player::Texts::read(&mut host)),
        ScreenId::Settings => OpenedTexts::Settings(Box::new(settings::Texts::read(
            &mut crate::screens::settings_form_ffi::SettingsSession::new(),
            crate::screens::settings_form_ffi::is_in_game(),
        ))),
        ScreenId::RandomMap => OpenedTexts::RandomMap(Box::new(read_random_map_snapshot())),
        ScreenId::Campaign => {
            // (its open loaded the campaigns' descriptions into the menus' state)
            let menus = crate::screens::menus_ffi::MENUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
            OpenedTexts::Campaign(campaign::Texts::read(&mut host, &menus))
        }
        ScreenId::LoadSave => {
            let snap = read_file_picker(file_picker::FilePickerKind::LoadGame);
            OpenedTexts::FilePicker(file_picker::FilePickerKind::LoadGame, snap)
        }
        ScreenId::InGameLoad => {
            let snap = read_file_picker(file_picker::FilePickerKind::InGameLoad);
            OpenedTexts::FilePicker(file_picker::FilePickerKind::InGameLoad, snap)
        }
        ScreenId::ScenarioPicker => {
            let snap = read_file_picker(file_picker::FilePickerKind::Scenario);
            OpenedTexts::FilePicker(file_picker::FilePickerKind::Scenario, snap)
        }
        // model-backed: its open set its buttons on the screen's model
        ScreenId::PauseMenu => {
            let model = super::super::with_nav_model(super::super::FORM_PAUSE_MENU, |m| m.clone()).unwrap_or_default();
            OpenedTexts::PauseMenu(pause_menu::Texts::read(&mut host, &model))
        }
        // model-backed: the log's lines are its label's in the screen's model (its open event wrote them)
        ScreenId::ChatLog => {
            let (log, centered) = super::super::with_nav_model(super::super::FORM_CHAT_LOG, |m| {
                (m.label(chat_log::CTL_LOG), m.label_centered(chat_log::CTL_LOG))
            })
            .unwrap_or_default();
            OpenedTexts::ChatLog(chat_log::Texts::read(&mut host, &log, centered))
        }
        ScreenId::PostGame => {
            OpenedTexts::PostGame(Box::new(post_game::Texts::read(&mut crate::screens::post_game_ffi::GameHost)))
        }
        ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad => {
            OpenedTexts::CivBuilder(Box::new(read_civ_builder_snapshot(screen)))
        }
        ScreenId::Hud => {
            let snap = read_hud_snapshot();
            OpenedTexts::Hud(Box::new(snap))
        }
        ScreenId::SaveGame => {
            let snap = read_save_game();
            OpenedTexts::SaveGame(snap)
        }
        ScreenId::GameTools => OpenedTexts::GameTools(game_tools::Texts::read(&mut host)),
        ScreenId::ScenarioIntro => {
            // (model-backed: the scenario's map backdrop is the screen's model's)
            let mut snap = scenario_intro::Snapshot::read(&mut host);
            snap.backdrop = super::super::with_nav_model(super::super::FORM_SCENARIO_INTRO, |m| m.backdrop()).flatten();
            OpenedTexts::ScenarioIntro(snap)
        }
        ScreenId::Diplomacy => {
            let snap = diplomacy::Snapshot::read(&mut host);
            OpenedTexts::Diplomacy(Box::new(snap))
        }
        ScreenId::ScenarioEditor => {
            let snap = read_scenario_editor_snapshot();
            OpenedTexts::ScenarioEditor(Box::new(snap))
        }
        ScreenId::CustomCampaign => {
            let snap = read_custom_campaign();
            OpenedTexts::CustomCampaign(snap)
        }
        ScreenId::CampaignScenario => OpenedTexts::CampaignScenario(Box::new(read_campaign_scenario())),
        ScreenId::CivChoice => {
            let snap = read_civ_choice_snapshot();
            OpenedTexts::CivChoice(snap)
        }
        ScreenId::DebugSound => OpenedTexts::DebugSound(Box::new(super::super::debug_sound::Texts::read(&mut host))),
        ScreenId::ChatInput => OpenedTexts::ChatInput(chat_input::Snapshot::read(&mut host)),
        ScreenId::Splash => {
            let snap = read_splash_snapshot();
            OpenedTexts::Splash(snap)
        }
        ScreenId::EditorSubscreens => {
            let snap = read_editor_subscreens_snapshot();
            OpenedTexts::EditorSubscreens(Box::new(snap))
        }
        // model-backed: its controls are the model's
        ScreenId::CampaignEditor => OpenedTexts::CampaignEditor(Box::new(read_campaign_editor_snapshot())),
        ScreenId::EditorTriggers => {
            let snap = read_editor_triggers_snapshot();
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
        ScreenId::ModalDialog => OpenedTexts::ModalDialog(read_modal_dialog_snapshot()),
    }
}

/// A screen that stays up: its live state read again, handed to the graphics thread when it changed.
#[cfg(not(test))]
pub(crate) fn poll_screen(screen: ScreenId) {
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
        let snap = read_file_picker(kind);
        mailbox(|m| {
            if m.last_file_picker.as_ref() != Some(&snap) {
                m.last_file_picker = Some(snap.clone());
                m.updated_file_picker = Some(snap);
            }
        });
    } else if screen.is_civ_builder() {
        let snap = read_civ_builder_snapshot(screen);
        mailbox(|m| {
            if m.last_civ_builder.as_ref() != Some(&snap) {
                m.last_civ_builder = Some(snap.clone());
                m.updated_civ_builder = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::Hud {
        let snap = read_hud_snapshot();
        mailbox(|m| {
            if m.last_hud.as_ref() != Some(&snap) {
                m.last_hud = Some(snap.clone());
                m.updated_hud = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::SaveGame {
        let snap = read_save_game();
        mailbox(|m| {
            if m.last_save_game.as_ref() != Some(&snap) {
                m.last_save_game = Some(snap.clone());
                m.updated_save_game = Some(snap);
            }
        });
    } else if screen == ScreenId::Diplomacy {
        let mut host = crate::screens::menus_ffi::Form::model();
        let snap = diplomacy::Snapshot::read(&mut host);
        mailbox(|m| {
            if m.last_diplomacy.as_ref() != Some(&snap) {
                m.last_diplomacy = Some(snap.clone());
                m.updated_diplomacy = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::ScenarioEditor {
        let snap = read_scenario_editor_snapshot();
        mailbox(|m| {
            if m.last_scenario_editor.as_ref() != Some(&snap) {
                m.last_scenario_editor = Some(snap.clone());
                m.updated_scenario_editor = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::CustomCampaign {
        let snap = read_custom_campaign();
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
        let snap = read_civ_choice_snapshot();
        mailbox(|m| {
            if m.last_civ_choice.as_ref() != Some(&snap) {
                m.last_civ_choice = Some(snap.clone());
                m.updated_civ_choice = Some(snap);
            }
        });
    } else if screen == ScreenId::Splash {
        let snap = read_splash_snapshot();
        mailbox(|m| {
            if m.last_splash.as_ref() != Some(&snap) {
                m.last_splash = Some(snap.clone());
                m.updated_splash = Some(snap);
            }
        });
    } else if screen == ScreenId::EditorSubscreens {
        let snap = read_editor_subscreens_snapshot();
        mailbox(|m| {
            if m.last_editor_subscreens.as_ref() != Some(&snap) {
                m.last_editor_subscreens = Some(snap.clone());
                m.updated_editor_subscreens = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::CampaignEditor {
        let snap = read_campaign_editor_snapshot();
        mailbox(|m| {
            if m.last_campaign_editor.as_ref() != Some(&snap) {
                m.last_campaign_editor = Some(snap.clone());
                m.updated_campaign_editor = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::EditorTriggers {
        let snap = read_editor_triggers_snapshot();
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
        let snap = read_modal_dialog_snapshot();
        mailbox(|m| {
            if m.last_modal_dialog.as_ref() != Some(&snap) {
                m.last_modal_dialog = Some(snap.clone());
                m.updated_modal_dialog = Some(snap);
            }
        });
    }
}

#[cfg(not(test))]
fn menu_string(id: u32) -> String {
    String::from_utf8_lossy(&crate::screens::game_calls::string(id)).into_owned()
}

#[cfg(not(test))]
fn read_file_picker(kind: file_picker::FilePickerKind) -> file_picker::Snapshot {
    let mut snapshot = file_picker::Snapshot::localized(kind, menu_string);
    super::super::with_nav_model(kind.form_id(), |model| snapshot.read_model(kind, model));
    snapshot
}

#[cfg(not(test))]
fn read_save_game() -> save_game::Snapshot {
    let mut snapshot = save_game::Snapshot::localized(crate::screens::ui_objects::in_scenario_editor(), menu_string);
    super::super::with_nav_model(save_game::FORM_SAVE_GAME, |model| snapshot.read_model(model));
    snapshot
}

#[cfg(not(test))]
fn read_modal_dialog_snapshot() -> super::super::modal_dialog::Snapshot {
    mailbox(|m| m.nav.modal().map(|model| model.snapshot.clone())).unwrap_or_default()
}

/// The loading screen's snapshot, from its model.
#[cfg(not(test))]
pub(in crate::iced_ui) fn read_splash_snapshot() -> splash::Snapshot {
    super::super::with_nav_model(splash::FORM_SPLASH, splash::Snapshot::read).unwrap_or_default()
}

#[cfg(not(test))]
fn read_custom_campaign() -> custom_campaign::Snapshot {
    let mut snap = custom_campaign::Snapshot::localized(menu_string);
    super::super::with_nav_model(super::super::FORM_CUSTOM_CAMPAIGN, |model| snap.read_model(model));
    snap
}

/// The campaign scenario select screen's snapshot: the game's campaign and the screen's model (its scenario list and
/// its map backdrop; the screen is model-backed, so its host has no form).
#[cfg(not(test))]
fn read_campaign_scenario() -> campaign_scenario::Snapshot {
    let mut host = crate::screens::menus_ffi::Form::model();
    let mut snap = campaign_scenario::Snapshot::read(&mut host);
    super::super::with_nav_model(super::super::FORM_CAMPAIGN_SCENARIO, |m| snap.read_model(m));
    snap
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
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::custom_campaign::dispatch(&mut host, crate::screens::custom_campaign::EE_SCREENS_CC_OPEN);
        }
        // its controls made from their rows the first time, then the open event the menus or the game set (from the
        // main menu, from the game)
        ScreenId::Settings => crate::screens::settings_form_ffi::opened(),
        // its lists' and difficulty box's events, the campaign's scenarios listed and the next one chosen, the
        // difficulty and the campaign's map (the screen's model's): the open event its openers set on form 33
        ScreenId::CampaignScenario => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::scenario_screens_ffi::dispatch(
                &mut host,
                crate::screens::scenario_screens::EE_SCREENS_CS_OPEN,
            );
        }
        ScreenId::CampaignEditor => super::campaign_editor::opened(),
        // the game paused, its buttons' texts, visibility, help strings and events, its Escape (the screen's model's)
        ScreenId::PostGame => crate::screens::post_game_ffi::opened(),
        ScreenId::PauseMenu => crate::screens::main_game_options_ffi::opened(),
        // its hot keys, the player's recipients checked (hidden for an observer), the radios' events (the model's)
        ScreenId::ChatInput => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::chat_ffi::dispatch(&mut host, crate::screens::chat::EE_SCREENS_CH_OPEN);
        }
        // the players' rows: names, stances, check boxes, the pending tributes at 0, the buttons' events (the model's)
        ScreenId::Diplomacy => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::diplomacy_ffi::dispatch(&mut host, crate::screens::diplomacy::EE_SCREENS_DS_OPEN);
        }
        // the game paused, the log's lines into its label (the screen's model's)
        ScreenId::ChatLog => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::chat_ffi::dispatch(&mut host, crate::screens::chat::EE_SCREENS_CL_OPEN);
        }
        // the map backdrop, the buttons that apply, then the sound, the briefing or the start (the screen's model's):
        // the intro form's open event (its factory's)
        ScreenId::ScenarioIntro => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::scenario_screens_ffi::dispatch(
                &mut host,
                crate::screens::scenario_screens::EE_SCREENS_SI_OPEN,
            );
        }
        // the loading screen's open: its two lines, its humans' names and bars (the screen's model's)
        ScreenId::Splash => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::splash_ffi::dispatch(&mut host, crate::screens::splash::EE_SCREENS_SS_OPEN);
        }
        // the single player load screen's and the scenario load screen's opens (their fills posted)
        ScreenId::LoadSave => run_save_load_event(crate::screens::save_load::EE_SCREENS_SPL_OPEN),
        ScreenId::ScenarioPicker => run_save_load_event(crate::screens::save_load::EE_SCREENS_SCL_OPEN),
        // the open event its opener set (the lobby's load screens: the list filled, Load and Cancel hung, the title)
        ScreenId::InGameLoad => {
            if let Some(event) = super::super::nav_open_event(super::super::FORM_IN_GAME_LOAD) {
                if !crate::screens::lobby_form_ffi::dispatch(event) {
                    super::super::debug_out(&format!(
                        "iced: the load screen's open event {event:#x} is no lobby's
"
                    ));
                }
            }
        }
        // the event its factory hung on its file list's selection change (the selected name into the name box), then
        // its activation (`SL_ACTIVATE`: a save may be handed on again)
        ScreenId::SaveGame => {
            super::super::with_nav_model(super::super::FORM_SAVE_GAME, |m| {
                m.set_selection_event(save_game::CONTROL_FILE_LIST, save_game::list_selection_event())
            });
            run_save_load_event(crate::screens::save_load::EE_SCREENS_SL_ACTIVATE);
        }
        _ => {}
    }
}

/// A load or save screen's event run now (no form: the event's form is the screen pushed last).
#[cfg(not(test))]
fn run_save_load_event(event: u32) {
    let mut host = crate::screens::menus_ffi::Form::model();
    crate::screens::save_load_ffi::dispatch(&mut host, event);
}

/// A menus' event run now (no form: the host reaches the manager without one).
#[cfg(not(test))]
fn run_nav_event(event: u32) {
    let mut host = crate::screens::menus_ffi::Form::model();
    crate::screens::menus::dispatch(&mut host, &crate::screens::menus_ffi::MENUS, event);
}

/// Front-end actions belong to model screens and run under the UI lock.
#[cfg(not(test))]
pub(super) fn run_menu_action(action: MenuAction) {
    use super::super::{FORM_CAMPAIGN_SCENARIO, FORM_CUSTOM_CAMPAIGN};
    match action {
        MenuAction::Event(event) => run_nav_event(event),
        MenuAction::MainGameEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::main_game_ffi::dispatch(&mut host, event);
        }
        MenuAction::SetEditText { control, text } => super::super::nav_set_edit_text(control, text.as_bytes()),
        MenuAction::Settings(action) => crate::screens::settings_form_ffi::act(action.control, action.act),
        MenuAction::SaveLoadEvent(event) => run_save_load_event(event),
        MenuAction::Press(control) => {
            // (a model-backed screen's button: the event its opener hung on it, else its form's)
            super::super::nav_press(control);
        }
        MenuAction::ListSelect { form, control, line } => {
            super::super::with_nav_model(form, |model| {
                if form == save_game::FORM_SAVE_GAME {
                    save_game::select_file(model, line);
                } else {
                    model.list_select(control, line, false);
                }
            });
        }
        MenuAction::ScenarioIntroEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::scenario_screens_ffi::dispatch(&mut host, event);
        }
        // Selection changes return the model's trigger directly. Dispatch it before a following OK or Start,
        // outside the mailbox lock, without also queueing the same event on the UI manager.
        MenuAction::CustomCampaign(act) => {
            if let Some(event) = super::super::with_nav_model(FORM_CUSTOM_CAMPAIGN, |m| act.apply(m)).flatten() {
                let mut host = crate::screens::menus_ffi::Form::model();
                crate::screens::custom_campaign::dispatch(&mut host, event);
            }
        }
        MenuAction::CampaignScenario(act) => {
            if let Some(event) = super::super::with_nav_model(FORM_CAMPAIGN_SCENARIO, |m| act.apply(m)).flatten() {
                let mut host = crate::screens::menus_ffi::Form::model();
                crate::screens::scenario_screens_ffi::dispatch(&mut host, event);
            }
        }
        MenuAction::ModalDialog(act) => {
            let toolkit = super::super::toolkit_stack();
            if mailbox(|m| m.nav.modal_action(&toolkit, act)) {
                crate::screens::ui15a_direct::ui_close_form(std::ptr::null_mut());
            }
        }
    }
}
