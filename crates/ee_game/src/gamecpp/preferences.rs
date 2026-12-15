//! The game preferences' bodies (game core lane, round 11, lane B; were EEPreferences.cpp's `Load`, `Save`, the
//! game options' load and save, `SetLastGameOptions`, `IsNotKorean`, `EEApplyPortSettings`,
//! `EESetTextureResolution`, `EEInitializeDefaultSettings` and the settings' string callback): config.yaml's rows
//! (ee_game app settings.rs) over the C++ string members, each a one-statement case of EEGameLog.cpp's
//! `EECore11OpB` ([`super::EeGameCpp`]'s `Ep` ops).
//!
//! `EEGamePreferences` and `EEGameSettings` keep their members in place (the UI, the lobby and EEGlobals.cpp's
//! references read them): the plain ones are ee_game app settings.rs's `EeAppSettingsFields`, the base of
//! `EEGameSettings`; the strings (`UWideString`, `UString`) are reached by address. The full-screen line of `Load`
//! stays in C++ (the test profile's windowed overlay patches it: tools/build.py).
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::game_options::EeAppOptionsFields;
use crate::app::settings::{
    self, EeAppSettingsFields, Records, Strings, EE_APP_SETTINGS_HOST_GAME_NAME, EE_APP_SETTINGS_LAST_AUTO_SAVE,
    EE_APP_SETTINGS_LAST_GAME_FILE, EE_APP_SETTINGS_LAST_QUICK_SAVE, EE_APP_SETTINGS_MAP_TYPE,
    EE_APP_SETTINGS_PLAYER_NAME, EE_APP_SETTINGS_SCENARIO_AI,
};
use crate::app::settings_ffi::PlatConfig;

use super::global_objects as gobj;
use super::wstr::{self, narrow, WStr};
use super::P;

/// `IDS_GAME_UNKNOWN` (ee/EEStringIDs.h).
const IDS_GAME_UNKNOWN: i64 = 30491;

/// The resources' and the system's Korean language id.
const KOREAN: i64 = 0x412;

/// A string member of the settings: its offset and whether it is a `UWideString` (else a `UString`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub off: usize,
    pub wide: bool,
}

/// The string row `id`'s member (ee_game app settings.rs `EE_APP_SETTINGS_*`): the wide ones, else the narrow
/// last game or scenario file.
pub fn member(id: u32) -> Member {
    let wide = |off| Member { off, wide: true };
    match id {
        EE_APP_SETTINGS_PLAYER_NAME => wide(gobj::SET_PLAYER_NAME),
        EE_APP_SETTINGS_HOST_GAME_NAME => wide(gobj::SET_HOST_GAME_NAME),
        EE_APP_SETTINGS_LAST_QUICK_SAVE => wide(gobj::SET_LAST_QUICK_SAVE),
        EE_APP_SETTINGS_LAST_AUTO_SAVE => wide(gobj::SET_LAST_AUTO_SAVE),
        EE_APP_SETTINGS_MAP_TYPE => wide(gobj::SET_MAP_TYPE),
        EE_APP_SETTINGS_LAST_GAME_FILE => Member { off: gobj::SET_LAST_GAME_FILE, wide: false },
        EE_APP_SETTINGS_SCENARIO_AI => Member { off: gobj::SET_SCENARIO_AI, wide: false },
        _ => Member { off: gobj::SET_LAST_SCENARIO_FILE, wide: false },
    }
}

/// `gGamePreferences.mSettings.mScenarioAI`: the AI id a scenario's computer players play when the scenario names
/// none (`ai.scenario_engine`; empty: the classic).
pub fn scenario_ai() -> Vec<u8> {
    get_text(gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_SCENARIO_AI, false)
}

/// A string member's text (a `UString` through its `UWideString` conversion, as the callback read it).
pub fn get_text(m: P, wide: bool) -> Vec<u8> {
    if wide {
        wstr::bytes(m)
    } else {
        narrow::bytes(m)
    }
}

fn ensure_string(m: P, wide: bool) {
    if wide {
        wstr::ensure(m);
    } else {
        narrow::ensure(m);
    }
}

/// A string member set to a text (no NUL inside: the text ends at the first; a `UString` through a `UWideString`
/// of the text, the same bytes).
pub fn set_text(m: P, wide: bool, text: &[u8]) {
    ensure_string(m, wide);
    if wide {
        wstr::assign(m, text)
    } else {
        narrow::assign(m, text)
    }
}

/// A string member copied from another of the same kind (a member the fixed globals left unconstructed gets its
/// record first: the simplified `EEGameSettings` has no string members for C++ to construct).
fn copy(m: P, wide: bool, from: P) {
    ensure_string(m, wide);
    if wide {
        wstr::assign_from(m, from)
    } else {
        narrow::assign_from(m, from)
    }
}

/// The settings' strings (`s`) and their defaults' (`d`: none when writing).
struct Members<'a> {
    s: P,
    d: Option<&'a Defaults>,
}

impl Strings for Members<'_> {
    fn get(&mut self, id: u32) -> Vec<u8> {
        let m = member(id);
        get_text(self.s + m.off, m.wide)
    }
    fn set(&mut self, id: u32, value: &[u8]) {
        let m = member(id);
        set_text(self.s + m.off, m.wide, value);
    }
    fn set_default(&mut self, id: u32) {
        let m = member(id);
        if let Some(d) = self.d {
            copy(self.s + m.off, m.wide, d.string(id));
        }
    }
}

/// `&EEGamePreferences::sDefaultSettings` (global_objects.rs).
#[cfg(not(test))]
pub(crate) fn default_settings_object() -> P {
    super::global_objects::default_settings()
}

/// The tests have no C++ objects: a call is a bug of the test.
#[cfg(test)]
pub(crate) fn default_settings_object() -> P {
    panic!("no C++ settings in the tests")
}

/// What `EEReadSettings` read of a default-constructed `EEGameSettings` (game core 24, fork E: was a C++ object
/// the host made and deleted): the plain members, the last game options' and the strings a missing row copies.
struct Defaults {
    settings: EeAppSettingsFields,
    options: EeAppOptionsFields,
    player_name: WStr,
    host_game_name: WStr,
    last_quick_save: WStr,
    last_auto_save: WStr,
    map_type: WStr,
    last_game_file: narrow::NStr,
    last_scenario_file: narrow::NStr,
}

impl Defaults {
    /// The string row `id`'s default (a C++ string's address; the rows [`member`] names).
    fn string(&self, id: u32) -> P {
        match id {
            EE_APP_SETTINGS_PLAYER_NAME => self.player_name.0,
            EE_APP_SETTINGS_HOST_GAME_NAME => self.host_game_name.0,
            EE_APP_SETTINGS_LAST_QUICK_SAVE => self.last_quick_save.0,
            EE_APP_SETTINGS_LAST_AUTO_SAVE => self.last_auto_save.0,
            EE_APP_SETTINGS_MAP_TYPE => self.map_type.0,
            EE_APP_SETTINGS_LAST_GAME_FILE => self.last_game_file.0,
            _ => self.last_scenario_file.0,
        }
    }

    fn records(&self) -> Records {
        Records { settings: self.settings, options: self.options }
    }
}

/// `EEDefaultSettings`: a default-constructed settings object (`EEGameSettings()`: the settings' defaults, the game
/// options' constructor defaults, empty strings) with the names from `sDefaultSettings` (the ones
/// `EEInitializeDefaultSettings` set) and the last game options' literals (not a copy of `sDefaultSettings`, whose
/// game options' assignment reads the world rules, not loaded yet).
fn default_settings() -> Defaults {
    let mut d = Defaults {
        settings: EeAppSettingsFields::default(),
        options: super::options::constructed_fields(),
        player_name: WStr::new(),
        host_game_name: WStr::new(),
        last_quick_save: WStr::new(),
        last_auto_save: WStr::new(),
        map_type: WStr::new(),
        last_game_file: narrow::NStr::new(),
        last_scenario_file: narrow::NStr::new(),
    };
    let defaults = default_settings_object();
    copy(d.player_name.0, true, defaults + gobj::SET_PLAYER_NAME);
    copy(d.host_game_name.0, true, defaults + gobj::SET_HOST_GAME_NAME);
    settings::last_options_default(&mut d.options, ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32);
    set_text(d.map_type.0, true, b"Continental");
    d
}

/// `EEReadSettings`: one part's rows (the settings, or the last game options) read from config.yaml.
fn read_settings(game_options: bool) {
    let s = gobj::settings() as P;
    let d = default_settings();
    let mut records = gobj::config_records();
    settings::read(&mut PlatConfig, &mut Members { s, d: Some(&d) }, &mut records, &d.records(), game_options);
    gobj::commit_config(&records, game_options);
}

/// `EEWriteSettings`: one part's rows written -> the first failure, else 0.
fn write_settings(game_options: bool) -> i32 {
    let s = gobj::settings() as P;
    settings::write(&mut PlatConfig, &mut Members { s, d: None }, &gobj::config_records(), game_options)
}

/// `IsNotKorean`: neither the game resources' language nor the system's is Korean.
pub fn ee_gamecpp_prefs_is_not_korean() -> bool {
    // gResource->GetLanguage(): the strings' language, else the system's (lle/UResourceFile.h)
    let os = i64::from(ee_base::util::system::ee_util_os_language());
    let strings = i64::from(ee_base::util::strings::ee_util_resource_strings_language());
    let resources = if strings != 0 { strings } else { os & 0xffff };
    !(resources == KOREAN || os == KOREAN)
}

/// The texture packs (`EESetTextureResolution`; docs/DATA_FORMATS.md "Texture packs"): resolution 2 draws
/// Data/Textures-4x at half size (one more MIP level dropped), 4 at full size, 3 the rebuilt Goliath pack
/// (Data/Textures-goliath and Data/Models-goliath), anything else the original textures.
pub fn texture_pack(resolution: i32) -> (Option<&'static CStr>, i32, i32) {
    match resolution {
        2 => (Some(c"textures-4x"), 2, 1),
        3 => (Some(c"textures-goliath"), 0, 0),
        4 => (Some(c"textures-4x"), 2, 0),
        _ => (None, 0, 0),
    }
}

/// `EESetTextureResolution`.
pub fn ee_gamecpp_prefs_texture_resolution(resolution: i32) {
    let (directory, shift, drop) = texture_pack(resolution);
    let directory = directory.map_or(std::ptr::null(), |d| d.as_ptr());
    super::texpack_set(directory, shift, drop);
    // the Goliath line's models come from Data/Models-goliath; a model it does not have stays original
    ee_render::ge::manager_ffi::ee_ge_modelpack_set(resolution == 3);
}

/// `EEApplyPortSettings`: the port's settings to the camera, the renderer and the mixer.
pub fn apply_port_g_prefs() {
    let s = gobj::with_pref(|live| *live);
    crate::gamecpp::globals::set!(gCameraMaxZoom, s.mMaximumZoomOut as f32 / 100.0f32);
    sys::render_percent(s.mRenderResolution as _);
    sys::frame_limit(s.mFrameRateLimit);
    sys::texture_filtering(s.mTextureFiltering as _);
    sys::brightness(s.mBrightness as f32 / 100.0f32);
    sys::render_stats();
    sys::master_volume(s.mMasterVolume as f32 / 100.0f32);
    sys::output_device(&settings::audio_device_name(&s));
}

/// Focus callbacks may run while the settings form is being edited. Only
/// apply the persisted value or the value committed by the settings host.
static MUTE_IN_BACKGROUND: AtomicBool = AtomicBool::new(true);

pub(crate) fn publish_settings(
    settings: &EeAppSettingsFields,
    effects: Option<&ee_sim::world::graphic_effects::GraphicEffects>,
) {
    if let Some(effects) = effects {
        effects.set_detail(settings.mEffectDetail as u32);
    }
    MUTE_IN_BACKGROUND.store(settings.mMuteInBackground, Ordering::Relaxed);
}

pub(crate) fn mute_in_background() -> bool {
    MUTE_IN_BACKGROUND.load(Ordering::Relaxed)
}

/// `EEGamePreferences::Load` but its full-screen line: every setting read from config.yaml (the default written
/// for each missing value; no blood in Korean), the settings that are not stored, the port's switches, then the
/// game options -> their result.
pub fn load_g_prefs(effects: &ee_sim::world::graphic_effects::GraphicEffects) -> i32 {
    let s = gobj::settings() as P;
    let defaults = default_settings_object();
    read_settings(false);
    let korean = !ee_gamecpp_prefs_is_not_korean();
    let d = *super::records::at_head_mut::<EeAppSettingsFields>(defaults, 0);
    let changed = gobj::with_pref(|loaded| {
        let rewrite = settings::after_load(loaded, &d, korean);
        publish_settings(loaded, Some(effects));
        rewrite.then_some(loaded.mTextureResolution)
    });
    if let Some(resolution) = changed {
        ee_base::plat_core::config::set_int(b"graphics", b"texture_resolution", resolution as i32);
    }
    let kept = [
        (gobj::SET_RASTERIZER_NAME, false),
        (gobj::SET_SIERRA_USER_ID, true),
        (gobj::SET_SIERRA_GAME_NAME, true),
        (gobj::SET_WON_NET_PASSWORD, false),
    ];
    for (off, wide) in kept {
        copy(s + off, wide, defaults + off);
    }
    // the game's own location is where it runs from (the data root), never a stored path: a play folder can move
    for (directory, to) in [(false, gobj::SET_INSTALLED_VOLUME), (true, gobj::SET_INSTALLED_DIRECTORY)] {
        let m = s + to;
        narrow::assign(m, &narrow::bytes(ee_base::ustring::ee_ustring_startup_path(directory) as P));
        narrow::upper(m);
    }
    apply_port_g_prefs();
    ee_gamecpp_prefs_texture_resolution(gobj::with_pref(|live| live.mTextureResolution));
    read_settings(true);
    0
}

/// Save settings and game options even if the first pass fails. Return the first failure.
pub fn save_g_prefs() -> i32 {
    let result = write_settings(false);
    let options = write_settings(true);
    if result != 0 {
        result
    } else {
        options
    }
}

/// Keep a new random-map game's options (load type 0) as the last ones, then save.
pub fn set_last_lobby_options() {
    if gobj::with_lobby_options(|options| options.fields_mut().mLoadType) == 0 {
        let last = gobj::settings() as P + gobj::SET_OPTIONS;
        super::options::ee_gamecpp_options_assign(
            last as *mut c_void,
            super::records::lobby_options_ptr() as *const c_void,
        );
    }
    save_g_prefs();
}

/// `EEInitializeDefaultSettings`: the default player, host and Sierra names the "unknown" string, the WON password "".
pub fn ee_gamecpp_prefs_init_defaults() {
    let d = default_settings_object();
    for off in [gobj::SET_HOST_GAME_NAME, gobj::SET_PLAYER_NAME, gobj::SET_SIERRA_USER_ID, gobj::SET_SIERRA_GAME_NAME] {
        wstr::resource(d + off, IDS_GAME_UNKNOWN);
    }
    set_text(d + gobj::SET_WON_NET_PASSWORD, false, b"");
}

// The renderer's and the mixer's settings (ee_render gx, ee_audio mixer: their C ABI).
/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    use ee_render::gx::ffi::gx_set_brightness;
    use ee_render::gx::ffi::gx_set_frame_limit;
    use ee_render::gx::ffi::gx_set_render_percent;
    use ee_render::gx::ffi::gx_set_texture_filtering;
    pub fn render_percent(percent: u32) {
        gx_set_render_percent(percent)
    }
    pub fn frame_limit(frames_per_second: i32) {
        gx_set_frame_limit(frames_per_second)
    }
    pub fn texture_filtering(mode: u32) {
        gx_set_texture_filtering(mode)
    }
    pub fn brightness(gamma: f32) {
        gx_set_brightness(gamma)
    }
    /// `EE_RENDER_STATS=<n>`: the renderer's stats line every n frames.
    pub fn render_stats() {
        let every = std::env::var("EE_RENDER_STATS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        ee_render::gx::ffi::with_renderer(|r| {
            r.set_stats_every(every);
        });
    }
    pub fn master_volume(volume: f32) {
        ee_audio::mixer::ffi::SPIMSetMasterVolume(volume)
    }
    pub fn output_device(name: &str) {
        ee_audio::mixer::ffi::SPIMSetOutputDevice(name)
    }
}

/// The tests set nothing outside Rust: a call is a bug of the test.
#[cfg(test)]
mod sys {

    pub fn render_percent(_: u32) {
        panic!("no renderer in the tests")
    }
    pub fn frame_limit(_: i32) {
        panic!("no renderer in the tests")
    }
    pub fn texture_filtering(_: u32) {
        panic!("no renderer in the tests")
    }
    pub fn brightness(_: f32) {
        panic!("no renderer in the tests")
    }
    pub fn render_stats() {
        panic!("no renderer in the tests")
    }
    pub fn master_volume(_: f32) {
        panic!("no mixer in the tests")
    }
    pub fn output_device(_: &str) {
        panic!("no mixer in the tests")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::settings::{EE_APP_SETTINGS_LAST_SCENARIO_FILE, EE_APP_SETTINGS_SCENARIO_AI};

    #[test]
    fn the_string_rows_name_their_members() {
        assert_eq!(member(EE_APP_SETTINGS_PLAYER_NAME), Member { off: gobj::SET_PLAYER_NAME, wide: true });
        assert_eq!(member(EE_APP_SETTINGS_MAP_TYPE), Member { off: gobj::SET_MAP_TYPE, wide: true });
        assert_eq!(member(EE_APP_SETTINGS_LAST_GAME_FILE), Member { off: gobj::SET_LAST_GAME_FILE, wide: false });
        assert_eq!(
            member(EE_APP_SETTINGS_LAST_SCENARIO_FILE),
            Member { off: gobj::SET_LAST_SCENARIO_FILE, wide: false }
        );
        assert!(member(EE_APP_SETTINGS_LAST_AUTO_SAVE).wide && member(EE_APP_SETTINGS_LAST_QUICK_SAVE).wide);
        assert!(member(EE_APP_SETTINGS_HOST_GAME_NAME).wide);
        assert_eq!(member(EE_APP_SETTINGS_SCENARIO_AI), Member { off: gobj::SET_SCENARIO_AI, wide: false });
    }

    #[test]
    fn the_texture_resolutions_pick_the_pack() {
        assert_eq!(texture_pack(2), (Some(c"textures-4x"), 2, 1));
        assert_eq!(texture_pack(4), (Some(c"textures-4x"), 2, 0));
        assert_eq!(texture_pack(3), (Some(c"textures-goliath"), 0, 0));
        assert_eq!(texture_pack(0), (None, 0, 0));
    }
}
