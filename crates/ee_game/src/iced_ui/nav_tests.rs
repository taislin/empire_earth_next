use super::*;

const MAIN: u32 = 12;

/// A control's event outside a game (`super::control_event` before the game screen and the editor).
fn control_event(screen: ScreenId, control: u32) -> Option<u32> {
    super::control_event(screen, control, GameState::default())
}

/// The first control of `screen` with event `event`.
fn event_control(screen: ScreenId, event: u32) -> Option<u32> {
    super::event_control(event, |c| control_event(screen, c))
}
const CIV_BUILDER: u32 = 7;
const EDITOR: u32 = u32::MAX;

#[test]
fn the_model_backed_forms() {
    assert_eq!(model_backed(FORM_GAME_TOOLS), Some(ScreenId::GameTools));
    assert_eq!(model_backed(MAIN), Some(ScreenId::MainMenu));
    assert_eq!(model_backed(6), Some(ScreenId::SinglePlayer));
    assert_eq!(model_backed(FORM_CIV_CHOICE), Some(ScreenId::CivChoice));
    assert_eq!(model_backed(33), Some(ScreenId::CampaignScenario));
    assert_eq!(model_backed(19), Some(ScreenId::ScenarioIntro));
    let builder = [FORM_CIV_BUILDER, FORM_CIV_NAME, FORM_CIV_SAVE, FORM_CIV_LOAD].map(model_backed);
    assert_eq!(builder, [ScreenId::CivBuilder, ScreenId::CivName, ScreenId::CivSave, ScreenId::CivLoad].map(Some));
    assert_eq!(model_backed(EDITOR), None);
}

#[test]
fn the_main_menu_is_the_root_under_every_form() {
    // pushed on an empty toolkit stack: every form the menus open lies over it, and it is up again when they close
    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    assert_eq!(nav.top(&[]), Some(ScreenId::MainMenu));
    assert_eq!(nav.merged(&[]), vec![MAIN]);
    let single = [6];
    assert_eq!(nav.top(&single), None);
    assert!(nav.drawn(&single).is_empty());
    assert_eq!(nav.merged(&single), vec![MAIN, 6]);
    // a pop with a form on top is the toolkit's; the root is never gone
    assert_eq!(nav.pop(&single), None);
    nav.prune(&[11]);
    assert_eq!(nav.top(&[]), Some(ScreenId::MainMenu));
    // the game tools over it, and the civilization builder over both
    nav.push(ScreenId::GameTools, &[]);
    assert_eq!(nav.merged(&[]), vec![MAIN, FORM_GAME_TOOLS]);
    // only the game tools drawn: they cover the main menu
    assert_eq!(nav.drawn(&[]), vec![(ScreenId::GameTools, 0)]);
    assert_eq!(nav.merged(&[CIV_BUILDER]), vec![MAIN, FORM_GAME_TOOLS, CIV_BUILDER]);
    assert_eq!(nav.pop(&[]), Some(ScreenId::GameTools));
    assert_eq!(nav.top(&[]), Some(ScreenId::MainMenu));
}

#[test]
fn a_screens_model_lives_with_its_entry() {
    // the single player screen's player name box: set by its open, read by its events, gone with it
    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    nav.push(ScreenId::SinglePlayer, &[]);
    let model = nav.model_mut().unwrap();
    assert_eq!(model.edit_text(8), b"");
    model.set_edit_text(8, b"Max");
    assert_eq!(nav.model_mut().unwrap().edit_text(8), b"Max");
    assert_eq!(nav.pop(&[]), Some(ScreenId::SinglePlayer));
    assert_eq!(nav.model_mut().unwrap().edit_text(8), b"");
    nav.push(ScreenId::SinglePlayer, &[]);
    assert_eq!(nav.model_mut().unwrap().edit_text(8), b"", "a new screen, a new model");
    assert_eq!(Nav::default().model_mut(), None);
}

#[test]
fn a_model_backed_dialog_leaves_the_screen_under_it_drawn() {
    // the custom campaign dialog (form 34) over the campaign screen: both drawn, the dialog on top
    let mut nav = Nav::default();
    for screen in [ScreenId::MainMenu, ScreenId::SinglePlayer, ScreenId::Campaign, ScreenId::CustomCampaign] {
        nav.push(screen, &[]);
    }
    assert_eq!(model_backed(34), Some(ScreenId::CustomCampaign));
    assert_eq!(nav.drawn(&[]), vec![(ScreenId::Campaign, 0), (ScreenId::CustomCampaign, 0)]);
    assert_eq!(nav.top(&[]), Some(ScreenId::CustomCampaign));
    assert_eq!(nav.merged(&[]), vec![MAIN, 6, 8, 34]);
    assert_eq!(nav.pop(&[]), Some(ScreenId::CustomCampaign));
    assert_eq!(nav.drawn(&[]), vec![(ScreenId::Campaign, 0)]);
}

#[test]
fn a_screens_lists_labels_and_triggers_are_its_models() {
    let mut nav = Nav::default();
    nav.push(ScreenId::Campaign, &[]);
    nav.push(ScreenId::CustomCampaign, &[]);
    let m = nav.model_of(34).unwrap();
    m.set_selection_event(2, 0x2203);
    m.list_clear(2);
    assert_eq!((m.list_count(2), m.list_selection(2)), (0, 0));
    m.list_append(2, b"Mine");
    m.list_append(2, b"Yours");
    assert_eq!((m.list_count(2), m.list_line(2, 1), m.list_line(2, 7)), (2, b"Yours".to_vec(), Vec::new()));
    // a change fires the list's trigger (when asked to), the same line again does not; past the end: the last line
    assert_eq!(m.list_select(2, 0, true), Some(0x2203));
    assert_eq!(m.list_select(2, 0, true), None);
    assert_eq!(m.list_select(2, 9, false), None);
    assert_eq!(m.list_selection(2), 1);
    m.set_label(1, b"desc");
    assert_eq!((m.label(1), m.label(5)), (b"desc".to_vec(), Vec::new()));
    // the clear drops the selection
    m.list_clear(2);
    assert_eq!(m.list_select(2, 0, true), Some(0x2203));
    // the campaign screen's model is its own
    assert_eq!(nav.model_of(8).unwrap().list_count(2), 0);
    assert!(nav.model_of(6).is_none());
}

#[test]
fn a_screens_combo_boxes_display_modes_and_backdrop_are_its_models() {
    let mut nav = Nav::default();
    nav.push(ScreenId::CampaignScenario, &[]);
    let m = nav.model_of(33).unwrap();
    m.set_selection_event(6, 0x2105);
    m.combo_clear(6);
    // a line past the end is ignored; one inside fires the box's event, even when it is the selected one
    assert_eq!(m.combo_select(6, 0), None);
    for line in [b"Easy".as_slice(), b"Medium", b"Hard"] {
        m.combo_append(6, line);
    }
    assert_eq!(m.combo_select(6, 1), Some(0x2105));
    assert_eq!(m.combo_select(6, 1), Some(0x2105));
    assert_eq!(m.combo_select(6, 3), None);
    assert_eq!((m.combo_selection(6), m.combo_lines(6).len()), (1, 3));
    m.combo_clear(6);
    assert_eq!((m.combo_selection(6), m.combo_lines(6).len()), (0, 0));
    // a combo box's lines are not the list's of the same control
    assert_eq!(m.list_count(6), 0);
    m.set_display_mode(10, 0);
    m.set_display_mode(5, 1);
    assert_eq!((m.shown(10), m.shown(5), m.shown(4)), (Some(false), Some(true), None));
    // the map backdrop: a picture that did not decode is no picture
    assert_eq!(m.backdrop(), None);
    m.set_backdrop(b"map.jpg", None);
    assert_eq!((m.backdrop(), m.backdrop_file()), (None, Some(b"map.jpg".as_slice())));
    let picture =
        super::super::theme::MapBackdrop { handle: super::super::theme::synthetic_background(9), width: 4, height: 3 };
    m.set_backdrop(b"map.jpg", Some(picture.clone()));
    assert_eq!(m.backdrop(), Some(picture));
    m.remove_backdrop();
    assert_eq!(m.backdrop(), None);
    // the list's selection, when it has one
    assert_eq!(m.list_selection_checked(2), None);
    m.list_append(2, b"One");
    m.list_select(2, 0, false);
    assert_eq!((m.list_selection_checked(2), m.list_lines(2)), (Some(0), vec![b"One".to_vec()]));
}

#[test]
fn the_intros_labels_backgrounds_groups_and_tab_stop_are_its_models() {
    let mut nav = Nav::default();
    nav.push(ScreenId::ScenarioIntro, &[11]);
    let m = nav.model_of(19).unwrap();
    // the page's text and its line count (none for no text), the first line shown
    assert_eq!(m.label_line_count(7), 0);
    m.set_label(7, b"one\ntwo\nthree");
    assert_eq!(m.label_line_count(7), 3);
    m.set_label_start_line(7, 2);
    assert_eq!(m.label_start_line(7), 2);
    m.label_clear(7);
    assert_eq!((m.label(7), m.label_line_count(7), m.label_start_line(7)), (Vec::new(), 0, 0));
    // the text panel's background, the buttons' group, the tab stop
    assert_eq!(m.background_visible(0x49), None);
    m.set_background_visible(0x49, true);
    m.set_background_visible(0x81, false);
    assert_eq!((m.background_visible(0x49), m.background_visible(0x81)), (Some(true), Some(false)));
    m.set_group_enabled(0, true);
    assert_eq!((m.group_enabled(0), m.group_enabled(1)), (Some(true), None));
    assert_eq!(m.tab_stop(), None);
    m.set_tab_stop(1);
    assert_eq!(m.tab_stop(), Some(1));
    // the backdrop keeps its file: the intro keeps a backdrop of the same file
    m.set_backdrop(b"map.jpg", None);
    assert_eq!(m.backdrop_file(), Some(b"map.jpg".as_slice()));
}

#[test]
fn a_screen_request_names_its_screens_form() {
    assert_eq!(ScreenRequest::SwitchTo(ScreenId::Campaign).form(), Some(8));
    assert_eq!(ScreenRequest::Open(ScreenId::CustomCampaign).form(), Some(34));
    assert_eq!(ScreenRequest::Open(ScreenId::WonDialogs).form(), None);
}

#[test]
fn only_the_top_builder_form_supplies_the_shared_layer_snapshot() {
    use ScreenId::{CivBuilder, CivLoad, CivName, CivSave, GameTools, ModalDialog};
    let mut nav = Nav::default();
    nav.push(GameTools, &[]);
    nav.push(CivBuilder, &[]);
    for dialog in [CivName, CivSave, CivLoad] {
        nav.push(dialog, &[]);
        assert_eq!(nav.drawn(&[]), [(dialog, 0)]);
        assert_eq!(nav.up(&[]), [GameTools, CivBuilder, dialog]);
        nav.push(ModalDialog, &[]);
        assert_eq!(nav.drawn(&[]), [(dialog, 0), (ModalDialog, 0)]);
        assert_eq!(nav.pop(&[]), Some(ModalDialog));
        assert_eq!(nav.pop(&[]), Some(dialog));
        assert_eq!(nav.drawn(&[]), [(CivBuilder, 0)]);
    }
}

#[test]
fn the_modal_dialog_leaves_the_screen_drawn_under_it() {
    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    let boxed = [FORM_MODAL_DIALOG];
    // drawn, under the box, but not the top: the box has the keys and the pops
    assert_eq!(nav.drawn(&boxed), vec![(ScreenId::MainMenu, 0)]);
    assert_eq!(nav.top(&boxed), None);
    assert_eq!(nav.pop(&boxed), None);
    assert!(covers(6) && !covers(FORM_MODAL_DIALOG));
    // a box over a full-screen form over the screen: covered
    assert!(nav.drawn(&[6, FORM_MODAL_DIALOG]).is_empty());
}

#[test]
fn merge_puts_each_screen_under_the_forms_stacked_over_it() {
    // the main menu (depth 0) under the box at stack index 0; the game tools (depth 1) over a form at index 0
    let toolkit = [(ScreenId::ModalDialog, 'b', 0)];
    assert_eq!(
        merge(&toolkit, &[(ScreenId::MainMenu, 0)], '-'),
        vec![(ScreenId::MainMenu, '-'), (ScreenId::ModalDialog, 'b')]
    );
    let toolkit = [(ScreenId::SinglePlayer, 's', 0)];
    assert_eq!(
        merge(&toolkit, &[(ScreenId::GameTools, 1)], '-'),
        vec![(ScreenId::SinglePlayer, 's'), (ScreenId::GameTools, '-')]
    );
    assert_eq!(merge::<char>(&[], &[(ScreenId::MainMenu, 0)], '-'), vec![(ScreenId::MainMenu, '-')]);
}

#[test]
fn the_controls_events_of_the_model_backed_screens() {
    use crate::screens::menus::*;
    // form 12's controls 0..4 and its test button; form 9's 1..4
    let main: Vec<Option<u32>> = (0..8).map(|c| control_event(ScreenId::MainMenu, c)).collect();
    assert_eq!(
        main,
        [
            Some(EE_SCREENS_MAIN_SINGLE_PLAYER),
            Some(EE_SCREENS_MAIN_MULTI_PLAYER),
            Some(EE_SCREENS_EDITORS_OPEN),
            Some(EE_SCREENS_MAIN_GAME_SETTINGS),
            Some(EE_SCREENS_MAIN_EXIT),
            None,
            Some(EE_SCREENS_MAIN_TEST),
            None
        ]
    );
    assert_eq!(control_event(ScreenId::GameTools, 0), None);
    assert_eq!(control_event(ScreenId::GameTools, 1), Some(EE_SCREENS_EDITORS_CIV_BUILDER));
    assert_eq!(control_event(ScreenId::GameTools, 4), Some(EE_SCREENS_EDITORS_MAIN_MENU));
    assert_eq!(event_control(ScreenId::GameTools, EE_SCREENS_EDITORS_SCENARIO_EDITOR), Some(2));
    assert_eq!(event_control(ScreenId::MainMenu, EE_SCREENS_EDITORS_OPEN), Some(2));
    assert_eq!(event_control(ScreenId::MainMenu, EE_SCREENS_SP_OPEN), None);
    // form 6's buttons, controls 1..6 (its title and name box: none)
    assert_eq!(control_event(ScreenId::SinglePlayer, 0), None);
    assert_eq!(control_event(ScreenId::SinglePlayer, 1), Some(EE_SCREENS_SP_RANDOM_MAP));
    assert_eq!(control_event(ScreenId::SinglePlayer, 6), Some(EE_SCREENS_SP_MAIN_MENU));
    assert_eq!(control_event(ScreenId::SinglePlayer, 8), None);
    // form 33's Start and Back, controls 7 and 8 (its lists and difficulty box: none)
    use crate::screens::scenario_screens::{EE_SCREENS_CS_BACK, EE_SCREENS_CS_START};
    assert_eq!(control_event(ScreenId::CampaignScenario, 2), None);
    assert_eq!(control_event(ScreenId::CampaignScenario, 6), None);
    assert_eq!(control_event(ScreenId::CampaignScenario, 7), Some(EE_SCREENS_CS_START));
    assert_eq!(event_control(ScreenId::CampaignScenario, EE_SCREENS_CS_BACK), Some(8));
    // form 19's buttons, controls 0..6: map, briefing, history, hints, movie, start, back (its labels: none)
    use crate::screens::scenario_screens::*;
    let intro: Vec<Option<u32>> = (0..8).map(|c| control_event(ScreenId::ScenarioIntro, c)).collect();
    assert_eq!(
        intro,
        [
            Some(EE_SCREENS_SI_MAP),
            Some(EE_SCREENS_SI_BRIEFING),
            Some(EE_SCREENS_SI_HISTORY),
            Some(EE_SCREENS_SI_HINTS),
            Some(EE_SCREENS_SI_MOVIE),
            Some(EE_SCREENS_SI_START),
            Some(EE_SCREENS_SI_BACK),
            None
        ]
    );
    assert_eq!(event_control(ScreenId::ScenarioIntro, EE_SCREENS_SI_START), Some(5));
}

#[test]
fn a_pushed_screen_is_up_over_its_forms() {
    let mut nav = Nav::default();
    assert!(nav.entries.is_empty() && nav.open_events.is_empty());
    nav.push(ScreenId::GameTools, &[MAIN]);
    assert_eq!(nav.up(&[MAIN]), vec![ScreenId::GameTools]);
    assert_eq!(nav.top(&[MAIN]), Some(ScreenId::GameTools));
    assert_eq!(nav.merged(&[MAIN]), vec![MAIN, FORM_GAME_TOOLS]);
}

#[test]
fn a_form_pushed_over_the_screen_covers_it_until_it_closes() {
    // the game tools' civilization builder (the toolkit's stack was 12, 9, 7 while game tools was a form)
    let mut nav = Nav::default();
    nav.push(ScreenId::GameTools, &[MAIN]);
    let covered = [MAIN, CIV_BUILDER];
    assert!(nav.up(&covered).is_empty());
    assert_eq!(nav.top(&covered), None);
    assert_eq!(nav.merged(&covered), vec![MAIN, FORM_GAME_TOOLS, CIV_BUILDER]);
    // a pop with the builder on top is the toolkit's
    assert_eq!(nav.pop(&covered), None);
    // the builder closed: game tools is up again
    assert_eq!(nav.top(&[MAIN]), Some(ScreenId::GameTools));
    assert_eq!(nav.merged(&[MAIN, EDITOR]), vec![MAIN, FORM_GAME_TOOLS, EDITOR]);
}

#[test]
fn lobby_return_waits_for_this_match_summary_even_under_a_dialog() {
    let mut nav = Nav::default();
    assert!(!nav.defer_lobby_return(&[]));
    nav.push(ScreenId::PostGame, &[]);
    nav.push(ScreenId::ModalDialog, &[]);
    assert!(nav.defer_lobby_return(&[]));
    assert!(!nav.pop_entry(&[]).unwrap().resume_lobby);
    assert!(nav.pop_entry(&[]).unwrap().resume_lobby);
    assert!(!nav.defer_lobby_return(&[]));
    nav.push(ScreenId::PostGame, &[]);
    assert!(!nav.pop_entry(&[]).unwrap().resume_lobby);
}

#[test]
fn abandoned_lobby_summary_cannot_release_a_later_match() {
    let mut nav = Nav::default();
    nav.push(ScreenId::PostGame, &[MAIN]);
    assert!(!nav.defer_lobby_return(&[]));
    assert!(nav.defer_lobby_return(&[MAIN]));
    nav.prune(&[]);
    nav.push(ScreenId::PostGame, &[]);
    assert!(!nav.pop_entry(&[]).unwrap().resume_lobby);
}

#[test]
fn a_pop_closes_the_top_screen() {
    let mut nav = Nav::default();
    nav.push(ScreenId::GameTools, &[MAIN]);
    assert_eq!(nav.pop(&[MAIN]), Some(ScreenId::GameTools));
    assert!(nav.entries.is_empty() && nav.open_events.is_empty());
    assert_eq!(nav.pop(&[MAIN]), None);
    assert_eq!(nav.merged(&[MAIN]), vec![MAIN]);
}

#[test]
fn the_screen_goes_with_a_form_under_it() {
    let mut nav = Nav::default();
    nav.push(ScreenId::GameTools, &[MAIN]);
    // the main menu closed (a game started from elsewhere): the stack no longer starts with it
    assert_eq!(nav.merged(&[6, 11]), vec![6, 11]);
    nav.prune(&[]);
    assert!(nav.entries.is_empty() && nav.open_events.is_empty());
    // and a later main menu does not bring it back
    assert_eq!(nav.top(&[MAIN]), None);
}

#[test]
fn screens_pushed_over_one_another_pop_in_turn() {
    let mut nav = Nav::default();
    nav.push(ScreenId::GameTools, &[MAIN]);
    nav.push(ScreenId::GameTools, &[MAIN, CIV_BUILDER]);
    assert_eq!(nav.merged(&[MAIN, CIV_BUILDER]), vec![MAIN, FORM_GAME_TOOLS, CIV_BUILDER, FORM_GAME_TOOLS]);
    assert_eq!(nav.top(&[MAIN, CIV_BUILDER]), Some(ScreenId::GameTools));
    assert_eq!(nav.pop(&[MAIN, CIV_BUILDER]), Some(ScreenId::GameTools));
    assert_eq!(nav.merged(&[MAIN, CIV_BUILDER]), vec![MAIN, FORM_GAME_TOOLS, CIV_BUILDER]);
    assert_eq!(nav.pop(&[MAIN]), Some(ScreenId::GameTools));
    assert!(nav.entries.is_empty() && nav.open_events.is_empty());
}

#[test]
fn the_campaign_screen_is_drawn_under_the_custom_campaign_dialog() {
    use crate::screens::menus::*;
    // the play campaign screen (form 8) over the single player screen; the custom campaign dialog (34) over it leaves
    // it drawn, the campaign scenario screen (33) covers it
    assert_eq!(model_backed(8), Some(ScreenId::Campaign));
    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    nav.push(ScreenId::SinglePlayer, &[]);
    nav.push(ScreenId::Campaign, &[]);
    assert_eq!(nav.merged(&[]), vec![MAIN, 6, 8]);
    assert_eq!(nav.drawn(&[34]), vec![(ScreenId::Campaign, 0)]);
    assert!(nav.drawn(&[33]).is_empty());
    assert!(!covers(34) && !covers(28) && covers(33) && covers(26));
    // its buttons: controls 3, 4, 5 (the campaigns), 7, 8, 9
    assert_eq!(control_event(ScreenId::Campaign, 3), Some(EE_SCREENS_PC_CAMPAIGN_1));
    assert_eq!(control_event(ScreenId::Campaign, 6), None);
    assert_eq!(control_event(ScreenId::Campaign, 7), Some(EE_SCREENS_PC_CUSTOM));
    assert_eq!(control_event(ScreenId::Campaign, 9), Some(EE_SCREENS_PC_BACK));
    assert_eq!(event_control(ScreenId::Campaign, EE_SCREENS_SP_LOAD_GAME), Some(8));
}

#[test]
fn the_load_and_save_screens_are_model_backed() {
    assert_eq!(model_backed(FORM_SP_LOAD), Some(ScreenId::LoadSave));
    assert_eq!(model_backed(FORM_IN_GAME_LOAD), Some(ScreenId::InGameLoad));
    assert_eq!(model_backed(FORM_SCENARIO_LOAD), Some(ScreenId::ScenarioPicker));
    assert_eq!(model_backed(FORM_SAVE_GAME), Some(ScreenId::SaveGame));
    // full-screen: they cover the screens under them
    for form in [FORM_SP_LOAD, FORM_IN_GAME_LOAD, FORM_SCENARIO_LOAD, FORM_SAVE_GAME] {
        assert!(covers(form));
    }
    // their buttons' events, as their factories made them (Load, Cancel, Delete; the save form's Delete, Save, Cancel)
    use crate::screens::save_load::*;
    let load: Vec<Option<u32>> = (0..4).map(|c| control_event(ScreenId::LoadSave, c)).collect();
    assert_eq!(load, [None, Some(EE_SCREENS_SPL_LOAD), Some(EE_SCREENS_SPL_CANCEL), Some(EE_SCREENS_SPL_DELETE)]);
    let picker: Vec<Option<u32>> = (0..4).map(|c| control_event(ScreenId::ScenarioPicker, c)).collect();
    assert_eq!(picker, [Some(EE_SCREENS_SCL_LOAD), Some(EE_SCREENS_SCL_CANCEL), Some(EE_SCREENS_SCL_DELETE), None]);
    let save: Vec<Option<u32>> = (6..10).map(|c| control_event(ScreenId::SaveGame, c)).collect();
    assert_eq!(
        save,
        [None, Some(EE_SCREENS_SL_DELETE), Some(EE_SCREENS_SL_SAVE_GAME), Some(EE_SCREENS_SL_CANCEL_SAVE)]
    );
    let editor = GameState { screen_active: false, in_editor: true };
    assert_eq!(super::control_event(ScreenId::SaveGame, 8, editor), Some(EE_SCREENS_SL_SAVE_SCENARIO));
    assert_eq!(event_control(ScreenId::LoadSave, EE_SCREENS_SPL_LOAD), Some(1));
}

#[test]
fn a_file_list_is_its_models() {
    let mut m = Model::default();
    let source = FileSource { directory: br"data\Saved Games\".to_vec(), extension: b".ees".to_vec() };
    m.set_selection_event(4, 0x306);
    m.fill_files(4, vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()], source.clone());
    assert_eq!(m.list_count(4), 3);
    assert_eq!(m.list_selection_checked(4), None, "filled: nothing selected");
    // the last name chosen: its selection event fires (the save screen's name box)
    let line = m.list_find(4, b"b").unwrap();
    assert_eq!(m.list_select(4, line, true), Some(0x306));
    assert_eq!(m.list_find(4, b"z"), None);
    assert_eq!(m.list_view(), vec![(4, Some(1), vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()])]);
    assert!(m.has_list(4) && !m.has_list(5));
    // DeleteLine: the selection stays on its line, moves up past the new end
    m.list_delete(4, 1);
    assert_eq!((m.list_count(4), m.list_selection_checked(4)), (2, Some(1)));
    m.list_delete(4, 0);
    assert_eq!((m.list_lines(4), m.list_selection_checked(4)), (vec![b"c".to_vec()], Some(0)));
    m.list_delete(4, 0);
    assert_eq!((m.list_count(4), m.list_selection_checked(4)), (0, Some(0)));
    assert_eq!(m.file_list(4), (Vec::new(), None));
    m.list_delete(4, 3);
    assert_eq!(m.list_count(4), 0);
}

#[test]
fn an_openers_triggers_and_open_event_are_kept() {
    // the lobby's load screen hangs its Load and Cancel on form 4's buttons, for that push only
    let mut nav = Nav::default();
    nav.push(ScreenId::InGameLoad, &[]);
    nav.model_mut().unwrap().set_trigger(1, Trigger::ButtonUp, 0x1a04);
    assert_eq!(nav.model_of(FORM_IN_GAME_LOAD).unwrap().trigger(1, Trigger::ButtonUp), Some(0x1a04));
    assert_eq!(nav.model_of(FORM_IN_GAME_LOAD).unwrap().trigger(1, Trigger::DoubleClick), None);
    assert_eq!(nav.last_form(), Some(FORM_IN_GAME_LOAD));
    assert_eq!(nav.pop(&[]), Some(ScreenId::InGameLoad));
    nav.push(ScreenId::InGameLoad, &[]);
    assert_eq!(nav.model_mut().unwrap().trigger(1, Trigger::ButtonUp), None, "a new push, a new model");
    // its open event stays across pushes, as the form kept it, until its setter clears it
    nav.set_open_event(FORM_IN_GAME_LOAD, 0x1a0b);
    assert_eq!(nav.open_event(FORM_IN_GAME_LOAD), Some(0x1a0b));
    nav.pop(&[]);
    assert_eq!(nav.open_event(FORM_IN_GAME_LOAD), Some(0x1a0b));
    nav.set_open_event(FORM_IN_GAME_LOAD, 0);
    assert_eq!(nav.open_event(FORM_IN_GAME_LOAD), None);
    assert_eq!(Nav::default().last_form(), None);
}

#[test]
fn the_loading_screen_is_model_backed_and_its_bars_are_its_models() {
    assert_eq!(model_backed(FORM_SPLASH), Some(ScreenId::Splash));
    assert!(covers(FORM_SPLASH));
    let mut m = Model::default();
    assert_eq!(m.bar(20), Bar::default(), "at 0, its row's colour");
    m.set_bar_value(20, 40);
    m.set_bar_colour(20, [1.0, 0.5, 0.0]);
    m.set_bar_value(2, 75);
    assert_eq!(m.bar(20), Bar { value: 40, colour: Some([255, 128, 0]) });
    assert_eq!(m.bar(2), Bar { value: 75, colour: None });
    m.set_display_mode(4, 1);
    assert_eq!((m.shown(4), m.shown(5)), (Some(true), None));
}

#[test]
fn an_in_game_overlay_is_drawn_over_the_main_game_form() {
    // the chat log (form 29) pushed over the main game form (11, the toolkit's): drawn over it, its form id on top of
    // the merged stack, popped back to the game; the model's label holds the log
    const GAME: u32 = 11;
    assert_eq!(model_backed(FORM_CHAT_LOG), Some(ScreenId::ChatLog));
    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    nav.push(ScreenId::ChatLog, &[GAME]);
    assert_eq!(nav.top(&[GAME]), Some(ScreenId::ChatLog));
    assert_eq!(nav.drawn(&[GAME]), vec![(ScreenId::ChatLog, 1)]);
    assert_eq!(nav.merged(&[GAME]), vec![MAIN, GAME, FORM_CHAT_LOG]);
    let model = nav.model_of(FORM_CHAT_LOG).unwrap();
    model.label_append(1, b"  - a\n");
    model.label_append(1, b"  - b\n");
    assert_eq!(model.label(1), b"  - a\n  - b\n");
    assert!(!model.label_centered(1));
    model.set_label_centered(1, true);
    assert!(model.label_centered(1));
    assert_eq!(nav.pop(&[GAME]), Some(ScreenId::ChatLog));
    assert_eq!(nav.top(&[GAME]), None);
    assert_eq!(nav.merged(&[GAME]), vec![MAIN, GAME]);
}

#[test]
fn the_campaign_editor_is_model_backed_and_its_model_keeps_its_controls() {
    use crate::screens::campaign_editor::{EE_SCREENS_CE_MAIN_SCREEN, EE_SCREENS_CE_NEW};
    assert_eq!(model_backed(24), Some(ScreenId::CampaignEditor));
    assert!(covers(24));
    assert_eq!(control_event(ScreenId::CampaignEditor, 37), Some(EE_SCREENS_CE_NEW));
    assert_eq!(event_control(ScreenId::CampaignEditor, EE_SCREENS_CE_MAIN_SCREEN), Some(21));
    let mut m = Model::default();
    // the description's bar: scrolled, then back at the top when its text is set
    m.set_edit_top(11, 6);
    assert_eq!(m.edit_top(11), 6);
    m.set_edit_text(11, b"text");
    assert_eq!(m.edit_top(11), 0);
    // a list's selection cleared; the fixture's view of the lists
    m.list_append(10, b"a");
    m.list_append(10, b"b");
    m.list_select(10, 1, false);
    m.list_append(14, b"x");
    assert_eq!(m.list_view(), vec![(10, Some(1), vec![b"a".to_vec(), b"b".to_vec()]), (14, None, vec![b"x".to_vec()])]);
    m.list_clear_selection(10);
    assert_eq!(m.list_selection_checked(10), None);
    // a file combo box refilled, a line put first
    m.combo_fill(44, vec![b"b.jpg".to_vec()]);
    m.combo_insert(44, b"<NONE>", 0);
    m.combo_insert(44, b"z.jpg", 9);
    assert_eq!(m.combo_lines(44), vec![b"<NONE>".to_vec(), b"b.jpg".to_vec(), b"z.jpg".to_vec()]);
    assert_eq!(m.combo_selection_checked(44), None);
}

#[test]
fn delete_question_tracks_the_original_file_and_screen_instance() {
    let mut nav = Nav::default();
    let source = FileSource { directory: b"save/".to_vec(), extension: b".ees".to_vec() };
    let fill = |m: &mut Model| {
        m.fill_files(4, vec![b"a".to_vec(), b"b".to_vec()], source.clone());
        m.list_select(4, 1, false);
    };
    nav.push(ScreenId::SaveGame, &[]);
    fill(nav.model_mut().unwrap());
    assert!(nav.delete_question(FORM_SAVE_GAME, 5).is_none());
    let request = nav.delete_question(FORM_SAVE_GAME, 4).unwrap();
    assert_eq!(request.path(), b"save/b.ees");
    let original = nav.model_mut().unwrap();
    original.fill_files(4, vec![b"b".to_vec(), b"c".to_vec()], source.clone());
    original.list_select(4, 1, false);
    nav.push(ScreenId::SaveGame, &[]);
    fill(nav.model_mut().unwrap());
    nav.file_deleted(request);
    assert_eq!(nav.model_mut().unwrap().list_count(4), 2);
    nav.pop(&[]);
    assert_eq!(nav.model_mut().unwrap().list_lines(4), [b"c".to_vec()]);
    assert_eq!(nav.model_mut().unwrap().list_selection_checked(4), Some(0));
    let stale = nav.delete_question(FORM_SAVE_GAME, 4).unwrap();
    nav.pop(&[]);
    nav.push(ScreenId::SaveGame, &[]);
    nav.model_mut().unwrap().fill_files(4, vec![b"c".to_vec()], source);
    assert!(nav.delete_row(&stale).is_none());
    nav.file_deleted(stale);
    assert_eq!(nav.model_mut().unwrap().list_count(4), 1);
}

#[test]
fn stacked_modal_dialogs_share_a_layer_but_keep_private_inputs_and_answers() {
    use super::super::modal_dialog::{Action, CTL_OK};
    use crate::screens::dialog::{request::Request, Display, EE_SCREENS_DIALOG_PASSWORD};
    let prompt = |message: &str| {
        let display = Display { mode: EE_SCREENS_DIALOG_PASSWORD, flag: true };
        Box::new(Modal::new(Request::new(message.as_bytes().to_vec(), [None, None]), display, |_| "OK".into()))
    };
    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    nav.push_entry(ScreenId::ModalDialog, &[], Some(prompt("first")));
    assert!(!nav.modal_action(&[], Action::SetEditText("private".into())));
    nav.push_entry(ScreenId::ModalDialog, &[], Some(prompt("second")));
    assert_eq!(nav.merged(&[]), [MAIN, FORM_MODAL_DIALOG, FORM_MODAL_DIALOG]);
    assert_eq!(nav.drawn(&[]), [(ScreenId::MainMenu, 0), (ScreenId::ModalDialog, 0)]);
    assert_eq!(nav.modal().unwrap().snapshot.message, "second");
    assert!(nav.modal().unwrap().snapshot.edit_text.is_empty());
    assert!(!nav.modal_action(&[EDITOR], Action::TriggerButton(CTL_OK)));
    assert!(nav.modal_action(&[], Action::TriggerButton(CTL_OK)));
    assert!(!nav.modal_action(&[], Action::TriggerButton(CTL_OK)));
    assert_eq!(nav.pop(&[]), Some(ScreenId::ModalDialog));
    assert_eq!(nav.modal().unwrap().snapshot.message, "first");
    assert_eq!(nav.modal().unwrap().snapshot.edit_text, "private");
    assert_eq!(nav.pop(&[]), Some(ScreenId::ModalDialog));
    assert!(nav.modal().is_none());
    assert_eq!(nav.top(&[]), Some(ScreenId::MainMenu));
}

#[test]
fn a_modal_dialog_is_pruned_with_its_toolkit_anchor() {
    use crate::screens::dialog::{request::Request, Display, EE_SCREENS_DIALOG_MESSAGE};
    let display = Display { mode: EE_SCREENS_DIALOG_MESSAGE, flag: false };
    let model = Modal::new(Request::new(Vec::new(), [None, None]), display, |_| String::new());
    let queued = ScreenRequest::Modal(Box::new(model));
    assert_eq!(queued.form(), Some(FORM_MODAL_DIALOG));
    let ScreenRequest::Modal(model) = queued else { unreachable!() };
    let mut nav = Nav::default();
    nav.push_entry(ScreenId::ModalDialog, &[EDITOR], Some(model));
    assert_eq!(nav.merged(&[EDITOR]), [EDITOR, FORM_MODAL_DIALOG]);
    nav.prune(&[]);
    assert!(nav.modal().is_none());
    assert_eq!(nav.merged(&[EDITOR]), [EDITOR]);
}
