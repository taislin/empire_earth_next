//! Level 1-3 unit tests for the iced Settings screen: logic, `Texts::read` over a fake `SettingsHost`, layout scaling,
//! headless interaction via `iced_test::Simulator` on `iced_tiny_skia`, probe listing, and CPU pixel snapshot hashes
//! for all three tabs (`Video`, `Audio`, `Interface`).

use super::*;
use crate::screens::settings::EeScreensVideoMode;
use crate::screens::settings_form::{event_for_control, EeScreensSettingsRecord};
use iced_core::{Rectangle, Settings, Theme};
use iced_test::simulator::Simulator;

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
    fn text(&mut self, which: u32, _: u32) -> Vec<u8> {
        if which == EE_SCREENS_TEXT_OUTPUT_DEVICES {
            b"Headphones\0Speakers\0".to_vec()
        } else {
            Vec::new()
        }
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

#[test]
fn tab_and_button_events_match_toolkit_form() {
    let mut s = screen();
    assert_eq!(s.active_tab(), Tab::Video);
    assert_eq!(s.update(Message::SelectTab(Tab::Audio)), vec![Action::Event(event_for_control(49))]);
    assert_eq!(s.active_tab(), Tab::Audio);
    assert_eq!(s.update(Message::SelectTab(Tab::Interface)), vec![Action::Event(event_for_control(50))]);
    assert_eq!(s.active_tab(), Tab::Interface);
    assert_eq!(s.update(Message::SelectTab(Tab::Video)), vec![Action::Event(event_for_control(48))]);
    assert_eq!(s.active_tab(), Tab::Video);

    assert_eq!(s.update(Message::Cancel), vec![Action::Event(event_for_control(46))]);
    assert_eq!(s.update(Message::RestoreDefaults), vec![Action::Event(event_for_control(47))]);
    assert_eq!(s.update(Message::Ok), vec![Action::Event(EE_SCREENS_GS_OUT_OF_GAME_OK)]);

    s.state.in_game = true;
    assert_eq!(s.update(Message::Ok), vec![Action::Event(EE_SCREENS_GS_IN_GAME_OK)]);
}

#[test]
fn quality_preset_and_detail_controls_stay_in_sync() {
    let mut s = screen();
    // Choosing Lowest preset (0) turns off shadows/clouds/ambients and sets model/effect to Low
    let acts = s.update(Message::QualityPreset(0));
    assert_eq!(
        acts,
        vec![Action::ComboSelect { control: CTL_QUALITY, line: 0 }, Action::Event(EE_SCREENS_GS_PORT_QUALITY)]
    );
    assert!(!s.state.shadows && !s.state.clouds && !s.state.battlefield_ambients);
    assert_eq!(s.state.model_detail, DetailLevel::Low);
    assert_eq!(s.state.effect_detail, DetailLevel::Low);

    // Toggling Shadows on no longer matches any preset -> switches quality to Custom (5)
    let acts = s.update(Message::Shadows(true));
    assert_eq!(
        acts,
        vec![
            Action::SetCheckbox { control: CTL_SHADOWS, checked: true },
            Action::Event(EE_SCREENS_GS_ADVANCED_CHANGED)
        ]
    );
    assert_eq!(s.state.quality, EE_SCREENS_QUALITY_CUSTOM as usize);
}

#[test]
fn audio_and_interface_updates_clamp_and_emit_actions() {
    let mut s = screen();
    assert_eq!(
        s.update(Message::MusicVolume(150)),
        vec![Action::SetRange { control: CTL_MUSIC_VOLUME, value: 100 }, Action::Event(EE_SCREENS_GS_MUSIC_VOLUME)]
    );
    assert_eq!(s.state.music_volume, 100);

    assert_eq!(
        s.update(Message::MusicQuality(MusicQuality::Off)),
        vec![Action::CheckRadio { control: CTL_MUSIC_OFF }, Action::Event(EE_SCREENS_GS_MUSIC_QUALITY)]
    );
    assert_eq!(
        s.update(Message::SoundVolume(42)),
        vec![Action::SetRange { control: CTL_SOUND_VOLUME, value: 42 }, Action::SetSoundVolume(42)]
    );
    assert_eq!(s.update(Message::TestSound), vec![Action::Event(EE_SCREENS_GS_TEST_SOUND)]);

    assert_eq!(s.update(Message::SideScroll(50)), vec![Action::SetRange { control: CTL_SIDE_SCROLL, value: 150 }]);
    assert_eq!(s.state.side_scroll, 150);
    assert_eq!(s.update(Message::RightHanded(false)), vec![Action::CheckRadio { control: CTL_LEFT_HANDED }]);
    assert!(!s.state.right_handed);
    assert_eq!(
        s.update(Message::AutosaveMinutes(0)),
        vec![Action::SetRange { control: CTL_AUTOSAVE_MINUTES, value: 0 }]
    );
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
    assert_eq!(theme::scale_rect(RECT_OK, SIZE), Rectangle { x: 20.0, y: 731.0, width: 229.2, height: 30.0 });
    let wide = theme::scale_rect(RECT_CANCEL, Size::new(1366.0, 768.0));
    assert!((wide.x - 774.8 * 1366.0 / 1024.0).abs() < 1e-2);
    assert_eq!(wide.height, 30.0);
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
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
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
