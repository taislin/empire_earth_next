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

/// A string member set to a text (no NUL inside: the text ends at the first; a `UString` through a `UWideString`
/// of the text, the same bytes).
pub fn set_text(m: P, wide: bool, text: &[u8]) {
    use ee_base::ustring::{EeUStringObj, EeUWideStringObj};
    if wide {
        if wstr::state(m).is_null() {
            // SAFETY: the member's record slot, written by its owner
            unsafe { *(m as *mut EeUWideStringObj) = EeUWideStringObj::new() };
        }
        wstr::assign(m, text)
    } else {
        if narrow::state(m).is_null() {
            // SAFETY: the member's record slot, written by its owner
            unsafe { *(m as *mut EeUStringObj) = EeUStringObj::new() };
        }
        narrow::assign(m, text)
    }
}

/// A string member copied from another of the same kind (a member the fixed globals left unconstructed gets its
/// record first: the simplified `EEGameSettings` has no string members for C++ to construct).
fn copy(m: P, wide: bool, from: P) {
    use ee_base::ustring::{EeUStringObj, EeUWideStringObj};
    if wide {
        if wstr::state(m).is_null() {
            // SAFETY: the member's record slot, written by its owner
            unsafe { *(m as *mut EeUWideStringObj) = EeUWideStringObj::new() };
        }
        wstr::assign_from(m, from)
    } else {
        if narrow::state(m).is_null() {
            // SAFETY: the member's record slot, written by its owner
            unsafe { *(m as *mut EeUStringObj) = EeUStringObj::new() };
        }
        narrow::assign_from(m, from)
    }
}

fn fields<'a>(s: P) -> &'a mut EeAppSettingsFields {
    // SAFETY: the settings' plain members (the base), used before the next C++ call that writes them
    unsafe { &mut *(s as *mut EeAppSettingsFields) }
}

fn records(s: P) -> Records {
    Records { settings: s as *mut EeAppSettingsFields, options: (s + gobj::SET_OPTIONS) as *mut EeAppOptionsFields }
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

    fn records(&mut self) -> Records {
        Records { settings: &mut self.settings, options: &mut self.options }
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
fn read_settings(s: P, game_options: bool) {
    let mut d = default_settings();
    let defaults = d.records();
    settings::read(&mut PlatConfig, &mut Members { s, d: Some(&d) }, records(s), defaults, game_options);
}

/// `EEWriteSettings`: one part's rows written -> the first failure, else 0.
fn write_settings(s: P, game_options: bool) -> i32 {
    settings::write(&mut PlatConfig, &mut Members { s, d: None }, records(s), game_options) as i32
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
/// Data/Textures-4x at half size (one more MIP level dropped), 4 at full size, anything else the original textures.
pub fn texture_pack(resolution: i32) -> (Option<&'static CStr>, i32, i32) {
    match resolution {
        2 => (Some(c"textures-4x"), 2, 1),
        4 => (Some(c"textures-4x"), 2, 0),
        _ => (None, 0, 0),
    }
}

/// `EESetTextureResolution`.
pub fn ee_gamecpp_prefs_texture_resolution(resolution: i32) {
    let (directory, shift, drop) = texture_pack(resolution);
    let directory = directory.map_or(std::ptr::null(), |d| d.as_ptr());
    // SAFETY: NULL or a NUL-ended name
    unsafe { ee_render::ge::manager_ffi::ee_ge_texpack_set(directory, shift, drop) };
}

/// `EEApplyPortSettings`: the port's settings to the camera, the renderer and the mixer.
pub fn ee_gamecpp_prefs_apply_port(settings: *mut c_void) {
    let s = *fields(settings as P);
    crate::gamecpp::globals::set!(gCameraMaxZoom, s.mMaximumZoomOut as f32 / 100.0f32);
    sys::render_percent(s.mRenderResolution as _);
    sys::frame_limit(s.mFrameRateLimit);
    sys::texture_filtering(s.mTextureFiltering as _);
    sys::brightness(s.mBrightness as f32 / 100.0f32);
    sys::render_engine(ee_render::renderer::Engine::from_index(s.mRenderEngine));
    sys::master_volume(s.mMasterVolume as f32 / 100.0f32);
    sys::output_device(s.mAudioDevice.as_ptr());
}

/// `EEGamePreferences::Load` but its full-screen line: every setting read from config.yaml (the default written
/// for each missing value; no blood in Korean), the settings that are not stored, the port's switches, then the
/// game options -> their result.
pub fn ee_gamecpp_prefs_load(prefs: *mut c_void) -> i32 {
    let s = prefs as P + gobj::PREFS_SETTINGS;
    let defaults = default_settings_object();
    read_settings(s, false);
    let korean = !ee_gamecpp_prefs_is_not_korean();
    let d = *fields(defaults);
    if settings::after_load(fields(s), &d, korean) {
        let resolution = fields(s).mTextureResolution;
        // SAFETY: NUL-ended strings
        unsafe {
            ee_base::plat_core::config::PlatConfigSetInt(
                c"graphics".as_ptr(),
                c"texture_resolution".as_ptr(),
                resolution as i32,
            )
        };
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
    ee_gamecpp_prefs_apply_port(s as *mut c_void);
    ee_gamecpp_prefs_texture_resolution(fields(s).mTextureResolution);
    ee_gamecpp_prefs_load_options(prefs)
}

/// `LoadGameOptions`: the last game options from config.yaml's game_options block -> 0.
pub fn ee_gamecpp_prefs_load_options(prefs: *mut c_void) -> i32 {
    read_settings(prefs as P + gobj::PREFS_SETTINGS, true);
    0
}

/// `&gGamePreferences`.
fn g_prefs() -> *mut c_void {
    gobj::gGamePreferences.as_mut_ptr().cast()
}

/// `gGamePreferences.Save()` (game core 24: was the hosts' `PrefSave` case and the screens' shims).
pub fn save_g_prefs() -> i32 {
    ee_gamecpp_prefs_save(g_prefs())
}

/// `EEApplyPortSettings(gGamePreferences.GetSettings())` (game core 24: was EEScreens.cpp's shim).
pub fn apply_port_g_prefs() {
    ee_gamecpp_prefs_apply_port((g_prefs() as P + gobj::PREFS_SETTINGS) as *mut c_void);
}

/// `gGamePreferences.SetLastGameOptions(gWorld.mLobbyOptions)` (game core 24: was EEScreens.cpp's shim).
pub fn set_last_lobby_options() {
    ee_gamecpp_prefs_set_last_options(g_prefs(), super::records::lobby_options_ptr() as *const c_void);
}

/// `Save`: every setting, then the game options -> the first failure (0 when every value was written).
pub fn ee_gamecpp_prefs_save(prefs: *mut c_void) -> i32 {
    let result = write_settings(prefs as P + gobj::PREFS_SETTINGS, false);
    let options = ee_gamecpp_prefs_save_options(prefs);
    if result != 0 {
        result
    } else {
        options
    }
}

/// `SaveGameOptions` -> the first failure, else 0.
pub fn ee_gamecpp_prefs_save_options(prefs: *mut c_void) -> i32 {
    write_settings(prefs as P + gobj::PREFS_SETTINGS, true)
}

/// `SetLastGameOptions`: a new random-map game's options (load type 0) kept as the last ones, then the save.
pub fn ee_gamecpp_prefs_set_last_options(prefs: *mut c_void, options: *const c_void) {
    // SAFETY: the options' plain members (the base)
    let load_type = unsafe { (*(options as P as *const EeAppOptionsFields)).mLoadType };
    if load_type == 0 {
        let last = prefs as P + gobj::PREFS_SETTINGS + gobj::SET_OPTIONS;
        super::options::ee_gamecpp_options_assign(last as *mut c_void, options);
    }
    ee_gamecpp_prefs_save(prefs);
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
    use std::ffi::c_char;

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
    /// `render.engine` (docs/progress/renderer-simplification-plan.md), and `EE_RENDER_STATS=<n>`: the renderer's
    /// stats line every n frames
    pub fn render_engine(engine: ee_render::renderer::Engine) {
        let every = std::env::var("EE_RENDER_STATS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        ee_render::gx::ffi::with_renderer(|r| {
            r.set_engine(engine);
            r.set_stats_every(every);
        });
    }
    pub fn master_volume(volume: f32) {
        ee_audio::mixer::ffi::SPIMSetMasterVolume(volume)
    }
    pub fn output_device(name: *const c_char) {
        let s = if name.is_null() {
            ""
        } else {
            // SAFETY: the settings' NUL-ended device name
            unsafe { std::ffi::CStr::from_ptr(name) }.to_str().unwrap_or("")
        };
        ee_audio::mixer::ffi::SPIMSetOutputDevice(s)
    }
}

/// The tests set nothing outside Rust: a call is a bug of the test.
#[cfg(test)]
mod sys {
    use std::ffi::c_char;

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
    pub fn render_engine(_: ee_render::renderer::Engine) {
        panic!("no renderer in the tests")
    }
    pub fn master_volume(_: f32) {
        panic!("no mixer in the tests")
    }
    pub fn output_device(_: *const c_char) {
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
        assert_eq!(texture_pack(0), (None, 0, 0));
        assert_eq!(texture_pack(3), (None, 0, 0));
    }
}
