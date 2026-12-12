//! The iced screens (docs/progress/iced-migration-plan.md): which form iced shows, its events and its frame.
//!
//! All screens are drawn by iced. The remaining world forms route input and own simulation state.
//! - The UI thread ([`pump_begin`], [`offer`], from `gamecpp::window_pump`): sets the active form, reads the screen's
//!   texts when it opens, takes the mouse buttons and the wheel while a screen is up (the pointer's moves still go
//!   to the game: the pointer is the game's), and runs the screen events the screen sent, under the UI's lock as
//!   the toolkit runs its own events.
//! - The graphics thread ([`draw_frame`], from `rts::graphics::render`): owns the screens and their iced runtime (the
//!   renderer is not `Send`), loads each screen's pictures and fonts once, and draws the active screen into the frame
//!   (GX's `draw_overlay`) at the game's pointer.
//! - The fixture ([`fixture_lines`], [`fixture_click`]): the active screen's probed widgets in `ui-state.txt` and a
//!   click on one of them.
//!
//! The threads meet in [`Mailbox`], one lock held only around its own reads and writes (never across a screen event
//! or a frame).

pub mod campaign;
pub mod campaign_editor;
pub mod campaign_scenario;
pub mod chat_input;
pub mod chat_log;
pub mod civ_builder;
pub mod civ_choice;
pub mod custom_campaign;
pub mod debug_sound;
pub mod diplomacy;
mod editor_multiline;
pub mod editor_subscreens;
pub mod editor_triggers;
pub mod file_picker;
pub mod game_tools;
#[cfg(test)]
mod golden;
pub mod hud;
pub(crate) mod hud_model;
pub mod lan_lobby;
pub mod main_menu;
pub(crate) mod minimap_flare;
pub mod modal_dialog;
pub mod pause_menu;
pub mod post_game;
pub mod random_map;
pub mod save_game;
pub mod scenario_editor;
pub mod scenario_intro;
pub mod settings;
pub mod single_player;
pub mod splash;
pub mod theme;
pub mod toolkit_text;
pub mod ui_db;
mod won;
pub use won::lobby_covered;
#[cfg(not(test))]
pub use won::{drive_lobby, PumpedEvent};
pub mod won_dialogs;
pub mod won_internet;
pub mod won_staging;

mod actions;
mod bridge;
mod mailbox;
#[cfg(test)]
mod mod_tests;
pub(crate) mod nav;
mod runtime;

pub use runtime::draw_frame;
pub(crate) use runtime::release_graphics_runtime;

#[cfg(test)]
use std::collections::BTreeSet;

use crate::screens::{world_form::Slot, world_stack, world_stack::Handle as Cpp};
use ee_base::plat_ui::event::{PlatKeyData, PlatMouseData, PlatTextData};
use iced_core::{Event, Point, Rectangle};
use mailbox::mailbox;

/// The main menu's form (`dbuiforms.csv`, `main_menu_screen`).
pub const FORM_MAIN_MENU: u32 = 12;
/// The single player menu's form (`dbuiforms.csv`, `single_player_menu`).
pub const FORM_SINGLE_PLAYER: u32 = 6;
/// The game settings screen's form (`dbuiforms.csv`, `game_settings_screen`).
pub const FORM_SETTINGS: u32 = 5;
/// The random map setup / lobby form (`dbuiforms.csv`, `multi_single_setup_screen_lobby`, single-player mode only).
pub const FORM_RANDOM_MAP: u32 = 26;
/// The campaign picker form (`dbuiforms.csv`, `play_campaign_form`).
pub const FORM_CAMPAIGN: u32 = 8;
/// The single player load game form (`dbuiforms.csv`, `single_player_load_game_screen`).
pub const FORM_SP_LOAD: u32 = 13;
/// The in-game load game form (`dbuiforms.csv`, `in_game_scenario_load_game_screen`).
pub const FORM_IN_GAME_LOAD: u32 = 4;
/// The scenario picker form (`dbuiforms.csv`, `scenario_load_screen`).
pub const FORM_SCENARIO_LOAD: u32 = 20;
/// The in-game pause/options menu (`dbuiforms.csv`, `in_game_options_form`).
pub const FORM_PAUSE_MENU: u32 = 28;
/// The in-game chat log / previous messages dialog (`dbuiforms.csv`, `chat_log_form`).
pub const FORM_CHAT_LOG: u32 = 29;
/// The post-game summary screen (`dbuiforms.csv`, `post_game_summary_screen`).
pub const FORM_POST_GAME: u32 = 25;
/// The civilization builder main form (`dbuiforms.csv`, `civbuilder_main_form`).
pub const FORM_CIV_BUILDER: u32 = civ_builder::FORM_CIV_BUILDER;
/// The civilization builder rename dialog (`dbuiforms.csv`, `civbuilder_new_civilization_form`).
pub const FORM_CIV_NAME: u32 = civ_builder::FORM_CIV_NAME;
/// The civilization builder save dialog (`dbuiforms.csv`, `civbuilder_save_civilization_form`).
pub const FORM_CIV_SAVE: u32 = civ_builder::FORM_CIV_SAVE;
/// The civilization builder load dialog (`dbuiforms.csv`, `civbuilder_load_civilization_form`).
pub const FORM_CIV_LOAD: u32 = civ_builder::FORM_CIV_LOAD;
/// The in-game HUD form (`dbuiforms.csv`, `scott_main_game_form`).
pub const FORM_MAIN_GAME: u32 = hud::FORM_MAIN_GAME;
/// The in-game save game dialog (`dbuiforms.csv`, `in_game_scenario_save_game_screen`).
pub const FORM_SAVE_GAME: u32 = save_game::FORM_SAVE_GAME;
/// The game tools menu (`dbuiforms.csv`, `game_tools_menu`).
pub const FORM_GAME_TOOLS: u32 = 9;
/// The scenario intro / briefing / hints dialog (`dbuiforms.csv`, `scenario_intro_screen_briefing_screen`).
pub const FORM_SCENARIO_INTRO: u32 = scenario_intro::FORM_SCENARIO_INTRO;
/// The in-game diplomacy & tribute dialog (`dbuiforms.csv`, `diplomacy_screen`).
pub const FORM_DIPLOMACY: u32 = diplomacy::FORM_DIPLOMACY;
/// The scenario editor main shell (`EEUIFScenarioEditor`, `ui_make.rs`).
pub const FORM_SCENARIO_EDITOR: u32 = scenario_editor::FORM_SCENARIO_EDITOR;
/// The custom campaign picker dialog (`dbuiforms.csv`, `choose_custom_campaign_form`).
pub const FORM_CUSTOM_CAMPAIGN: u32 = custom_campaign::FORM_CUSTOM_CAMPAIGN;
/// The campaign scenario select screen (`dbuiforms.csv`, `campaign_scenario_select_form`).
pub const FORM_CAMPAIGN_SCENARIO: u32 = campaign_scenario::FORM_CAMPAIGN_SCENARIO;
/// The predefined civilization choice screen (`dbuiforms.csv`, `predefined_civ_form`).
pub const FORM_CIV_CHOICE: u32 = civ_choice::FORM_CIV_CHOICE;
/// The in-game chat input popup dialog (`dbuiforms.csv`, `chat_in_game_pop_up_dialog`).
pub const FORM_CHAT_INPUT: u32 = chat_input::FORM_CHAT_INPUT;
/// The selected unit’s debug sound panel.
pub const FORM_DEBUG_SOUND: u32 = 22;
/// The splash / loading screen (`dbuiforms.csv`, `splash_screen`).
pub const FORM_SPLASH: u32 = splash::FORM_SPLASH;
/// The campaign editor screen (`dbuiforms.csv`, `campaign_editor_form`).
pub const FORM_CAMPAIGN_EDITOR: u32 = campaign_editor::FORM_CAMPAIGN_EDITOR;
/// The LAN lobby screen (`EEFormID::kFormMultiplayer` / `ee_won_lobby` LAN mode).
pub const FORM_LAN_LOBBY: u32 = lan_lobby::FORM_LAN_LOBBY;
/// The WON Internet lobby & account screens (`ee_won_lobby` Internet/Login mode).
pub const FORM_WON_INTERNET: u32 = won_internet::FORM_WON_INTERNET;
/// The generic modal dialog (`EEUIFError`, `screens/dialog.rs`).
pub const FORM_MODAL_DIALOG: u32 = modal_dialog::FORM_MODAL_DIALOG;

/// Screens implemented in iced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenId {
    MainMenu,
    SinglePlayer,
    Settings,
    RandomMap,
    Campaign,
    LoadSave,
    InGameLoad,
    ScenarioPicker,
    PauseMenu,
    ChatLog,
    PostGame,
    CivBuilder,
    CivName,
    CivSave,
    CivLoad,
    Hud,
    SaveGame,
    GameTools,
    ScenarioIntro,
    Diplomacy,
    ScenarioEditor,
    CustomCampaign,
    CampaignScenario,
    CivChoice,
    ChatInput,
    Splash,
    EditorSubscreens,
    CampaignEditor,
    EditorTriggers,
    LanLobby,
    WonInternet,
    WonDialogs,
    WonStaging,
    ModalDialog,
    DebugSound,
}

const ALL_SCREENS: [ScreenId; 35] = [
    ScreenId::MainMenu,
    ScreenId::SinglePlayer,
    ScreenId::Settings,
    ScreenId::RandomMap,
    ScreenId::Campaign,
    ScreenId::LoadSave,
    ScreenId::InGameLoad,
    ScreenId::ScenarioPicker,
    ScreenId::PauseMenu,
    ScreenId::ChatLog,
    ScreenId::PostGame,
    ScreenId::CivBuilder,
    ScreenId::CivName,
    ScreenId::CivSave,
    ScreenId::CivLoad,
    ScreenId::Hud,
    ScreenId::SaveGame,
    ScreenId::GameTools,
    ScreenId::ScenarioIntro,
    ScreenId::Diplomacy,
    ScreenId::ScenarioEditor,
    ScreenId::CustomCampaign,
    ScreenId::CampaignScenario,
    ScreenId::CivChoice,
    ScreenId::ChatInput,
    ScreenId::Splash,
    ScreenId::EditorSubscreens,
    ScreenId::CampaignEditor,
    ScreenId::EditorTriggers,
    ScreenId::LanLobby,
    ScreenId::WonInternet,
    ScreenId::WonDialogs,
    ScreenId::WonStaging,
    ScreenId::ModalDialog,
    ScreenId::DebugSound,
];

impl ScreenId {
    /// The toolkit form iced draws in the screen's place (the toolkit then draws nothing of it), or `None` for a
    /// screen that is no toolkit form of its own: the scenario editor's triggers dialog (drawn over the editor's form,
    /// which the toolkit keeps drawing) and the lobbies' staging room and dialogs (no toolkit form). The editor's
    /// sub-dialogs replace the editor's form, as its main shell does.
    pub const fn toolkit_form(self) -> Option<u32> {
        Some(match self {
            ScreenId::MainMenu => FORM_MAIN_MENU,
            ScreenId::SinglePlayer => FORM_SINGLE_PLAYER,
            ScreenId::Settings => FORM_SETTINGS,
            ScreenId::RandomMap => FORM_RANDOM_MAP,
            ScreenId::Campaign => FORM_CAMPAIGN,
            ScreenId::LoadSave => FORM_SP_LOAD,
            ScreenId::InGameLoad => FORM_IN_GAME_LOAD,
            ScreenId::ScenarioPicker => FORM_SCENARIO_LOAD,
            ScreenId::PauseMenu => FORM_PAUSE_MENU,
            ScreenId::ChatLog => FORM_CHAT_LOG,
            ScreenId::PostGame => FORM_POST_GAME,
            ScreenId::CivBuilder => FORM_CIV_BUILDER,
            ScreenId::CivName => FORM_CIV_NAME,
            ScreenId::CivSave => FORM_CIV_SAVE,
            ScreenId::CivLoad => FORM_CIV_LOAD,
            ScreenId::Hud => FORM_MAIN_GAME,
            ScreenId::SaveGame => FORM_SAVE_GAME,
            ScreenId::GameTools => FORM_GAME_TOOLS,
            ScreenId::ScenarioIntro => FORM_SCENARIO_INTRO,
            ScreenId::Diplomacy => FORM_DIPLOMACY,
            ScreenId::ScenarioEditor | ScreenId::EditorSubscreens => FORM_SCENARIO_EDITOR,
            ScreenId::CustomCampaign => FORM_CUSTOM_CAMPAIGN,
            ScreenId::CampaignScenario => FORM_CAMPAIGN_SCENARIO,
            ScreenId::CivChoice => FORM_CIV_CHOICE,
            ScreenId::ChatInput => FORM_CHAT_INPUT,
            ScreenId::DebugSound => FORM_DEBUG_SOUND,
            ScreenId::Splash => FORM_SPLASH,
            ScreenId::CampaignEditor => FORM_CAMPAIGN_EDITOR,
            ScreenId::LanLobby => FORM_LAN_LOBBY,
            ScreenId::WonInternet => FORM_WON_INTERNET,
            ScreenId::ModalDialog => FORM_MODAL_DIALOG,
            ScreenId::EditorTriggers | ScreenId::WonDialogs | ScreenId::WonStaging => return None,
        })
    }

    /// The screen of toolkit form `id` (the scenario editor's form names its main shell: [`screen_for`] picks among
    /// the editor's three screens).
    pub const fn from_form(id: u32) -> Option<ScreenId> {
        match id {
            FORM_MAIN_MENU => Some(ScreenId::MainMenu),
            FORM_SINGLE_PLAYER => Some(ScreenId::SinglePlayer),
            FORM_SETTINGS => Some(ScreenId::Settings),
            FORM_RANDOM_MAP => Some(ScreenId::RandomMap),
            FORM_CAMPAIGN => Some(ScreenId::Campaign),
            FORM_SP_LOAD => Some(ScreenId::LoadSave),
            FORM_IN_GAME_LOAD => Some(ScreenId::InGameLoad),
            FORM_SCENARIO_LOAD => Some(ScreenId::ScenarioPicker),
            FORM_PAUSE_MENU => Some(ScreenId::PauseMenu),
            FORM_CHAT_LOG => Some(ScreenId::ChatLog),
            FORM_POST_GAME => Some(ScreenId::PostGame),
            FORM_CIV_BUILDER => Some(ScreenId::CivBuilder),
            FORM_CIV_NAME => Some(ScreenId::CivName),
            FORM_CIV_SAVE => Some(ScreenId::CivSave),
            FORM_CIV_LOAD => Some(ScreenId::CivLoad),
            FORM_MAIN_GAME => Some(ScreenId::Hud),
            FORM_SAVE_GAME => Some(ScreenId::SaveGame),
            FORM_GAME_TOOLS => Some(ScreenId::GameTools),
            FORM_SCENARIO_INTRO => Some(ScreenId::ScenarioIntro),
            FORM_DIPLOMACY => Some(ScreenId::Diplomacy),
            FORM_SCENARIO_EDITOR => Some(ScreenId::ScenarioEditor),
            FORM_CUSTOM_CAMPAIGN => Some(ScreenId::CustomCampaign),
            FORM_CAMPAIGN_SCENARIO => Some(ScreenId::CampaignScenario),
            FORM_CIV_CHOICE => Some(ScreenId::CivChoice),
            FORM_CHAT_INPUT => Some(ScreenId::ChatInput),
            FORM_DEBUG_SOUND => Some(ScreenId::DebugSound),
            FORM_SPLASH => Some(ScreenId::Splash),
            FORM_CAMPAIGN_EDITOR => Some(ScreenId::CampaignEditor),
            FORM_LAN_LOBBY => Some(ScreenId::LanLobby),
            FORM_WON_INTERNET => Some(ScreenId::WonInternet),
            FORM_MODAL_DIALOG => Some(ScreenId::ModalDialog),
            _ => None,
        }
    }

    /// The screen's layer in the overlay: the screen itself, but one for the civilization builder's four forms (one
    /// iced screen draws the builder and its dialogs).
    const fn layer(self) -> ScreenId {
        match self {
            ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad => ScreenId::CivBuilder,
            other => other,
        }
    }

    /// Whether mouse events outside the screen's panels go on to the game (the HUD and the editors over the map:
    /// see their `hit_rects`).
    const fn passes_through(self) -> bool {
        matches!(self, ScreenId::Hud | ScreenId::ScenarioEditor | ScreenId::EditorTriggers | ScreenId::EditorSubscreens)
    }

    #[cfg(not(test))]
    const fn is_civ_builder(self) -> bool {
        matches!(self, ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad)
    }

    /// Whether the screen is model-backed: its toolkit form is never created, and it lives on the screen stack
    /// ([`nav`]). It has no off path.
    const fn is_model_backed(self) -> bool {
        match self.toolkit_form() {
            Some(form) => matches!(nav::model_backed(form), Some(s) if s as u32 == self as u32),
            None => false,
        }
    }

    /// Whether the screen covers the whole frame (a menu: nothing under it shows, so it is drawn over a cleared
    /// backdrop and a screen before it cannot show through), or lies over the game's frame (the HUD and the in-game
    /// dialogs over the world, the editors over the map, the dialogs over a toolkit form).
    const fn covers_frame(self) -> bool {
        matches!(
            self,
            ScreenId::MainMenu
                | ScreenId::SinglePlayer
                | ScreenId::Settings
                | ScreenId::RandomMap
                | ScreenId::Campaign
                | ScreenId::LoadSave
                | ScreenId::InGameLoad
                | ScreenId::ScenarioPicker
                | ScreenId::PostGame
                | ScreenId::CivBuilder
                | ScreenId::CivName
                | ScreenId::CivSave
                | ScreenId::CivLoad
                | ScreenId::SaveGame
                | ScreenId::GameTools
                | ScreenId::ScenarioIntro
                | ScreenId::CampaignScenario
                | ScreenId::Splash
                | ScreenId::CampaignEditor
                | ScreenId::LanLobby
                | ScreenId::WonInternet
                | ScreenId::WonStaging
        )
    }

    /// What the overlay draws the screen over.
    fn backdrop(self) -> ee_iced::overlay::Backdrop {
        if self.covers_frame() {
            ee_iced::overlay::Backdrop::Clear(iced_core::Color::BLACK)
        } else {
            ee_iced::overlay::Backdrop::Keep
        }
    }

    fn name(self) -> &'static str {
        match self {
            ScreenId::MainMenu => "main menu",
            ScreenId::SinglePlayer => "single player menu",
            ScreenId::Settings => "game settings screen",
            ScreenId::RandomMap => "random map setup",
            ScreenId::Campaign => "campaign picker",
            ScreenId::LoadSave => "load game screen",
            ScreenId::InGameLoad => "in-game load game screen",
            ScreenId::ScenarioPicker => "scenario picker",
            ScreenId::PauseMenu => "pause menu",
            ScreenId::ChatLog => "chat log dialog",
            ScreenId::PostGame => "post-game summary screen",
            ScreenId::CivBuilder => "civilization builder",
            ScreenId::CivName => "civilization builder name dialog",
            ScreenId::CivSave => "civilization builder save dialog",
            ScreenId::CivLoad => "civilization builder load dialog",
            ScreenId::Hud => "in-game HUD",
            ScreenId::SaveGame => "save game dialog",
            ScreenId::GameTools => "game tools menu",
            ScreenId::ScenarioIntro => "scenario intro dialog",
            ScreenId::Diplomacy => "diplomacy dialog",
            ScreenId::ScenarioEditor => "scenario editor",
            ScreenId::CustomCampaign => "custom campaign picker",
            ScreenId::CampaignScenario => "campaign scenario select",
            ScreenId::CivChoice => "civilization choice screen",
            ScreenId::ChatInput => "in-game chat input dialog",
            ScreenId::DebugSound => "debug sound panel",
            ScreenId::Splash => "splash loading screen",
            ScreenId::EditorSubscreens => "scenario editor sub-dialogs",
            ScreenId::CampaignEditor => "campaign editor",
            ScreenId::EditorTriggers => "scenario editor triggers dialog",
            ScreenId::LanLobby => "LAN lobby",
            ScreenId::WonInternet => "WON Internet lobby",
            ScreenId::WonDialogs => "WON multiplayer dialogs",
            ScreenId::WonStaging => "multiplayer staging room",
            ScreenId::ModalDialog => "modal dialog",
        }
    }
}

/// A set of screens (by layer: the civilization builder's forms are one), one bit each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ScreenSet(u64);

const _: () = assert!(ALL_SCREENS.len() <= u64::BITS as usize, "a ScreenSet has a bit for every screen");

impl ScreenSet {
    const fn bit(screen: ScreenId) -> u64 {
        1 << screen.layer() as u32
    }

    fn insert(&mut self, screen: ScreenId) {
        self.0 |= Self::bit(screen);
    }

    #[cfg_attr(test, allow(dead_code))]
    const fn contains(self, screen: ScreenId) -> bool {
        self.0 & Self::bit(screen) != 0
    }
}

/// All world forms in stack order, including covered ones.
#[cfg(not(test))]
fn toolkit_stack() -> Vec<u32> {
    world_stack::stack_snapshot().into_iter().map(|(form, _)| form_id_of(form)).collect()
}

#[cfg(test)]
fn toolkit_stack() -> Vec<u32> {
    Vec::new()
}

/// Only gameplay and the separately constructed editor shell still have
/// native forms. Unknown database IDs have no runtime owner.
pub(crate) fn creates_toolkit_form(id: u32) -> bool {
    matches!(id, FORM_MAIN_GAME | FORM_SCENARIO_EDITOR)
}

#[cfg(test)]
pub(crate) fn creates_toolkit_control(form: u32, slot: u32) -> bool {
    form == FORM_MAIN_GAME && !hud_model::owns_control(slot)
}

/// A model-backed screen can be opened before it is on the stack. Only world
/// forms depend on an allocated manager entry.
pub(crate) fn form_available(id: u32) -> bool {
    nav::model_backed(id).is_some() || (creates_toolkit_form(id) && !world_stack::form_by_id(id).is_null())
}

/// Navigate by screen ID. A swap removes exactly one layer, even when it crosses
/// between an iced overlay and the running game or editor.
pub(crate) fn navigate(id: u32, swap: bool) {
    let replace_world = swap && !nav_pop_swapped();
    if creates_toolkit_form(id) {
        let form = world_stack::form_by_id(id);
        if replace_world {
            world_stack::swap(form);
        } else {
            world_stack::push(form);
        }
    } else {
        if replace_world {
            world_stack::pop();
        }
        nav_push(id);
    }
}

/// Close the top layer and reactivate the one below.
pub(crate) fn close_top() {
    if !nav_pop() {
        world_stack::pop();
    }
}

pub(crate) fn current_form_is(id: u32) -> bool {
    if let Some(top) = nav_top_form() {
        return top == id;
    }
    // World-form lookups preserve the legacy equality of two absent handles.
    creates_toolkit_form(id) && world_stack::current_form_ptr() == world_stack::form_by_id(id)
}

/// The screens' push of form `form` (`EE_SCREENS_OP_PUSH`): a model-backed screen goes on the screen stack, over the
/// toolkit's forms -> true (the toolkit pushes nothing); false for a toolkit form.
pub(crate) fn nav_push(form: u32) -> bool {
    let Some(screen) = nav::model_backed(form) else { return false };
    if screen == ScreenId::ModalDialog {
        return true; // no form to push by id alone, only an owned request can open a dialog
    }
    push_screen(screen, None);
    true
}

fn push_screen(screen: ScreenId, modal: Option<Box<crate::screens::dialog::model::Model>>) {
    let toolkit = toolkit_stack();
    // the toolkit's top form loses the input as it did under a pushed form (`UIManager::Push` deactivated it), when
    // it is the top of all
    if mailbox(|m| m.nav.top(&toolkit)).is_none() {
        toolkit_top_call(Slot::Deactivate);
    }
    mailbox(|m| {
        if modal.is_some() {
            m.modal_changed = true;
            m.nav.push_entry(screen, &toolkit, modal);
        } else {
            m.nav.push(screen, &toolkit);
        }
    });
    sync_top_covered();
    debug_out(&format!("iced: {} pushed (screen stack, over forms {toolkit:?})\n", screen.name()));
    // what its form's open event did, as the toolkit's push ran it: at once, on the pusher's lock, before its row's
    // music (`UIManager::Push` opened the form, then activated it)
    #[cfg(not(test))]
    bridge::menus::nav_opened(screen);
    activate_row_music(screen);
}

/// Edit box `control`'s text in the model of the model-backed screen whose logic runs (its host has no form:
/// `screens::menus_ffi::Form`); empty when there is none.
#[cfg(not(test))]
pub(crate) fn nav_edit_text(control: u32) -> Vec<u8> {
    mailbox(|m| m.nav.model_mut().map(|model| model.edit_text(control))).unwrap_or_default()
}

/// Edit box `control`'s text set in that model.
#[cfg(not(test))]
pub(crate) fn nav_set_edit_text(control: u32, text: &[u8]) {
    mailbox(|m| {
        if let Some(model) = m.nav.model_mut() {
            model.set_edit_text(control, text);
        }
    });
}

/// The model-backed top screen of all, if it is form `form`'s.
fn nav_top_screen(form: u32) -> Option<ScreenId> {
    let toolkit = toolkit_stack();
    mailbox(|m| m.nav.top(&toolkit)).filter(|s| s.toolkit_form() == Some(form))
}

/// A click of control `control` of form `form` when that is the model-backed top screen of all (the fixture's
/// `click`, EE-SIM's), as the toolkit's trigger fired it: the control's event on the navigation queue, which the
/// UI thread's update runs (with no form). `None` when `form` is not that screen; `Some(false)` when the control has
/// no event.
pub(crate) fn nav_click(form: u32, control: u32) -> Option<bool> {
    let screen = nav_top_screen(form)?;
    let Some(event) = nav_control_event(screen, control) else { return Some(false) };
    queue_nav_event(event);
    Some(true)
}

/// The event of control `control` of the model-backed `screen`: the one its opener hung on the button (its model's),
/// else the one its form's factory made, in the game's state now.
fn nav_control_event(screen: ScreenId, control: u32) -> Option<u32> {
    let form = screen.toolkit_form()?;
    let hung = mailbox(|m| m.nav.model_of(form).and_then(|model| model.trigger(control, nav::Trigger::ButtonUp)));
    hung.or_else(|| nav::control_event(screen, control, game_state()))
}

/// A button of the model-backed screen pushed last pressed (its iced press): its event queued as its trigger queued
/// it -> whether it has one.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn nav_press(control: u32) -> bool {
    let Some(screen) = mailbox(|m| m.nav.last_form()).and_then(nav::model_backed) else { return false };
    let Some(event) = nav_control_event(screen, control) else { return false };
    queue_nav_event(event);
    true
}

/// What the load and save screens' events depend on in the game now ([`nav::GameState`]).
#[cfg(not(test))]
fn game_state() -> nav::GameState {
    use crate::screens::save_load::{EE_SCREENS_GAME_IN_EDITOR, EE_SCREENS_GAME_SCREEN_ACTIVE};
    let mut host = crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut());
    nav::GameState {
        screen_active: host.op(EE_SCREENS_GAME_SCREEN_ACTIVE, 0, 0, 0, 0) != 0,
        in_editor: host.op(EE_SCREENS_GAME_IN_EDITOR, 0, 0, 0, 0) != 0,
    }
}

#[cfg(test)]
fn game_state() -> nav::GameState {
    nav::GameState::default()
}

/// The form of the model-backed screen pushed last: the event's form of the logic that runs without a form (its
/// open, its controls' events), as the toolkit handed an event its form.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn nav_event_form() -> Option<u32> {
    mailbox(|m| m.nav.last_form())
}

/// The requesting screen owns the list. Keep file I/O outside the mailbox lock.
#[cfg(not(test))]
pub(crate) fn delete_question(form: u32, control: u32) -> Option<nav::DeleteFile> {
    mailbox(|m| m.nav.delete_question(form, control))
}

#[cfg(not(test))]
pub(crate) fn confirm_delete(target: nav::DeleteFile, remove: impl FnOnce(&[u8]) -> bool) {
    if mailbox(|m| m.nav.delete_row(&target).is_some()) && remove(&target.path()) {
        mailbox(|m| m.nav.file_deleted(target));
    }
}

/// The open event set on model-backed form `form` (0: none), run when it is pushed.
pub(crate) fn set_nav_open_event(form: u32, event: u32) {
    mailbox(|m| m.nav.set_open_event(form, event));
}

/// The open event set on model-backed form `form`, if any.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn nav_open_event(form: u32) -> Option<u32> {
    mailbox(|m| m.nav.open_event(form))
}

/// `SwitchToForm` (`open` false) or `OpenForm` of form `form` when it is a model-backed screen's: the request queued
/// for the UI thread's message (true; the caller posts it), else false (a toolkit form, posted with its form).
pub(crate) fn request_screen(form: u32, open: bool) -> bool {
    let Some(screen) = nav::model_backed(form) else { return false };
    if screen == ScreenId::ModalDialog {
        return false;
    }
    let request = if open { nav::ScreenRequest::Open(screen) } else { nav::ScreenRequest::SwitchTo(screen) };
    mailbox(|m| m.screen_requests.push_back(request));
    true
}

/// Queue the request and its wakeup together. A failed post must not leave an orphan
/// for the next screen request's message to open.
#[cfg(not(test))]
pub(crate) fn request_modal(model: crate::screens::dialog::model::Model) {
    use crate::screens::{ui_objects, ui_thread::EE_SCREENS_UI_MSG_SCREEN_REQUEST};
    if ui_objects::ui().is_some() {
        mailbox(|m| {
            m.screen_requests.push_back(nav::ScreenRequest::Modal(Box::new(model)));
            if ui_objects::ui_post(EE_SCREENS_UI_MSG_SCREEN_REQUEST, std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                m.screen_requests.pop_back();
            }
        });
    }
}

/// The UI thread processes one queued request. A modal carries its entire model and
/// opens directly. Ordinary form requests continue through the screen push/swap ops.
pub(crate) fn take_screen_request() -> Option<(u32, bool)> {
    let request = mailbox(|m| m.screen_requests.pop_front())?;
    match request {
        nav::ScreenRequest::Modal(model) => {
            push_screen(ScreenId::ModalDialog, Some(model));
            None
        }
        other => Some((other.form()?, matches!(other, nav::ScreenRequest::Open(_)))),
    }
}

/// `f` on the model of the model-backed screen of form `form` (its controls' state), if one is on the stack.
pub(crate) fn with_nav_model<R>(form: u32, f: impl FnOnce(&mut nav::Model) -> R) -> Option<R> {
    mailbox(|m| m.nav.model_of(form).map(f))
}

/// List `control` of `screen` when it is the model-backed top screen of all: its lines and its selection, if it has
/// one (EE-SIM's list reads); `None` when it is not.
pub(crate) fn nav_list(screen: ScreenId, control: u32) -> Option<(Vec<Vec<u8>>, Option<u32>)> {
    let toolkit = toolkit_stack();
    mailbox(|m| {
        if m.nav.top(&toolkit) != Some(screen) {
            return None;
        }
        let model = m.nav.model_of(screen.toolkit_form()?)?;
        Some((model.list_lines(control), model.list_selection_checked(control)))
    })
}

/// List `control` of `screen`, the model-backed top screen of all, changed to line `line` as its keys changed it
/// (`ChangeSelectionIndex(line, true, ..)`: the event hung on its selection change queued when it changed) -> whether
/// `screen` is that screen.
pub(crate) fn nav_list_select(screen: ScreenId, control: u32, line: u32) -> bool {
    let toolkit = toolkit_stack();
    let selected = mailbox(|m| {
        if m.nav.top(&toolkit) != Some(screen) {
            return None;
        }
        m.nav.model_of(screen.toolkit_form()?).map(|model| model.list_select(control, line, true))
    });
    match selected {
        Some(fired) => {
            if let Some(event) = fired {
                queue_nav_event(event);
            }
            true
        }
        None => false,
    }
}

/// Model-backed screens have no native form or originating control. Queue
/// only the code, including when the UI thread runs without an Iced pump.
pub(crate) fn queue_nav_event(event: u32) {
    if event == 0 {
        return;
    }
    #[cfg(not(test))]
    if crate::screens::ui_objects::manager().is_none() {
        return;
    }
    mailbox(|m| m.nav_events.push_back(event));
}

/// Release the mailbox before each callback. It can navigate and enqueue
/// more work, which belongs after events already pending in this pass.
pub(crate) fn dispatch_nav_events(mut dispatch: impl FnMut(u32)) {
    while let Some(event) = mailbox(|m| m.nav_events.pop_front()) {
        dispatch(event);
    }
}

/// The control of the model-backed top screen of all (form `form`) whose event is `event` (the fixture's
/// `clickevent`, EE-SIM's search): `None` when `form` is not that screen or no control has it.
pub(crate) fn nav_event_control(form: u32, event: u32) -> Option<u32> {
    let screen = nav_top_screen(form)?;
    // the control its open hung the event on, else the first whose event it is
    let hung = mailbox(|m| m.nav.model_of(form).and_then(|model| model.control_of_trigger(event)));
    hung.or_else(|| nav::event_control(event, |control| nav_control_event(screen, control)))
}

/// The fixture's `screenevent` runs under the UI lock on the screen just published by the poll.
/// World actions run immediately, just as a dialog answer would. Menu events use the navigation queue.
pub(crate) fn fixture_screen_event(form: u32, event: u32) -> bool {
    if let Some(action) = fixture_world_action(form, event) {
        #[cfg(not(test))]
        {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            bridge::run_action(action);
        }
        #[cfg(test)]
        let _ = action;
    } else if nav_top_screen(form).is_some() {
        queue_nav_event(event);
    } else {
        return false;
    }
    true
}

fn fixture_world_action(form: u32, event: u32) -> Option<actions::ScreenAction> {
    use crate::screens::{main_game, main_game_options, scenario_editor as editor};
    use actions::{EditorAction, InGameAction, ScreenAction};
    match form {
        FORM_MAIN_GAME if main_game::is_main_game_event(event) => {
            Some(ScreenAction::InGame(InGameAction::Hud(hud::Action::MainGameEvent(event))))
        }
        FORM_MAIN_GAME if main_game_options::is_options_event(event) => {
            Some(ScreenAction::InGame(InGameAction::Hud(hud::Action::OptionsEvent(event))))
        }
        FORM_SCENARIO_EDITOR
            if (editor::EE_SCREENS_SE_SELECT_ENTRY..=editor::EE_SCREENS_SE_EXIT_WITHOUT_SAVING).contains(&event) =>
        {
            Some(ScreenAction::Editor(EditorAction::ScenarioEditor(scenario_editor::Action::ScenarioEvent(event))))
        }
        _ => None,
    }
}

/// The screens' pop (`EE_SCREENS_OP_POP`): the top screen of all closes when it is a model-backed one -> true (the
/// toolkit pops nothing); false when the toolkit's top form is the top.
pub(crate) fn nav_pop() -> bool {
    pop_screen(true)
}

/// [`nav_pop`] for a swap (`EE_SCREENS_OP_SWAP_FORM`, the UI thread's swap): the screen below is not activated, as
/// the toolkit's `SwapForm` left the form below alone (the main game form's activation would resume the game the
/// screen's opening paused, between the two screens).
pub(crate) fn nav_pop_swapped() -> bool {
    pop_screen(false)
}

/// `PopTo(form)` (the UI thread's 0x419 with a form) of the toolkit's top form: the model-backed screens over it
/// close, the top first, as the toolkit's forms over it did. (When toolkit forms lie over it, their pops prune the
/// screens over them.)
pub(crate) fn nav_pop_over_toolkit() {
    let toolkit = toolkit_stack();
    while mailbox(|m| m.nav.top(&toolkit)).is_some() && pop_screen(true) {}
}

fn pop_screen(activate_below: bool) -> bool {
    let toolkit = toolkit_stack();
    match mailbox(|m| {
        let entry = m.nav.pop_entry(&toolkit)?;
        m.modal_changed |= entry.modal.is_some();
        Some(entry)
    }) {
        Some(entry) => {
            let screen = entry.screen;
            #[cfg(not(test))]
            if let Some(answer) = entry.modal.and_then(|model| model.finish()) {
                crate::screens::dialog_inputs_ffi::post_answer(answer);
            }
            sync_top_covered();
            debug_out(&format!("iced: {} popped (screen stack)\n", screen.name()));
            // its form's close event (the toolkit's Pop closed the form)
            #[cfg(not(test))]
            if screen.is_civ_builder() {
                if let Some(form) = screen.toolkit_form() {
                    crate::screens::civ_builder_ffi::closed(form);
                }
            }
            #[cfg(not(test))]
            if screen == ScreenId::PostGame {
                crate::screens::post_game_ffi::closed();
                if entry.resume_lobby {
                    crate::won_glue::post_return_from_game();
                }
            }
            #[cfg(not(test))]
            if screen == ScreenId::ScenarioIntro {
                // its close event: the briefing's blinking and sound stopped, the backdrop dropped
                let mut host = crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut());
                crate::screens::scenario_screens_ffi::dispatch(
                    &mut host,
                    crate::screens::scenario_screens::EE_SCREENS_SI_CLOSE,
                );
            }
            // the screen below activated as `UIManager::Pop` activated the form below: a model-backed one's music, or
            // the toolkit's top form (the main game form resumes the game its leaving paused)
            if activate_below {
                match mailbox(|m| m.nav.top(&toolkit)) {
                    Some(below) => activate_row_music(below),
                    None => toolkit_top_call(Slot::Activate),
                }
            }
            true
        }
        None => false,
    }
}

const INTRO_MUSIC: &[u8] = br"sounds\EEIntro.mp3";

/// These forms temporarily suppress their usual track when entered from a game.
pub(crate) fn set_row_music(screen: ScreenId, music: &[u8]) {
    match screen {
        ScreenId::ScenarioPicker => mailbox(|m| m.scenario_music = (music != INTRO_MUSIC).then(|| music.to_vec())),
        ScreenId::CivBuilder => with_civ_builder(|m| m.music = music.to_vec()),
        _ => {}
    }
}

/// A model-backed screen's form row's music (`dbuiforms` `mMusicFile`), as `UIForm::Activate` played it: a track, or
/// "none" to stop the music (the builder's row as the game set it: cleared while the builder opens in game).
pub(crate) fn row_music(screen: ScreenId) -> Vec<u8> {
    match screen {
        ScreenId::MainMenu
        | ScreenId::SinglePlayer
        | ScreenId::GameTools
        | ScreenId::Campaign
        | ScreenId::CustomCampaign
        | ScreenId::CampaignScenario
        | ScreenId::CampaignEditor
        | ScreenId::LoadSave
        | ScreenId::RandomMap => INTRO_MUSIC.to_vec(),
        ScreenId::ScenarioPicker => mailbox(|m| m.scenario_music.clone().unwrap_or_else(|| INTRO_MUSIC.to_vec())),
        // The original unbound form had an empty music name. A prompt must not
        // interrupt the track on the screen underneath.
        ScreenId::ModalDialog => Vec::new(),
        ScreenId::PostGame => b"sounds\\Arthurian.mp3".to_vec(),
        ScreenId::CivBuilder => with_civ_builder(|m| m.music.clone()),
        // its events set it while it is open (silent in a game)
        ScreenId::Settings => with_settings(|m| m.music.clone()),
        _ => b"none".to_vec(),
    }
}

/// Opening a screen selects music synchronously. Remember the selection until
/// publication, as an in-game swap may already have restored the default track.
fn activate_row_music(screen: ScreenId) {
    play_row_music(screen);
    mailbox(|m| m.activated_music = Some(screen));
}

/// Play the screen's music independently of the toolkit's form stack.
#[cfg(not(test))]
fn play_row_music(screen: ScreenId) {
    let sound = crate::gamecpp::globals::get!(gSoundManager) as usize;
    ee_audio::sound::menu_music::select(sound, &row_music(screen));
}

#[cfg(test)]
fn play_row_music(screen: ScreenId) {
    let _ = row_music(screen);
}

/// The virtual member `member` (`EE_SCREENS_SV_*`: the form's kind's override, else `UIForm`'s) on the toolkit's top
/// form, if any.
#[cfg(not(test))]
fn toolkit_top_call(member: Slot) {
    let top = world_stack::current_form_ptr();
    if let Some(state) = crate::screens::world_form::get(top) {
        state.dispatch(member);
    }
}

#[cfg(test)]
fn toolkit_top_call(_: Slot) {}

/// The campaign scenario selection screen's manager (an `EECampaignFormManager*`), made on first use: the screens'
/// runtime owns it until the UI manager goes ([`drop_form_managers`]; the screen is model-backed, so no form
/// holds it).
#[cfg(not(test))]
pub(crate) fn campaign_form_manager() -> *mut crate::screens::form_managers::EeScreensCampaignForm {
    mailbox(|m| m.campaign_form.get_or_insert_with(crate::screens::form_managers::CampaignManager::new).as_ptr())
}

/// The scenario intro screen's manager (an `EEUISCIFormManager*`), made on first use, kept as the campaign's is.
#[cfg(not(test))]
pub(crate) fn sci_form_manager() -> usize {
    mailbox(|m| m.intro_form.get_or_insert_with(crate::screens::form_managers::SciManager::new).handle())
}

/// The campaign scenario selection's and the scenario intro's managers deleted (the UI manager's destructor, which
/// deleted the forms that held them), outside the mailbox's lock.
#[cfg(not(test))]
pub(crate) fn drop_form_managers() {
    drop(mailbox(|m| {
        m.nav_events.clear();
        (m.campaign_form.take(), m.intro_form.take())
    }));
}

/// What the fixture reports of model-backed form `form` when it is the top screen of all (the lobby's: its combo
/// boxes and check boxes), else `None`.
pub(crate) fn fixture_lobby_view(form: u32) -> Option<LobbyFixtureView> {
    (form == FORM_RANDOM_MAP && nav_top_form() == Some(form)).then(|| with_lobby(|m| m.fixture_view()))
}

/// The fixture's combo boxes (index, selection, lines) and check boxes (index, checked) of the lobby's form.
pub(crate) type LobbyFixtureView = crate::screens::lobby_model::FixtureView;

/// The fixture's model-backed commands: a control's line picked, checked (a radio button: clicked), clicked, set to
/// a value (a slider) or given a number as its text (an edit box).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FixtureAct {
    Pick(u32),
    Check(bool),
    Click,
    Range(i32),
    Number(u32),
}

/// The list boxes of model-backed form `form` when it is the top screen of all and its model keeps them (the
/// campaign editor's): each control's selection, if it has one, and lines (the fixture's `list` lines).
pub(crate) fn fixture_nav_lists(form: u32) -> Option<nav::ListView> {
    if nav_top_form() != Some(form) {
        return None;
    }
    mailbox(|m| m.nav.model_of(form).map(|model| model.list_view()))
}

/// The fixture's act on control `control` of model-backed form `form` (the lobby's or the settings form's), queued for
/// the UI thread as the screen's action, or on the campaign editor's model as the toolkit's list and edit box took the
/// fixture's `lselect` and `editnum` -> whether `form` is the top screen of all and has such a control.
pub(crate) fn fixture_model_act(form: u32, control: u32, act: FixtureAct) -> bool {
    use crate::screens::lobby_model::LobbyAct;
    if nav_top_form() != Some(form) {
        return false;
    }
    if form == FORM_CAMPAIGN_EDITOR {
        return match act {
            // `ChangeSelection(line, true, ..)`: the list's event fires when the selection changed
            FixtureAct::Pick(line) => {
                let lines = mailbox(|m| m.nav.model_of(form).map(|model| model.list_count(control))).unwrap_or(0);
                line < lines && nav_list_select(ScreenId::CampaignEditor, control, line)
            }
            FixtureAct::Number(n) => {
                mailbox(|m| m.nav.model_of(form).map(|model| model.set_edit_text(control, n.to_string().as_bytes())))
                    .is_some()
            }
            _ => false,
        };
    }
    let action: actions::ScreenAction = match form {
        FORM_RANDOM_MAP => {
            let act = match act {
                FixtureAct::Pick(line) => LobbyAct::Pick(line),
                FixtureAct::Check(checked) => LobbyAct::Check(checked),
                FixtureAct::Click => LobbyAct::Click,
                FixtureAct::Range(_) | FixtureAct::Number(_) => return false,
            };
            actions::SetupAction::LobbyAct { control, act }.into()
        }
        FORM_SETTINGS => {
            let Some(action) = with_settings(|m| settings::Action::from_fixture(m, control, act)) else {
                return false;
            };
            actions::MenuAction::Settings(action).into()
        }
        _ => return false,
    };
    mailbox(|m| m.outbox.push(action));
    true
}

/// The game lobby's form's model (`screens::lobby_model::LobbyControls`, the iced runtime's) for `f`, under the
/// mailbox's lock: `f` is a leaf (it must not reach the mailbox), so the fixture's poll may read the model too.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn with_lobby<R>(f: impl FnOnce(&mut crate::screens::lobby_model::LobbyControls) -> R) -> R {
    mailbox(|m| f(&mut m.lobby))
}

/// The game settings form's model (`screens::settings_model::SettingsControls`, the iced runtime's) for `f`, under
/// the mailbox's lock for the one leaf op (never across a host call), so the fixture's poll may read it too.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn with_settings<R>(f: impl FnOnce(&mut crate::screens::settings_model::SettingsControls) -> R) -> R {
    mailbox(|m| f(&mut m.settings))
}

/// The fixture's `lselect` on list `control` of the model-backed `screen`, the top screen of all -> whether it was.
pub(crate) fn fixture_nav_list_select(screen: ScreenId, control: u32, line: u32) -> bool {
    let has_list = screen.toolkit_form().and_then(|form| with_nav_model(form, |m| m.has_list(control)));
    has_list == Some(true) && nav_list_select(screen, control, line)
}

/// The fixture's view of the settings form's model when it is the top screen (its form id).
pub(crate) fn fixture_settings_view(form: u32) -> Option<crate::screens::settings_model::FixtureView> {
    (form == FORM_SETTINGS && nav_top_form() == Some(form)).then(|| with_settings(|m| m.fixture_view()))
}

/// The civilization builder's forms' model (`screens::civ_builder_model::CivBuilderForms`, the iced runtime's) for
/// `f`: taken out of the mailbox for the call, so that `f` may reach the mailbox (the screen stack) itself.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn with_civ_builder<R>(f: impl FnOnce(&mut crate::screens::civ_builder_model::CivBuilderForms) -> R) -> R {
    let mut model = mailbox(|m| std::mem::take(&mut m.civ_builder));
    let r = f(&mut model);
    mailbox(|m| m.civ_builder = model);
    r
}

/// The civilization choice's model (`screens::civ_choice::CivChoice`, the iced runtime's) for `f`: taken out of the
/// mailbox for the call, so that `f` may reach the mailbox (the screen stack) itself.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn with_civ_choice<R>(f: impl FnOnce(&mut crate::screens::civ_choice::CivChoice) -> R) -> R {
    let mut model = mailbox(|m| std::mem::take(&mut m.civ_choice));
    let r = f(&mut model);
    mailbox(|m| m.civ_choice = model);
    r
}

/// HUD close queued the return. A summary installed by that swap must stay visible until Exit.
#[cfg(not(test))]
pub(crate) fn defer_lobby_return() -> bool {
    let toolkit = toolkit_stack();
    mailbox(|m| m.nav.defer_lobby_return(&toolkit))
}

/// The form id of the top screen of all when it is a model-backed one (`EE_SCREENS_OP_CURRENT_FORM_IS`, the
/// fixture's `form` line).
pub(crate) fn nav_top_form() -> Option<u32> {
    let toolkit = toolkit_stack();
    mailbox(|m| m.nav.top(&toolkit)).and_then(ScreenId::toolkit_form)
}

/// Whether the model-backed screen of form `form` is drawn (`IsFormVisible`: up, or under a form that does not cover
/// it).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn nav_drawn(form: u32) -> bool {
    let toolkit = toolkit_stack();
    mailbox(|m| m.nav.drawn(&toolkit).iter().any(|(s, _)| s.toolkit_form() == Some(form)))
}

/// A loading overlay gives way to a new world. With no overlay, replace the current world.
pub(crate) fn swap_toolkit_form(form: Cpp) {
    if nav_pop_swapped() {
        world_stack::push(form);
    } else {
        world_stack::swap(form);
    }
}

#[cfg(not(test))]
fn sync_top_covered() {
    world_stack::set_top_covered(nav_top_form().is_some());
}

#[cfg(test)]
fn sync_top_covered() {}

/// Visible fixture screens, bottom to top. Call under the UI lock.
pub(crate) fn fixture_navigation() -> Vec<u32> {
    let stack = toolkit_stack();
    mailbox(|m| m.nav.merged(&stack))
}

/// Reuse the HUD's panel bounds. A drag stays with the world across the edge of a panel.
#[cfg(not(test))]
pub(crate) fn cursor_on_map() -> bool {
    let p = crate::gamecpp::msg_direct::mouse_position();
    mailbox(|m| map_cursor(m, Point::new(p.x, p.y)))
}

fn map_cursor(m: &mailbox::Mailbox, point: Point) -> bool {
    m.stack.last() == Some(&ScreenId::Hud)
        && m.top_form == hud::FORM_MAIN_GAME
        && !m.hud_mouse_captured
        && (m.hud.world_capture() || !hud::is_point_in_rects(point, &m.hud_hit_rects))
}

/// Match the HUD's input routing. Reject order clicks when another screen is up,
/// input is still starting, or the pointer is captured by the UI.
pub(crate) fn fixture_mouseover() -> Option<i64> {
    if crate::gamecpp::globals::get!(gMouse).is_null() {
        return None;
    }
    let pointer = crate::gamecpp::msg_direct::mouse_position();
    let point = Point::new(pointer.x, pointer.y);
    mailbox(|m| hud_mouseover(m, point))
}

fn hud_mouseover(m: &mailbox::Mailbox, point: Point) -> Option<i64> {
    if m.stack.last() != Some(&ScreenId::Hud)
        || m.top_form != hud::FORM_MAIN_GAME
        || m.hud_mouse_captured
        || m.hud_hit_rects.is_empty()
    {
        return None;
    }
    if !hud::is_point_in_rects(point, &m.hud_hit_rects) {
        return Some(-1);
    }
    let key = m.probed.iter().rev().find(|p| !p.key.is_empty() && p.bounds.contains(point)).map(|p| p.key);
    // -1 is the game view. -2 is a HUD panel without its own numeric slot.
    let slot =
        key.and_then(|key| m.hud_db.as_ref()?.controls.iter().find(|c| hud::probe_key_for_control(c.index) == key));
    Some(slot.map_or(-2, |c| i64::from(c.index)))
}

#[cfg(not(test))]
/// The top form and its id (0 when there is none).
fn top_form() -> (Cpp, u32) {
    let form = world_stack::current_form_ptr();
    (form, form_id_of(form))
}

/// The UI thread, before each window event: the iced screens up (and the forms the toolkit draws), each new one's
/// texts, each other one's refreshes, and the screen actions the top screen sent; then the pass counted (the
/// fixture's [`await_pump`]). Only on the window pump's thread: the pass reads the toolkit's forms and the screens'
/// shared scratch and runs their actions, which are that thread's (a pass from another thread raced it).
#[cfg(not(test))]
pub fn pump_begin() {
    if !ee_base::ts::on_pump_thread() {
        debug_out("iced: pump_begin off the UI thread ignored\n");
        return;
    }
    pump_pass();
    mailbox(|m| m.pumps = m.pumps.wrapping_add(1));
}

/// Waits up to `timeout` for the UI thread to finish a pump of the iced screens begun after this call (a thread's
/// wait for the screens to follow a change it made, the fixture's) -> whether one finished.
pub fn await_pump(timeout: std::time::Duration) -> bool {
    let start = mailbox(|m| m.pumps);
    let end = std::time::Instant::now() + timeout;
    loop {
        // two passes: the one under way at the call may have begun before the change
        if mailbox(|m| m.pumps).wrapping_sub(start) >= 2 {
            return true;
        }
        if std::time::Instant::now() >= end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(not(test))]
fn pump_pass() {
    hud_model::dialog::pump();
    if let Some(copied) = mailbox(|m| m.clipboard_out.take()) {
        ee_base::plat_winit::exports::set_clipboard_text(&copied);
    }
    let (stack, ids, top_form, was, opened, modal_changed) = crate::gamecpp::with_world_read_lock(|| {
        let stack = iced_stack();
        let ids: Vec<ScreenId> = stack.iter().map(|&(screen, _)| screen).collect();
        sync_top_covered();
        // the fixture's iclick / itype name the screen's form: a lobby screen stands in for the lobby's own window (its
        // stack entry carries the toolkit's form under the lobby), so it names its own
        let top_form = stack.last().map_or(0, |&(screen, form)| {
            if won::is_lobby_screen(screen) {
                screen.toolkit_form().unwrap_or(lan_lobby::FORM_LAN_LOBBY)
            } else if screen.is_model_backed() {
                screen.toolkit_form().unwrap_or(0)
            } else {
                form_id_of(form)
            }
        });
        // The stack already contains each visible form above the HUD in draw order. Only
        // toolkit forms have a clipping rectangle. Model-backed dialogs supply a null form.
        if let Some(hud) = ids.iter().position(|&id| id == ScreenId::Hud) {
            let covers = stack[hud + 1..]
                .iter()
                .filter_map(|&(_, form)| crate::screens::world_form::get(form).map(|f| f.rectangle()))
                .map(|r| [r.left, r.top, r.right, r.bottom])
                .collect();
            mailbox(|m| m.hud.covering_rects = covers);
        }
        let (was, modal_changed) = mailbox(|m| (m.stack.clone(), std::mem::take(&mut m.modal_changed)));
        let mut opened = Vec::new();
        for &screen in &ids {
            if was.contains(&screen) && !(modal_changed && screen == ScreenId::ModalDialog) {
                bridge::menus::poll_screen(screen);
            } else {
                opened.push(bridge::menus::read_opened(screen));
            }
        }
        (stack, ids, top_form, was, opened, modal_changed)
    });
    let top_changed = was.last() != ids.last() || (modal_changed && ids.last() == Some(&ScreenId::ModalDialog));
    if ids != was {
        // the UI thread's half of a screen change (the graphics thread logs its layers as it draws them): a screen
        // that never shows has this line and not the other
        debug_out(&format!("iced: stack {ids:?} published\n"));
    }
    if let Some(top) = mailbox(|m| m.uncovered_music(ids.last().copied())) {
        // uncovered (a toolkit form over it closed): its form's activation, the row's music
        play_row_music(top);
    }
    let redraw = !opened.is_empty() || ids.len() < was.len();
    mailbox(|m| {
        if top_changed {
            // the input and the actions were the old top screen's
            m.events.clear();
            m.outbox.clear();
            m.probed.clear();
            m.hud_hit_rects.clear();
            m.hud_mouse_captured = false;
            m.text_focused = false;
            m.focusable_bounds.clear();
        }
        if ids.is_empty() {
            m.sound_cache.clear();
        }
        for texts in &opened {
            m.remember_opened(texts);
        }
        m.opened.extend(opened);
        m.stack = ids;
        m.top_form = top_form;
    });
    if redraw {
        crate::frame::request_redraw();
    }
    let Some(&sender) = stack.last() else { return };
    bridge::dispatch_actions(sender, || crate::gamecpp::with_world_read_lock(iced_stack).last().copied());
}

/// The toolkit id of `form` (0 for none).
#[cfg(not(test))]
fn form_id_of(form: Cpp) -> u32 {
    crate::screens::world_form::get(form).map_or(0, |f| f.id())
}

/// Visible layers, bottom first. Lobby layers replace the underlying world forms.
#[cfg(not(test))]
fn iced_stack() -> Vec<(ScreenId, Cpp)> {
    if let Some(lobby) = won::lobby_screens() {
        let (top, _) = top_form();
        return lobby.into_iter().map(|screen| (screen, top)).collect();
    }
    if crate::screens::ui_objects::manager().is_none() {
        return Vec::new();
    }
    let stack = world_stack::stack_snapshot();
    let mut toolkit = Vec::with_capacity(stack.len());
    let mut visible = Vec::new();
    for (index, (form, shown)) in stack.into_iter().enumerate() {
        if form.is_null() {
            continue;
        }
        let id = form_id_of(form);
        toolkit.push(id);
        if shown {
            visible.push((id, form, index));
        }
    }
    let layers = visible_layers(&visible, |&(id, _, _)| screen_for(id));
    let toolkit_iced: Vec<(ScreenId, Cpp, usize)> =
        layers.into_iter().map(|(screen, (_, form, index))| (screen, form, index)).collect();
    // the model-backed screens drawn, each under the toolkit's forms stacked over it: no toolkit form (a null one;
    // their hosts reach the manager without it)
    let drawn = mailbox(|m| {
        m.nav.prune(&toolkit);
        m.nav.drawn(&toolkit)
    });
    nav::merge(&toolkit_iced, &drawn, std::ptr::null_mut())
}

/// The active scenario editor tab selects the shell, a sub-dialog, or the trigger page.
#[cfg(not(test))]
fn screen_for(id: u32) -> Option<ScreenId> {
    if id == FORM_SCENARIO_EDITOR {
        let tab = crate::screens::editor_form_ffi::editor_snapshot().current_tab;
        return Some(editor_screen(tab == 4, editor_subscreens::is_subscreen_tab(tab)));
    }
    ScreenId::from_form(id)
}

/// Map-editing tabs leave clicks over the map to the editor shell.
const fn editor_screen(triggers_tab: bool, sub_dialog_tab: bool) -> ScreenId {
    if triggers_tab {
        ScreenId::EditorTriggers
    } else if sub_dialog_tab {
        ScreenId::EditorSubscreens
    } else {
        ScreenId::ScenarioEditor
    }
}

/// Resolve the visible top segment. Dialogs sharing a layer use the uppermost form.
fn visible_layers<T: Copy>(visible: &[T], screen_of: impl Fn(&T) -> Option<ScreenId>) -> Vec<(ScreenId, T)> {
    let mut layers: Vec<(ScreenId, T)> = Vec::new();
    for form in visible.iter().rev() {
        let Some(screen) = screen_of(form) else { break };
        if !layers.iter().any(|(s, _)| s.layer() == screen.layer()) {
            layers.push((screen, *form));
        }
    }
    layers.reverse();
    layers
}

/// Whether the top screen takes a mouse `event` (the game then does not see it). A screen over the whole of the
/// game takes them all; one that passes through (the HUD, the editors) takes those over its panels (`over_panel`),
/// and the release of a press it took (`captured`, kept across events).
fn takes_mouse(passes_through: bool, event: &Event, over_panel: bool, captured: &mut bool) -> bool {
    if !passes_through {
        return true;
    }
    match event {
        Event::Mouse(iced_core::mouse::Event::ButtonPressed(_)) => {
            *captured = over_panel;
            over_panel
        }
        Event::Mouse(iced_core::mouse::Event::ButtonReleased(_)) => {
            let took = *captured || over_panel;
            *captured = false;
            took
        }
        _ => over_panel,
    }
}

/// Where a keyboard, text or window event goes while an iced screen is up: the top screen gets it (`deliver`), and
/// the game does not (`consume`) only while a text input of the screen holds the focus. Escape always goes on as
/// well: the toolkit's form under the screen closes the dialog as its cancel button would, as it did when the
/// toolkit drew it (Enter in a text input is the input's: its submit sends the form's default event). A
/// model-backed screen on top (`owns_keys`) has no toolkit form under it: every key is the screen's (the form below
/// it is another screen's, whose hotkeys must not fire), Escape included; the window's events still go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyRoute {
    deliver: bool,
    consume: bool,
}

fn key_route(screen_up: bool, text_focused: bool, owns_keys: bool, event: &Event) -> KeyRoute {
    let keyboard = matches!(event, Event::Keyboard(_) | Event::InputMethod(_));
    KeyRoute {
        deliver: screen_up,
        consume: screen_up && keyboard && (owns_keys || text_focused && !ee_iced::events::is_escape(event)),
    }
}

/// The UI thread: a window event for the top screen; true when the screen took it (the game does not see it).
/// Mouse buttons and the wheel by [`takes_mouse`]; keys, text (and the IME's composition) and the window's focus by
/// [`key_route`]. The pointer's moves stay the game's (the pointer is the game's).
pub fn offer(event_type: u32, key: &PlatKeyData, mouse: &PlatMouseData, text: &PlatTextData) -> bool {
    use ee_iced::events::{self, KeyInput, TextInput};
    // A modifier key alone need not map to an iced key. Also refresh the HUD from each mouse
    // button's own modifier snapshot when the key was pressed before the HUD opened.
    let modifiers = match event_type {
        events::PLAT_EVENT_KEY_DOWN | events::PLAT_EVENT_KEY_UP => Some(key.modifiers),
        events::PLAT_EVENT_MOUSE_DOWN | events::PLAT_EVENT_MOUSE_UP => Some(mouse.modifiers),
        _ => None,
    };
    if let Some(bits) = modifiers {
        mailbox(|m| {
            if m.stack.last() == Some(&ScreenId::Hud) {
                let changed = iced_core::keyboard::Event::ModifiersChanged(events::modifiers(bits));
                m.events.push((Event::Keyboard(changed), None));
            }
        });
    }
    if let Some(event) = events::mouse_event(event_type, mouse.button, mouse.wheel) {
        return offer_mouse(event);
    }
    let input = events::key_event(KeyInput {
        event_type,
        virtual_key: key.virtual_key,
        modifiers: key.modifiers,
        repeat: key.repeat != 0,
    })
    .or_else(|| {
        events::text_event(TextInput { event_type, bytes: &text.text, cursor: text.cursor, length: text.length })
    })
    .or_else(|| events::window_event(event_type));
    let Some(event) = input else { return false };
    let (screen_up, focused, owns_keys) =
        mailbox(|m| (!m.stack.is_empty(), m.text_focused, m.stack.last().is_some_and(|s| s.is_model_backed())));
    let route = key_route(screen_up, focused, owns_keys, &event);
    if !route.deliver {
        return false;
    }
    if owns_keys {
        let top = mailbox(|m| m.stack.last().copied());
        if let Some(action) = top.and_then(|top| hot_key_action(top, &event, focused)) {
            // a hot key of its form's: its event in the key's slot (press or release), as the toolkit's hot keys
            mailbox(|m| m.outbox.push(action));
            return true;
        }
    }
    deliver_key(event, focused);
    route.consume
}

/// The action of a hot key of the model-backed screen `screen` (what its form's hot keys did) for a key event, with
/// a text input of the screen focused or not (`focused`: the main menu's keys and Enter are the input's then).
fn hot_key_action(screen: ScreenId, event: &Event, focused: bool) -> Option<actions::ScreenAction> {
    use actions::{InGameAction, ScreenAction};
    use iced_core::keyboard::{key::Named, Event as Key, Key as K};
    match (screen, event) {
        (ScreenId::MainMenu, Event::Keyboard(Key::KeyReleased { key, modifiers, .. })) if !focused => {
            main_menu::hot_key_event(key, *modifiers)
                .map(|code| ScreenAction::Menu(actions::MenuAction::MainGameEvent(code)))
        }
        // the hot keys its open added on the screen's model, which fire on the key's press: the pause menu's Escape
        // (Return to Game), the chat input's Escape, Tab and Shift+Tab (the recipients) and Enter (sent)
        (
            ScreenId::PauseMenu | ScreenId::ChatInput,
            Event::Keyboard(Key::KeyPressed { key: K::Named(named), modifiers, repeat: false, .. }),
        ) => {
            let key = match named {
                Named::Escape => nav::HotKey::KEY_ESCAPE,
                Named::Tab => nav::HotKey::KEY_TAB,
                // a focused input's Enter is its submit (the line it holds sent with it)
                Named::Enter if !focused => nav::HotKey::KEY_RETURN,
                _ => return None,
            };
            let modifier = if modifiers.shift() { nav::HotKey::KEY_SHIFT } else { nav::HotKey::NO_MODIFIER };
            let code = nav_hot_key(screen, key, modifier)?;
            Some(match screen {
                ScreenId::PauseMenu => ScreenAction::InGame(InGameAction::PauseMenuEvent(code)),
                _ => ScreenAction::InGame(InGameAction::ChatInput(chat_input::Action::Event(code))),
            })
        }
        _ => None,
    }
}

/// The event of model-backed `screen`'s hot key on `key` with `modifier`, if the screen is up and has one.
fn nav_hot_key(screen: ScreenId, key: u32, modifier: u32) -> Option<u32> {
    let form = screen.toolkit_form()?;
    mailbox(|m| m.nav.model_of(form).and_then(|model| model.hot_key(key, modifier)))
}

/// A keyboard, text or window event to the top screen; for a paste into its focused input (`focused`), the
/// platform's clipboard is read here, on the window's thread.
fn deliver_key(event: Event, focused: bool) {
    let pasted =
        (focused && ee_iced::events::is_paste(&event)).then(ee_base::plat_winit::exports::clipboard_text).flatten();
    mailbox(|m| {
        if pasted.is_some() {
            m.clipboard_in = pasted;
        }
        m.events.push((event, None));
    });
}

/// Updates `text_focused` synchronously when a left mouse press is delivered to the top iced screen,
/// so the very first keystroke after clicking into a text input in the same frame is consumed by iced
/// instead of leaking to a game hotkey.
fn update_focus_on_mouse(event: &Event, point: Point, focusable_bounds: &[Rectangle], text_focused: &mut bool) {
    if matches!(event, Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Left))) {
        *text_focused = focusable_bounds.iter().any(|r| r.contains(point));
    }
}

pub(crate) fn offer_mouse(event: Event) -> bool {
    let pointer = crate::gamecpp::msg_direct::mouse_position();
    let point = Point::new(pointer.x, pointer.y);
    mailbox(|m| {
        let Some(top) = m.stack.last().copied() else { return false };
        // A drag that starts on the map keeps its release even if the pointer crosses a panel.
        if top == ScreenId::Hud && m.hud.world_capture() {
            return false;
        }
        let over_panel = hud::is_point_in_rects(point, &m.hud_hit_rects);
        let took = takes_mouse(top.passes_through(), &event, over_panel, &mut m.hud_mouse_captured);
        if took {
            update_focus_on_mouse(&event, point, &m.focusable_bounds, &mut m.text_focused);
            m.events.push((event, None));
        }
        took
    })
}

/// A line to the debugger (`!`: past the debug filters).
pub(crate) fn debug_out(text: &str) {
    ee_base::error::debug_out_str(&format!("!{text}"));
}

/// Extended iced probed editor state: `(tab, trigger_sub, players_page, ui_hidden)`.
///
/// - `tab`: `0=Map, 1=Elevation, 2=Terrain, 3=Units, 4=Triggers, 5=Players, 6=Instructions`.
/// - `trigger_sub`: `0..=4` when on Triggers, else `-1`.
/// - `players_page`: `0=Page1, 1=Page2, 2=AI, 3=Tech, 4=Options` when on Players, else `-1`.
/// - `ui_hidden`: `1` when the editor workbench is hidden via Hide UI, else `0`.
pub fn probed_editor_state_ext(probed: &[ee_iced::Probed]) -> Option<(i32, i32, i32, i32)> {
    let has = |key: &str| probed.iter().any(|p| p.key == key);

    // 1. EditorTriggers screen (`et_*` body widgets — always editor tab 4).
    if has("et_entry_tree") || has("et_btn_new") || has("et_chk_hide_ui") {
        let ui_hidden = i32::from(has("et_chk_hide_ui") && !has("et_entry_tree") && !has("et_btn_new"));
        let sub = if ui_hidden != 0 {
            -1
        } else if has("et_cond_type_combo") {
            1
        } else if has("et_eff_type_combo") || has("et_action_palette") || has("et_effect_props") {
            2
        } else if has("et_obj_mode_map")
            || has("et_obj_mode_spec")
            || has("et_object_props")
            || has("et_object_unit_list")
        {
            3
        } else if has("et_area_mode_combo") || has("et_area_center_cam") || has("et_area_props") {
            4
        } else {
            0
        };
        return Some((4, sub, -1, ui_hidden));
    }

    // 2. EditorSubscreens full-view tabs (`esub_*` body widgets).
    if has("esub_map_mode_blank")
        || has("esub_map_mode_random")
        || has("esub_map_mode_elev")
        || has("esub_map_props")
        || has("esub_map_create_btn")
    {
        return Some((0, -1, -1, 0));
    }
    if has("esub_tech_player_label") || has("esub_tech_enabled_list") {
        return Some((5, -1, 3, 0));
    }
    if has("esub_players_general")
        || has("esub_players_diplomacy")
        || has("esub_players_ai")
        || has("esub_players_options")
        || has("esub_players_set_all")
        || has("esub_players_page_general")
    {
        let pp = if has("esub_players_page2_body") {
            1
        } else if has("esub_players_ai_body") {
            2
        } else if has("esub_players_options_body") {
            4
        } else {
            0
        };
        return Some((5, -1, pp, 0));
    }
    if has("esub_instr_media") || has("esub_instr_texts") || has("esub_instr_import") {
        return Some((6, -1, -1, 0));
    }
    if has("esub_areas_tree") || has("esub_area_props") {
        return Some((4, 4, -1, 0));
    }
    if has("esub_groups_tree") || has("esub_group_props") {
        return Some((3, -1, -1, 0));
    }

    // 3. ScenarioEditor bottom-panel tabs (`se_*` body widgets — never the always-present bottom tab strip).
    if has("se_chk_hide_ui") && !has("se_tab_map") {
        return Some((0, -1, -1, 1));
    }
    if has("se_btn_create_map") {
        return Some((0, -1, -1, 0));
    }
    if has("se_elev_hills") || has("se_elev_cliffs") || has("se_elev_cliff_paths") || has("se_elevation_props") {
        return Some((1, -1, -1, 0));
    }
    if has("se_terrain_mode_paint") || has("se_terrain_mode_bulldozer") || has("se_terrain_palette") {
        return Some((2, -1, -1, 0));
    }
    if has("se_unit_palette") || has("se_unit_props") {
        return Some((3, -1, -1, 0));
    }
    if has("se_trigger_tree") || has("se_trigger_props") {
        return Some((4, -1, -1, 0));
    }
    if has("se_player_props") {
        return Some((5, -1, -1, 0));
    }

    None
}

/// Derives iced's own drawn editor tab and trigger sub-screen `(tab, trigger_sub)` purely from iced's rendered
/// widget probe tree (`probed`), independent of any toolkit slot.
pub fn probed_editor_state(probed: &[ee_iced::Probed]) -> Option<(i32, i32)> {
    probed_editor_state_ext(probed).map(|(tab, sub, _, _)| (tab, sub))
}

/// The fixture's `ui-state.txt` lines for the screen: `iced <n> <key> <x> <y> <width> <height>` (the game's pixels),
/// `iced_lan selected <0|1> joinable <0|1>` while the LAN lobby is the top screen (its selection and Join),
/// `checked <0|1>` after the bounds for Players page checkboxes,
/// plus `iced_editor_tab <tab> iced_trigger_sub <sub>` derived from iced's own probed widget tree on editor screens.
pub fn fixture_lines() -> String {
    #[cfg(not(test))]
    let live_form = nav_top_form().unwrap_or_else(|| top_form().1);
    mailbox(|m| {
        if m.stack.is_empty() {
            return String::new();
        }
        let mut out = format!("iced_top_form {}\n", m.top_form);
        out.push_str(&format!("iced_drawn {}", m.drawn_frames));
        for screen in &m.drawn {
            out.push_str(&format!(" {screen:?}"));
        }
        out.push('\n');
        out.push_str(&format!("iced_help {}\n", u8::from(m.help_shown)));
        out.push_str(&format!("iced_pumps {}\n", m.pumps));
        if let Some((selected, joinable)) = m.lan_selection {
            out.push_str(&format!("iced_lan selected {} joinable {}\n", u8::from(selected), u8::from(joinable)));
        }
        #[cfg(not(test))]
        if m.top_form != live_form && !m.stack.last().is_some_and(|&s| won::is_lobby_screen(s)) {
            return out;
        }
        if let Some((tab, sub, pp, hidden)) = probed_editor_state_ext(&m.probed) {
            out.push_str(&format!(
                "iced_editor_tab {tab} iced_trigger_sub {sub} iced_players_page {pp} iced_ui_hidden {hidden}\n"
            ));
        }
        for (n, p) in m.probed.iter().enumerate() {
            let b = p.bounds;
            out.push_str(&format!(
                "iced {n} {} {} {} {} {}",
                p.key,
                b.x.round(),
                b.y.round(),
                b.width.round(),
                b.height.round()
            ));
            if matches!(p.key, "esub_players_ai_check" | "esub_players_option_check")
                && matches!(p.label.as_str(), "0" | "1")
            {
                out.push_str(" checked ");
                out.push_str(&p.label);
            }
            out.push('\n');
        }
        out
    })
}

/// The foremost box's mode for the live fixture.
#[cfg(not(test))]
pub fn fixture_modal_dialog_mode() -> Option<modal_dialog::DialogMode> {
    mailbox(|m| m.nav.modal().map(|model| model.snapshot.mode))
}

/// The loading screen (`FORM_SPLASH`, model-backed), read from its model as the iced screen reads it: the fixture's
/// `splash` line ([`splash::fixture_line`]).
#[cfg(not(test))]
pub fn fixture_splash_line() -> String {
    splash::fixture_line(&bridge::menus::read_splash_snapshot())
}

/// The chat input's fixture line, while it is the top screen: `chat_input observer <0|1> radios <n>` (the observer
/// answer the screens read, and how many of the four recipient radios its open left shown on its model).
#[cfg(not(test))]
pub fn fixture_chat_input_line() -> Option<String> {
    if nav_top_form() != Some(FORM_CHAT_INPUT) {
        return None;
    }
    mailbox(|m| chat_input_line(m.nav.model_of(FORM_CHAT_INPUT)?))
}

// The poll holds the UI lock. Reading the game view here would require the world lock in the opposite order.
fn chat_input_line(model: &nav::Model) -> Option<String> {
    let observer = model.chat_observer?;
    let radios = [chat_input::CTL_ALLY, chat_input::CTL_ALL, chat_input::CTL_ENEMY, chat_input::CTL_CUSTOM];
    let shown = radios.into_iter().filter(|&c| model.shown(c) != Some(false)).count();
    Some(format!("chat_input observer {} radios {shown}\n", u8::from(observer)))
}

/// The fixture's `iclick <form> <n>`: a left click at the centre of the top screen's probed widget `n`.
pub fn fixture_click(form: u32, n: usize) -> bool {
    click_probe(form, |probes| probes.get(n))
}

/// The numeric `click` command on the HUD must hit a widget actually shown for this selection.
pub(crate) fn fixture_hud_click(form: u32, slot: u32) -> bool {
    let key = hud::probe_key_for_control(slot);
    form == hud::FORM_MAIN_GAME && !key.is_empty() && click_probe(form, |probes| probes.iter().find(|p| p.key == key))
}

/// Read the action binding and its last rendered position in the same mailbox transaction.
pub(crate) fn fixture_command_center(button: u32) -> Option<(f32, f32)> {
    mailbox(|m| {
        if m.stack.last() != Some(&ScreenId::Hud) || m.top_form != hud::FORM_MAIN_GAME {
            return None;
        }
        m.hud.fixture_command_center(button, &m.probed)
    })
}

fn click_probe(form: u32, find: impl FnOnce(&[ee_iced::Probed]) -> Option<&ee_iced::Probed>) -> bool {
    let ok = mailbox(|m| {
        if form == 0 || m.stack.is_empty() || m.top_form != form {
            return false;
        }
        let Some(centre) = find(&m.probed).map(|p| p.bounds.center()) else { return false };
        m.events.extend(ee_iced::events::click_at(centre).into_iter().map(|e| (e, Some(centre))));
        true
    });
    #[cfg(not(test))]
    if ok {
        crate::frame::request_redraw();
    }
    ok
}

/// The characters the fixture's `itype` clear deletes (more than any input takes).
const MAX_FIXTURE_CLEAR: usize = 64;

/// The fixture's `itype`: a character typed into the focused input of the top screen `form` (a key press with its
/// text), or, for `None`, the input's text deleted (End, then Backspace); false when `form` is not on top.
pub fn fixture_type(form: u32, ch: Option<char>) -> bool {
    use iced_core::keyboard::{self, key, Key, Location, Modifiers};
    let press = |key: Key, text: Option<&str>| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: text.map(Into::into),
            repeat: false,
        })
    };
    let events: Vec<Event> = match ch {
        Some(c) => {
            let s = c.to_string();
            vec![press(Key::Character(s.as_str().into()), Some(&s))]
        }
        // the cursor to the end, then the text deleted back to its start (a select-all's Ctrl+A needs the key's
        // physical code, which a typed event has not)
        None => std::iter::once(press(Key::Named(key::Named::End), None))
            .chain((0..MAX_FIXTURE_CLEAR).map(|_| press(Key::Named(key::Named::Backspace), None)))
            .collect(),
    };
    mailbox(|m| {
        if form == 0 || m.stack.is_empty() || m.top_form != form {
            return false;
        }
        m.events.extend(events.into_iter().map(|e| (e, None)));
        true
    })
}
