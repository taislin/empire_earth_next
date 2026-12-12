//! The game settings screen (form 5, `game_settings_screen`) in iced: the collage background, the framed silver
//! panels (`EEGenericBack`), the three tabs (Video, Audio, Interface), and all original and port-added controls.
//!
//! State changes are synced to the settings model and dispatched through `screens::settings_form`
//! (`SettingsHost`), so OK/Cancel/Reset Defaults and live audio/video changes behave identically to the toolkit form.

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedCombo, SkinnedPanel, SkinnedSlider, SkinnedToggle, UiRenderer};
use iced_core::{Color, Length, Size};
use iced_widget::{container, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::settings::{graphics_quality, quality_preset, EeScreensGraphics, EE_SCREENS_QUALITY_CUSTOM};
use crate::screens::settings_form::{SettingsHost, EE_SCREENS_GAME_NOT_KOREAN};
use crate::screens::settings_model::SettingsAct;

// Control indices on form 5 (dbuicontrols and the port's settings controls).
const CTL_VIDEO_TAB: u32 = 1;
const CTL_AUDIO_TAB: u32 = 2;
const CTL_INTERFACE_TAB: u32 = 3;
const CTL_OK: u32 = 18;
const CTL_CANCEL: u32 = 19;
const CTL_RESTORE_DEFAULTS: u32 = 60;
const CTL_TEST_SOUND: u32 = 65;
pub const CTL_SHOW_BLOOD: u32 = 13;
pub const CTL_MUSIC_VOLUME: u32 = 25;
pub const CTL_REVERB_ON: u32 = 27;
pub const CTL_REVERB_OFF: u32 = 28;
pub const CTL_MUSIC_OFF: u32 = 29;
pub const CTL_SOUND_VOLUME: u32 = 35;
pub const CTL_MAX_SOUNDS: u32 = 39;
pub const CTL_SIDE_SCROLL: u32 = 49;
pub const CTL_RIGHT_HANDED: u32 = 53;
pub const CTL_LEFT_HANDED: u32 = 54;
pub const CTL_MOUSE_SENSITIVITY: u32 = 56;
pub const CTL_GRAB_SCROLL: u32 = 62;
pub const CTL_AMBIENT_SOUNDS: u32 = 66;
pub const CTL_MODEL_RADIOS: [u32; 3] = [75, 76, 77]; // High, Medium, Low
pub const CTL_EFFECT_RADIOS: [u32; 3] = [79, 80, 81]; // High, Medium, Low
pub const CTL_SHADOWS: u32 = 86;
pub const CTL_CLOUDS: u32 = 87;
pub const CTL_AUTOSAVE_MINUTES: u32 = 91;
pub const CTL_AUTOSAVE_COUNT: u32 = 94;
pub const CTL_BATTLEFIELD_AMBIENTS: u32 = crate::screens::settings::BATTLEFIELD_AMBIENTS;
pub const CTL_TEXTURE_RESOLUTION: u32 = 111;
pub const CTL_WINDOW_MODE: u32 = 112;
pub const CTL_UI_SCALE: u32 = 113;
pub const CTL_RENDER_RESOLUTION: u32 = 114;
pub const CTL_FRAME_RATE: u32 = 115;
pub const CTL_TEXTURE_FILTERING: u32 = 116;
pub const CTL_BRIGHTNESS: u32 = 117;
pub const CTL_ZOOM_OUT: u32 = 118;
pub const CTL_MASTER_VOLUME: u32 = 120;
pub const CTL_OUTPUT_DEVICE: u32 = 121;
pub const CTL_MUTE_IN_BACKGROUND: u32 = 122;
pub const CTL_QUALITY: u32 = 123;

/// Active settings tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Video,
    Audio,
    Interface,
}

/// Which detail level radio is selected (2 = High, 1 = Medium, 0 = Low, matching `screens::settings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailLevel {
    High = 2,
    Medium = 1,
    Low = 0,
}

impl DetailLevel {
    fn from_i32(v: i32) -> Self {
        match v {
            0 => DetailLevel::Low,
            1 => DetailLevel::Medium,
            _ => DetailLevel::High,
        }
    }

    fn radio_index(self) -> usize {
        match self {
            DetailLevel::High => 0,
            DetailLevel::Medium => 1,
            DetailLevel::Low => 2,
        }
    }

    fn as_flags(self) -> [bool; 3] {
        match self {
            DetailLevel::High => [true, false, false],
            DetailLevel::Medium => [false, true, false],
            DetailLevel::Low => [false, false, true],
        }
    }
}

/// Music quality radio selection on the Audio tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicQuality {
    High,
    Low,
    Off,
}

/// Messages produced by the Settings screen widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectTab(Tab),
    Ok,
    Cancel,
    RestoreDefaults,
    Hover(Option<String>),
    // Video tab
    WindowMode(usize),
    UiScale(usize),
    RenderResolution(usize),
    TextureResolution(usize),
    FrameRate(usize),
    TextureFiltering(usize),
    Brightness(usize),
    ShowBlood(bool),
    QualityPreset(usize),
    ModelDetail(DetailLevel),
    EffectDetail(DetailLevel),
    Shadows(bool),
    Clouds(bool),
    BattlefieldAmbients(bool),
    // Audio tab
    MusicVolume(i32),
    MusicQuality(MusicQuality),
    SoundVolume(i32),
    TestSound,
    MasterVolume(i32),
    MaxSounds(i32),
    AmbientSounds(bool),
    MuteInBackground(bool),
    OutputDevice(usize),
    // Interface tab
    SideScroll(i32),
    GrabScroll(i32),
    ZoomOut(usize),
    MouseSensitivity(i32),
    RightHanded(bool),
    AutosaveMinutes(i32),
    AutosaveCount(i32),
}

/// A widget and the fixture both send one control operation. The model owns the trigger events,
/// including the OK button's event installed when Settings opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub control: u32,
    pub act: SettingsAct,
}

impl Action {
    pub fn new(control: u32, act: SettingsAct) -> Self {
        Self { control, act }
    }

    /// Only queue operations supported by an existing control. In particular a fixture command
    /// must never create a new control through the model's setters.
    pub(super) fn from_fixture(
        model: &crate::screens::settings_model::SettingsControls,
        control: u32,
        input: super::FixtureAct,
    ) -> Option<Self> {
        use super::FixtureAct;
        use crate::screens::settings_model::{Kind, TRIGGER_BUTTON_UP};
        let row = model.controls.get(&control)?;
        let act = match (row.kind, input) {
            (Kind::Combo | Kind::List, FixtureAct::Pick(line)) if (line as usize) < row.lines.len() => {
                SettingsAct::Pick(line)
            }
            (Kind::Radio, FixtureAct::Check(true)) => SettingsAct::Radio,
            (Kind::Check, FixtureAct::Check(checked)) => SettingsAct::Check(checked),
            (Kind::Slider { .. }, FixtureAct::Range(value)) => SettingsAct::Range(value),
            (_, FixtureAct::Click) if row.triggers.get(&TRIGGER_BUTTON_UP).is_some_and(|&e| e != 0) => {
                SettingsAct::Click
            }
            _ => return None,
        };
        Some(Self::new(control, act))
    }

    /// Keep the existing menu click feedback for the buttons, music quality and graphics controls.
    pub(super) fn plays_click_sound(self) -> bool {
        match self.act {
            SettingsAct::Click => true,
            SettingsAct::Radio => !matches!(self.control, CTL_RIGHT_HANDED | CTL_LEFT_HANDED),
            SettingsAct::Check(_) => matches!(self.control, CTL_SHADOWS | CTL_CLOUDS | CTL_BATTLEFIELD_AMBIENTS),
            SettingsAct::Pick(_) => self.control == CTL_QUALITY,
            SettingsAct::Range(_) => false,
        }
    }
}

/// Initial control values read from the settings model when it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialState {
    pub in_game: bool,
    pub show_blood_visible: bool,
    // Video
    pub window_mode: usize,
    pub ui_scale: usize,
    pub render_resolution: usize,
    pub texture_resolution: usize,
    pub frame_rate: usize,
    pub texture_filtering: usize,
    pub brightness: usize,
    pub show_blood: bool,
    pub quality: usize,
    pub model_detail: DetailLevel,
    pub effect_detail: DetailLevel,
    pub shadows: bool,
    pub clouds: bool,
    pub battlefield_ambients: bool,
    /// Hidden graphics flags needed to compute `graphics_quality` identically to the toolkit.
    pub hidden_checks: [bool; 6], // [82, 83, 84, 85, 88, 105]
    // Audio
    pub music_volume: i32,
    pub music_quality: MusicQuality,
    pub sound_volume: i32,
    pub master_volume: i32,
    pub max_sounds: i32,
    pub ambient_sounds: bool,
    pub mute_in_background: bool,
    pub output_device: usize,
    // Interface
    pub side_scroll: i32,
    pub grab_scroll: i32,
    pub zoom_out: usize,
    pub mouse_sensitivity: i32,
    pub right_handed: bool,
    pub autosave_minutes: i32,
    pub autosave_count: i32,
}

impl Default for InitialState {
    fn default() -> Self {
        InitialState {
            in_game: false,
            show_blood_visible: true,
            window_mode: 0,
            ui_scale: 0,
            render_resolution: 0,
            texture_resolution: 0,
            frame_rate: 0,
            texture_filtering: 2,
            brightness: 3,
            show_blood: true,
            quality: 4,
            model_detail: DetailLevel::High,
            effect_detail: DetailLevel::High,
            shadows: true,
            clouds: true,
            battlefield_ambients: true,
            hidden_checks: [true, true, true, true, false, false],
            music_volume: 65,
            music_quality: MusicQuality::High,
            sound_volume: 100,
            master_volume: 100,
            max_sounds: 100,
            ambient_sounds: true,
            mute_in_background: true,
            output_device: 0,
            side_scroll: 200,
            grab_scroll: 20,
            zoom_out: 4,
            mouse_sensitivity: 31,
            right_handed: true,
            autosave_minutes: 10,
            autosave_count: 10,
        }
    }
}

/// Localized strings and initial values read on the UI thread when form 5 opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// A fresh open starts on Video. Confirming Restore Defaults keeps the active tab.
    pub tab: Tab,
    // Tabs & bottom buttons
    pub video_tab: String,
    pub audio_tab: String,
    pub interface_tab: String,
    pub ok: String,
    pub cancel: String,
    pub restore_defaults: String,
    // Video tab labels & options
    pub video_title: String,
    pub graphics_options_title: String,
    pub show_blood: String,
    pub model_detail: String,
    pub effect_detail: String,
    pub high: String,
    pub medium: String,
    pub low: String,
    pub shadows: String,
    pub clouds: String,
    pub battlefield_ambients: String,
    pub window_modes: Vec<String>,
    pub ui_scales: Vec<String>,
    pub render_resolutions: Vec<String>,
    pub texture_resolutions: Vec<String>,
    pub frame_rates: Vec<String>,
    pub texture_filterings: Vec<String>,
    pub brightnesses: Vec<String>,
    pub qualities: Vec<String>,
    // Audio tab labels & options
    pub audio_title: String,
    pub music_volume: String,
    pub music_quality: String,
    pub off: String,
    pub min: String,
    pub max: String,
    pub sound_fx_title: String,
    pub sound_volume: String,
    pub test_sound: String,
    pub master_volume: String,
    pub max_sounds: String,
    pub best: String,
    pub performance: String,
    pub ambient_sounds: String,
    pub mute_in_background: String,
    pub output_devices: Vec<String>,
    // Interface tab labels & options
    pub interface_title: String,
    pub side_scroll: String,
    pub grab_scroll: String,
    pub slow: String,
    pub fast: String,
    pub mouse_sensitivity: String,
    pub mouse_orientation: String,
    pub right_handed: String,
    pub left_handed: String,
    pub save_options_title: String,
    pub autosave_freq: String,
    pub autosaves_to_keep: String,
    pub off_number: String,
    pub zoom_outs: Vec<String>,
    // Help tooltips
    pub help_video_tab: String,
    pub help_audio_tab: String,
    pub help_interface_tab: String,
    pub help_window_mode: String,
    pub help_ui_scale: String,
    pub help_render_res: String,
    pub help_texture_res: String,
    pub help_frame_rate: String,
    pub help_filtering: String,
    pub help_brightness: String,
    pub help_show_blood: String,
    pub help_quality: String,
    pub help_model_detail: String,
    pub help_effect_detail: String,
    pub help_shadows: String,
    pub help_clouds: String,
    pub help_ambients: String,
    pub help_music_vol: String,
    pub help_music_qual: String,
    pub help_sound_vol: String,
    pub help_test_sound: String,
    pub help_master_vol: String,
    pub help_max_sounds: String,
    pub help_ambient_sounds: String,
    pub help_mute_bg: String,
    pub help_output_device: String,
    pub help_side_scroll: String,
    pub help_grab_scroll: String,
    pub help_zoom_out: String,
    pub help_mouse_sens: String,
    pub help_mouse_orient: String,
    pub help_autosave_freq: String,
    pub help_autosave_keep: String,
    // Initial control state
    pub initial: InitialState,
}

fn read_str(host: &mut impl SettingsHost, id: u32) -> String {
    String::from_utf8_lossy(&host.string(id)).into_owned()
}

fn read_range(host: &mut impl SettingsHost, first: u32, last: u32) -> Vec<String> {
    (first..=last).map(|id| read_str(host, id)).collect()
}

fn combo_sel(host: &mut impl SettingsHost, ctl: u32, max_len: usize) -> usize {
    let (rc, sel) = host.combo_selection(ctl);
    if rc == 0 && (sel as usize) < max_len {
        sel as usize
    } else {
        0
    }
}

impl Texts {
    /// Reads all localized strings and current control values from `host` (called on the UI thread when form 5 opens).
    pub fn read(host: &mut impl SettingsHost, in_game: bool) -> Texts {
        let mut output_devices = vec![read_str(host, 33148)];
        output_devices.extend(host.output_devices().iter().map(|name| String::from_utf8_lossy(name).into_owned()));

        let model_detail = if host.radio(CTL_MODEL_RADIOS[2]) {
            DetailLevel::Low
        } else if host.radio(CTL_MODEL_RADIOS[1]) {
            DetailLevel::Medium
        } else {
            DetailLevel::High
        };
        let effect_detail = if host.radio(CTL_EFFECT_RADIOS[2]) {
            DetailLevel::Low
        } else if host.radio(CTL_EFFECT_RADIOS[1]) {
            DetailLevel::Medium
        } else {
            DetailLevel::High
        };
        let music_quality = if host.radio(CTL_MUSIC_OFF) {
            MusicQuality::Off
        } else if host.radio(CTL_REVERB_OFF) {
            MusicQuality::Low
        } else {
            MusicQuality::High
        };

        let window_modes = read_range(host, 33110, 33111);
        let ui_scales = read_range(host, 33112, 33119);
        let render_resolutions = read_range(host, 33120, 33123);
        // the Goliath line is there only when one of its asset folders is
        let texture_last = if crate::screens::settings::goliath_assets_present() { 33103 } else { 33102 };
        let texture_resolutions = read_range(host, 33100, texture_last);
        let frame_rates = read_range(host, 33124, 33127);
        let texture_filterings = read_range(host, 33128, 33130);
        let brightnesses = read_range(host, 33131, 33137);
        let qualities = read_range(host, 33160, 33165);
        let zoom_outs = read_range(host, 33138, 33146);

        let initial = InitialState {
            in_game,
            show_blood_visible: host.call_with(EE_SCREENS_GAME_NOT_KOREAN, 0, 0) != 0,
            window_mode: combo_sel(host, CTL_WINDOW_MODE, window_modes.len()),
            ui_scale: combo_sel(host, CTL_UI_SCALE, ui_scales.len()),
            render_resolution: combo_sel(host, CTL_RENDER_RESOLUTION, render_resolutions.len()),
            texture_resolution: combo_sel(host, CTL_TEXTURE_RESOLUTION, texture_resolutions.len()),
            frame_rate: combo_sel(host, CTL_FRAME_RATE, frame_rates.len()),
            texture_filtering: combo_sel(host, CTL_TEXTURE_FILTERING, texture_filterings.len()),
            brightness: combo_sel(host, CTL_BRIGHTNESS, brightnesses.len()),
            show_blood: host.checkbox(CTL_SHOW_BLOOD),
            quality: combo_sel(host, CTL_QUALITY, qualities.len()),
            model_detail,
            effect_detail,
            shadows: host.checkbox(CTL_SHADOWS),
            clouds: host.checkbox(CTL_CLOUDS),
            battlefield_ambients: host.checkbox(CTL_BATTLEFIELD_AMBIENTS),
            hidden_checks: [
                host.checkbox(82),
                host.checkbox(83),
                host.checkbox(84),
                host.checkbox(85),
                host.checkbox(88),
                host.checkbox(105),
            ],
            music_volume: host.range(CTL_MUSIC_VOLUME).clamp(0, 100),
            music_quality,
            sound_volume: host.range(CTL_SOUND_VOLUME).clamp(0, 100),
            master_volume: host.range(CTL_MASTER_VOLUME).clamp(0, 100),
            max_sounds: host.range(CTL_MAX_SOUNDS).clamp(0, 200),
            ambient_sounds: host.checkbox(CTL_AMBIENT_SOUNDS),
            mute_in_background: host.checkbox(CTL_MUTE_IN_BACKGROUND),
            output_device: combo_sel(host, CTL_OUTPUT_DEVICE, output_devices.len()),
            side_scroll: host.range(CTL_SIDE_SCROLL).clamp(150, 600),
            grab_scroll: host.range(CTL_GRAB_SCROLL).clamp(4, 100),
            zoom_out: combo_sel(host, CTL_ZOOM_OUT, zoom_outs.len()),
            mouse_sensitivity: host.range(CTL_MOUSE_SENSITIVITY).clamp(1, 100),
            right_handed: !host.radio(CTL_LEFT_HANDED),
            autosave_minutes: host.range(CTL_AUTOSAVE_MINUTES).clamp(0, 20),
            autosave_count: host.range(CTL_AUTOSAVE_COUNT).clamp(1, 100),
        };

        Texts {
            tab: Tab::Video,
            video_tab: read_str(host, 7006),
            audio_tab: read_str(host, 7007),
            interface_tab: read_str(host, 7008),
            ok: read_str(host, 7021),
            cancel: read_str(host, 7004),
            restore_defaults: read_str(host, 30268),
            video_title: read_str(host, 7010),
            graphics_options_title: read_str(host, 7014),
            show_blood: read_str(host, 7020),
            model_detail: read_str(host, 7136),
            effect_detail: read_str(host, 7137),
            high: read_str(host, 7024),
            medium: read_str(host, 7138),
            low: read_str(host, 7025),
            shadows: read_str(host, 7143),
            clouds: read_str(host, 7144),
            battlefield_ambients: read_str(host, 5852),
            window_modes,
            ui_scales,
            render_resolutions,
            texture_resolutions,
            frame_rates,
            texture_filterings,
            brightnesses,
            qualities,
            audio_title: read_str(host, 7022),
            music_volume: read_str(host, 7027),
            music_quality: read_str(host, 7023),
            off: read_str(host, 7026),
            min: read_str(host, 7028),
            max: read_str(host, 7029),
            sound_fx_title: read_str(host, 7030),
            sound_volume: read_str(host, 7031),
            test_sound: read_str(host, 7073),
            master_volume: read_str(host, 33147),
            max_sounds: read_str(host, 7032),
            best: read_str(host, 7016),
            performance: read_str(host, 7017),
            ambient_sounds: read_str(host, 7083),
            mute_in_background: read_str(host, 33149),
            output_devices,
            interface_title: read_str(host, 7047),
            side_scroll: read_str(host, 7051),
            grab_scroll: read_str(host, 7072),
            slow: read_str(host, 7052),
            fast: read_str(host, 7053),
            mouse_sensitivity: read_str(host, 7054),
            mouse_orientation: read_str(host, 7048),
            right_handed: read_str(host, 7049),
            left_handed: read_str(host, 7050),
            save_options_title: read_str(host, 7158),
            autosave_freq: read_str(host, 7159),
            autosaves_to_keep: read_str(host, 7160),
            off_number: read_str(host, 30280),
            zoom_outs,
            help_video_tab: read_str(host, 8517),
            help_audio_tab: read_str(host, 8518),
            help_interface_tab: read_str(host, 8519),
            help_window_mode: read_str(host, 33150),
            help_ui_scale: read_str(host, 33151),
            help_render_res: read_str(host, 33152),
            help_texture_res: read_str(host, 33104),
            help_frame_rate: read_str(host, 33153),
            help_filtering: read_str(host, 33154),
            help_brightness: read_str(host, 33155),
            help_show_blood: read_str(host, 8525),
            help_quality: read_str(host, 33166),
            help_model_detail: read_str(host, 8589),
            help_effect_detail: read_str(host, 8590),
            help_shadows: read_str(host, 8595),
            help_clouds: read_str(host, 8596),
            help_ambients: read_str(host, 5853),
            help_music_vol: read_str(host, 8526),
            help_music_qual: read_str(host, 8528),
            help_sound_vol: read_str(host, 8527),
            help_test_sound: read_str(host, 8535),
            help_master_vol: read_str(host, 33157),
            help_max_sounds: read_str(host, 8529),
            help_ambient_sounds: read_str(host, 8598),
            help_mute_bg: read_str(host, 33159),
            help_output_device: read_str(host, 33158),
            help_side_scroll: read_str(host, 8530),
            help_grab_scroll: read_str(host, 8533),
            help_zoom_out: read_str(host, 33156),
            help_mouse_sens: read_str(host, 8531),
            help_mouse_orient: read_str(host, 8532),
            help_autosave_freq: read_str(host, 8554),
            help_autosave_keep: read_str(host, 8555),
            initial,
        }
    }
}

/// The dialog covers Settings without removing it from the stack. Its Yes callback changes the
/// model on the UI thread, so the graphics thread needs a new snapshot even though the form stayed open.
#[cfg(not(test))]
pub(crate) fn defaults_restored(host: &mut impl SettingsHost, in_game: bool) {
    // Reading the host takes the mailbox lock for individual controls. Publish only after the read.
    let texts = Texts::read(host, in_game);
    super::mailbox(|m| queue_restored(m, texts));
}

fn queue_restored(m: &mut super::mailbox::Mailbox, mut texts: Texts) {
    texts.tab = match m.settings.groups.iter().find_map(|(&group, &enabled)| enabled.then_some(group)) {
        Some(2) => Tab::Audio,
        Some(3) => Tab::Interface,
        _ => Tab::Video,
    };
    m.opened.push(super::mailbox::OpenedTexts::Settings(Box::new(texts)));
}

/// Pictures loaded once on the graphics thread: collage background, generic panel skin, and control skins.
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    controls: ControlSkins,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            background: theme::synthetic_background(70),
            panel: theme::synthetic_panel_skin(),
            controls: theme::synthetic_control_skins(),
            fonts: fonts(&UiDb::repo()).expect("form 5's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_collage", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        let controls = theme::load_control_skins()?;
        Ok(Assets { background, panel, controls, fonts: fonts(db)? })
    }
}

/// The iced Settings screen state.
pub struct SettingsScreen {
    assets: Assets,
    texts: Texts,
    tab: Tab,
    state: InitialState,
    help: Option<String>,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

// Design rectangles at 1024 x 768 (`dbuiback.csv`, `dbuicontrols.csv`, `screens::ui_manager::PORT_CONTROLS`),
// converted with inclusive `ee_base::plat_ui::layout::Layout::calculate` (`0..=1023`, `0..=767`, exclusive right/bottom = +1).
/// The form (`dbuiforms`).
pub const FORM_SETTINGS: u32 = 5;

/// The form's controls that draw text (`dbuicontrols` form 5 by `mFormIndex`; 111..=123 are the port's, added past
/// the database as copies of a template control: `screens::ui_manager`).
const TEXT_CONTROLS: [u32; 69] = [
    0, 1, 2, 3, 11, 13, 18, 19, 23, 24, 26, 27, 28, 29, 31, 32, 33, 34, 36, 37, 38, 40, 41, 42, 43, 47, 48, 50, 51, 52,
    53, 54, 55, 57, 58, 60, 61, 63, 64, 65, 66, 74, 75, 76, 77, 78, 79, 80, 81, 86, 87, 89, 90, 92, 93, 95, 110, 111,
    112, 113, 114, 115, 116, 117, 118, 119, 121, 122, 123,
];

/// The fonts of the form's text controls, from their `dbuicontrols` records (a port control's from its template's).
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let (own, added): (Vec<u32>, Vec<u32>) =
        TEXT_CONTROLS.iter().partition(|&&c| crate::screens::ui_manager::settings_control_template(c).is_none());
    let mut fonts = db.screen_fonts(&[(FORM_SETTINGS, &own)])?;
    for index in added {
        let template = crate::screens::ui_manager::settings_control_template(index).expect("an added control");
        fonts.insert(FORM_SETTINGS, index, db.row_font(template)?);
    }
    Ok(fonts)
}

pub(crate) const RECT_TAB_PANEL: [f32; 4] = [219.0, 9.0, 806.0, 56.0];
pub(crate) const RECT_MAIN_PANEL: [f32; 4] = [150.0, 65.0, 879.0, 721.0];
pub(crate) const RECT_VIDEO_SUBPANEL: [f32; 4] = [240.0, 452.0, 784.0, 710.0];

pub(crate) const RECT_VIDEO_TAB: [f32; 4] = [229.0, 20.0, 418.0, 46.0];
pub(crate) const RECT_AUDIO_TAB: [f32; 4] = [418.0, 20.0, 606.0, 46.0];
pub(crate) const RECT_INTERFACE_TAB: [f32; 4] = [606.0, 20.0, 795.0, 46.0];

pub(crate) const RECT_OK: [f32; 4] = [20.0, 730.0, 250.0, 761.0];
pub(crate) const RECT_RESTORE: [f32; 4] = [398.0, 730.0, 625.0, 761.0];
pub(crate) const RECT_CANCEL: [f32; 4] = [774.0, 730.0, 1004.0, 761.0];

impl SettingsScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, texts: Texts) -> SettingsScreen {
        let state = texts.initial.clone();
        SettingsScreen { assets, tab: texts.tab, texts, state, help: None, fonts: FontCache::default() }
    }

    pub fn set_texts(&mut self, texts: Texts) {
        self.state = texts.initial.clone();
        self.tab = texts.tab;
        self.texts = texts;
        self.help = None;
    }

    pub fn active_tab(&self) -> Tab {
        self.tab
    }

    fn recompute_quality(&mut self) {
        let g = EeScreensGraphics {
            checks: [
                self.state.hidden_checks[0],
                self.state.hidden_checks[1],
                self.state.hidden_checks[2],
                self.state.hidden_checks[3],
                self.state.shadows,
                self.state.clouds,
                self.state.battlefield_ambients,
                self.state.hidden_checks[4],
                self.state.hidden_checks[5],
            ],
            model: self.state.model_detail.as_flags(),
            effect: self.state.effect_detail.as_flags(),
        };
        let q = graphics_quality(&g).min(EE_SCREENS_QUALITY_CUSTOM);
        self.state.quality = q as usize;
    }

    /// Update the local display immediately. The UI thread applies the corresponding control change.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        use SettingsAct::{Check, Click, Pick, Radio, Range};
        Some(match message {
            Message::SelectTab(tab) => {
                self.tab = tab;
                self.help = None;
                let control = match tab {
                    Tab::Video => CTL_VIDEO_TAB,
                    Tab::Audio => CTL_AUDIO_TAB,
                    Tab::Interface => CTL_INTERFACE_TAB,
                };
                Action::new(control, Click)
            }
            Message::Ok => Action::new(CTL_OK, Click),
            Message::Cancel => Action::new(CTL_CANCEL, Click),
            Message::RestoreDefaults => Action::new(CTL_RESTORE_DEFAULTS, Click),
            Message::Hover(h) => {
                self.help = h.filter(|s| !s.is_empty());
                return None;
            }
            // Video
            Message::WindowMode(i) => {
                self.state.window_mode = i;
                Action::new(CTL_WINDOW_MODE, Pick(i as u32))
            }
            Message::UiScale(i) => {
                self.state.ui_scale = i;
                Action::new(CTL_UI_SCALE, Pick(i as u32))
            }
            Message::RenderResolution(i) => {
                self.state.render_resolution = i;
                Action::new(CTL_RENDER_RESOLUTION, Pick(i as u32))
            }
            Message::TextureResolution(i) => {
                self.state.texture_resolution = i;
                Action::new(CTL_TEXTURE_RESOLUTION, Pick(i as u32))
            }
            Message::FrameRate(i) => {
                self.state.frame_rate = i;
                Action::new(CTL_FRAME_RATE, Pick(i as u32))
            }
            Message::TextureFiltering(i) => {
                self.state.texture_filtering = i;
                Action::new(CTL_TEXTURE_FILTERING, Pick(i as u32))
            }
            Message::Brightness(i) => {
                self.state.brightness = i;
                Action::new(CTL_BRIGHTNESS, Pick(i as u32))
            }
            Message::ShowBlood(on) => {
                self.state.show_blood = on;
                Action::new(CTL_SHOW_BLOOD, Check(on))
            }
            Message::QualityPreset(q) => {
                self.state.quality = q;
                if let Some(p) = quality_preset(q as u32) {
                    self.state.hidden_checks =
                        [p.checks[0], p.checks[1], p.checks[2], p.checks[3], p.checks[7], p.checks[8]];
                    self.state.shadows = p.checks[4];
                    self.state.clouds = p.checks[5];
                    self.state.battlefield_ambients = p.checks[6];
                    self.state.model_detail = DetailLevel::from_i32(p.model);
                    self.state.effect_detail = DetailLevel::from_i32(p.effect);
                }
                Action::new(CTL_QUALITY, Pick(q as u32))
            }
            Message::ModelDetail(level) => {
                if self.state.model_detail != level {
                    self.state.model_detail = level;
                    self.recompute_quality();
                }
                Action::new(CTL_MODEL_RADIOS[level.radio_index()], Radio)
            }
            Message::EffectDetail(level) => {
                if self.state.effect_detail != level {
                    self.state.effect_detail = level;
                    self.recompute_quality();
                }
                Action::new(CTL_EFFECT_RADIOS[level.radio_index()], Radio)
            }
            Message::Shadows(on) => {
                self.state.shadows = on;
                self.recompute_quality();
                Action::new(CTL_SHADOWS, Check(on))
            }
            Message::Clouds(on) => {
                self.state.clouds = on;
                self.recompute_quality();
                Action::new(CTL_CLOUDS, Check(on))
            }
            Message::BattlefieldAmbients(on) => {
                self.state.battlefield_ambients = on;
                self.recompute_quality();
                Action::new(CTL_BATTLEFIELD_AMBIENTS, Check(on))
            }
            // Audio
            Message::MusicVolume(v) => {
                let v = v.clamp(0, 100);
                self.state.music_volume = v;
                Action::new(CTL_MUSIC_VOLUME, Range(v))
            }
            Message::MusicQuality(q) => {
                self.state.music_quality = q;
                let ctl = match q {
                    MusicQuality::High => CTL_REVERB_ON,
                    MusicQuality::Low => CTL_REVERB_OFF,
                    MusicQuality::Off => CTL_MUSIC_OFF,
                };
                Action::new(ctl, Radio)
            }
            Message::SoundVolume(v) => {
                let v = v.clamp(0, 100);
                self.state.sound_volume = v;
                Action::new(CTL_SOUND_VOLUME, Range(v))
            }
            Message::TestSound => Action::new(CTL_TEST_SOUND, Click),
            Message::MasterVolume(v) => {
                let v = v.clamp(0, 100);
                self.state.master_volume = v;
                Action::new(CTL_MASTER_VOLUME, Range(v))
            }
            Message::MaxSounds(v) => {
                let v = v.clamp(0, 200);
                self.state.max_sounds = v;
                Action::new(CTL_MAX_SOUNDS, Range(v))
            }
            Message::AmbientSounds(on) => {
                self.state.ambient_sounds = on;
                Action::new(CTL_AMBIENT_SOUNDS, Check(on))
            }
            Message::MuteInBackground(on) => {
                self.state.mute_in_background = on;
                Action::new(CTL_MUTE_IN_BACKGROUND, Check(on))
            }
            Message::OutputDevice(i) => {
                self.state.output_device = i;
                Action::new(CTL_OUTPUT_DEVICE, Pick(i as u32))
            }
            // Interface
            Message::SideScroll(v) => {
                let v = v.clamp(150, 600);
                self.state.side_scroll = v;
                Action::new(CTL_SIDE_SCROLL, Range(v))
            }
            Message::GrabScroll(v) => {
                let v = v.clamp(4, 100);
                self.state.grab_scroll = v;
                Action::new(CTL_GRAB_SCROLL, Range(v))
            }
            Message::ZoomOut(i) => {
                self.state.zoom_out = i;
                Action::new(CTL_ZOOM_OUT, Pick(i as u32))
            }
            Message::MouseSensitivity(v) => {
                let v = v.clamp(1, 100);
                self.state.mouse_sensitivity = v;
                Action::new(CTL_MOUSE_SENSITIVITY, Range(v))
            }
            Message::RightHanded(right) => {
                self.state.right_handed = right;
                let ctl = if right { CTL_RIGHT_HANDED } else { CTL_LEFT_HANDED };
                Action::new(ctl, Radio)
            }
            Message::AutosaveMinutes(v) => {
                let v = v.clamp(0, 20);
                self.state.autosave_minutes = v;
                Action::new(CTL_AUTOSAVE_MINUTES, Range(v))
            }
            Message::AutosaveCount(v) => {
                let v = v.clamp(1, 100);
                self.state.autosave_count = v;
                Action::new(CTL_AUTOSAVE_COUNT, Range(v))
            }
        })
    }

    /// The screen's text laid out the toolkit's way at the window's `size` (the form is designed 1024 x 768).
    fn text_layout(&self, size: Size) -> TextLayout<'_> {
        let designed_height = self.assets.fonts.designed_height(FORM_SETTINGS);
        TextLayout { fonts: &self.fonts, window_height: size.height, designed_height }
    }

    /// The font of the form's control `control` (its `dbuicontrols` record).
    fn font(&self, control: u32) -> ControlFont {
        self.assets.fonts.of(FORM_SETTINGS, control)
    }

    pub fn view<'a, R: UiRenderer + 'static>(&'a self, size: Size) -> Element<'a, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'a, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        let place_rect = |el: Element<'a, Message, R>, rect: [f32; 4]| -> Element<'a, Message, R> {
            let r = theme::scale_rect(rect, size);
            theme::place(el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };

        // Framed panels (`dbuiback.csv` rows 69, 40, 140)
        layers
            .push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 1.0, false, sx, sy).into(), RECT_TAB_PANEL));
        layers
            .push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.6, true, sx, sy).into(), RECT_MAIN_PANEL));
        if self.tab == Tab::Video {
            layers.push(place_rect(
                SkinnedPanel::new(self.assets.panel.clone(), 0.4, false, sx, sy).into(),
                RECT_VIDEO_SUBPANEL,
            ));
        }

        // Scaled skins (matched to toolkit rasterized sizes at 1024 x 768)
        let mut tab_skin = self.assets.controls.radio.clone();
        tab_skin.text_size = 19.0 * sy;
        tab_skin.icon_size = 25.0 * sy;
        tab_skin.gap = 2.0 * sx;

        let mut radio_skin = self.assets.controls.radio.clone();
        radio_skin.text_size = 14.5 * sy;
        radio_skin.icon_size = 19.0 * sy;
        radio_skin.gap = 2.0 * sx;

        let mut check_skin = self.assets.controls.checkbox.clone();
        check_skin.text_size = 14.5 * sy;
        check_skin.icon_size = 19.0 * sy;
        check_skin.gap = 2.0 * sx;

        let mut combo_skin = self.assets.controls.combo.clone();
        combo_skin.text_size = 13.2 * sy;

        let slider_skin = self.assets.controls.slider.clone();
        let bottom_btn_skin = theme::flat_button_skin(0.75, 19.0 * sy);

        let tk = self.text_layout(size);
        let px = |r: [f32; 4]| theme::scale_rect(r, size);

        let hover_msg = |help: &str| {
            let h = help.to_owned();
            move |over: bool| Message::Hover(if over { Some(h.clone()) } else { None })
        };

        // Tabs (controls 1, 2, 3 in toolkit order)
        layers.push(place_rect(
            SkinnedToggle::new(tab_skin.clone(), "video_tab", &self.texts.video_tab, self.tab == Tab::Video)
                .placed_label(tk.toggle(
                    &self.texts.video_tab,
                    px(RECT_VIDEO_TAB),
                    self.font(1),
                    0.0,
                    true,
                    Color::WHITE,
                ))
                .on_press(Message::SelectTab(Tab::Video))
                .on_hover(hover_msg(&self.texts.help_video_tab))
                .into(),
            RECT_VIDEO_TAB,
        ));
        layers.push(place_rect(
            SkinnedToggle::new(tab_skin.clone(), "audio_tab", &self.texts.audio_tab, self.tab == Tab::Audio)
                .placed_label(tk.toggle(
                    &self.texts.audio_tab,
                    px(RECT_AUDIO_TAB),
                    self.font(2),
                    0.0,
                    true,
                    Color::WHITE,
                ))
                .on_press(Message::SelectTab(Tab::Audio))
                .on_hover(hover_msg(&self.texts.help_audio_tab))
                .into(),
            RECT_AUDIO_TAB,
        ));
        layers.push(place_rect(
            SkinnedToggle::new(tab_skin, "interface_tab", &self.texts.interface_tab, self.tab == Tab::Interface)
                .placed_label(tk.toggle(
                    &self.texts.interface_tab,
                    px(RECT_INTERFACE_TAB),
                    self.font(3),
                    0.0,
                    true,
                    Color::WHITE,
                ))
                .on_press(Message::SelectTab(Tab::Interface))
                .on_hover(hover_msg(&self.texts.help_interface_tab))
                .into(),
            RECT_INTERFACE_TAB,
        ));

        // Tab-specific content
        match self.tab {
            Tab::Video => self.view_video(&mut layers, size, &radio_skin, &check_skin, &combo_skin),
            Tab::Audio => self.view_audio(&mut layers, size, sy, &radio_skin, &check_skin, &combo_skin, &slider_skin),
            Tab::Interface => self.view_interface(&mut layers, size, &radio_skin, &combo_skin, &slider_skin),
        }

        // Bottom buttons (controls 18, 19, 60)
        layers.push(place_rect(
            FlatButton::new(bottom_btn_skin.clone(), "ok", &self.texts.ok)
                .placed_label(tk.button(&self.texts.ok, px(RECT_OK), self.font(18), 2.0, Color::WHITE))
                .on_press(Message::Ok)
                .into(),
            RECT_OK,
        ));
        layers.push(place_rect(
            FlatButton::new(bottom_btn_skin.clone(), "cancel", &self.texts.cancel)
                .placed_label(tk.button(&self.texts.cancel, px(RECT_CANCEL), self.font(19), 2.0, Color::WHITE))
                .on_press(Message::Cancel)
                .into(),
            RECT_CANCEL,
        ));
        layers.push(place_rect(
            FlatButton::new(bottom_btn_skin, "restore_defaults", &self.texts.restore_defaults)
                .placed_label(tk.button(
                    &self.texts.restore_defaults,
                    px(RECT_RESTORE),
                    self.font(60),
                    2.0,
                    Color::WHITE,
                ))
                .on_press(Message::RestoreDefaults)
                .into(),
            RECT_RESTORE,
        ));

        // Form 5 (`game_settings_screen`) has no bottom tooltip strip (`mUseToolTips=1`, 1000ms delay);
        // keep `self.help` tracked for hover state without overlapping the bottom action buttons.
        let _ = &self.help;

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_video<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        radio_skin: &ee_iced::ToggleSkin,
        check_skin: &ee_iced::ToggleSkin,
        combo_skin: &ee_iced::ComboSkin,
    ) {
        let place = |el: Element<'a, Message, R>, rect: [f32; 4]| {
            let r = theme::scale_rect(rect, size);
            theme::place(el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };
        let tk = self.text_layout(size);
        let px = |r: [f32; 4]| theme::scale_rect(r, size);
        let tk_label = |s: &str, control: u32, align: Align, r: [f32; 4]| -> Element<'a, Message, R> {
            match tk.label(s, px(r), self.font(control), 0.0, align, false, Color::WHITE) {
                Some(t) => t.into(),
                None => Space::new().into(),
            }
        };
        let hover = |h: &str| {
            let h = h.to_owned();
            move |over: bool| Message::Hover(if over { Some(h.clone()) } else { None })
        };

        // Video Settings title (idx 0)
        layers.push(place(
            tk_label(&self.texts.video_title, 0, Align::Center, [20.0, 70.0, 1004.0, 105.0]),
            [20.0, 70.0, 1004.0, 105.0],
        ));

        // Port display combo boxes (hidden in-game for 112..=114)
        if !self.state.in_game {
            layers.push(place(
                SkinnedCombo::new(
                    combo_skin.clone(),
                    "window_mode",
                    self.texts.window_modes.clone(),
                    self.state.window_mode,
                    Message::WindowMode,
                )
                .placed_label(tk.combo(
                    self.texts.window_modes.get(self.state.window_mode).map(String::as_str).unwrap_or(""),
                    px([253.0, 123.0, 472.0, 142.0]),
                    self.font(112),
                    2.0,
                    Color::WHITE,
                ))
                .on_hover(hover(&self.texts.help_window_mode))
                .into(),
                [253.0, 123.0, 472.0, 142.0],
            ));
            layers.push(place(
                SkinnedCombo::new(
                    combo_skin.clone(),
                    "ui_scale",
                    self.texts.ui_scales.clone(),
                    self.state.ui_scale,
                    Message::UiScale,
                )
                .placed_label(tk.combo(
                    self.texts.ui_scales.get(self.state.ui_scale).map(String::as_str).unwrap_or(""),
                    px([253.0, 165.0, 472.0, 184.0]),
                    self.font(113),
                    2.0,
                    Color::WHITE,
                ))
                .on_hover(hover(&self.texts.help_ui_scale))
                .into(),
                [253.0, 165.0, 472.0, 184.0],
            ));
            layers.push(place(
                SkinnedCombo::new(
                    combo_skin.clone(),
                    "render_resolution",
                    self.texts.render_resolutions.clone(),
                    self.state.render_resolution,
                    Message::RenderResolution,
                )
                .placed_label(tk.combo(
                    self.texts.render_resolutions.get(self.state.render_resolution).map(String::as_str).unwrap_or(""),
                    px([253.0, 207.0, 472.0, 226.0]),
                    self.font(114),
                    2.0,
                    Color::WHITE,
                ))
                .on_hover(hover(&self.texts.help_render_res))
                .into(),
                [253.0, 207.0, 472.0, 226.0],
            ));
        }
        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "texture_resolution",
                self.texts.texture_resolutions.clone(),
                self.state.texture_resolution,
                Message::TextureResolution,
            )
            .placed_label(tk.combo(
                self.texts.texture_resolutions.get(self.state.texture_resolution).map(String::as_str).unwrap_or(""),
                px([253.0, 249.0, 472.0, 268.0]),
                self.font(111),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_texture_res))
            .into(),
            [253.0, 249.0, 472.0, 268.0],
        ));
        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "frame_rate",
                self.texts.frame_rates.clone(),
                self.state.frame_rate,
                Message::FrameRate,
            )
            .placed_label(tk.combo(
                self.texts.frame_rates.get(self.state.frame_rate).map(String::as_str).unwrap_or(""),
                px([552.0, 123.0, 771.0, 142.0]),
                self.font(115),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_frame_rate))
            .into(),
            [552.0, 123.0, 771.0, 142.0],
        ));
        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "texture_filtering",
                self.texts.texture_filterings.clone(),
                self.state.texture_filtering,
                Message::TextureFiltering,
            )
            .placed_label(tk.combo(
                self.texts.texture_filterings.get(self.state.texture_filtering).map(String::as_str).unwrap_or(""),
                px([552.0, 165.0, 771.0, 184.0]),
                self.font(116),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_filtering))
            .into(),
            [552.0, 165.0, 771.0, 184.0],
        ));
        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "brightness",
                self.texts.brightnesses.clone(),
                self.state.brightness,
                Message::Brightness,
            )
            .placed_label(tk.combo(
                self.texts.brightnesses.get(self.state.brightness).map(String::as_str).unwrap_or(""),
                px([552.0, 207.0, 771.0, 226.0]),
                self.font(117),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_brightness))
            .into(),
            [552.0, 207.0, 771.0, 226.0],
        ));

        // Graphics Options section (idx 11, 13, 123)
        layers.push(place(
            tk_label(&self.texts.graphics_options_title, 11, Align::Center, [20.0, 302.0, 1004.0, 337.0]),
            [20.0, 302.0, 1004.0, 337.0],
        ));
        if self.state.show_blood_visible {
            layers.push(place(
                SkinnedToggle::new(check_skin.clone(), "show_blood", &self.texts.show_blood, self.state.show_blood)
                    .placed_label(tk.toggle(
                        &self.texts.show_blood,
                        px([590.0, 341.0, 800.0, 361.0]),
                        self.font(13),
                        0.0,
                        false,
                        Color::WHITE,
                    ))
                    .on_press(Message::ShowBlood(!self.state.show_blood))
                    .on_hover(hover(&self.texts.help_show_blood))
                    .into(),
                [590.0, 341.0, 800.0, 361.0],
            ));
        }
        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "graphics_quality",
                self.texts.qualities.clone(),
                self.state.quality,
                Message::QualityPreset,
            )
            .placed_label(tk.combo(
                self.texts.qualities.get(self.state.quality).map(String::as_str).unwrap_or(""),
                px([320.0, 376.0, 539.0, 395.0]),
                self.font(123),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_quality))
            .into(),
            [320.0, 376.0, 539.0, 395.0],
        ));

        // Inner detail box: Model Detail (idx 74..=77)
        layers.push(place(
            tk_label(&self.texts.model_detail, 74, Align::Left, [320.0, 465.0, 540.0, 489.0]),
            [320.0, 465.0, 540.0, 489.0],
        ));
        for (control, key, label, lvl, y0, y1) in [
            (75, "model_high", &self.texts.high, DetailLevel::High, 490.0, 510.0),
            (76, "model_med", &self.texts.medium, DetailLevel::Medium, 520.0, 540.0),
            (77, "model_low", &self.texts.low, DetailLevel::Low, 550.0, 570.0),
        ] {
            layers.push(place(
                SkinnedToggle::new(radio_skin.clone(), key, label, self.state.model_detail == lvl)
                    .placed_label(tk.toggle(
                        label,
                        px([320.0, y0, 500.0, y1]),
                        self.font(control),
                        0.0,
                        false,
                        Color::WHITE,
                    ))
                    .on_press(Message::ModelDetail(lvl))
                    .on_hover(hover(&self.texts.help_model_detail))
                    .into(),
                [320.0, y0, 500.0, y1],
            ));
        }

        // Effect Detail (idx 78..=81)
        layers.push(place(
            tk_label(&self.texts.effect_detail, 78, Align::Left, [590.0, 465.0, 780.0, 489.0]),
            [590.0, 465.0, 780.0, 489.0],
        ));
        for (control, key, label, lvl, y0, y1) in [
            (79, "effect_high", &self.texts.high, DetailLevel::High, 490.0, 510.0),
            (80, "effect_med", &self.texts.medium, DetailLevel::Medium, 520.0, 540.0),
            (81, "effect_low", &self.texts.low, DetailLevel::Low, 550.0, 570.0),
        ] {
            layers.push(place(
                SkinnedToggle::new(radio_skin.clone(), key, label, self.state.effect_detail == lvl)
                    .placed_label(tk.toggle(
                        label,
                        px([590.0, y0, 780.0, y1]),
                        self.font(control),
                        0.0,
                        false,
                        Color::WHITE,
                    ))
                    .on_press(Message::EffectDetail(lvl))
                    .on_hover(hover(&self.texts.help_effect_detail))
                    .into(),
                [590.0, y0, 780.0, y1],
            ));
        }

        // Checkboxes: Shadows (86), Clouds (87), Battlefield ambients (110)
        layers.push(place(
            SkinnedToggle::new(check_skin.clone(), "shadows", &self.texts.shadows, self.state.shadows)
                .placed_label(tk.toggle(
                    &self.texts.shadows,
                    px([590.0, 590.0, 780.0, 610.0]),
                    self.font(86),
                    0.0,
                    false,
                    Color::WHITE,
                ))
                .on_press(Message::Shadows(!self.state.shadows))
                .on_hover(hover(&self.texts.help_shadows))
                .into(),
            [590.0, 590.0, 780.0, 610.0],
        ));
        layers.push(place(
            SkinnedToggle::new(check_skin.clone(), "clouds", &self.texts.clouds, self.state.clouds)
                .placed_label(tk.toggle(
                    &self.texts.clouds,
                    px([590.0, 620.0, 780.0, 640.0]),
                    self.font(87),
                    0.0,
                    false,
                    Color::WHITE,
                ))
                .on_press(Message::Clouds(!self.state.clouds))
                .on_hover(hover(&self.texts.help_clouds))
                .into(),
            [590.0, 620.0, 780.0, 640.0],
        ));
        layers.push(place(
            SkinnedToggle::new(
                check_skin.clone(),
                "battlefield_ambients",
                &self.texts.battlefield_ambients,
                self.state.battlefield_ambients,
            )
            .placed_label(tk.toggle(
                &self.texts.battlefield_ambients,
                px([590.0, 650.0, 780.0, 670.0]),
                self.font(110),
                0.0,
                false,
                Color::WHITE,
            ))
            .on_press(Message::BattlefieldAmbients(!self.state.battlefield_ambients))
            .on_hover(hover(&self.texts.help_ambients))
            .into(),
            [590.0, 650.0, 780.0, 670.0],
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn view_audio<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sy: f32,
        radio_skin: &ee_iced::ToggleSkin,
        check_skin: &ee_iced::ToggleSkin,
        combo_skin: &ee_iced::ComboSkin,
        slider_skin: &ee_iced::SliderSkin,
    ) {
        let place = |el: Element<'a, Message, R>, rect: [f32; 4]| {
            let r = theme::scale_rect(rect, size);
            theme::place(el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };
        let tk = self.text_layout(size);
        let px = |r: [f32; 4]| theme::scale_rect(r, size);
        let tk_label = |s: &str, control: u32, align: Align, r: [f32; 4]| -> Element<'a, Message, R> {
            match tk.label(s, px(r), self.font(control), 0.0, align, false, Color::WHITE) {
                Some(t) => t.into(),
                None => Space::new().into(),
            }
        };
        let hover = |h: &str| {
            let h = h.to_owned();
            move |over: bool| Message::Hover(if over { Some(h.clone()) } else { None })
        };

        // Music Settings (idx 23..=32)
        layers.push(place(
            tk_label(&self.texts.audio_title, 23, Align::Center, [20.0, 70.0, 1004.0, 105.0]),
            [20.0, 70.0, 1004.0, 105.0],
        ));
        layers.push(place(
            tk_label(&self.texts.music_volume, 24, Align::Center, [253.0, 120.0, 473.0, 140.0]),
            [253.0, 120.0, 473.0, 140.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "music_volume",
                0..=100,
                self.state.music_volume,
                Message::MusicVolume,
            )
            .on_hover(hover(&self.texts.help_music_vol))
            .into(),
            [253.0, 140.0, 473.0, 160.0],
        ));
        layers.push(place(
            tk_label(&self.texts.min, 31, Align::Left, [253.0, 164.0, 362.0, 184.0]),
            [253.0, 164.0, 362.0, 184.0],
        ));
        layers.push(place(
            tk_label(&self.texts.max, 32, Align::Right, [362.0, 164.0, 474.0, 184.0]),
            [362.0, 164.0, 474.0, 184.0],
        ));

        layers.push(place(
            tk_label(&self.texts.music_quality, 26, Align::Left, [552.0, 120.0, 775.0, 140.0]),
            [552.0, 120.0, 775.0, 140.0],
        ));
        for (control, key, lbl, q, y0, y1) in [
            (27, "music_high", &self.texts.high, MusicQuality::High, 140.0, 160.0),
            (28, "music_low", &self.texts.low, MusicQuality::Low, 170.0, 190.0),
            (29, "music_off", &self.texts.off, MusicQuality::Off, 200.0, 220.0),
        ] {
            layers.push(place(
                SkinnedToggle::new(radio_skin.clone(), key, lbl, self.state.music_quality == q)
                    .placed_label(tk.toggle(
                        lbl,
                        px([552.0, y0, 772.0, y1]),
                        self.font(control),
                        0.0,
                        false,
                        Color::WHITE,
                    ))
                    .on_press(Message::MusicQuality(q))
                    .on_hover(hover(&self.texts.help_music_qual))
                    .into(),
                [552.0, y0, 772.0, y1],
            ));
        }

        // Sound Effects Settings (idx 33..=43, 65, 66, 119..=122)
        layers.push(place(
            tk_label(&self.texts.sound_fx_title, 33, Align::Center, [20.0, 245.0, 1004.0, 280.0]),
            [20.0, 245.0, 1004.0, 280.0],
        ));
        layers.push(place(
            tk_label(&self.texts.sound_volume, 34, Align::Center, [253.0, 290.0, 473.0, 310.0]),
            [253.0, 290.0, 473.0, 310.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "sound_volume",
                0..=100,
                self.state.sound_volume,
                Message::SoundVolume,
            )
            .on_hover(hover(&self.texts.help_sound_vol))
            .into(),
            [253.0, 310.0, 473.0, 330.0],
        ));
        layers.push(place(
            tk_label(&self.texts.min, 36, Align::Left, [253.0, 334.0, 362.0, 354.0]),
            [253.0, 334.0, 362.0, 354.0],
        ));
        layers.push(place(
            tk_label(&self.texts.max, 37, Align::Right, [362.0, 334.0, 474.0, 354.0]),
            [362.0, 334.0, 474.0, 354.0],
        ));

        let test_btn_skin = theme::flat_button_skin(0.4, 14.0 * sy);
        layers.push(place(
            FlatButton::new(test_btn_skin, "test_sound", &self.texts.test_sound)
                .placed_label(tk.button(
                    &self.texts.test_sound,
                    px([263.0, 378.0, 463.0, 403.0]),
                    self.font(65),
                    2.0,
                    Color::WHITE,
                ))
                .on_press(Message::TestSound)
                .on_hover(hover(&self.texts.help_test_sound))
                .into(),
            [263.0, 378.0, 463.0, 403.0],
        ));

        layers.push(place(
            tk_label(&self.texts.master_volume, 119, Align::Center, [253.0, 430.0, 473.0, 449.0]),
            [253.0, 430.0, 473.0, 449.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "master_volume",
                0..=100,
                self.state.master_volume,
                Message::MasterVolume,
            )
            .on_hover(hover(&self.texts.help_master_vol))
            .into(),
            [253.0, 450.0, 473.0, 470.0],
        ));

        layers.push(place(
            tk_label(&self.texts.max_sounds, 38, Align::Center, [532.0, 290.0, 792.0, 310.0]),
            [532.0, 290.0, 792.0, 310.0],
        ));
        layers.push(place(
            SkinnedSlider::new(slider_skin.clone(), "max_sounds", 0..=200, self.state.max_sounds, Message::MaxSounds)
                .on_hover(hover(&self.texts.help_max_sounds))
                .into(),
            [552.0, 310.0, 772.0, 330.0],
        ));
        layers.push(place(
            tk_label(&self.texts.best, 40, Align::Left, [552.0, 332.0, 662.0, 352.0]),
            [552.0, 332.0, 662.0, 352.0],
        ));
        layers.push(place(
            tk_label(&self.texts.performance, 41, Align::Left, [552.0, 352.0, 662.0, 372.0]),
            [552.0, 352.0, 662.0, 372.0],
        ));
        layers.push(place(
            tk_label(&self.texts.best, 42, Align::Right, [662.0, 332.0, 772.0, 352.0]),
            [662.0, 332.0, 772.0, 352.0],
        ));
        layers.push(place(
            tk_label(&self.texts.audio_tab, 43, Align::Right, [662.0, 352.0, 772.0, 372.0]),
            [662.0, 352.0, 772.0, 372.0],
        ));

        layers.push(place(
            SkinnedToggle::new(
                check_skin.clone(),
                "ambient_sounds",
                &self.texts.ambient_sounds,
                self.state.ambient_sounds,
            )
            .placed_label(tk.toggle(
                &self.texts.ambient_sounds,
                px([552.0, 383.0, 772.0, 403.0]),
                self.font(66),
                0.0,
                false,
                Color::WHITE,
            ))
            .on_press(Message::AmbientSounds(!self.state.ambient_sounds))
            .on_hover(hover(&self.texts.help_ambient_sounds))
            .into(),
            [552.0, 383.0, 772.0, 403.0],
        ));
        layers.push(place(
            SkinnedToggle::new(
                check_skin.clone(),
                "mute_in_background",
                &self.texts.mute_in_background,
                self.state.mute_in_background,
            )
            .placed_label(tk.toggle(
                &self.texts.mute_in_background,
                px([552.0, 410.0, 772.0, 430.0]),
                self.font(122),
                0.0,
                false,
                Color::WHITE,
            ))
            .on_press(Message::MuteInBackground(!self.state.mute_in_background))
            .on_hover(hover(&self.texts.help_mute_bg))
            .into(),
            [552.0, 410.0, 772.0, 430.0],
        ));
        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "output_device",
                self.texts.output_devices.clone(),
                self.state.output_device,
                Message::OutputDevice,
            )
            .placed_label(tk.combo(
                self.texts.output_devices.get(self.state.output_device).map(String::as_str).unwrap_or(""),
                px([552.0, 450.0, 771.0, 469.0]),
                self.font(121),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_output_device))
            .into(),
            [552.0, 450.0, 771.0, 469.0],
        ));
    }

    fn view_interface<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        radio_skin: &ee_iced::ToggleSkin,
        combo_skin: &ee_iced::ComboSkin,
        slider_skin: &ee_iced::SliderSkin,
    ) {
        let place = |el: Element<'a, Message, R>, rect: [f32; 4]| {
            let r = theme::scale_rect(rect, size);
            theme::place(el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };
        let tk = self.text_layout(size);
        let px = |r: [f32; 4]| theme::scale_rect(r, size);
        let tk_label = |s: &str, control: u32, align: Align, r: [f32; 4]| -> Element<'a, Message, R> {
            match tk.label(s, px(r), self.font(control), 0.0, align, false, Color::WHITE) {
                Some(t) => t.into(),
                None => Space::new().into(),
            }
        };
        let num_box = |s: String, control: u32, r: [f32; 4]| -> Element<'a, Message, R> {
            let t: Element<'a, Message, R> =
                match tk.label(&s, px(r), self.font(control), 0.0, Align::Center, false, Color::WHITE) {
                    Some(t) => t.into(),
                    None => Space::new().into(),
                };
            container(t)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
                    ..Default::default()
                })
                .into()
        };
        let hover = |h: &str| {
            let h = h.to_owned();
            move |over: bool| Message::Hover(if over { Some(h.clone()) } else { None })
        };

        // Interface Settings (idx 47..=64, 118)
        layers.push(place(
            tk_label(&self.texts.interface_title, 47, Align::Center, [20.0, 70.0, 1004.0, 105.0]),
            [20.0, 70.0, 1004.0, 105.0],
        ));
        layers.push(place(
            tk_label(&self.texts.side_scroll, 48, Align::Center, [253.0, 120.0, 473.0, 140.0]),
            [253.0, 120.0, 473.0, 140.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "side_scroll",
                150..=600,
                self.state.side_scroll,
                Message::SideScroll,
            )
            .on_hover(hover(&self.texts.help_side_scroll))
            .into(),
            [253.0, 140.0, 473.0, 160.0],
        ));
        layers.push(place(
            tk_label(&self.texts.slow, 50, Align::Left, [254.0, 164.0, 363.0, 184.0]),
            [254.0, 164.0, 363.0, 184.0],
        ));
        layers.push(place(
            tk_label(&self.texts.fast, 51, Align::Right, [363.0, 164.0, 475.0, 184.0]),
            [363.0, 164.0, 475.0, 184.0],
        ));

        layers.push(place(
            tk_label(&self.texts.grab_scroll, 61, Align::Center, [253.0, 190.0, 473.0, 210.0]),
            [253.0, 190.0, 473.0, 210.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "grab_scroll",
                4..=100,
                self.state.grab_scroll,
                Message::GrabScroll,
            )
            .on_hover(hover(&self.texts.help_grab_scroll))
            .into(),
            [253.0, 210.0, 473.0, 230.0],
        ));
        layers.push(place(
            tk_label(&self.texts.slow, 64, Align::Left, [254.0, 234.0, 364.0, 254.0]),
            [254.0, 234.0, 364.0, 254.0],
        ));
        layers.push(place(
            tk_label(&self.texts.fast, 63, Align::Right, [364.0, 234.0, 475.0, 254.0]),
            [364.0, 234.0, 475.0, 254.0],
        ));

        layers.push(place(
            SkinnedCombo::new(
                combo_skin.clone(),
                "zoom_out",
                self.texts.zoom_outs.clone(),
                self.state.zoom_out,
                Message::ZoomOut,
            )
            .placed_label(tk.combo(
                self.texts.zoom_outs.get(self.state.zoom_out).map(String::as_str).unwrap_or(""),
                px([253.0, 261.0, 472.0, 280.0]),
                self.font(118),
                2.0,
                Color::WHITE,
            ))
            .on_hover(hover(&self.texts.help_zoom_out))
            .into(),
            [253.0, 261.0, 472.0, 280.0],
        ));

        layers.push(place(
            tk_label(&self.texts.mouse_sensitivity, 55, Align::Center, [552.0, 120.0, 772.0, 140.0]),
            [552.0, 120.0, 772.0, 140.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "mouse_sensitivity",
                1..=100,
                self.state.mouse_sensitivity,
                Message::MouseSensitivity,
            )
            .on_hover(hover(&self.texts.help_mouse_sens))
            .into(),
            [552.0, 140.0, 772.0, 160.0],
        ));
        layers.push(place(
            tk_label(&self.texts.low, 57, Align::Left, [553.0, 164.0, 662.0, 184.0]),
            [553.0, 164.0, 662.0, 184.0],
        ));
        layers.push(place(
            tk_label(&self.texts.high, 58, Align::Right, [662.0, 164.0, 774.0, 184.0]),
            [662.0, 164.0, 774.0, 184.0],
        ));

        layers.push(place(
            tk_label(&self.texts.mouse_orientation, 52, Align::Left, [552.0, 190.0, 772.0, 210.0]),
            [552.0, 190.0, 772.0, 210.0],
        ));
        layers.push(place(
            SkinnedToggle::new(radio_skin.clone(), "right_handed", &self.texts.right_handed, self.state.right_handed)
                .placed_label(tk.toggle(
                    &self.texts.right_handed,
                    px([552.0, 210.0, 772.0, 230.0]),
                    self.font(53),
                    0.0,
                    false,
                    Color::WHITE,
                ))
                .on_press(Message::RightHanded(true))
                .on_hover(hover(&self.texts.help_mouse_orient))
                .into(),
            [552.0, 210.0, 772.0, 230.0],
        ));
        layers.push(place(
            SkinnedToggle::new(radio_skin.clone(), "left_handed", &self.texts.left_handed, !self.state.right_handed)
                .placed_label(tk.toggle(
                    &self.texts.left_handed,
                    px([552.0, 240.0, 772.0, 260.0]),
                    self.font(54),
                    0.0,
                    false,
                    Color::WHITE,
                ))
                .on_press(Message::RightHanded(false))
                .on_hover(hover(&self.texts.help_mouse_orient))
                .into(),
            [552.0, 240.0, 772.0, 260.0],
        ));

        // Save Options (idx 89..=95)
        layers.push(place(
            tk_label(&self.texts.save_options_title, 89, Align::Center, [20.0, 290.0, 1004.0, 325.0]),
            [20.0, 290.0, 1004.0, 325.0],
        ));
        layers.push(place(
            tk_label(&self.texts.autosave_freq, 90, Align::Center, [402.0, 340.0, 622.0, 360.0]),
            [402.0, 340.0, 622.0, 360.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "autosave_freq",
                0..=20,
                self.state.autosave_minutes,
                Message::AutosaveMinutes,
            )
            .on_hover(hover(&self.texts.help_autosave_freq))
            .into(),
            [402.0, 360.0, 622.0, 380.0],
        ));
        let freq_text = if self.state.autosave_minutes == 0 {
            self.texts.off_number.clone()
        } else {
            self.state.autosave_minutes.to_string()
        };
        layers.push(place(num_box(freq_text, 92, [625.0, 360.0, 675.0, 380.0]), [625.0, 360.0, 675.0, 380.0]));

        layers.push(place(
            tk_label(&self.texts.autosaves_to_keep, 93, Align::Center, [402.0, 400.0, 622.0, 420.0]),
            [402.0, 400.0, 622.0, 420.0],
        ));
        layers.push(place(
            SkinnedSlider::new(
                slider_skin.clone(),
                "autosaves_to_keep",
                1..=100,
                self.state.autosave_count,
                Message::AutosaveCount,
            )
            .on_hover(hover(&self.texts.help_autosave_keep))
            .into(),
            [402.0, 420.0, 622.0, 440.0],
        ));
        layers.push(place(
            num_box(self.state.autosave_count.to_string(), 95, [625.0, 420.0, 675.0, 440.0]),
            [625.0, 420.0, 675.0, 440.0],
        ));
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
