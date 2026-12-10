//! Graphics-thread iced screen instances, runtime, and per-frame rendering (`draw_frame`).

use std::cell::RefCell;
use std::rc::Rc;

use ee_iced::Element;
use iced_core::{Event, Point, Size};

use super::mailbox::{mailbox, OpenedTexts, ScreenAction, ScreenMessage};
use super::ui_db::UiDb;
use super::{
    campaign, campaign_editor, campaign_scenario, chat_input, chat_log, civ_builder, civ_choice, custom_campaign,
    debug_out, diplomacy, editor_subscreens, editor_triggers, file_picker, game_tools, hud, lan_lobby, main_menu,
    modal_dialog, pause_menu, post_game, random_map, save_game, scenario_editor, scenario_intro, settings,
    single_player, splash, theme, won_dialogs, won_internet, won_staging, ScreenId,
};

/// The active iced screen instance on the graphics thread.
pub(super) enum Screen {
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
    ModalDialog(Box<modal_dialog::ModalDialogScreen>),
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
                file_picker::FilePickerKind::InGameLoad => ScreenId::InGameLoad,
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
            Screen::ModalDialog(_) => ScreenId::ModalDialog,
        }
    }

    /// The pictures the overlay uploads before the screen's first frame (see `ee_iced::overlay`).
    fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        match self {
            Screen::MainMenu(s) => s.preload_images(),
            Screen::SinglePlayer(s) => s.preload_images(),
            Screen::Settings(s) => s.preload_images(),
            Screen::RandomMap(s) => s.preload_images(),
            Screen::Campaign(s) => s.preload_images(),
            Screen::FilePicker(s) => s.preload_images(),
            Screen::PostGame(s) => s.preload_images(),
            Screen::CivBuilder(s) => s.preload_images(),
            Screen::SaveGame(s) => s.preload_images(),
            Screen::GameTools(s) => s.preload_images(),
            Screen::ScenarioIntro(s) => s.preload_images(),
            Screen::CampaignScenario(s) => s.preload_images(),
            Screen::Splash(s) => s.preload_images(),
            Screen::LanLobby(s) => s.preload_images(),
            Screen::WonInternet(s) => s.preload_images(),
            Screen::WonStaging(s) => s.preload_images(),
            Screen::PauseMenu(s) => s.preload_images(),
            // no full-screen picture (dialogs, the HUD, the editors), or screens whose large pictures are
            // preloaded via `Runtime::preload_images_for` from cached shared assets (editors, WON dialogs)
            Screen::ChatLog(_)
            | Screen::Hud(_)
            | Screen::Diplomacy(_)
            | Screen::ScenarioEditor(_)
            | Screen::CustomCampaign(_)
            | Screen::CivChoice(_)
            | Screen::ChatInput(_)
            | Screen::EditorSubscreens(_)
            | Screen::CampaignEditor(_)
            | Screen::EditorTriggers(_)
            | Screen::WonDialogs(_)
            | Screen::ModalDialog(_) => Vec::new(),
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
            Screen::ModalDialog(m) => m.view::<ee_iced::Renderer>(size).map(ScreenMessage::ModalDialog),
        }
    }

    /// The scale the frame is drawn at, for the screens whose text depends on it (the drop shadow's offset).
    fn set_render_scale(&mut self, scale: f32) {
        match self {
            Screen::CampaignEditor(s) => s.set_render_scale(scale),
            Screen::FilePicker(s) => s.set_render_scale(scale),
            Screen::ModalDialog(s) => s.set_render_scale(scale),
            Screen::CampaignScenario(s) => s.set_render_scale(scale),
            Screen::ChatInput(s) => s.set_render_scale(scale),
            Screen::ChatLog(s) => s.set_render_scale(scale),
            Screen::CivBuilder(s) => s.set_render_scale(scale),
            Screen::CivChoice(s) => s.set_render_scale(scale),
            Screen::CustomCampaign(s) => s.set_render_scale(scale),
            Screen::Diplomacy(s) => s.set_render_scale(scale),
            Screen::EditorSubscreens(s) => s.set_render_scale(scale),
            Screen::PauseMenu(s) => s.set_render_scale(scale),
            Screen::PostGame(s) => s.set_render_scale(scale),
            Screen::RandomMap(s) => s.set_render_scale(scale),
            Screen::ScenarioEditor(s) => s.set_render_scale(scale),
            Screen::Settings(s) => s.set_render_scale(scale),
            Screen::WonStaging(s) => s.set_render_scale(scale),
            Screen::LanLobby(s) => s.set_render_scale(scale),
            Screen::WonDialogs(s) => s.set_render_scale(scale),
            Screen::WonInternet(s) => s.set_render_scale(scale),
            Screen::Hud(s) => s.set_render_scale(scale),
            Screen::ScenarioIntro(s) => s.set_render_scale(scale),
            Screen::Splash(s) => s.set_render_scale(scale),
            _ => {}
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
                    file_picker::Action::TriggerControl(control) => ScreenAction::TriggerFormControl(control),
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
                let acts = c.update(msg).into_iter().map(ScreenAction::CivBuilder).collect();
                let syncs = c.take_pending_scroll_syncs();
                if !syncs.is_empty() {
                    mailbox(|m| m.civ_scroll_outbox.extend(syncs));
                }
                acts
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
            (Screen::ModalDialog(m), ScreenMessage::ModalDialog(msg)) => {
                m.update(msg).into_iter().map(ScreenAction::ModalDialog).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// Graphics-thread runtime: the iced overlay, cached per-screen assets, and the currently active screen.
pub(super) struct Runtime {
    pub(super) overlay: ee_iced::Overlay<ScreenMessage, ScreenId>,
    pub(super) fonts_loaded: bool,
    pub(super) host_fallback_fonts: Vec<ee_iced::HostFallbackFont>,
    pub(super) main_menu_assets: Option<main_menu::Assets>,
    pub(super) single_player_assets: Option<single_player::Assets>,
    settings_assets: Option<settings::Assets>,
    random_map_assets: Option<random_map::Assets>,
    campaign_assets: Option<campaign::Assets>,
    file_picker_assets: Option<file_picker::Assets>,
    pause_menu_assets: Option<pause_menu::Assets>,
    pub(super) chat_log_assets: Option<chat_log::Assets>,
    post_game_assets: Option<post_game::Assets>,
    civ_builder_assets: Option<civ_builder::Assets>,
    pub(super) hud_assets: Option<hud::Assets>,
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
    /// the UI database's forms, fonts and controls (`Data/db`, read when the first screen that needs them opens)
    ui_db: Option<Rc<UiDb>>,
    modal_dialog_assets: Option<modal_dialog::Assets>,
    /// the screens up, bottom first (as the mailbox's stack)
    pub(super) layers: Vec<Screen>,
}

impl Runtime {
    pub(super) fn new() -> Self {
        Runtime {
            overlay: ee_iced::Overlay::new(theme::sans(iced_core::font::Weight::Normal), 16.0),
            fonts_loaded: false,
            host_fallback_fonts: Vec::new(),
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
            ui_db: None,
            modal_dialog_assets: None,
            layers: Vec::new(),
        }
    }

    /// The UI database (`Data/db`'s `dbuiforms`, `dbuifonts`, `dbuicontrols`, compiled once for this runtime).
    fn ui_db(&mut self) -> Result<Rc<UiDb>, String> {
        if let Some(db) = &self.ui_db {
            return Ok(db.clone());
        }
        let db = Rc::new(UiDb::load_game()?);
        self.ui_db = Some(db.clone());
        Ok(db)
    }

    fn ensure_fonts(&mut self) {
        if !self.fonts_loaded {
            self.host_fallback_fonts = theme::load_runtime_fonts().unwrap_or_else(|problem| {
                // the translation's text draws as boxes without its font: say so where it shows (the game's log)
                debug_out(&format!("iced: ERROR: {problem}\n"));
                Vec::new()
            });
            // Always drop host/system fonts (in both normal runs and blank-glyph runs) so text shapes identically
            // on every machine and normal/blank captures share the exact same built-in font set.
            ee_iced::forget_system_fonts();
            self.fonts_loaded = true;
        }
    }

    /// All large pictures that should be synchronously uploaded before `screen` draws its next frame.
    fn preload_images_for(&self, screen: &Screen) -> Vec<iced_core::image::Handle> {
        let mut handles = screen.preload_images();
        match screen {
            Screen::CampaignEditor(_) => {
                if let Some(a) = &self.campaign_editor_assets {
                    handles.push(a.background.clone());
                }
            }
            Screen::EditorSubscreens(_) => {
                if let Some(a) = &self.editor_subscreens_assets {
                    handles.push(a.full_bg.clone());
                }
            }
            Screen::ScenarioEditor(_) => {
                if let Some(a) = &self.scenario_editor_assets {
                    handles.push(a.chrome.panel_bg.clone());
                }
            }
            Screen::LanLobby(_) => {
                if let Some(a) = &self.lan_lobby_assets {
                    handles.extend(a.won.preload_handles());
                }
            }
            Screen::WonInternet(_) => {
                if let Some(a) = &self.won_internet_assets {
                    handles.extend(a.won.preload_handles());
                }
            }
            Screen::WonDialogs(_) => {
                if let Some(a) = &self.won_dialogs_assets {
                    handles.extend(a.won.preload_handles());
                }
            }
            Screen::WonStaging(_) => {
                if let Some(a) = &self.won_staging_assets {
                    handles.extend(a.won.preload_handles());
                }
            }
            _ => {}
        }
        handles
    }

    /// A screen (re)opened: its widget state starts over, and its big pictures are uploaded before its first frame.
    pub(super) fn open(&mut self, texts: OpenedTexts) -> Result<(), (ScreenId, String)> {
        self.ensure_fonts();
        let key = texts.layer();
        self.overlay.reset_layer(key);
        self.open_screen(texts)?;
        if let Some(handles) =
            self.layers.iter().find(|s| s.id().layer() == key).map(|screen| self.preload_images_for(screen))
        {
            self.overlay.sync_preload(key, handles);
        }
        Ok(())
    }

    /// The screen on layer `id`'s.
    fn layer_mut(&mut self, id: ScreenId) -> Option<&mut Screen> {
        self.layers.iter_mut().find(|s| s.id().layer() == id.layer())
    }

    /// `screen` up: in its layer's place, or on top.
    fn install(&mut self, screen: Screen) {
        let key = screen.id().layer();
        match self.layers.iter_mut().find(|s| s.id().layer() == key) {
            Some(slot) => *slot = screen,
            None => self.layers.push(screen),
        }
    }

    /// The layers as `stack` has them (bottom first): the screens not in it close.
    pub(super) fn arrange(&mut self, stack: &[ScreenId]) {
        let place = |s: &Screen| stack.iter().position(|id| id.layer() == s.id().layer());
        self.layers.retain(|s| place(s).is_some());
        self.layers.sort_by_key(|s| place(s));
    }

    /// The first screen (from the bottom) that `pick` takes.
    fn find_layer<T>(&mut self, pick: impl FnMut(&mut Screen) -> Option<&mut T>) -> Option<&mut T> {
        self.layers.iter_mut().find_map(pick)
    }

    fn open_screen(&mut self, texts: OpenedTexts) -> Result<(), (ScreenId, String)> {
        match texts {
            OpenedTexts::MainMenu(t) => {
                if let Some(Screen::MainMenu(m)) = self.layer_mut(ScreenId::MainMenu) {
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
                self.install(Screen::MainMenu(main_menu::MainMenu::new(assets, t)));
                Ok(())
            }
            OpenedTexts::SinglePlayer(t) => {
                if let Some(Screen::SinglePlayer(s)) = self.layer_mut(ScreenId::SinglePlayer) {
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
                self.install(Screen::SinglePlayer(single_player::SinglePlayer::new(assets, t)));
                Ok(())
            }
            OpenedTexts::Settings(t) => {
                if let Some(Screen::Settings(s)) = self.layer_mut(ScreenId::Settings) {
                    s.set_texts(*t);
                    return Ok(());
                }
                let assets = match self.settings_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::Settings, e))?;
                        let loaded = settings::Assets::load(&db).map_err(|e| (ScreenId::Settings, e))?;
                        self.settings_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::Settings(Box::new(settings::SettingsScreen::new(assets, *t))));
                Ok(())
            }
            OpenedTexts::RandomMap(snap) => {
                if let Some(Screen::RandomMap(r)) = self.layer_mut(ScreenId::RandomMap) {
                    r.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.random_map_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::RandomMap, e))?;
                        let loaded = random_map::Assets::load(&db).map_err(|e| (ScreenId::RandomMap, e))?;
                        self.random_map_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::RandomMap(random_map::RandomMap::new(assets, *snap)));
                Ok(())
            }
            OpenedTexts::Campaign(t) => {
                if let Some(Screen::Campaign(c)) = self.layer_mut(ScreenId::Campaign) {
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
                self.install(Screen::Campaign(Box::new(campaign::CampaignPicker::new(assets, t))));
                Ok(())
            }
            OpenedTexts::FilePicker(kind, snap) => {
                let id = match kind {
                    file_picker::FilePickerKind::LoadGame => ScreenId::LoadSave,
                    file_picker::FilePickerKind::InGameLoad => ScreenId::InGameLoad,
                    file_picker::FilePickerKind::Scenario => ScreenId::ScenarioPicker,
                };
                if let Some(Screen::FilePicker(f)) = self.layer_mut(id) {
                    f.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.file_picker_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (id, e))?;
                        let loaded = file_picker::Assets::load(&db).map_err(|e| (id, e))?;
                        self.file_picker_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::FilePicker(Box::new(file_picker::FilePicker::new(kind, assets, snap))));
                Ok(())
            }
            OpenedTexts::PauseMenu(t) => {
                if let Some(Screen::PauseMenu(p)) = self.layer_mut(ScreenId::PauseMenu) {
                    p.set_texts(t);
                    return Ok(());
                }
                let assets = match self.pause_menu_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::PauseMenu, e))?;
                        let loaded = pause_menu::Assets::load(&db).map_err(|e| (ScreenId::PauseMenu, e))?;
                        self.pause_menu_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::PauseMenu(pause_menu::PauseMenu::new(assets, t)));
                Ok(())
            }
            OpenedTexts::ChatLog(t) => {
                if let Some(Screen::ChatLog(c)) = self.layer_mut(ScreenId::ChatLog) {
                    c.set_texts(t);
                    return Ok(());
                }
                let assets = match self.chat_log_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::ChatLog, e))?;
                        let loaded = chat_log::Assets::load(&db).map_err(|e| (ScreenId::ChatLog, e))?;
                        self.chat_log_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::ChatLog(chat_log::ChatLogDialog::new(assets, t)));
                Ok(())
            }
            OpenedTexts::PostGame(t) => {
                if let Some(Screen::PostGame(g)) = self.layer_mut(ScreenId::PostGame) {
                    g.set_texts(*t);
                    return Ok(());
                }
                let assets = match self.post_game_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::PostGame, e))?;
                        let loaded = post_game::Assets::load(&db).map_err(|e| (ScreenId::PostGame, e))?;
                        self.post_game_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::PostGame(Box::new(post_game::PostGameScreen::new(assets, *t))));
                Ok(())
            }
            OpenedTexts::CivBuilder(snap) => {
                if let Some(Screen::CivBuilder(c)) = self.layer_mut(ScreenId::CivBuilder) {
                    c.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.civ_builder_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::CivBuilder, e))?;
                        let loaded = civ_builder::Assets::load(&db).map_err(|e| (ScreenId::CivBuilder, e))?;
                        self.civ_builder_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::CivBuilder(Box::new(civ_builder::CivBuilderScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::Hud(snap) => {
                if let Some(Screen::Hud(h)) = self.layer_mut(ScreenId::Hud) {
                    h.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.hud_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::Hud, e))?;
                        let loaded = hud::Assets::load(&db).map_err(|e| (ScreenId::Hud, e))?;
                        self.hud_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::Hud(Box::new(hud::HudScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::SaveGame(snap) => {
                if let Some(Screen::SaveGame(s)) = self.layer_mut(ScreenId::SaveGame) {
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
                self.install(Screen::SaveGame(Box::new(save_game::SaveGameDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::GameTools(t) => {
                if let Some(Screen::GameTools(g)) = self.layer_mut(ScreenId::GameTools) {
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
                self.install(Screen::GameTools(game_tools::GameTools::new(assets, t)));
                Ok(())
            }
            OpenedTexts::ScenarioIntro(snap) => {
                if let Some(Screen::ScenarioIntro(s)) = self.layer_mut(ScreenId::ScenarioIntro) {
                    s.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.scenario_intro_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::ScenarioIntro, e))?;
                        let loaded = scenario_intro::Assets::load(&db).map_err(|e| (ScreenId::ScenarioIntro, e))?;
                        self.scenario_intro_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::ScenarioIntro(Box::new(scenario_intro::ScenarioIntroDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::Diplomacy(snap) => {
                if let Some(Screen::Diplomacy(d)) = self.layer_mut(ScreenId::Diplomacy) {
                    d.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.diplomacy_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::Diplomacy, e))?;
                        let loaded = diplomacy::Assets::load(&db).map_err(|e| (ScreenId::Diplomacy, e))?;
                        self.diplomacy_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::Diplomacy(Box::new(diplomacy::DiplomacyDialog::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::ScenarioEditor(snap) => {
                if let Some(Screen::ScenarioEditor(se)) = self.layer_mut(ScreenId::ScenarioEditor) {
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
                self.install(Screen::ScenarioEditor(Box::new(scenario_editor::ScenarioEditorScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::CustomCampaign(snap) => {
                if let Some(Screen::CustomCampaign(c)) = self.layer_mut(ScreenId::CustomCampaign) {
                    c.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.custom_campaign_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::CustomCampaign, e))?;
                        let loaded = custom_campaign::Assets::load(&db).map_err(|e| (ScreenId::CustomCampaign, e))?;
                        self.custom_campaign_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::CustomCampaign(Box::new(custom_campaign::CustomCampaignDialog::new(
                    assets, snap,
                ))));
                Ok(())
            }
            OpenedTexts::CampaignScenario(snap) => {
                if let Some(Screen::CampaignScenario(c)) = self.layer_mut(ScreenId::CampaignScenario) {
                    c.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.campaign_scenario_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::CampaignScenario, e))?;
                        let loaded =
                            campaign_scenario::Assets::load(&db).map_err(|e| (ScreenId::CampaignScenario, e))?;
                        self.campaign_scenario_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::CampaignScenario(Box::new(campaign_scenario::CampaignScenarioScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::CivChoice(snap) => {
                if let Some(Screen::CivChoice(c)) = self.layer_mut(ScreenId::CivChoice) {
                    c.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.civ_choice_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::CivChoice, e))?;
                        let loaded = civ_choice::Assets::load(&db).map_err(|e| (ScreenId::CivChoice, e))?;
                        self.civ_choice_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::CivChoice(Box::new(civ_choice::CivChoiceScreen::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::ChatInput(snap) => {
                if let Some(Screen::ChatInput(c)) = self.layer_mut(ScreenId::ChatInput) {
                    c.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.chat_input_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::ChatInput, e))?;
                        let loaded = chat_input::Assets::load(&db).map_err(|e| (ScreenId::ChatInput, e))?;
                        self.chat_input_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::ChatInput(Box::new(chat_input::ChatInputDialog::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::Splash(snap) => {
                if let Some(Screen::Splash(s)) = self.layer_mut(ScreenId::Splash) {
                    s.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.splash_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::Splash, e))?;
                        let loaded = splash::Assets::load(&db).map_err(|e| (ScreenId::Splash, e))?;
                        self.splash_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::Splash(Box::new(splash::SplashScreen::new(assets, snap))));
                Ok(())
            }
            OpenedTexts::EditorSubscreens(snap) => {
                if let Some(Screen::EditorSubscreens(e)) = self.layer_mut(ScreenId::EditorSubscreens) {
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
                self.install(Screen::EditorSubscreens(Box::new(editor_subscreens::EditorSubscreensScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::CampaignEditor(snap) => {
                if let Some(Screen::CampaignEditor(c)) = self.layer_mut(ScreenId::CampaignEditor) {
                    c.set_snapshot(*snap);
                    return Ok(());
                }
                let assets = match self.campaign_editor_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::CampaignEditor, e))?;
                        let loaded = campaign_editor::Assets::load(&db).map_err(|e| (ScreenId::CampaignEditor, e))?;
                        self.campaign_editor_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::CampaignEditor(Box::new(campaign_editor::CampaignEditorScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::EditorTriggers(snap) => {
                if let Some(Screen::EditorTriggers(et)) = self.layer_mut(ScreenId::EditorTriggers) {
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
                self.install(Screen::EditorTriggers(Box::new(editor_triggers::EditorTriggersScreen::new(
                    assets, *snap,
                ))));
                Ok(())
            }
            OpenedTexts::LanLobby(snap) => {
                if let Some(Screen::LanLobby(l)) = self.layer_mut(ScreenId::LanLobby) {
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
                self.install(Screen::LanLobby(Box::new(lan_lobby::LanLobbyScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::WonInternet(snap) => {
                if let Some(Screen::WonInternet(w)) = self.layer_mut(ScreenId::WonInternet) {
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
                self.install(Screen::WonInternet(Box::new(won_internet::WonRootScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::WonDialogs(snap) => {
                if let Some(Screen::WonDialogs(w)) = self.layer_mut(ScreenId::WonDialogs) {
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
                self.install(Screen::WonDialogs(Box::new(won_dialogs::WonDialogsScreen::from_snapshot(assets, *snap))));
                Ok(())
            }
            OpenedTexts::WonStaging(snap) => {
                if let Some(Screen::WonStaging(w)) = self.layer_mut(ScreenId::WonStaging) {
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
                self.install(Screen::WonStaging(Box::new(won_staging::WonStagingScreen::new(assets, *snap))));
                Ok(())
            }
            OpenedTexts::ModalDialog(snap) => {
                if let Some(Screen::ModalDialog(m)) = self.layer_mut(ScreenId::ModalDialog) {
                    m.set_snapshot(snap);
                    return Ok(());
                }
                let assets = match self.modal_dialog_assets.clone() {
                    Some(a) => a,
                    None => {
                        let db = self.ui_db().map_err(|e| (ScreenId::ModalDialog, e))?;
                        let loaded = modal_dialog::Assets::load(&db).map_err(|e| (ScreenId::ModalDialog, e))?;
                        self.modal_dialog_assets = Some(loaded.clone());
                        loaded
                    }
                };
                self.install(Screen::ModalDialog(Box::new(modal_dialog::ModalDialogScreen::new(assets, snap))));
                Ok(())
            }
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if !self.host_fallback_fonts.is_empty() {
            ee_iced::forget_host_fallback_fonts(&self.host_fallback_fonts);
        }
    }
}

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
}

/// The top screen's clipboard on the graphics thread: what the UI thread read for a paste, and what the screen
/// copied (handed back to the UI thread, which owns the platform's clipboard).
#[derive(Default)]
pub(super) struct MailboxClipboard {
    pub(super) pasted: Option<String>,
    pub(super) copied: Option<String>,
}

impl iced_core::Clipboard for MailboxClipboard {
    fn read(&self, kind: iced_core::clipboard::Kind) -> Option<String> {
        (kind == iced_core::clipboard::Kind::Standard).then(|| self.pasted.clone()).flatten()
    }

    fn write(&mut self, kind: iced_core::clipboard::Kind, contents: String) {
        if kind == iced_core::clipboard::Kind::Standard {
            self.copied = Some(contents);
        }
    }
}

/// The graphics thread, after the game's frame and before its pointer: the screens up drawn into the frame, the
/// top one given the input.
pub fn draw_frame() {
    let pointer = crate::gamecpp::msg_direct::mouse_position();
    let (
        stack,
        mut clipboard,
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
        updated_modal_dialog,
    ) = mailbox(|m| {
        (
            m.stack.clone(),
            MailboxClipboard { pasted: m.clipboard_in.take(), copied: None },
            std::mem::take(&mut m.events),
            std::mem::take(&mut m.opened),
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
            m.updated_modal_dialog.take(),
        )
    });
    if stack.is_empty() {
        // close what was up, so that a screen opening again starts fresh
        RUNTIME.with_borrow_mut(|slot| {
            if let Some(rt) = slot.as_mut() {
                rt.arrange(&[]);
            }
        });
        return;
    }
    RUNTIME.with_borrow_mut(|slot| {
        let rt = slot.get_or_insert_with(Runtime::new);
        for texts in opened {
            if let Err((id, problem)) = rt.open(texts) {
                debug_out(&format!(
                    "iced: the {}'s pictures did not load ({problem}); the toolkit draws it\n",
                    id.name()
                ));
                mailbox(|m| m.failed.insert(id));
            }
        }
        if let Some(snap) = updated_rmap {
            if let Some(r) = rt.find_layer(|s| match s {
                Screen::RandomMap(x) => Some(x),
                _ => None,
            }) {
                r.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_fp {
            if let Some(f) = rt.find_layer(|s| match s {
                Screen::FilePicker(x) => Some(x),
                _ => None,
            }) {
                f.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_civ {
            if let Some(c) = rt.find_layer(|s| match s {
                Screen::CivBuilder(x) => Some(x),
                _ => None,
            }) {
                c.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_hud {
            if let Some(h) = rt.find_layer(|s| match s {
                Screen::Hud(x) => Some(x),
                _ => None,
            }) {
                h.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_save {
            if let Some(s) = rt.find_layer(|s| match s {
                Screen::SaveGame(x) => Some(x),
                _ => None,
            }) {
                s.refresh_list(snap);
            }
        }
        if let Some(snap) = updated_dip {
            if let Some(d) = rt.find_layer(|s| match s {
                Screen::Diplomacy(x) => Some(x),
                _ => None,
            }) {
                d.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_se {
            if let Some(se) = rt.find_layer(|s| match s {
                Screen::ScenarioEditor(x) => Some(x),
                _ => None,
            }) {
                se.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_cc {
            if let Some(c) = rt.find_layer(|s| match s {
                Screen::CustomCampaign(x) => Some(x),
                _ => None,
            }) {
                c.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_cs {
            if let Some(c) = rt.find_layer(|s| match s {
                Screen::CampaignScenario(x) => Some(x),
                _ => None,
            }) {
                c.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_civ_choice {
            if let Some(c) = rt.find_layer(|s| match s {
                Screen::CivChoice(x) => Some(x),
                _ => None,
            }) {
                c.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_splash {
            if let Some(s) = rt.find_layer(|s| match s {
                Screen::Splash(x) => Some(x),
                _ => None,
            }) {
                s.set_snapshot(snap);
            }
        }
        if let Some(snap) = updated_editor_sub {
            if let Some(e) = rt.find_layer(|s| match s {
                Screen::EditorSubscreens(x) => Some(x),
                _ => None,
            }) {
                e.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_camp_ed {
            if let Some(c) = rt.find_layer(|s| match s {
                Screen::CampaignEditor(x) => Some(x),
                _ => None,
            }) {
                c.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_editor_triggers {
            if let Some(et) = rt.find_layer(|s| match s {
                Screen::EditorTriggers(x) => Some(x),
                _ => None,
            }) {
                et.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_lan_lobby {
            if let Some(l) = rt.find_layer(|s| match s {
                Screen::LanLobby(x) => Some(x),
                _ => None,
            }) {
                l.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_won_internet {
            if let Some(w) = rt.find_layer(|s| match s {
                Screen::WonInternet(x) => Some(x),
                _ => None,
            }) {
                w.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_won_dialogs {
            if let Some(w) = rt.find_layer(|s| match s {
                Screen::WonDialogs(x) => Some(x),
                _ => None,
            }) {
                w.set_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_won_staging {
            if let Some(w) = rt.find_layer(|s| match s {
                Screen::WonStaging(x) => Some(x),
                _ => None,
            }) {
                w.refresh_snapshot(*snap);
            }
        }
        if let Some(snap) = updated_modal_dialog {
            if let Some(m) = rt.find_layer(|s| match s {
                Screen::ModalDialog(x) => Some(x),
                _ => None,
            }) {
                m.refresh_snapshot(snap);
            }
        }
        let before: Vec<ScreenId> = rt.layers.iter().map(Screen::id).collect();
        rt.arrange(&stack);
        let now: Vec<ScreenId> = rt.layers.iter().map(Screen::id).collect();
        if now != before {
            debug_out(&format!(
                "iced: layers {now:?} (stack {stack:?})
"
            ));
        }
        let Some(bottom) = rt.layers.first().map(Screen::id) else { return };
        // Synchronize every active layer's preload set after all `opened` and `updated_*` refreshes so any
        // newly-loaded or swapped backdrop texture is uploaded synchronously before this frame draws.
        let preloads: Vec<(ScreenId, Vec<iced_core::image::Handle>)> =
            rt.layers.iter().map(|s| (s.id().layer(), rt.preload_images_for(s))).collect();
        for (key, handles) in preloads {
            rt.overlay.sync_preload(key, handles);
        }
        for (event, at) in events {
            match at {
                Some(point) => rt.overlay.push_at([event], point),
                None => rt.overlay.push(event),
            }
        }
        let mut messages = Vec::new();
        let mut logical_size = Size::ZERO;
        // Poll Renderer R3.8's persistent GPU minimap (`Renderer::minimap()`) before acquiring `draw_overlay`'s lock.
        let editor_mm_frac = (
            scenario_editor::RECT_MINIMAP[2] - scenario_editor::RECT_MINIMAP[0],
            scenario_editor::RECT_MINIMAP[3] - scenario_editor::RECT_MINIMAP[1],
        );
        for layer in &mut rt.layers {
            match layer {
                Screen::Hud(h) => {
                    let (rw, rh) = h.minimap_rect_frac();
                    match crate::rts::frame::poll_gpu_minimap(h.gpu_minimap_revision(), rw, rh) {
                        crate::rts::frame::GpuMinimapView::Inactive => h.clear_gpu_minimap(),
                        crate::rts::frame::GpuMinimapView::Unchanged => {}
                        crate::rts::frame::GpuMinimapView::Updated {
                            revision,
                            view,
                            camera_lines,
                            show_camera_lines,
                        } => {
                            h.set_gpu_minimap(
                                revision,
                                hud::MinimapSnapshot::from_gpu_view(view, revision, camera_lines, show_camera_lines),
                            );
                        }
                    }
                }
                Screen::ScenarioEditor(se) => match crate::rts::frame::poll_gpu_minimap(
                    se.gpu_minimap_revision(),
                    editor_mm_frac.0,
                    editor_mm_frac.1,
                ) {
                    crate::rts::frame::GpuMinimapView::Inactive => se.clear_gpu_minimap(),
                    crate::rts::frame::GpuMinimapView::Unchanged => {}
                    crate::rts::frame::GpuMinimapView::Updated { revision, view, camera_lines, show_camera_lines } => {
                        se.set_gpu_minimap(
                            revision,
                            hud::MinimapSnapshot::from_gpu_view(view, revision, camera_lines, show_camera_lines),
                        );
                    }
                },
                Screen::EditorTriggers(et) => match crate::rts::frame::poll_gpu_minimap(
                    et.gpu_minimap_revision(),
                    editor_mm_frac.0,
                    editor_mm_frac.1,
                ) {
                    crate::rts::frame::GpuMinimapView::Inactive => et.clear_gpu_minimap(),
                    crate::rts::frame::GpuMinimapView::Unchanged => {}
                    crate::rts::frame::GpuMinimapView::Updated { revision, view, camera_lines, show_camera_lines } => {
                        et.set_gpu_minimap(
                            revision,
                            hud::MinimapSnapshot::from_gpu_view(view, revision, camera_lines, show_camera_lines),
                        );
                    }
                },
                _ => {}
            }
        }
        let (layers, overlay) = (&mut rt.layers, &mut rt.overlay);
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
            // the frame's scale, handed to the screens before they lay out (no ambient state)
            let scale = target.scale();
            for screen in layers.iter_mut() {
                screen.set_render_scale(scale);
            }
            logical_size = Size::new(t.logical.0 as f32, t.logical.1 as f32);
            messages =
                overlay.frame(&target, Point::new(pointer.x, pointer.y), bottom.backdrop(), &mut clipboard, |size| {
                    layers
                        .iter()
                        .map(|s| ee_iced::overlay::Layer { key: s.id().layer(), element: s.view(size) })
                        .collect()
                });
        });
        let probed = rt.overlay.probed().to_vec();
        let text_focused = rt.overlay.text_focused();
        let focusable_bounds = rt.overlay.focusable_bounds().to_vec();
        let Some(screen) = rt.layers.last_mut() else { return };
        let sent: Vec<ScreenAction> = messages.into_iter().flat_map(|m| screen.update(m)).collect();
        let hud_hit_rects = match screen {
            Screen::Hud(h) => h.hit_rects(logical_size),
            Screen::ScenarioEditor(se) => se.hit_rects(logical_size),
            Screen::EditorTriggers(et) => et.hit_rects(logical_size),
            Screen::EditorSubscreens(e) => e.hit_rects(logical_size),
            _ => Vec::new(),
        };
        let drawn_top = stack.last().copied();
        let drawn: Vec<ScreenId> = rt.layers.iter().map(Screen::id).collect();
        mailbox(|m| {
            m.drawn = drawn;
            m.drawn_frames += 1;
            if m.stack.last().copied() == drawn_top {
                m.outbox.extend(sent);
                // Preserve synchronous focus update if a newer left-click arrived while this frame was drawing.
                let pending_click = m.events.iter().any(|(e, _)| {
                    matches!(e, Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Left)))
                });
                if !pending_click {
                    m.text_focused = text_focused;
                }
                m.focusable_bounds = focusable_bounds;
                if clipboard.copied.is_some() {
                    m.clipboard_out = clipboard.copied.take();
                }
                m.probed = probed;
                m.hud_hit_rects = hud_hit_rects;
            }
        });
    });
}
