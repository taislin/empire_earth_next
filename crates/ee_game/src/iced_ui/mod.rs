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
pub mod hud;
pub mod lan_lobby;
pub mod main_menu;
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
pub mod won_dialogs;
pub mod won_internet;
pub mod won_staging;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use ee_iced::{Element, Probed};
#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};
#[cfg(not(test))]
use ee_ui::formobj::EeUiFormCall;
#[cfg(not(test))]
use ee_ui::managerobj::EeUiManagerCall;
use iced_core::{Event, Point, Rectangle, Size};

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
/// The scenario editor sub-dialogs overlay (Map/Players/Areas/Instructions/Groups/Tech over `EEUIFScenarioEditor`).
pub const FORM_EDITOR_SUBSCREENS: u32 = editor_subscreens::FORM_EDITOR_SUBSCREENS;
/// The campaign editor screen (`dbuiforms.csv`, `campaign_editor_form`).
pub const FORM_CAMPAIGN_EDITOR: u32 = campaign_editor::FORM_CAMPAIGN_EDITOR;
/// The scenario editor triggers / conditions / effects / actions sub-dialog overlay (`EESETriggerScreen`).
pub const FORM_EDITOR_TRIGGERS: u32 = editor_triggers::FORM_EDITOR_TRIGGERS;
/// The LAN lobby screen (`EEFormID::kFormMultiplayer` / `ee_won_lobby` LAN mode).
pub const FORM_LAN_LOBBY: u32 = lan_lobby::FORM_LAN_LOBBY;
/// The WON Internet lobby & account screens (`ee_won_lobby` Internet/Login mode).
pub const FORM_WON_INTERNET: u32 = won_internet::FORM_WON_INTERNET;
/// The WON multiplayer dialogs overlay (`ui_iced.won_dialogs`).
pub const FORM_WON_DIALOGS: u32 = won_dialogs::FORM_WON_DIALOGS;
/// The multiplayer game staging room & scenario transfer screen (`ee_won_lobby` staging mode).
pub const FORM_WON_STAGING: u32 = won_staging::FORM_WON_STAGING;

/// Screens implemented in iced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenId {
    MainMenu,
    SinglePlayer,
    Settings,
    RandomMap,
    Campaign,
    LoadSave,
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
}

#[cfg(not(test))]
const ALL_SCREENS: [ScreenId; 32] = [
    ScreenId::MainMenu,
    ScreenId::SinglePlayer,
    ScreenId::Settings,
    ScreenId::RandomMap,
    ScreenId::Campaign,
    ScreenId::LoadSave,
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
];

impl ScreenId {
    pub const fn form_id(self) -> u32 {
        match self {
            ScreenId::MainMenu => FORM_MAIN_MENU,
            ScreenId::SinglePlayer => FORM_SINGLE_PLAYER,
            ScreenId::Settings => FORM_SETTINGS,
            ScreenId::RandomMap => FORM_RANDOM_MAP,
            ScreenId::Campaign => FORM_CAMPAIGN,
            ScreenId::LoadSave => FORM_SP_LOAD,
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
            ScreenId::ScenarioEditor => FORM_SCENARIO_EDITOR,
            ScreenId::CustomCampaign => FORM_CUSTOM_CAMPAIGN,
            ScreenId::CampaignScenario => FORM_CAMPAIGN_SCENARIO,
            ScreenId::CivChoice => FORM_CIV_CHOICE,
            ScreenId::ChatInput => FORM_CHAT_INPUT,
            ScreenId::Splash => FORM_SPLASH,
            ScreenId::EditorSubscreens => FORM_EDITOR_SUBSCREENS,
            ScreenId::CampaignEditor => FORM_CAMPAIGN_EDITOR,
            ScreenId::EditorTriggers => FORM_EDITOR_TRIGGERS,
            ScreenId::LanLobby => FORM_LAN_LOBBY,
            ScreenId::WonInternet => FORM_WON_INTERNET,
            ScreenId::WonDialogs => FORM_WON_DIALOGS,
            ScreenId::WonStaging => FORM_WON_STAGING,
        }
    }

    pub const fn from_form(id: u32) -> Option<ScreenId> {
        match id {
            FORM_MAIN_MENU => Some(ScreenId::MainMenu),
            FORM_SINGLE_PLAYER => Some(ScreenId::SinglePlayer),
            FORM_SETTINGS => Some(ScreenId::Settings),
            FORM_RANDOM_MAP => Some(ScreenId::RandomMap),
            FORM_CAMPAIGN => Some(ScreenId::Campaign),
            FORM_SP_LOAD => Some(ScreenId::LoadSave),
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
            FORM_EDITOR_SUBSCREENS => Some(ScreenId::EditorSubscreens),
            FORM_CAMPAIGN_EDITOR => Some(ScreenId::CampaignEditor),
            FORM_EDITOR_TRIGGERS => Some(ScreenId::EditorTriggers),
            FORM_LAN_LOBBY => Some(ScreenId::LanLobby),
            FORM_WON_INTERNET => Some(ScreenId::WonInternet),
            FORM_WON_DIALOGS => Some(ScreenId::WonDialogs),
            FORM_WON_STAGING => Some(ScreenId::WonStaging),
            _ => None,
        }
    }

    #[cfg(not(test))]
    const fn is_civ_builder(self) -> bool {
        matches!(self, ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad)
    }

    fn failed_flag(self) -> &'static AtomicBool {
        match self {
            ScreenId::MainMenu => &FAILED_MAIN_MENU,
            ScreenId::SinglePlayer => &FAILED_SINGLE_PLAYER,
            ScreenId::Settings => &FAILED_SETTINGS,
            ScreenId::RandomMap => &FAILED_RANDOM_MAP,
            ScreenId::Campaign => &FAILED_CAMPAIGN,
            ScreenId::LoadSave => &FAILED_LOAD_SAVE,
            ScreenId::ScenarioPicker => &FAILED_SCENARIO_PICKER,
            ScreenId::PauseMenu => &FAILED_PAUSE_MENU,
            ScreenId::ChatLog => &FAILED_CHAT_LOG,
            ScreenId::PostGame => &FAILED_POST_GAME,
            ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad => &FAILED_CIV_BUILDER,
            ScreenId::Hud => &FAILED_HUD,
            ScreenId::SaveGame => &FAILED_SAVE_GAME,
            ScreenId::GameTools => &FAILED_GAME_TOOLS,
            ScreenId::ScenarioIntro => &FAILED_SCENARIO_INTRO,
            ScreenId::Diplomacy => &FAILED_DIPLOMACY,
            ScreenId::ScenarioEditor => &FAILED_SCENARIO_EDITOR,
            ScreenId::CustomCampaign => &FAILED_CUSTOM_CAMPAIGN,
            ScreenId::CampaignScenario => &FAILED_CAMPAIGN_SCENARIO,
            ScreenId::CivChoice => &FAILED_CIV_CHOICE,
            ScreenId::ChatInput => &FAILED_CHAT_INPUT,
            ScreenId::Splash => &FAILED_SPLASH,
            ScreenId::EditorSubscreens => &FAILED_EDITOR_SUBSCREENS,
            ScreenId::CampaignEditor => &FAILED_CAMPAIGN_EDITOR,
            ScreenId::EditorTriggers => &FAILED_EDITOR_TRIGGERS,
            ScreenId::LanLobby => &FAILED_LAN_LOBBY,
            ScreenId::WonInternet => &FAILED_WON_INTERNET,
            ScreenId::WonDialogs => &FAILED_WON_DIALOGS,
            ScreenId::WonStaging => &FAILED_WON_STAGING,
        }
    }

    fn mark_failed(self) {
        self.failed_flag().store(true, Ordering::SeqCst);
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
            ScreenId::LoadSave => s.mIcedLoadSave,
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
        };
        flag && !self.failed_flag().load(Ordering::SeqCst)
    }

    fn name(self) -> &'static str {
        match self {
            ScreenId::MainMenu => "main menu",
            ScreenId::SinglePlayer => "single player menu",
            ScreenId::Settings => "game settings screen",
            ScreenId::RandomMap => "random map setup",
            ScreenId::Campaign => "campaign picker",
            ScreenId::LoadSave => "load game screen",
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
        }
    }
}

/// The form iced shows now (0: none): the UI thread sets it, the graphics thread reads it.
static ACTIVE: AtomicU32 = AtomicU32::new(0);
/// Per-screen asset load failure flags: if a screen's pictures fail to load, the toolkit draws it again.
static FAILED_MAIN_MENU: AtomicBool = AtomicBool::new(false);
static FAILED_SINGLE_PLAYER: AtomicBool = AtomicBool::new(false);
static FAILED_SETTINGS: AtomicBool = AtomicBool::new(false);
static FAILED_RANDOM_MAP: AtomicBool = AtomicBool::new(false);
static FAILED_CAMPAIGN: AtomicBool = AtomicBool::new(false);
static FAILED_LOAD_SAVE: AtomicBool = AtomicBool::new(false);
static FAILED_SCENARIO_PICKER: AtomicBool = AtomicBool::new(false);
static FAILED_PAUSE_MENU: AtomicBool = AtomicBool::new(false);
static FAILED_CHAT_LOG: AtomicBool = AtomicBool::new(false);
static FAILED_POST_GAME: AtomicBool = AtomicBool::new(false);
static FAILED_CIV_BUILDER: AtomicBool = AtomicBool::new(false);
static FAILED_HUD: AtomicBool = AtomicBool::new(false);
static FAILED_SAVE_GAME: AtomicBool = AtomicBool::new(false);
static FAILED_GAME_TOOLS: AtomicBool = AtomicBool::new(false);
static FAILED_SCENARIO_INTRO: AtomicBool = AtomicBool::new(false);
static FAILED_DIPLOMACY: AtomicBool = AtomicBool::new(false);
static FAILED_SCENARIO_EDITOR: AtomicBool = AtomicBool::new(false);
static FAILED_CUSTOM_CAMPAIGN: AtomicBool = AtomicBool::new(false);
static FAILED_CAMPAIGN_SCENARIO: AtomicBool = AtomicBool::new(false);
static FAILED_CIV_CHOICE: AtomicBool = AtomicBool::new(false);
static FAILED_CHAT_INPUT: AtomicBool = AtomicBool::new(false);
static FAILED_SPLASH: AtomicBool = AtomicBool::new(false);
static FAILED_EDITOR_SUBSCREENS: AtomicBool = AtomicBool::new(false);
static FAILED_CAMPAIGN_EDITOR: AtomicBool = AtomicBool::new(false);
static FAILED_EDITOR_TRIGGERS: AtomicBool = AtomicBool::new(false);
static FAILED_LAN_LOBBY: AtomicBool = AtomicBool::new(false);
static FAILED_WON_INTERNET: AtomicBool = AtomicBool::new(false);
static FAILED_WON_DIALOGS: AtomicBool = AtomicBool::new(false);
static FAILED_WON_STAGING: AtomicBool = AtomicBool::new(false);

/// Texts read on the UI thread when a screen (re)opens.
#[cfg_attr(test, allow(dead_code))]
enum OpenedTexts {
    MainMenu(main_menu::Texts),
    SinglePlayer(single_player::Texts),
    Settings(Box<settings::Texts>),
    RandomMap(Box<random_map::Snapshot>),
    Campaign(campaign::Texts),
    FilePicker(file_picker::FilePickerKind, file_picker::Snapshot),
    PauseMenu(pause_menu::Texts),
    ChatLog(chat_log::Texts),
    PostGame(Box<post_game::Texts>),
    CivBuilder(Box<civ_builder::Snapshot>),
    Hud(Box<hud::Snapshot>),
    SaveGame(save_game::Snapshot),
    GameTools(game_tools::Texts),
    ScenarioIntro(scenario_intro::Snapshot),
    Diplomacy(Box<diplomacy::Snapshot>),
    ScenarioEditor(Box<scenario_editor::Snapshot>),
    CustomCampaign(custom_campaign::Snapshot),
    CampaignScenario(Box<campaign_scenario::Snapshot>),
    CivChoice(civ_choice::Snapshot),
    ChatInput(chat_input::Snapshot),
    Splash(splash::Snapshot),
    EditorSubscreens(Box<editor_subscreens::Snapshot>),
    CampaignEditor(Box<campaign_editor::Snapshot>),
    EditorTriggers(Box<editor_triggers::Snapshot>),
    LanLobby(Box<lan_lobby::Snapshot>),
    WonInternet(Box<won_internet::Snapshot>),
    WonDialogs(Box<won_dialogs::Snapshot>),
    WonStaging(Box<won_staging::Snapshot>),
}

/// Unified message type for [`ee_iced::Overlay`] across all iced screens.
#[derive(Clone, Debug)]
enum ScreenMessage {
    MainMenu(main_menu::Message),
    SinglePlayer(single_player::Message),
    Settings(settings::Message),
    RandomMap(random_map::Message),
    Campaign(campaign::Message),
    FilePicker(file_picker::Message),
    PauseMenu(pause_menu::Message),
    ChatLog(chat_log::Message),
    PostGame(post_game::Message),
    CivBuilder(civ_builder::Message),
    Hud(hud::Message),
    SaveGame(save_game::Message),
    GameTools(game_tools::Message),
    ScenarioIntro(scenario_intro::Message),
    Diplomacy(diplomacy::Message),
    ScenarioEditor(scenario_editor::Message),
    CustomCampaign(custom_campaign::Message),
    CampaignScenario(campaign_scenario::Message),
    CivChoice(civ_choice::Message),
    ChatInput(chat_input::Message),
    Splash(splash::Message),
    EditorSubscreens(editor_subscreens::Message),
    CampaignEditor(campaign_editor::Message),
    EditorTriggers(editor_triggers::Message),
    LanLobby(lan_lobby::Message),
    WonInternet(won_internet::Message),
    WonDialogs(won_dialogs::Message),
    WonStaging(won_staging::Message),
}

/// Actions sent from the graphics thread back to the UI thread.
#[cfg_attr(test, allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum ScreenAction {
    Event(u32),
    SetEditText {
        control: u32,
        text: String,
    },
    Settings(settings::Action),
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
    SaveLoadEvent(u32),
    ListSelect {
        form: u32,
        control: u32,
        line: u32,
    },
    PauseMenuEvent(u32),
    ChatEvent(u32),
    PostGameEvent(u32),
    CivBuilder(civ_builder::Action),
    Hud(hud::Action),
    ScenarioIntroEvent(u32),
    Diplomacy(diplomacy::Action),
    ScenarioEditor(scenario_editor::Action),
    CustomCampaign(custom_campaign::Action),
    CampaignScenario(campaign_scenario::Action),
    CivChoice(civ_choice::Action),
    ChatInput(chat_input::Action),
    EditorSubscreens(editor_subscreens::Action),
    CampaignEditor(campaign_editor::Action),
    EditorTriggers(editor_triggers::Action),
    LanLobby(lan_lobby::Action),
    WonInternet(won_internet::Action),
    WonDialogs(won_dialogs::Action),
    WonStaging(won_staging::Action),
    /// Plays an explicit UI sound effect on the UI thread (non-blocking for the graphics thread).
    #[allow(dead_code)]
    PlaySound(&'static str),
}

impl ScreenAction {
    /// Whether this dispatched action represents a UI button click that should play `mButtonDownSound`
    /// (`sounds\button3.wav`).
    fn plays_click_sound(&self) -> bool {
        matches!(
            self,
            ScreenAction::Event(_)
                | ScreenAction::Settings(settings::Action::Event(_))
                | ScreenAction::LobbyEvent { .. }
                | ScreenAction::SaveLoadEvent(_)
                | ScreenAction::PauseMenuEvent(_)
                | ScreenAction::ChatEvent(_)
                | ScreenAction::PostGameEvent(_)
                | ScreenAction::ScenarioIntroEvent(_)
                | ScreenAction::Diplomacy(diplomacy::Action::Event(_) | diplomacy::Action::TributeClick { .. })
                | ScreenAction::CustomCampaign(custom_campaign::Action::Event(_))
                | ScreenAction::CampaignScenario(campaign_scenario::Action::Event(_))
                | ScreenAction::CivChoice(civ_choice::Action::Event(_))
                | ScreenAction::ChatInput(chat_input::Action::Event(_))
                | ScreenAction::WonInternet(
                    won_internet::Action::SelectRootTab(_)
                        | won_internet::Action::OpenOptions
                        | won_internet::Action::BackToMainMenu
                        | won_internet::Action::Login { .. }
                        | won_internet::Action::CreateAccount { .. }
                        | won_internet::Action::AcceptTou
                        | won_internet::Action::DeclineTou
                        | won_internet::Action::CreateRoom { .. }
                        | won_internet::Action::JoinGame { .. }
                        | won_internet::Action::HostGame
                        | won_internet::Action::RefreshGames
                        | won_internet::Action::Logout
                )
                | ScreenAction::WonDialogs(won_dialogs::Action::DirectConnect { .. })
                | ScreenAction::WonDialogs(won_dialogs::Action::SetLanName(_))
                | ScreenAction::WonDialogs(won_dialogs::Action::SetLanPort(_))
                | ScreenAction::WonDialogs(won_dialogs::Action::SubmitPassword(_))
                | ScreenAction::WonDialogs(won_dialogs::Action::AddFriend(_))
                | ScreenAction::WonDialogs(won_dialogs::Action::SelectNetworkAdapter(_))
                | ScreenAction::WonDialogs(won_dialogs::Action::SaveLobbyOptions(_))
                | ScreenAction::WonDialogs(won_dialogs::Action::AbortLaunch)
                | ScreenAction::WonDialogs(won_dialogs::Action::LeaveGame)
                | ScreenAction::WonDialogs(won_dialogs::Action::LoadSavedGame { .. })
                | ScreenAction::WonDialogs(won_dialogs::Action::DeleteSavedGame { .. })
                | ScreenAction::WonDialogs(won_dialogs::Action::CancelStatus)
                | ScreenAction::WonDialogs(won_dialogs::Action::ConfirmAccepted)
                | ScreenAction::WonDialogs(won_dialogs::Action::RetryLobby)
                | ScreenAction::WonDialogs(won_dialogs::Action::DismissDialog)
                | ScreenAction::WonStaging(
                    won_staging::Action::LaunchGame
                        | won_staging::Action::StartCountdown(_)
                        | won_staging::Action::CancelCountdown
                        | won_staging::Action::LeaveGame
                        | won_staging::Action::SetReady(_)
                        | won_staging::Action::KickPlayer { .. }
                        | won_staging::Action::BrowseGameFile(_)
                )
        )
    }
}

/// What the threads hand each other.
#[derive(Default)]
struct Mailbox {
    /// to the screen: input events, each at the pointer (`None`) or at a point of its own (the fixture's clicks)
    events: Vec<(Event, Option<Point>)>,
    /// to the screen: its texts, when it (re)opened (it starts over)
    opened: Option<OpenedTexts>,
    /// to the random map screen: live lobby state refreshes without resetting dropdowns
    updated_random_map: Option<Box<random_map::Snapshot>>,
    /// last snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_random_map: Option<random_map::Snapshot>,
    /// to the file picker screen: live file-list refreshes after async fill or delete
    updated_file_picker: Option<file_picker::Snapshot>,
    /// last file-picker snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_file_picker: Option<file_picker::Snapshot>,
    /// to the civ builder screen: live upgrade/dialog refreshes without resetting scroll
    updated_civ_builder: Option<Box<civ_builder::Snapshot>>,
    /// last civ builder snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_civ_builder: Option<civ_builder::Snapshot>,
    /// to the HUD screen: live HUD refreshes (resources, selection, command card, clock)
    updated_hud: Option<Box<hud::Snapshot>>,
    /// last HUD snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_hud: Option<hud::Snapshot>,
    /// logical rectangles occupied by visible HUD panels (for center-viewport pass-through hit testing)
    hud_hit_rects: Vec<Rectangle>,
    /// whether a mouse press started over a HUD panel (so the matching release goes to iced, not the 3D world)
    hud_mouse_captured: bool,
    /// to the save game dialog: live file-list refreshes after fill or delete
    updated_save_game: Option<save_game::Snapshot>,
    /// last save game snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_save_game: Option<save_game::Snapshot>,
    /// to the diplomacy dialog: live resource/tribute refreshes after clicks or clear
    updated_diplomacy: Option<Box<diplomacy::Snapshot>>,
    /// last diplomacy snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_diplomacy: Option<diplomacy::Snapshot>,
    /// to the scenario editor screen: live refreshes
    updated_scenario_editor: Option<Box<scenario_editor::Snapshot>>,
    /// last scenario editor snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    last_scenario_editor: Option<scenario_editor::Snapshot>,
    /// to the custom campaign picker: live description refreshes after selection change
    updated_custom_campaign: Option<custom_campaign::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    last_custom_campaign: Option<custom_campaign::Snapshot>,
    /// to the campaign scenario select screen: live description/list refreshes
    updated_campaign_scenario: Option<Box<campaign_scenario::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_campaign_scenario: Option<campaign_scenario::Snapshot>,
    /// to the civ choice screen: live stats refreshes after async civ load
    updated_civ_choice: Option<civ_choice::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    last_civ_choice: Option<civ_choice::Snapshot>,
    /// to the splash screen: live progress bar and multiplayer row updates
    updated_splash: Option<splash::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    last_splash: Option<splash::Snapshot>,
    /// to the scenario editor sub-dialogs: live refreshes
    updated_editor_subscreens: Option<Box<editor_subscreens::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_editor_subscreens: Option<editor_subscreens::Snapshot>,
    /// to the campaign editor screen: live refreshes
    updated_campaign_editor: Option<Box<campaign_editor::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_campaign_editor: Option<campaign_editor::Snapshot>,
    /// to the scenario editor triggers sub-dialog: live refreshes
    updated_editor_triggers: Option<Box<editor_triggers::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_editor_triggers: Option<editor_triggers::Snapshot>,
    /// to the LAN lobby screen: live games/players/chat refreshes
    updated_lan_lobby: Option<Box<lan_lobby::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_lan_lobby: Option<lan_lobby::Snapshot>,
    /// to the WON Internet lobby screen: live rooms/games/players/chat refreshes
    updated_won_internet: Option<Box<won_internet::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_won_internet: Option<won_internet::Snapshot>,
    /// to the WON dialogs overlay: live dialog refreshes
    updated_won_dialogs: Option<Box<won_dialogs::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_won_dialogs: Option<won_dialogs::Snapshot>,
    /// to the multiplayer staging room: live slots/settings/transfer/chat refreshes
    updated_won_staging: Option<Box<won_staging::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    last_won_staging: Option<won_staging::Snapshot>,
    /// from the screen: actions for the UI thread
    outbox: Vec<ScreenAction>,
    /// from the screen: its probed widgets, as of its last frame
    probed: Vec<Probed>,
}

static MAILBOX: Mutex<Option<Mailbox>> = Mutex::new(None);

fn mailbox<R>(f: impl FnOnce(&mut Mailbox) -> R) -> R {
    let mut guard = MAILBOX.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Mailbox::default))
}

/// The active iced screen instance on the graphics thread.
enum Screen {
    MainMenu(main_menu::MainMenu),
    SinglePlayer(single_player::SinglePlayer),
    Settings(Box<settings::SettingsScreen>),
    RandomMap(random_map::RandomMap),
    Campaign(Box<campaign::CampaignPicker>),
    FilePicker(Box<file_picker::FilePicker>),
    PauseMenu(pause_menu::PauseMenu),
    ChatLog(chat_log::ChatLogDialog),
    PostGame(Box<post_game::PostGameScreen>),
    CivBuilder(Box<civ_builder::CivBuilderScreen>),
    Hud(Box<hud::HudScreen>),
    SaveGame(Box<save_game::SaveGameDialog>),
    GameTools(game_tools::GameTools),
    ScenarioIntro(Box<scenario_intro::ScenarioIntroDialog>),
    Diplomacy(Box<diplomacy::DiplomacyDialog>),
    ScenarioEditor(Box<scenario_editor::ScenarioEditorScreen>),
    CustomCampaign(Box<custom_campaign::CustomCampaignDialog>),
    CampaignScenario(Box<campaign_scenario::CampaignScenarioScreen>),
    CivChoice(Box<civ_choice::CivChoiceScreen>),
    ChatInput(Box<chat_input::ChatInputDialog>),
    Splash(Box<splash::SplashScreen>),
    EditorSubscreens(Box<editor_subscreens::EditorSubscreensScreen>),
    CampaignEditor(Box<campaign_editor::CampaignEditorScreen>),
    EditorTriggers(Box<editor_triggers::EditorTriggersScreen>),
    LanLobby(Box<lan_lobby::LanLobbyScreen>),
    WonInternet(Box<won_internet::WonRootScreen>),
    WonDialogs(Box<won_dialogs::WonDialogsScreen>),
    WonStaging(Box<won_staging::WonStagingScreen>),
}

impl Screen {
    fn id(&self) -> ScreenId {
        match self {
            Screen::MainMenu(_) => ScreenId::MainMenu,
            Screen::SinglePlayer(_) => ScreenId::SinglePlayer,
            Screen::Settings(_) => ScreenId::Settings,
            Screen::RandomMap(_) => ScreenId::RandomMap,
            Screen::Campaign(_) => ScreenId::Campaign,
            Screen::FilePicker(f) => match f.kind() {
                file_picker::FilePickerKind::LoadGame => ScreenId::LoadSave,
                file_picker::FilePickerKind::Scenario => ScreenId::ScenarioPicker,
            },
            Screen::PauseMenu(_) => ScreenId::PauseMenu,
            Screen::ChatLog(_) => ScreenId::ChatLog,
            Screen::PostGame(_) => ScreenId::PostGame,
            Screen::CivBuilder(c) => ScreenId::from_form(c.active_form()).unwrap_or(ScreenId::CivBuilder),
            Screen::Hud(_) => ScreenId::Hud,
            Screen::SaveGame(_) => ScreenId::SaveGame,
            Screen::GameTools(_) => ScreenId::GameTools,
            Screen::ScenarioIntro(_) => ScreenId::ScenarioIntro,
            Screen::Diplomacy(_) => ScreenId::Diplomacy,
            Screen::ScenarioEditor(_) => ScreenId::ScenarioEditor,
            Screen::CustomCampaign(_) => ScreenId::CustomCampaign,
            Screen::CampaignScenario(_) => ScreenId::CampaignScenario,
            Screen::CivChoice(_) => ScreenId::CivChoice,
            Screen::ChatInput(_) => ScreenId::ChatInput,
            Screen::Splash(_) => ScreenId::Splash,
            Screen::EditorSubscreens(_) => ScreenId::EditorSubscreens,
            Screen::CampaignEditor(_) => ScreenId::CampaignEditor,
            Screen::EditorTriggers(_) => ScreenId::EditorTriggers,
            Screen::LanLobby(_) => ScreenId::LanLobby,
            Screen::WonInternet(_) => ScreenId::WonInternet,
            Screen::WonDialogs(_) => ScreenId::WonDialogs,
            Screen::WonStaging(_) => ScreenId::WonStaging,
        }
    }

    fn view(&self, size: Size) -> Element<'_, ScreenMessage> {
        match self {
            Screen::MainMenu(m) => m.view::<ee_iced::Renderer>(size).map(ScreenMessage::MainMenu),
            Screen::SinglePlayer(s) => s.view::<ee_iced::Renderer>(size).map(ScreenMessage::SinglePlayer),
            Screen::Settings(s) => s.view::<ee_iced::Renderer>(size).map(ScreenMessage::Settings),
            Screen::RandomMap(r) => r.view::<ee_iced::Renderer>(size).map(ScreenMessage::RandomMap),
            Screen::Campaign(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::Campaign),
            Screen::FilePicker(f) => f.view::<ee_iced::Renderer>(size).map(ScreenMessage::FilePicker),
            Screen::PauseMenu(p) => p.view::<ee_iced::Renderer>(size).map(ScreenMessage::PauseMenu),
            Screen::ChatLog(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::ChatLog),
            Screen::PostGame(g) => g.view::<ee_iced::Renderer>(size).map(ScreenMessage::PostGame),
            Screen::CivBuilder(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::CivBuilder),
            Screen::Hud(h) => h.view::<ee_iced::Renderer>(size).map(ScreenMessage::Hud),
            Screen::SaveGame(s) => s.view::<ee_iced::Renderer>(size).map(ScreenMessage::SaveGame),
            Screen::GameTools(g) => g.view::<ee_iced::Renderer>(size).map(ScreenMessage::GameTools),
            Screen::ScenarioIntro(s) => s.view::<ee_iced::Renderer>(size).map(ScreenMessage::ScenarioIntro),
            Screen::Diplomacy(d) => d.view::<ee_iced::Renderer>(size).map(ScreenMessage::Diplomacy),
            Screen::ScenarioEditor(se) => se.view::<ee_iced::Renderer>(size).map(ScreenMessage::ScenarioEditor),
            Screen::CustomCampaign(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::CustomCampaign),
            Screen::CampaignScenario(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::CampaignScenario),
            Screen::CivChoice(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::CivChoice),
            Screen::ChatInput(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::ChatInput),
            Screen::Splash(s) => s.view::<ee_iced::Renderer>(size).map(ScreenMessage::Splash),
            Screen::EditorSubscreens(e) => e.view::<ee_iced::Renderer>(size).map(ScreenMessage::EditorSubscreens),
            Screen::CampaignEditor(c) => c.view::<ee_iced::Renderer>(size).map(ScreenMessage::CampaignEditor),
            Screen::EditorTriggers(et) => et.view::<ee_iced::Renderer>(size).map(ScreenMessage::EditorTriggers),
            Screen::LanLobby(l) => l.view::<ee_iced::Renderer>(size).map(ScreenMessage::LanLobby),
            Screen::WonInternet(w) => w.view::<ee_iced::Renderer>(size).map(ScreenMessage::WonInternet),
            Screen::WonDialogs(w) => w.view::<ee_iced::Renderer>(size).map(ScreenMessage::WonDialogs),
            Screen::WonStaging(w) => w.view::<ee_iced::Renderer>(size).map(ScreenMessage::WonStaging),
        }
    }

    fn update(&mut self, message: ScreenMessage) -> Vec<ScreenAction> {
        match (self, message) {
            (Screen::MainMenu(m), ScreenMessage::MainMenu(msg)) => {
                m.update(msg).map(ScreenAction::Event).into_iter().collect()
            }
            (Screen::SinglePlayer(s), ScreenMessage::SinglePlayer(msg)) => s
                .update(msg)
                .map(|a| match a {
                    single_player::Action::Event(ev) => ScreenAction::Event(ev),
                    single_player::Action::SetEditText { control, text } => ScreenAction::SetEditText { control, text },
                })
                .into_iter()
                .collect(),
            (Screen::Settings(s), ScreenMessage::Settings(msg)) => {
                s.update(msg).into_iter().map(ScreenAction::Settings).collect()
            }
            (Screen::RandomMap(r), ScreenMessage::RandomMap(msg)) => r
                .update(msg)
                .map(|a| match a {
                    random_map::Action::LobbyEvent { control, event } => ScreenAction::LobbyEvent { control, event },
                    random_map::Action::LobbyCombo { control, selection, event } => {
                        ScreenAction::LobbyCombo { control, selection, event }
                    }
                    random_map::Action::LobbyCheckbox { control, checked, event } => {
                        ScreenAction::LobbyCheckbox { control, checked, event }
                    }
                })
                .into_iter()
                .collect(),
            (Screen::Campaign(c), ScreenMessage::Campaign(msg)) => {
                c.update(msg).map(ScreenAction::Event).into_iter().collect()
            }
            (Screen::FilePicker(f), ScreenMessage::FilePicker(msg)) => f
                .update(msg)
                .into_iter()
                .map(|a| match a {
                    file_picker::Action::Event(ev) => ScreenAction::SaveLoadEvent(ev),
                    file_picker::Action::SelectLine { form, control, line } => {
                        ScreenAction::ListSelect { form, control, line }
                    }
                })
                .collect(),
            (Screen::PauseMenu(p), ScreenMessage::PauseMenu(msg)) => {
                p.update(msg).map(ScreenAction::PauseMenuEvent).into_iter().collect()
            }
            (Screen::ChatLog(c), ScreenMessage::ChatLog(msg)) => {
                c.update(msg).map(ScreenAction::ChatEvent).into_iter().collect()
            }
            (Screen::PostGame(g), ScreenMessage::PostGame(msg)) => {
                g.update(msg).map(ScreenAction::PostGameEvent).into_iter().collect()
            }
            (Screen::CivBuilder(c), ScreenMessage::CivBuilder(msg)) => {
                c.update(msg).into_iter().map(ScreenAction::CivBuilder).collect()
            }
            (Screen::Hud(h), ScreenMessage::Hud(msg)) => h.update(msg).map(ScreenAction::Hud).into_iter().collect(),
            (Screen::SaveGame(s), ScreenMessage::SaveGame(msg)) => s
                .update(msg)
                .into_iter()
                .map(|a| match a {
                    save_game::Action::SetEditText { control, text } => ScreenAction::SetEditText { control, text },
                    save_game::Action::SelectLine { form, control, line } => {
                        ScreenAction::ListSelect { form, control, line }
                    }
                    save_game::Action::Event(ev) => ScreenAction::SaveLoadEvent(ev),
                })
                .collect(),
            (Screen::GameTools(g), ScreenMessage::GameTools(msg)) => {
                g.update(msg).map(ScreenAction::Event).into_iter().collect()
            }
            (Screen::ScenarioIntro(s), ScreenMessage::ScenarioIntro(msg)) => {
                s.update(msg).map(ScreenAction::ScenarioIntroEvent).into_iter().collect()
            }
            (Screen::Diplomacy(d), ScreenMessage::Diplomacy(msg)) => {
                d.update(msg).map(ScreenAction::Diplomacy).into_iter().collect()
            }
            (Screen::ScenarioEditor(se), ScreenMessage::ScenarioEditor(msg)) => {
                se.update(msg).into_iter().map(ScreenAction::ScenarioEditor).collect()
            }
            (Screen::CustomCampaign(c), ScreenMessage::CustomCampaign(msg)) => {
                c.update(msg).map(ScreenAction::CustomCampaign).into_iter().collect()
            }
            (Screen::CampaignScenario(c), ScreenMessage::CampaignScenario(msg)) => {
                c.update(msg).map(ScreenAction::CampaignScenario).into_iter().collect()
            }
            (Screen::CivChoice(c), ScreenMessage::CivChoice(msg)) => {
                c.update(msg).map(ScreenAction::CivChoice).into_iter().collect()
            }
            (Screen::ChatInput(c), ScreenMessage::ChatInput(msg)) => {
                c.update(msg).into_iter().map(ScreenAction::ChatInput).collect()
            }
            (Screen::Splash(s), ScreenMessage::Splash(msg)) => {
                s.update(msg);
                Vec::new()
            }
            (Screen::EditorSubscreens(e), ScreenMessage::EditorSubscreens(msg)) => {
                e.update(msg).into_iter().map(ScreenAction::EditorSubscreens).collect()
            }
            (Screen::CampaignEditor(c), ScreenMessage::CampaignEditor(msg)) => {
                c.update(msg).into_iter().map(ScreenAction::CampaignEditor).collect()
            }
            (Screen::EditorTriggers(et), ScreenMessage::EditorTriggers(msg)) => {
                et.update(msg).into_iter().map(ScreenAction::EditorTriggers).collect()
            }
            (Screen::LanLobby(l), ScreenMessage::LanLobby(msg)) => {
                l.update(msg).into_iter().map(ScreenAction::LanLobby).collect()
            }
            (Screen::WonInternet(w), ScreenMessage::WonInternet(msg)) => {
                w.update(msg).into_iter().map(ScreenAction::WonInternet).collect()
            }
            (Screen::WonDialogs(w), ScreenMessage::WonDialogs(msg)) => {
                w.update(msg).into_iter().map(ScreenAction::WonDialogs).collect()
            }
            (Screen::WonStaging(w), ScreenMessage::WonStaging(msg)) => {
                w.update(msg).into_iter().map(ScreenAction::WonStaging).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// Graphics-thread runtime: the iced overlay, cached per-screen assets, and the currently active screen.
struct Runtime {
    overlay: ee_iced::Overlay<ScreenMessage>,
    fonts_loaded: bool,
    main_menu_assets: Option<main_menu::Assets>,
    single_player_assets: Option<single_player::Assets>,
    settings_assets: Option<settings::Assets>,
    random_map_assets: Option<random_map::Assets>,
    campaign_assets: Option<campaign::Assets>,
    file_picker_assets: Option<file_picker::Assets>,
    pause_menu_assets: Option<pause_menu::Assets>,
    chat_log_assets: Option<chat_log::Assets>,
    post_game_assets: Option<post_game::Assets>,
    civ_builder_assets: Option<civ_builder::Assets>,
    hud_assets: Option<hud::Assets>,
    save_game_assets: Option<save_game::Assets>,
    game_tools_assets: Option<game_tools::Assets>,
    scenario_intro_assets: Option<scenario_intro::Assets>,
    diplomacy_assets: Option<diplomacy::Assets>,
    scenario_editor_assets: Option<scenario_editor::Assets>,
    custom_campaign_assets: Option<custom_campaign::Assets>,
    campaign_scenario_assets: Option<campaign_scenario::Assets>,
    civ_choice_assets: Option<civ_choice::Assets>,
    chat_input_assets: Option<chat_input::Assets>,
    splash_assets: Option<splash::Assets>,
    editor_subscreens_assets: Option<editor_subscreens::Assets>,
    campaign_editor_assets: Option<campaign_editor::Assets>,
    editor_triggers_assets: Option<editor_triggers::Assets>,
    lan_lobby_assets: Option<lan_lobby::Assets>,
    won_internet_assets: Option<won_internet::Assets>,
    won_dialogs_assets: Option<won_dialogs::Assets>,
    won_staging_assets: Option<won_staging::Assets>,
    active: Option<Screen>,
}

impl Runtime {
    fn new() -> Self {
        Runtime {
            overlay: ee_iced::Overlay::new(iced_core::Font::DEFAULT, 16.0),
            fonts_loaded: false,
            main_menu_assets: None,
            single_player_assets: None,
            settings_assets: None,
            random_map_assets: None,
            campaign_assets: None,
            file_picker_assets: None,
            pause_menu_assets: None,
            chat_log_assets: None,
            post_game_assets: None,
            civ_builder_assets: None,
            hud_assets: None,
            save_game_assets: None,
            game_tools_assets: None,
            scenario_intro_assets: None,
            diplomacy_assets: None,
            scenario_editor_assets: None,
            custom_campaign_assets: None,
            campaign_scenario_assets: None,
            civ_choice_assets: None,
            chat_input_assets: None,
            splash_assets: None,
            editor_subscreens_assets: None,
            campaign_editor_assets: None,
            editor_triggers_assets: None,
            lan_lobby_assets: None,
            won_internet_assets: None,
            won_dialogs_assets: None,
            won_staging_assets: None,
            active: None,
        }
    }

    fn ensure_fonts(&mut self) {
        if !self.fonts_loaded {
            theme::load_runtime_fonts();
            self.fonts_loaded = true;
        }
    }

    fn open(&mut self, texts: OpenedTexts) -> Result<(), (ScreenId, String)> {
        self.ensure_fonts();
        self.overlay.reset();
        match texts {
            OpenedTexts::MainMenu(t) => {
                if let Some(Screen::MainMenu(m)) = self.active.as_mut() {
                    m.set_texts(t);
                    return Ok(());
                }
                let assets = match self.main_menu_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = main_menu::Assets::load().map_err(|e| (ScreenId::MainMenu, e))?;
                        self.main_menu_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::MainMenu(main_menu::MainMenu::new(assets, t)));
                Ok(())
            }
            OpenedTexts::SinglePlayer(t) => {
                if let Some(Screen::SinglePlayer(s)) = self.active.as_mut() {
                    s.set_texts(t);
                    return Ok(());
                }
                let assets = match self.single_player_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = single_player::Assets::load().map_err(|e| (ScreenId::SinglePlayer, e))?;
                        self.single_player_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::SinglePlayer(single_player::SinglePlayer::new(assets, t)));
                Ok(())
            }
            OpenedTexts::Settings(t) => {
                if let Some(Screen::Settings(s)) = self.active.as_mut() {
                    s.set_texts(*t);
                    return Ok(());
                }
                let assets = match self.settings_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = settings::Assets::load().map_err(|e| (ScreenId::Settings, e))?;
                        self.settings_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::Settings(Box::new(settings::SettingsScreen::new(assets, *t))));
                Ok(())
            }
            OpenedTexts::RandomMap(snap) => {
                if let Some(Screen::RandomMap(r)) = self.active.as_mut() {
                    r.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.random_map_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = random_map::Assets::load().map_err(|e| (ScreenId::RandomMap, e))?;
                        self.random_map_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::RandomMap(random_map::RandomMap::new(assets, *snap)));
                Ok(())
            }
            OpenedTexts::Campaign(t) => {
                if let Some(Screen::Campaign(c)) = self.active.as_mut() {
                    c.set_texts(t);
                    return Ok(());
                }
                let assets = match self.campaign_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = campaign::Assets::load().map_err(|e| (ScreenId::Campaign, e))?;
                        self.campaign_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::Campaign(Box::new(campaign::CampaignPicker::new(assets, t))));
                Ok(())
            }
            OpenedTexts::FilePicker(kind, snap) => {
                let id = match kind {
                    file_picker::FilePickerKind::LoadGame => ScreenId::LoadSave,
                    file_picker::FilePickerKind::Scenario => ScreenId::ScenarioPicker,
                };
                if let Some(Screen::FilePicker(f)) = self.active.as_mut().filter(|s| s.id() == id) {
                    f.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.file_picker_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = file_picker::Assets::load().map_err(|e| (id, e))?;
                        self.file_picker_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::FilePicker(Box::new(file_picker::FilePicker::new(kind, assets, snap))));
                Ok(())
            }
            OpenedTexts::PauseMenu(t) => {
                if let Some(Screen::PauseMenu(p)) = self.active.as_mut() {
                    p.set_texts(t);
                    return Ok(());
                }
                let assets = match self.pause_menu_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = pause_menu::Assets::load().map_err(|e| (ScreenId::PauseMenu, e))?;
                        self.pause_menu_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::PauseMenu(pause_menu::PauseMenu::new(assets, t)));
                Ok(())
            }
            OpenedTexts::ChatLog(t) => {
                if let Some(Screen::ChatLog(c)) = self.active.as_mut() {
                    c.set_texts(t);
                    return Ok(());
                }
                let assets = match self.chat_log_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = chat_log::Assets::load().map_err(|e| (ScreenId::ChatLog, e))?;
                        self.chat_log_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::ChatLog(chat_log::ChatLogDialog::new(assets, t)));
                Ok(())
            }
            OpenedTexts::PostGame(t) => {
                if let Some(Screen::PostGame(g)) = self.active.as_mut() {
                    g.set_texts(*t);
                    return Ok(());
                }
                let assets = match self.post_game_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = post_game::Assets::load().map_err(|e| (ScreenId::PostGame, e))?;
                        self.post_game_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::PostGame(Box::new(post_game::PostGameScreen::new(assets, *t))));
                Ok(())
            }
            OpenedTexts::CivBuilder(snap) => {
                if let Some(Screen::CivBuilder(c)) = self.active.as_mut() {
                    c.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.civ_builder_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = civ_builder::Assets::load().map_err(|e| (ScreenId::CivBuilder, e))?;
                        self.civ_builder_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::CivBuilder(Box::new(civ_builder::CivBuilderScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::Hud(snap) => {
                if let Some(Screen::Hud(h)) = self.active.as_mut() {
                    h.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.hud_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = hud::Assets::load().map_err(|e| (ScreenId::Hud, e))?;
                        self.hud_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::Hud(Box::new(hud::HudScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::SaveGame(snap) => {
                if let Some(Screen::SaveGame(s)) = self.active.as_mut() {
                    s.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.save_game_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = save_game::Assets::load().map_err(|e| (ScreenId::SaveGame, e))?;
                        self.save_game_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::SaveGame(Box::new(save_game::SaveGameDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::GameTools(t) => {
                if let Some(Screen::GameTools(g)) = self.active.as_mut() {
                    g.set_texts(t);
                    return Ok(());
                }
                let assets = match self.game_tools_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = game_tools::Assets::load().map_err(|e| (ScreenId::GameTools, e))?;
                        self.game_tools_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::GameTools(game_tools::GameTools::new(assets, t)));
                Ok(())
            }
            OpenedTexts::ScenarioIntro(snap) => {
                if let Some(Screen::ScenarioIntro(s)) = self.active.as_mut() {
                    s.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.scenario_intro_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = scenario_intro::Assets::load().map_err(|e| (ScreenId::ScenarioIntro, e))?;
                        self.scenario_intro_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active =
                    Some(Screen::ScenarioIntro(Box::new(scenario_intro::ScenarioIntroDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::Diplomacy(snap) => {
                if let Some(Screen::Diplomacy(d)) = self.active.as_mut() {
                    d.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.diplomacy_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = diplomacy::Assets::load().map_err(|e| (ScreenId::Diplomacy, e))?;
                        self.diplomacy_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::Diplomacy(Box::new(diplomacy::DiplomacyDialog::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::ScenarioEditor(snap) => {
                if let Some(Screen::ScenarioEditor(se)) = self.active.as_mut() {
                    se.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.scenario_editor_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = scenario_editor::Assets::load().map_err(|e| (ScreenId::ScenarioEditor, e))?;
                        self.scenario_editor_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active =
                    Some(Screen::ScenarioEditor(Box::new(scenario_editor::ScenarioEditorScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::CustomCampaign(snap) => {
                if let Some(Screen::CustomCampaign(c)) = self.active.as_mut() {
                    c.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.custom_campaign_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = custom_campaign::Assets::load().map_err(|e| (ScreenId::CustomCampaign, e))?;
                        self.custom_campaign_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active =
                    Some(Screen::CustomCampaign(Box::new(custom_campaign::CustomCampaignDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::CampaignScenario(snap) => {
                if let Some(Screen::CampaignScenario(c)) = self.active.as_mut() {
                    c.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.campaign_scenario_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = campaign_scenario::Assets::load().map_err(|e| (ScreenId::CampaignScenario, e))?;
                        self.campaign_scenario_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::CampaignScenario(Box::new(campaign_scenario::CampaignScenarioScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::CivChoice(snap) => {
                if let Some(Screen::CivChoice(c)) = self.active.as_mut() {
                    c.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.civ_choice_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = civ_choice::Assets::load().map_err(|e| (ScreenId::CivChoice, e))?;
                        self.civ_choice_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::CivChoice(Box::new(civ_choice::CivChoiceScreen::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::ChatInput(snap) => {
                if let Some(Screen::ChatInput(c)) = self.active.as_mut() {
                    c.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.chat_input_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = chat_input::Assets::load().map_err(|e| (ScreenId::ChatInput, e))?;
                        self.chat_input_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::ChatInput(Box::new(chat_input::ChatInputDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::Splash(snap) => {
                if let Some(Screen::Splash(s)) = self.active.as_mut() {
                    s.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.splash_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = splash::Assets::load().map_err(|e| (ScreenId::Splash, e))?;
                        self.splash_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::Splash(Box::new(splash::SplashScreen::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::EditorSubscreens(snap) => {
                if let Some(Screen::EditorSubscreens(e)) = self.active.as_mut() {
                    e.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.editor_subscreens_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = editor_subscreens::Assets::load().map_err(|e| (ScreenId::EditorSubscreens, e))?;
                        self.editor_subscreens_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::EditorSubscreens(Box::new(editor_subscreens::EditorSubscreensScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::CampaignEditor(snap) => {
                if let Some(Screen::CampaignEditor(c)) = self.active.as_mut() {
                    c.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.campaign_editor_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = campaign_editor::Assets::load().map_err(|e| (ScreenId::CampaignEditor, e))?;
                        self.campaign_editor_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active =
                    Some(Screen::CampaignEditor(Box::new(campaign_editor::CampaignEditorScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::EditorTriggers(snap) => {
                if let Some(Screen::EditorTriggers(et)) = self.active.as_mut() {
                    et.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.editor_triggers_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = editor_triggers::Assets::load().map_err(|e| (ScreenId::EditorTriggers, e))?;
                        self.editor_triggers_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active =
                    Some(Screen::EditorTriggers(Box::new(editor_triggers::EditorTriggersScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::LanLobby(snap) => {
                if let Some(Screen::LanLobby(l)) = self.active.as_mut() {
                    l.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.lan_lobby_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = lan_lobby::Assets::load().map_err(|e| (ScreenId::LanLobby, e))?;
                        self.lan_lobby_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::LanLobby(Box::new(lan_lobby::LanLobbyScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::WonInternet(snap) => {
                if let Some(Screen::WonInternet(w)) = self.active.as_mut() {
                    w.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.won_internet_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = won_internet::Assets::load().map_err(|e| (ScreenId::WonInternet, e))?;
                        self.won_internet_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::WonInternet(Box::new(won_internet::WonRootScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::WonDialogs(snap) => {
                if let Some(Screen::WonDialogs(w)) = self.active.as_mut() {
                    w.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.won_dialogs_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = won_dialogs::Assets::load().map_err(|e| (ScreenId::WonDialogs, e))?;
                        self.won_dialogs_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active =
                    Some(Screen::WonDialogs(Box::new(won_dialogs::WonDialogsScreen::from_snapshot(assets, *snap))));
                Ok(())
            }
            OpenedTexts::WonStaging(snap) => {
                if let Some(Screen::WonStaging(w)) = self.active.as_mut() {
                    w.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.won_staging_assets.clone() {
                    Some(a) => a,
                    None => {
                        let loaded = won_staging::Assets::load().map_err(|e| (ScreenId::WonStaging, e))?;
                        self.won_staging_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.active = Some(Screen::WonStaging(Box::new(won_staging::WonStagingScreen::new(assets, *snap))));
                Ok(())
            }
        }
    }
}

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
}

#[cfg(not(test))]
fn ui_manager() -> Cpp {
    crate::gamecpp::globals::get!(gUIManager) as Cpp
}

#[cfg(not(test))]
/// The top form and its id (0 when there is none).
fn top_form() -> (Cpp, u32) {
    let manager = ui_manager();
    if manager.is_null() {
        return (std::ptr::null_mut(), 0);
    }
    let form = direct::manager_call(manager, EeUiManagerCall::CurrentForm, 0, 0, 0) as Cpp;
    if form.is_null() {
        return (form, 0);
    }
    (form, direct::form_call(form, EeUiFormCall::FormId, 0, 0) as u32)
}

/// The UI thread, before each window event: the active form, and the screen actions the screen sent.
#[cfg(not(test))]
pub fn pump_begin() {
    for screen in ALL_SCREENS {
        if !matches!(screen, ScreenId::EditorTriggers | ScreenId::WonDialogs) {
            ee_ui::iced_forms::set(screen.form_id(), screen.is_enabled());
        }
    }
    ee_ui::iced_forms::set(
        FORM_SCENARIO_EDITOR,
        ScreenId::ScenarioEditor.is_enabled() || ScreenId::EditorSubscreens.is_enabled(),
    );
    let (form, id) = top_form();
    let active_screen = if ScreenId::WonInternet.is_enabled()
        && (ee_won_lobby::gameprv::ee_won_lobby_on_login_screen()
            || ee_won_lobby::gameprv::ee_won_lobby_game_screen_type() == 2)
    {
        Some(ScreenId::WonInternet)
    } else if ScreenId::WonStaging.is_enabled() && ee_won_lobby::gameprv::ee_won_lobby_game_screen_type() != 0 {
        Some(ScreenId::WonStaging)
    } else if ScreenId::LanLobby.is_enabled() && ee_won_lobby::gameprv::lan_is_active() {
        Some(ScreenId::LanLobby)
    } else if id == FORM_SCENARIO_EDITOR && ScreenId::EditorTriggers.is_enabled() && is_editor_triggers_tab_active(form)
    {
        ee_ui::iced_forms::set(FORM_SCENARIO_EDITOR, true);
        Some(ScreenId::EditorTriggers)
    } else if id == FORM_SCENARIO_EDITOR && ScreenId::EditorSubscreens.is_enabled() {
        let active_tab = scenario_editor::ScenarioEditorHost::active_tab_index(&mut LiveScenarioEditorHost(form));
        if !ScreenId::ScenarioEditor.is_enabled() || editor_subscreens::is_subscreen_tab(active_tab) {
            Some(ScreenId::EditorSubscreens)
        } else {
            Some(ScreenId::ScenarioEditor)
        }
    } else {
        ScreenId::from_form(id).filter(|s| s.is_enabled())
    };
    let active = active_screen.map_or(0, ScreenId::form_id);
    let was = ACTIVE.swap(active, Ordering::SeqCst);
    let Some(screen) = active_screen else { return };
    if was != active {
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let mut last_rmap = None;
        let mut last_fp = None;
        let mut last_civ = None;
        let mut last_hud = None;
        let mut last_save = None;
        let mut last_dip = None;
        let mut last_se = None;
        let mut last_cc = None;
        let mut last_cs = None;
        let mut last_civ_choice = None;
        let mut last_splash = None;
        let mut last_editor_sub = None;
        let mut last_camp_ed = None;
        let mut last_editor_triggers = None;
        let mut last_lan_lobby = None;
        let mut last_won_internet = None;
        let mut last_won_dialogs = None;
        let mut last_won_staging = None;
        let texts = match screen {
            ScreenId::MainMenu => OpenedTexts::MainMenu(main_menu::Texts::read(&mut host)),
            ScreenId::SinglePlayer => OpenedTexts::SinglePlayer(single_player::Texts::read(&mut host)),
            ScreenId::Settings => OpenedTexts::Settings(Box::new(settings::Texts::read(
                &mut host,
                crate::screens::settings_form_ffi::is_in_game(),
            ))),
            ScreenId::RandomMap => {
                let snap = read_random_map_snapshot(&mut host);
                last_rmap = Some(snap.clone());
                OpenedTexts::RandomMap(Box::new(snap))
            }
            ScreenId::Campaign => OpenedTexts::Campaign(campaign::Texts::read(&mut host)),
            ScreenId::LoadSave => {
                let snap = file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::LoadGame);
                last_fp = Some(snap.clone());
                OpenedTexts::FilePicker(file_picker::FilePickerKind::LoadGame, snap)
            }
            ScreenId::ScenarioPicker => {
                let snap = file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::Scenario);
                last_fp = Some(snap.clone());
                OpenedTexts::FilePicker(file_picker::FilePickerKind::Scenario, snap)
            }
            ScreenId::PauseMenu => OpenedTexts::PauseMenu(pause_menu::Texts::read(&mut host)),
            ScreenId::ChatLog => OpenedTexts::ChatLog(chat_log::Texts::read(&mut host)),
            ScreenId::PostGame => OpenedTexts::PostGame(Box::new(post_game::Texts::read(&mut host))),
            ScreenId::CivBuilder | ScreenId::CivName | ScreenId::CivSave | ScreenId::CivLoad => {
                let snap = read_civ_builder_snapshot(screen.form_id());
                last_civ = Some(snap.clone());
                OpenedTexts::CivBuilder(Box::new(snap))
            }
            ScreenId::Hud => {
                let snap = read_hud_snapshot(form);
                last_hud = Some(snap.clone());
                OpenedTexts::Hud(Box::new(snap))
            }
            ScreenId::SaveGame => {
                let snap = save_game::Snapshot::read(&mut host);
                last_save = Some(snap.clone());
                OpenedTexts::SaveGame(snap)
            }
            ScreenId::GameTools => OpenedTexts::GameTools(game_tools::Texts::read(&mut host)),
            ScreenId::ScenarioIntro => OpenedTexts::ScenarioIntro(scenario_intro::Snapshot::read(&mut host)),
            ScreenId::Diplomacy => {
                let snap = diplomacy::Snapshot::read(&mut host);
                last_dip = Some(snap.clone());
                OpenedTexts::Diplomacy(Box::new(snap))
            }
            ScreenId::ScenarioEditor => {
                let snap = read_scenario_editor_snapshot(form);
                last_se = Some(snap.clone());
                OpenedTexts::ScenarioEditor(Box::new(snap))
            }
            ScreenId::CustomCampaign => {
                let snap = custom_campaign::Snapshot::read(&mut host);
                last_cc = Some(snap.clone());
                OpenedTexts::CustomCampaign(snap)
            }
            ScreenId::CampaignScenario => {
                let snap = campaign_scenario::Snapshot::read(&mut host);
                last_cs = Some(snap.clone());
                OpenedTexts::CampaignScenario(Box::new(snap))
            }
            ScreenId::CivChoice => {
                let snap = read_civ_choice_snapshot(form);
                last_civ_choice = Some(snap.clone());
                OpenedTexts::CivChoice(snap)
            }
            ScreenId::ChatInput => OpenedTexts::ChatInput(chat_input::Snapshot::read(&mut host)),
            ScreenId::Splash => {
                let snap = read_splash_snapshot(form);
                last_splash = Some(snap.clone());
                OpenedTexts::Splash(snap)
            }
            ScreenId::EditorSubscreens => {
                let snap = read_editor_subscreens_snapshot(form);
                last_editor_sub = Some(snap.clone());
                OpenedTexts::EditorSubscreens(Box::new(snap))
            }
            ScreenId::CampaignEditor => {
                let snap = read_campaign_editor_snapshot(form);
                last_camp_ed = Some(snap.clone());
                OpenedTexts::CampaignEditor(Box::new(snap))
            }
            ScreenId::EditorTriggers => {
                let snap = read_editor_triggers_snapshot(form);
                last_editor_triggers = Some(snap.clone());
                OpenedTexts::EditorTriggers(Box::new(snap))
            }
            ScreenId::LanLobby => {
                let snap = read_lan_lobby_snapshot();
                last_lan_lobby = Some(snap.clone());
                OpenedTexts::LanLobby(Box::new(snap))
            }
            ScreenId::WonInternet => {
                let snap = read_won_internet_snapshot();
                last_won_internet = Some(snap.clone());
                OpenedTexts::WonInternet(Box::new(snap))
            }
            ScreenId::WonDialogs => {
                let snap = read_won_dialogs_snapshot().unwrap_or_default();
                last_won_dialogs = Some(snap.clone());
                OpenedTexts::WonDialogs(Box::new(snap))
            }
            ScreenId::WonStaging => {
                let snap = read_won_staging_snapshot();
                last_won_staging = Some(snap.clone());
                OpenedTexts::WonStaging(Box::new(snap))
            }
        };
        mailbox(|m| {
            m.events.clear();
            m.outbox.clear();
            m.probed.clear();
            m.updated_random_map = None;
            m.last_random_map = last_rmap;
            m.updated_file_picker = None;
            m.last_file_picker = last_fp;
            m.updated_civ_builder = None;
            m.last_civ_builder = last_civ;
            m.updated_hud = None;
            m.last_hud = last_hud;
            m.hud_hit_rects.clear();
            m.hud_mouse_captured = false;
            m.updated_save_game = None;
            m.last_save_game = last_save;
            m.updated_diplomacy = None;
            m.last_diplomacy = last_dip;
            m.updated_scenario_editor = None;
            m.last_scenario_editor = last_se;
            m.updated_custom_campaign = None;
            m.last_custom_campaign = last_cc;
            m.updated_campaign_scenario = None;
            m.last_campaign_scenario = last_cs;
            m.updated_civ_choice = None;
            m.last_civ_choice = last_civ_choice;
            m.updated_splash = None;
            m.last_splash = last_splash;
            m.updated_editor_subscreens = None;
            m.last_editor_subscreens = last_editor_sub;
            m.updated_campaign_editor = None;
            m.last_campaign_editor = last_camp_ed;
            m.updated_editor_triggers = None;
            m.last_editor_triggers = last_editor_triggers;
            m.updated_lan_lobby = None;
            m.last_lan_lobby = last_lan_lobby;
            m.updated_won_internet = None;
            m.last_won_internet = last_won_internet;
            m.updated_won_dialogs = None;
            m.last_won_dialogs = last_won_dialogs;
            m.updated_won_staging = None;
            m.last_won_staging = last_won_staging;
            m.opened = Some(texts);
        });
    } else if screen == ScreenId::RandomMap {
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let snap = read_random_map_snapshot(&mut host);
        mailbox(|m| {
            if m.last_random_map.as_ref() != Some(&snap) {
                m.last_random_map = Some(snap.clone());
                m.updated_random_map = Some(Box::new(snap));
            }
        });
    } else if matches!(screen, ScreenId::LoadSave | ScreenId::ScenarioPicker) {
        let kind = match screen {
            ScreenId::LoadSave => file_picker::FilePickerKind::LoadGame,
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
        let snap = read_civ_builder_snapshot(screen.form_id());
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
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let snap = campaign_scenario::Snapshot::read(&mut host);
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
        let snap = read_lan_lobby_snapshot();
        mailbox(|m| {
            if m.last_lan_lobby.as_ref() != Some(&snap) {
                m.last_lan_lobby = Some(snap.clone());
                m.updated_lan_lobby = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::WonInternet {
        let snap = read_won_internet_snapshot();
        mailbox(|m| {
            if m.last_won_internet.as_ref() != Some(&snap) {
                m.last_won_internet = Some(snap.clone());
                m.updated_won_internet = Some(Box::new(snap));
            }
        });
    } else if screen == ScreenId::WonDialogs {
        if let Some(snap) = read_won_dialogs_snapshot() {
            mailbox(|m| {
                if m.last_won_dialogs.as_ref() != Some(&snap) {
                    m.last_won_dialogs = Some(snap.clone());
                    m.updated_won_dialogs = Some(Box::new(snap));
                }
            });
        }
    } else if screen == ScreenId::WonStaging {
        let snap = read_won_staging_snapshot();
        mailbox(|m| {
            if m.last_won_staging.as_ref() != Some(&snap) {
                m.last_won_staging = Some(snap.clone());
                m.updated_won_staging = Some(Box::new(snap));
            }
        });
    }
    let actions = mailbox(|m| std::mem::take(&mut m.outbox));
    let manager = ui_manager();
    for action in actions {
        if let ScreenAction::PlaySound(path) = action {
            theme::play_ui_sound(path);
            continue;
        }
        if action.plays_click_sound() {
            theme::play_button_click_sound();
        }
        // under the UI's lock, as the toolkit runs its own events (`UpdateUI`)
        direct::manager_call(manager, EeUiManagerCall::LockForCopy, 0, 0, 0);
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
                    let list = crate::screens::civ_whole::upgrade_list(
                        h,
                        FORM_CIV_CHOICE as i64,
                        civ_choice::CTL_CIV_LIST as i64,
                    );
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
            ScreenAction::PlaySound(_) => unreachable!(),
            ScreenAction::EditorSubscreens(act) => dispatch_editor_subscreens_action(form, act),
            ScreenAction::CampaignEditor(act) => dispatch_campaign_editor_action(form, act),
            ScreenAction::EditorTriggers(act) => dispatch_editor_triggers_action(form, act),
            ScreenAction::LanLobby(act) => dispatch_lan_lobby_action(act),
            ScreenAction::WonInternet(act) => dispatch_won_internet_action(act),
            ScreenAction::WonDialogs(act) => dispatch_won_dialogs_action(act),
            ScreenAction::WonStaging(act) => dispatch_won_staging_action(act),
        }
        direct::manager_call(manager, EeUiManagerCall::LockForCopy, 1, 0, 0);
    }
}

#[cfg(not(test))]
fn read_random_map_snapshot(host: &mut crate::screens::menus_ffi::Form) -> random_map::Snapshot {
    use crate::screens::lobby_form::{
        LobbyHost, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_LOCK, EE_SCREENS_LE_READ_UNLOCK, LE_FORM_LOBBY,
    };
    host.call(LE_FORM_LOBBY, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_LOCK, 0, 0, 0);
    let snap = random_map::Snapshot::read(host);
    host.call(LE_FORM_LOBBY, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_UNLOCK, 0, 0, 0);
    snap
}

#[cfg(not(test))]
struct LiveCivHost;

#[cfg(not(test))]
impl civ_builder::CivUiHost for LiveCivHost {
    fn string(&mut self, id: u32) -> String {
        use crate::screens::civ_whole::Cb;
        let (_, bytes) = crate::screens::civ_whole_ffi::Host.string(id as i64);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn label_text(&mut self, form: u32, control: u32) -> String {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_LABEL_TEXT};
        let (r, bytes) =
            crate::screens::civ_whole_ffi::Host.t(EE_SCREENS_CBW_LABEL_TEXT, 0, form as i64, control as i64, 0);
        if r == 0 {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            String::new()
        }
    }

    fn edit_text(&mut self, form: u32, control: u32) -> String {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_EDIT_TEXT};
        let (r, bytes) =
            crate::screens::civ_whole_ffi::Host.t(EE_SCREENS_CBW_EDIT_TEXT, 0, form as i64, control as i64, 0);
        if r == 0 {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            String::new()
        }
    }

    fn is_visible(&mut self, form_id: u32, control_id: u32) -> bool {
        let mgr = ui_manager();
        if mgr.is_null() {
            return false;
        }
        let form = direct::form_by_id(mgr, form_id);
        if form.is_null() {
            return false;
        }
        let ctl = direct::form_call(form, EeUiFormCall::ControlById, control_id as isize, 0) as Cpp;
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
    }

    fn upgrade_list_lines(&mut self, form: u32, control: u32) -> (Vec<Vec<u8>>, Option<u32>, bool) {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_FLAG_SHOW_POINTS, EE_SCREENS_CBW_L_FLAG};
        let h = &mut crate::screens::civ_whole_ffi::Host;
        let list = crate::screens::civ_whole::upgrade_list(h, form as i64, control as i64);
        if list == 0 {
            return (Vec::new(), None, false);
        }
        let lines = crate::screens::civ_list::lines(h, list);
        let selected = crate::screens::civ_list::current_selection(h, list);
        let show_points = h.v(EE_SCREENS_CBW_L_FLAG, list, EE_SCREENS_CBW_FLAG_SHOW_POINTS, 0, 0) != 0;
        (lines, selected, show_points)
    }

    fn is_power_level(&mut self, level: u32) -> bool {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_IS_POWER_LEVEL};
        crate::screens::civ_whole_ffi::Host.v(EE_SCREENS_CBW_IS_POWER_LEVEL, 0, level as i64, 0, 0) != 0
    }

    fn file_list(&mut self, form_id: u32, control_id: u32) -> (Vec<String>, Option<usize>) {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_FILE_SELECTION};
        let mgr = ui_manager();
        let mut files = Vec::new();
        if !mgr.is_null() {
            let form = direct::form_by_id(mgr, form_id);
            if !form.is_null() {
                let ctl = direct::form_call(form, EeUiFormCall::ControlById, control_id as isize, 0) as Cpp;
                if !ctl.is_null() {
                    let mut i = 0isize;
                    while let Some(line) = direct::list_line(ctl, i) {
                        files.push(String::from_utf8_lossy(&line).into_owned());
                        i += 1;
                    }
                }
            }
        }
        let (r, vals) =
            crate::screens::civ_whole_ffi::Host.vs(EE_SCREENS_CBW_FILE_SELECTION, 0, form_id as i64, control_id as i64);
        let selected = if r == 0 { vals.first().copied().map(|v| v as usize) } else { None };
        (files, selected)
    }

    fn is_locked(&mut self) -> bool {
        crate::screens::civ_whole::state().locked
    }
}

#[cfg(not(test))]
fn read_civ_builder_snapshot(active_form: u32) -> civ_builder::Snapshot {
    civ_builder::Snapshot::read(&mut LiveCivHost, active_form)
}

#[cfg(not(test))]
fn dispatch_civ_builder_action(form: Cpp, action: civ_builder::Action) {
    use crate::screens::civ_builder::{
        EE_SCREENS_CB_POTENTIAL_SELECTED, EE_SCREENS_CB_PURCHASE, EE_SCREENS_CB_PURCHASED_SELECTED,
        EE_SCREENS_CB_RETURNED,
    };
    use crate::screens::civ_whole::{
        Cb, EE_SCREENS_CBW_L_SELECT, EE_SCREENS_CBW_SET_EDIT_TEXT, FORM_BUILDER, LIST_AVAILABLE, LIST_BOUGHT,
    };
    match action {
        civ_builder::Action::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::civ_builder_ffi::dispatch(&mut host, event);
        }
        civ_builder::Action::BuyUpgrade { line } => {
            let h = &mut crate::screens::civ_whole_ffi::Host;
            let list = crate::screens::civ_whole::upgrade_list(h, FORM_BUILDER, LIST_AVAILABLE);
            if list != 0 {
                h.v(EE_SCREENS_CBW_L_SELECT, list, line as i64, 0, 0);
            }
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_POTENTIAL_SELECTED);
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_PURCHASE);
        }
        civ_builder::Action::ReturnUpgrade { line } => {
            let h = &mut crate::screens::civ_whole_ffi::Host;
            let list = crate::screens::civ_whole::upgrade_list(h, FORM_BUILDER, LIST_BOUGHT);
            if list != 0 {
                h.v(EE_SCREENS_CBW_L_SELECT, list, line as i64, 0, 0);
            }
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_PURCHASED_SELECTED);
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_RETURNED);
        }
        civ_builder::Action::SetEditText { form: form_id, control, text } => {
            crate::screens::civ_whole_ffi::Host.vt(
                EE_SCREENS_CBW_SET_EDIT_TEXT,
                0,
                form_id as i64,
                control as i64,
                text.as_bytes(),
            );
        }
        civ_builder::Action::SelectFile { form: form_id, control, line, event } => {
            let mgr = ui_manager();
            if !mgr.is_null() {
                let target_form = direct::form_by_id(mgr, form_id);
                if !target_form.is_null() {
                    let ctl = direct::form_call(target_form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
                    if !ctl.is_null() {
                        direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
                    }
                }
            }
            if let Some(ev) = event {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::civ_builder_ffi::dispatch(&mut host, ev);
            }
        }
    }
}

#[cfg(not(test))]
struct LiveHudHost(Cpp);

#[cfg(not(test))]
impl hud::HudHost for LiveHudHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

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
        direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
    }

    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() || !direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false) {
            return None;
        }
        let mut f = [0.0f32; 4];
        let cur = direct::status_call(ctl, ee_ui::statusobj::EeUiStatusBarCall::CurrentRangeValue, 0, 0, &mut f)?;
        let max = direct::status_call(ctl, ee_ui::statusobj::EeUiStatusBarCall::MaxRange, 0, 0, &mut f)?;
        Some((cur as i32, max as i32))
    }

    fn control_help_id(&mut self, control: u32) -> u32 {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return 0;
        }
        direct::with_fields(ctl, |f| f.mStringTableID).unwrap_or(0)
    }
}

#[cfg(not(test))]
fn read_hud_snapshot(form: Cpp) -> hud::Snapshot {
    hud::Snapshot::read(&mut LiveHudHost(form))
}

#[cfg(not(test))]
fn dispatch_hud_action(form: Cpp, action: hud::Action) {
    match action {
        hud::Action::MainGameEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_ffi::dispatch(&mut host, event);
        }
        hud::Action::OptionsEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_options_ffi::dispatch(&mut host, event);
        }
        hud::Action::TriggerControl(control) => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                let mut f = [0.0f32; 4];
                direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
            }
        }
    }
}

#[cfg(not(test))]
struct LiveScenarioEditorHost(Cpp);

#[cfg(not(test))]
impl scenario_editor::ScenarioEditorHost for LiveScenarioEditorHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_text(ctl)).into_owned()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut i = 0isize;
        while let Some(line) = direct::list_line(ctl, i) {
            lines.push(String::from_utf8_lossy(&line).into_owned());
            i += 1;
        }
        lines
    }

    fn active_tab_index(&mut self) -> usize {
        for idx in 0..7usize {
            let ctl = direct::control(self.0, scenario_editor::CTL_TAB_BASE + idx as u32);
            if !ctl.is_null() && direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false) {
                return idx;
            }
        }
        0
    }

    fn ui_hidden(&mut self) -> bool {
        false
    }
}

#[cfg(not(test))]
struct LiveCivChoiceHost(Cpp);

#[cfg(not(test))]
impl civ_choice::CivChoiceUiHost for LiveCivChoiceHost {
    fn string(&mut self, id: u32) -> String {
        use crate::screens::civ_whole::Cb;
        let (_, bytes) = crate::screens::civ_whole_ffi::Host.string(id as i64);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn civ_list(&mut self) -> (Vec<String>, Option<usize>) {
        let h = &mut crate::screens::civ_whole_ffi::Host;
        let list = crate::screens::civ_whole::upgrade_list(h, FORM_CIV_CHOICE as i64, civ_choice::CTL_CIV_LIST as i64);
        if list == 0 {
            return (Vec::new(), None);
        }
        let lines = crate::screens::civ_list::lines(h, list)
            .into_iter()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .collect();
        let selected = crate::screens::civ_list::current_selection(h, list).map(|s| s as usize);
        (lines, selected)
    }

    fn stats_list(&mut self) -> Vec<String> {
        let h = &mut crate::screens::civ_whole_ffi::Host;
        let list =
            crate::screens::civ_whole::upgrade_list(h, FORM_CIV_CHOICE as i64, civ_choice::CTL_STATS_LIST as i64);
        if list == 0 {
            return Vec::new();
        }
        crate::screens::civ_list::lines(h, list).into_iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
    }

    fn label_text(&mut self, control: u32) -> String {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_text(ctl)).into_owned()
    }
}

#[cfg(not(test))]
fn read_civ_choice_snapshot(form: Cpp) -> civ_choice::Snapshot {
    civ_choice::Snapshot::read(&mut LiveCivChoiceHost(form))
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
        direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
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
}

#[cfg(not(test))]
fn read_scenario_editor_snapshot(form: Cpp) -> scenario_editor::Snapshot {
    scenario_editor::Snapshot::read(&mut LiveScenarioEditorHost(form))
}

#[cfg(not(test))]
fn dispatch_scenario_editor_action(form: Cpp, action: scenario_editor::Action) {
    match action {
        scenario_editor::Action::ScenarioEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        scenario_editor::Action::TriggerControl(control) => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                let mut f = [0.0f32; 4];
                direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
            }
        }
        scenario_editor::Action::SelectListLine { control, line } => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
            }
        }
        scenario_editor::Action::SelectPlayer(idx) => {
            let ctl = direct::control(form, scenario_editor::CTL_PLAYER_COMBO);
            if !ctl.is_null() {
                direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, idx as isize, 0);
            }
        }
    }
}

#[cfg(not(test))]
fn read_splash_snapshot(form: Cpp) -> splash::Snapshot {
    splash::Snapshot::read(&mut LiveSplashHost(form))
}

#[cfg(not(test))]
impl editor_subscreens::EditorSubscreensHost for LiveScenarioEditorHost {
    fn string(&mut self, id: u32) -> String {
        <Self as scenario_editor::ScenarioEditorHost>::string(self, id)
    }

    fn label_text(&mut self, control: u32) -> String {
        <Self as scenario_editor::ScenarioEditorHost>::label_text(self, control)
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        <Self as scenario_editor::ScenarioEditorHost>::list_lines(self, control)
    }

    fn active_tab_index(&mut self) -> usize {
        <Self as scenario_editor::ScenarioEditorHost>::active_tab_index(self)
    }
}

#[cfg(not(test))]
struct LiveLanLobbyHost;

#[cfg(not(test))]
impl lan_lobby::LanLobbyHost for LiveLanLobbyHost {
    fn player_name(&mut self) -> String {
        ee_won_lobby::gameprv::lan_player_name()
    }

    fn games(&mut self) -> Vec<lan_lobby::LanGameRow> {
        Vec::new()
    }

    fn chat_log(&mut self) -> Vec<lan_lobby::ChatEntry> {
        Vec::new()
    }

    fn in_staging(&mut self) -> bool {
        ee_won_lobby::gameprv::ee_won_lobby_game_screen_type() != 0
    }

    fn is_host(&mut self) -> bool {
        ee_won_lobby::gameprv::lan_is_captain()
    }

    fn is_ready(&mut self) -> bool {
        ee_won_lobby::gameprv::lan_is_ready()
    }

    fn staging_players(&mut self) -> Vec<lan_lobby::StagingPlayer> {
        Vec::new()
    }

    fn game_settings(&mut self) -> lan_lobby::GameSettingsSummary {
        lan_lobby::GameSettingsSummary::default()
    }

    fn status_banner(&mut self) -> String {
        if ee_won_lobby::gameprv::lan_is_active() {
            String::from("LAN Discovery Active")
        } else {
            String::from("Disconnected")
        }
    }
}

#[cfg(not(test))]
fn read_editor_subscreens_snapshot(form: Cpp) -> editor_subscreens::Snapshot {
    editor_subscreens::Snapshot::read(&mut LiveScenarioEditorHost(form))
}

#[cfg(not(test))]
fn dispatch_editor_subscreens_action(form: Cpp, action: editor_subscreens::Action) {
    match action {
        editor_subscreens::Action::ScenarioEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        editor_subscreens::Action::TriggerControl(control) => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                let mut f = [0.0f32; 4];
                direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
            }
        }
        editor_subscreens::Action::SelectPlayer(idx) => {
            let ctl = direct::control(form, editor_subscreens::CTL_PLAYER_COMBO);
            if !ctl.is_null() {
                direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, idx as isize, 0);
            }
        }
    }
}

#[cfg(not(test))]
struct LiveCampaignEditorHost(Cpp);

#[cfg(not(test))]
impl campaign_editor::CampaignEditorUiHost for LiveCampaignEditorHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn edit_text(&mut self, control: u32) -> String {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let bytes = host.text(crate::screens::menus::EE_SCREENS_TEXT_EDIT, control);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut i = 0isize;
        while let Some(line) = direct::list_line(ctl, i) {
            lines.push(String::from_utf8_lossy(&line).into_owned());
            i += 1;
        }
        lines
    }

    fn list_selected(&mut self, control: u32) -> Option<usize> {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let sel = host.call(crate::screens::save_load::EE_SCREENS_OP_FORM_LIST_SELECTED, 0, control, 0);
        (sel != u32::MAX).then_some(sel as usize)
    }

    fn combo_lines(&mut self, control: u32) -> Vec<String> {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let count = host.call(crate::screens::campaign_editor::EE_SCREENS_OP_CE_COMBO_COUNT, control, 0, 0);
        let mut out = Vec::with_capacity(count.min(256) as usize);
        for i in 0..count.min(256) {
            let bytes =
                host.text(crate::screens::settings_form::EE_SCREENS_TEXT_COMBO_DATA, control << 16 | (i & 0xffff));
            out.push(String::from_utf8_lossy(&bytes).into_owned());
        }
        out
    }

    fn combo_selected(&mut self, control: u32) -> Option<usize> {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let sel = host.call(crate::screens::campaign_editor::EE_SCREENS_OP_CE_COMBO_SELECTION, control, 0, 0);
        (sel != u32::MAX).then_some(sel as usize)
    }

    fn is_unlocked(&mut self) -> bool {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        host.call(crate::screens::campaign_editor::EE_SCREENS_GAME_CE_UNLOCKED, 0, 0, 0) != 0
    }
}

#[cfg(not(test))]
fn is_editor_triggers_tab_active(form: Cpp) -> bool {
    let ctl = direct::control(form, editor_triggers::CTL_ENTRY_LIST);
    !ctl.is_null() && direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
}

#[cfg(not(test))]
struct LiveEditorTriggersHost(Cpp);

#[cfg(not(test))]
impl editor_triggers::EditorTriggersHost for LiveEditorTriggersHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_text(ctl)).into_owned()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut i = 0isize;
        while let Some(line) = direct::list_line(ctl, i) {
            lines.push(String::from_utf8_lossy(&line).into_owned());
            i += 1;
        }
        lines
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        use crate::screens::settings_form::SettingsHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let (rc, sel) = host.list_selection(control);
        (rc == 0).then_some(sel as usize)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
    }

    fn is_checked(&mut self, control: u32) -> bool {
        use crate::screens::settings_form::SettingsHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        host.checkbox(control)
    }
}

#[cfg(not(test))]
fn read_campaign_editor_snapshot(form: Cpp) -> campaign_editor::Snapshot {
    campaign_editor::Snapshot::read(&mut LiveCampaignEditorHost(form))
}

#[cfg(not(test))]
fn dispatch_campaign_editor_action(form: Cpp, action: campaign_editor::Action) {
    match action {
        campaign_editor::Action::SetEditText { control, text } => {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.set_edit_text(control, text.as_bytes());
        }
        campaign_editor::Action::SelectListLine { control, line } => {
            use crate::screens::campaign_editor::CampaignEditorHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.call(crate::screens::campaign_editor::EE_SCREENS_OP_CE_LIST_SELECT, control, line, 1);
        }
        campaign_editor::Action::SelectComboLine { control, line } => {
            use crate::screens::settings_form::SettingsHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.combo_select(control, line);
        }
        campaign_editor::Action::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::campaign_editor_ffi::dispatch(&mut host, event);
        }
    }
}

#[cfg(not(test))]
fn read_editor_triggers_snapshot(form: Cpp) -> editor_triggers::Snapshot {
    editor_triggers::Snapshot::read(&mut LiveEditorTriggersHost(form))
}

#[cfg(not(test))]
fn dispatch_editor_triggers_action(form: Cpp, action: editor_triggers::Action) {
    match action {
        editor_triggers::Action::ScenarioEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        editor_triggers::Action::ScenarioControlEvent { control, event } => {
            let entity = direct::control(form, control);
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        editor_triggers::Action::SelectListLine { control, line, event } => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
            }
            if let Some(ev) = event {
                let mut host = crate::screens::menus_ffi::Form(form, ctl);
                crate::screens::scenario_editor_ffi::dispatch(&mut host, ev);
            }
        }
        editor_triggers::Action::TriggerControl(control) => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                let mut f = [0.0f32; 4];
                direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
            }
        }
        editor_triggers::Action::SetEditText { control, text, commit_event } => {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.set_edit_text(control, text.as_bytes());
            if let Some(ev) = commit_event {
                let ctl = direct::control(form, control);
                let mut ev_host = crate::screens::menus_ffi::Form(form, ctl);
                crate::screens::scenario_editor_ffi::dispatch(&mut ev_host, ev);
            }
        }
    }
}

#[cfg(not(test))]
fn read_lan_lobby_snapshot() -> lan_lobby::Snapshot {
    lan_lobby::Snapshot::read(&mut LiveLanLobbyHost)
}

#[cfg(not(test))]
fn dispatch_lan_lobby_action(action: lan_lobby::Action) {
    match action {
        lan_lobby::Action::SetPlayerName(name) => ee_won_lobby::gameprv::lan_set_player_name(&name),
        lan_lobby::Action::RefreshGames => ee_won_lobby::gameprv::lan_refresh_games(),
        lan_lobby::Action::HostGame { .. } => ee_won_lobby::gameprv::lan_host_game(),
        lan_lobby::Action::SetReady(_) | lan_lobby::Action::LaunchGame => {
            ee_won_lobby::gameprv::lan_toggle_ready_or_start()
        }
        lan_lobby::Action::LeaveGame => ee_won_lobby::gameprv::lan_leave_game(),
        lan_lobby::Action::ExitLobby => ee_won_lobby::gameprv::lan_exit_lobby(),
        lan_lobby::Action::JoinGame { .. }
        | lan_lobby::Action::SendChat(_)
        | lan_lobby::Action::KickPlayer(_)
        | lan_lobby::Action::SetPlayerTeam { .. }
        | lan_lobby::Action::SetPlayerCiv { .. }
        | lan_lobby::Action::SetPlayerColor { .. } => {}
    }
}

#[cfg(not(test))]
struct LiveWonInternetHost;

#[cfg(not(test))]
impl won_internet::WonInternetHost for LiveWonInternetHost {
    fn connection_status(&mut self) -> won_internet::ConnectionStatus {
        if ee_won_lobby::gameprv::ee_won_lobby_game_screen_type() == 2 {
            won_internet::ConnectionStatus::Authenticated
        } else if ee_won_lobby::gameprv::ee_won_lobby_on_login_screen() {
            won_internet::ConnectionStatus::Connected
        } else {
            won_internet::ConnectionStatus::Disconnected
        }
    }

    fn motd(&mut self) -> String {
        String::from("Welcome to Empire Earth Online (WON.net).")
    }

    fn server_news(&mut self) -> String {
        String::from("All regions online.")
    }

    fn username(&mut self) -> String {
        ee_won_lobby::gameprv::lan_player_name()
    }

    fn is_logged_in(&mut self) -> bool {
        ee_won_lobby::gameprv::ee_won_lobby_game_screen_type() == 2
    }

    fn is_moderator(&mut self) -> bool {
        false
    }

    fn tou_text(&mut self) -> String {
        won_internet::DEFAULT_TOU_TEXT.to_owned()
    }

    fn credits_text(&mut self) -> String {
        won_internet::DEFAULT_CREDITS_TEXT.to_owned()
    }

    fn rooms(&mut self) -> Vec<won_internet::WonRoomRow> {
        Vec::new()
    }

    fn games(&mut self) -> Vec<won_internet::WonGameRow> {
        Vec::new()
    }

    fn players(&mut self) -> Vec<won_internet::WonPlayerRow> {
        Vec::new()
    }

    fn bad_users(&mut self) -> Vec<won_internet::BadUserEntry> {
        Vec::new()
    }

    fn chat_log(&mut self) -> Vec<won_internet::WonChatEntry> {
        Vec::new()
    }
}

#[cfg(not(test))]
struct LiveWonDialogsHost;

#[cfg(not(test))]
impl won_dialogs::WonDialogsHost for LiveWonDialogsHost {
    fn active_dialog(&mut self) -> Option<won_dialogs::WonDialog> {
        None
    }
}

#[cfg(not(test))]
fn read_won_internet_snapshot() -> won_internet::Snapshot {
    won_internet::Snapshot::read(&mut LiveWonInternetHost)
}

#[cfg(not(test))]
fn dispatch_won_internet_action(action: won_internet::Action) {
    match action {
        won_internet::Action::BackToMainMenu => ee_won_lobby::gameprv::lan_exit_lobby(),
        won_internet::Action::RefreshGames => ee_won_lobby::gameprv::lan_refresh_games(),
        won_internet::Action::HostGame => ee_won_lobby::gameprv::lan_host_game(),
        won_internet::Action::SelectRootTab(_)
        | won_internet::Action::OpenOptions
        | won_internet::Action::Login { .. }
        | won_internet::Action::CreateAccount { .. }
        | won_internet::Action::AcceptTou
        | won_internet::Action::DeclineTou
        | won_internet::Action::JoinRoom { .. }
        | won_internet::Action::CreateRoom { .. }
        | won_internet::Action::JoinGame { .. }
        | won_internet::Action::SendRoomChat(_)
        | won_internet::Action::SendWhisper { .. }
        | won_internet::Action::AddFriend(_)
        | won_internet::Action::ToggleIgnore { .. }
        | won_internet::Action::AdminAction { .. }
        | won_internet::Action::RemoveBadUser(_)
        | won_internet::Action::Logout => {}
    }
}

#[cfg(not(test))]
fn read_won_dialogs_snapshot() -> Option<won_dialogs::Snapshot> {
    won_dialogs::Snapshot::read(&mut LiveWonDialogsHost)
}

#[cfg(not(test))]
fn dispatch_won_dialogs_action(action: won_dialogs::Action) {
    match action {
        won_dialogs::Action::SetLanName(name) => ee_won_lobby::gameprv::lan_set_player_name(&name),
        won_dialogs::Action::LeaveGame => ee_won_lobby::gameprv::lan_leave_game(),
        won_dialogs::Action::DirectConnect { .. }
        | won_dialogs::Action::DirectConnectSaveHistory(_)
        | won_dialogs::Action::SetLanPort(_)
        | won_dialogs::Action::SubmitPassword(_)
        | won_dialogs::Action::AddFriend(_)
        | won_dialogs::Action::SelectNetworkAdapter(_)
        | won_dialogs::Action::SaveLobbyOptions(_)
        | won_dialogs::Action::AbortLaunch
        | won_dialogs::Action::LoadSavedGame { .. }
        | won_dialogs::Action::DeleteSavedGame { .. }
        | won_dialogs::Action::CancelStatus
        | won_dialogs::Action::ConfirmAccepted
        | won_dialogs::Action::RetryLobby
        | won_dialogs::Action::DismissDialog => {}
    }
}

#[cfg(not(test))]
struct LiveWonStagingHost;

#[cfg(not(test))]
impl won_staging::WonStagingHost for LiveWonStagingHost {
    fn local_player_id(&mut self) -> u16 {
        1
    }

    fn local_player_name(&mut self) -> String {
        ee_won_lobby::gameprv::lan_player_name()
    }

    fn is_host(&mut self) -> bool {
        ee_won_lobby::gameprv::lan_is_captain()
    }

    fn slots(&mut self) -> Vec<won_staging::PlayerSlot> {
        let mut slots: Vec<won_staging::PlayerSlot> =
            (0..won_staging::MAX_PLAYER_SLOTS as u8).map(won_staging::PlayerSlot::open).collect();
        let is_host = ee_won_lobby::gameprv::lan_is_captain();
        let name = ee_won_lobby::gameprv::lan_player_name();
        slots[0].kind = won_staging::SlotKind::Human {
            player_id: 1,
            name: if name.is_empty() { String::from("Player") } else { name },
            ping_ms: 0,
            is_host,
            is_local: true,
        };
        slots[0].ready = is_host || ee_won_lobby::gameprv::lan_is_ready();
        slots
    }

    fn observers(&mut self) -> Vec<won_staging::ObserverSlot> {
        (0..won_staging::MAX_OBSERVER_SLOTS as u8).map(won_staging::ObserverSlot::open).collect()
    }

    fn settings(&mut self) -> won_staging::GameSettings {
        won_staging::GameSettings::default()
    }

    fn file_transfer(&mut self) -> Option<won_staging::FileTransferState> {
        None
    }

    fn chat_log(&mut self) -> Vec<won_staging::ChatEntry> {
        Vec::new()
    }

    fn status_banner(&mut self) -> String {
        if ee_won_lobby::gameprv::lan_is_captain() {
            String::from("Hosting Game")
        } else {
            String::from("In Staging Room")
        }
    }
}

#[cfg(not(test))]
fn read_won_staging_snapshot() -> won_staging::Snapshot {
    won_staging::Snapshot::read(&mut LiveWonStagingHost)
}

#[cfg(not(test))]
fn dispatch_won_staging_action(action: won_staging::Action) {
    match action {
        won_staging::Action::SetReady(_) | won_staging::Action::LaunchGame => {
            ee_won_lobby::gameprv::lan_toggle_ready_or_start()
        }
        won_staging::Action::LeaveGame => ee_won_lobby::gameprv::lan_leave_game(),
        won_staging::Action::SetSlotKind { .. }
        | won_staging::Action::SetSlotCiv { .. }
        | won_staging::Action::SetSlotTeam { .. }
        | won_staging::Action::SetSlotColor { .. }
        | won_staging::Action::KickPlayer { .. }
        | won_staging::Action::SetObserverKind { .. }
        | won_staging::Action::SetGameMode(_)
        | won_staging::Action::BrowseGameFile(_)
        | won_staging::Action::SetMapType(_)
        | won_staging::Action::SetMapSize(_)
        | won_staging::Action::SetEpochRange { .. }
        | won_staging::Action::SetResources(_)
        | won_staging::Action::SetPopLimit(_)
        | won_staging::Action::SetGameSpeed(_)
        | won_staging::Action::SetVictory(_)
        | won_staging::Action::SetDifficulty(_)
        | won_staging::Action::SetFlag { .. }
        | won_staging::Action::SendChat(_)
        | won_staging::Action::StartCountdown(_)
        | won_staging::Action::CancelCountdown => {}
    }
}

/// The UI thread: a window event for the screen; true when the screen took it (the game does not see it).
pub fn offer(event_type: u32, button: u32, wheel: f32) -> bool {
    let active = ACTIVE.load(Ordering::SeqCst);
    if active == 0 {
        return false;
    }
    let Some(event) = ee_iced::events::mouse_event(event_type, button, wheel) else { return false };
    if active == FORM_MAIN_GAME || active == FORM_SCENARIO_EDITOR || active == FORM_EDITOR_TRIGGERS {
        let pointer = crate::gamecpp::msg_direct::mouse_position();
        let point = Point::new(pointer.x, pointer.y);
        return mailbox(|m| {
            let over_hud = hud::is_point_in_rects(point, &m.hud_hit_rects);
            match event {
                Event::Mouse(iced_core::mouse::Event::ButtonPressed(_)) => {
                    if over_hud {
                        m.hud_mouse_captured = true;
                        m.events.push((event, None));
                        true
                    } else {
                        false
                    }
                }
                Event::Mouse(iced_core::mouse::Event::ButtonReleased(_)) => {
                    if m.hud_mouse_captured || over_hud {
                        m.hud_mouse_captured = false;
                        m.events.push((event, None));
                        true
                    } else {
                        false
                    }
                }
                _ => {
                    if over_hud {
                        m.events.push((event, None));
                        true
                    } else {
                        false
                    }
                }
            }
        });
    }
    mailbox(|m| m.events.push((event, None)));
    true
}

/// A line to the debugger (`!`: past the debug filters).
fn debug_out(text: &str) {
    ee_base::error::debug_out_str(&format!("!{text}"));
}

/// The graphics thread, after the game's frame and before its pointer: the active screen drawn into the frame.
pub fn draw_frame() {
    let Some(active_id) = ScreenId::from_form(ACTIVE.load(Ordering::SeqCst)) else { return };
    let pointer = crate::gamecpp::msg_direct::mouse_position();
    let (
        events,
        opened,
        updated_rmap,
        updated_fp,
        updated_civ,
        updated_hud,
        updated_save,
        updated_dip,
        updated_se,
        updated_cc,
        updated_cs,
        updated_civ_choice,
        updated_splash,
        updated_editor_sub,
        updated_camp_ed,
        updated_editor_triggers,
        updated_lan_lobby,
        updated_won_internet,
        updated_won_dialogs,
        updated_won_staging,
    ) = mailbox(|m| {
        (
            std::mem::take(&mut m.events),
            m.opened.take(),
            m.updated_random_map.take(),
            m.updated_file_picker.take(),
            m.updated_civ_builder.take(),
            m.updated_hud.take(),
            m.updated_save_game.take(),
            m.updated_diplomacy.take(),
            m.updated_scenario_editor.take(),
            m.updated_custom_campaign.take(),
            m.updated_campaign_scenario.take(),
            m.updated_civ_choice.take(),
            m.updated_splash.take(),
            m.updated_editor_subscreens.take(),
            m.updated_campaign_editor.take(),
            m.updated_editor_triggers.take(),
            m.updated_lan_lobby.take(),
            m.updated_won_internet.take(),
            m.updated_won_dialogs.take(),
            m.updated_won_staging.take(),
        )
    });
    RUNTIME.with_borrow_mut(|slot| {
        let rt = slot.get_or_insert_with(Runtime::new);
        if let Some(texts) = opened {
            if let Err((id, problem)) = rt.open(texts) {
                debug_out(&format!(
                    "iced: the {}'s pictures did not load ({problem}); the toolkit draws it\n",
                    id.name()
                ));
                id.mark_failed();
                return;
            }
        }
        if let Some(snap) = updated_rmap {
            if let Some(Screen::RandomMap(r)) = rt.active.as_mut() {
                r.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_fp {
            if let Some(Screen::FilePicker(f)) = rt.active.as_mut() {
                f.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_civ {
            if let Some(Screen::CivBuilder(c)) = rt.active.as_mut() {
                c.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_hud {
            if let Some(Screen::Hud(h)) = rt.active.as_mut() {
                h.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_save {
            if let Some(Screen::SaveGame(s)) = rt.active.as_mut() {
                s.refresh_list(snap);
            }
        }
        if let Some(snap) = updated_dip {
            if let Some(Screen::Diplomacy(d)) = rt.active.as_mut() {
                d.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_se {
            if let Some(Screen::ScenarioEditor(se)) = rt.active.as_mut() {
                se.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_cc {
            if let Some(Screen::CustomCampaign(c)) = rt.active.as_mut() {
                c.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_cs {
            if let Some(Screen::CampaignScenario(c)) = rt.active.as_mut() {
                c.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_civ_choice {
            if let Some(Screen::CivChoice(c)) = rt.active.as_mut() {
                c.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_splash {
            if let Some(Screen::Splash(s)) = rt.active.as_mut() {
                s.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_editor_sub {
            if let Some(Screen::EditorSubscreens(e)) = rt.active.as_mut() {
                e.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_camp_ed {
            if let Some(Screen::CampaignEditor(c)) = rt.active.as_mut() {
                c.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_editor_triggers {
            if let Some(Screen::EditorTriggers(et)) = rt.active.as_mut() {
                et.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_lan_lobby {
            if let Some(Screen::LanLobby(l)) = rt.active.as_mut() {
                l.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_won_internet {
            if let Some(Screen::WonInternet(w)) = rt.active.as_mut() {
                w.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_won_dialogs {
            if let Some(Screen::WonDialogs(w)) = rt.active.as_mut() {
                w.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_won_staging {
            if let Some(Screen::WonStaging(w)) = rt.active.as_mut() {
                w.refresh_snapshot(*snap);
            }
        }
        let Some(screen) = rt.active.as_mut().filter(|s| s.id() == active_id) else { return };
        for (event, at) in events {
            match at {
                Some(point) => rt.overlay.push_at([event], point),
                None => rt.overlay.push(event),
            }
        }
        let mut messages = Vec::new();
        let mut logical_size = Size::ZERO;
        crate::rts::frame::overlay(&mut |t| {
            let target = ee_iced::Target {
                adapter: t.adapter,
                device: t.device,
                queue: t.queue,
                view: t.view,
                format: t.format,
                physical: t.physical,
                logical: t.logical,
            };
            logical_size = Size::new(t.logical.0 as f32, t.logical.1 as f32);
            messages = rt.overlay.frame(&target, Point::new(pointer.x, pointer.y), |size| screen.view(size));
        });
        let sent: Vec<ScreenAction> = messages.into_iter().flat_map(|m| screen.update(m)).collect();
        let probed = rt.overlay.probed().to_vec();
        let hud_hit_rects = match screen {
            Screen::Hud(h) => h.hit_rects(logical_size),
            Screen::ScenarioEditor(se) => se.hit_rects(logical_size),
            Screen::EditorTriggers(et) => et.hit_rects(logical_size),
            _ => Vec::new(),
        };
        mailbox(|m| {
            m.outbox.extend(sent);
            m.probed = probed;
            m.hud_hit_rects = hud_hit_rects;
        });
    });
}

/// The fixture's `ui-state.txt` lines for the screen: `iced <n> <key> <x> <y> <width> <height>` (the game's pixels).
pub fn fixture_lines() -> String {
    if ACTIVE.load(Ordering::SeqCst) == 0 {
        return String::new();
    }
    mailbox(|m| {
        m.probed
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let b = p.bounds;
                format!("iced {n} {} {} {} {} {}\n", p.key, b.x.round(), b.y.round(), b.width.round(), b.height.round())
            })
            .collect()
    })
}

/// The fixture's `iclick <form> <n>`: a left click at the centre of the screen's probed widget `n`.
pub fn fixture_click(form: u32, n: usize) -> bool {
    if form == 0 || ACTIVE.load(Ordering::SeqCst) != form {
        return false;
    }
    mailbox(|m| {
        let Some(centre) = m.probed.get(n).map(|p| p.bounds.center()) else { return false };
        m.events.extend(ee_iced::events::click_at(centre).into_iter().map(|e| (e, Some(centre))));
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_ids_round_trip_with_form_ids() {
        assert_eq!(ScreenId::from_form(FORM_MAIN_MENU), Some(ScreenId::MainMenu));
        assert_eq!(ScreenId::from_form(FORM_SINGLE_PLAYER), Some(ScreenId::SinglePlayer));
        assert_eq!(ScreenId::from_form(FORM_SETTINGS), Some(ScreenId::Settings));
        assert_eq!(ScreenId::from_form(FORM_RANDOM_MAP), Some(ScreenId::RandomMap));
        assert_eq!(ScreenId::from_form(FORM_CAMPAIGN), Some(ScreenId::Campaign));
        assert_eq!(ScreenId::from_form(FORM_SP_LOAD), Some(ScreenId::LoadSave));
        assert_eq!(ScreenId::from_form(FORM_SCENARIO_LOAD), Some(ScreenId::ScenarioPicker));
        assert_eq!(ScreenId::from_form(FORM_PAUSE_MENU), Some(ScreenId::PauseMenu));
        assert_eq!(ScreenId::from_form(FORM_CHAT_LOG), Some(ScreenId::ChatLog));
        assert_eq!(ScreenId::from_form(FORM_POST_GAME), Some(ScreenId::PostGame));
        assert_eq!(ScreenId::from_form(FORM_CIV_BUILDER), Some(ScreenId::CivBuilder));
        assert_eq!(ScreenId::from_form(FORM_CIV_NAME), Some(ScreenId::CivName));
        assert_eq!(ScreenId::from_form(FORM_CIV_SAVE), Some(ScreenId::CivSave));
        assert_eq!(ScreenId::from_form(FORM_CIV_LOAD), Some(ScreenId::CivLoad));
        assert_eq!(ScreenId::from_form(FORM_MAIN_GAME), Some(ScreenId::Hud));
        assert_eq!(ScreenId::from_form(FORM_SAVE_GAME), Some(ScreenId::SaveGame));
        assert_eq!(ScreenId::from_form(FORM_GAME_TOOLS), Some(ScreenId::GameTools));
        assert_eq!(ScreenId::from_form(FORM_SCENARIO_INTRO), Some(ScreenId::ScenarioIntro));
        assert_eq!(ScreenId::from_form(FORM_DIPLOMACY), Some(ScreenId::Diplomacy));
        assert_eq!(ScreenId::from_form(FORM_SCENARIO_EDITOR), Some(ScreenId::ScenarioEditor));
        assert_eq!(ScreenId::from_form(FORM_CUSTOM_CAMPAIGN), Some(ScreenId::CustomCampaign));
        assert_eq!(ScreenId::from_form(FORM_CAMPAIGN_SCENARIO), Some(ScreenId::CampaignScenario));
        assert_eq!(ScreenId::from_form(FORM_CIV_CHOICE), Some(ScreenId::CivChoice));
        assert_eq!(ScreenId::from_form(FORM_CHAT_INPUT), Some(ScreenId::ChatInput));
        assert_eq!(ScreenId::from_form(FORM_SPLASH), Some(ScreenId::Splash));
        assert_eq!(ScreenId::from_form(FORM_EDITOR_SUBSCREENS), Some(ScreenId::EditorSubscreens));
        assert_eq!(ScreenId::from_form(FORM_CAMPAIGN_EDITOR), Some(ScreenId::CampaignEditor));
        assert_eq!(ScreenId::from_form(FORM_EDITOR_TRIGGERS), Some(ScreenId::EditorTriggers));
        assert_eq!(ScreenId::from_form(FORM_LAN_LOBBY), Some(ScreenId::LanLobby));
        assert_eq!(ScreenId::from_form(FORM_WON_INTERNET), Some(ScreenId::WonInternet));
        assert_eq!(ScreenId::from_form(FORM_WON_DIALOGS), Some(ScreenId::WonDialogs));
        assert_eq!(ScreenId::from_form(FORM_WON_STAGING), Some(ScreenId::WonStaging));
        assert_eq!(ScreenId::from_form(0), None);
        assert_eq!(ScreenId::from_form(999), None);
        assert_eq!(ScreenId::MainMenu.form_id(), FORM_MAIN_MENU);
        assert_eq!(ScreenId::SinglePlayer.form_id(), FORM_SINGLE_PLAYER);
        assert_eq!(ScreenId::Settings.form_id(), FORM_SETTINGS);
        assert_eq!(ScreenId::RandomMap.form_id(), FORM_RANDOM_MAP);
        assert_eq!(ScreenId::Campaign.form_id(), FORM_CAMPAIGN);
        assert_eq!(ScreenId::LoadSave.form_id(), FORM_SP_LOAD);
        assert_eq!(ScreenId::ScenarioPicker.form_id(), FORM_SCENARIO_LOAD);
        assert_eq!(ScreenId::PauseMenu.form_id(), FORM_PAUSE_MENU);
        assert_eq!(ScreenId::ChatLog.form_id(), FORM_CHAT_LOG);
        assert_eq!(ScreenId::PostGame.form_id(), FORM_POST_GAME);
        assert_eq!(ScreenId::CivBuilder.form_id(), FORM_CIV_BUILDER);
        assert_eq!(ScreenId::CivName.form_id(), FORM_CIV_NAME);
        assert_eq!(ScreenId::CivSave.form_id(), FORM_CIV_SAVE);
        assert_eq!(ScreenId::CivLoad.form_id(), FORM_CIV_LOAD);
        assert_eq!(ScreenId::Hud.form_id(), FORM_MAIN_GAME);
        assert_eq!(ScreenId::SaveGame.form_id(), FORM_SAVE_GAME);
        assert_eq!(ScreenId::GameTools.form_id(), FORM_GAME_TOOLS);
        assert_eq!(ScreenId::ScenarioIntro.form_id(), FORM_SCENARIO_INTRO);
        assert_eq!(ScreenId::Diplomacy.form_id(), FORM_DIPLOMACY);
        assert_eq!(ScreenId::ScenarioEditor.form_id(), FORM_SCENARIO_EDITOR);
        assert_eq!(ScreenId::CustomCampaign.form_id(), FORM_CUSTOM_CAMPAIGN);
        assert_eq!(ScreenId::CampaignScenario.form_id(), FORM_CAMPAIGN_SCENARIO);
        assert_eq!(ScreenId::CivChoice.form_id(), FORM_CIV_CHOICE);
        assert_eq!(ScreenId::ChatInput.form_id(), FORM_CHAT_INPUT);
        assert_eq!(ScreenId::Splash.form_id(), FORM_SPLASH);
        assert_eq!(ScreenId::EditorSubscreens.form_id(), FORM_EDITOR_SUBSCREENS);
        assert_eq!(ScreenId::CampaignEditor.form_id(), FORM_CAMPAIGN_EDITOR);
    }

    #[test]
    fn screen_action_click_sound_classification() {
        assert!(ScreenAction::Event(1).plays_click_sound());
        assert!(ScreenAction::Settings(settings::Action::Event(1)).plays_click_sound());
        assert!(ScreenAction::PauseMenuEvent(1).plays_click_sound());
        assert!(ScreenAction::SaveLoadEvent(1).plays_click_sound());
        assert!(!ScreenAction::SetEditText { control: 1, text: "hi".into() }.plays_click_sound());
        assert!(!ScreenAction::Settings(settings::Action::SetRange { control: 1, value: 50 }).plays_click_sound());
        assert!(!ScreenAction::ListSelect { form: 1, control: 1, line: 0 }.plays_click_sound());
        assert!(!ScreenAction::PlaySound(theme::BUTTON_DOWN_SOUND).plays_click_sound());
        assert_eq!(ScreenId::EditorTriggers.form_id(), FORM_EDITOR_TRIGGERS);
        assert_eq!(ScreenId::LanLobby.form_id(), FORM_LAN_LOBBY);
        assert_eq!(ScreenId::WonInternet.form_id(), FORM_WON_INTERNET);
        assert!(ScreenAction::WonInternet(won_internet::Action::RefreshGames).plays_click_sound());
        assert_eq!(ScreenId::WonDialogs.form_id(), FORM_WON_DIALOGS);
        assert!(ScreenAction::WonDialogs(won_dialogs::Action::DismissDialog).plays_click_sound());
        assert_eq!(ScreenId::WonStaging.form_id(), FORM_WON_STAGING);
        assert!(ScreenAction::WonStaging(won_staging::Action::LaunchGame).plays_click_sound());
        assert!(!ScreenAction::WonStaging(won_staging::Action::SendChat("hi".into())).plays_click_sound());
    }
}
