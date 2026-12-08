//! The game settings (`EEGameSettings`, `EEGamePreferences`; ee/EEGamePreferences.h, EEPreferences.cpp): the plain
//! members as [`EeAppSettingsFields`], the base of the C++ class, their defaults (the constructor), and config.yaml's
//! rows: each setting's block, key, kind and member, read with its default written back for a missing or out-of-range
//! value, written in the rows' order (the file's order: docs/DATA_FORMATS.md "config.yaml"). The last game's options
//! are rows over the options' record (game_options.rs). `Load`'s settings that are not stored and its port switches
//! are [`after_load`].
//!
//! The file is ee_plat_core's (`PlatConfig*`, through [`Config`]); the string members stay C++ (`UWideString`,
//! `UString`) and are read and written through [`Strings`].

#![allow(non_snake_case)]

use crate::app::game_options::EeAppOptionsFields;
use std::os::raw::c_char;

/// `EEGameSettings`' plain members (the game options and the strings stay C++), in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeAppSettingsFields {
    pub mMouseSensitivity: f32,
    pub mSideScrollSpeed: f32,
    pub mGrabScrollSpeed: f32,
    pub mSoundVolume: f32,
    pub mMusicVolume: f32,
    pub mMaxNumberOfSounds: f32,
    pub mUnitScaleFactor: f32,
    pub mZoomLock: f32,
    pub mZoomStyle: i32,
    pub mL53C: i32,
    pub mL540: i32,
    pub mScreenMode: i32,
    pub mButtonMIPLevelsToDrop: i32,
    pub mL54C: i32,
    pub mL550: i32,
    pub mL554: i32,
    pub mL558: i32,
    pub mL55C: i32,
    pub mL560: i32,
    /// `gDifficultyLevel`
    pub mComputerPlayerDifficultyLevel: i32,
    pub mGameBitDepth: i32,
    pub mGameWindowHeight: u32,
    pub mGameWindowWidth: u32,
    pub mCTSendIntervalStepUp: i32,
    pub mCTSendIntervalStepDown: i32,
    pub mMaxPTsPerSecond: i32,
    pub mMinPTsPerSecond: i32,
    pub mMaxCTSendInterval: i32,
    pub mMIPLevelsToDrop: i32,
    pub mModelDetail: i32,
    pub mEffectDetail: i32,
    pub mNetworkAdapter: i32,
    pub mPTRateTuningThreshold: u32,
    pub mScreenID: i32,
    pub mStartingKeyboardLayout: i32,
    pub mTerrainMIPLevelsToDrop: i32,
    pub mTextureBitDepth: i32,
    pub mNumberOfAutoSaves: u32,
    pub mAutoSaveInMilliseconds: u32,
    pub mLastOpenPostGameStatsPage: i32,
    pub mL5B8: i32,
    pub mL5BC: i32,
    pub mB5C0: bool,
    /// `gZoomEnabled`
    pub mZoomEnabled: bool,
    pub mB5C2: bool,
    pub mAnimationSmoothing: bool,
    pub mB5C4: bool,
    pub mB5C5: bool,
    pub mB5C6: bool,
    pub mDisplayClouds: bool,
    pub mDisplayShadows: bool,
    pub mDisplayBattlefieldAmbients: bool,
    pub mB5CA: bool,
    pub mB5CB: bool,
    pub mB5CC: bool,
    pub mEnableAnimalHerds: bool,
    pub mTrilinearFilter: bool,
    /// the start screen shows when set
    pub mFullScreen: bool,
    pub mReverbEnabled: bool,
    pub mWaitForVSync: bool,
    pub mAmbientSounds: bool,
    pub mShowBlood: bool,
    pub mMusicEnabled: bool,
    pub mRightHandMouseOrientation: bool,
    pub mB5D6: bool,
    pub mUnitLighting: bool,
    pub mUseAreaEffectOverlays: bool,
    pub mUseCandidateWindow: bool,
    pub mDisplayWeatherEffects: bool,
    pub mDebugOOSHandling: bool,
    pub mTakeJPGScreenshots: bool,
    pub mAntiAliasing: bool,
    pub mTakeEndGameScreenshots: bool,
    pub mShowAutoWaypoints: bool,
    /// port: 0 (the original textures), 2 or 4 (Data/Textures-4x), 3 (Data/Textures-goliath and Data/Models-goliath)
    pub mTextureResolution: i32,
    /// port: percent, 0 Auto
    pub mUIScale: i32,
    /// port: percent of the display's pixels (50..100)
    pub mRenderResolution: i32,
    /// port: 0 full screen (borderless), 1 windowed
    pub mWindowMode: i32,
    /// port: 0 v-sync, -1 unlimited, else frames a second
    pub mFrameRateLimit: i32,
    /// port: 0 bilinear, 1 trilinear, 2 anisotropic
    pub mTextureFiltering: i32,
    /// port: percent (100 unchanged)
    pub mBrightness: i32,
    /// port: percent
    pub mMasterVolume: i32,
    pub mMuteInBackground: bool,
    /// port: percent of the original's farthest zoom (100..300)
    pub mMaximumZoomOut: i32,
    /// port: 1 writes Logs/game-*.log
    pub mGameLog: i32,
    /// port: the audio device's name (empty: the system's default)
    pub mAudioDevice: [c_char; 128],
    /// port: the main menu drawn by iced (config.yaml `ui_iced: main_menu`; docs/progress/iced-migration-plan.md)
    pub mIcedMainMenu: bool,
    /// port: the single player menu drawn by iced (config.yaml `ui_iced: single_player`)
    pub mIcedSinglePlayer: bool,
    /// port: the game settings screen drawn by iced (config.yaml `ui_iced: settings`)
    pub mIcedSettings: bool,
    /// port: the random map setup screen drawn by iced (config.yaml `ui_iced: random_map`)
    pub mIcedRandomMap: bool,
    /// port: the campaign picker screen drawn by iced (config.yaml `ui_iced: campaign`)
    pub mIcedCampaign: bool,
    /// port: the single-player load game screen drawn by iced (config.yaml `ui_iced: load_save`)
    pub mIcedLoadSave: bool,
    /// port: the scenario picker screen drawn by iced (config.yaml `ui_iced: scenario_picker`)
    pub mIcedScenarioPicker: bool,
    /// port: the in-game pause/options menu drawn by iced (config.yaml `ui_iced: pause_menu`)
    pub mIcedPauseMenu: bool,
    /// port: the in-game chat log dialog drawn by iced (config.yaml `ui_iced: chat_log`)
    pub mIcedChatLog: bool,
    /// port: the post-game summary screen drawn by iced (config.yaml `ui_iced: post_game`)
    pub mIcedPostGame: bool,
    /// port: the civilization builder screen drawn by iced (config.yaml `ui_iced: civ_builder`)
    pub mIcedCivBuilder: bool,
    /// port: the in-game HUD drawn by iced (config.yaml `ui_iced: hud`)
    pub mIcedHud: bool,
    /// port: the in-game save game dialog drawn by iced (config.yaml `ui_iced: save_game`)
    pub mIcedSaveGame: bool,
    /// port: the game tools menu drawn by iced (config.yaml `ui_iced: game_tools`)
    pub mIcedGameTools: bool,
    /// port: the scenario intro/briefing dialog drawn by iced (config.yaml `ui_iced: scenario_intro`)
    pub mIcedScenarioIntro: bool,
    /// port: the in-game diplomacy & tribute dialog drawn by iced (config.yaml `ui_iced: diplomacy`)
    pub mIcedDiplomacy: bool,
    /// port: the scenario editor main shell drawn by iced (config.yaml `ui_iced: scenario_editor`)
    pub mIcedScenarioEditor: bool,
    /// port: the custom campaign picker dialog drawn by iced (config.yaml `ui_iced: custom_campaign`)
    pub mIcedCustomCampaign: bool,
    /// port: the campaign scenario select screen drawn by iced (config.yaml `ui_iced: campaign_scenario`)
    pub mIcedCampaignScenario: bool,
    /// port: the predefined civilization choice screen drawn by iced (config.yaml `ui_iced: civ_choice`)
    pub mIcedCivChoice: bool,
    /// port: the in-game chat input popup dialog drawn by iced (config.yaml `ui_iced: chat_input`)
    pub mIcedChatInput: bool,
    /// port: the splash / loading screen drawn by iced (config.yaml `ui_iced: splash`)
    pub mIcedSplash: bool,
    /// port: legacy `config.yaml` `render.engine: classic | wgpu` field, accepted and ignored for backward config
    /// compatibility (rendering always uses `wgpu`; docs/progress/renderer-simplification-plan.md)
    pub mRenderEngine: i32,
    /// port: the scenario editor sub-dialogs (Map/Players/Areas/Instructions/Groups/Tech) drawn by iced
    /// (config.yaml `ui_iced: editor_subscreens`)
    pub mIcedEditorSubscreens: bool,
    /// port: the campaign editor screen (form 24) drawn by iced (config.yaml `ui_iced: campaign_editor`)
    pub mIcedCampaignEditor: bool,
    /// port: the scenario editor triggers/conditions/effects/actions sub-dialogs drawn by iced (config.yaml
    /// `ui_iced: editor_triggers`)
    pub mIcedEditorTriggers: bool,
    /// port: the LAN lobby screen drawn by iced (config.yaml `ui_iced: lan_lobby`)
    pub mIcedLanLobby: bool,
    /// port: the WON Internet lobby & account screens drawn by iced (config.yaml `ui_iced: won_internet`)
    pub mIcedWonInternet: bool,
    /// port: the WON multiplayer dialogs drawn by iced (config.yaml `ui_iced: won_dialogs`)
    pub mIcedWonDialogs: bool,
    /// port: the multiplayer game staging room drawn by iced (config.yaml `ui_iced: won_staging`)
    pub mIcedWonStaging: bool,
    /// port: explicit windowed client width in pixels (config.yaml `display: window_width`; 0 = auto 80% of display)
    pub mWindowWidth: i32,
    /// port: explicit windowed client height in pixels (config.yaml `display: window_height`; 0 = auto 80% of display)
    pub mWindowHeight: i32,
}

impl Default for EeAppSettingsFields {
    /// `EEGameSettings()`'s values (0x1324f8)
    fn default() -> Self {
        EeAppSettingsFields {
            mMouseSensitivity: 0.3125,
            mSideScrollSpeed: 2.0,
            mGrabScrollSpeed: 0.2,
            mSoundVolume: 1.0,
            mMusicVolume: 0.65,
            mMaxNumberOfSounds: 1.0,
            mUnitScaleFactor: 1.0,
            mZoomLock: 1.0,
            mZoomStyle: 0,
            mL53C: 15020,
            mL540: 0,
            mScreenMode: 1,
            mButtonMIPLevelsToDrop: 0,
            mL54C: 0,
            mL550: 0,
            mL554: 0,
            mL558: 0,
            mL55C: 0,
            mL560: 0,
            mComputerPlayerDifficultyLevel: 1,
            mGameBitDepth: 16,
            mGameWindowHeight: 600,
            mGameWindowWidth: 800,
            mCTSendIntervalStepUp: 125,
            mCTSendIntervalStepDown: 10,
            mMaxPTsPerSecond: 125,
            mMinPTsPerSecond: 15,
            mMaxCTSendInterval: 2250,
            mMIPLevelsToDrop: 0,
            mModelDetail: 2,
            mEffectDetail: 2,
            mNetworkAdapter: 0,
            mPTRateTuningThreshold: 30,
            mScreenID: 0,
            mStartingKeyboardLayout: 0,
            mTerrainMIPLevelsToDrop: 0,
            mTextureBitDepth: 16,
            mNumberOfAutoSaves: 10,
            mAutoSaveInMilliseconds: 600000,
            mLastOpenPostGameStatsPage: 1,
            mL5B8: 0,
            mL5BC: 1,
            mB5C0: true,
            mZoomEnabled: true,
            mB5C2: true,
            mAnimationSmoothing: true,
            mB5C4: false,
            mB5C5: true,
            mB5C6: false,
            mDisplayClouds: true,
            mDisplayShadows: true,
            mDisplayBattlefieldAmbients: true,
            mB5CA: true,
            mB5CB: true,
            mB5CC: true,
            mEnableAnimalHerds: true,
            mTrilinearFilter: true,
            // TEST ONLY: the test profile's build (the `test_profile` feature) is windowed
            mFullScreen: !cfg!(feature = "test_profile"),
            mReverbEnabled: true,
            mWaitForVSync: true,
            mAmbientSounds: true,
            mShowBlood: true,
            mMusicEnabled: true,
            mRightHandMouseOrientation: true,
            mB5D6: false,
            mUnitLighting: true,
            mUseAreaEffectOverlays: true,
            mUseCandidateWindow: false,
            mDisplayWeatherEffects: false,
            mDebugOOSHandling: true,
            mTakeJPGScreenshots: false,
            mAntiAliasing: false,
            mTakeEndGameScreenshots: false,
            mShowAutoWaypoints: false,
            mTextureResolution: 0,
            mUIScale: 0,
            mRenderResolution: 100,
            mWindowMode: 0,
            mFrameRateLimit: 0,
            mTextureFiltering: 2,
            mBrightness: 100,
            mMasterVolume: 100,
            mMuteInBackground: true,
            mMaximumZoomOut: 200,
            mGameLog: 1,
            mAudioDevice: [0; 128],
            mIcedMainMenu: false,
            mIcedSinglePlayer: false,
            mIcedSettings: false,
            mIcedRandomMap: false,
            mIcedCampaign: false,
            mIcedLoadSave: false,
            mIcedScenarioPicker: false,
            mIcedPauseMenu: false,
            mIcedChatLog: false,
            mIcedPostGame: false,
            mIcedCivBuilder: false,
            mIcedHud: false,
            mIcedSaveGame: false,
            mIcedGameTools: false,
            mIcedScenarioIntro: false,
            mIcedDiplomacy: false,
            mIcedScenarioEditor: false,
            mIcedCustomCampaign: false,
            mIcedCampaignScenario: false,
            mIcedCivChoice: false,
            mIcedChatInput: false,
            mIcedSplash: false,
            mRenderEngine: 1,
            mIcedEditorSubscreens: false,
            mIcedCampaignEditor: false,
            mIcedEditorTriggers: false,
            mIcedLanLobby: false,
            mIcedWonInternet: false,
            mIcedWonDialogs: false,
            mIcedWonStaging: false,
            mWindowWidth: 0,
            mWindowHeight: 0,
        }
    }
}

/// The C++ string members by id ([`Strings`]): the settings' `UWideString`s, then their `UString`s.
pub const EE_APP_SETTINGS_PLAYER_NAME: u32 = 0;
pub const EE_APP_SETTINGS_HOST_GAME_NAME: u32 = 1;
pub const EE_APP_SETTINGS_LAST_QUICK_SAVE: u32 = 2;
pub const EE_APP_SETTINGS_LAST_AUTO_SAVE: u32 = 3;
/// the last game options' map type (`mGameOptions.mMapType`)
pub const EE_APP_SETTINGS_MAP_TYPE: u32 = 4;
/// `UString`s (narrow)
pub const EE_APP_SETTINGS_LAST_GAME_FILE: u32 = 5;
pub const EE_APP_SETTINGS_LAST_SCENARIO_FILE: u32 = 6;
/// port: the AI id (`Data/ai/ais.json`) a scenario's or the scenario editor's computer player plays when the
/// scenario names none; empty: the classic
pub const EE_APP_SETTINGS_SCENARIO_AI: u32 = 7;

/// config.yaml (`PlatConfig*`): the block's path and the key; `None` / false for a missing value or a failed write.
pub trait Config {
    fn get_int(&mut self, block: &str, key: &str) -> Option<i32>;
    fn get_string(&mut self, block: &str, key: &str) -> Option<Vec<u8>>;
    fn set_int(&mut self, block: &str, key: &str, value: i32) -> bool;
    fn set_bool(&mut self, block: &str, key: &str, value: bool) -> bool;
    fn set_string(&mut self, block: &str, key: &str, value: &[u8]) -> bool;
}

/// The C++ string members of the settings and of their defaults (`defaults` true).
pub trait Strings {
    fn get(&mut self, id: u32) -> Vec<u8>;
    fn set(&mut self, id: u32, value: &[u8]);
    /// the member set to the defaults' (a missing or unreadable value)
    fn set_default(&mut self, id: u32);
}

/// A row's kind.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// a `long` or `unsigned long`
    Long,
    /// a `float`, stored as a whole percent
    Percent,
    /// a `bool`, stored true/false
    Bool,
    /// a `long` 0 or 1, stored true/false
    LongFlag,
    /// a C++ string member (wide or narrow: the same UTF-8 bytes)
    Str(u32),
    /// `mAudioDevice`
    Chars,
    /// a `long` index into the words, stored as the word (an unknown word reads as the default)
    Choice(&'static [&'static str]),
}

/// Legacy `render.engine` words accepted and ignored for backward config compatibility (always uses `wgpu`).
pub(crate) const RENDER_ENGINES: [&str; 2] = ["classic", "wgpu"];

/// Where a row's member lives: typed accessors on the settings/options records, or C++ (a string).
#[derive(Clone, Copy)]
enum Field {
    Long(
        fn(&EeAppSettingsFields, &EeAppOptionsFields) -> i32,
        fn(&mut EeAppSettingsFields, &mut EeAppOptionsFields, i32),
    ),
    Float(
        fn(&EeAppSettingsFields, &EeAppOptionsFields) -> f32,
        fn(&mut EeAppSettingsFields, &mut EeAppOptionsFields, f32),
    ),
    Bool(
        fn(&EeAppSettingsFields, &EeAppOptionsFields) -> bool,
        fn(&mut EeAppSettingsFields, &mut EeAppOptionsFields, bool),
    ),
    None,
}

#[derive(Clone, Copy)]
struct Row {
    block: &'static str,
    key: &'static str,
    kind: Kind,
    field: Field,
    minimum: i32,
    maximum: i32,
    clamp: bool,
}

const ANY_MINIMUM: i32 = i32::MIN;
const ANY_MAXIMUM: i32 = i32::MAX;

macro_rules! s_long {
    ($f:ident) => {
        Field::Long(|s, _| s.$f as i32, |s, _, v| s.$f = v as _)
    };
}
macro_rules! s_float {
    ($f:ident) => {
        Field::Float(|s, _| s.$f, |s, _, v| s.$f = v)
    };
}
macro_rules! s_bool {
    ($f:ident) => {
        Field::Bool(|s, _| s.$f, |s, _, v| s.$f = v)
    };
}
macro_rules! o_long {
    ($f:ident) => {
        Field::Long(|_, o| o.$f as i32, |_, o, v| o.$f = v as _)
    };
}
macro_rules! o_bool {
    ($f:ident) => {
        Field::Bool(|_, o| o.$f, |_, o, v| o.$f = v)
    };
}

const fn row(
    block: &'static str,
    key: &'static str,
    kind: Kind,
    field: Field,
    minimum: i32,
    maximum: i32,
    clamp: bool,
) -> Row {
    Row { block, key, kind, field, minimum, maximum, clamp }
}
const fn int(block: &'static str, key: &'static str, field: Field) -> Row {
    row(block, key, Kind::Long, field, ANY_MINIMUM, ANY_MAXIMUM, false)
}
const fn flag(block: &'static str, key: &'static str, field: Field) -> Row {
    row(block, key, Kind::Bool, field, 0, 0, false)
}
const fn text(block: &'static str, key: &'static str, id: u32) -> Row {
    row(block, key, Kind::Str(id), Field::None, 0, 0, false)
}

/// The last game options' rows (config.yaml's game_options block).
fn option_rows() -> Vec<Row> {
    vec![
        int("game_options.map", "size", o_long!(mMapSize)),
        text("game_options.map", "type", EE_APP_SETTINGS_MAP_TYPE),
        int("game_options", "starting_resources", o_long!(mResources)),
        int("game_options.epochs", "start", o_long!(mEpochStart)),
        int("game_options.epochs", "end", o_long!(mEpochEnd)),
        int("game_options", "unit_limit", o_long!(mUnitLimit)),
        int("game_options", "wonders_for_victory", o_long!(mWondersForVictory)),
        int("game_options", "variant", o_long!(mVariant)),
        int("game_options", "difficulty", o_long!(mDifficulty)),
        int("game_options", "speed", o_long!(mGameSpeed)),
        flag("game_options", "record_game", o_bool!(mRecordGames)),
        flag("game_options", "reveal_map", o_bool!(mRevealMap)),
        flag("game_options", "allow_custom_civs", o_bool!(mAllowCustomCivs)),
        flag("game_options", "lock_teams", o_bool!(mLockTeams)),
        flag("game_options", "lock_speed", o_bool!(mLockSpeed)),
        flag("game_options", "cheat_codes", o_bool!(mCheatCodes)),
        flag("game_options", "victory_allowed", o_bool!(mVictory)),
    ]
}

/// The settings' rows. Settings the port does not use any more are not stored: the rasterizer name (one renderer),
/// the bit depths (32), "Wait for VSync" (the frame rate limit decides it), the WON and Sierra.com accounts, the IME
/// candidate window and the values nothing reads (unit scale factor, animal herds, area effect overlays, button MIP
/// levels, auto waypoints, keyboard layout, load game name).
fn setting_rows() -> Vec<Row> {
    use Kind::*;
    vec![
        text("player", "name", EE_APP_SETTINGS_PLAYER_NAME),
        int("player", "computer_difficulty", s_long!(mComputerPlayerDifficultyLevel)),
        row("display", "screen", Long, s_long!(mScreenID), 0, ANY_MAXIMUM, false),
        row("display", "window_mode", Long, s_long!(mWindowMode), 0, 1, false), // 0 full screen, 1 windowed
        row("display.resolution", "width", Long, s_long!(mGameWindowWidth), 1, ANY_MAXIMUM, false),
        row("display.resolution", "height", Long, s_long!(mGameWindowHeight), 1, ANY_MAXIMUM, false),
        row("display", "window_width", Long, s_long!(mWindowWidth), 0, ANY_MAXIMUM, false), // 0 auto (80% of display)
        row("display", "window_height", Long, s_long!(mWindowHeight), 0, ANY_MAXIMUM, false), // 0 auto (80% of display)
        row("display", "ui_scale", Long, s_long!(mUIScale), 0, 300, false),                 // percent; 0 Auto
        row("display", "render_resolution", Long, s_long!(mRenderResolution), 50, 100, false),
        row("display", "frame_rate_limit", Long, s_long!(mFrameRateLimit), -1, 1000, false), // 0 v-sync, -1 none
        row("display", "brightness", Long, s_long!(mBrightness), 50, 200, false),
        row("graphics", "texture_resolution", Long, s_long!(mTextureResolution), 0, 4, false), // 0, 2, 3 or 4
        row("graphics", "texture_filtering", Long, s_long!(mTextureFiltering), 0, 2, false),
        flag("graphics", "trilinear_filter", s_bool!(mTrilinearFilter)),
        row("graphics.mip_levels_to_drop", "textures", Long, s_long!(mMIPLevelsToDrop), 0, 8, true),
        row("graphics.mip_levels_to_drop", "terrain", Long, s_long!(mTerrainMIPLevelsToDrop), 0, 8, true),
        row("graphics", "model_detail", Long, s_long!(mModelDetail), ANY_MINIMUM, 2, true),
        row("graphics", "effect_detail", Long, s_long!(mEffectDetail), ANY_MINIMUM, 2, true),
        flag("graphics", "unit_lighting", s_bool!(mUnitLighting)),
        flag("graphics", "animation_smoothing", s_bool!(mAnimationSmoothing)),
        flag("graphics", "shadows", s_bool!(mDisplayShadows)),
        flag("graphics", "clouds", s_bool!(mDisplayClouds)),
        flag("graphics", "battlefield_ambients", s_bool!(mDisplayBattlefieldAmbients)),
        flag("graphics", "show_blood", s_bool!(mShowBlood)),
        row("render", "engine", Choice(&RENDER_ENGINES), s_long!(mRenderEngine), 0, 1, false),
        row("audio", "device", Chars, Field::None, 0, 0, false), // empty: the system's default
        row("audio", "master_volume", Long, s_long!(mMasterVolume), 0, 100, false),
        row("audio", "sound_volume", Percent, s_float!(mSoundVolume), 0, 100, true),
        flag("audio.music", "enabled", s_bool!(mMusicEnabled)),
        row("audio.music", "volume", Percent, s_float!(mMusicVolume), 0, 100, true),
        flag("audio", "reverb", s_bool!(mReverbEnabled)),
        flag("audio", "ambient_sounds", s_bool!(mAmbientSounds)),
        row("audio", "max_sounds", Percent, s_float!(mMaxNumberOfSounds), 0, ANY_MAXIMUM, true),
        flag("audio", "mute_in_background", s_bool!(mMuteInBackground)),
        flag("ui_iced", "main_menu", s_bool!(mIcedMainMenu)),
        flag("ui_iced", "single_player", s_bool!(mIcedSinglePlayer)),
        flag("ui_iced", "settings", s_bool!(mIcedSettings)),
        flag("ui_iced", "random_map", s_bool!(mIcedRandomMap)),
        flag("ui_iced", "campaign", s_bool!(mIcedCampaign)),
        flag("ui_iced", "load_save", s_bool!(mIcedLoadSave)),
        flag("ui_iced", "scenario_picker", s_bool!(mIcedScenarioPicker)),
        flag("ui_iced", "pause_menu", s_bool!(mIcedPauseMenu)),
        flag("ui_iced", "chat_log", s_bool!(mIcedChatLog)),
        flag("ui_iced", "post_game", s_bool!(mIcedPostGame)),
        flag("ui_iced", "civ_builder", s_bool!(mIcedCivBuilder)),
        flag("ui_iced", "hud", s_bool!(mIcedHud)),
        flag("ui_iced", "save_game", s_bool!(mIcedSaveGame)),
        flag("ui_iced", "game_tools", s_bool!(mIcedGameTools)),
        flag("ui_iced", "scenario_intro", s_bool!(mIcedScenarioIntro)),
        flag("ui_iced", "diplomacy", s_bool!(mIcedDiplomacy)),
        flag("ui_iced", "scenario_editor", s_bool!(mIcedScenarioEditor)),
        flag("ui_iced", "custom_campaign", s_bool!(mIcedCustomCampaign)),
        flag("ui_iced", "campaign_scenario", s_bool!(mIcedCampaignScenario)),
        flag("ui_iced", "civ_choice", s_bool!(mIcedCivChoice)),
        flag("ui_iced", "chat_input", s_bool!(mIcedChatInput)),
        flag("ui_iced", "splash", s_bool!(mIcedSplash)),
        flag("ui_iced", "editor_subscreens", s_bool!(mIcedEditorSubscreens)),
        flag("ui_iced", "campaign_editor", s_bool!(mIcedCampaignEditor)),
        flag("ui_iced", "editor_triggers", s_bool!(mIcedEditorTriggers)),
        flag("ui_iced", "lan_lobby", s_bool!(mIcedLanLobby)),
        flag("ui_iced", "won_internet", s_bool!(mIcedWonInternet)),
        flag("ui_iced", "won_dialogs", s_bool!(mIcedWonDialogs)),
        flag("ui_iced", "won_staging", s_bool!(mIcedWonStaging)),
        row("input", "mouse_sensitivity", Percent, s_float!(mMouseSensitivity), 1, ANY_MAXIMUM, true),
        flag("input", "right_hand_mouse", s_bool!(mRightHandMouseOrientation)),
        row("input.scroll", "side_speed", Percent, s_float!(mSideScrollSpeed), 1, ANY_MAXIMUM, true),
        row("input.scroll", "grab_speed", Percent, s_float!(mGrabScrollSpeed), 1, ANY_MAXIMUM, true),
        row("camera", "maximum_zoom_out", Long, s_long!(mMaximumZoomOut), 100, 300, false),
        int("camera", "zoom_style", s_long!(mZoomStyle)),
        row("camera", "zoom_lock", Percent, s_float!(mZoomLock), ANY_MINIMUM, ANY_MAXIMUM, false),
        row("autosave", "interval_ms", Long, s_long!(mAutoSaveInMilliseconds), 0, ANY_MAXIMUM, false),
        row("autosave", "count", Long, s_long!(mNumberOfAutoSaves), 0, ANY_MAXIMUM, false),
        text("network", "host_game_name", EE_APP_SETTINGS_HOST_GAME_NAME),
        row("network", "adapter", Long, s_long!(mNetworkAdapter), 0, ANY_MAXIMUM, false),
        int("network.pt_rate", "min", s_long!(mMinPTsPerSecond)),
        int("network.pt_rate", "max", s_long!(mMaxPTsPerSecond)),
        int("network.pt_rate", "tuning_threshold", s_long!(mPTRateTuningThreshold)), // percent
        int("network.ct_send_interval", "max", s_long!(mMaxCTSendInterval)),
        int("network.ct_send_interval", "step_down", s_long!(mCTSendIntervalStepDown)),
        int("network.ct_send_interval", "step_up", s_long!(mCTSendIntervalStepUp)),
        flag("screenshots", "jpg", s_bool!(mTakeJPGScreenshots)),
        flag("screenshots", "end_game", s_bool!(mTakeEndGameScreenshots)),
        row("debug", "game_log", LongFlag, s_long!(mGameLog), 0, 0, false), // Logs/game-*.log (ee/EEGameLog.h)
        flag("debug", "oos_handling", s_bool!(mDebugOOSHandling)),
        text("ai", "scenario_engine", EE_APP_SETTINGS_SCENARIO_AI), // a scenario's AI id (ee/EECPEngine.h)
        text("recent", "game_file", EE_APP_SETTINGS_LAST_GAME_FILE),
        text("recent", "scenario_file", EE_APP_SETTINGS_LAST_SCENARIO_FILE),
        text("recent", "quick_save", EE_APP_SETTINGS_LAST_QUICK_SAVE),
        text("recent", "auto_save", EE_APP_SETTINGS_LAST_AUTO_SAVE),
        int("recent", "post_game_stats_page", s_long!(mLastOpenPostGameStatsPage)),
    ]
}

/// The records a row's member lives in (the settings' or their defaults').
#[derive(Clone, Copy)]
pub struct Records {
    pub settings: *mut EeAppSettingsFields,
    pub options: *mut EeAppOptionsFields,
}

impl Records {
    fn as_ref<'a>(self) -> (&'a EeAppSettingsFields, &'a EeAppOptionsFields) {
        // SAFETY: the records are live for the call (the callers' contract)
        unsafe { (&*self.settings, &*self.options) }
    }
    fn as_mut<'a>(self) -> (&'a mut EeAppSettingsFields, &'a mut EeAppOptionsFields) {
        // SAFETY: the records are live and uniquely writable for the call (the callers' contract)
        unsafe { (&mut *self.settings, &mut *self.options) }
    }
    fn long(self, f: Field) -> i32 {
        let (s, o) = self.as_ref();
        match f {
            Field::Long(get, _) => get(s, o),
            _ => unreachable!("long field expected"),
        }
    }
    fn set_long(self, f: Field, v: i32) {
        let (s, o) = self.as_mut();
        match f {
            Field::Long(_, set) => set(s, o, v),
            _ => unreachable!("long field expected"),
        }
    }
    fn float(self, f: Field) -> f32 {
        let (s, o) = self.as_ref();
        match f {
            Field::Float(get, _) => get(s, o),
            _ => unreachable!("float field expected"),
        }
    }
    fn set_float(self, f: Field, v: f32) {
        let (s, o) = self.as_mut();
        match f {
            Field::Float(_, set) => set(s, o, v),
            _ => unreachable!("float field expected"),
        }
    }
    fn flag(self, f: Field) -> bool {
        let (s, o) = self.as_ref();
        match f {
            Field::Bool(get, _) => get(s, o),
            _ => unreachable!("bool field expected"),
        }
    }
    fn set_flag(self, f: Field, v: bool) {
        let (s, o) = self.as_mut();
        match f {
            Field::Bool(_, set) => set(s, o, v),
            _ => unreachable!("bool field expected"),
        }
    }
    fn with_chars<R>(self, f: impl FnOnce(&mut [c_char; 128]) -> R) -> R {
        f(&mut self.as_mut().0.mAudioDevice)
    }
}

/// The C cast `(long)f`: truncation; the x86 conversion's "integer indefinite" (the type's minimum) out of range.
fn ftol(f: f32) -> i32 {
    let t = f.trunc();
    if t.is_nan() || t < i32::MIN as f32 || t >= -(i32::MIN as f32) {
        i32::MIN
    } else {
        t as i32
    }
}

/// `(int32_t)value`: UConfig's write of a `long` (64 bits on LP64).
#[allow(clippy::unnecessary_cast)]
fn to_i32(v: i32) -> i32 {
    v as i32
}

fn clamp(v: i32, r: &Row) -> i32 {
    if v < r.minimum {
        r.minimum
    } else if v > r.maximum {
        r.maximum
    } else {
        v
    }
}

/// The C string of `mAudioDevice` (up to its NUL).
fn chars_text(c: &[c_char; 128]) -> Vec<u8> {
    c.iter().take_while(|&&b| b != 0).map(|&b| b as u8).collect()
}

/// `snprintf(mAudioDevice, 128, "%s", text)`.
fn set_chars(c: &mut [c_char; 128], text: &[u8]) {
    let n = text.iter().position(|&b| b == 0).unwrap_or(text.len()).min(127);
    for (d, &s) in c.iter_mut().zip(text[..n].iter()) {
        *d = s as c_char;
    }
    c[n] = 0;
}

/// `EEWriteSetting`: one row's member written; whether it was.
fn write_row(cfg: &mut dyn Config, strings: &mut dyn Strings, rec: Records, r: &Row) -> bool {
    match r.kind {
        Kind::Long => cfg.set_int(r.block, r.key, to_i32(rec.long(r.field))),
        Kind::Percent => {
            let mut v = ftol(rec.float(r.field) * 100.0f32);
            if r.clamp {
                v = clamp(v, r);
            }
            cfg.set_int(r.block, r.key, to_i32(v))
        }
        Kind::Bool => cfg.set_bool(r.block, r.key, rec.flag(r.field)),
        Kind::LongFlag => cfg.set_bool(r.block, r.key, rec.long(r.field) != 0),
        Kind::Str(id) => {
            let v = strings.get(id);
            cfg.set_string(r.block, r.key, &v)
        }
        Kind::Chars => {
            let v = rec.with_chars(|c| chars_text(c));
            cfg.set_string(r.block, r.key, &v)
        }
        Kind::Choice(words) => {
            let word = usize::try_from(rec.long(r.field)).ok().and_then(|i| words.get(i)).unwrap_or(&words[0]);
            cfg.set_string(r.block, r.key, word.as_bytes())
        }
    }
}

/// `EEReadSetting`: one row read into its member; a missing value (or one out of range) is the default's, written
/// to the file.
fn read_row(cfg: &mut dyn Config, strings: &mut dyn Strings, rec: Records, defaults: Records, r: &Row) {
    let read = match r.kind {
        Kind::Long | Kind::Percent => {
            let mut read = false;
            if let Some(v) = cfg.get_int(r.block, r.key) {
                let mut v = v;
                if r.clamp {
                    v = clamp(v, r);
                }
                if v >= r.minimum && v <= r.maximum {
                    read = true;
                    if r.kind == Kind::Long {
                        rec.set_long(r.field, v);
                    } else {
                        rec.set_float(r.field, v as f32 * 0.01f32);
                    }
                }
            }
            if !read {
                if r.kind == Kind::Long {
                    rec.set_long(r.field, defaults.long(r.field));
                } else {
                    rec.set_float(r.field, defaults.float(r.field));
                }
            }
            read
        }
        Kind::Bool | Kind::LongFlag => {
            let v = cfg.get_int(r.block, r.key).map(|v| v != 0);
            if r.kind == Kind::Bool {
                rec.set_flag(r.field, v.unwrap_or_else(|| defaults.flag(r.field)));
            } else {
                rec.set_long(
                    r.field,
                    match v {
                        Some(f) => i32::from(f),
                        None => i32::from(defaults.long(r.field) != 0),
                    },
                );
            }
            v.is_some()
        }
        Kind::Str(id) => match cfg.get_string(r.block, r.key) {
            Some(v) => {
                strings.set(id, &v);
                true
            }
            None => {
                strings.set_default(id);
                false
            }
        },
        Kind::Chars => {
            let v = cfg.get_string(r.block, r.key);
            let text = match &v {
                Some(t) => t.clone(),
                None => defaults.with_chars(|c| chars_text(c)),
            };
            rec.with_chars(|c| set_chars(c, &text));
            v.is_some()
        }
        Kind::Choice(words) => {
            let text = cfg.get_string(r.block, r.key).map(|v| String::from_utf8_lossy(&v).trim().to_owned());
            let index = text.and_then(|t| words.iter().position(|w| w.eq_ignore_ascii_case(&t)));
            rec.set_long(r.field, index.map_or_else(|| defaults.long(r.field), |i| i as i32));
            index.is_some()
        }
    };
    if !read {
        write_row(cfg, strings, rec, r);
    }
}

fn rows(game_options: bool) -> Vec<Row> {
    if game_options {
        option_rows()
    } else {
        setting_rows()
    }
}

/// `EEReadSettings`: every row of the settings (or, `game_options`, of the last game options) read.
pub fn read(cfg: &mut dyn Config, strings: &mut dyn Strings, rec: Records, defaults: Records, game_options: bool) {
    for r in rows(game_options) {
        read_row(cfg, strings, rec, defaults, &r);
    }
}

/// `EEWriteSettings`: every row written; the first failure (`kErrorNotFound`), else 0.
pub fn write(cfg: &mut dyn Config, strings: &mut dyn Strings, rec: Records, game_options: bool) -> i32 {
    let mut result = 0;
    for r in rows(game_options) {
        let ok = write_row(cfg, strings, rec, &r);
        if result == 0 && !ok {
            result = EE_APP_SETTINGS_ERROR_NOT_FOUND;
        }
    }
    result
}

/// `kErrorNotFound`: UConfig's failed read or write.
pub const EE_APP_SETTINGS_ERROR_NOT_FOUND: i32 = 3;

/// The last game options' defaults (`EEDefaultSettings`, the original's literals; the map type "Continental" is the
/// C++'s).
pub fn last_options_default(o: &mut EeAppOptionsFields, epochs: i32) {
    o.mMapSize = 1;
    o.mResources = 0;
    o.mEpochStart = 0;
    o.mEpochEnd = epochs.wrapping_sub(1);
    o.mUnitLimit = 500;
    o.mWondersForVictory = 3;
    o.mVariant = 2;
    o.mDifficulty = 1;
    o.mGameSpeed = 1;
    o.mRecordGames = false;
    o.mRevealMap = false;
    o.mAllowCustomCivs = true;
    o.mLockTeams = false;
    o.mLockSpeed = false;
    o.mCheatCodes = true;
    o.mVictory = true;
}

/// `Load`'s rest after the rows: a texture resolution other than 0, 2, 3 or 4 is the default's (written back:
/// returns true), no blood when `korean`, the settings that are not stored (the defaults' or fixed), and the port's
/// switches (full screen is window mode 0, v-sync is frame rate limit 0).
pub fn after_load(s: &mut EeAppSettingsFields, d: &EeAppSettingsFields, korean: bool) -> bool {
    let mut rewrite = false;
    if !matches!(s.mTextureResolution, 0 | 2 | 3 | 4) {
        s.mTextureResolution = d.mTextureResolution;
        rewrite = true;
    }
    if korean {
        s.mShowBlood = false;
    }
    s.mGameBitDepth = 32;
    s.mTextureBitDepth = 32;
    s.mUseCandidateWindow = d.mUseCandidateWindow;
    s.mStartingKeyboardLayout = d.mStartingKeyboardLayout;
    s.mButtonMIPLevelsToDrop = d.mButtonMIPLevelsToDrop;
    s.mUnitScaleFactor = d.mUnitScaleFactor;
    s.mEnableAnimalHerds = d.mEnableAnimalHerds;
    s.mUseAreaEffectOverlays = d.mUseAreaEffectOverlays;
    s.mScreenMode = d.mScreenMode;
    s.mL5BC = d.mL5BC;
    s.mL5B8 = 0;
    s.mShowAutoWaypoints = false;
    s.mB5C0 = true;
    s.mL53C = 15020;
    s.mL540 = 0;
    s.mB5C5 = true;
    s.mB5C2 = true;
    s.mB5CA = true;
    s.mB5CB = true;
    s.mB5CC = true;
    s.mDisplayWeatherEffects = false;
    s.mZoomEnabled = true;
    s.mL54C = 0;
    s.mL550 = 0;
    s.mL554 = 0;
    s.mL558 = 0;
    s.mL55C = 0;
    s.mL560 = 0;
    s.mB5C4 = false;
    s.mB5C6 = false;
    s.mAntiAliasing = false;
    // full screen is window mode 0 (TEST ONLY: never in the test profile's build, the `test_profile` feature)
    s.mFullScreen = !cfg!(feature = "test_profile") && s.mWindowMode == 0;
    s.mWaitForVSync = s.mFrameRateLimit == 0;
    rewrite
}

/// Explicit windowed client size (`display.window_width` / `display.window_height` > 0 when not full screen).
/// Returns `None` in full screen or when either dimension is 0 (auto: 80% of the display).
pub fn pinned_window_size(s: &EeAppSettingsFields) -> Option<(u32, u32)> {
    if !s.mFullScreen && s.mWindowWidth > 0 && s.mWindowHeight > 0 {
        Some((s.mWindowWidth as u32, s.mWindowHeight as u32))
    } else {
        None
    }
}
