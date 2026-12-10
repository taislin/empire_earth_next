//! The iced screens (docs/progress/iced-migration-plan.md): which form iced shows, its events and its frame.
//!
//! - `config.yaml`'s `ui_iced:` block turns screens on (`main_menu: true`, `single_player: true`, ...); the toolkit
//!   then stops drawing those forms (`ee_ui::iced_forms`), and iced draws whichever enabled form is on top. The
//!   toolkit's form stays: its open event runs as before, and the fixture's `click` still fires its (undrawn) controls.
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
pub mod diplomacy;
pub mod editor_subscreens;
pub mod editor_triggers;
pub mod file_picker;
pub mod game_tools;
#[cfg(test)]
mod golden;
pub mod hud;
pub mod lan_lobby;
pub mod main_menu;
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
#[cfg(not(test))]
pub use won::install_lobby_filter;
pub use won::lobby_covered;
pub mod won_dialogs;
pub mod won_internet;
pub mod won_staging;

mod bridge;
mod mailbox;
#[cfg(test)]
mod mod_tests;
mod runtime;

pub(crate) use mailbox::{clear_hud_box_visuals, record_hud_attr_icon, record_hud_bar_color, record_hud_bar_icon};
#[cfg(not(test))]
pub(crate) use mailbox::{clear_hud_icon_bar_snapshot, set_hud_icon_bar_snapshot};
pub use runtime::draw_frame;

use std::collections::BTreeSet;

use ee_base::plat_ui::event::{PlatKeyData, PlatMouseData, PlatTextData};
#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};
#[cfg(not(test))]
use ee_ui::formobj::EeUiFormCall;
#[cfg(not(test))]
use ee_ui::managerobj::EeUiManagerCall;
use iced_core::{Event, Point, Rectangle};
use mailbox::mailbox;
#[cfg(not(test))]
use mailbox::HudBoxVisuals;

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
}

const ALL_SCREENS: [ScreenId; 34] = [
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

    #[cfg(not(test))]
    fn is_enabled(self) -> bool {
        let s = crate::gamecpp::records::settings();
        let flag = match self {
            ScreenId::MainMenu => s.mIcedMainMenu,
            ScreenId::SinglePlayer => s.mIcedSinglePlayer,
            ScreenId::Settings => s.mIcedSettings,
            ScreenId::RandomMap => s.mIcedRandomMap && !crate::gamecpp::records::lobby_options().mIsMultiplayer,
            ScreenId::Campaign => s.mIcedCampaign,
            ScreenId::LoadSave | ScreenId::InGameLoad => s.mIcedLoadSave,
            ScreenId::ScenarioPicker => s.mIcedScenarioPicker,
            ScreenId::PauseMenu => s.mIcedPauseMenu,
            ScreenId::ChatLog => s.mIcedChatLog,
            ScreenId::PostGame => s.mIcedPostGame,
            ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad => s.mIcedCivBuilder,
            ScreenId::Hud => s.mIcedHud,
            ScreenId::SaveGame => s.mIcedSaveGame,
            ScreenId::GameTools => s.mIcedGameTools,
            ScreenId::ScenarioIntro => s.mIcedScenarioIntro,
            ScreenId::Diplomacy => s.mIcedDiplomacy,
            ScreenId::ScenarioEditor => s.mIcedScenarioEditor,
            ScreenId::CustomCampaign => s.mIcedCustomCampaign,
            ScreenId::CampaignScenario => s.mIcedCampaignScenario,
            ScreenId::CivChoice => s.mIcedCivChoice,
            ScreenId::ChatInput => s.mIcedChatInput,
            ScreenId::Splash => s.mIcedSplash,
            ScreenId::EditorSubscreens => s.mIcedEditorSubscreens,
            ScreenId::CampaignEditor => s.mIcedCampaignEditor,
            ScreenId::EditorTriggers => s.mIcedEditorTriggers,
            ScreenId::LanLobby => s.mIcedLanLobby,
            ScreenId::WonInternet => s.mIcedWonInternet,
            ScreenId::WonDialogs => s.mIcedWonDialogs,
            ScreenId::WonStaging => s.mIcedWonStaging,
            ScreenId::ModalDialog => s.mIcedModalDialog,
        };
        flag && !mailbox(|m| m.failed.contains(self))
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

#[cfg(not(test))]
fn ui_manager() -> Cpp {
    crate::gamecpp::globals::get!(gUIManager)
}

#[cfg(not(test))]
/// The top form and its id (0 when there is none).
fn top_form() -> (Cpp, u32) {
    let manager = ui_manager();
    if manager.is_null() {
        return (std::ptr::null_mut(), 0);
    }
    let form = direct::manager_current_form(manager);
    if form.is_null() {
        return (form, 0);
    }
    (form, direct::form_call(form, EeUiFormCall::FormId, 0, 0) as u32)
}

/// The UI thread, before each window event: the iced screens up (and the forms the toolkit draws), each new one's
/// texts, each other one's refreshes, and the screen actions the top screen sent.
#[cfg(not(test))]
pub fn pump_begin() {
    if let Some(copied) = mailbox(|m| m.clipboard_out.take()) {
        ee_base::plat_sdl::exports::set_clipboard_text(&copied);
    }
    let (stack, toolkit_drawn) = iced_stack();
    // all forms at once, to their final state (the graphics thread reads them while the toolkit draws)
    let ids: Vec<ScreenId> = stack.iter().map(|&(screen, _)| screen).collect();
    // (the editor's sub-dialogs only while up: on the editing tabs the editor's form is the main shell's or the
    // toolkit's)
    let drawn =
        ALL_SCREENS.into_iter().filter(|s| s.is_enabled() && (*s != ScreenId::EditorSubscreens || ids.contains(s)));
    ee_ui::iced_forms::replace(iced_drawn_forms(drawn, &toolkit_drawn));
    // the fixture's iclick / itype name the screen's form: a lobby screen stands in for the lobby's own window (its
    // stack entry carries the toolkit's form under the lobby), so it names its own
    let top_form = stack.last().map_or(0, |&(screen, form)| {
        if won::is_lobby_screen(screen) {
            screen.toolkit_form().unwrap_or(lan_lobby::FORM_LAN_LOBBY)
        } else {
            form_id_of(form)
        }
    });
    let was = mailbox(|m| m.stack.clone());
    let mut opened = Vec::new();
    for &(screen, form) in &stack {
        if was.contains(&screen) {
            bridge::menus::poll_screen(screen, form);
        } else {
            opened.push(bridge::menus::read_opened(screen, form));
        }
    }
    let top_changed = was.last() != ids.last();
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
        if !ids.contains(&ScreenId::Hud) && was.contains(&ScreenId::Hud) {
            m.hud_box_visuals = HudBoxVisuals::default();
            m.hud_icon_bar = hud::UnitIconBarSnapshot::default();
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
        // the menus' frames are drawn when the toolkit has something to redraw: one frame drawn before this pump
        // published the new screens would be the last for a while, without them
        let manager = ui_manager();
        if !manager.is_null() {
            direct::manager_call(manager, EeUiManagerCall::RedrawAll, 0, 0, 0);
        }
    }
    let Some(&sender) = stack.last() else { return };
    bridge::dispatch_actions(sender);
}

/// The toolkit forms iced draws: those of the `enabled` screens (see [`ScreenId::toolkit_form`]), but not the ones the
/// toolkit must draw (`toolkit_drawn`: under a toolkit form).
fn iced_drawn_forms(enabled: impl IntoIterator<Item = ScreenId>, toolkit_drawn: &[u32]) -> BTreeSet<u32> {
    enabled.into_iter().filter_map(ScreenId::toolkit_form).filter(|id| !toolkit_drawn.contains(id)).collect()
}

/// The toolkit id of `form` (0 for none).
#[cfg(not(test))]
fn form_id_of(form: Cpp) -> u32 {
    if form.is_null() {
        return 0;
    }
    direct::form_call(form, EeUiFormCall::FormId, 0, 0) as u32
}

/// The iced screens up, bottom first, each with its toolkit form: the lobbies (not toolkit forms) alone, else the
/// run of visible forms at the top of the toolkit's stack whose screens iced draws. An iced form under a toolkit
/// form is drawn by the toolkit (iced draws after the toolkit, so it cannot draw under it): their ids come second.
#[cfg(not(test))]
fn iced_stack() -> (Vec<(ScreenId, Cpp)>, Vec<u32>) {
    if let Some(lobby) = won::lobby_screens() {
        // the WON lobby is up: its iced screens (base + optional WonDialogs), or none (its own windows)
        let (top, _) = top_form();
        return (lobby.into_iter().map(|screen| (screen, top)).collect(), Vec::new());
    }
    let manager = ui_manager();
    if manager.is_null() {
        return (Vec::new(), Vec::new());
    }
    let count = direct::manager_call(manager, EeUiManagerCall::FormCount, 0, 0, 0).max(0) as usize;
    let visible: Vec<(u32, Cpp)> = (0..count)
        .filter_map(|i| {
            let form = direct::manager_stacked_form(manager, i);
            let shown = !form.is_null() && direct::manager_is_form_visible(manager, form);
            shown.then(|| (direct::form_call(form, EeUiFormCall::FormId, 0, 0) as u32, form))
        })
        .collect();
    let split = split_stack(&visible, |&(id, form)| screen_for(id, form));
    (
        split.iced.into_iter().map(|(screen, (_, form))| (screen, form)).collect(),
        split.toolkit_drawn.into_iter().map(|(id, _)| id).collect(),
    )
}

/// The iced screen of the visible toolkit form `id` (`form`), if iced draws it: the scenario editor's form is one
/// of three screens (its triggers tab, its sub-dialogs, its main shell).
#[cfg(not(test))]
fn screen_for(id: u32, form: Cpp) -> Option<ScreenId> {
    if id == FORM_SCENARIO_EDITOR {
        let triggers_tab = ScreenId::EditorTriggers.is_enabled() && bridge::editor::is_editor_triggers_tab_active(form);
        let tab =
            scenario_editor::ScenarioEditorHost::active_tab_index(&mut bridge::editor::LiveScenarioEditorHost(form));
        return editor_screen(
            triggers_tab,
            ScreenId::EditorSubscreens.is_enabled() && editor_subscreens::is_subscreen_tab(tab),
            ScreenId::ScenarioEditor.is_enabled(),
        );
    }
    ScreenId::from_form(id).filter(|s| s.is_enabled())
}

/// The scenario editor's screen: the triggers dialog on the triggers tab, the sub-dialogs on a tab that covers the
/// game view (map, players, instructions: `sub_dialog_tab`), else the main shell, if each is on (`None`: the
/// toolkit draws the editor). The sub-dialogs never cover a tab that edits the map (terrain, units: they took its
/// clicks).
const fn editor_screen(triggers_tab: bool, sub_dialog_tab: bool, main_shell: bool) -> Option<ScreenId> {
    if triggers_tab {
        Some(ScreenId::EditorTriggers)
    } else if sub_dialog_tab {
        Some(ScreenId::EditorSubscreens)
    } else if main_shell {
        Some(ScreenId::ScenarioEditor)
    } else {
        None
    }
}

/// The visible toolkit forms split: the iced layers and the forms the toolkit draws although their screens are iced.
struct StackSplit<T> {
    /// the iced screens, bottom first, with their forms
    iced: Vec<(ScreenId, T)>,
    /// forms under a toolkit form
    toolkit_drawn: Vec<T>,
}

/// Splits `visible` (the toolkit's visible forms, bottom first) by `screen_of` (a form's iced screen, if any): the
/// iced layers are the run of forms at the top that have one (a screen whose layer is already up, the civilization
/// builder's dialogs over its main form, is one layer: the top-most form names it); the forms with an iced screen
/// under a form without one are the toolkit's to draw.
fn split_stack<T: Copy>(visible: &[T], screen_of: impl Fn(&T) -> Option<ScreenId>) -> StackSplit<T> {
    let mut iced: Vec<(ScreenId, T)> = Vec::new();
    let mut toolkit_drawn = Vec::new();
    let mut under_toolkit = false;
    for form in visible.iter().rev() {
        match screen_of(form) {
            None => under_toolkit = true,
            Some(_) if under_toolkit => toolkit_drawn.push(*form),
            Some(screen) => {
                if !iced.iter().any(|(s, _)| s.layer() == screen.layer()) {
                    iced.push((screen, *form));
                }
            }
        }
    }
    iced.reverse();
    toolkit_drawn.reverse();
    StackSplit { iced, toolkit_drawn }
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
/// toolkit drew it (Enter in a text input is the input's: its submit sends the form's default event).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyRoute {
    deliver: bool,
    consume: bool,
}

fn key_route(screen_up: bool, text_focused: bool, event: &Event) -> KeyRoute {
    let keyboard = matches!(event, Event::Keyboard(_) | Event::InputMethod(_));
    KeyRoute {
        deliver: screen_up,
        consume: screen_up && text_focused && keyboard && !ee_iced::events::is_escape(event),
    }
}

/// The UI thread: a window event for the top screen; true when the screen took it (the game does not see it).
/// Mouse buttons and the wheel by [`takes_mouse`]; keys, text (and the IME's composition) and the window's focus by
/// [`key_route`]. The pointer's moves stay the game's (the pointer is the game's).
pub fn offer(event_type: u32, key: &PlatKeyData, mouse: &PlatMouseData, text: &PlatTextData) -> bool {
    use ee_iced::events::{self, KeyInput, TextInput};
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
    let (screen_up, focused) = mailbox(|m| (!m.stack.is_empty(), m.text_focused));
    let route = key_route(screen_up, focused, &event);
    if !route.deliver {
        return false;
    }
    deliver_key(event, focused);
    route.consume
}

/// A keyboard, text or window event to the top screen; for a paste into its focused input (`focused`), the
/// platform's clipboard is read here, on the window's thread.
fn deliver_key(event: Event, focused: bool) {
    let pasted =
        (focused && ee_iced::events::is_paste(&event)).then(ee_base::plat_sdl::exports::clipboard_text).flatten();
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

fn offer_mouse(event: Event) -> bool {
    let pointer = crate::gamecpp::msg_direct::mouse_position();
    let point = Point::new(pointer.x, pointer.y);
    mailbox(|m| {
        let Some(top) = m.stack.last().copied() else { return false };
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
fn debug_out(text: &str) {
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
        } else if has("et_cond_type_combo") || has("et_condition_props") {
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
/// plus `iced_editor_tab <tab> iced_trigger_sub <sub>` derived from iced's own probed widget tree on editor screens.
pub fn fixture_lines() -> String {
    #[cfg(not(test))]
    let live_form = top_form().1;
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
                "iced {n} {} {} {} {} {}\n",
                p.key,
                b.x.round(),
                b.y.round(),
                b.width.round(),
                b.height.round()
            ));
        }
        out
    })
}

/// The mode of the toolkit's message box `form` (`FORM_MODAL_DIALOG`), read from its controls as the iced screen
/// reads it: the fixture's `modal_dialog mode` line.
#[cfg(not(test))]
pub fn fixture_modal_dialog_mode(form: ee_ui::direct::Cpp) -> modal_dialog::DialogMode {
    bridge::dialogs::read_modal_dialog_snapshot(form).mode
}

/// The toolkit's loading screen `form` (`FORM_SPLASH`), read from its controls as the iced screen reads it: the
/// fixture's `splash` line ([`splash::fixture_line`]).
#[cfg(not(test))]
pub fn fixture_splash_line(form: ee_ui::direct::Cpp) -> String {
    splash::fixture_line(&bridge::menus::read_splash_snapshot(form))
}

/// The toolkit's chat input `form` (`chat_input::FORM_CHAT_INPUT`): the fixture's `chat_input observer <0|1> radios
/// <n>` line (the observer answer the screens read, and how many of the four recipient radios the toolkit shows).
#[cfg(not(test))]
pub fn fixture_chat_input_line(form: ee_ui::direct::Cpp) -> String {
    use crate::screens::chat::ChatHost;
    let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
    let observer = host.call(crate::screens::chat::EE_SCREENS_GAME_CH_OBSERVER, 0, 0, 0) != 0;
    let radios = [chat_input::CTL_ALLY, chat_input::CTL_ALL, chat_input::CTL_ENEMY, chat_input::CTL_CUSTOM]
        .into_iter()
        .filter(|&c| bridge::menus::control_shown(form, c))
        .count();
    format!(
        "chat_input observer {} radios {radios}
",
        u8::from(observer)
    )
}

/// The fixture's `iclick <form> <n>`: a left click at the centre of the top screen's probed widget `n`.
pub fn fixture_click(form: u32, n: usize) -> bool {
    let ok = mailbox(|m| {
        if form == 0 || m.stack.is_empty() || m.top_form != form {
            return false;
        }
        let Some(centre) = m.probed.get(n).map(|p| p.bounds.center()) else { return false };
        m.events.extend(ee_iced::events::click_at(centre).into_iter().map(|e| (e, Some(centre))));
        true
    });
    #[cfg(not(test))]
    if ok {
        let manager = ui_manager();
        if !manager.is_null() {
            direct::manager_call(manager, EeUiManagerCall::RedrawAll, 0, 0, 0);
        }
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
