//! Level 1-3 unit tests for the iced Settings screen: logic, `Texts::read` over a fake `SettingsHost`, layout scaling,
//! headless interaction via `iced_test::Simulator` on `iced_tiny_skia`, probe listing, and CPU pixel snapshot hashes
//! for all three tabs (`Video`, `Audio`, `Interface`).

use super::*;
use crate::screens::settings::EeScreensVideoMode;
use crate::screens::settings_form::{
    event_for_control, EeScreensSettingsRecord, EE_SCREENS_GS_ADVANCED_CHANGED, EE_SCREENS_GS_IN_GAME_OK,
    EE_SCREENS_GS_OUT_OF_GAME_OK, EE_SCREENS_GS_PORT_QUALITY,
};
use crate::screens::settings_model::{specs, SettingsControls, Trigger, TRIGGER_BUTTON_UP, TRIGGER_SELECTION};
use iced_core::{Rectangle, Settings, Theme};
use iced_test::simulator::Simulator;
use SettingsAct::{Check, Click, Pick, Radio, Range};

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

fn sample_texts() -> Texts {
    Texts {
        video_tab: "Video".into(),
        audio_tab: "Audio".into(),
        interface_tab: "Interface".into(),
        ok: "OK".into(),
        cancel: "Cancel".into(),
        restore_defaults: "Reset Defaults".into(),
        video_title: "Video Settings".into(),
        graphics_options_title: "Graphics Options".into(),
        show_blood: "Show Blood".into(),
        model_detail: "Model Detail".into(),
        effect_detail: "Effect Detail".into(),
        high: "High".into(),
        medium: "Medium".into(),
        low: "Low".into(),
        shadows: "Shadows".into(),
        clouds: "Clouds".into(),
        battlefield_ambients: "Battlefield ambients".into(),
        window_modes: vec!["Display: Full Screen".into(), "Display: Windowed".into()],
        ui_scales: vec!["UI Scale: Auto".into(), "UI Scale: 100%".into()],
        render_resolutions: vec!["Render Resolution: 100%".into(), "Render Resolution: 75%".into()],
        texture_resolutions: vec!["Textures: Original".into(), "Textures: 2x".into(), "Textures: 4x".into()],
        frame_rates: vec!["Frame Rate: V-Sync".into(), "Frame Rate: 60".into()],
        texture_filterings: vec![
            "Filtering: Point".into(),
            "Filtering: Linear".into(),
            "Filtering: Anisotropic 8x".into(),
        ],
        brightnesses: vec![
            "Brightness: 70%".into(),
            "Brightness: 80%".into(),
            "Brightness: 90%".into(),
            "Brightness: 100%".into(),
        ],
        qualities: vec![
            "Quality: Lowest".into(),
            "Quality: Low".into(),
            "Quality: Medium".into(),
            "Quality: High".into(),
            "Quality: Highest".into(),
            "Quality: Custom".into(),
        ],
        audio_title: "Music Settings".into(),
        music_volume: "Music Volume".into(),
        music_quality: "Music Quality".into(),
        off: "Off".into(),
        min: "Min".into(),
        max: "Max".into(),
        sound_fx_title: "Sound Effects Settings".into(),
        sound_volume: "Sound Volume".into(),
        test_sound: "Test Sound Volume".into(),
        master_volume: "Master Volume".into(),
        max_sounds: "Max Number of Sounds".into(),
        best: "Best".into(),
        performance: "Performance".into(),
        ambient_sounds: "Ambient Sounds".into(),
        mute_in_background: "Mute When in Background".into(),
        output_devices: vec!["Output: System Default".into(), "Speakers".into()],
        interface_title: "Interface Settings".into(),
        side_scroll: "Side Scroll Speed".into(),
        grab_scroll: "Grab Scroll Speed".into(),
        slow: "Slow".into(),
        fast: "Fast".into(),
        mouse_sensitivity: "Mouse Sensitivity".into(),
        mouse_orientation: "Mouse Orientation".into(),
        right_handed: "Right-Handed Mouse".into(),
        left_handed: "Left-Handed Mouse".into(),
        save_options_title: "Save Options".into(),
        autosave_freq: "Autosave Frequency".into(),
        autosaves_to_keep: "Autosaves to Keep".into(),
        off_number: "Off".into(),
        zoom_outs: vec![
            "Maximum Zoom Out: 100%".into(),
            "Maximum Zoom Out: 125%".into(),
            "Maximum Zoom Out: 150%".into(),
            "Maximum Zoom Out: 175%".into(),
            "Maximum Zoom Out: 200%".into(),
        ],
        help_video_tab: "Video settings help".into(),
        help_audio_tab: "Audio settings help".into(),
        help_interface_tab: "Interface settings help".into(),
        initial: InitialState::default(),
        ..Texts::default()
    }
}

fn screen() -> SettingsScreen {
    theme::load_test_fonts();
    SettingsScreen::new(Assets::synthetic(), sample_texts())
}

fn simulator(s: &SettingsScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

/// Minimal fake `SettingsHost` for `Texts::read` verification (records any unwanted mutations).
#[derive(Default)]
struct FakeSettingsHost {
    mutations: usize,
}

impl SettingsHost for FakeSettingsHost {
    fn group(&mut self, _: Option<u32>, _: u32, _: bool) {
        self.mutations += 1;
    }
    fn background(&mut self, _: Option<u32>, _: u32, _: bool) {
        self.mutations += 1;
    }
    fn checkbox(&mut self, c: u32) -> bool {
        matches!(c, CTL_SHOW_BLOOD | CTL_SHADOWS | CTL_CLOUDS | CTL_AMBIENT_SOUNDS | CTL_MUTE_IN_BACKGROUND)
    }
    fn set_checkbox(&mut self, _: u32, _: bool) {
        self.mutations += 1;
    }
    fn radio(&mut self, c: u32) -> bool {
        matches!(c, 75 | 79 | CTL_REVERB_ON | CTL_RIGHT_HANDED)
    }
    fn check_radio(&mut self, _: u32) {
        self.mutations += 1;
    }
    fn range(&mut self, c: u32) -> i32 {
        match c {
            CTL_MUSIC_VOLUME => 65,
            CTL_SOUND_VOLUME => 80,
            CTL_MASTER_VOLUME => 90,
            CTL_MAX_SOUNDS => 120,
            CTL_SIDE_SCROLL => 250,
            CTL_GRAB_SCROLL => 40,
            CTL_MOUSE_SENSITIVITY => 50,
            CTL_AUTOSAVE_MINUTES => 15,
            CTL_AUTOSAVE_COUNT => 8,
            _ => 0,
        }
    }
    fn set_range(&mut self, _: u32, _: i32) {
        self.mutations += 1;
    }
    fn entity_range(&mut self) -> i32 {
        0
    }
    fn combo_selection(&mut self, c: u32) -> (i32, u32) {
        match c {
            CTL_WINDOW_MODE => (0, 1),
            CTL_QUALITY => (0, 4),
            CTL_OUTPUT_DEVICE => (0, 1),
            _ => (0, 0),
        }
    }
    fn list_selection(&mut self, _: u32) -> (i32, u32) {
        (0, 0)
    }
    fn combo_select(&mut self, _: u32, _: u32) {
        self.mutations += 1;
    }
    fn list_select(&mut self, _: u32, _: u32) {
        self.mutations += 1;
    }
    fn combo_clear(&mut self, _: u32) {
        self.mutations += 1;
    }
    fn list_clear(&mut self, _: u32) {
        self.mutations += 1;
    }
    fn combo_append(&mut self, _: u32, _: &[u8]) {
        self.mutations += 1;
    }
    fn combo_insert(&mut self, _: u32, _: u32, _: &[u8]) {
        self.mutations += 1;
    }
    fn list_append(&mut self, _: u32, _: &[u8]) {
        self.mutations += 1;
    }
    fn combo_data(&mut self, _: u32, _: u32) -> Vec<u8> {
        Vec::new()
    }
    fn list_data(&mut self, _: u32, _: u32) -> Vec<u8> {
        Vec::new()
    }
    fn release_mouse(&mut self, _: u32) {
        self.mutations += 1;
    }
    fn show(&mut self, _: u32, _: u32) {
        self.mutations += 1;
    }
    fn label_number(&mut self, _: u32, _: i32) {
        self.mutations += 1;
    }
    fn entity_id(&mut self) -> Option<u32> {
        None
    }
    fn control_id(&mut self, _: u32) -> u32 {
        0
    }
    fn trigger(&mut self, _: u32, _: u32, _: u32) {
        self.mutations += 1;
    }
    fn slider_label(&mut self, _: u32, _: u32, _: Option<u32>) {
        self.mutations += 1;
    }
    fn music_file(&mut self) -> Vec<u8> {
        Vec::new()
    }
    fn set_music_file(&mut self, _: &[u8]) {
        self.mutations += 1;
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }
    fn question(&mut self, _: &[u8]) {
        self.mutations += 1;
    }
    fn pop(&mut self) {
        self.mutations += 1;
    }
    fn call(&mut self, _: u32) {
        self.mutations += 1;
    }
    fn call_with(&mut self, op: u32, _: u32, _: u32) -> u32 {
        if op == EE_SCREENS_GAME_NOT_KOREAN {
            1
        } else {
            0
        }
    }
    fn settings(&mut self, _: bool) -> EeScreensSettingsRecord {
        EeScreensSettingsRecord::default()
    }
    fn put_settings(&mut self, _: &EeScreensSettingsRecord) {
        self.mutations += 1;
    }
    fn output_devices(&mut self) -> Vec<Vec<u8>> {
        vec![b"Headphones".to_vec(), b"Speakers".to_vec()]
    }
    fn text(&mut self, _: u32, _: u32) -> Vec<u8> {
        panic!("the settings view must use the form's device order without querying the system again")
    }
    fn put_text(&mut self, _: u32, _: u32, _: &[u8]) {
        self.mutations += 1;
    }
    fn modes(&mut self, _: u32, _: u32) -> Vec<EeScreensVideoMode> {
        Vec::new()
    }
    fn current_mode(&mut self, _: u32) -> EeScreensVideoMode {
        EeScreensVideoMode::default()
    }
    fn game_size(&mut self, _: u32, _: bool) -> (u32, u32) {
        (1024, 768)
    }
}

// ---- Level 1: Logic, Texts, Layout

/// The database supplies the controls. The opener registers the OK and port quality events.
fn settings_model() -> SettingsControls {
    let mut controls = SettingsControls::default();
    controls.build(specs(&UiDb::repo(), FORM_SETTINGS, &mut |_| Vec::new()));
    controls.set_trigger(CTL_QUALITY, Trigger { kind: TRIGGER_SELECTION, event: EE_SCREENS_GS_PORT_QUALITY });
    controls
}

fn check_event(screen: &mut SettingsScreen, model: &mut SettingsControls, message: Message, expected: u32) {
    let action = screen.update(message).expect("a control operation");
    assert!(action.plays_click_sound());
    model.act(action.control, action.act);
    assert_eq!(model.fired.pop_front(), Some((expected, action.control)));
    assert!(model.fired.is_empty());
}

#[test]
fn fixture_queues_the_same_control_changes_and_rejects_unusable_targets() {
    use crate::iced_ui::FixtureAct;

    let mut screen = screen();
    let controls = settings_model();
    let fixture = |control, input| Action::from_fixture(&controls, control, input);
    for (control, input, message) in [
        (CTL_CANCEL, FixtureAct::Click, Message::Cancel),
        (CTL_SHADOWS, FixtureAct::Check(false), Message::Shadows(false)),
        (CTL_MUSIC_OFF, FixtureAct::Check(true), Message::MusicQuality(MusicQuality::Off)),
        (CTL_QUALITY, FixtureAct::Pick(1), Message::QualityPreset(1)),
        (CTL_MUSIC_VOLUME, FixtureAct::Range(42), Message::MusicVolume(42)),
    ] {
        assert_eq!(fixture(control, input), screen.update(message));
    }
    assert_eq!(fixture(u32::MAX, FixtureAct::Check(true)), None);
    assert_eq!(fixture(CTL_MUSIC_VOLUME, FixtureAct::Click), None);
    assert_eq!(fixture(CTL_MUSIC_OFF, FixtureAct::Check(false)), None);
    assert_eq!(fixture(CTL_QUALITY, FixtureAct::Pick(6)), None);
    assert_eq!(fixture(CTL_CANCEL, FixtureAct::Range(12)), None);
}

#[test]
fn tab_and_button_events_come_from_the_model() {
    let mut s = screen();
    let mut controls = settings_model();
    assert_eq!(s.active_tab(), Tab::Video);
    for (tab, event) in [(Tab::Audio, 49), (Tab::Interface, 50), (Tab::Video, 48)] {
        check_event(&mut s, &mut controls, Message::SelectTab(tab), event_for_control(event));
        assert_eq!(s.active_tab(), tab);
    }
    for (message, event) in [(Message::Cancel, 46), (Message::RestoreDefaults, 47), (Message::TestSound, 84)] {
        check_event(&mut s, &mut controls, message, event_for_control(event));
    }
    for event in [EE_SCREENS_GS_OUT_OF_GAME_OK, EE_SCREENS_GS_IN_GAME_OK] {
        controls.set_trigger(18, Trigger { kind: TRIGGER_BUTTON_UP, event });
        check_event(&mut s, &mut controls, Message::Ok, event);
    }
    assert_eq!(s.update(Message::Hover(None)), None);
}

#[test]
fn one_trigger_per_detail_or_music_quality_change() {
    let mut s = screen();
    let mut controls = settings_model();
    for message in [
        Message::ModelDetail(DetailLevel::Low),
        Message::EffectDetail(DetailLevel::Medium),
        Message::Shadows(false),
        Message::Clouds(false),
        Message::BattlefieldAmbients(false),
        Message::BattlefieldAmbients(true),
    ] {
        check_event(&mut s, &mut controls, message, EE_SCREENS_GS_ADVANCED_CHANGED);
    }
    check_event(&mut s, &mut controls, Message::QualityPreset(2), EE_SCREENS_GS_PORT_QUALITY);
    for (quality, event) in [(MusicQuality::Off, 78), (MusicQuality::Low, 77), (MusicQuality::High, 76)] {
        check_event(&mut s, &mut controls, Message::MusicQuality(quality), event_for_control(event));
        let again = s.update(Message::MusicQuality(quality)).unwrap();
        controls.act(again.control, again.act);
        assert!(controls.fired.is_empty());
    }
}

#[test]
fn confirmed_defaults_replace_all_three_tabs_without_leaving_the_active_one() {
    use crate::iced_ui::mailbox::{Mailbox, OpenedTexts};

    let mut screen = screen();
    let mut mailbox = Mailbox::default();
    for (group, tab) in [(1, Tab::Video), (2, Tab::Audio), (3, Tab::Interface)] {
        screen.update(Message::SelectTab(tab));
        screen.update(Message::Shadows(false));
        screen.update(Message::SoundVolume(2));
        screen.update(Message::AutosaveMinutes(3));
        screen.update(Message::RestoreDefaults);
        // Until the dialog is accepted, the user's edits remain visible.
        assert_eq!(screen.state.sound_volume, 2);
        mailbox.settings.groups = (1..=3).map(|i| (i, i == group)).collect();
        let texts = Texts::read(&mut FakeSettingsHost::default(), true);
        queue_restored(&mut mailbox, texts);
        let Some(OpenedTexts::Settings(refreshed)) = mailbox.opened.pop() else {
            panic!("missing restored settings");
        };
        screen.set_texts(*refreshed);
        assert_eq!(screen.active_tab(), tab);
        assert!(screen.state.shadows);
        assert_eq!(screen.state.sound_volume, 80);
        assert_eq!(screen.state.autosave_minutes, 15);
        assert!(screen.state.in_game);
        assert_eq!(screen.update(Message::Ok), Some(Action::new(CTL_OK, Click)));
    }
    screen.set_texts(sample_texts());
    assert_eq!(screen.active_tab(), Tab::Video);
}

#[test]
fn quality_preset_and_detail_controls_stay_in_sync() {
    let mut s = screen();
    // Choosing Lowest preset (0) turns off shadows/clouds/ambients and sets model/effect to Low
    assert_eq!(s.update(Message::QualityPreset(0)), Some(Action::new(CTL_QUALITY, Pick(0))));
    assert!(!s.state.shadows && !s.state.clouds && !s.state.battlefield_ambients);
    assert_eq!(s.state.model_detail, DetailLevel::Low);
    assert_eq!(s.state.effect_detail, DetailLevel::Low);

    // Re-clicking an already selected radio fires no event. Keep the explicit Custom selection.
    s.update(Message::QualityPreset(EE_SCREENS_QUALITY_CUSTOM as usize));
    s.update(Message::ModelDetail(DetailLevel::Low));
    s.update(Message::EffectDetail(DetailLevel::Low));
    assert_eq!(s.state.quality, EE_SCREENS_QUALITY_CUSTOM as usize);
    s.update(Message::QualityPreset(0));

    // Toggling Shadows on no longer matches any preset -> switches quality to Custom (5)
    assert_eq!(s.update(Message::Shadows(true)), Some(Action::new(CTL_SHADOWS, Check(true))));
    assert_eq!(s.state.quality, EE_SCREENS_QUALITY_CUSTOM as usize);
}

#[test]
fn volume_drags_fire_one_model_event_per_change_and_no_button_click() {
    use crate::iced_ui::actions::{menus, MenuAction, ScreenAction};

    let mut screen = screen();
    let mut controls = settings_model();
    for (value, changed) in [(64, true), (63, true), (63, false)] {
        for (message, control, event) in
            [(Message::MusicVolume(value), CTL_MUSIC_VOLUME, 74), (Message::SoundVolume(value), CTL_SOUND_VOLUME, 75)]
        {
            let actions = menus::settings(&mut screen, message);
            let [ScreenAction::Menu(MenuAction::Settings(action))] = actions.as_slice() else {
                panic!("expected just a slider change, got {actions:?}");
            };
            assert!(!actions[0].plays_click_sound());
            assert_eq!(*action, Action::new(control, Range(value)));
            controls.act(action.control, action.act);
            assert_eq!(controls.fired.pop_front(), changed.then_some((event_for_control(event), control)));
            assert!(controls.fired.is_empty());
        }
    }
}

#[test]
fn audio_and_interface_updates_clamp_and_emit_actions() {
    let mut s = screen();
    assert_eq!(s.update(Message::MusicVolume(150)), Some(Action::new(CTL_MUSIC_VOLUME, Range(100))));
    assert_eq!(s.state.music_volume, 100);
    assert_eq!(s.update(Message::MusicQuality(MusicQuality::Off)), Some(Action::new(CTL_MUSIC_OFF, Radio)));
    assert_eq!(s.update(Message::SoundVolume(42)), Some(Action::new(CTL_SOUND_VOLUME, Range(42))));
    assert_eq!(s.update(Message::TestSound), Some(Action::new(CTL_TEST_SOUND, Click)));
    assert_eq!(s.update(Message::SideScroll(50)), Some(Action::new(CTL_SIDE_SCROLL, Range(150))));
    assert_eq!(s.state.side_scroll, 150);
    assert_eq!(s.update(Message::RightHanded(false)), Some(Action::new(CTL_LEFT_HANDED, Radio)));
    assert!(!s.state.right_handed);
    assert_eq!(s.update(Message::AutosaveMinutes(0)), Some(Action::new(CTL_AUTOSAVE_MINUTES, Range(0))));
}

#[test]
fn texts_read_populates_strings_and_initial_state_without_mutating_host() {
    let mut host = FakeSettingsHost::default();
    let t = Texts::read(&mut host, false);
    assert_eq!(host.mutations, 0, "Texts::read must not mutate the host");
    assert_eq!(t.video_tab, "S7006");
    assert_eq!(t.audio_tab, "S7007");
    assert_eq!(t.interface_tab, "S7008");
    assert_eq!(t.ok, "S7021");
    assert_eq!(t.cancel, "S7004");
    assert_eq!(t.restore_defaults, "S30268");
    assert_eq!(t.output_devices, vec!["S33148", "Headphones", "Speakers"]);
    assert_eq!(t.output_devices[t.initial.output_device], "Headphones");
    assert_eq!(t.initial.window_mode, 1);
    assert_eq!(t.initial.quality, 4);
    assert_eq!(t.initial.music_volume, 65);
    assert_eq!(t.initial.sound_volume, 80);
    assert_eq!(t.initial.autosave_minutes, 15);
    assert_eq!(t.initial.autosave_count, 8);
    assert!(t.initial.show_blood_visible);
    assert!(t.initial.right_handed);
}

#[test]
fn panel_and_button_rects_scale_with_screen() {
    assert_eq!(theme::scale_rect(RECT_OK, SIZE), Rectangle { x: 20.0, y: 730.0, width: 230.0, height: 31.0 });
    let wide = theme::scale_rect(RECT_CANCEL, Size::new(1366.0, 768.0));
    assert!((wide.x - 774.0 * 1366.0 / 1024.0).abs() < 1e-2);
    assert_eq!(wide.height, 31.0);
}

// ---- Level 2: Headless interaction & probe

#[test]
fn clicking_tabs_and_bottom_buttons_emits_messages() {
    let mut s = screen();
    // Click Audio tab
    {
        let mut ui = simulator(&s);
        ui.click("Audio").expect("Audio tab");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SelectTab(Tab::Audio)), "{msgs:?}");
    }
    s.update(Message::SelectTab(Tab::Audio));
    // Click Interface tab
    {
        let mut ui = simulator(&s);
        ui.click("Interface").expect("Interface tab");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SelectTab(Tab::Interface)), "{msgs:?}");
    }
    s.update(Message::SelectTab(Tab::Interface));
    // Click Cancel
    {
        let mut ui = simulator(&s);
        ui.click("Cancel").expect("Cancel button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::Cancel), "{msgs:?}");
    }
    // Click OK
    {
        let mut ui = simulator(&s);
        ui.click("OK").expect("OK button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::Ok), "{msgs:?}");
    }
}

#[test]
fn probe_lists_tabs_controls_and_bottom_buttons() {
    let mut s = screen();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(&keys[..3], &["video_tab", "audio_tab", "interface_tab"]);
    assert_eq!(&keys[keys.len() - 3..], &["ok", "cancel", "restore_defaults"]);
    assert!(keys.contains(&"shadows"));
    assert!(keys.contains(&"graphics_quality"));

    s.update(Message::SelectTab(Tab::Audio));
    let audio_keys: Vec<&str> =
        ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer).iter().map(|p| p.key).collect();
    assert!(audio_keys.contains(&"music_volume"));
    assert!(audio_keys.contains(&"test_sound"));
    assert!(audio_keys.contains(&"output_device"));

    s.update(Message::SelectTab(Tab::Interface));
    let iface_keys: Vec<&str> =
        ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer).iter().map(|p| p.key).collect();
    assert!(iface_keys.contains(&"side_scroll"));
    assert!(iface_keys.contains(&"zoom_out"));
    assert!(iface_keys.contains(&"autosave_freq"));
}

// ---- Level 3: CPU Pixel snapshots

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_all_three_tabs() {
    let mut s = screen();
    let video = {
        let mut ui = simulator(&s);
        check(&mut ui, "settings_video")
    };
    s.update(Message::SelectTab(Tab::Audio));
    let audio = {
        let mut ui = simulator(&s);
        check(&mut ui, "settings_audio")
    };
    s.update(Message::SelectTab(Tab::Interface));
    let iface = {
        let mut ui = simulator(&s);
        check(&mut ui, "settings_interface")
    };
    assert!(video != audio && audio != iface && video != iface);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen();
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("settings", |size| s.view::<Cpu>(size));
}
