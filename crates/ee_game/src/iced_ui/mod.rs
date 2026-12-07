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
pub mod chat_log;
pub mod civ_builder;
pub mod diplomacy;
pub mod file_picker;
pub mod game_tools;
pub mod hud;
pub mod main_menu;
pub mod pause_menu;
pub mod post_game;
pub mod random_map;
pub mod save_game;
pub mod scenario_intro;
pub mod settings;
pub mod single_player;
pub mod theme;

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
}

#[cfg(not(test))]
const ALL_SCREENS: [ScreenId; 19] = [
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
}

/// Actions sent from the graphics thread back to the UI thread.
#[cfg_attr(test, allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum ScreenAction {
    Event(u32),
    SetEditText { control: u32, text: String },
    Settings(settings::Action),
    LobbyEvent { control: u32, event: u32 },
    LobbyCombo { control: u32, selection: u32, event: u32 },
    LobbyCheckbox { control: u32, checked: bool, event: u32 },
    SaveLoadEvent(u32),
    ListSelect { form: u32, control: u32, line: u32 },
    PauseMenuEvent(u32),
    ChatEvent(u32),
    PostGameEvent(u32),
    CivBuilder(civ_builder::Action),
    Hud(hud::Action),
    ScenarioIntroEvent(u32),
    Diplomacy(diplomacy::Action),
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
            active: None,
        }
    }

    fn ensure_fonts(&mut self) {
        if !self.fonts_loaded {
            for face in ee_base::plat_ui::font::builtin_sans() {
                ee_iced::load_font(face);
            }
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
        ee_ui::iced_forms::set(screen.form_id(), screen.is_enabled());
    }
    let (form, id) = top_form();
    let active_screen = ScreenId::from_form(id).filter(|s| s.is_enabled());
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
    }
    let actions = mailbox(|m| std::mem::take(&mut m.outbox));
    let manager = ui_manager();
    for action in actions {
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

/// The UI thread: a window event for the screen; true when the screen took it (the game does not see it).
pub fn offer(event_type: u32, button: u32, wheel: f32) -> bool {
    let active = ACTIVE.load(Ordering::SeqCst);
    if active == 0 {
        return false;
    }
    let Some(event) = ee_iced::events::mouse_event(event_type, button, wheel) else { return false };
    if active == FORM_MAIN_GAME {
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
    let (events, opened, updated_rmap, updated_fp, updated_civ, updated_hud, updated_save, updated_dip) =
        mailbox(|m| {
            (
                std::mem::take(&mut m.events),
                m.opened.take(),
                m.updated_random_map.take(),
                m.updated_file_picker.take(),
                m.updated_civ_builder.take(),
                m.updated_hud.take(),
                m.updated_save_game.take(),
                m.updated_diplomacy.take(),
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
        let Some(screen) = rt.active.as_mut().filter(|s| s.id() == active_id) else { return };
        for (event, at) in events {
            match at {
                Some(point) => rt.overlay.push_at([event], point),
                None => rt.overlay.push(event),
            }
        }
        let mut messages = Vec::new();
        let mut logical_size = Size::ZERO;
        ee_render::gx::ffi::draw_overlay(&mut |t| {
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
    }
}
