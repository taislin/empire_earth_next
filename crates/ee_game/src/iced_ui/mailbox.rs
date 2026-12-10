//! Thread-safe mailbox and message/action enums shared between the UI thread and graphics thread.

use std::sync::Mutex;

use ee_iced::Probed;
use iced_core::{Event, Point, Rectangle};

use super::{
    campaign, campaign_editor, campaign_scenario, chat_input, chat_log, civ_builder, civ_choice, custom_campaign,
    diplomacy, editor_subscreens, editor_triggers, file_picker, game_tools, hud, lan_lobby, main_menu, modal_dialog,
    pause_menu, post_game, random_map, save_game, scenario_editor, scenario_intro, settings, single_player, splash,
    theme, won_dialogs, won_internet, won_staging, ScreenId, ScreenSet,
};

#[cfg_attr(test, allow(dead_code))]
pub(super) enum OpenedTexts {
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
    ModalDialog(modal_dialog::Snapshot),
}

impl OpenedTexts {
    /// The layer the texts open (see [`ScreenId::layer`]).
    pub(super) fn layer(&self) -> ScreenId {
        match self {
            OpenedTexts::MainMenu(_) => ScreenId::MainMenu,
            OpenedTexts::SinglePlayer(_) => ScreenId::SinglePlayer,
            OpenedTexts::Settings(_) => ScreenId::Settings,
            OpenedTexts::RandomMap(_) => ScreenId::RandomMap,
            OpenedTexts::Campaign(_) => ScreenId::Campaign,
            OpenedTexts::FilePicker(file_picker::FilePickerKind::LoadGame, _) => ScreenId::LoadSave,
            OpenedTexts::FilePicker(file_picker::FilePickerKind::InGameLoad, _) => ScreenId::InGameLoad,
            OpenedTexts::FilePicker(file_picker::FilePickerKind::Scenario, _) => ScreenId::ScenarioPicker,
            OpenedTexts::PauseMenu(_) => ScreenId::PauseMenu,
            OpenedTexts::ChatLog(_) => ScreenId::ChatLog,
            OpenedTexts::PostGame(_) => ScreenId::PostGame,
            OpenedTexts::CivBuilder(_) => ScreenId::CivBuilder,
            OpenedTexts::Hud(_) => ScreenId::Hud,
            OpenedTexts::SaveGame(_) => ScreenId::SaveGame,
            OpenedTexts::GameTools(_) => ScreenId::GameTools,
            OpenedTexts::ScenarioIntro(_) => ScreenId::ScenarioIntro,
            OpenedTexts::Diplomacy(_) => ScreenId::Diplomacy,
            OpenedTexts::ScenarioEditor(_) => ScreenId::ScenarioEditor,
            OpenedTexts::CustomCampaign(_) => ScreenId::CustomCampaign,
            OpenedTexts::CampaignScenario(_) => ScreenId::CampaignScenario,
            OpenedTexts::CivChoice(_) => ScreenId::CivChoice,
            OpenedTexts::ChatInput(_) => ScreenId::ChatInput,
            OpenedTexts::Splash(_) => ScreenId::Splash,
            OpenedTexts::EditorSubscreens(_) => ScreenId::EditorSubscreens,
            OpenedTexts::CampaignEditor(_) => ScreenId::CampaignEditor,
            OpenedTexts::EditorTriggers(_) => ScreenId::EditorTriggers,
            OpenedTexts::LanLobby(_) => ScreenId::LanLobby,
            OpenedTexts::WonInternet(_) => ScreenId::WonInternet,
            OpenedTexts::WonDialogs(_) => ScreenId::WonDialogs,
            OpenedTexts::WonStaging(_) => ScreenId::WonStaging,
            OpenedTexts::ModalDialog(_) => ScreenId::ModalDialog,
        }
    }
}

/// Unified message type for [`ee_iced::Overlay`] across all iced screens.
#[derive(Clone, Debug)]
pub(super) enum ScreenMessage {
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
    ModalDialog(modal_dialog::Message),
}

/// Actions sent from the graphics thread back to the UI thread.
#[cfg_attr(test, allow(dead_code))]
#[derive(Debug, PartialEq)]
pub(super) enum ScreenAction {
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
    TriggerFormControl(u32),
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
    ModalDialog(modal_dialog::Action),
    /// Plays an explicit UI sound effect on the UI thread (non-blocking for the graphics thread).
    #[allow(dead_code)]
    PlaySound(&'static str),
}

impl ScreenAction {
    /// Whether this dispatched action represents a UI button click that should play `mButtonDownSound`
    /// (`sounds\button3.wav`).
    pub(super) fn plays_click_sound(&self) -> bool {
        matches!(
            self,
            ScreenAction::Event(_)
                | ScreenAction::Hud(
                    hud::Action::MainGameEvent(_) | hud::Action::OptionsEvent(_) | hud::Action::TriggerControl { .. },
                )
                | ScreenAction::Settings(settings::Action::Event(_))
                | ScreenAction::LobbyEvent { .. }
                | ScreenAction::SaveLoadEvent(_)
                | ScreenAction::TriggerFormControl(_)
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
                        | won_staging::Action::LeaveGame
                        | won_staging::Action::SetReady(_)
                        | won_staging::Action::KickPlayer { .. }
                )
                | ScreenAction::ModalDialog(modal_dialog::Action::TriggerButton(_))
        )
    }
}

/// Live visual metadata recorded by `EEUIFMGStatusBox` for the iced HUD (stored on [`Mailbox`],
/// cleared on selection change and map unload).
#[derive(Default)]
pub(super) struct HudBoxVisuals {
    /// Form 11 control index (`30, 31, 50, 51`) -> unit-improvement icon index (`0..50`).
    pub(super) bar_icons: std::collections::BTreeMap<u32, usize>,
    /// Form 11 control index (`30, 31, 50, 51`) -> bar color code (`1` blue, `2` yellow, `3` green).
    pub(super) bar_colors: std::collections::BTreeMap<u32, u8>,
    /// Form 11 control index (`69..=77`) -> `(normal_icon_idx, pressed_icon_idx)`.
    pub(super) attr_icons: std::collections::BTreeMap<u32, (Option<usize>, Option<usize>)>,
}

/// Records a status bar icon index (`0..50`) from `EEUIFMGStatusBox` into the iced runtime mailbox.
pub(crate) fn record_hud_bar_icon(control_index: u32, icon_index: usize) {
    mailbox(|m| {
        m.hud_box_visuals.bar_icons.insert(control_index, icon_index);
    });
}

/// Records a status bar color code (`1` blue, `2` yellow, `3` green) from `EEUIFMGStatusBox`.
pub(crate) fn record_hud_bar_color(control_index: u32, color_code: u8) {
    mailbox(|m| {
        m.hud_box_visuals.bar_colors.insert(control_index, color_code);
    });
}

/// Records an attribute/upgrade button icon index (`69..=77`) from `EEUIFMGStatusBox`.
pub(crate) fn record_hud_attr_icon(control_index: u32, pressed: bool, icon_index: usize) {
    mailbox(|m| {
        let entry = m.hud_box_visuals.attr_icons.entry(control_index).or_insert((None, None));
        if pressed {
            entry.1 = Some(icon_index);
        } else {
            entry.0 = Some(icon_index);
        }
    });
}

/// Clears cached `EEUIFMGStatusBox` visual metadata across selections and maps.
pub(crate) fn clear_hud_box_visuals() {
    mailbox(|m| {
        m.hud_box_visuals = HudBoxVisuals::default();
    });
}

/// Stores the latest selected-units icon bar snapshot from `EEUICUnitIconBar`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn set_hud_icon_bar_snapshot(snapshot: hud::UnitIconBarSnapshot) {
    mailbox(|m| {
        m.hud_icon_bar = snapshot;
    });
}

/// Clears the selected-units icon bar snapshot when `EEUICUnitIconBar` is freed.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn clear_hud_icon_bar_snapshot() {
    mailbox(|m| {
        m.hud_icon_bar = hud::UnitIconBarSnapshot::default();
    });
}

/// What the threads hand each other.
#[derive(Default)]
pub(super) struct Mailbox {
    /// the iced screens up, bottom first (the UI thread's last pump): the top one gets the input
    pub(super) stack: Vec<ScreenId>,
    /// the toolkit form under the top screen (its id; 0 for none): the fixture's `iclick` names it, as its `click`
    /// does, also for a screen that is no toolkit form of its own (the editor's sub-dialogs over the editor's form)
    pub(super) top_form: u32,
    /// to the top screen: input events, each at the pointer (`None`) or at a point of its own (the fixture's clicks)
    pub(super) events: Vec<(Event, Option<Point>)>,
    /// to the screens: their texts, as each (re)opened (it starts over)
    pub(super) opened: Vec<OpenedTexts>,
    /// to the random map screen: live lobby state refreshes without resetting dropdowns
    pub(super) updated_random_map: Option<Box<random_map::Snapshot>>,
    /// last snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_random_map: Option<random_map::Snapshot>,
    /// to the file picker screen: live file-list refreshes after async fill or delete
    pub(super) updated_file_picker: Option<file_picker::Snapshot>,
    /// last file-picker snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_file_picker: Option<file_picker::Snapshot>,
    /// to the civ builder screen: live upgrade/dialog refreshes without resetting scroll
    pub(super) updated_civ_builder: Option<Box<civ_builder::Snapshot>>,
    /// last civ builder snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_civ_builder: Option<civ_builder::Snapshot>,
    /// from the civ builder screen: scrollbar offsets to sync back to toolkit list bars (`SetScrollValue`)
    pub(super) civ_scroll_outbox: Vec<civ_builder::ScrollSync>,
    /// to the HUD screen: live HUD refreshes (resources, selection, command card, clock)
    pub(super) updated_hud: Option<Box<hud::Snapshot>>,
    /// last HUD snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_hud: Option<hud::Snapshot>,
    /// logical rectangles occupied by visible HUD panels (for center-viewport pass-through hit testing)
    pub(super) hud_hit_rects: Vec<Rectangle>,
    /// whether a mouse press started over a HUD panel (so the matching release goes to iced, not the 3D world)
    pub(super) hud_mouse_captured: bool,
    /// to the save game dialog: live file-list refreshes after fill or delete
    pub(super) updated_save_game: Option<save_game::Snapshot>,
    /// last save game snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_save_game: Option<save_game::Snapshot>,
    /// to the diplomacy dialog: live resource/tribute refreshes after clicks or clear
    pub(super) updated_diplomacy: Option<Box<diplomacy::Snapshot>>,
    /// last diplomacy snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_diplomacy: Option<diplomacy::Snapshot>,
    /// to the scenario editor screen: live refreshes
    pub(super) updated_scenario_editor: Option<Box<scenario_editor::Snapshot>>,
    /// last scenario editor snapshot sent from the UI thread (for change detection)
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_scenario_editor: Option<scenario_editor::Snapshot>,
    /// to the custom campaign picker: live description refreshes after selection change
    pub(super) updated_custom_campaign: Option<custom_campaign::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_custom_campaign: Option<custom_campaign::Snapshot>,
    /// to the campaign scenario select screen: live description/list refreshes
    pub(super) updated_campaign_scenario: Option<Box<campaign_scenario::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_campaign_scenario: Option<campaign_scenario::Snapshot>,
    /// to the civ choice screen: live stats refreshes after async civ load
    pub(super) updated_civ_choice: Option<civ_choice::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_civ_choice: Option<civ_choice::Snapshot>,
    /// to the splash screen: live progress bar and multiplayer row updates
    pub(super) updated_splash: Option<splash::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_splash: Option<splash::Snapshot>,
    /// to the scenario editor sub-dialogs: live refreshes
    pub(super) updated_editor_subscreens: Option<Box<editor_subscreens::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_editor_subscreens: Option<editor_subscreens::Snapshot>,
    /// to the campaign editor screen: live refreshes
    pub(super) updated_campaign_editor: Option<Box<campaign_editor::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_campaign_editor: Option<campaign_editor::Snapshot>,
    /// to the scenario editor triggers sub-dialog: live refreshes
    pub(super) updated_editor_triggers: Option<Box<editor_triggers::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_editor_triggers: Option<editor_triggers::Snapshot>,
    /// to the LAN lobby screen: live games/players/chat refreshes
    pub(super) updated_lan_lobby: Option<Box<lan_lobby::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_lan_lobby: Option<lan_lobby::Snapshot>,
    /// to the WON Internet lobby screen: live rooms/games/players/chat refreshes
    pub(super) updated_won_internet: Option<Box<won_internet::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_won_internet: Option<won_internet::Snapshot>,
    /// to the WON dialogs overlay: live dialog refreshes
    pub(super) updated_won_dialogs: Option<Box<won_dialogs::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_won_dialogs: Option<won_dialogs::Snapshot>,
    /// to the multiplayer staging room: live slots/settings/transfer/chat refreshes
    pub(super) updated_won_staging: Option<Box<won_staging::Snapshot>>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_won_staging: Option<won_staging::Snapshot>,
    /// to the generic modal dialog: live refreshes
    pub(super) updated_modal_dialog: Option<modal_dialog::Snapshot>,
    #[cfg_attr(test, allow(dead_code))]
    pub(super) last_modal_dialog: Option<modal_dialog::Snapshot>,
    /// from the graphics thread: the screens whose pictures did not load (the toolkit draws them again)
    pub(super) failed: ScreenSet,
    /// from the screen: actions for the UI thread
    pub(super) outbox: Vec<ScreenAction>,
    /// from the screen: its probed widgets, as of its last frame
    pub(super) probed: Vec<Probed>,
    /// from the graphics thread: the screens its last frame drew, bottom first, and how many frames it drew (the
    /// fixture's `iced_drawn` line: a capture can wait for a frame that drew its screen)
    pub(super) drawn: Vec<ScreenId>,
    pub(super) drawn_frames: u64,
    /// from the top screen: a widget (a text input) held the keyboard focus after its last frame, so the keys are
    /// its, not the game's
    pub(super) text_focused: bool,
    /// logical bounds of focusable widgets (text inputs) on the top screen from the last frame, used to update
    /// `text_focused` synchronously on left mouse clicks before subsequent keystrokes arrive
    pub(super) focusable_bounds: Vec<Rectangle>,
    /// to the top screen: the platform's clipboard, read on the UI thread when a paste was pressed
    pub(super) clipboard_in: Option<String>,
    /// from the top screen: text it copied, for the UI thread to put on the platform's clipboard
    pub(super) clipboard_out: Option<String>,
    /// UI-thread sound sample cache (invalidated cleanly on manager lifecycle, never keyed by raw pointer).
    #[cfg_attr(test, allow(dead_code))]
    pub(super) sound_cache: theme::SoundCache,
    /// Cached form 11 database loaded from `Data/db/{dbuiback.csv, dbuicontrols.csv}` on first HUD poll.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) hud_db: Option<hud::Form11Db>,
    /// Live `EEUIFMGStatusBox` visual metadata (bar icons/colors, attribute icons), cleared on selection/map change.
    pub(super) hud_box_visuals: HudBoxVisuals,
    /// Live `EEUICUnitIconBar` snapshot.
    pub(super) hud_icon_bar: hud::UnitIconBarSnapshot,
}

impl Mailbox {
    /// A screen (re)opened with `texts`: its snapshot is the one later polls compare against, and no older refresh
    /// is pending for it.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) fn remember_opened(&mut self, texts: &OpenedTexts) {
        match texts {
            OpenedTexts::RandomMap(s) => {
                self.last_random_map = Some(random_map::Snapshot::clone(s));
                self.updated_random_map = None;
            }
            OpenedTexts::FilePicker(_, s) => {
                self.last_file_picker = Some(s.clone());
                self.updated_file_picker = None;
            }
            OpenedTexts::CivBuilder(s) => {
                self.last_civ_builder = Some(civ_builder::Snapshot::clone(s));
                self.updated_civ_builder = None;
            }
            OpenedTexts::Hud(s) => {
                self.last_hud = Some(hud::Snapshot::clone(s));
                self.updated_hud = None;
                self.hud_hit_rects.clear();
                self.hud_mouse_captured = false;
            }
            OpenedTexts::SaveGame(s) => {
                self.last_save_game = Some(s.clone());
                self.updated_save_game = None;
            }
            OpenedTexts::Diplomacy(s) => {
                self.last_diplomacy = Some(diplomacy::Snapshot::clone(s));
                self.updated_diplomacy = None;
            }
            OpenedTexts::ScenarioEditor(s) => {
                self.last_scenario_editor = Some(scenario_editor::Snapshot::clone(s));
                self.updated_scenario_editor = None;
            }
            OpenedTexts::CustomCampaign(s) => {
                self.last_custom_campaign = Some(s.clone());
                self.updated_custom_campaign = None;
            }
            OpenedTexts::CampaignScenario(s) => {
                self.last_campaign_scenario = Some(campaign_scenario::Snapshot::clone(s));
                self.updated_campaign_scenario = None;
            }
            OpenedTexts::CivChoice(s) => {
                self.last_civ_choice = Some(s.clone());
                self.updated_civ_choice = None;
            }
            OpenedTexts::Splash(s) => {
                self.last_splash = Some(s.clone());
                self.updated_splash = None;
            }
            OpenedTexts::EditorSubscreens(s) => {
                self.last_editor_subscreens = Some(editor_subscreens::Snapshot::clone(s));
                self.updated_editor_subscreens = None;
            }
            OpenedTexts::CampaignEditor(s) => {
                self.last_campaign_editor = Some(campaign_editor::Snapshot::clone(s));
                self.updated_campaign_editor = None;
            }
            OpenedTexts::EditorTriggers(s) => {
                self.last_editor_triggers = Some(editor_triggers::Snapshot::clone(s));
                self.updated_editor_triggers = None;
            }
            OpenedTexts::LanLobby(s) => {
                self.last_lan_lobby = Some(lan_lobby::Snapshot::clone(s));
                self.updated_lan_lobby = None;
            }
            OpenedTexts::WonInternet(s) => {
                self.last_won_internet = Some(won_internet::Snapshot::clone(s));
                self.updated_won_internet = None;
            }
            OpenedTexts::WonDialogs(s) => {
                self.last_won_dialogs = Some(won_dialogs::Snapshot::clone(s));
                self.updated_won_dialogs = None;
            }
            OpenedTexts::WonStaging(s) => {
                self.last_won_staging = Some(won_staging::Snapshot::clone(s));
                self.updated_won_staging = None;
            }
            OpenedTexts::ModalDialog(s) => {
                self.last_modal_dialog = Some(s.clone());
                self.updated_modal_dialog = None;
            }
            OpenedTexts::MainMenu(_)
            | OpenedTexts::SinglePlayer(_)
            | OpenedTexts::Settings(_)
            | OpenedTexts::Campaign(_)
            | OpenedTexts::PauseMenu(_)
            | OpenedTexts::ChatLog(_)
            | OpenedTexts::PostGame(_)
            | OpenedTexts::GameTools(_)
            | OpenedTexts::ScenarioIntro(_)
            | OpenedTexts::ChatInput(_) => {}
        }
    }
}

static MAILBOX: Mutex<Option<Mailbox>> = Mutex::new(None);

pub(super) fn mailbox<R>(f: impl FnOnce(&mut Mailbox) -> R) -> R {
    let mut guard = MAILBOX.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Mailbox::default))
}
