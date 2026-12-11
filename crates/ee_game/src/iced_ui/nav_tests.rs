use super::*;

const MAIN: u32 = 12;
const CIV_BUILDER: u32 = 7;
const EDITOR: u32 = u32::MAX;

#[test]
fn the_model_backed_forms() {
    assert_eq!(model_backed(FORM_GAME_TOOLS), Some(ScreenId::GameTools));
    assert_eq!(model_backed(MAIN), Some(ScreenId::MainMenu));
    assert_eq!(model_backed(6), Some(ScreenId::SinglePlayer));
    assert_eq!(model_backed(FORM_CIV_CHOICE), Some(ScreenId::CivChoice));
    assert_eq!(model_backed(33), Some(ScreenId::CampaignScenario));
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
    m.set_backdrop(None);
    assert_eq!(m.backdrop(), None);
    let picture =
        super::super::theme::MapBackdrop { handle: super::super::theme::synthetic_background(9), width: 4, height: 3 };
    m.set_backdrop(Some(picture.clone()));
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
fn a_screen_request_names_its_screens_form() {
    assert_eq!(ScreenRequest::SwitchTo(ScreenId::Campaign).form(), Some(8));
    assert_eq!(ScreenRequest::Open(ScreenId::CustomCampaign).form(), Some(34));
    assert_eq!(ScreenRequest::Open(ScreenId::WonDialogs).form(), None);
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
}

#[test]
fn a_pushed_screen_is_up_over_its_forms() {
    let mut nav = Nav::default();
    assert_eq!(nav, Nav::default());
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
fn a_pop_closes_the_top_screen() {
    let mut nav = Nav::default();
    nav.push(ScreenId::GameTools, &[MAIN]);
    assert_eq!(nav.pop(&[MAIN]), Some(ScreenId::GameTools));
    assert_eq!(nav, Nav::default());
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
    assert_eq!(nav, Nav::default());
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
    assert_eq!(nav, Nav::default());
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
