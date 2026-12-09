//! Render-time font audit covering ALL 29 iced screens plus `text_input` / `text_editor` widgets.
//!
//! Every screen is rendered with real non-empty texts (resolved from `ee_base::util::strings::resource_string`
//! or populated WON/LAN lobby strings, never `Texts::default()` empty strings) through
//! [`ee_iced::FontAuditRenderer`] over `iced_tiny_skia::Renderer` so every `fill_paragraph`, `fill_editor`,
//! and `fill_text` call is intercepted and checked against [`ee_iced::check_builtin_font`].

use ee_iced::{audit_rendered_fonts, audit_rendered_fonts_with_count, FontAuditRenderer, Rgba};
use iced_core::{font::Weight, Element, Font, Pixels, Size, Theme};

use super::super::{
    campaign, campaign_editor, campaign_scenario, chat_input, chat_log, civ_builder, civ_choice, custom_campaign,
    diplomacy, editor_subscreens, editor_triggers, file_picker, game_tools, hud, lan_lobby, main_menu, pause_menu,
    post_game, random_map, save_game, scenario_editor, scenario_intro, settings, single_player, splash, theme,
    won_dialogs, won_internet, won_staging,
};

type AuditR = FontAuditRenderer<iced_tiny_skia::Renderer>;

const SIZE: Size = Size::new(1024.0, 768.0);

fn make_inner() -> iced_tiny_skia::Renderer {
    iced_tiny_skia::Renderer::new(theme::sans(Weight::Normal), Pixels(14.0))
}

fn audit_screen<M>(name: &str, element: Element<'_, M, Theme, AuditR>, min_calls: usize) -> usize {
    let (fonts, draw_calls) = audit_rendered_fonts_with_count(element, SIZE, make_inner())
        .unwrap_or_else(|errs| panic!("screen {name} failed render-time font audit: {errs:?}"));
    assert!(!fonts.is_empty(), "screen {name} rendered zero font families");
    assert!(
        draw_calls >= min_calls,
        "screen {name} rendered only {draw_calls} audited text call(s); expected at least {min_calls}"
    );
    draw_calls
}

fn solid(w: u32, h: u32) -> Rgba {
    Rgba { width: w, height: h, pixels: [128, 128, 128, 255].repeat((w * h) as usize) }
}

fn real_str(id: u32) -> String {
    u16::try_from(id)
        .ok()
        .and_then(ee_base::util::strings::resource_string)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("String {id}"))
}

fn lobby_lookup(res: &str, name: &str) -> Option<String> {
    let trailing_num: Option<u32> = name
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|idx| &name[idx + 1..])
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse().ok());
    if trailing_num.is_some_and(|n| n > 3) {
        return None;
    }
    Some(format!("{res} {name}"))
}

struct RealAuditHost;

impl crate::screens::menus::MenuHost for RealAuditHost {
    fn push(&mut self, _form: u32) {}
    fn pop(&mut self) {}
    fn switch_to(&mut self, _form: u32) {}
    fn set_open_event(&mut self, _form: u32, _event: u32) {}
    fn show(&mut self, _control: u32, _mode: u32) {}
    fn set_label(&mut self, _control: u32, _text: &[u8]) {}
    fn edit_text(&mut self, _control: u32) -> Vec<u8> {
        b"Augustus".to_vec()
    }
    fn set_edit_text(&mut self, _control: u32, _text: &[u8]) {}
    fn add_hot_key(&mut self, _key: u32, _m1: u32, _m2: u32, _event: u32) {}
    fn set_close_event(&mut self, _form: u32, _event: u32) {}
    fn set_trigger(&mut self, _form: u32, _control: u32, _trigger: u32, _event: u32) {}
    fn open_form(&mut self, _form: u32) {}
    fn entity_index(&mut self) -> u32 {
        0
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        real_str(id).into_bytes()
    }
    fn string_checked(&mut self, id: u32) -> Option<Vec<u8>> {
        Some(real_str(id).into_bytes())
    }
    fn message(&mut self, _text: &[u8], _last: bool) {}
    fn set_label_lines(&mut self, _form: u32, _control: u32, _text: &[u8]) {}
    fn text(&mut self, _which: u32, _arg: u32) -> Vec<u8> {
        b"v2.00".to_vec()
    }
    fn set_campaign(&mut self, _which: u32, _text: &[u8]) {}
    fn campaign_info(&mut self, _name: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        Some((b"Greek Campaign".to_vec(), b"Rise of Hellas".to_vec()))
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

impl crate::screens::save_load::SaveLoadHost for RealAuditHost {
    fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
        if op == crate::screens::custom_campaign::EE_SCREENS_OP_FORM_LIST_COUNT {
            2
        } else {
            0
        }
    }
    fn text(&mut self, _which: u32, arg: u32) -> Vec<u8> {
        format!("Empire Save {}", (arg & 0xffff) + 1).into_bytes()
    }
    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        real_str(id).into_bytes()
    }
}

impl crate::screens::lobby_form::LobbyHost for RealAuditHost {
    fn call(&mut self, _form: u32, op: u32, a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        use crate::screens::lobby_form::*;
        if op == EE_SCREENS_GAME_LE_RULE {
            match a {
                EE_SCREENS_LE_RULE_ENGINES => 2,
                EE_SCREENS_LE_RULE_MAP_SIZES => 2,
                EE_SCREENS_LE_RULE_MAP_SIZE_NAME => 20501,
                EE_SCREENS_LE_RULE_GENERATORS => 2,
                EE_SCREENS_LE_RULE_RESOURCE_LEVELS => 2,
                EE_SCREENS_LE_RULE_RESOURCE_LEVEL_NAME => 30116,
                EE_SCREENS_LE_RULE_EPOCHS => 2,
                EE_SCREENS_LE_RULE_EPOCH_TITLE => 30145,
                EE_SCREENS_LE_RULE_UNIT_MINIMUM => 100,
                EE_SCREENS_LE_RULE_UNIT_MAXIMUM => 400,
                EE_SCREENS_LE_RULE_UNIT_STEP => 100,
                EE_SCREENS_LE_RULE_WONDERS_MAXIMUM => 3,
                EE_SCREENS_LE_RULE_VARIANTS => 1,
                EE_SCREENS_LE_RULE_VARIANT_SELECTABLE => 1,
                EE_SCREENS_LE_RULE_VARIANT_NAME => 30248,
                EE_SCREENS_LE_RULE_DIFFICULTIES => 2,
                EE_SCREENS_LE_RULE_DIFFICULTY_NAME => 30248,
                EE_SCREENS_LE_RULE_SPEEDS => 2,
                EE_SCREENS_LE_RULE_SPEED_NAME => 30248,
                _ => 0,
            }
        } else {
            0
        }
    }
    fn text(&mut self, _form: u32, _which: u32, arg: u32) -> Vec<u8> {
        format!("Continental {}", arg + 1).into_bytes()
    }
    fn text_checked(&mut self, _form: u32, _which: u32, arg: u32) -> Option<Vec<u8>> {
        Some(format!("Option {}", arg + 1).into_bytes())
    }
    fn put_text(&mut self, _form: u32, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        real_str(id).into_bytes()
    }
    fn selection(&mut self, _form: u32, _control: u32) -> (bool, u32) {
        (true, 0)
    }
    fn player(&mut self, _source: u32, index: u32) -> crate::screens::lobby_form::LobbyPlayer {
        let mut p = crate::screens::lobby_form::LobbyPlayer::default();
        p.r.kind = if index == 0 { 1 } else { 0 };
        p.r.is_local = index == 0;
        p.r.citizens = 5;
        p.name = if index == 0 { b"Augustus".to_vec() } else { format!("CPU {}", index + 1).into_bytes() };
        p
    }
    fn put_player(&mut self, _source: u32, _index: u32, _player: &crate::screens::lobby_form::LobbyPlayer) {}
    fn options(&mut self, _source: u32) -> crate::screens::lobby_form::EeScreensLobbyOptionsRecord {
        crate::screens::lobby_form::EeScreensLobbyOptionsRecord::default()
    }
}

impl crate::screens::settings_form::SettingsHost for RealAuditHost {
    fn group(&mut self, _form: Option<u32>, _group: u32, _enable: bool) {}
    fn background(&mut self, _form: Option<u32>, _id: u32, _visible: bool) {}
    fn checkbox(&mut self, _control: u32) -> bool {
        true
    }
    fn set_checkbox(&mut self, _control: u32, _checked: bool) {}
    fn radio(&mut self, _control: u32) -> bool {
        false
    }
    fn check_radio(&mut self, _control: u32) {}
    fn range(&mut self, _control: u32) -> i32 {
        50
    }
    fn set_range(&mut self, _control: u32, _value: i32) {}
    fn entity_range(&mut self) -> i32 {
        50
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
        real_str(id).into_bytes()
    }
    fn question(&mut self, _text: &[u8]) {}
    fn pop(&mut self) {}
    fn call(&mut self, _op: u32) {}
    fn call_with(&mut self, _op: u32, _a: u32, _b: u32) -> u32 {
        1
    }
    fn settings(&mut self, _defaults: bool) -> crate::screens::settings_form::EeScreensSettingsRecord {
        crate::screens::settings_form::EeScreensSettingsRecord::default()
    }
    fn put_settings(&mut self, _settings: &crate::screens::settings_form::EeScreensSettingsRecord) {}
    fn text(&mut self, _which: u32, _arg: u32) -> Vec<u8> {
        b"Default Audio\0".to_vec()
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

impl crate::screens::main_game_options::OptionsHost for RealAuditHost {
    fn call(&mut self, _op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
        0
    }
    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) {}
    fn string(&mut self, id: u32) -> Vec<u8> {
        real_str(id).into_bytes()
    }
}

impl crate::screens::chat::ChatHost for RealAuditHost {
    fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
        if op == crate::screens::chat::EE_SCREENS_GAME_CL_COUNT {
            2
        } else {
            0
        }
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        if which == crate::screens::chat::EE_SCREENS_TEXT_CL_NAME {
            format!("Player {}", arg + 1).into_bytes()
        } else {
            format!("Attack at dawn ({})!", arg + 1).into_bytes()
        }
    }
    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) {}
    fn string(&mut self, id: u32) -> Vec<u8> {
        real_str(id).into_bytes()
    }
}

impl crate::screens::post_game::PostGameHost for RealAuditHost {
    fn call(&mut self, _op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        0
    }
    fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
        if which == crate::screens::menus::EE_SCREENS_TEXT_STRING {
            Some(real_str(arg).into_bytes())
        } else {
            Some(format!("Player {}", arg + 1).into_bytes())
        }
    }
    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }
    fn history(&mut self) -> crate::screens::post_game::EeScreensPgsHistory {
        crate::screens::post_game::EeScreensPgsHistory {
            records: 0,
            start_time: 0,
            end_time: 600,
            current_record: -1,
            tile_count: 1000,
            victory_enabled: true,
            is_scenario: false,
            is_campaign: false,
            current_slot: 0,
            levels: [0; 5],
        }
    }
    fn record(&mut self, _index: u32) -> crate::screens::post_game::EeScreensPgsRecord {
        unreachable!("records == 0")
    }
}

impl scenario_editor::ScenarioEditorHost for RealAuditHost {
    fn string(&mut self, id: u32) -> String {
        real_str(id)
    }
    fn label_text(&mut self, _control: u32) -> String {
        "Grassland".into()
    }
    fn list_lines(&mut self, _control: u32) -> Vec<String> {
        vec!["Grass".into(), "Desert Sand".into()]
    }
    fn active_tab_index(&mut self) -> usize {
        2
    }
    fn ui_hidden(&mut self) -> bool {
        false
    }
}

impl editor_subscreens::EditorSubscreensHost for RealAuditHost {
    fn string(&mut self, id: u32) -> String {
        real_str(id)
    }
    fn label_text(&mut self, _control: u32) -> String {
        "500".into()
    }
    fn list_lines(&mut self, _control: u32) -> Vec<String> {
        vec!["Rome".into(), "Greece".into()]
    }
    fn active_tab_index(&mut self) -> usize {
        5
    }
}

impl editor_triggers::EditorTriggersHost for RealAuditHost {
    fn string(&mut self, id: u32) -> String {
        real_str(id)
    }
    fn label_text(&mut self, _control: u32) -> String {
        "Victory Trigger".into()
    }
    fn list_lines(&mut self, _control: u32) -> Vec<String> {
        vec!["Trigger 1".into(), "Trigger 2".into()]
    }
    fn list_selection(&mut self, _control: u32) -> Option<usize> {
        Some(0)
    }
    fn is_visible(&mut self, _control: u32) -> bool {
        true
    }
    fn is_checked(&mut self, _control: u32) -> bool {
        false
    }
}

impl campaign_editor::CampaignEditorUiHost for RealAuditHost {
    fn string(&mut self, id: u32) -> String {
        real_str(id)
    }
    fn edit_text(&mut self, _control: u32) -> String {
        "Greek Odyssey".into()
    }
    fn list_lines(&mut self, _control: u32) -> Vec<String> {
        vec!["Troy.scn".into(), "Marathon.scn".into()]
    }
    fn list_selected(&mut self, _control: u32) -> Option<usize> {
        Some(0)
    }
    fn combo_lines(&mut self, _control: u32) -> Vec<String> {
        vec!["(None)".into()]
    }
    fn combo_selected(&mut self, _control: u32) -> Option<usize> {
        Some(0)
    }
    fn is_unlocked(&mut self) -> bool {
        true
    }
}

#[test]
fn font_audit_catches_unknown_family_in_text_and_text_input() {
    assert!(theme::load_runtime_fonts_for_locale(None).is_empty());

    for bad in ["NoSuchFontFamily", "Arial"] {
        let bad_text: Element<'_, (), Theme, AuditR> =
            iced_widget::text("Bad text").font(Font::with_name(bad)).size(14.0).into();
        let err = audit_rendered_fonts(bad_text, SIZE, make_inner())
            .expect_err(&format!("text with {bad:?} must fail font audit"));
        assert!(err.iter().any(|e| e.contains(bad)), "expected {bad:?} in {err:?}");

        let bad_input: Element<'_, String, Theme, AuditR> = iced_widget::text_input("Placeholder", "Typed")
            .font(Font::with_name(bad))
            .size(14.0)
            .on_input(|s| s)
            .into();
        let err = audit_rendered_fonts(bad_input, SIZE, make_inner())
            .expect_err(&format!("text_input with {bad:?} must fail font audit"));
        assert!(err.iter().any(|e| e.contains(bad)), "expected {bad:?} in {err:?}");
    }
}

#[test]
fn all_29_iced_screens_pass_render_time_font_audit() {
    theme::load_test_fonts();
    assert!(theme::load_runtime_fonts_for_locale(None).is_empty());
    let mut host = RealAuditHost;
    let mut audited = 0usize;
    let mut total_calls = 0usize;

    // 1. main_menu (real English string-table texts)
    let s = main_menu::MainMenu::new(main_menu::Assets::synthetic(), main_menu::Texts::read(&mut host));
    total_calls += audit_screen("main_menu", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 2. single_player (real English string-table texts + player name input)
    let s = single_player::SinglePlayer::new(single_player::Assets::synthetic(), single_player::Texts::read(&mut host));
    total_calls += audit_screen("single_player", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 3. settings (real English string-table texts across video/audio/interface labels & combos)
    let s = settings::SettingsScreen::new(settings::Assets::synthetic(), settings::Texts::read(&mut host, false));
    total_calls += audit_screen("settings", s.view::<AuditR>(SIZE), 10);
    audited += 1;

    // 4. random_map (real English string-table texts + 8 player slots + 10 combos + 5 checkboxes)
    let s = random_map::RandomMap::new(random_map::Assets::synthetic(), random_map::Snapshot::read(&mut host));
    total_calls += audit_screen("random_map", s.view::<AuditR>(SIZE), 15);
    audited += 1;

    // 5. campaign (real English string-table texts)
    let s = campaign::CampaignPicker::new(campaign::Assets::synthetic(), campaign::Texts::read(&mut host));
    total_calls += audit_screen("campaign", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 6. load_save (file_picker LoadGame with real English texts + 2 save files)
    let s = file_picker::FilePicker::new(
        file_picker::FilePickerKind::LoadGame,
        file_picker::Assets::synthetic(),
        file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::LoadGame),
    );
    total_calls += audit_screen("load_save", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 7. scenario_picker (file_picker Scenario with real English texts + 2 scenario files)
    let s = file_picker::FilePicker::new(
        file_picker::FilePickerKind::Scenario,
        file_picker::Assets::synthetic(),
        file_picker::Snapshot::read(&mut host, file_picker::FilePickerKind::Scenario),
    );
    total_calls += audit_screen("scenario_picker", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 8. pause_menu (real English string-table texts)
    let s = pause_menu::PauseMenu::new(pause_menu::Assets::synthetic(), pause_menu::Texts::read(&mut host));
    total_calls += audit_screen("pause_menu", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 9. chat_log (real English string-table texts + 2 chat lines)
    let s = chat_log::ChatLogDialog::new(chat_log::Assets::synthetic(), chat_log::Texts::read(&mut host));
    total_calls += audit_screen("chat_log", s.view::<AuditR>(SIZE), 4);
    audited += 1;

    // 10. post_game (real English string-table texts)
    let s = post_game::PostGameScreen::new(post_game::Assets::synthetic(), post_game::Texts::read(&mut host));
    total_calls += audit_screen("post_game", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 11. civ_builder (main screen + Save dialog text_input + Name dialog text_input)
    let mut cb_snap = civ_builder::Snapshot::default();
    cb_snap.main.civ_name = "Rome".into();
    cb_snap.main.purchased_label = "Purchased Bonuses".into();
    cb_snap.main.available_label = "Available Bonuses".into();
    cb_snap.main.cost_label = "Cost".into();
    cb_snap.main.new_civ_label = "Rename".into();
    cb_snap.main.show_new_civ = true;
    cb_snap.main.available = vec![civ_builder::UpgradeRow::Upgrade {
        line: 0,
        upgrade_id: 1,
        label: "20% Attack".into(),
        points: "15".into(),
        selected: true,
    }];
    let s = civ_builder::CivBuilderScreen::new(civ_builder::Assets::synthetic(), cb_snap.clone());
    total_calls += audit_screen("civ_builder", s.view::<AuditR>(SIZE), 5);
    cb_snap.dialog = civ_builder::DialogSnapshot::Save {
        title: "Save Civilization".into(),
        name_label: "Name".into(),
        name: "MyCiv".into(),
        files: vec!["Rome.civ".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
    };
    let s_save = civ_builder::CivBuilderScreen::new(civ_builder::Assets::synthetic(), cb_snap.clone());
    total_calls += audit_screen("civ_builder (save dialog)", s_save.view::<AuditR>(SIZE), 5);
    cb_snap.dialog = civ_builder::DialogSnapshot::Name {
        title: "Name Civilization".into(),
        name: "MyCiv".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
    };
    let s_name = civ_builder::CivBuilderScreen::new(civ_builder::Assets::synthetic(), cb_snap);
    total_calls += audit_screen("civ_builder (name dialog)", s_name.view::<AuditR>(SIZE), 4);
    audited += 1;

    // 12. hud (multiple live text controls: resources + population + epoch)
    let hud_snap = hud::Snapshot {
        controls: vec![
            hud::LiveControl {
                index: 0,
                rect_frac: [0.02, 0.01, 0.12, 0.04],
                text: "Food: 500".into(),
                pressed: false,
                disabled: false,
                queue_count: 0,
                button_icon_id: None,
                attr_icons: (None, None),
                status: None,
                status_detail: None,
                help: String::new(),
            },
            hud::LiveControl {
                index: 1,
                rect_frac: [0.15, 0.01, 0.25, 0.04],
                text: "Wood: 350".into(),
                pressed: false,
                disabled: false,
                queue_count: 0,
                button_icon_id: None,
                attr_icons: (None, None),
                status: None,
                status_detail: None,
                help: String::new(),
            },
            hud::LiveControl {
                index: 3,
                rect_frac: [0.28, 0.01, 0.38, 0.04],
                text: "Gold: 200".into(),
                pressed: false,
                disabled: false,
                queue_count: 0,
                button_icon_id: None,
                attr_icons: (None, None),
                status: None,
                status_detail: None,
                help: String::new(),
            },
            hud::LiveControl {
                index: 4,
                rect_frac: [0.41, 0.01, 0.51, 0.04],
                text: "Pop: 12/25".into(),
                pressed: false,
                disabled: false,
                queue_count: 0,
                button_icon_id: None,
                attr_icons: (None, None),
                status: None,
                status_detail: None,
                help: String::new(),
            },
        ],
        ..hud::Snapshot::default()
    };
    let s = hud::HudScreen::new(hud::Assets::synthetic(), hud_snap);
    total_calls += audit_screen("hud", s.view::<AuditR>(SIZE), 2);
    audited += 1;

    // 13. save_game (real English texts + file list + text_input)
    let s = save_game::SaveGameDialog::new(save_game::Assets::synthetic(), save_game::Snapshot::read(&mut host));
    total_calls += audit_screen("save_game", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 14. game_tools (real English string-table texts)
    let s = game_tools::GameTools::new(game_tools::Assets::synthetic(), game_tools::Texts::read(&mut host));
    total_calls += audit_screen("game_tools", s.view::<AuditR>(SIZE), 4);
    audited += 1;

    // 15. scenario_intro
    let si_snap = scenario_intro::Snapshot {
        button_labels: vec![
            "Map".into(),
            "Briefing".into(),
            "History".into(),
            "Hints".into(),
            "Audio".into(),
            "Start".into(),
            "Back".into(),
        ],
        no_description: "No description.".into(),
        briefing: "Defend the pass at Thermopylae.".into(),
        history: "480 BC.".into(),
        hints: "Hold the narrow pass.".into(),
        has_map: false,
        has_sound: false,
        in_game: false,
        backdrop: None,
    };
    let s = scenario_intro::ScenarioIntroDialog::new(scenario_intro::Assets::synthetic(), si_snap);
    total_calls += audit_screen("scenario_intro", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 16. diplomacy
    let dip_snap = diplomacy::Snapshot {
        title: "Diplomacy".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
        chat_header: "Chat".into(),
        player_header: "Player".into(),
        civ_header: "Civilization".into(),
        stance_header: "Relationship".into(),
        ally_header: "Ally".into(),
        ..Default::default()
    };
    let s = diplomacy::DiplomacyDialog::new(diplomacy::Assets::synthetic(), dip_snap);
    total_calls += audit_screen("diplomacy", s.view::<AuditR>(SIZE), 5);
    audited += 1;

    // 17. scenario_editor (real English string-table texts)
    let chrome = scenario_editor::EditorChromeAssets::from_textures(&solid(16, 16), &solid(256, 256), &solid(256, 256));
    let se_snap = scenario_editor::Snapshot::read(&mut host);
    let s = scenario_editor::ScenarioEditorScreen::new(scenario_editor::Assets { chrome: chrome.clone() }, se_snap);
    total_calls += audit_screen("scenario_editor", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 18. custom_campaign
    let cc_snap = custom_campaign::Snapshot {
        title: "Custom Campaigns".into(),
        list_label: "Campaigns".into(),
        description_label: "Description".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
        campaigns: vec!["Greek Odyssey".into(), "Roman Empire".into()],
        selected: Some(0),
        description: "Conquer the ancient world.".into(),
    };
    let s = custom_campaign::CustomCampaignDialog::new(custom_campaign::Assets::synthetic(), cc_snap);
    total_calls += audit_screen("custom_campaign", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 19. campaign_scenario
    let cs_snap = campaign_scenario::Snapshot {
        title: "Greek Campaign".into(),
        select_label: "Select Scenario".into(),
        intro_label: "Scenario Intro".into(),
        difficulty_label: "Difficulty".into(),
        difficulties: vec!["Easy".into(), "Normal".into(), "Hard".into()],
        start_label: "Start".into(),
        back_label: "Back".into(),
        scenarios: vec!["Troy".into(), "Marathon".into()],
        selected_scenario: Some(0),
        description: "Siege of Troy.".into(),
        ..Default::default()
    };
    let s = campaign_scenario::CampaignScenarioScreen::new(campaign_scenario::Assets::synthetic(), cs_snap);
    total_calls += audit_screen("campaign_scenario", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 20. civ_choice
    let civ_snap = civ_choice::Snapshot {
        title: "Choose Civilization".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
        civs: vec![
            civ_choice::ListRow::Header { text: "Ancient".into(), bold: true },
            civ_choice::ListRow::Item { line: 1, text: "Greece".into() },
            civ_choice::ListRow::Item { line: 2, text: "Rome".into() },
        ],
        selected: Some(1),
        ..Default::default()
    };
    let s = civ_choice::CivChoiceScreen::new(civ_choice::Assets::synthetic(), civ_snap);
    total_calls += audit_screen("civ_choice", s.view::<AuditR>(SIZE), 4);
    audited += 1;

    // 21. chat_input (real English string-table texts + typed chat text_input)
    let mut ci_snap = chat_input::Snapshot::read(&mut host);
    ci_snap.text = "gl hf".into();
    let s = chat_input::ChatInputDialog::new(chat_input::Assets::synthetic(), ci_snap);
    total_calls += audit_screen("chat_input", s.view::<AuditR>(SIZE), 4);
    audited += 1;

    // 22. splash (registration + copyright + loading label + 2 player progress rows)
    let sp_snap = splash::Snapshot {
        registered_to: "Registered to: Augustus".into(),
        copyright: "Copyright Stainless Steel Studios".into(),
        load_current: 60,
        load_max: 100,
        load_label: "Loading Empire Earth...".into(),
        players: vec![
            splash::PlayerProgress { name: "Augustus".into(), current: 100, max: 100 },
            splash::PlayerProgress { name: "Pericles".into(), current: 60, max: 100 },
        ],
    };
    let s = splash::SplashScreen::new(splash::Assets::synthetic(), sp_snap);
    total_calls += audit_screen("splash", s.view::<AuditR>(SIZE), 4);
    audited += 1;

    // 23. editor_subscreens (real English string-table texts)
    let mut esub_snap = editor_subscreens::Snapshot::read(&mut host);
    esub_snap.active_subscreen = editor_subscreens::SubscreenKind::Players;
    let s = editor_subscreens::EditorSubscreensScreen::new(
        editor_subscreens::Assets { full_bg: chrome.panel_bg.clone(), chrome: chrome.clone() },
        esub_snap,
    );
    total_calls += audit_screen("editor_subscreens", s.view::<AuditR>(SIZE), 8);
    audited += 1;

    // 24. campaign_editor (real English string-table texts + multiple text_inputs)
    let ce_assets = campaign_editor::Assets {
        background: solid(16, 16).handle(),
        button: theme::gold_button_skin(&solid(256, 256)),
        controls: theme::control_skins(&solid(128, 128)),
    };
    let ce_snap = campaign_editor::Snapshot::read(&mut host);
    let s = campaign_editor::CampaignEditorScreen::new(ce_assets, ce_snap);
    total_calls += audit_screen("campaign_editor", s.view::<AuditR>(SIZE), 10);
    audited += 1;

    // 25. editor_triggers (real English string-table texts + Conditions workbench)
    let mut et_snap = editor_triggers::Snapshot::read(&mut host);
    et_snap.ui_hidden = false;
    et_snap.active_sub = editor_triggers::TriggerSubScreen::Conditions;
    et_snap.has_live_entries = true;
    et_snap.selected_entry = Some(1);
    et_snap.condition_type = editor_triggers::ConditionType::PlayerAttribute;
    let s = editor_triggers::EditorTriggersScreen::new(editor_triggers::Assets { chrome }, et_snap);
    total_calls += audit_screen("editor_triggers", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 26. lan_lobby (populated lobby Texts + player name + chat + game row)
    let lan_snap = lan_lobby::Snapshot {
        mode: lan_lobby::ViewMode::Browser,
        texts: lan_lobby::Texts::read(lobby_lookup),
        player_name: "Augustus".into(),
        games: vec![lan_lobby::LanGameRow {
            key: Default::default(),
            name: "Roman Conquest".into(),
            players: 2,
            max_players: 8,
            in_progress: false,
            has_password: false,
            joinable: true,
            ..Default::default()
        }],
        selected_game: Some(Default::default()),
        chat: vec![lan_lobby::ChatEntry {
            sender: "Augustus".into(),
            text: "Ready for LAN match!".into(),
            team: false,
            whisper: false,
        }],
        ..Default::default()
    };
    let s = lan_lobby::LanLobbyScreen::new(lan_lobby::Assets::synthetic(), lan_snap);
    total_calls += audit_screen("lan_lobby", s.view::<AuditR>(SIZE), 8);
    audited += 1;

    // 27. won_internet (populated WON Texts + MOTD + username text_input)
    let won_snap = won_internet::WonInternetSnapshot {
        texts: won_internet::Texts::read(lobby_lookup),
        motd: "Welcome to Empire Earth Online.".into(),
        server_news: "Tournament begins Saturday.".into(),
        username: "Augustus".into(),
        ..Default::default()
    };
    let s = won_internet::WonRootScreen::new(won_internet::Assets::synthetic(), won_snap);
    total_calls += audit_screen("won_internet", s.view::<AuditR>(SIZE), 8);
    audited += 1;

    // 28. won_dialogs (populated WON Texts + DirectConnect text_inputs & saved entry)
    let dlg = won_dialogs::WonDialog::DirectConnect(won_dialogs::DirectConnectDialog::new(
        33334,
        vec![won_dialogs::DirectConnectEntry { name: "LAN Host".into(), address: "192.168.1.10".into(), port: 33334 }],
    ));
    let s = won_dialogs::WonDialogsScreen::new(
        won_dialogs::Assets::synthetic(),
        won_dialogs::Texts::read(lobby_lookup),
        dlg,
    );
    total_calls += audit_screen("won_dialogs", s.view::<AuditR>(SIZE), 6);
    audited += 1;

    // 29. won_staging (populated WON staging Texts + host slot + chat + map types)
    let mut ws_snap = won_staging::Snapshot {
        texts: won_staging::Texts::read(lobby_lookup),
        map_types: vec!["Continental".into(), "Highlands".into()],
        colors: vec![[0, 0, 255], [255, 0, 0], [0, 180, 0]],
        local_player_name: "Augustus".into(),
        status_banner: "Waiting for players...".into(),
        chat: vec![won_staging::ChatEntry {
            sender: "Augustus".into(),
            text: "Pick your civ!".into(),
            is_system: false,
            is_team: false,
        }],
        ..Default::default()
    };
    ws_snap.slots[0].kind = won_staging::SlotKind::Human {
        player_id: 1,
        name: "Augustus".into(),
        is_host: true,
        is_local: true,
        ping_ms: 15,
    };
    let s = won_staging::WonStagingScreen::new(won_staging::Assets::synthetic(), ws_snap);
    total_calls += audit_screen("won_staging", s.view::<AuditR>(SIZE), 10);
    audited += 1;

    assert_eq!(audited, 29, "every one of the 29 iced screens must be audited");
    eprintln!("OK: audited {audited} iced screens with {total_calls} total non-empty text draw calls");
}
