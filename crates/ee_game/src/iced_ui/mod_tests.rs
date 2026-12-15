//! Unit tests for `iced_ui` routing, stacking, batching, and focus management.

use super::bridge::run_batch;
use super::mailbox::{OpenedTexts, ScreenAction};
use super::runtime::{MailboxClipboard, Runtime, Screen};
use super::*;

#[test]
fn scenario_picker_swap_uses_model_screens_before_any_form_is_allocated() {
    assert!(form_available(FORM_SCENARIO_INTRO));
    assert!(form_available(FORM_SCENARIO_LOAD));
    assert!(!form_available(0));
    let mut state = mailbox::Mailbox::default();
    state.stack.push(ScreenId::PauseMenu);
    state.activated_music = Some(ScreenId::ScenarioPicker);
    // Publishing the picker after the temporary override was restored must not restart the theme.
    assert_eq!(state.uncovered_music(Some(ScreenId::ScenarioPicker)), None);
    // A later return from the world still activates the uncovered row.
    state.stack = vec![ScreenId::Hud];
    assert_eq!(state.uncovered_music(Some(ScreenId::ScenarioPicker)), Some(ScreenId::ScenarioPicker));
    assert_eq!(state.uncovered_music(Some(ScreenId::Hud)), None);
}

#[test]
fn load_screens_use_the_menu_theme_except_during_an_in_game_swap() {
    use ScreenId::{InGameLoad, LoadSave, ScenarioPicker};
    let original = row_music(ScenarioPicker);
    assert_eq!(original, br"sounds\EEIntro.mp3");
    assert_eq!(row_music(LoadSave), original);
    assert_eq!(row_music(InGameLoad), b"none");
    set_row_music(ScenarioPicker, b"");
    let suppressed = row_music(ScenarioPicker);
    set_row_music(ScenarioPicker, &original);
    assert!(suppressed.is_empty());
    assert_eq!(row_music(ScenarioPicker), original);
}

#[test]
fn every_toolkit_form_names_its_screen_and_the_pseudo_screens_have_none() {
    // the screens that are toolkit forms of their own: the form names the screen again
    for screen in ALL_SCREENS {
        let Some(form) = screen.toolkit_form() else { continue };
        match screen {
            // the editor's sub-dialogs replace the editor's form: the form names the main shell (screen_for picks)
            ScreenId::EditorSubscreens => assert_eq!(ScreenId::from_form(form), Some(ScreenId::ScenarioEditor)),
            _ => assert_eq!(ScreenId::from_form(form), Some(screen), "{screen:?}"),
        }
    }
    // no toolkit form of their own: drawn over the editor's form, or the lobbies' (no form)
    for screen in [ScreenId::EditorTriggers, ScreenId::WonDialogs, ScreenId::WonStaging] {
        assert_eq!(screen.toolkit_form(), None, "{screen:?}");
    }
    // the scenario editor's form is u32::MAX (past the old 64-bit mask, which dropped it: drawn twice)
    assert_eq!(ScreenId::ScenarioEditor.toolkit_form(), Some(u32::MAX));
    assert_eq!(ScreenId::from_form(0), None);
    assert_eq!(ScreenId::from_form(999), None);
}

/// A runtime whose main menu and single player pictures are the tests' (no files, no fonts from disk).
fn runtime_with_menus() -> (Runtime, main_menu::Assets, single_player::Assets) {
    let mut rt = Runtime::new();
    rt.fonts_loaded = true;
    let (menu, single) = (main_menu::Assets::synthetic(), single_player::Assets::synthetic());
    rt.main_menu_assets = Some(menu.clone());
    rt.single_player_assets = Some(single.clone());
    (rt, menu, single)
}

#[test]
fn a_screen_change_replaces_the_screen_and_preloads_only_the_new_pictures() {
    let (mut rt, menu, single) = runtime_with_menus();
    rt.open(OpenedTexts::MainMenu(main_menu::Texts::default())).expect("opens");
    assert!(matches!(rt.layers.as_slice(), [Screen::MainMenu(_)]));
    assert_eq!(pictures(&rt), menu.preload_images());

    rt.open(OpenedTexts::SinglePlayer(single_player::Texts::default())).expect("opens");
    rt.arrange(&[ScreenId::SinglePlayer]);
    assert!(matches!(rt.layers.as_slice(), [Screen::SinglePlayer(_)]), "the main menu is gone");
    rt.overlay.reset_layer(ScreenId::MainMenu);
    assert_eq!(
        pictures(&rt),
        single.preload_images(),
        "the main menu's background is not uploaded for the single player menu"
    );

    // the same screen again (new texts): its picture is held again, once
    rt.open(OpenedTexts::SinglePlayer(single_player::Texts::default())).expect("opens");
    assert_eq!(pictures(&rt), single.preload_images());
}

/// The pictures waiting for the next frame's upload.
fn pictures(rt: &Runtime) -> Vec<iced_core::image::Handle> {
    rt.overlay.pending_preloads().iter().map(|(_, h)| h.clone()).collect()
}

#[test]
fn the_hud_stays_under_a_dialog_and_comes_back_alone() {
    let mut rt = Runtime::new();
    rt.fonts_loaded = true;
    rt.hud_assets = Some(hud::Assets::synthetic());
    rt.chat_log_assets = Some(chat_log::Assets::synthetic());
    rt.open(OpenedTexts::Hud(Box::default())).expect("opens");
    rt.open(OpenedTexts::ChatLog(chat_log::Texts::default())).expect("opens");
    rt.arrange(&[ScreenId::Hud, ScreenId::ChatLog]);
    assert!(matches!(rt.layers.as_slice(), [Screen::Hud(_), Screen::ChatLog(_)]), "HUD, then the chat log");
    rt.arrange(&[ScreenId::Hud]);
    assert!(matches!(rt.layers.as_slice(), [Screen::Hud(_)]), "the chat log closed, the HUD stays");
    rt.arrange(&[]);
    assert!(rt.layers.is_empty());
}

#[test]
fn visible_layers_keep_stack_order_and_resolve_each_layer_once() {
    let ids = |forms: &[u32]| {
        visible_layers(forms, |&id| ScreenId::from_form(id)).into_iter().map(|l| l.0).collect::<Vec<_>>()
    };
    assert_eq!(ids(&[FORM_MAIN_GAME, FORM_PAUSE_MENU]), [ScreenId::Hud, ScreenId::PauseMenu]);
    assert_eq!(ids(&[FORM_CIV_BUILDER, FORM_CIV_NAME]), [ScreenId::CivName]);
    assert_eq!(ids(&[FORM_SCENARIO_EDITOR]), [ScreenId::ScenarioEditor]);
    assert_eq!(ids(&[FORM_MAIN_GAME, 999, FORM_PAUSE_MENU]), [ScreenId::PauseMenu]);
    assert!(ids(&[]).is_empty());
}

#[test]
fn a_covering_screen_takes_every_click_and_the_hud_only_those_on_its_panels() {
    use iced_core::mouse::{Button, Event as M};
    let (press, release, wheel) = (
        Event::Mouse(M::ButtonPressed(Button::Left)),
        Event::Mouse(M::ButtonReleased(Button::Left)),
        Event::Mouse(M::WheelScrolled { delta: iced_core::mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 } }),
    );
    let mut captured = false;
    assert!(takes_mouse(false, &press, false, &mut captured), "a dialog takes clicks anywhere");
    assert!(takes_mouse(false, &wheel, false, &mut captured));

    assert!(!takes_mouse(true, &press, false, &mut captured), "the world gets a click off the HUD's panels");
    assert!(!takes_mouse(true, &release, false, &mut captured));
    assert!(takes_mouse(true, &press, true, &mut captured), "a press on a panel is the HUD's");
    assert!(takes_mouse(true, &release, false, &mut captured), "and so is its release, wherever it is");
    assert!(!captured);
    assert!(takes_mouse(true, &wheel, true, &mut captured));
    assert!(!takes_mouse(true, &wheel, false, &mut captured));
}

#[test]
fn the_editor_sub_dialogs_cover_only_the_tabs_that_cover_the_game_view() {
    assert_eq!(editor_screen(true, true), ScreenId::EditorTriggers);
    assert_eq!(editor_screen(true, false), ScreenId::EditorTriggers);
    assert_eq!(editor_screen(false, true), ScreenId::EditorSubscreens);
    assert_eq!(editor_screen(false, false), ScreenId::ScenarioEditor);
    // the tabs that cover the game view (`editor_form.rs`: only Players and Instructions have `full_view: true`)
    use crate::screens::editor_groups::{TAB_INSTRUCTIONS, TAB_MAP, TAB_PLAYERS, TAB_TERRAIN, TAB_UNITS};
    for tab in [TAB_PLAYERS, TAB_INSTRUCTIONS] {
        assert!(editor_subscreens::is_subscreen_tab(tab as usize));
    }
    for tab in [TAB_MAP, TAB_TERRAIN, TAB_UNITS] {
        assert!(!editor_subscreens::is_subscreen_tab(tab as usize));
    }
}

#[test]
fn a_batch_of_actions_stops_when_one_changes_the_screen() {
    // the screen stays: every action runs
    let mut ran = Vec::new();
    assert_eq!(run_batch(vec![1, 2, 3], ScreenId::SaveGame, || Some(ScreenId::SaveGame), |a| ran.push(a)), 0);
    assert_eq!(ran, [1, 2, 3]);

    // the first action closes the dialog (the HUD is on top again): the rest are not run on the closed form
    let mut ran = Vec::new();
    let top = std::cell::Cell::new(ScreenId::SaveGame);
    let dropped = run_batch(
        vec![1, 2, 3],
        ScreenId::SaveGame,
        || Some(top.get()),
        |a| {
            ran.push(a);
            top.set(ScreenId::Hud);
        },
    );
    assert_eq!((ran.as_slice(), dropped), (&[1][..], 2));

    // nothing up any more
    let mut ran = Vec::new();
    assert_eq!(run_batch(vec![1, 2], ScreenId::PauseMenu, || None, |a| ran.push(a)), 1);
    assert_eq!(ran, [1]);
}

#[test]
fn a_screen_set_holds_each_screen_once_and_the_civ_builder_as_one() {
    let mut set = ScreenSet::default();
    assert!(ALL_SCREENS.iter().all(|&s| !set.contains(s)));
    set.insert(ScreenId::WonStaging);
    set.insert(ScreenId::CivSave);
    assert!(set.contains(ScreenId::WonStaging));
    // the builder's forms fail together (one screen draws them)
    for civ in [ScreenId::CivBuilder, ScreenId::CivName, ScreenId::CivSave, ScreenId::CivLoad] {
        assert!(set.contains(civ), "{civ:?}");
    }
    let others = ALL_SCREENS.iter().filter(|&&s| set.contains(s)).count();
    assert_eq!(others, 5);
    // every layer its own bit: 35 screens, the builder's four forms one layer
    let bits: BTreeSet<u64> = ALL_SCREENS.iter().map(|&s| ScreenSet::bit(s)).collect();
    assert_eq!(bits.len(), 32);
}

pub(super) fn font_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn the_tests_text_uses_only_the_built_in_faces() {
    use iced_core::{font::Weight, Font};

    let _guard = font_test_lock();
    theme::load_test_fonts();
    let faces = ee_iced::font_faces();
    assert!(faces.iter().all(|(_, from_bytes)| *from_bytes), "no face from the machine: {faces:?}");
    for family in ["Liberation Sans", "Liberation Serif"] {
        assert!(faces.iter().any(|(f, _)| f == family), "{family} is built in (theme::sans / theme::serif)");
    }

    // Font::DEFAULT and every theme font helper must resolve cleanly to a loaded built-in face.
    assert_eq!(ee_iced::check_builtin_font(Font::DEFAULT).as_deref(), Ok("Liberation Sans"));
    assert_eq!(ee_iced::check_builtin_font(theme::sans(Weight::Normal)).as_deref(), Ok("Liberation Sans"));
    assert_eq!(ee_iced::check_builtin_font(theme::sans(Weight::Bold)).as_deref(), Ok("Liberation Sans"));
    assert_eq!(ee_iced::check_builtin_font(theme::serif(Weight::Normal)).as_deref(), Ok("Liberation Serif"));
    assert_eq!(ee_iced::check_builtin_font(theme::serif(Weight::Bold)).as_deref(), Ok("Liberation Serif"));

    // Unknown / host-only font families must fail the check rather than silently falling back.
    for unknown in ["NoSuchFontFamily", "Arial", "Segoe UI", "Tahoma", "Times New Roman"] {
        assert!(
            ee_iced::check_builtin_font(Font::with_name(unknown)).is_err(),
            "unknown family {unknown:?} must fail check_builtin_font"
        );
    }
}

#[test]
fn runtime_font_init_forgets_system_fonts_unconditionally() {
    use iced_core::{font::Weight, Font};

    let _guard = font_test_lock();
    let host_fonts = theme::load_runtime_fonts_for_locale(None).expect("no CJK locale");
    assert!(host_fonts.is_empty(), "non-CJK runtime init must load zero host fallback faces");
    let faces = ee_iced::font_faces_excluding(&host_fonts);
    assert!(faces.iter().all(|(_, from_bytes)| *from_bytes), "runtime init must not keep host fonts: {faces:?}");
    assert_eq!(ee_iced::check_builtin_font(Font::DEFAULT).as_deref(), Ok("Liberation Sans"));
    assert_eq!(ee_iced::check_builtin_font(theme::sans(Weight::Normal)).as_deref(), Ok("Liberation Sans"));
    assert_eq!(ee_iced::check_builtin_font(theme::serif(Weight::Normal)).as_deref(), Ok("Liberation Serif"));
    assert!(ee_iced::check_builtin_font(Font::with_name("UnknownHostFont")).is_err());
}

#[test]
fn cjk_host_fallback_fonts_are_explicitly_recorded_and_distinguishable_from_builtins() {
    let _guard = font_test_lock();
    assert!(theme::load_runtime_fonts_for_locale(None).expect("no CJK locale").is_empty());

    let tmp_dir = std::env::temp_dir().join(format!("ee_cjk_host_font_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let font_path = tmp_dir.join("host_cjk_sample.ttf");
    std::fs::write(&font_path, ee_base::plat_ui::font::builtin_sans()[0]).expect("write temp font");

    let cfg = theme::ThemeConfig { cjk_fallback_fonts: vec!["host_cjk_sample.ttf".to_string()], ..Default::default() };
    let tracked =
        theme::load_cjk_fallback_fonts(&tmp_dir, &cfg, theme::CjkLocale::SimplifiedChinese).expect("the sample font");
    assert_eq!(tracked.len(), 1);
    assert!(tracked[0].path.ends_with("host_cjk_sample.ttf"), "unexpected path: {:?}", tracked[0].path);
    assert!(!tracked[0].families.is_empty());
    assert!(tracked[0].face_count() >= 1);
    assert!(
        ee_iced::font_faces_excluding(&tracked).iter().any(|(_, is_builtin)| !is_builtin),
        "host fallback face must be distinguished from built-in faces"
    );

    // Restore clean non-CJK built-in state for any subsequent tests and remove temp file.
    ee_iced::forget_host_fallback_fonts(&tracked);
    assert!(ee_iced::font_faces_excluding(&tracked).iter().all(|(_, is_builtin)| *is_builtin));
    let _ = std::fs::remove_file(&font_path);
    let _ = std::fs::remove_dir(&tmp_dir);
}

#[test]
fn keys_go_to_the_game_unless_a_text_input_has_the_focus() {
    use iced_core::keyboard::{key::Named, Event as K, Key, Location, Modifiers};
    let key = |named| {
        Event::Keyboard(K::KeyPressed {
            key: Key::Named(named),
            modified_key: Key::Named(named),
            physical_key: iced_core::keyboard::key::Physical::Unidentified(
                iced_core::keyboard::key::NativeCode::Unidentified,
            ),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        })
    };
    let typed = Event::InputMethod(iced_core::input_method::Event::Commit("a".into()));
    let focus = Event::Window(iced_core::window::Event::Unfocused);
    let deliver_only = KeyRoute { deliver: true, consume: false };
    let both = KeyRoute { deliver: true, consume: true };

    // Preedit and its UTF-8 commit go to the focused input, including when
    // the world underneath the editor also has keyboard shortcuts.
    use ee_iced::events::{text_event, TextInput, PLAT_EVENT_TEXT, PLAT_EVENT_TEXT_EDITING};
    use iced_core::input_method::Event as Ime;
    for (kind, value, expected) in [
        (PLAT_EVENT_TEXT_EDITING, "a", Ime::Preedit("a".into(), Some(0..1))),
        (PLAT_EVENT_TEXT, "あ", Ime::Commit("あ".into())),
    ] {
        let event = text_event(TextInput { event_type: kind, bytes: value.as_bytes(), cursor: 0, length: 1 }).unwrap();
        assert_eq!(event, Event::InputMethod(expected));
        assert_eq!(key_route(true, true, false, &event), both);
        assert_eq!(key_route(true, false, true, &event), both);
    }

    // no iced screen: the game's
    assert_eq!(key_route(false, false, false, &key(Named::Enter)), KeyRoute { deliver: false, consume: false });
    // a screen up, nothing focused (the HUD in play): the screen sees it, the game's hot keys still work
    assert_eq!(key_route(true, false, false, &key(Named::F3)), deliver_only);
    assert_eq!(key_route(true, false, false, &typed), deliver_only);
    // a focused text input: typing and Enter are the input's
    assert_eq!(key_route(true, true, false, &typed), both);
    assert_eq!(key_route(true, true, false, &key(Named::Enter)), both);
    assert_eq!(key_route(true, true, false, &key(Named::Backspace)), both);
    // Escape still reaches the toolkit's form (its cancel), and the window's focus is everyone's
    assert_eq!(key_route(true, true, false, &key(Named::Escape)), deliver_only);
    assert_eq!(key_route(true, true, false, &focus), deliver_only);
    // a model-backed screen on top (no toolkit form under it): every key is its own, Escape too; not the window's
    assert_eq!(key_route(true, false, true, &key(Named::F3)), both);
    assert_eq!(key_route(true, false, true, &key(Named::Escape)), both);
    assert_eq!(key_route(true, false, true, &typed), both);
    assert_eq!(key_route(true, false, true, &focus), deliver_only);
}

#[test]
fn the_model_backed_screens_and_the_others() {
    use ScreenId::*;
    let backed = [
        MainMenu,
        GameTools,
        SinglePlayer,
        Campaign,
        CustomCampaign,
        CampaignScenario,
        ScenarioIntro,
        CivChoice,
        CivBuilder,
        CivName,
        CivSave,
        CivLoad,
        RandomMap,
        Settings,
        CampaignEditor,
        LoadSave,
        InGameLoad,
        ScenarioPicker,
        SaveGame,
        ChatLog,
        PauseMenu,
        ChatInput,
        DebugSound,
        Diplomacy,
        Splash,
        PostGame,
        ModalDialog,
    ];
    for screen in ALL_SCREENS {
        assert_eq!(screen.is_model_backed(), backed.contains(&screen), "{screen:?}");
    }
    assert!(!creates_toolkit_form(FORM_GAME_TOOLS));
    assert!(!creates_toolkit_form(FORM_MAIN_MENU));
    assert!(!creates_toolkit_form(FORM_SINGLE_PLAYER));
    assert!(!creates_toolkit_form(FORM_CAMPAIGN) && !creates_toolkit_form(FORM_CUSTOM_CAMPAIGN));
    assert!(!creates_toolkit_form(FORM_CAMPAIGN_SCENARIO) && !creates_toolkit_form(FORM_SCENARIO_INTRO));
    assert!(!creates_toolkit_form(FORM_CIV_CHOICE) && !creates_toolkit_form(FORM_CIV_BUILDER));
    assert!(!creates_toolkit_form(FORM_CIV_LOAD) && !creates_toolkit_form(FORM_SETTINGS));
    assert!(!creates_toolkit_form(FORM_CAMPAIGN_EDITOR));
    assert!(!creates_toolkit_form(FORM_PAUSE_MENU) && !creates_toolkit_form(FORM_CHAT_LOG));
    assert!(!creates_toolkit_form(FORM_CHAT_INPUT) && !creates_toolkit_form(FORM_DIPLOMACY));
    assert!(!creates_toolkit_form(FORM_SPLASH));
    assert!(!creates_toolkit_form(FORM_MODAL_DIALOG));
    assert!(row_music(ModalDialog).is_empty());
    assert!(creates_toolkit_form(FORM_MAIN_GAME));
}

#[test]
fn nav_events_queued_from_a_callback_follow_the_existing_events() {
    queue_nav_event(0);
    queue_nav_event(7);
    queue_nav_event(11);
    let mut seen = Vec::new();
    dispatch_nav_events(|event| {
        seen.push(event);
        if event == 7 {
            queue_nav_event(23);
        }
    });
    assert_eq!(seen, [7, 11, 23]);
    dispatch_nav_events(|_| panic!("already delivered"));
}

#[test]
fn a_model_backed_screens_requests_queue_in_order() {
    // a toolkit form's switch is posted with its form; a model-backed screen's waits on the queue
    assert!(!request_screen(FORM_MAIN_GAME, false));
    assert!(request_screen(FORM_CAMPAIGN, false));
    assert!(request_screen(FORM_CUSTOM_CAMPAIGN, true));
    assert_eq!(take_screen_request(), Some((FORM_CAMPAIGN, false)));
    assert_eq!(take_screen_request(), Some((FORM_CUSTOM_CAMPAIGN, true)));
    assert_eq!(take_screen_request(), None);
}

#[test]
fn a_model_backed_screens_hot_keys_are_its_forms() {
    use iced_core::keyboard::{key::Named, Event as K, Key, Location, Modifiers};
    let released = |key: Key, modifiers: Modifiers| {
        Event::Keyboard(K::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key: iced_core::keyboard::key::Physical::Unidentified(
                iced_core::keyboard::key::NativeCode::Unidentified,
            ),
            location: Location::Standard,
            modifiers,
        })
    };
    let d = || Key::Character("d".into());
    let dump = |code| Some(actions::ScreenAction::Menu(actions::MenuAction::MainGameEvent(code)));
    // the main menu's media dump on the key's release, Ctrl+D the loaded media, Ctrl+Shift+D all of it
    assert_eq!(
        hot_key_action(ScreenId::MainMenu, &released(d(), Modifiers::CTRL), false),
        dump(crate::screens::main_game::EE_SCREENS_MG_DUMP_MEDIA)
    );
    assert_eq!(
        hot_key_action(
            ScreenId::MainMenu,
            &released(Key::Character("D".into()), Modifiers::CTRL | Modifiers::SHIFT),
            false
        ),
        dump(crate::screens::main_game::EE_SCREENS_MG_DUMP_MEDIA_ALL)
    );
    // D alone, another key, a press, another screen: none
    assert_eq!(hot_key_action(ScreenId::MainMenu, &released(d(), Modifiers::empty()), false), None);
    assert_eq!(hot_key_action(ScreenId::MainMenu, &released(Key::Named(Named::Escape), Modifiers::CTRL), false), None);
    assert_eq!(hot_key_action(ScreenId::GameTools, &released(d(), Modifiers::CTRL), false), None);
}

#[test]
fn the_screens_clipboard_reads_the_paste_and_keeps_the_copy() {
    use iced_core::clipboard::{Clipboard, Kind};
    let mut clipboard = MailboxClipboard { pasted: Some("pasted".into()), copied: None };
    assert_eq!(clipboard.read(Kind::Standard).as_deref(), Some("pasted"));
    assert_eq!(clipboard.read(Kind::Primary), None);
    clipboard.write(Kind::Standard, "copied".into());
    clipboard.write(Kind::Primary, "ignored".into());
    assert_eq!(clipboard.copied.as_deref(), Some("copied"));
}

#[test]
fn the_hud_and_the_editors_pass_clicks_through() {
    for screen in [ScreenId::Hud, ScreenId::ScenarioEditor, ScreenId::EditorTriggers, ScreenId::EditorSubscreens] {
        assert!(screen.passes_through(), "{screen:?}");
    }
    for screen in [ScreenId::PauseMenu, ScreenId::MainMenu, ScreenId::Diplomacy] {
        assert!(!screen.passes_through(), "{screen:?}");
    }
    assert_eq!(ScreenId::CivSave.layer(), ScreenId::CivBuilder.layer());
    assert_ne!(ScreenId::LoadSave.layer(), ScreenId::ScenarioPicker.layer());
    assert_ne!(ScreenId::InGameLoad.layer(), ScreenId::LoadSave.layer());
    assert_eq!(ScreenId::from_form(FORM_IN_GAME_LOAD), Some(ScreenId::InGameLoad));
    assert_eq!(ScreenId::InGameLoad.toolkit_form(), Some(FORM_IN_GAME_LOAD));
    assert_eq!(ScreenId::from_form(FORM_MODAL_DIALOG), Some(ScreenId::ModalDialog));
    assert_eq!(ScreenId::ModalDialog.toolkit_form(), Some(FORM_MODAL_DIALOG));
}

#[test]
fn menus_draw_over_a_cleared_backdrop_and_in_game_screens_over_the_frame() {
    use ee_iced::overlay::Backdrop;
    let clear = Backdrop::Clear(iced_core::Color::BLACK);
    for menu in [ScreenId::MainMenu, ScreenId::SinglePlayer, ScreenId::RandomMap, ScreenId::Settings] {
        assert_eq!(menu.backdrop(), clear, "{menu:?}");
    }
    for over_the_game in [
        ScreenId::Hud,
        ScreenId::PauseMenu,
        ScreenId::ChatInput,
        ScreenId::DebugSound,
        ScreenId::ChatLog,
        ScreenId::Diplomacy,
        ScreenId::ScenarioEditor,
        ScreenId::EditorSubscreens,
        ScreenId::EditorTriggers,
    ] {
        assert_eq!(over_the_game.backdrop(), Backdrop::Keep, "{over_the_game:?}");
    }
}

#[test]
fn every_screen_with_a_full_screen_background_preloads_it() {
    assert_eq!(main_menu::Assets::synthetic().preload_images().len(), 1);
    assert_eq!(single_player::Assets::synthetic().preload_images().len(), 1);
    assert_eq!(random_map::Assets::synthetic().preload_images().len(), 1);
    assert_eq!(post_game::Assets::synthetic().preload_images().len(), 2);
}

#[test]
fn screen_action_click_sound_classification() {
    use super::actions::{InGameAction, LobbyAction, MenuAction};
    assert!(ScreenAction::Menu(MenuAction::Event(1)).plays_click_sound());
    use crate::screens::settings_model::SettingsAct;
    let settings_action = |control, act| ScreenAction::Menu(MenuAction::Settings(settings::Action::new(control, act)));
    assert!(settings_action(18, SettingsAct::Click).plays_click_sound());
    assert!(ScreenAction::InGame(InGameAction::PauseMenuEvent(1)).plays_click_sound());
    assert!(ScreenAction::Menu(MenuAction::SaveLoadEvent(1)).plays_click_sound());
    assert!(!ScreenAction::Menu(MenuAction::SetEditText { control: 1, text: "hi".into() }).plays_click_sound());
    assert!(!settings_action(settings::CTL_MUSIC_VOLUME, SettingsAct::Range(50)).plays_click_sound());
    assert!(!ScreenAction::Menu(MenuAction::ListSelect { form: 1, control: 1, line: 0 }).plays_click_sound());
    assert!(!ScreenAction::PlaySound(theme::BUTTON_DOWN_SOUND).plays_click_sound());
    assert!(ScreenAction::Lobby(LobbyAction::WonInternet(won_internet::Action::RefreshGames)).plays_click_sound());
    assert!(ScreenAction::Lobby(LobbyAction::WonDialogs(won_dialogs::Action::DismissDialog)).plays_click_sound());
    assert!(ScreenAction::Lobby(LobbyAction::WonStaging(won_staging::Action::LaunchGame)).plays_click_sound());
    assert!(
        !ScreenAction::Lobby(LobbyAction::WonStaging(won_staging::Action::SendChat("hi".into()))).plays_click_sound()
    );
}

#[test]
fn first_keystroke_after_clicking_text_input_does_not_fire_game_hotkey() {
    use iced_core::keyboard::{self, key, Key, Location, Modifiers};
    use iced_core::mouse;

    let input_bounds = vec![Rectangle { x: 100.0, y: 200.0, width: 240.0, height: 28.0 }];
    let mut text_focused = false;

    let hotkey_a = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character("a".into()),
        modified_key: Key::Character("a".into()),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("a".into()),
        repeat: false,
    });

    // Before clicking the text input, pressing 'a' is NOT consumed (game hotkey fires).
    let before = key_route(true, text_focused, false, &hotkey_a);
    assert!(!before.consume);

    // Clicking inside the text input updates `text_focused` synchronously before the next frame draws.
    let click = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    update_focus_on_mouse(&click, Point::new(150.0, 214.0), &input_bounds, &mut text_focused);
    assert!(text_focused, "clicking inside text input must focus synchronously");

    // The very first keystroke in the same frame MUST be consumed so it does not fire a game hotkey!
    let first_key = key_route(true, text_focused, false, &hotkey_a);
    assert!(first_key.deliver && first_key.consume, "first keystroke must be consumed by text input");

    // Clicking outside the text input clears `text_focused` synchronously so hotkeys resume.
    update_focus_on_mouse(&click, Point::new(10.0, 10.0), &input_bounds, &mut text_focused);
    assert!(!text_focused);
    assert!(!key_route(true, text_focused, false, &hotkey_a).consume);
}

#[test]
fn probed_editor_state_reports_rendered_tab_and_trigger_sub_independently_of_toolkit() {
    use ee_iced::probe::probe;
    use iced_core::{Pixels, Size};

    struct StubEditorHost;
    impl scenario_editor::ScenarioEditorHost for StubEditorHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn active_tab_index(&mut self) -> usize {
            0
        }
    }
    impl editor_subscreens::EditorSubscreensHost for StubEditorHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn active_tab_index(&mut self) -> usize {
            5
        }
    }
    impl editor_triggers::EditorTriggersHost for StubEditorHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn load_status(&mut self) -> String {
            String::new()
        }
        fn ui_hidden(&mut self) -> bool {
            false
        }
    }

    let solid = |w: u32, h: u32| ee_iced::Rgba { width: w, height: h, pixels: vec![128; (w * h * 4) as usize] };
    let chrome = scenario_editor::EditorChromeAssets::from_textures(&solid(16, 16), &solid(256, 256), &solid(256, 256));
    let size = Size::new(1024.0, 768.0);
    let mut renderer = iced_tiny_skia::Renderer::new(theme::sans(iced_core::font::Weight::Normal), Pixels(14.0));
    let mut host = StubEditorHost;

    // ScenarioEditor Map (tab 0) and Terrain (tab 2) — probed directly from rendered widget tree.
    let mut se_snap = scenario_editor::Snapshot::read(&mut host);
    se_snap.active_tab = scenario_editor::EditorTab::Map;
    let se_map =
        scenario_editor::ScenarioEditorScreen::new(scenario_editor::Assets { chrome: chrome.clone() }, se_snap.clone());
    let probed_map = probe(se_map.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer);
    assert_eq!(probed_editor_state(&probed_map), Some((0, -1)));

    se_snap.active_tab = scenario_editor::EditorTab::Terrain;
    let se_terrain =
        scenario_editor::ScenarioEditorScreen::new(scenario_editor::Assets { chrome: chrome.clone() }, se_snap);
    let probed_terrain = probe(se_terrain.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer);
    assert_eq!(probed_editor_state(&probed_terrain), Some((2, -1)));

    // EditorSubscreens Players (tab 5).
    let mut esub_snap = editor_subscreens::Snapshot::read(&mut host);
    esub_snap.active_subscreen = editor_subscreens::SubscreenKind::Players;
    let esub = editor_subscreens::EditorSubscreensScreen::new(
        editor_subscreens::Assets { full_bg: chrome.panel_bg.clone(), chrome: chrome.clone() },
        esub_snap,
    );
    let probed_players = probe(esub.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer);
    assert_eq!(probed_editor_state(&probed_players), Some((5, -1)));

    // EditorTriggers: empty Triggers (4, 0), Conditions with entry (4, 1), Effects (4, 2), Objects (4, 3), Areas (4, 4).
    let mut et_snap = editor_triggers::Snapshot::read(&mut host);
    et_snap.active_sub = editor_triggers::TriggerSubScreen::Triggers;
    et_snap.has_live_entries = false;
    et_snap.selected_entry = None;
    let et_trig =
        editor_triggers::EditorTriggersScreen::new(editor_triggers::Assets { chrome: chrome.clone() }, et_snap.clone());
    let probed_et_trig = probe(et_trig.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer);
    assert_eq!(probed_editor_state(&probed_et_trig), Some((4, 0)));

    et_snap.has_live_entries = true;
    et_snap.selected_entry = Some(1);
    for (sub, expected_sub) in [
        (editor_triggers::TriggerSubScreen::Conditions, 1),
        (editor_triggers::TriggerSubScreen::Effects, 2),
        (editor_triggers::TriggerSubScreen::Objects, 3),
        (editor_triggers::TriggerSubScreen::Areas, 4),
    ] {
        let mut s = et_snap.clone();
        s.active_sub = sub;
        s.condition_type = editor_triggers::ConditionType::PlayerAttribute;
        let et = editor_triggers::EditorTriggersScreen::new(editor_triggers::Assets { chrome: chrome.clone() }, s);
        let probed = probe(et.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer);
        assert_eq!(
            probed_editor_state(&probed),
            Some((4, expected_sub)),
            "expected iced probe to report (4, {expected_sub}) for {sub:?}"
        );
    }

    // Non-editor screen (MainMenu) reports None.
    let menu = main_menu::MainMenu::new(main_menu::Assets::synthetic(), main_menu::Texts::default());
    let probed_menu = probe(menu.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer);
    assert_eq!(probed_editor_state(&probed_menu), None);
}

#[test]
fn render_time_font_audit_rejects_unknown_families_and_passes_real_screens() {
    use ee_iced::{audit_rendered_fonts, FontAuditRenderer};
    use iced_core::{Font, Pixels, Size, Theme};

    type AuditR = FontAuditRenderer<iced_tiny_skia::Renderer>;

    let _guard = font_test_lock();
    theme::load_runtime_fonts_for_locale(None).expect("no CJK locale");

    let size = Size::new(1024.0, 768.0);
    let make_inner = || iced_tiny_skia::Renderer::new(theme::sans(iced_core::font::Weight::Normal), Pixels(14.0));

    // 1. Rendering a widget with an unknown / host-only family MUST fail the render-time audit.
    for bad in ["NoSuchFontFamily", "Arial"] {
        let bad_el: iced_core::Element<'_, (), Theme, AuditR> =
            iced_widget::text("Bad font").font(Font::with_name(bad)).size(14.0).into();
        let err = audit_rendered_fonts(bad_el, size, make_inner())
            .expect_err(&format!("rendering with {bad:?} must fail render-time font audit"));
        assert!(err.iter().any(|e| e.contains(bad)), "expected {bad:?} in {err:?}");
    }

    // 2. Real iced screens must pass with 100% compiled-in families.
    let menu = main_menu::MainMenu::new(main_menu::Assets::synthetic(), main_menu::Texts::default());
    let menu_fonts = audit_rendered_fonts(menu.view::<AuditR>(size), size, make_inner())
        .expect("MainMenu must use only built-in font families");
    assert!(!menu_fonts.is_empty(), "MainMenu must render at least one text widget");

    let sp = single_player::SinglePlayer::new(single_player::Assets::synthetic(), single_player::Texts::default());
    let sp_fonts = audit_rendered_fonts(sp.view::<AuditR>(size), size, make_inner())
        .expect("SinglePlayer must use only built-in font families");
    assert!(!sp_fonts.is_empty(), "SinglePlayer must render at least one text widget");

    let solid = |w: u32, h: u32| ee_iced::Rgba { width: w, height: h, pixels: vec![128; (w * h * 4) as usize] };
    let chrome = scenario_editor::EditorChromeAssets::from_textures(&solid(16, 16), &solid(256, 256), &solid(256, 256));

    struct StubHost;
    impl scenario_editor::ScenarioEditorHost for StubHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn label_text(&mut self, _control: u32) -> String {
            "Sample".into()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            vec!["Item 1".into()]
        }
        fn active_tab_index(&mut self) -> usize {
            2
        }
    }
    impl editor_subscreens::EditorSubscreensHost for StubHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn label_text(&mut self, _control: u32) -> String {
            "Sample".into()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            vec!["Item 1".into()]
        }
        fn active_tab_index(&mut self) -> usize {
            5
        }
    }
    impl editor_triggers::EditorTriggersHost for StubHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn load_status(&mut self) -> String {
            "Sample".into()
        }
        fn ui_hidden(&mut self) -> bool {
            true
        }
    }

    let mut host = StubHost;
    let se_snap = scenario_editor::Snapshot::read(&mut host);
    let se = scenario_editor::ScenarioEditorScreen::new(scenario_editor::Assets { chrome: chrome.clone() }, se_snap);
    let se_fonts = audit_rendered_fonts(se.view::<AuditR>(size), size, make_inner())
        .expect("ScenarioEditorScreen must use only built-in font families");
    assert!(!se_fonts.is_empty());

    let mut esub_snap = editor_subscreens::Snapshot::read(&mut host);
    esub_snap.active_subscreen = editor_subscreens::SubscreenKind::Players;
    let esub = editor_subscreens::EditorSubscreensScreen::new(
        editor_subscreens::Assets { full_bg: chrome.panel_bg.clone(), chrome: chrome.clone() },
        esub_snap,
    );
    let esub_fonts = audit_rendered_fonts(esub.view::<AuditR>(size), size, make_inner())
        .expect("EditorSubscreensScreen must use only built-in font families");
    assert!(!esub_fonts.is_empty());

    let mut et_snap = editor_triggers::Snapshot::read(&mut host);
    et_snap.ui_hidden = false;
    et_snap.active_sub = editor_triggers::TriggerSubScreen::Conditions;
    et_snap.has_live_entries = true;
    et_snap.selected_entry = Some(1);
    et_snap.condition_type = editor_triggers::ConditionType::PlayerAttribute;
    let et = editor_triggers::EditorTriggersScreen::new(editor_triggers::Assets { chrome }, et_snap);
    let et_fonts = audit_rendered_fonts(et.view::<AuditR>(size), size, make_inner())
        .expect("EditorTriggersScreen must use only built-in font families");
    assert!(!et_fonts.is_empty());
}

#[test]
fn every_iced_screen_string_id_resolves_in_real_string_table() {
    struct RealStringHost {
        seen: BTreeSet<u32>,
        missing: Vec<u32>,
        active_tab: usize,
    }

    impl RealStringHost {
        fn new() -> Self {
            Self { seen: BTreeSet::new(), missing: Vec::new(), active_tab: 0 }
        }

        fn resolve(&mut self, id: u32) -> String {
            self.seen.insert(id);
            let text = u16::try_from(id).ok().and_then(ee_base::util::strings::resource_string);
            match text {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => {
                    self.missing.push(id);
                    String::new()
                }
            }
        }
    }

    impl scenario_editor::ScenarioEditorHost for RealStringHost {
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn list_selection(&mut self, _control: u32) -> Option<usize> {
            None
        }
        fn is_checked(&mut self, _control: u32) -> bool {
            false
        }
        fn active_tab_index(&mut self) -> usize {
            self.active_tab
        }
    }

    impl editor_subscreens::EditorSubscreensHost for RealStringHost {
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn active_tab_index(&mut self) -> usize {
            self.active_tab
        }
    }

    impl editor_triggers::EditorTriggersHost for RealStringHost {
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn load_status(&mut self) -> String {
            String::new()
        }
        fn ui_hidden(&mut self) -> bool {
            false
        }
    }

    impl campaign_editor::CampaignEditorUiHost for RealStringHost {
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn edit_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn list_selected(&mut self, _control: u32) -> Option<usize> {
            None
        }
        fn combo_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn combo_selected(&mut self, _control: u32) -> Option<usize> {
            None
        }
        fn is_unlocked(&mut self) -> bool {
            false
        }
    }

    impl civ_choice::CivChoiceUiHost for RealStringHost {
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn civ_list(&mut self) -> (Vec<Vec<u8>>, Option<usize>) {
            (Vec::new(), None)
        }
        fn stats_list(&mut self) -> Vec<Vec<u8>> {
            Vec::new()
        }
        fn is_power_level(&mut self, _level: u32) -> bool {
            false
        }
        fn is_visible(&mut self, _control: u32) -> bool {
            false
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
    }

    impl civ_builder::CivUiHost for RealStringHost {
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn label_text(&mut self, _form: u32, _control: u32) -> String {
            String::new()
        }
        fn edit_text(&mut self, _form: u32, _control: u32) -> String {
            String::new()
        }
        fn is_visible(&mut self, _form: u32, _control: u32) -> bool {
            false
        }
        fn upgrade_list_lines(&mut self, _form: u32, _control: u32) -> (Vec<Vec<u8>>, Option<u32>, bool) {
            (Vec::new(), None, false)
        }
        fn is_power_level(&mut self, _level: u32) -> bool {
            false
        }
        fn file_list(&mut self, _form: u32, _control: u32) -> (Vec<String>, Option<usize>) {
            (Vec::new(), None)
        }
        fn is_locked(&mut self) -> bool {
            false
        }
    }

    impl hud::HudHost for RealStringHost {
        fn form_size(&mut self) -> (f32, f32) {
            (1024.0, 768.0)
        }
        fn background_state(&mut self, _bg: &hud::BgDef) -> Option<(bool, [f32; 4])> {
            None
        }
        fn string(&mut self, id: u32) -> String {
            self.resolve(id)
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn is_visible(&mut self, _control: &hud::ControlDef) -> bool {
            true
        }
        fn control_rect(&mut self, _control: &hud::ControlDef) -> Option<[f32; 4]> {
            None
        }
        fn status_bar(&mut self, _control: u32) -> Option<(i32, i32)> {
            None
        }
        fn control_help_id(&mut self, control: u32) -> u32 {
            match control {
                hud::CTL_DIPLOMACY => hud::IDS_HELP_DIPLOMACY,
                hud::CTL_CHAT => hud::IDS_HELP_CHAT,
                hud::CTL_OPTIONS => hud::IDS_HELP_OPTIONS,
                hud::CTL_CIV_BUILDER => hud::IDS_HELP_CIV_BUILDER,
                hud::CTL_BRIEFING => hud::IDS_HELP_BRIEFING,
                hud::CTL_PREV_MESSAGES => hud::IDS_HELP_PREV_MESSAGES,
                _ => 0,
            }
        }
        fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> hud::MinimapSnapshot {
            hud::MinimapSnapshot::default()
        }
    }

    impl crate::screens::post_game::PostGameHost for RealStringHost {
        fn call(&mut self, _op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
            0
        }
        fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
            if which == crate::screens::menus::EE_SCREENS_TEXT_STRING {
                Some(self.resolve(arg).into_bytes())
            } else {
                None
            }
        }
        fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
            0
        }
        fn history(&mut self) -> crate::screens::post_game::EeScreensPgsHistory {
            crate::screens::post_game::EeScreensPgsHistory {
                records: 0,
                start_time: 0,
                end_time: 0,
                current_record: -1,
                tile_count: 0,
                victory_enabled: false,
                is_scenario: false,
                is_campaign: false,
                current_slot: 0,
                levels: [0; 5],
            }
        }
        fn series(&mut self, _: u32, _: u32) -> Vec<ee_sim::units::player_stats::EeUnitsStatPoint> {
            unreachable!("records == 0")
        }
        fn record(&mut self, _index: u32) -> crate::screens::post_game::EeScreensPgsRecord {
            unreachable!("records == 0")
        }
    }

    impl crate::screens::menus::MenuHost for RealStringHost {
        fn push(&mut self, _form: u32) {}
        fn pop(&mut self) {}
        fn switch_to(&mut self, _form: u32) {}
        fn set_open_event(&mut self, _form: u32, _event: u32) {}
        fn edit_text(&mut self, _control: u32) -> Vec<u8> {
            Vec::new()
        }
        fn set_edit_text(&mut self, _control: u32, _text: &[u8]) {}
        fn set_close_event(&mut self, _form: u32, _event: u32) {}
        fn open_form(&mut self, _form: u32) {}
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
        fn string_checked(&mut self, id: u32) -> Option<Vec<u8>> {
            let s = self.resolve(id);
            (!s.is_empty()).then(|| s.into_bytes())
        }
        fn message(&mut self, _text: &[u8], _last: bool) {}
        fn text(&mut self, _which: u32, _arg: u32) -> Vec<u8> {
            Vec::new()
        }
        fn set_campaign(&mut self, _which: u32, _text: &[u8]) {}
        fn campaign_info(&mut self, _name: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            None
        }
        fn set_player_name(&mut self, _name: &[u8]) {}
        fn call_with(&mut self, _op: u32, _arg: u32) {}
        fn lobby_fill(
            &mut self,
            _slots: &[crate::screens::single_player::EeScreensSinglePlayerSlot; 16],
            _h: &[u8],
            _c: &[u8],
        ) {
        }
        fn start_local_server(&mut self, _human: &[u8]) {}
    }

    impl crate::screens::scenario_screens::ScenarioHost for RealStringHost {
        fn call(&mut self, _form: u32, _op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
            0
        }
        fn text(&mut self, _form: u32, _which: u32, _arg: u32) -> Vec<u8> {
            Vec::new()
        }
        fn put_text(&mut self, _form: u32, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
            0
        }
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
        fn combo_selection(&mut self, _form: u32, _control: u32) -> u32 {
            0
        }
    }

    impl crate::screens::chat::ChatHost for RealStringHost {
        fn call(&mut self, _op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
            0
        }
        fn text(&mut self, _which: u32, _arg: u32) -> Vec<u8> {
            Vec::new()
        }
        fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) {}
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
    }

    impl crate::screens::diplomacy::DiplomacyHost for RealStringHost {
        fn call(&mut self, _op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
            0
        }
        fn player(&mut self, _index: u32) -> Option<crate::screens::diplomacy::EeScreensDiplomacyPlayer> {
            None
        }
        fn text(&mut self, _which: u32, _arg: u32) -> Vec<u8> {
            Vec::new()
        }
        fn set_label(&mut self, _control: u32, _text: &[u8]) {}
        fn label_number(&mut self, _control: u32) -> i32 {
            0
        }
        fn tribute(&mut self, _control: u32) -> i32 {
            0
        }
        fn set_tribute(&mut self, _control: u32, _amount: i32) {}
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
        fn pay_tribute(&mut self, _to: u32, _amounts: [u32; 5]) {}
    }

    impl crate::screens::main_game_options::OptionsHost for RealStringHost {
        fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
            // Return 1 for paused/editor-test queries so pause_menu resolves IDS_UNPAUSE / IDS_RETURN_TO_EDITOR.
            if op == crate::screens::main_game_options::EE_SCREENS_GAME_GO_USER_PAUSED
                || op == crate::screens::save_load::EE_SCREENS_GAME_IN_EDITOR
            {
                1
            } else {
                0
            }
        }
        fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) {}
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
    }

    impl crate::screens::lobby_form::LobbyHost for RealStringHost {
        fn call(&mut self, _form: u32, op: u32, a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
            if op == crate::screens::lobby_form::EE_SCREENS_GAME_LE_RULE
                && a == crate::screens::lobby_form::EE_SCREENS_LE_RULE_EPOCH_TITLE
            {
                30145
            } else {
                0
            }
        }
        fn text(&mut self, _form: u32, _which: u32, _arg: u32) -> Vec<u8> {
            Vec::new()
        }
        fn text_checked(&mut self, _form: u32, _which: u32, _arg: u32) -> Option<Vec<u8>> {
            None
        }
        fn put_text(&mut self, _form: u32, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
            0
        }
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
        fn selection(&mut self, _form: u32, _control: u32) -> (bool, u32) {
            (false, 0)
        }
        fn player(&mut self, _source: u32, _index: u32) -> crate::screens::lobby_form::LobbyPlayer {
            crate::screens::lobby_form::LobbyPlayer::default()
        }
        fn put_player(&mut self, _source: u32, _index: u32, _player: &crate::screens::lobby_form::LobbyPlayer) {}
        fn options(&mut self, _source: u32) -> crate::screens::lobby_form::EeScreensLobbyOptionsRecord {
            crate::screens::lobby_form::EeScreensLobbyOptionsRecord::default()
        }
    }

    impl crate::screens::settings_form::SettingsHost for RealStringHost {
        fn group(&mut self, _form: Option<u32>, _group: u32, _enable: bool) {}
        fn background(&mut self, _form: Option<u32>, _id: u32, _visible: bool) {}
        fn checkbox(&mut self, _control: u32) -> bool {
            false
        }
        fn set_checkbox(&mut self, _control: u32, _checked: bool) {}
        fn radio(&mut self, _control: u32) -> bool {
            false
        }
        fn check_radio(&mut self, _control: u32) {}
        fn range(&mut self, _control: u32) -> i32 {
            0
        }
        fn set_range(&mut self, _control: u32, _value: i32) {}
        fn entity_range(&mut self) -> i32 {
            0
        }
        fn combo_selection(&mut self, _control: u32) -> (i32, u32) {
            (0, 0)
        }
        fn list_selection(&mut self, _control: u32) -> (i32, u32) {
            (0, 0)
        }
        fn combo_select(&mut self, _control: u32, _line: u32) {}
        fn list_select(&mut self, _control: u32, _line: u32) {}
        fn combo_clear(&mut self, _control: u32) {}
        fn list_clear(&mut self, _control: u32) {}
        fn combo_append(&mut self, _control: u32, _text: &[u8]) {}
        fn combo_insert(&mut self, _control: u32, _line: u32, _text: &[u8]) {}
        fn list_append(&mut self, _control: u32, _text: &[u8]) {}
        fn combo_data(&mut self, _control: u32, _line: u32) -> Vec<u8> {
            Vec::new()
        }
        fn list_data(&mut self, _control: u32, _line: u32) -> Vec<u8> {
            Vec::new()
        }
        fn release_mouse(&mut self, _control: u32) {}
        fn show(&mut self, _control: u32, _mode: u32) {}
        fn label_number(&mut self, _control: u32, _value: i32) {}
        fn entity_id(&mut self) -> Option<u32> {
            None
        }
        fn control_id(&mut self, _control: u32) -> u32 {
            0
        }
        fn trigger(&mut self, _control: u32, _trigger: u32, _event: u32) {}
        fn slider_label(&mut self, _slider: u32, _label: u32, _off: Option<u32>) {}
        fn music_file(&mut self) -> Vec<u8> {
            Vec::new()
        }
        fn set_music_file(&mut self, _text: &[u8]) {}
        fn string(&mut self, id: u32) -> Vec<u8> {
            self.resolve(id).into_bytes()
        }
        fn question(&mut self, _text: &[u8]) {}
        fn pop(&mut self) {}
        fn call(&mut self, _op: u32) {}
        fn call_with(&mut self, _op: u32, _a: u32, _b: u32) -> u32 {
            0
        }
        fn settings(&mut self, _defaults: bool) -> crate::screens::settings_form::EeScreensSettingsRecord {
            crate::screens::settings_form::EeScreensSettingsRecord::default()
        }
        fn put_settings(&mut self, _settings: &crate::screens::settings_form::EeScreensSettingsRecord) {}
        fn text(&mut self, _which: u32, _arg: u32) -> Vec<u8> {
            Vec::new()
        }
        fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) {}
        fn modes(&mut self, _rasterizer: u32, _screen: u32) -> Vec<crate::screens::settings::EeScreensVideoMode> {
            Vec::new()
        }
        fn current_mode(&mut self, _screen: u32) -> crate::screens::settings::EeScreensVideoMode {
            crate::screens::settings::EeScreensVideoMode::default()
        }
        fn game_size(&mut self, _percent: u32, _windowed: bool) -> (u32, u32) {
            (1024, 768)
        }
    }

    impl splash::SplashUiHost for RealStringHost {
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn is_visible(&mut self, _control: u32) -> bool {
            false
        }
        fn status_bar(&mut self, _control: u32) -> (i32, i32) {
            (0, 100)
        }
        fn bar_color(&mut self, _control: u32) -> [u8; 3] {
            [0; 3]
        }
    }

    let mut host = RealStringHost::new();

    // Runtime Snapshot::read / Texts::read across the iced screens:
    // 1. Scenario Editor main shell (all 7 form tabs + EDITOR_TABS & TOOLBAR_BUTTONS help strings)
    for tab in 0..7 {
        host.active_tab = tab;
        let _ = scenario_editor::Snapshot::read(&mut host);
    }
    for spec in crate::screens::editor_form::EDITOR_TABS {
        host.resolve(spec.help);
    }
    for spec in crate::screens::editor_form::TOOLBAR_BUTTONS {
        host.resolve(spec.help);
    }

    // 2. Scenario Editor sub-screens (Map, Players, Areas, Instructions, Groups, Tech)
    for tab in 0..7 {
        host.active_tab = tab;
        let _ = editor_subscreens::Snapshot::read(&mut host);
    }

    // 3. Trigger Editor (Triggers, Conditions, Effects, Objects, Areas)
    let _ = editor_triggers::Snapshot::read(&mut host);

    // 4. Campaign Editor (all 22 string IDs including labels, buttons, and IDS_SE_MAP_NONE)
    let _ = campaign_editor::Snapshot::read(&mut host);

    // 5. Civ Choice
    let _ = civ_choice::Snapshot::read(&mut host);

    // 6. Civilization Builder (main form + Name / Save / Load dialogs)
    for form in [FORM_CIV_BUILDER, FORM_CIV_NAME, FORM_CIV_SAVE, FORM_CIV_LOAD] {
        let _ = civ_builder::Snapshot::read(&mut host, form);
    }

    // 7. In-game HUD (form 11 + all hover help IDs)
    let _ = hud::Snapshot::read(&mut host);
    for id in [
        hud::IDS_HELP_DIPLOMACY,
        hud::IDS_HELP_CHAT,
        hud::IDS_HELP_OPTIONS,
        hud::IDS_HELP_CIV_BUILDER,
        hud::IDS_HELP_BRIEFING,
        hud::IDS_HELP_PREV_MESSAGES,
        hud::IDS_HELP_CANCEL_MODE,
    ] {
        host.resolve(id);
    }

    // 8. Post-Game Statistics (all tabs, column headers, timeline series, and UI strings)
    let _ = post_game::Texts::read(&mut host);

    // 9-12. Campaign Selection, Campaign Scenario, Scenario Intro, Custom Campaign
    let _ = campaign::Texts::read(&mut host, &Default::default());
    let _ = campaign_scenario::Snapshot::read(&mut host);
    let _ = scenario_intro::Snapshot::read(&mut host);
    let _ = custom_campaign::Snapshot::localized(|id| host.resolve(id));

    // 13-16. In-game Chat Input, Chat Log, Diplomacy, Pause Menu
    let _ = chat_input::Snapshot::read(&mut host);
    let _ = chat_log::Texts::read(&mut host, b"", true);
    let _ = diplomacy::Snapshot::read(&mut host);
    // (the menu's open resolves its renamed buttons' strings: Unpause, Return to Editor)
    let state = std::sync::Mutex::new(crate::screens::main_game_options::MainGameOptions::new());
    crate::screens::main_game_options::dispatch(
        &mut host,
        &state,
        crate::screens::main_game_options::EE_SCREENS_GO_OPEN,
    );
    let _ = pause_menu::Texts::read(&mut host, &Default::default());

    // 17-25. Main Menu, Single Player, Game Tools, Random Map, Settings (menu + in-game),
    //        Save Game, Load Save, Scenario Picker, Splash
    let _ = main_menu::Texts::read(&mut host);
    let _ = single_player::Texts::read(&mut host);
    let _ = game_tools::Texts::read(&mut host);
    let _ = random_map::Snapshot::read(&mut host);
    let _ = settings::Texts::read(&mut host, false);
    let _ = settings::Texts::read(&mut host, true);
    let _ = save_game::Snapshot::localized(false, |id| host.resolve(id));
    for kind in [
        file_picker::FilePickerKind::LoadGame,
        file_picker::FilePickerKind::InGameLoad,
        file_picker::FilePickerKind::Scenario,
    ] {
        let _ = file_picker::Snapshot::localized(kind, |id| host.resolve(id));
    }
    let _ = splash::Snapshot::read(&mut host);

    // 26-29. WON / LAN screens (LobbyStrings key lookups: lan_lobby, won_internet, won_staging, won_dialogs)
    let lobby_keys = std::cell::RefCell::new(BTreeSet::new());
    {
        let record = |res: &str, name: &str| {
            // `won_staging::Texts::read` uses `(1..).map_while(...)` for numbered option lists.
            let trailing_num: Option<u32> = name
                .rfind(|c: char| !c.is_ascii_digit())
                .map(|idx| &name[idx + 1..])
                .filter(|s| !s.is_empty())
                .and_then(|s| s.parse().ok());
            if trailing_num.is_some_and(|n| n > 3) {
                return None;
            }
            lobby_keys.borrow_mut().insert((res.to_string(), name.to_string()));
            Some(format!("{res}.{name}"))
        };
        let _ = lan_lobby::Texts::read(record);
        let _ = won_internet::Texts::read(record);
        let _ = won_staging::Texts::read(record);
        let _ = won_dialogs::Texts::read(record);
    }
    let lobby_key_count = lobby_keys.borrow().len();
    assert!(lobby_key_count >= 100, "expected >= 100 WON/LAN lobby string keys, got {lobby_key_count}");

    // The developer-only sound panel's OK button and ten sound names.
    let _ = debug_sound::Texts::read(&mut host);

    // Static source scan across all screen modules (including view()/update()
    // as well as Snapshot::read/Texts::read): extract every `const IDS_*` / `const STR_*` numeric u32 / [u32; N]
    // and every numeric literal passed to `string(N)`, `tr(host, N)`, `read_str(host, N)`, `ctl_or_str(host, _, N)`.
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let iced_dir = manifest_dir.join("src/iced_ui");
    const NON_SCREEN_FILES: &[&str] = &[
        "mod.rs",
        "runtime.rs",
        "mailbox.rs",
        "nav.rs",
        "theme.rs",
        "toolkit_text.rs",
        "ui_db.rs",
        "golden.rs",
        "hud_model.rs",
    ];
    let mut static_ids = BTreeSet::new();
    let mut screen_files = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(&iced_dir).expect("read src/iced_ui").filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") || NON_SCREEN_FILES.contains(&name) {
            continue;
        }
        screen_files += 1;
        let src = std::fs::read_to_string(&path).expect("read screen source");
        let code = match src.find("#[cfg(test)]") {
            Some(idx) => &src[..idx],
            None => &src,
        };
        for line in code.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            // Strip trailing `//` comments on the line.
            let line_code = trimmed.split("//").next().unwrap_or("");
            // 1. `const IDS_*` or `const STR_*` (u32 or [u32; N])
            let is_id_const = (line_code.contains("const IDS_") || line_code.contains("const STR_"))
                && !line_code.contains("IDS_HELP_")
                && line_code.contains('=');
            if is_id_const || line_code.contains("const IDS_HELP_") {
                if let Some((_, rhs)) = line_code.split_once('=') {
                    for tok in rhs.split(|c: char| !c.is_ascii_digit()) {
                        if tok.len() >= 3 {
                            if let Ok(id) = tok.parse::<u32>() {
                                static_ids.insert(id);
                            }
                        }
                    }
                }
            }
            // 2. Direct numeric IDs in `.string(N)`, `tr(host, N)`, `read_str(host, N)`, `ctl_or_str(host, _, N)`
            for pat in [".string(", "tr(host, ", "read_str(host, "] {
                let mut rest = line_code;
                while let Some(pos) = rest.find(pat) {
                    let after = &rest[pos + pat.len()..];
                    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if digits.len() >= 3 {
                        if let Ok(id) = digits.parse::<u32>() {
                            static_ids.insert(id);
                        }
                    }
                    rest = after;
                }
            }
            let mut rest = line_code;
            while let Some(pos) = rest.find("ctl_or_str(") {
                let after = &rest[pos + "ctl_or_str(".len()..];
                if let Some(close) = after.find(')') {
                    let args: Vec<&str> = after[..close].split(',').collect();
                    if let Some(third) = args.get(2) {
                        let t = third.trim();
                        if t.len() >= 3 && t.chars().all(|c| c.is_ascii_digit()) {
                            if let Ok(id) = t.parse::<u32>() {
                                static_ids.insert(id);
                            }
                        }
                    }
                }
                rest = after;
            }
        }
    }
    assert_eq!(screen_files, 34, "expected all 34 screen modules");
    for &id in &static_ids {
        host.resolve(id);
    }

    assert!(host.seen.len() >= 350, "expected >= 350 resolved string IDs across all screens, got {}", host.seen.len());
    assert!(
        host.missing.is_empty(),
        "iced screens reference string table IDs missing from the real English string table: {:?}",
        host.missing
    );

    // Read `data/db/dbuicontrols.csv` directly from the repository (never SKIP).
    let csv_path = manifest_dir.join("../../data/db/dbuicontrols.csv");
    assert!(csv_path.is_file(), "expected repo dbuicontrols.csv at {}", csv_path.display());
    let csv = std::fs::read_to_string(&csv_path).expect("read repo data/db/dbuicontrols.csv");
    assert!(
        csv.contains("campaign_editor_form") && csv.contains(",30202,") && csv.contains(",7063,"),
        "dbuicontrols.csv at {} did not contain expected campaign_editor_form string IDs",
        csv_path.display()
    );
    eprintln!(
        "OK: resolved {} unique iced screen string IDs ({} static + runtime) across all screens ({} modules + {} WON/LAN keys) + verified {}",
        host.seen.len(),
        static_ids.len(),
        screen_files,
        lobby_key_count,
        csv_path.display()
    );
}

/// Scans `src` (with `#[cfg(test)]` and `//` comments stripped) for hardcoded alphabetic string literals passed
/// directly — or via `format!("...")`, `.into()`, `.to_string()`, `String::from("...")`, or `if/else` expressions —
/// to user-facing UI widget constructors (`text(...)`, `text_input(...)`, `checkbox(...)`, `label(...)`,
/// `make_label(...)`, `tk.button(...)`, `tk.combo(...)`, `flat_btn(...)`, `FlatButton::new(...)`,
/// `SkinnedButton::new(...)`, `SkinnedCheckbox::new(...)`, `PaletteItem::new(...)`).
fn find_hardcoded_ui_literals(src: &str) -> Vec<(usize, String)> {
    let code = match src.find("#[cfg(test)]") {
        Some(idx) => &src[..idx],
        None => src,
    };
    // Strip `//` line comments while preserving line count.
    let mut clean = String::with_capacity(code.len());
    for line in code.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("//") {
            clean.push_str(line);
        }
        clean.push('\n');
    }

    let bytes = clean.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let skip_ws = |mut i: usize| -> usize {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    // Reads a double-quoted string literal starting at `bytes[i] == b'"'`, returning `(literal, next_index)`.
    let read_str = |start: usize| -> Option<(String, usize)> {
        if start >= bytes.len() || bytes[start] != b'"' {
            return None;
        }
        let mut out = String::new();
        let mut chars = clean[start + 1..].char_indices();
        while let Some((offset, ch)) = chars.next() {
            match ch {
                '\\' => out.push(chars.next()?.1),
                '"' => return Some((out, start + offset + 2)),
                _ => out.push(ch),
            }
        }
        None
    };
    // Skips an optional turbofish `::<...>` before `(`.
    let skip_turbofish = |i: usize| -> usize {
        let i = skip_ws(i);
        if i + 3 <= bytes.len() && &bytes[i..i + 3] == b"::<" {
            let mut j = i + 3;
            let mut depth = 1i32;
            while j < bytes.len() && depth > 0 {
                match bytes[j] {
                    b'<' => depth += 1,
                    b'>' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            return skip_ws(j);
        }
        i
    };
    // Returns `(arg_end, next_after_comma_if_any)` for one top-level comma-separated argument inside `(...)`.
    let scan_arg = |mut i: usize| -> Option<(usize, Option<usize>)> {
        let mut depth = 0i32;
        while i < bytes.len() {
            match bytes[i] {
                b'"' => {
                    let (_, next) = read_str(i)?;
                    i = next;
                }
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    i += 1;
                }
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        return Some((i, None));
                    }
                    depth -= 1;
                    i += 1;
                }
                b',' if depth == 0 => return Some((i, Some(i + 1))),
                _ => i += 1,
            }
        }
        None
    };
    let has_words = |lit: &str| -> bool {
        // Ignore format placeholders `{...}` and non-alphabetic punctuation/symbols (`""`, `">>"`, `"+"`, `"-"`).
        let mut depth = 0i32;
        for c in lit.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ if depth == 0 && c.is_alphabetic() => return true,
                _ => {}
            }
        }
        false
    };
    // Extracts hardcoded user-facing literals from a caption argument slice `clean[start..end]`:
    // direct `"..."`, `"..." .into()` / `.to_string()`, `String::from("...")`, `format!("...", ...)`,
    // and branches inside `if ... { ... } else { ... }`.
    fn collect_caption_literals(
        clean: &str,
        start: usize,
        end: usize,
        read_str: &dyn Fn(usize) -> Option<(String, usize)>,
        bound: &std::collections::HashMap<String, String>,
        out: &mut Vec<(usize, String)>,
    ) {
        let bytes = clean.as_bytes();
        let mut i = start;
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end {
            return;
        }
        // Direct string literal (including `"foo".into()`, `"foo".to_string()`, etc.)
        if bytes[i] == b'"' {
            if let Some((lit, _)) = read_str(i) {
                out.push((i, lit));
            }
            return;
        }
        let rest = &clean[i..end];
        // `format!("...", ...)` or `String::from("...")`
        for prefix in ["format!", "String::from", "Cow::Borrowed"] {
            if let Some(after_prefix) = rest.strip_prefix(prefix) {
                let mut p = i + prefix.len();
                let _ = after_prefix;
                while p < end && bytes[p].is_ascii_whitespace() {
                    p += 1;
                }
                if p < end && bytes[p] == b'(' {
                    p += 1;
                    while p < end && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if let Some((lit, _)) = read_str(p) {
                        out.push((p, lit));
                    }
                }
                return;
            }
        }
        // A name bound to a literal (`const SAVE: &str = "Save"`, `let caption = "Save"`, an array of them), passed
        // as is, borrowed, indexed or converted (`SAVE`, `&caption`, `LABELS[i]`, `SAVE.into()`).
        let name_start = i + usize::from(bytes[i] == b'&');
        let name_end =
            (name_start..end).find(|&k| !(bytes[k].is_ascii_alphanumeric() || bytes[k] == b'_')).unwrap_or(end);
        if name_end > name_start {
            if let Some(lit) = bound.get(&clean[name_start..name_end]) {
                out.push((i, lit.clone()));
                return;
            }
        }
        // `if <cond> { <branch> } else { <branch> }` — inspect each `{ ... }` branch.
        if rest.starts_with("if ") || rest.starts_with("if(") {
            let mut j = i;
            while j < end {
                if bytes[j] == b'"' {
                    if let Some((_, next)) = read_str(j) {
                        j = next;
                        continue;
                    }
                }
                if bytes[j] == b'{' {
                    let b_start = j + 1;
                    let mut depth = 1i32;
                    j += 1;
                    while j < end && depth > 0 {
                        match bytes[j] {
                            b'"' => {
                                if let Some((_, next)) = read_str(j) {
                                    j = next;
                                    continue;
                                }
                            }
                            b'{' => depth += 1,
                            b'}' => depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    let b_end = j.saturating_sub(1);
                    collect_caption_literals(clean, b_start, b_end, read_str, bound, out);
                    continue;
                }
                j += 1;
            }
        }
    }

    // (callee_suffix, 0-based argument index that carries the user-facing caption)
    const CALLS: &[(&str, usize)] = &[
        ("text", 0),
        ("text_input", 0),
        ("checkbox", 0),
        ("label", 0),
        ("make_label", 0),
        ("tk.button", 0),
        ("tk.combo", 0),
        ("flat_btn", 2),
        ("FlatButton::new", 2),
        ("SkinnedButton::new", 2),
        ("SkinnedCheckbox::new", 2),
        ("PaletteItem::new", 1),
        ("PaletteItem::new", 2),
        ("placeholder", 0),
        ("all_label", 0),
        ("filter_placeholder", 0),
        ("empty_label", 0),
        ("SkinnedToggle::new", 2),
    ];

    // Names bound to wordy literals: `const`/`static`/`let` with a string literal or an array of them.
    let mut bound = std::collections::HashMap::new();
    let mut k = 0;
    while k < bytes.len() {
        let kw = ["const ", "static ", "let mut ", "let "].into_iter().find(|kw| bytes[k..].starts_with(kw.as_bytes()));
        if let Some(kw) = kw.filter(|_| k == 0 || !is_ident(bytes[k - 1])) {
            let n0 = k + kw.len();
            let n1 = (n0..bytes.len()).find(|&j| !is_ident(bytes[j])).unwrap_or(bytes.len());
            // the binding's `=` on the same statement (a type may come first)
            // (a `;` inside the type's brackets, `[&str; 3]`, does not end it)
            let mut depth = 0i32;
            let mut eq = None;
            for j in n1..bytes.len() {
                match bytes[j] {
                    b'[' | b'(' | b'<' => depth += 1,
                    b']' | b')' | b'>' => depth -= 1,
                    b'=' if depth == 0 && bytes.get(j + 1) != Some(&b'=') => {
                        eq = Some(j);
                        break;
                    }
                    b';' | b'{' if depth == 0 => break,
                    _ => {}
                }
            }
            if let (true, Some(eq)) = (n1 > n0, eq) {
                let v = skip_ws(eq + 1);
                let mut lits = Vec::new();
                if bytes.get(v) == Some(&b'"') {
                    lits.extend(read_str(v).map(|(lit, _)| lit));
                } else if bytes.get(v) == Some(&b'[') {
                    let mut j = skip_ws(v + 1);
                    while let Some((lit, next)) = read_str(j) {
                        lits.push(lit);
                        j = skip_ws(next);
                        if bytes.get(j) == Some(&b',') {
                            j = skip_ws(j + 1);
                        }
                    }
                }
                if let Some(lit) = lits.into_iter().find(|l| has_words(l)) {
                    bound.insert(clean[n0..n1].to_string(), lit);
                }
            }
            k = n1.max(k + 1);
            continue;
        }
        k += 1;
    }

    let mut findings = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        for &(callee, arg_idx) in CALLS {
            if bytes[i..].starts_with(callee.as_bytes()) {
                let boundary_before = i == 0 || !is_ident(bytes[i - 1]);
                let is_string_lookup = callee == "text" && clean[..i].ends_with("lobbystrings::");
                let after = i + callee.len();
                let open_pos = skip_turbofish(after);
                if boundary_before && !is_string_lookup && open_pos < bytes.len() && bytes[open_pos] == b'(' {
                    let mut pos = skip_ws(open_pos + 1);
                    let mut ok = true;
                    for _ in 0..arg_idx {
                        if let Some((_, Some(next))) = scan_arg(pos) {
                            pos = skip_ws(next);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        if let Some((arg_end, _)) = scan_arg(pos) {
                            let mut lits = Vec::new();
                            collect_caption_literals(&clean, pos, arg_end, &read_str, &bound, &mut lits);
                            for (lit_pos, lit) in lits {
                                if has_words(&lit) {
                                    let line_no = clean[..lit_pos].bytes().filter(|&b| b == b'\n').count() + 1;
                                    findings.push((line_no, format!("{callee}(..., {lit:?})")));
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    findings
}

#[test]
fn all_iced_screen_sources_have_no_hardcoded_user_facing_literals() {
    // Self-check: verify the scanner catches direct literals, flat_btn turbofish, format!, .into(), and if/else
    // captions while ignoring comments, pure symbols, and variable captions.
    let unicode = find_hardcoded_ui_literals(r#"let input = "か"; text("Café");"#);
    assert_eq!(unicode.len(), 1);
    assert!(unicode[0].1.contains("Café"));
    let sample_bad = r#"
        let a = text("Hello World");
        let b = FlatButton::new(skin, "btn_save", "Save");
        let c = tk.label("Campaign Name", rect, font, 0.0, align, false, Color::BLACK);
        let d = flat_btn::<R>(skin, "esub_area_sort", "A-Z", msg, w, h);
        let e = text(format!("Items: {}", n));
        let f = PaletteItem::new(0, if i == 0 { human } else { "CPU".into() }, name);
        let g = text("Direct".into());
        // let ignored = text("Commented out");
        let ok1 = text(">>");
        let ok2 = FlatButton::new(skin, "btn_save", label_var);
        let ok3 = text(format!("{}: {}", k, v));
        const SAVE_CAPTION: &str = "Save Game";
        const SORT_LABELS: [&str; 3] = ["Up", "Down", "Sort"];
        let caption = "Load Game";
        let h = SkinnedButton::new(skin, "btn_s", SAVE_CAPTION);
        let i = text(SORT_LABELS[n]);
        let j = text(&caption);
        let k = text_input("Filter...", &q).placeholder(PLACEHOLDER_TEXT);
        static PLACEHOLDER_TEXT: &str = "Type here";
        let l = PaletteList::new(skin, "p", items).all_label(caption.into());
        let m = SkinnedToggle::new(skin, "chk", "Reveal Map", on);
        const ARROW: &str = ">>";
        let ok4 = text(ARROW);
        let ok5 = text(name);
    "#;
    let self_hits = find_hardcoded_ui_literals(sample_bad);
    assert_eq!(self_hits.len(), 14, "scanner self-test expected 14 hits, got {self_hits:?}");

    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let iced_dir = manifest_dir.join("src/iced_ui");
    const NON_SCREEN_FILES: &[&str] = &[
        "mod.rs",
        "runtime.rs",
        "mailbox.rs",
        "nav.rs",
        "theme.rs",
        "toolkit_text.rs",
        "ui_db.rs",
        "golden.rs",
        "hud_model.rs",
    ];

    let mut files_to_scan: Vec<(String, std::path::PathBuf)> = Vec::new();
    // 1. Top-level iced_ui screen modules
    let mut entries: Vec<_> = std::fs::read_dir(&iced_dir).expect("read src/iced_ui").filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") || NON_SCREEN_FILES.contains(&name) {
            continue;
        }
        files_to_scan.push((name.to_string(), path));
    }
    // 2. won/ and bridge/ subdirectories
    for sub in ["won", "bridge"] {
        let sub_dir = iced_dir.join(sub);
        let mut sub_entries: Vec<_> =
            std::fs::read_dir(&sub_dir).expect("read iced_ui subdir").filter_map(Result::ok).collect();
        sub_entries.sort_by_key(|e| e.file_name());
        for entry in sub_entries {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
                continue;
            }
            files_to_scan.push((format!("{sub}/{name}"), path));
        }
    }
    // 3. Every widget source of ee_iced (controls, hud_widgets, skin, editor, placed text, the overlay, ...)
    let ee_iced_src = manifest_dir.join("../ee_iced/src");
    let mut dirs = vec![ee_iced_src.clone()];
    let mut widget_files = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("read ee_iced/src").filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("_tests.rs"))
            {
                widget_files.push(path);
            }
        }
    }
    widget_files.sort();
    for name in ["controls.rs", "hud_widgets.rs", "skin.rs", "editor.rs"] {
        assert!(widget_files.iter().any(|p| p.ends_with(name)), "ee_iced/src/{name} not scanned");
    }
    for path in widget_files {
        let rel = path.strip_prefix(&ee_iced_src).expect("under ee_iced/src").to_string_lossy().replace('\\', "/");
        files_to_scan.push((format!("ee_iced/src/{rel}"), path));
    }

    let mut violations = Vec::new();
    for (label, path) in &files_to_scan {
        let src = std::fs::read_to_string(path).expect("read screen source");
        for (line_no, desc) in find_hardcoded_ui_literals(&src) {
            violations.push(format!("{label}:{line_no}: {desc}"));
        }
    }

    let scanned = files_to_scan.len();
    assert!(scanned >= 50, "expected to scan >= 50 iced_ui + won/bridge + ee_iced widget files, scanned {scanned}");
    assert!(
        violations.is_empty(),
        "found hardcoded user-facing literals in iced UI sources (route through string table IDs instead):\n{}",
        violations.join("\n")
    );
    eprintln!("OK: audited {scanned} iced UI source files (screens + won/ + bridge/ + ee_iced widgets) with 0 hardcoded user-facing literals");
}

#[test]
fn await_pump_waits_for_two_ui_thread_passes_after_the_call() {
    use std::time::Duration;
    // no pass: the wait gives up
    assert!(!await_pump(Duration::from_millis(30)));
    // one pass (perhaps begun before the change) is not enough; the second ends the wait
    let pass = || mailbox(|m| m.pumps = m.pumps.wrapping_add(1));
    let ui = std::thread::spawn(move || {
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(20));
            pass();
        }
    });
    assert!(await_pump(Duration::from_secs(10)));
    ui.join().unwrap();
}

#[test]
fn the_help_wait_runs_while_the_pointer_stays_over_one_control_of_the_top_screen() {
    use super::runtime::PointerRest;
    use std::time::Duration;
    let main = Some(ScreenId::MainMenu);
    let mut rest = PointerRest::default();
    // nothing hovered: the wait runs, but there is no help to show
    assert_eq!(rest.frame(main, None, 500), Duration::ZERO);
    // the pointer enters button 1: the wait starts there (the toolkit's SetMouseOverControl starts its help poll)
    assert_eq!(rest.frame(main, Some(1), 1000), Duration::ZERO);
    assert_eq!(rest.frame(main, Some(1), 2500), Duration::from_millis(1500));
    // moving within the button or pressing it keeps the wait (the same control)
    assert_eq!(rest.frame(main, Some(1), 3000), Duration::from_millis(2000));
    // another button starts it again, and so does leaving every button
    assert_eq!(rest.frame(main, Some(2), 3100), Duration::ZERO);
    assert_eq!(rest.frame(main, None, 3200), Duration::ZERO);
    assert_eq!(rest.frame(main, Some(2), 3300), Duration::ZERO);
    assert_eq!(rest.frame(main, Some(2), 3400), Duration::from_millis(100));
    // a new top screen starts it again, and so does the screen under coming back to the top (the settings closed
    // over a pointer that stays on a menu button: the toolkit's Deactivate cleared the form's mouse-over)
    assert_eq!(rest.frame(Some(ScreenId::Settings), None, 3500), Duration::ZERO);
    assert_eq!(rest.frame(main, Some(2), 9000), Duration::ZERO);
    assert_eq!(rest.frame(main, Some(2), 10_999), Duration::from_millis(1999));
}

#[test]
fn the_top_screen_shows_its_help_once_its_forms_delay_passed() {
    // the fixture's `iced_help` line: a capture waits for the banner the toolkit's capture shows
    use std::time::Duration;
    let (mut rt, _, _) = runtime_with_menus();
    rt.open(OpenedTexts::MainMenu(main_menu::Texts::default())).expect("opens");
    assert!(!rt.layers[0].help_shown(Duration::from_secs(9)), "nothing hovered: no help");
    let Some(Screen::MainMenu(m)) = rt.layers.last_mut() else { panic!("the main menu") };
    let _ = m.update(main_menu::Message::Hover(1, true));
    assert!(!rt.layers[0].help_shown(Duration::from_millis(1999)), "the main menu's delay is 2 s");
    assert!(rt.layers[0].help_shown(Duration::from_millis(2000)));
}

#[test]
fn chat_fixture_reads_the_opening_snapshot_and_live_recipient_controls() {
    let mut m = mailbox::Mailbox::default();
    for is_observer in [true, false] {
        m.nav.push(ScreenId::ChatInput, &[]);
        assert_eq!(chat_input_line(m.nav.model_of(FORM_CHAT_INPUT).unwrap()), None);
        m.remember_opened(&OpenedTexts::ChatInput(chat_input::Snapshot { is_observer, ..Default::default() }));
        let model = m.nav.model_of(FORM_CHAT_INPUT).unwrap();
        if is_observer {
            assert_eq!(chat_input_line(model).as_deref(), Some("chat_input observer 1 radios 4\n"));
            for c in [chat_input::CTL_ALLY, chat_input::CTL_ALL, chat_input::CTL_ENEMY, chat_input::CTL_CUSTOM] {
                model.set_display_mode(c, 0);
            }
            assert_eq!(chat_input_line(model).as_deref(), Some("chat_input observer 1 radios 0\n"));
        } else {
            assert_eq!(chat_input_line(model).as_deref(), Some("chat_input observer 0 radios 4\n"));
        }
        assert_eq!(m.nav.pop(&[]), Some(ScreenId::ChatInput));
    }
}

#[test]
fn order_fixture_only_targets_the_viewport_of_the_active_drawn_hud() {
    let mut m = mailbox::Mailbox::default();
    let point = Point::new(30.0, 25.0);
    m.stack.push(ScreenId::Hud);
    m.top_form = hud::FORM_MAIN_GAME;
    assert_eq!(hud_mouseover(&m, point), None);
    let bounds = Rectangle { x: 20.0, y: 10.0, width: 80.0, height: 40.0 };
    m.hud_hit_rects.push(bounds);
    assert_eq!(hud_mouseover(&m, point), Some(-2));
    m.hud_db = Some(hud::Form11Db::builtin().into());
    m.probed.push(ee_iced::Probed { key: "hud_cmd_2", label: String::new(), bounds });
    assert_eq!(hud_mouseover(&m, point), Some(79));
    let world = Point::new(310.0, 310.0);
    assert_eq!(hud_mouseover(&m, world), Some(-1));
    assert!(map_cursor(&m, world));
    assert!(!map_cursor(&m, point));
    m.hud.command_drag.begin(Default::default(), Default::default(), true);
    assert!(map_cursor(&m, point));
    m.hud.command_drag.cancel();
    assert!(!map_cursor(&m, point));
    m.hud_mouse_captured = true;
    assert_eq!(hud_mouseover(&m, world), None);
    m.hud_mouse_captured = false;
    m.stack.push(ScreenId::ChatInput);
    assert_eq!(hud_mouseover(&m, world), None);
}

#[test]
fn fixture_world_events_use_the_action_for_their_screen() {
    use crate::screens::main_game::EE_SCREENS_MG_CANCEL_UI_MODE as cancel;
    use crate::screens::main_game_options::EE_SCREENS_GO_RETURN_TO_EDITOR_YES as resume;
    use crate::screens::scenario_editor::EE_SCREENS_SE_TEST_SCENARIO as play;
    use actions::{EditorAction, InGameAction};
    assert_eq!(
        fixture_world_action(FORM_MAIN_GAME, cancel),
        Some(ScreenAction::InGame(InGameAction::Hud(hud::Action::MainGameEvent(cancel))))
    );
    assert_eq!(
        fixture_world_action(FORM_MAIN_GAME, resume),
        Some(ScreenAction::InGame(InGameAction::Hud(hud::Action::OptionsEvent(resume))))
    );
    assert_eq!(
        fixture_world_action(FORM_SCENARIO_EDITOR, play),
        Some(ScreenAction::Editor(EditorAction::ScenarioEditor(scenario_editor::Action::ScenarioEvent(play))))
    );
    assert_eq!(fixture_world_action(FORM_SETTINGS, play), None);
    assert_eq!(fixture_world_action(FORM_MAIN_GAME, play), None);
    assert_eq!(fixture_world_action(FORM_SCENARIO_EDITOR, cancel), None);
}
