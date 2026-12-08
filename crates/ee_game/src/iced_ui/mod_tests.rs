//! Unit tests for `iced_ui` routing, stacking, batching, and focus management.

use super::bridge::run_batch;
use super::mailbox::{OpenedTexts, ScreenAction};
use super::runtime::{MailboxClipboard, Runtime, Screen};
use super::*;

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

#[test]
fn iced_draws_the_forms_of_the_enabled_screens_unless_the_toolkit_must() {
    let forms = |enabled: &[ScreenId], toolkit_drawn: &[u32]| {
        iced_drawn_forms(enabled.iter().copied(), toolkit_drawn).into_iter().collect::<Vec<_>>()
    };
    // the scenario editor's form (u32::MAX) with its main shell or with its sub-dialogs on
    assert_eq!(forms(&[ScreenId::ScenarioEditor], &[]), [FORM_SCENARIO_EDITOR]);
    assert_eq!(forms(&[ScreenId::EditorSubscreens], &[]), [FORM_SCENARIO_EDITOR]);
    // the triggers dialog alone: drawn over the toolkit's editor, which stays the toolkit's
    assert!(forms(&[ScreenId::EditorTriggers], &[]).is_empty());
    // a form under a toolkit form is the toolkit's
    assert_eq!(forms(&[ScreenId::Hud, ScreenId::PauseMenu], &[FORM_MAIN_GAME]), [FORM_PAUSE_MENU]);
    assert_eq!(
        forms(&ALL_SCREENS, &[]).len(),
        ALL_SCREENS.iter().filter_map(|s| s.toolkit_form()).collect::<BTreeSet<_>>().len()
    );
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

/// A visible toolkit form of the tests: its id, and whether its iced screen is on.
fn screen_of(&(id, on): &(u32, bool)) -> Option<ScreenId> {
    ScreenId::from_form(id).filter(|_| on)
}

#[test]
fn the_iced_layers_are_the_run_of_iced_forms_at_the_top() {
    // the HUD with the pause menu over it, both iced: both layers, bottom first
    let split = split_stack(&[(FORM_MAIN_GAME, true), (FORM_PAUSE_MENU, true)], screen_of);
    assert_eq!(split.iced.iter().map(|l| l.0).collect::<Vec<_>>(), [ScreenId::Hud, ScreenId::PauseMenu]);
    assert!(split.toolkit_drawn.is_empty());

    // the iced HUD under the toolkit's pause menu: iced draws nothing, the toolkit draws the HUD as well
    let split = split_stack(&[(FORM_MAIN_GAME, true), (FORM_PAUSE_MENU, false)], screen_of);
    assert!(split.iced.is_empty());
    assert_eq!(split.toolkit_drawn, [(FORM_MAIN_GAME, true)]);

    // the toolkit's HUD under the iced pause menu: the pause menu alone
    let split = split_stack(&[(FORM_MAIN_GAME, false), (FORM_PAUSE_MENU, true)], screen_of);
    assert_eq!(split.iced.iter().map(|l| l.0).collect::<Vec<_>>(), [ScreenId::PauseMenu]);
    assert!(split.toolkit_drawn.is_empty());

    // the civilization builder and its name dialog: one layer, named by the top form
    let split = split_stack(&[(FORM_CIV_BUILDER, true), (FORM_CIV_NAME, true)], screen_of);
    assert_eq!(split.iced.iter().map(|l| l.0).collect::<Vec<_>>(), [ScreenId::CivName]);

    // nothing up
    assert!(split_stack(&[], screen_of).iced.is_empty());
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
    // (triggers tab, a sub-dialog tab, the main shell on)
    assert_eq!(editor_screen(true, true, true), Some(ScreenId::EditorTriggers));
    assert_eq!(editor_screen(false, true, false), Some(ScreenId::EditorSubscreens));
    assert_eq!(editor_screen(false, true, true), Some(ScreenId::EditorSubscreens));
    // a map-editing tab (terrain, units): the main shell, or the toolkit's editor, never the sub-dialogs
    assert_eq!(editor_screen(false, false, true), Some(ScreenId::ScenarioEditor));
    assert_eq!(editor_screen(false, false, false), None);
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
    // every layer its own bit: 32 screens, the builder's four forms one layer
    let bits: BTreeSet<u64> = ALL_SCREENS.iter().map(|&s| ScreenSet::bit(s)).collect();
    assert_eq!(bits.len(), 29);
}

#[test]
fn the_tests_text_uses_only_the_built_in_faces() {
    theme::load_test_fonts();
    let faces = ee_iced::font_faces();
    assert!(faces.iter().all(|(_, from_bytes)| *from_bytes), "no face from the machine: {faces:?}");
    for family in ["Liberation Sans", "Liberation Serif"] {
        assert!(faces.iter().any(|(f, _)| f == family), "{family} is built in (theme::sans / theme::serif)");
    }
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

    // no iced screen: the game's
    assert_eq!(key_route(false, false, &key(Named::Enter)), KeyRoute { deliver: false, consume: false });
    // a screen up, nothing focused (the HUD in play): the screen sees it, the game's hot keys still work
    assert_eq!(key_route(true, false, &key(Named::F3)), deliver_only);
    assert_eq!(key_route(true, false, &typed), deliver_only);
    // a focused text input: typing and Enter are the input's
    assert_eq!(key_route(true, true, &typed), both);
    assert_eq!(key_route(true, true, &key(Named::Enter)), both);
    assert_eq!(key_route(true, true, &key(Named::Backspace)), both);
    // Escape still reaches the toolkit's form (its cancel), and the window's focus is everyone's
    assert_eq!(key_route(true, true, &key(Named::Escape)), deliver_only);
    assert_eq!(key_route(true, true, &focus), deliver_only);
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
    assert!(ScreenAction::Event(1).plays_click_sound());
    assert!(ScreenAction::Settings(settings::Action::Event(1)).plays_click_sound());
    assert!(ScreenAction::PauseMenuEvent(1).plays_click_sound());
    assert!(ScreenAction::SaveLoadEvent(1).plays_click_sound());
    assert!(!ScreenAction::SetEditText { control: 1, text: "hi".into() }.plays_click_sound());
    assert!(!ScreenAction::Settings(settings::Action::SetRange { control: 1, value: 50 }).plays_click_sound());
    assert!(!ScreenAction::ListSelect { form: 1, control: 1, line: 0 }.plays_click_sound());
    assert!(!ScreenAction::PlaySound(theme::BUTTON_DOWN_SOUND).plays_click_sound());
    assert!(ScreenAction::WonInternet(won_internet::Action::RefreshGames).plays_click_sound());
    assert!(ScreenAction::WonDialogs(won_dialogs::Action::DismissDialog).plays_click_sound());
    assert!(ScreenAction::WonStaging(won_staging::Action::LaunchGame).plays_click_sound());
    assert!(!ScreenAction::WonStaging(won_staging::Action::SendChat("hi".into())).plays_click_sound());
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
    let before = key_route(true, text_focused, &hotkey_a);
    assert!(!before.consume);

    // Clicking inside the text input updates `text_focused` synchronously before the next frame draws.
    let click = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    update_focus_on_mouse(&click, Point::new(150.0, 214.0), &input_bounds, &mut text_focused);
    assert!(text_focused, "clicking inside text input must focus synchronously");

    // The very first keystroke in the same frame MUST be consumed so it does not fire a game hotkey!
    let first_key = key_route(true, text_focused, &hotkey_a);
    assert!(first_key.deliver && first_key.consume, "first keystroke must be consumed by text input");

    // Clicking outside the text input clears `text_focused` synchronously so hotkeys resume.
    update_focus_on_mouse(&click, Point::new(10.0, 10.0), &input_bounds, &mut text_focused);
    assert!(!text_focused);
    assert!(!key_route(true, text_focused, &hotkey_a).consume);
}
