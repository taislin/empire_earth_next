//! Scenario Editor **Triggers, Conditions, Effects & Actions** Sub-Dialogs (`EESETriggerScreen`, `EESETSTrigger`,
//! `EESETSCondition`, `EESETSEffect`, `EESETSObject`, `EESETSArea`) in iced (`docs/progress/iced-migration-plan.md`,
//! Phase 2.5).
//!
//! - Top bar with the five trigger sub-screen tabs (`Trigger`, `Condition`, `Effect`, `Object`, `Area`), debug-ID
//!   toggle, `Back` to main editor, and `Hide UI`.
//! - Docked bottom workbench (`y = 44%..100%` of the 1024 x 768 design, matching `EESETriggerScreen`'s lower panel)
//!   leaving the upper 3D viewport (`y = 4.4%..44%`) completely transparent in [`EditorTriggersScreen::hit_rects`] so
//!   map unit selection (`EESETSObject`) and area rectangle dragging (`EESETSArea`) pass straight through to the 3D
//!   canvas.
//! - Reuses `ee_iced` editor widgets ([`TreeView`], [`PropertyGrid`], [`PaletteList`]) and chrome ([`SkinnedPanel`],
//!   [`FlatButton`], [`ProbeWrap`]).
//! - Pure safe Rust: reads through [`EditorTriggersHost`] and dispatches through
//!   `screens::scenario_editor_ffi` / safe toolkit control ops (never `with_world_mut`).

use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, PaletteList, ProbeWrap,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, Space, Stack};

use super::editor_subscreens::{self, slider::EditorSliderInput};
use super::hud::{is_point_in_rects, MinimapSnapshot};
use super::scenario_editor::{self, EditorChromeAssets, ToolbarAction, CTL_TAB_BASE, RECT_BOTTOM_PANEL};
use super::theme::{self, DESIGN};
use crate::screens::editor_ids::{
    EE_SCREENS_SE_ENTITY_GROUP_AREA, EE_SCREENS_SE_ENTITY_GROUP_CONDITION, EE_SCREENS_SE_ENTITY_GROUP_EFFECT,
    EE_SCREENS_SE_ENTITY_GROUP_OBJECT, EE_SCREENS_SE_ENTITY_GROUP_TRIGGER, EE_SCREENS_SE_TRIGGER_SCREEN_AREA,
    EE_SCREENS_SE_TRIGGER_SCREEN_CONDITION, EE_SCREENS_SE_TRIGGER_SCREEN_EFFECT, EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT,
    EE_SCREENS_SE_TRIGGER_SCREEN_TRIGGER, EE_SCREENS_SE_TRIGGER_TAB_AREA, EE_SCREENS_SE_TRIGGER_TAB_CONDITION,
    EE_SCREENS_SE_TRIGGER_TAB_EFFECT, EE_SCREENS_SE_TRIGGER_TAB_OBJECT, EE_SCREENS_SE_TRIGGER_TAB_TRIGGER,
};
use crate::screens::editor_trigger::{
    EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR, EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR,
    EE_SCREENS_SETR_REMOVE_FIRST_CONDITION, EE_SCREENS_SETR_REMOVE_FIRST_EFFECT,
    EE_SCREENS_SETR_REMOVE_SECOND_CONDITION, EE_SCREENS_SETR_REMOVE_SECOND_EFFECT,
    EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR, EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR,
};
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_AREA_CHECK, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA,
    EE_SCREENS_SE_CHANGE_CONDITION_TYPE, EE_SCREENS_SE_CHANGE_EFFECT_ACTION, EE_SCREENS_SE_CHANGE_EFFECT_TYPE,
    EE_SCREENS_SE_CLEAR_ADD_LINE, EE_SCREENS_SE_CONDITION_PLAYER_RESOURCE, EE_SCREENS_SE_DEC_PRIORITY,
    EE_SCREENS_SE_DELETE_ENTRY, EE_SCREENS_SE_DUPLICATE_ENTRY, EE_SCREENS_SE_INC_PRIORITY, EE_SCREENS_SE_NEW_ENTRY,
    EE_SCREENS_SE_OBJECT_CHECK, EE_SCREENS_SE_OBJECT_DETAIL, EE_SCREENS_SE_OBJECT_UNIT_SELECT, EE_SCREENS_SE_PLACE,
    EE_SCREENS_SE_SELECT_ENTRY, EE_SCREENS_SE_SELECT_NAME, EE_SCREENS_SE_SHOW_DEBUG_IDS, EE_SCREENS_SE_SHOW_TAB,
    EE_SCREENS_SE_TRIGGER_CHANGE_INDEX, EE_SCREENS_SE_TRIGGER_CONDITION_TIMER, EE_SCREENS_SE_TRIGGER_OPERATOR,
    EE_SCREENS_SE_TRIGGER_REMOVE,
};

// Toolkit control IDs on `EESETriggerScreen` and its five sub-screens (`editor_tscreen.rs`, `editor_trigger.rs`,
// `editor_subscreens.rs`, `editor_conditions.rs`, `editor_object.rs`, `editor_area.rs`).
pub const CTL_HIDE_UI_CHECKBOX: u32 =
    crate::screens::editor_ids::EE_SCREENS_SE_SCENARIO_EDITOR_HIDE_UI_CHECK_BOX as u32;
pub const CTL_TAB_TRIGGER: u32 = EE_SCREENS_SE_TRIGGER_TAB_TRIGGER as u32;
pub const CTL_TAB_CONDITION: u32 = EE_SCREENS_SE_TRIGGER_TAB_CONDITION as u32;
pub const CTL_TAB_EFFECT: u32 = EE_SCREENS_SE_TRIGGER_TAB_EFFECT as u32;
pub const CTL_TAB_OBJECT: u32 = EE_SCREENS_SE_TRIGGER_TAB_OBJECT as u32;
pub const CTL_TAB_AREA: u32 = EE_SCREENS_SE_TRIGGER_TAB_AREA as u32;
pub const CTL_NEW_BUTTON: u32 = 0x7d5;
pub const CTL_DUPLICATE_BUTTON: u32 = 0x7d6;
pub const CTL_DELETE_BUTTON: u32 = 0x7d7;
pub const CTL_ENTRY_LIST: u32 = 0x7da;
pub const CTL_NAME_EDIT: u32 = 0x7db;
pub const CTL_NAME_LABEL: u32 = 0x7dc;
pub const CTL_ALPHA_SORT: u32 = 0x7dd;
pub const CTL_SHOW_DEBUG_IDS: u32 = 0x7de;
pub const CTL_TEXT_LABEL: u32 = 0x962;
pub const CTL_TEXT_EDIT: u32 = 0x963;
pub const CTL_LOAD_TEXT: u32 = 9;

// Trigger sub-screen controls (`editor_trigger.rs`, group 9)
pub const CTL_TRIGGER_IF_LABEL: u32 = 0x9c4;
pub const CTL_TRIGGER_THEN_LABEL: u32 = 0x9c5;
pub const CTL_TRIGGER_STATEMENT_LABEL: u32 = 0x9c6;
pub const CTL_TRIGGER_NOT_LABEL: u32 = 0x9c9;
pub const CTL_TRIGGER_COND_NOT: [u32; 2] = [0x9cc, 0x9cd];
pub const CTL_TRIGGER_COND_COMBO: [u32; 2] = [0x9ce, 0x9cf];
pub const CTL_TRIGGER_COND_OP: [u32; 2] =
    [EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR, EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR];
pub const CTL_TRIGGER_EFF_DELAY: [u32; 2] = [0x9d2, 0x9d3];
pub const CTL_TRIGGER_EFF_COMBO: [u32; 2] = [0x9d4, 0x9d5];
pub const CTL_TRIGGER_EFF_OP: [u32; 2] =
    [EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR, EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR];
pub const CTL_TRIGGER_IS_ON: u32 = 0x9e0;
pub const CTL_TRIGGER_TIMER: u32 = 0x9e1;
pub const CTL_TRIGGER_DURATION: u32 = 0x9e2;
pub const CTL_TRIGGER_LOOPING: u32 = 0x9e3;
pub const CTL_TRIGGER_CINEMATIC: u32 = 0x9e8;
pub const CTL_TRIGGER_COND_PREV: u32 = 0x9dc;
pub const CTL_TRIGGER_COND_NEXT: u32 = 0x9dd;
pub const CTL_TRIGGER_EFF_PREV: u32 = 0x9de;
pub const CTL_TRIGGER_EFF_NEXT: u32 = 0x9df;

// Condition & Effect type combo boxes and parameter controls (`editor_subscreens.rs`, `editor_controls.rs`, groups 12 & 13)
pub const CTL_CONDITION_TITLE_LABEL: u32 = 0x8fc;
pub const CTL_CONDITION_TYPE_COMBO: u32 = 0x8fd;
pub const CTL_CONDITION_HOUR_LABEL: u32 = 0x909;
pub const CTL_CONDITION_NUM_EDIT: u32 = 0x910;
pub const CTL_CONDITION_NUM_EDIT_1: u32 = 0x911;
pub const CTL_CONDITION_CHAT_EDIT: u32 = 0x915;
pub const CTL_CONDITION_USE_AMOUNT: u32 = 0x91a;
pub const CTL_CONDITION_USE_ATTR: u32 = 0x91b;
pub const CTL_CONDITION_CHECK_0: u32 = 0x924;
pub const CTL_CONDITION_CHECK_1: u32 = 0x925;
pub const CTL_CONDITION_CHECK_2: u32 = 0x926;
pub const CTL_CONDITION_PLAYER_COMBO: u32 = 0x92e;
pub const CTL_CONDITION_PLAYER2_COMBO: u32 = 0x92f;
pub const CTL_CONDITION_COMBO_0: u32 = 0x933;
pub const CTL_CONDITION_COMBO_1: u32 = 0x934;
pub const CTL_CONDITION_SCEN_COMBO: u32 = 0x936;
pub const CTL_CONDITION_HOUR_SLIDER: u32 = 0x942;
pub const CTL_EFFECT_TITLE_LABEL: u32 = 0x960;
pub const CTL_EFFECT_TYPE_COMBO: u32 = 0x961;
pub const CTL_EFFECT_NUM_EDIT: u32 = 0x979;
pub const CTL_EFFECT_TEXT_EDIT: u32 = 0x983;
pub const CTL_EFFECT_AREA_RADIO: u32 = 0x988;
pub const CTL_EFFECT_OBJECT_RADIO: u32 = 0x989;
pub const CTL_EFFECT_PLAYER_COMBO: u32 = 0x992;
pub const CTL_EFFECT_ACTION_COMBO: u32 = 0x997;
pub const CTL_EFFECT_COMBO_1: u32 = 0x998;
pub const CTL_EFFECT_SCEN_COMBO: u32 = 0x99d;
pub const CTL_EFFECT_CHECK_0: u32 = 0x9b5;

// Object & Area controls (`editor_object.rs` & `editor_area.rs`, groups 10 & 11)
pub const CTL_OBJECT_UNITS_RADIO: u32 = 0x834;
pub const CTL_OBJECT_SPEC_RADIO: u32 = 0x835;
pub const CTL_OBJECT_UNIT_LIST: u32 = 0x836;
pub const CTL_OBJECT_MIN_EDIT: u32 = 0x837;
pub const CTL_OBJECT_OWNER_COMBO: u32 = 0x841;
pub const CTL_OBJECT_AREA_CHECK: u32 = 0x846;
pub const CTL_OBJECT_ATTR_CHECK: u32 = 0x84a;
pub const CTL_AREA_MODE_COMBO: u32 = 0x898;
pub const CTL_AREA_CENTER_BUTTON: u32 = 0x89a;
pub const CTL_AREA_NO_SELECTION_LABEL: u32 = 0x89b;

// String table IDs (`ee/EEStringIDs.h` via `editor_effects_ids.rs`, `editor_tscreen.rs`, `editor_trigger.rs`).
const IDS_HIDE_UI: u32 = 8538;
/// `IDS_MENU_ALL` ("All"): the effect palette's chip that clears its category.
const IDS_ALL: u32 = ee_base::string_ids::IDS_MENU_ALL;
/// The editor's `<NONE>` (`IDS_SE_MAP_NONE`): the effect palette when no action matches.
const IDS_NONE: u32 = ee_base::string_ids::IDS_SE_MAP_NONE;
/// `IDS_FILTER_PLACEHOLDER` ("Filter..."): the effect palette's search box.
const IDS_FILTER: u32 = 33176;
const IDS_TRIGGER_CONDITION_TYPE_FIRST: u32 = 29300;
const IDS_TRIGGER_EFFECT_TYPE_FIRST: u32 = 29321;
const IDS_TAB_TRIGGER: u32 = 30299;
const IDS_TAB_CONDITION: u32 = 30300;
const IDS_TAB_EFFECT: u32 = 30301;
const IDS_TAB_OBJECT: u32 = 30302;
const IDS_TAB_AREA: u32 = 30303;
const IDS_NEW: u32 = 30304;
const IDS_DUPLICATE: u32 = 30305;
const IDS_DELETE: u32 = 30306;
const IDS_NAME: u32 = 30307;
const IDS_SELECT_ON_MAP: u32 = 30308;
const IDS_OBJECT_SPEC: u32 = 30309;
const IDS_OWNER: u32 = 30310;
const IDS_MIN: u32 = 30313;
const IDS_MAX: u32 = 30314;
const IDS_OBJECT_DETAILS: u32 = 30321;
const IDS_SELECT_AREA_TYPE: u32 = 30323;
const IDS_CENTER_CAMERA: u32 = 30325;
const IDS_NO_AREA_SELECTED: u32 = 30326;
const IDS_TARGET_TRIGGER: u32 = 30328;
const IDS_IS_ON: u32 = 30329;
const IDS_HAS_FIRED: u32 = 30330;
const IDS_ATTRIBUTE: u32 = 30332;
const IDS_AMOUNT: u32 = 30335;
const IDS_USE_AMOUNT: u32 = 30337;
const IDS_TYPE_OF_CONDITION: u32 = 30338;
const IDS_TECHNOLOGY: u32 = 30341;
const IDS_TOWARDS: u32 = 30343;
const IDS_DIFFICULTY_LEVEL_AT: u32 = 30346;
const IDS_ELAPSED_TIME_IS: u32 = 30347;
const IDS_TYPE_OF_EFFECT: u32 = 30352;
const IDS_USE_PERCENT: u32 = 30361;
const IDS_DIPLOMACY: u32 = 30365;
const IDS_MESSAGE: u32 = 30368;
const IDS_DURATION_SECS: u32 = 30369;
const IDS_CLEAR: u32 = 30371;
const IDS_DESCRIPTION: u32 = 30376;
const IDS_SECONDS: u32 = 30379;
const IDS_USE_AREA: u32 = 30382;
const IDS_STATE: u32 = 30384;
const IDS_IF: u32 = 30386;
const IDS_THEN: u32 = 30387;
const IDS_NOT: u32 = 30388;
const IDS_AND: u32 = 30390;
const IDS_OR: u32 = 30391;
const IDS_TRIGGER_STATEMENT: u32 = 30392;
const IDS_TRIGGER_IS_ON: u32 = 30393;
const IDS_CONDITIONS_TRUE_FOR: u32 = 30394;
const IDS_LOOPING: u32 = 30395;
const IDS_TRIGGER_EDITOR_END: u32 = 30397;
const IDS_DEL: u32 = 30398;
const IDS_HOUR_AT_LEAST: u32 = 30399;
const IDS_GAME_CHAT: u32 = 30406;
const IDS_AI_TOGGLE: u32 = 30460;
const IDS_SELECT_RECT_AREA: u32 = 30700;
const IDS_SELECT_TOWN_TILE: u32 = 30702;
const IDS_WEATHER: u32 = 31231;
const IDS_GAME_SPEED: u32 = 31700;
const IDS_INCLUDE_IN_CINEMATIC: u32 = 31701;
const IDS_SE_PLAYER: u32 = 20523;
const IDS_SET_INT_VALUE_1: u32 = 20569;

// Fractional layout rectangles (1024 x 768 design).
// Leaves `y = 0..447` completely transparent so the user can see the 3D map, click units, and drag areas.
pub const RECT_UPPER_PANEL: [f32; 4] = [0.0, 447.0 / 768.0, 1.0, 606.0 / 768.0];
pub const RECT_WORKBENCH: [f32; 4] = [0.0, 447.0 / 768.0, 1.0, 1.0];
pub const RECT_HIDE_UI_CHECKBOX: [f32; 4] = scenario_editor::RECT_HIDE_UI_CHECKBOX;

/// The five trigger-editor sub-screens (`EESETriggerScreenKind`, `editor_ids.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSubScreen {
    Triggers,
    Conditions,
    Effects,
    Objects,
    Areas,
}

impl TriggerSubScreen {
    pub const ALL: [TriggerSubScreen; 5] = [
        TriggerSubScreen::Triggers,
        TriggerSubScreen::Conditions,
        TriggerSubScreen::Effects,
        TriggerSubScreen::Objects,
        TriggerSubScreen::Areas,
    ];

    pub const fn probe_key(self) -> &'static str {
        match self {
            TriggerSubScreen::Triggers => "et_tab_triggers",
            TriggerSubScreen::Conditions => "et_tab_conditions",
            TriggerSubScreen::Effects => "et_tab_effects",
            TriggerSubScreen::Objects => "et_tab_objects",
            TriggerSubScreen::Areas => "et_tab_areas",
        }
    }

    /// Toolkit radio button control ID (`kSETriggerTab*`, `0x7d0..=0x7d4`).
    pub const fn tab_control_id(self) -> u32 {
        match self {
            TriggerSubScreen::Triggers => CTL_TAB_TRIGGER,
            TriggerSubScreen::Conditions => CTL_TAB_CONDITION,
            TriggerSubScreen::Effects => CTL_TAB_EFFECT,
            TriggerSubScreen::Objects => CTL_TAB_OBJECT,
            TriggerSubScreen::Areas => CTL_TAB_AREA,
        }
    }

    /// `EESETriggerScreenKind` index (`0..=4`).
    pub const fn screen_index(self) -> i32 {
        match self {
            TriggerSubScreen::Triggers => EE_SCREENS_SE_TRIGGER_SCREEN_TRIGGER,
            TriggerSubScreen::Conditions => EE_SCREENS_SE_TRIGGER_SCREEN_CONDITION,
            TriggerSubScreen::Effects => EE_SCREENS_SE_TRIGGER_SCREEN_EFFECT,
            TriggerSubScreen::Objects => EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT,
            TriggerSubScreen::Areas => EE_SCREENS_SE_TRIGGER_SCREEN_AREA,
        }
    }

    pub const fn string_id(self) -> u32 {
        match self {
            TriggerSubScreen::Triggers => IDS_TAB_TRIGGER,
            TriggerSubScreen::Conditions => IDS_TAB_CONDITION,
            TriggerSubScreen::Effects => IDS_TAB_EFFECT,
            TriggerSubScreen::Objects => IDS_TAB_OBJECT,
            TriggerSubScreen::Areas => IDS_TAB_AREA,
        }
    }

    pub const fn from_screen_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(TriggerSubScreen::Triggers),
            1 => Some(TriggerSubScreen::Conditions),
            2 => Some(TriggerSubScreen::Effects),
            3 => Some(TriggerSubScreen::Objects),
            4 => Some(TriggerSubScreen::Areas),
            _ => None,
        }
    }

    /// `EESEEntityGroup` control group (`9, 12, 13, 10, 11`).
    pub const fn entity_group(self) -> i32 {
        match self {
            TriggerSubScreen::Triggers => EE_SCREENS_SE_ENTITY_GROUP_TRIGGER,
            TriggerSubScreen::Conditions => EE_SCREENS_SE_ENTITY_GROUP_CONDITION,
            TriggerSubScreen::Effects => EE_SCREENS_SE_ENTITY_GROUP_EFFECT,
            TriggerSubScreen::Objects => EE_SCREENS_SE_ENTITY_GROUP_OBJECT,
            TriggerSubScreen::Areas => EE_SCREENS_SE_ENTITY_GROUP_AREA,
        }
    }
}

/// Logical operator joining trigger conditions or effects (`kSMTriggerOperator*`, `editor_trigger.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicalOp {
    End,
    And,
    Or,
}

impl LogicalOp {
    pub const ALL: [LogicalOp; 3] = [LogicalOp::End, LogicalOp::And, LogicalOp::Or];

    pub const fn index(self) -> usize {
        match self {
            LogicalOp::End => 0,
            LogicalOp::And => 1,
            LogicalOp::Or => 2,
        }
    }

    pub const fn string_id(self) -> u32 {
        match self {
            LogicalOp::End => IDS_TRIGGER_EDITOR_END,
            LogicalOp::And => IDS_AND,
            LogicalOp::Or => IDS_OR,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            LogicalOp::End => LogicalOp::And,
            LogicalOp::And => LogicalOp::Or,
            LogicalOp::Or => LogicalOp::End,
        }
    }
}

/// One condition clause in a trigger's IF statement (`EESETSTrigger::conditions`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerConditionClause {
    pub negated: bool,
    pub condition_name: String,
    pub operator: LogicalOp,
}

/// One effect clause in a trigger's THEN statement (`EESETSTrigger::effects`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerEffectClause {
    pub delay_secs: u32,
    pub effect_name: String,
    pub operator: LogicalOp,
}

/// Condition types from `editor_conditions.rs` (`kSMCondition*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionType {
    AlwaysTrue,
    Object,
    PlayerAttribute,
    PlayerTechnology,
    TriggerAttribute,
    PlayerDiplomacy,
    GameAttribute,
    ChatMessage,
}

impl ConditionType {
    /// The six condition types populated in `CTL_CONDITION_TYPE_COMBO` (`IDS_TRIGGER_CONDITION_TYPE_FIRST..+6`).
    pub const COMBO_TYPES: [ConditionType; 6] = [
        ConditionType::PlayerAttribute,
        ConditionType::PlayerTechnology,
        ConditionType::TriggerAttribute,
        ConditionType::PlayerDiplomacy,
        ConditionType::GameAttribute,
        ConditionType::ChatMessage,
    ];

    pub const fn probe_key(self) -> &'static str {
        match self {
            ConditionType::AlwaysTrue => "et_cond_always_true",
            ConditionType::Object => "et_cond_object",
            ConditionType::PlayerAttribute => "et_cond_player_attr",
            ConditionType::PlayerTechnology => "et_cond_player_tech",
            ConditionType::TriggerAttribute => "et_cond_trigger_attr",
            ConditionType::PlayerDiplomacy => "et_cond_diplomacy",
            ConditionType::GameAttribute => "et_cond_game_attr",
            ConditionType::ChatMessage => "et_cond_chat",
        }
    }

    pub const fn combo_index(self) -> u32 {
        match self {
            ConditionType::AlwaysTrue => 0,
            ConditionType::Object => 0,
            ConditionType::PlayerAttribute => 0,
            ConditionType::PlayerTechnology => 1,
            ConditionType::TriggerAttribute => 2,
            ConditionType::PlayerDiplomacy => 3,
            ConditionType::GameAttribute => 4,
            ConditionType::ChatMessage => 5,
        }
    }

    pub const fn from_combo_index(idx: usize) -> Self {
        match idx {
            1 => ConditionType::PlayerTechnology,
            2 => ConditionType::TriggerAttribute,
            3 => ConditionType::PlayerDiplomacy,
            4 => ConditionType::GameAttribute,
            5 => ConditionType::ChatMessage,
            _ => ConditionType::PlayerAttribute,
        }
    }
}

/// Effect types from `editor_subscreens.rs` / `editor_effects.rs` (`EESETSEffect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectType {
    Object,
    Player,
    Media,
    Game,
    Ai,
    Trigger,
}

impl EffectType {
    /// Order matches `CTL_EFFECT_TYPE_COMBO` (`IDS_TRIGGER_EFFECT_TYPE_FIRST..+6`: Object, Player, Trigger, Media, Game, AI).
    pub const ALL: [EffectType; 6] = [
        EffectType::Object,
        EffectType::Player,
        EffectType::Trigger,
        EffectType::Media,
        EffectType::Game,
        EffectType::Ai,
    ];

    pub const fn probe_key(self) -> &'static str {
        match self {
            EffectType::Object => "et_eff_type_object",
            EffectType::Player => "et_eff_type_player",
            EffectType::Trigger => "et_eff_type_trigger",
            EffectType::Media => "et_eff_type_media",
            EffectType::Game => "et_eff_type_game",
            EffectType::Ai => "et_eff_type_ai",
        }
    }

    pub const fn combo_index(self) -> u32 {
        match self {
            EffectType::Object => 0,
            EffectType::Player => 1,
            EffectType::Trigger => 2,
            EffectType::Media => 3,
            EffectType::Game => 4,
            EffectType::Ai => 5,
        }
    }

    pub const fn from_combo_index(idx: usize) -> Self {
        match idx {
            0 => EffectType::Object,
            1 => EffectType::Player,
            2 => EffectType::Trigger,
            3 => EffectType::Media,
            4 => EffectType::Game,
            5 => EffectType::Ai,
            _ => EffectType::Object,
        }
    }
}

/// Entry list toolbar buttons shared by `EESETriggerScreen` (`editor_tscreen.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryToolbarOp {
    New,
    Duplicate,
    Delete,
    AlphaSort,
    PriorityUp,
    PriorityDown,
    ShowDebugIds,
}

impl EntryToolbarOp {
    pub const ALL: [EntryToolbarOp; 7] = [
        EntryToolbarOp::New,
        EntryToolbarOp::Duplicate,
        EntryToolbarOp::Delete,
        EntryToolbarOp::AlphaSort,
        EntryToolbarOp::PriorityUp,
        EntryToolbarOp::PriorityDown,
        EntryToolbarOp::ShowDebugIds,
    ];

    pub const fn probe_key(self) -> &'static str {
        match self {
            EntryToolbarOp::New => "et_btn_new",
            EntryToolbarOp::Duplicate => "et_btn_duplicate",
            EntryToolbarOp::Delete => "et_btn_delete",
            EntryToolbarOp::AlphaSort => "et_btn_sort",
            EntryToolbarOp::PriorityUp => "et_btn_up",
            EntryToolbarOp::PriorityDown => "et_btn_down",
            EntryToolbarOp::ShowDebugIds => "et_btn_debug_ids",
        }
    }

    pub const fn screen_event(self) -> u32 {
        match self {
            EntryToolbarOp::New => EE_SCREENS_SE_NEW_ENTRY,
            EntryToolbarOp::Duplicate => EE_SCREENS_SE_DUPLICATE_ENTRY,
            EntryToolbarOp::Delete => EE_SCREENS_SE_DELETE_ENTRY,
            EntryToolbarOp::AlphaSort => EE_SCREENS_SE_ALPHA_SORT,
            EntryToolbarOp::PriorityUp => EE_SCREENS_SE_INC_PRIORITY,
            EntryToolbarOp::PriorityDown => EE_SCREENS_SE_DEC_PRIORITY,
            EntryToolbarOp::ShowDebugIds => EE_SCREENS_SE_SHOW_DEBUG_IDS,
        }
    }
}

/// Visual kind of a live toolkit detail control in the trigger editor's lower section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailControlKind {
    Label,
    RedLabel,
    Edit,
    Combo,
    Check,
    Radio,
    Button,
    Slider,
    List,
}

/// Snapshot of one visible toolkit control on the active trigger sub-screen (exact 1024x768 design geometry).
#[derive(Clone, Debug, PartialEq)]
pub struct DetailControl {
    pub id: u32,
    pub kind: DetailControlKind,
    /// `[left, top, right, bottom]` in 1024x768 design coordinates.
    pub rect: [f32; 4],
    pub text: String,
    pub checked: bool,
    pub centered: bool,
    pub lines: Vec<String>,
    pub selected: Option<usize>,
    /// A slider's thumb (the toolkit's thumb rectangle: left, top, right, bottom).
    pub thumb: Option<[i32; 4]>,
}

/// Read-only host interface for populating an [`EditorTriggersScreen`] [`Snapshot`] without `with_world_mut`.
pub trait EditorTriggersHost {
    fn string(&mut self, id: u32) -> String;
    fn label_text(&mut self, control: u32) -> String;
    fn list_lines(&mut self, control: u32) -> Vec<String>;
    fn list_selection(&mut self, control: u32) -> Option<usize>;
    fn is_visible(&mut self, control: u32) -> bool;
    fn is_checked(&mut self, control: u32) -> bool;
    fn slider_value(&mut self, _control: u32) -> Option<i32> {
        None
    }
    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        ([0.0; 4], [0.0; 2], 0)
    }
    fn detail_controls(&mut self, _sub: TriggerSubScreen) -> Vec<DetailControl> {
        Vec::new()
    }
    fn active_sub_index(&mut self) -> Option<usize> {
        None
    }
    fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> MinimapSnapshot {
        MinimapSnapshot::default()
    }
}

/// Immutable snapshot of the Scenario Editor Trigger / Condition / Effect / Action workbench.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub active_sub: TriggerSubScreen,
    pub tab_labels: [String; 5],
    pub new_label: String,
    pub duplicate_label: String,
    pub delete_label: String,
    pub name_label: String,
    pub description_label: String,
    pub no_area_selected_label: String,
    pub statement_label: String,
    pub if_label: String,
    pub then_label: String,
    pub not_label: String,
    pub remove_label: String,
    pub operator_labels: [String; 3],
    pub condition_title: String,
    pub condition_type_labels: [String; 6],
    pub effect_title: String,
    pub effect_type_labels: [String; 6],
    pub object_details_label: String,
    pub object_mode_labels: [String; 2],
    pub area_title_label: String,
    pub area_mode_labels: [String; 2],
    pub area_center_label: String,
    pub ui_hidden: bool,
    pub hide_ui_label: String,
    /// The effect palette's "All" chip, filter box placeholder and no-match line (string table).
    pub palette_all_label: String,
    pub palette_filter_placeholder: String,
    pub palette_empty_label: String,
    pub show_debug_ids: bool,
    pub alpha_sort_visible: bool,
    pub duplicate_visible: bool,
    pub delete_visible: bool,
    pub description_visible: bool,
    pub area_no_selection_visible: bool,
    pub entry_tree: Vec<TreeNode>,
    pub selected_entry: Option<u32>,
    pub entry_name: String,
    pub entry_description: String,
    pub detail_controls: Vec<DetailControl>,
    // Trigger sub-screen state
    pub trigger_props: Vec<PropertyRow>,
    pub trigger_conditions: Vec<TriggerConditionClause>,
    pub trigger_effects: Vec<TriggerEffectClause>,
    pub first_condition: usize,
    pub first_effect: usize,
    // Condition sub-screen state
    pub condition_type: ConditionType,
    pub condition_props: Vec<PropertyRow>,
    // Effect & Action sub-screen state
    pub effect_type: EffectType,
    pub action_palette: Vec<PaletteItem>,
    pub selected_action: Option<u32>,
    pub effect_props: Vec<PropertyRow>,
    // Object sub-screen state
    pub object_select_on_map: bool,
    pub object_props: Vec<PropertyRow>,
    pub selected_map_units: Vec<String>,
    // Area sub-screen state
    pub area_is_rectangle: bool,
    pub area_props: Vec<PropertyRow>,
    pub has_live_entries: bool,
    pub status_text: String,
    pub minimap: MinimapSnapshot,
}

fn tr(host: &mut impl EditorTriggersHost, id: u32) -> String {
    let s = host.string(id);
    if s.is_empty() {
        #[cfg(test)]
        panic!("missing string table entry for IDS {id}");
        #[cfg(not(test))]
        format!("<missing:{id}>")
    } else {
        s
    }
}

fn ctl_or_str(host: &mut impl EditorTriggersHost, control: u32, id: u32) -> String {
    let s = host.label_text(control);
    if !s.is_empty() {
        s
    } else {
        tr(host, id)
    }
}

impl Snapshot {
    pub fn operator_label(&self, op: LogicalOp) -> &str {
        self.operator_labels[op.index()].as_str()
    }

    /// Reads the live trigger workbench state from `host`. Empty live lists stay empty (no demo/placeholder data).
    pub fn read(host: &mut impl EditorTriggersHost) -> Self {
        let active_sub = detect_active_sub(host);
        let tab_labels = core::array::from_fn(|i| {
            let sub = TriggerSubScreen::ALL[i];
            ctl_or_str(host, sub.tab_control_id(), sub.string_id())
        });
        let new_label = ctl_or_str(host, CTL_NEW_BUTTON, IDS_NEW);
        let duplicate_label = ctl_or_str(host, CTL_DUPLICATE_BUTTON, IDS_DUPLICATE);
        let delete_label = ctl_or_str(host, CTL_DELETE_BUTTON, IDS_DELETE);
        let name_label = ctl_or_str(host, CTL_NAME_LABEL, IDS_NAME);
        let description_label = ctl_or_str(host, CTL_TEXT_LABEL, IDS_DESCRIPTION);
        let no_area_selected_label = ctl_or_str(host, CTL_AREA_NO_SELECTION_LABEL, IDS_NO_AREA_SELECTED);
        let statement_label = ctl_or_str(host, CTL_TRIGGER_STATEMENT_LABEL, IDS_TRIGGER_STATEMENT);
        let if_label = ctl_or_str(host, CTL_TRIGGER_IF_LABEL, IDS_IF);
        let then_label = ctl_or_str(host, CTL_TRIGGER_THEN_LABEL, IDS_THEN);
        let not_label = ctl_or_str(host, CTL_TRIGGER_NOT_LABEL, IDS_NOT);
        let remove_label = tr(host, IDS_DEL);
        let op_lines = host.list_lines(CTL_TRIGGER_COND_OP[0]);
        let operator_labels = core::array::from_fn(|i| {
            let op = LogicalOp::ALL[i];
            if i == 0 {
                tr(host, op.string_id())
            } else {
                op_lines.get(i - 1).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| tr(host, op.string_id()))
            }
        });
        let condition_title = ctl_or_str(host, CTL_CONDITION_TITLE_LABEL, IDS_TYPE_OF_CONDITION);
        let cond_type_lines = host.list_lines(CTL_CONDITION_TYPE_COMBO);
        let condition_type_labels = core::array::from_fn(|i| {
            cond_type_lines
                .get(i)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr(host, IDS_TRIGGER_CONDITION_TYPE_FIRST + i as u32))
        });
        let effect_title = ctl_or_str(host, CTL_EFFECT_TITLE_LABEL, IDS_TYPE_OF_EFFECT);
        let effect_type_lines = host.list_lines(CTL_EFFECT_TYPE_COMBO);
        let effect_type_labels = core::array::from_fn(|i| {
            effect_type_lines
                .get(i)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr(host, IDS_TRIGGER_EFFECT_TYPE_FIRST + i as u32))
        });
        let object_details_label = tr(host, IDS_OBJECT_DETAILS);
        let object_mode_labels = [
            ctl_or_str(host, CTL_OBJECT_UNITS_RADIO, IDS_SELECT_ON_MAP),
            ctl_or_str(host, CTL_OBJECT_SPEC_RADIO, IDS_OBJECT_SPEC),
        ];
        let area_title_label = tr(host, IDS_SELECT_AREA_TYPE);
        let area_modes = host.list_lines(CTL_AREA_MODE_COMBO);
        let area_mode_labels = [
            area_modes.first().filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| tr(host, IDS_SELECT_RECT_AREA)),
            area_modes.get(1).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| tr(host, IDS_SELECT_TOWN_TILE)),
        ];
        let area_center_label = ctl_or_str(host, CTL_AREA_CENTER_BUTTON, IDS_CENTER_CAMERA);

        let ui_hidden =
            scenario_editor::ui_hidden(host.is_visible(CTL_HIDE_UI_CHECKBOX), host.is_checked(CTL_HIDE_UI_CHECKBOX));
        let hide_ui_label = ctl_or_str(host, CTL_HIDE_UI_CHECKBOX, IDS_HIDE_UI);
        let palette_all_label = tr(host, IDS_ALL);
        let palette_filter_placeholder = tr(host, IDS_FILTER);
        let palette_empty_label = tr(host, IDS_NONE);
        let show_debug_ids = host.is_checked(CTL_SHOW_DEBUG_IDS);

        let raw_entries = host.list_lines(CTL_ENTRY_LIST);
        let has_live_entries = !raw_entries.is_empty();
        let entry_tree: Vec<TreeNode> =
            raw_entries.into_iter().enumerate().map(|(i, label)| TreeNode::leaf(i as u32 + 1, label)).collect();
        let selected_entry =
            host.list_selection(CTL_ENTRY_LIST).filter(|&i| i < entry_tree.len()).map(|i| i as u32 + 1);
        let has_sel = has_live_entries && selected_entry.is_some();
        let alpha_sort_visible = host.is_visible(CTL_ALPHA_SORT);
        let duplicate_visible = host.is_visible(CTL_DUPLICATE_BUTTON) || has_sel;
        let delete_visible = host.is_visible(CTL_DELETE_BUTTON) || has_sel;
        let description_visible =
            host.is_visible(CTL_TEXT_LABEL) || (has_sel && active_sub != TriggerSubScreen::Objects);
        let area_no_selection_visible = host.is_visible(CTL_AREA_NO_SELECTION_LABEL);
        let entry_name = host.label_text(CTL_NAME_EDIT);
        let entry_description = host.label_text(CTL_TEXT_EDIT);
        let mut detail_controls = host.detail_controls(active_sub);
        if active_sub == TriggerSubScreen::Objects && !detail_controls.is_empty() {
            // `editor_object.rs` shares control ID `0x849` between `near_mode` (visible "Los" combo) and
            // `near_object` (hidden), and `0x84a` between `attribute_check` (visible "Has Attribute" check) and
            // `attribute_min` (hidden). When `control_by_id` resolves the hidden twin, synthesize the visible
            // counterpart at its exact toolkit rect (`editor_object.rs:447-456`).
            if let Some(near_chk) = detail_controls.iter().find(|c| c.id == 0x848) {
                if !detail_controls.iter().any(|c| c.id == 0x849) {
                    let x = near_chk.rect[2] + 2.0;
                    let y = near_chk.rect[1];
                    let lines: Vec<String> = (0..3).map(|i| tr(host, 29001 + i)).collect();
                    let text = lines.first().cloned().unwrap_or_default();
                    detail_controls.push(DetailControl {
                        id: 0x849,
                        kind: DetailControlKind::Combo,
                        rect: [x, y, x + 80.0, y + 19.0],
                        text,
                        checked: false,
                        centered: false,
                        lines,
                        selected: Some(0),
                        thumb: None,
                    });
                }
            }
            if detail_controls.iter().any(|c| c.id == CTL_OBJECT_AREA_CHECK)
                && !detail_controls.iter().any(|c| c.id == CTL_OBJECT_ATTR_CHECK)
            {
                let text = tr(host, 30320); // IDS_HAS_ATTRIBUTE
                detail_controls.push(DetailControl {
                    id: CTL_OBJECT_ATTR_CHECK,
                    kind: DetailControlKind::Check,
                    rect: [4.0, 688.0, 114.0, 708.0],
                    text,
                    checked: host.is_checked(CTL_OBJECT_ATTR_CHECK),
                    centered: false,
                    lines: Vec::new(),
                    selected: None,
                    thumb: None,
                });
            }
        }

        let trigger_props = read_trigger_props(host, &entry_name, &entry_description);
        let trigger_conditions = read_trigger_conditions(host);
        let trigger_effects = read_trigger_effects(host);

        let condition_type = if let Some(sel) = host.list_selection(CTL_CONDITION_TYPE_COMBO) {
            ConditionType::from_combo_index(sel)
        } else if active_sub == TriggerSubScreen::Conditions && !host.is_visible(CTL_CONDITION_TYPE_COMBO) {
            ConditionType::AlwaysTrue
        } else {
            ConditionType::PlayerAttribute
        };
        let condition_props = read_condition_props(host, condition_type);

        let effect_type =
            host.list_selection(CTL_EFFECT_TYPE_COMBO).map(EffectType::from_combo_index).unwrap_or(EffectType::Object);
        let effect_category = effect_type_labels[effect_type.combo_index() as usize].clone();
        let action_palette: Vec<PaletteItem> = host
            .list_lines(CTL_EFFECT_ACTION_COMBO)
            .into_iter()
            .enumerate()
            .map(|(i, label)| PaletteItem::new(i as u32, effect_category.clone(), label))
            .collect();
        let selected_action =
            host.list_selection(CTL_EFFECT_ACTION_COMBO).filter(|&i| i < action_palette.len()).map(|i| i as u32);
        let effect_props = read_effect_props(host, effect_type);

        let object_select_on_map = host.is_checked(CTL_OBJECT_UNITS_RADIO) || !host.is_checked(CTL_OBJECT_SPEC_RADIO);
        let object_props = read_object_props(host);
        let selected_map_units = host.list_lines(CTL_OBJECT_UNIT_LIST);

        let (area_rect, area_point, area_flags) = host.area_state();
        let area_is_rectangle = host.list_selection(CTL_AREA_MODE_COMBO).map(|s| s == 0).unwrap_or_else(|| {
            if area_flags != 0 {
                (area_flags & 1) != 0
            } else {
                true
            }
        });
        let area_props = read_area_props(area_rect, area_point, area_flags);

        let status_text = {
            let load = host.label_text(CTL_LOAD_TEXT);
            if !load.is_empty() {
                load
            } else if active_sub == TriggerSubScreen::Areas && host.is_visible(CTL_AREA_NO_SELECTION_LABEL) {
                host.label_text(CTL_AREA_NO_SELECTION_LABEL)
            } else {
                String::new()
            }
        };

        Self {
            active_sub,
            tab_labels,
            new_label,
            duplicate_label,
            delete_label,
            name_label,
            description_label,
            no_area_selected_label,
            statement_label,
            if_label,
            then_label,
            not_label,
            remove_label,
            operator_labels,
            condition_title,
            condition_type_labels,
            effect_title,
            effect_type_labels,
            object_details_label,
            object_mode_labels,
            area_title_label,
            area_mode_labels,
            area_center_label,
            ui_hidden,
            hide_ui_label,
            palette_all_label,
            palette_filter_placeholder,
            palette_empty_label,
            show_debug_ids,
            alpha_sort_visible,
            duplicate_visible,
            delete_visible,
            description_visible,
            area_no_selection_visible,
            entry_tree,
            selected_entry,
            entry_name,
            entry_description,
            detail_controls,
            trigger_props,
            trigger_conditions,
            trigger_effects,
            first_condition: 0,
            first_effect: 0,
            condition_type,
            condition_props,
            effect_type,
            action_palette,
            selected_action,
            effect_props,
            object_select_on_map,
            object_props,
            selected_map_units,
            area_is_rectangle,
            area_props,
            has_live_entries,
            status_text,
            minimap: host.minimap(169.84, 169.84),
        }
    }
}

fn detect_active_sub(host: &mut impl EditorTriggersHost) -> TriggerSubScreen {
    if let Some(sub) = host.active_sub_index().and_then(TriggerSubScreen::from_screen_index) {
        return sub;
    }
    if host.is_visible(CTL_CONDITION_TYPE_COMBO) {
        TriggerSubScreen::Conditions
    } else if host.is_visible(CTL_EFFECT_TYPE_COMBO) {
        TriggerSubScreen::Effects
    } else if host.is_visible(CTL_OBJECT_UNITS_RADIO) {
        TriggerSubScreen::Objects
    } else if host.is_visible(CTL_AREA_MODE_COMBO) {
        TriggerSubScreen::Areas
    } else {
        TriggerSubScreen::Triggers
    }
}

fn read_combo_row(host: &mut impl EditorTriggersHost, ids: (u32, u32, u32)) -> PropertyRow {
    let (id, label_id, control) = ids;
    let label = tr(host, label_id);
    let options = host.list_lines(control);
    let selected = host.list_selection(control).filter(|&i| i < options.len()).unwrap_or(0);
    PropertyRow { id, label, value: PropertyValue::Cycle { options, selected } }
}

fn read_number_edit(host: &mut impl EditorTriggersHost, control: u32) -> i32 {
    host.label_text(control).trim().parse::<i32>().unwrap_or(0)
}

fn read_trigger_props(host: &mut impl EditorTriggersHost, name: &str, desc: &str) -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: ctl_or_str(host, CTL_NAME_LABEL, IDS_NAME),
            value: PropertyValue::Text(name.into()),
        },
        PropertyRow {
            id: 2,
            label: ctl_or_str(host, CTL_TEXT_LABEL, IDS_DESCRIPTION),
            value: PropertyValue::Text(desc.into()),
        },
        PropertyRow {
            id: 3,
            label: ctl_or_str(host, CTL_TRIGGER_IS_ON, IDS_TRIGGER_IS_ON),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_IS_ON)),
        },
        PropertyRow {
            id: 4,
            label: ctl_or_str(host, CTL_TRIGGER_TIMER, IDS_CONDITIONS_TRUE_FOR),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_TIMER)),
        },
        PropertyRow {
            id: 5,
            label: tr(host, IDS_SECONDS),
            value: PropertyValue::Number {
                value: read_number_edit(host, CTL_TRIGGER_DURATION),
                min: 0,
                max: 3600,
                step: 5,
            },
        },
        PropertyRow {
            id: 6,
            label: ctl_or_str(host, CTL_TRIGGER_LOOPING, IDS_LOOPING),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_LOOPING)),
        },
        PropertyRow {
            id: 7,
            label: ctl_or_str(host, CTL_TRIGGER_CINEMATIC, IDS_INCLUDE_IN_CINEMATIC),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_CINEMATIC)),
        },
    ]
}

fn logical_op_from_selection(sel: Option<usize>) -> LogicalOp {
    match sel {
        Some(1) => LogicalOp::And,
        Some(2) => LogicalOp::Or,
        _ => LogicalOp::End,
    }
}

fn read_trigger_conditions(host: &mut impl EditorTriggersHost) -> Vec<TriggerConditionClause> {
    let mut out = Vec::new();
    for slot in 0..2 {
        let combo = CTL_TRIGGER_COND_COMBO[slot];
        let lines = host.list_lines(combo);
        let sel = host.list_selection(combo);
        if let Some(name) = sel.and_then(|i| lines.get(i).cloned()).filter(|n| !n.is_empty()) {
            out.push(TriggerConditionClause {
                negated: host.is_checked(CTL_TRIGGER_COND_NOT[slot]),
                condition_name: name,
                operator: logical_op_from_selection(host.list_selection(CTL_TRIGGER_COND_OP[slot])),
            });
        }
    }
    out
}

fn read_trigger_effects(host: &mut impl EditorTriggersHost) -> Vec<TriggerEffectClause> {
    let mut out = Vec::new();
    for slot in 0..2 {
        let combo = CTL_TRIGGER_EFF_COMBO[slot];
        let lines = host.list_lines(combo);
        let sel = host.list_selection(combo);
        if let Some(name) = sel.and_then(|i| lines.get(i).cloned()).filter(|n| !n.is_empty()) {
            let delay_secs = host.label_text(CTL_TRIGGER_EFF_DELAY[slot]).trim().parse::<u32>().unwrap_or(0);
            out.push(TriggerEffectClause {
                delay_secs,
                effect_name: name,
                operator: logical_op_from_selection(host.list_selection(CTL_TRIGGER_EFF_OP[slot])),
            });
        }
    }
    out
}

fn read_condition_props(host: &mut impl EditorTriggersHost, ty: ConditionType) -> Vec<PropertyRow> {
    match ty {
        ConditionType::AlwaysTrue => Vec::new(),
        ConditionType::Object => vec![
            read_combo_row(host, (1, IDS_TAB_OBJECT, CTL_CONDITION_SCEN_COMBO)),
            PropertyRow {
                id: 2,
                label: tr(host, IDS_MIN),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_CONDITION_NUM_EDIT),
                    min: 0,
                    max: 500,
                    step: 1,
                },
            },
        ],
        ConditionType::PlayerAttribute => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_CONDITION_PLAYER_COMBO)),
            read_combo_row(host, (2, IDS_ATTRIBUTE, CTL_CONDITION_COMBO_0)),
            read_combo_row(host, (3, IDS_STATE, CTL_CONDITION_COMBO_1)),
            PropertyRow {
                id: 4,
                label: ctl_or_str(host, CTL_CONDITION_USE_AMOUNT, IDS_USE_AMOUNT),
                value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_USE_AMOUNT)),
            },
            PropertyRow {
                id: 5,
                label: tr(host, IDS_AMOUNT),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_CONDITION_NUM_EDIT),
                    min: 0,
                    max: 100000,
                    step: 50,
                },
            },
        ],
        ConditionType::PlayerTechnology => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_CONDITION_PLAYER_COMBO)),
            read_combo_row(host, (2, IDS_TECHNOLOGY, CTL_CONDITION_COMBO_0)),
        ],
        ConditionType::TriggerAttribute => vec![
            read_combo_row(host, (1, IDS_TARGET_TRIGGER, CTL_CONDITION_SCEN_COMBO)),
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_CONDITION_CHECK_0, IDS_IS_ON),
                value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_0)),
            },
            PropertyRow {
                id: 3,
                label: ctl_or_str(host, CTL_CONDITION_CHECK_1, IDS_HAS_FIRED),
                value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_1)),
            },
        ],
        ConditionType::PlayerDiplomacy => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_CONDITION_PLAYER_COMBO)),
            read_combo_row(host, (2, IDS_TOWARDS, CTL_CONDITION_PLAYER2_COMBO)),
            read_combo_row(host, (3, IDS_DIPLOMACY, CTL_CONDITION_COMBO_0)),
        ],
        ConditionType::GameAttribute => {
            let hour = host
                .slider_value(CTL_CONDITION_HOUR_SLIDER)
                .unwrap_or_else(|| read_number_edit(host, CTL_CONDITION_HOUR_LABEL));
            vec![
                PropertyRow {
                    id: 1,
                    label: ctl_or_str(host, CTL_CONDITION_CHECK_0, IDS_DIFFICULTY_LEVEL_AT),
                    value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_0)),
                },
                read_combo_row(host, (2, IDS_DIFFICULTY_LEVEL_AT, CTL_CONDITION_COMBO_0)),
                PropertyRow {
                    id: 3,
                    label: ctl_or_str(host, CTL_CONDITION_CHECK_1, IDS_ELAPSED_TIME_IS),
                    value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_1)),
                },
                PropertyRow {
                    id: 4,
                    label: tr(host, IDS_MIN),
                    value: PropertyValue::Number {
                        value: read_number_edit(host, CTL_CONDITION_NUM_EDIT),
                        min: 0,
                        max: 36000,
                        step: 15,
                    },
                },
                PropertyRow {
                    id: 5,
                    label: tr(host, IDS_MAX),
                    value: PropertyValue::Number {
                        value: read_number_edit(host, CTL_CONDITION_NUM_EDIT_1),
                        min: 0,
                        max: 36000,
                        step: 15,
                    },
                },
                PropertyRow {
                    id: 6,
                    label: ctl_or_str(host, CTL_CONDITION_CHECK_2, IDS_HOUR_AT_LEAST),
                    value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_2)),
                },
                PropertyRow {
                    id: 7,
                    label: tr(host, IDS_HOUR_AT_LEAST),
                    value: PropertyValue::Number { value: hour.clamp(0, 23), min: 0, max: 23, step: 1 },
                },
            ]
        }
        ConditionType::ChatMessage => vec![PropertyRow {
            id: 1,
            label: tr(host, IDS_GAME_CHAT),
            value: PropertyValue::Text(host.label_text(CTL_CONDITION_CHAT_EDIT)),
        }],
    }
}

fn read_effect_props(host: &mut impl EditorTriggersHost, ty: EffectType) -> Vec<PropertyRow> {
    match ty {
        EffectType::Object => vec![
            read_combo_row(host, (1, IDS_TAB_OBJECT, CTL_EFFECT_SCEN_COMBO)),
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_EFFECT_AREA_RADIO, IDS_USE_AREA),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_AREA_RADIO)),
            },
            PropertyRow {
                id: 3,
                label: ctl_or_str(host, CTL_EFFECT_CHECK_0, IDS_USE_PERCENT),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_CHECK_0)),
            },
            PropertyRow {
                id: 4,
                label: tr(host, IDS_AMOUNT),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: -10000,
                    max: 10000,
                    step: 25,
                },
            },
        ],
        EffectType::Player => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_EFFECT_PLAYER_COMBO)),
            read_combo_row(host, (2, IDS_ATTRIBUTE, CTL_EFFECT_COMBO_1)),
            PropertyRow {
                id: 3,
                label: tr(host, IDS_AMOUNT),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: -50000,
                    max: 50000,
                    step: 50,
                },
            },
        ],
        EffectType::Media => vec![
            PropertyRow {
                id: 1,
                label: tr(host, IDS_MESSAGE),
                value: PropertyValue::Text(host.label_text(CTL_EFFECT_TEXT_EDIT)),
            },
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_EFFECT_AREA_RADIO, IDS_CLEAR),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_AREA_RADIO)),
            },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_DURATION_SECS),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: 0,
                    max: 120,
                    step: 1,
                },
            },
        ],
        EffectType::Game => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_EFFECT_PLAYER_COMBO)),
            read_combo_row(host, (2, IDS_WEATHER, CTL_EFFECT_COMBO_1)),
            PropertyRow {
                id: 3,
                label: tr(host, IDS_GAME_SPEED),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: 0,
                    max: 20,
                    step: 1,
                },
            },
        ],
        EffectType::Ai => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_EFFECT_PLAYER_COMBO)),
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_EFFECT_CHECK_0, IDS_AI_TOGGLE),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_CHECK_0)),
            },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_SET_INT_VALUE_1),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: 0,
                    max: 100,
                    step: 1,
                },
            },
        ],
        EffectType::Trigger => vec![
            read_combo_row(host, (1, IDS_TARGET_TRIGGER, CTL_EFFECT_SCEN_COMBO)),
            read_combo_row(host, (2, IDS_STATE, CTL_EFFECT_COMBO_1)),
        ],
    }
}

fn read_object_props(host: &mut impl EditorTriggersHost) -> Vec<PropertyRow> {
    vec![
        read_combo_row(host, (1, IDS_OWNER, CTL_OBJECT_OWNER_COMBO)),
        PropertyRow {
            id: 3,
            label: tr(host, IDS_MIN),
            value: PropertyValue::Number {
                value: read_number_edit(host, CTL_OBJECT_MIN_EDIT),
                min: 0,
                max: 500,
                step: 1,
            },
        },
        PropertyRow {
            id: 4,
            label: ctl_or_str(host, CTL_OBJECT_AREA_CHECK, IDS_TAB_AREA),
            value: PropertyValue::Toggle(host.is_checked(CTL_OBJECT_AREA_CHECK)),
        },
        PropertyRow {
            id: 5,
            label: ctl_or_str(host, CTL_OBJECT_ATTR_CHECK, IDS_ATTRIBUTE),
            value: PropertyValue::Toggle(host.is_checked(CTL_OBJECT_ATTR_CHECK)),
        },
    ]
}

fn read_area_props(rect: [f32; 4], point: [f32; 2], flags: u32) -> Vec<PropertyRow> {
    if (flags & 2) != 0 {
        vec![
            PropertyRow {
                id: 1,
                label: "X1".into(),
                value: PropertyValue::Number { value: rect[0].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 2,
                label: "Y1".into(),
                value: PropertyValue::Number { value: rect[1].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 3,
                label: "X2".into(),
                value: PropertyValue::Number { value: rect[2].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 4,
                label: "Y2".into(),
                value: PropertyValue::Number { value: rect[3].round() as i32, min: 0, max: 400, step: 2 },
            },
        ]
    } else if (flags & 4) != 0 {
        vec![
            PropertyRow {
                id: 1,
                label: "X".into(),
                value: PropertyValue::Number { value: point[0].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 2,
                label: "Y".into(),
                value: PropertyValue::Number { value: point[1].round() as i32, min: 0, max: 400, step: 2 },
            },
        ]
    } else {
        Vec::new()
    }
}

/// GPU/CPU visual assets for [`EditorTriggersScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub chrome: EditorChromeAssets,
}

impl Assets {
    /// Loads `scenpart.png`, `se buttons.png`, and `uicontrols.png`.
    pub fn load() -> Result<Self, String> {
        Ok(Self { chrome: EditorChromeAssets::load()? })
    }
}

/// Actions dispatched from [`EditorTriggersScreen::update`] to the UI thread (strictly via `scenario_editor_ffi` and
/// safe toolkit control ops, never `with_world_mut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a scenario editor screen event with a null entity (`scenario_editor_ffi::dispatch`).
    ScenarioEvent(u32),
    /// Dispatch a scenario editor screen event with `control` as the event's entity (`EE_SCREENS_SE_OP_ENTITY_ID`).
    ScenarioControlEvent { control: u32, event: u32 },
    /// Select a line in a toolkit list/combo box, optionally followed by a scenario editor screen event.
    SelectListLine { control: u32, line: u32, event: Option<u32> },
    /// Trigger a toolkit control's `ButtonUp` on the live `EEUIFScenarioEditor` form.
    TriggerControl(u32),
    /// Write text into an edit box and optionally fire a commit event (e.g. `EE_SCREENS_SE_SELECT_NAME`).
    SetEditText { control: u32, text: String, commit_event: Option<u32> },
    /// A line of the toolkit list `control` clicked: selected with its selection's trigger, as the click does.
    ClickListLine { control: u32, line: u32 },
    /// The toolkit slider `control`'s thumb dragged to the design point (`EeUiSliderCall::DragTo`).
    SliderDragTo { control: u32, x: i32, y: i32 },
    /// A click on the toolkit slider `control`'s track released at the design point (`EeUiSliderCall::ButtonUpAt`).
    SliderReleaseAt { control: u32, x: i32, y: i32 },
}

/// Messages produced by the Trigger / Condition / Effect / Action sub-dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectSubScreen(TriggerSubScreen),
    SwitchFormTab(usize),
    BackToEditor,
    ToggleHideUi,
    EntryToolbar(EntryToolbarOp),
    TreeSelect(u32),
    TreeToggle(u32),
    PropertyChanged(PropertyChange),
    // Trigger statement builder
    ToggleConditionNot(usize),
    CycleConditionOperator(usize),
    RemoveConditionClause(usize),
    StepConditions(isize),
    CycleEffectOperator(usize),
    RemoveEffectClause(usize),
    StepEffects(isize),
    // Condition sub-dialog
    SelectConditionType(ConditionType),
    // Effect & Action sub-dialog
    SelectEffectType(EffectType),
    SelectAction(u32),
    ActionCategory(Option<String>),
    ActionFilter(String),
    // Object sub-dialog
    SetObjectSelectOnMap(bool),
    SelectMapUnit(usize),
    // Area sub-dialog
    SetAreaMode(bool),
    CenterCameraOnArea,
    // Interactive parchment combo boxes & live detail controls
    ToggleCombo(u32),
    SelectDetailCombo {
        control: u32,
        line: usize,
    },
    ClickDetailControl(u32),
    /// A toolbar button (the editor form's own: the same call as on the other tabs).
    Toolbar(ToolbarAction),
    /// An edit box's new text: the entry's name or description, or a detail control's edit box.
    EditText {
        control: u32,
        text: String,
    },
    /// A detail list's line clicked.
    SelectDetailListLine {
        control: u32,
        line: usize,
    },
    SliderDrag {
        control: u32,
        x: i32,
        y: i32,
    },
    SliderRelease {
        control: u32,
        x: i32,
        y: i32,
    },
}

/// Converts a fractional `[left, top, right, bottom]` rectangle into logical pixels at `size`.
pub fn scale_rect(r: [f32; 4], size: Size) -> Rectangle {
    Rectangle {
        x: r[0] * size.width,
        y: r[1] * size.height,
        width: (r[2] - r[0]).max(0.0) * size.width,
        height: (r[3] - r[1]).max(0.0) * size.height,
    }
}

/// Returns `true` if `point` lies inside any visible trigger-editor chrome rectangle (and NOT in the transparent 3D
/// viewport).
pub fn is_point_over_triggers_ui(point: Point, rects: &[Rectangle]) -> bool {
    is_point_in_rects(point, rects)
}

fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(
    rect: Rectangle,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    theme::place(content, rect.x, rect.y, Length::Fixed(rect.width), Length::Fixed(rect.height))
}

/// The iced Scenario Editor Triggers, Conditions, Effects & Actions sub-dialog screen.
pub struct EditorTriggersScreen {
    assets: Assets,
    snapshot: Snapshot,
    gpu_minimap: Option<(u64, MinimapSnapshot)>,
    action_category: Option<String>,
    action_filter: String,
    open_combo: Option<u32>,
}

impl EditorTriggersScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self {
            assets,
            snapshot,
            gpu_minimap: None,
            action_category: None,
            action_filter: String::new(),
            open_combo: None,
        }
    }

    pub fn gpu_minimap_revision(&self) -> u64 {
        self.gpu_minimap.as_ref().map(|(rev, _)| *rev).unwrap_or(0)
    }

    pub fn set_gpu_minimap(&mut self, revision: u64, snapshot: MinimapSnapshot) {
        self.gpu_minimap = Some((revision, snapshot));
    }

    pub fn clear_gpu_minimap(&mut self) {
        self.gpu_minimap = None;
    }

    pub fn active_minimap(&self) -> &MinimapSnapshot {
        self.gpu_minimap.as_ref().map(|(_, m)| m).unwrap_or(&self.snapshot.minimap)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes live fields from the UI thread without clobbering local filter state.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot.active_sub = snapshot.active_sub;
        self.snapshot.tab_labels = snapshot.tab_labels;
        self.snapshot.new_label = snapshot.new_label;
        self.snapshot.duplicate_label = snapshot.duplicate_label;
        self.snapshot.delete_label = snapshot.delete_label;
        self.snapshot.name_label = snapshot.name_label;
        self.snapshot.description_label = snapshot.description_label;
        self.snapshot.no_area_selected_label = snapshot.no_area_selected_label;
        self.snapshot.statement_label = snapshot.statement_label;
        self.snapshot.if_label = snapshot.if_label;
        self.snapshot.then_label = snapshot.then_label;
        self.snapshot.not_label = snapshot.not_label;
        self.snapshot.remove_label = snapshot.remove_label;
        self.snapshot.operator_labels = snapshot.operator_labels;
        self.snapshot.condition_title = snapshot.condition_title;
        self.snapshot.condition_type_labels = snapshot.condition_type_labels;
        self.snapshot.effect_title = snapshot.effect_title;
        self.snapshot.effect_type_labels = snapshot.effect_type_labels;
        self.snapshot.object_details_label = snapshot.object_details_label;
        self.snapshot.object_mode_labels = snapshot.object_mode_labels;
        self.snapshot.area_title_label = snapshot.area_title_label;
        self.snapshot.area_mode_labels = snapshot.area_mode_labels;
        self.snapshot.area_center_label = snapshot.area_center_label;
        self.snapshot.ui_hidden = snapshot.ui_hidden;
        self.snapshot.show_debug_ids = snapshot.show_debug_ids;
        self.snapshot.alpha_sort_visible = snapshot.alpha_sort_visible;
        self.snapshot.duplicate_visible = snapshot.duplicate_visible;
        self.snapshot.delete_visible = snapshot.delete_visible;
        self.snapshot.description_visible = snapshot.description_visible;
        self.snapshot.area_no_selection_visible = snapshot.area_no_selection_visible;
        self.snapshot.entry_tree = snapshot.entry_tree;
        self.snapshot.selected_entry = snapshot.selected_entry;
        self.snapshot.has_live_entries = snapshot.has_live_entries;
        self.snapshot.entry_name = snapshot.entry_name;
        self.snapshot.entry_description = snapshot.entry_description;
        self.snapshot.detail_controls = snapshot.detail_controls;
        self.snapshot.trigger_props = snapshot.trigger_props;
        self.snapshot.trigger_conditions = snapshot.trigger_conditions;
        self.snapshot.trigger_effects = snapshot.trigger_effects;
        self.snapshot.condition_type = snapshot.condition_type;
        self.snapshot.condition_props = snapshot.condition_props;
        self.snapshot.effect_type = snapshot.effect_type;
        self.snapshot.action_palette = snapshot.action_palette;
        self.snapshot.selected_action = snapshot.selected_action;
        self.snapshot.effect_props = snapshot.effect_props;
        self.snapshot.object_select_on_map = snapshot.object_select_on_map;
        self.snapshot.object_props = snapshot.object_props;
        self.snapshot.selected_map_units = snapshot.selected_map_units;
        self.snapshot.area_is_rectangle = snapshot.area_is_rectangle;
        self.snapshot.area_props = snapshot.area_props;
        self.snapshot.status_text = snapshot.status_text;
        if snapshot.minimap.source.to_handle().is_some() || snapshot.minimap.source.gpu_view().is_some() {
            self.snapshot.minimap = snapshot.minimap;
        }
    }

    /// Logical rectangles occupied by visible Trigger Editor panels (`y = 447..768`, or `y = 606..768` + minimap
    /// when the upper trigger workbench is hidden via Hide UI) so `iced_ui::offer` lets 3D map clicks pass through.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        if self.snapshot.ui_hidden {
            vec![scale_rect(RECT_BOTTOM_PANEL, size), scenario_editor::editor_rect(scenario_editor::RECT_MINIMAP, size)]
        } else {
            vec![scale_rect(RECT_WORKBENCH, size)]
        }
    }

    /// Applies a widget [`Message`] and returns safe [`Action`]s for the UI thread.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match msg {
            Message::SelectSubScreen(sub) => {
                self.snapshot.active_sub = sub;
                self.open_combo = None;
                vec![Action::ScenarioControlEvent { control: sub.tab_control_id(), event: EE_SCREENS_SE_SHOW_TAB }]
            }
            Message::SwitchFormTab(idx) => vec![Action::TriggerControl(CTL_TAB_BASE + idx as u32)],
            Message::BackToEditor => {
                // Switch back to the Map tab (index 0) on `EEUIFScenarioEditor`.
                vec![Action::TriggerControl(CTL_TAB_BASE)]
            }
            Message::ToggleHideUi => {
                self.snapshot.ui_hidden = !self.snapshot.ui_hidden;
                vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]
            }
            Message::EntryToolbar(op) => {
                if op == EntryToolbarOp::ShowDebugIds {
                    self.snapshot.show_debug_ids = !self.snapshot.show_debug_ids;
                }
                vec![Action::ScenarioEvent(op.screen_event())]
            }
            Message::TreeSelect(id) => {
                self.snapshot.selected_entry = Some(id);
                let line = id.saturating_sub(1);
                vec![Action::SelectListLine { control: CTL_ENTRY_LIST, line, event: Some(EE_SCREENS_SE_SELECT_ENTRY) }]
            }
            Message::TreeToggle(id) => {
                toggle_tree_node(&mut self.snapshot.entry_tree, id);
                Vec::new()
            }
            Message::PropertyChanged(change) => self.apply_property_change(change),
            Message::ToggleConditionNot(slot) => {
                let idx = self.snapshot.first_condition + slot;
                if let Some(c) = self.snapshot.trigger_conditions.get_mut(idx) {
                    c.negated = !c.negated;
                }
                vec![Action::TriggerControl(0x9cc + slot as u32)]
            }
            Message::CycleConditionOperator(slot) => {
                let idx = self.snapshot.first_condition + slot;
                if let Some(c) = self.snapshot.trigger_conditions.get_mut(idx) {
                    c.operator = c.operator.next();
                }
                let control = if slot == 0 {
                    EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR
                } else {
                    EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR
                };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_OPERATOR }]
            }
            Message::RemoveConditionClause(slot) => {
                let idx = self.snapshot.first_condition + slot;
                if idx < self.snapshot.trigger_conditions.len() {
                    self.snapshot.trigger_conditions.remove(idx);
                }
                let control = if slot == 0 {
                    EE_SCREENS_SETR_REMOVE_FIRST_CONDITION
                } else {
                    EE_SCREENS_SETR_REMOVE_SECOND_CONDITION
                };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_REMOVE }]
            }
            Message::StepConditions(delta) => {
                let max = self.snapshot.trigger_conditions.len().saturating_sub(1);
                self.snapshot.first_condition =
                    (self.snapshot.first_condition as isize + delta).clamp(0, max as isize) as usize;
                let control = if delta < 0 { CTL_TRIGGER_COND_PREV } else { CTL_TRIGGER_COND_NEXT };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX }]
            }
            Message::CycleEffectOperator(slot) => {
                let idx = self.snapshot.first_effect + slot;
                if let Some(e) = self.snapshot.trigger_effects.get_mut(idx) {
                    e.operator = e.operator.next();
                }
                let control = if slot == 0 {
                    EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR
                } else {
                    EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR
                };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_OPERATOR }]
            }
            Message::RemoveEffectClause(slot) => {
                let idx = self.snapshot.first_effect + slot;
                if idx < self.snapshot.trigger_effects.len() {
                    self.snapshot.trigger_effects.remove(idx);
                }
                let control =
                    if slot == 0 { EE_SCREENS_SETR_REMOVE_FIRST_EFFECT } else { EE_SCREENS_SETR_REMOVE_SECOND_EFFECT };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_REMOVE }]
            }
            Message::StepEffects(delta) => {
                let max = self.snapshot.trigger_effects.len().saturating_sub(1);
                self.snapshot.first_effect =
                    (self.snapshot.first_effect as isize + delta).clamp(0, max as isize) as usize;
                let control = if delta < 0 { CTL_TRIGGER_EFF_PREV } else { CTL_TRIGGER_EFF_NEXT };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX }]
            }
            Message::SelectConditionType(ty) => {
                self.snapshot.condition_type = ty;
                self.open_combo = None;
                vec![Action::SelectListLine {
                    control: CTL_CONDITION_TYPE_COMBO,
                    line: ty.combo_index(),
                    event: Some(EE_SCREENS_SE_CHANGE_CONDITION_TYPE),
                }]
            }
            Message::SelectEffectType(ty) => {
                self.snapshot.effect_type = ty;
                self.open_combo = None;
                self.action_category = Some(self.snapshot.effect_type_labels[ty.combo_index() as usize].clone());
                vec![Action::SelectListLine {
                    control: CTL_EFFECT_TYPE_COMBO,
                    line: ty.combo_index(),
                    event: Some(EE_SCREENS_SE_CHANGE_EFFECT_TYPE),
                }]
            }
            Message::SelectAction(id) => {
                self.snapshot.selected_action = Some(id);
                if let Some(item) = self.snapshot.action_palette.iter().find(|a| a.id == id) {
                    self.snapshot.status_text = item.label.clone();
                }
                vec![Action::ScenarioEvent(EE_SCREENS_SE_CHANGE_EFFECT_ACTION)]
            }
            Message::ActionCategory(cat) => {
                self.action_category = cat;
                Vec::new()
            }
            Message::ActionFilter(q) => {
                self.action_filter = q;
                Vec::new()
            }
            Message::SetObjectSelectOnMap(on_map) => {
                self.snapshot.object_select_on_map = on_map;
                let control = if on_map { CTL_OBJECT_UNITS_RADIO } else { CTL_OBJECT_SPEC_RADIO };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_OBJECT_DETAIL }]
            }
            Message::SelectMapUnit(idx) => {
                vec![Action::SelectListLine {
                    control: CTL_OBJECT_UNIT_LIST,
                    line: idx as u32,
                    event: Some(EE_SCREENS_SE_OBJECT_UNIT_SELECT),
                }]
            }
            Message::SetAreaMode(is_rect) => {
                self.snapshot.area_is_rectangle = is_rect;
                self.open_combo = None;
                vec![Action::SelectListLine {
                    control: CTL_AREA_MODE_COMBO,
                    line: u32::from(!is_rect),
                    event: Some(EE_SCREENS_SE_AREA_CHECK),
                }]
            }
            Message::CenterCameraOnArea => vec![Action::ScenarioEvent(EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)],
            Message::ToggleCombo(ctl) => {
                self.open_combo = if self.open_combo == Some(ctl) { None } else { Some(ctl) };
                Vec::new()
            }
            Message::SelectDetailCombo { control, line } => {
                self.open_combo = None;
                if let Some(dc) = self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) {
                    dc.selected = Some(line);
                    if let Some(txt) = dc.lines.get(line) {
                        dc.text = txt.clone();
                    }
                }
                let event =
                    if control == CTL_EFFECT_ACTION_COMBO { Some(EE_SCREENS_SE_CHANGE_EFFECT_ACTION) } else { None };
                vec![Action::SelectListLine { control, line: line as u32, event }]
            }
            Message::ClickDetailControl(control) => {
                self.open_combo = None;
                vec![Action::TriggerControl(control)]
            }
            Message::EditText { control, text } => {
                let commit_event = match control {
                    CTL_NAME_EDIT => {
                        self.snapshot.entry_name = text.clone();
                        Some(EE_SCREENS_SE_SELECT_NAME)
                    }
                    CTL_TEXT_EDIT => {
                        self.snapshot.entry_description = text.clone();
                        None
                    }
                    _ => match self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) {
                        Some(dc) if dc.kind == DetailControlKind::Edit => {
                            dc.text = text.clone();
                            None
                        }
                        _ => return Vec::new(),
                    },
                };
                vec![Action::SetEditText { control, text, commit_event }]
            }
            Message::Toolbar(act) => match scenario_editor::toolbar_call(act) {
                scenario_editor::ToolbarCall::Event(ev) => vec![Action::ScenarioEvent(ev)],
                scenario_editor::ToolbarCall::Control(c) => vec![Action::TriggerControl(c)],
            },
            Message::SelectDetailListLine { control, line } => {
                self.open_combo = None;
                match self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) {
                    Some(dc) if dc.kind == DetailControlKind::List && line < dc.lines.len() => {
                        dc.selected = Some(line);
                        vec![Action::ClickListLine { control, line: line as u32 }]
                    }
                    _ => Vec::new(),
                }
            }
            Message::SliderDrag { control, x, y } => {
                self.open_combo = None;
                vec![Action::SliderDragTo { control, x, y }]
            }
            Message::SliderRelease { control, x, y } => {
                self.open_combo = None;
                vec![Action::SliderReleaseAt { control, x, y }]
            }
        }
    }

    fn apply_property_change(&mut self, change: PropertyChange) -> Vec<Action> {
        let rows = match self.snapshot.active_sub {
            TriggerSubScreen::Triggers => &mut self.snapshot.trigger_props,
            TriggerSubScreen::Conditions => &mut self.snapshot.condition_props,
            TriggerSubScreen::Effects => &mut self.snapshot.effect_props,
            TriggerSubScreen::Objects => &mut self.snapshot.object_props,
            TriggerSubScreen::Areas => &mut self.snapshot.area_props,
        };
        apply_row_change(rows, &change);

        match (self.snapshot.active_sub, &change) {
            (TriggerSubScreen::Triggers, PropertyChange::Text(1, text)) => {
                self.snapshot.entry_name = text.clone();
                vec![Action::SetEditText {
                    control: CTL_NAME_EDIT,
                    text: text.clone(),
                    commit_event: Some(EE_SCREENS_SE_SELECT_NAME),
                }]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Text(2, text)) => {
                self.snapshot.entry_description = text.clone();
                vec![Action::SetEditText { control: CTL_TEXT_EDIT, text: text.clone(), commit_event: None }]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Toggle(4, _)) => {
                vec![Action::ScenarioControlEvent {
                    control: CTL_TRIGGER_TIMER,
                    event: EE_SCREENS_SE_TRIGGER_CONDITION_TIMER,
                }]
            }
            (TriggerSubScreen::Conditions, PropertyChange::Toggle(4, use_amount))
                if self.snapshot.condition_type == ConditionType::PlayerAttribute =>
            {
                let control = if *use_amount { CTL_CONDITION_USE_AMOUNT } else { CTL_CONDITION_USE_ATTR };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_CONDITION_PLAYER_RESOURCE }]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(2, use_area))
                if self.snapshot.effect_type == EffectType::Object =>
            {
                let control = if *use_area { CTL_EFFECT_AREA_RADIO } else { CTL_EFFECT_OBJECT_RADIO };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_PLACE }]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(2, clear))
                if self.snapshot.effect_type == EffectType::Media =>
            {
                let control = if *clear { CTL_EFFECT_AREA_RADIO } else { CTL_EFFECT_OBJECT_RADIO };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_CLEAR_ADD_LINE }]
            }
            (TriggerSubScreen::Objects, PropertyChange::Toggle(4 | 5, _)) => {
                vec![Action::ScenarioEvent(EE_SCREENS_SE_OBJECT_CHECK)]
            }
            _ => Vec::new(),
        }
    }

    /// Builds the iced element tree for the Trigger / Condition / Effect / Action sub-dialogs at `size`, matching the
    /// original double-`scenpart.png` parchment layout (`y = 448..606` + `y = 606..768`) with `y = 0..448` 100%
    /// transparent over the 3D world.
    pub fn view<'a, R: UiRenderer + 'static>(&'a self, size: Size) -> Element<'a, Message, R> {
        let sy = (size.height / DESIGN.height).max(0.5);
        // the toolkit keeps the editor's controls at their 1024-pixel places on a wide window
        let sx = scenario_editor::editor_x_scale((size.width / DESIGN.width).max(0.5), sy);
        let parchment_skin = parchment_editor_skin(sx, sy);

        if self.snapshot.ui_hidden {
            // `editor_events.rs:575`: unchecking Hide UI expands the 3D viewport to `0..606`, hiding the upper trigger
            // workbench (`y = 447..606`) and trigger detail controls while keeping the bottom panel (`y = 606..768`),
            // icon strip, minimap, and unchecked Hide UI checkbox visible.
            let mut hidden_layers: Vec<Element<'a, Message, R>> = Vec::with_capacity(20);
            hidden_layers.push(scenario_editor::view_panel_tiles::<Message, R>(
                &self.assets.chrome,
                size,
                606.0,
                162.0,
            ));
            hidden_layers.extend(scenario_editor::view_editor_icon_strip::<Message, R>(
                &self.assets.chrome,
                sx,
                sy,
                Some(4),
                Message::SwitchFormTab,
                Message::BackToEditor,
                Message::Toolbar,
            ));
            hidden_layers.push(scenario_editor::view_editor_minimap::<Message, R>(size, self.active_minimap()));
            let hide_rect = scenario_editor::editor_rect(RECT_HIDE_UI_CHECKBOX, size);
            let chk = button(
                image::Image::new(self.assets.chrome.controls.checkbox.unchecked.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill),
            )
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
            .on_press(Message::ToggleHideUi);
            hidden_layers.push(place_rect(
                hide_rect,
                ProbeWrap::new("et_chk_hide_ui", self.snapshot.hide_ui_label.as_str(), chk),
            ));
            return Stack::with_children(hidden_layers).width(Length::Fill).height(Length::Fill).into();
        }

        let font = theme::sans(iced_core::font::Weight::Normal);
        let text_sz = (11.0 * sy).clamp(8.5, 15.0);
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let sel_blue = Color::from_rgb8(0, 0, 255);
        let red = Color::from_rgb8(255, 0, 0);
        let place = |x: f32, y: f32, w: f32, h: f32, el: Element<'a, Message, R>| -> Element<'a, Message, R> {
            place_rect(Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy }, el)
        };

        let make_label = |caption: String, centered: bool, color: Color| -> Element<'a, Message, R> {
            let mut c = container(text(caption).font(font).size(text_sz).color(color))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
            if centered {
                c = c.align_x(alignment::Horizontal::Center);
            } else {
                c = c.padding([0.0, 3.0 * sx]);
            }
            c.into()
        };

        let make_edit = |caption: String, top_align: bool| -> Element<'a, Message, R> {
            let mut c = container(text(caption).font(font).size(text_sz).color(gold))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([1.0 * sy, 3.0 * sx])
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
            if !top_align {
                c = c.align_y(alignment::Vertical::Center);
            }
            theme::bevel_frame(c.into(), 2.0, true)
        };

        let arrow = &self.assets.chrome.controls.combo.arrow;
        let make_combo = |value: String, ctl_id: u32, probe_key: &'static str| -> Element<'a, Message, R> {
            let text_box = container(text(value.clone()).font(font).size(text_sz).color(gold))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .padding([0.0, 3.0 * sx])
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
            let inner = row![
                container(theme::bevel_frame(text_box.into(), 2.0, true)).width(Length::Fill).height(Length::Fill),
                image::Image::new(arrow.clone())
                    .width(Length::Fixed(20.0 * sx))
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill),
            ]
            .spacing(0.0)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center);
            let btn = button(inner)
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
                .on_press(Message::ToggleCombo(ctl_id));
            ProbeWrap::new(probe_key, value, btn).into()
        };

        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(48);

        // 1. Upper `scenpart.png` panel (`y = 448..610`, exact 162px tile height starting at y=448 per
        //    `editor_trigx.rs:294`; the lower panel drawn next at `y = 606..768` cleanly covers rows 606..610).
        layers.push(scenario_editor::view_panel_tiles::<Message, R>(&self.assets.chrome, size, 448.0, 162.0));

        // 2. Lower `scenpart.png` panel (`y = 606..768`)
        layers.push(scenario_editor::view_panel_tiles::<Message, R>(&self.assets.chrome, size, 606.0, 162.0));

        // 3. Five trigger sub-tab buttons (`Trigger`, `Condition`, `Effect`, `Object`, `Area`) at exact
        //    `editor_trigx.rs:1482-1485` coords (`left = k * 60 + 4, y = 458..477`, 58x20, bg 0.4, raised bevel)
        for (i, sub) in TriggerSubScreen::ALL.into_iter().enumerate() {
            let tab_lbl = self.snapshot.tab_labels[i].as_str();
            let tab_content = container(text(tab_lbl).font(font).size(text_sz).color(gold))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .padding([0.0, 2.0 * sx])
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
            let tab_btn = button(theme::bevel_frame(tab_content.into(), 2.0, false))
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
                .on_press(Message::SelectSubScreen(sub));
            layers.push(place(
                4.0 + i as f32 * 60.0,
                458.0,
                58.0,
                20.0,
                ProbeWrap::new(sub.probe_key(), tab_lbl, tab_btn).into(),
            ));
        }

        // 4. Entry list box (`editor_tscreen.rs:158`: x = 4..304, y = 480..585, translucent 0.40 fill + blue selection)
        let entry_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .entry_tree
            .iter()
            .map(|node| {
                let is_sel = self.snapshot.selected_entry == Some(node.id);
                let row_bg = if is_sel { Some(Background::Color(sel_blue)) } else { None };
                let row_content = container(text(&node.label).font(font).size(text_sz).color(gold))
                    .width(Length::Fill)
                    .height(Length::Fixed((12.0 * sy).clamp(10.0, 18.0)))
                    .align_y(alignment::Vertical::Center)
                    .padding([0.0, 2.0 * sx])
                    .style(move |_| container::Style { background: row_bg, ..container::Style::default() });
                button(row_content)
                    .padding(0)
                    .width(Length::Fill)
                    .style(|_, _| button::Style {
                        background: None,
                        border: Border::default(),
                        ..button::Style::default()
                    })
                    .on_press(Message::TreeSelect(node.id))
                    .into()
            })
            .collect();
        let entry_inner: Element<'_, Message, R> = if entry_rows.is_empty() {
            Space::new().width(Length::Fill).height(Length::Fill).into()
        } else {
            scrollable(column(entry_rows).spacing(0)).width(Length::Fill).height(Length::Fill).into()
        };
        let entry_box = ProbeWrap::new(
            "et_entry_tree",
            "Entries",
            theme::bevel_frame(
                container(entry_inner)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dark_bg)),
                        border: Border::default(),
                        ..container::Style::default()
                    })
                    .into(),
                2.0,
                true,
            ),
        );
        layers.push(place(4.0, 480.0, 300.0, 105.0, entry_box.into()));

        // 4b. Side buttons right of the entry list (`editor_tscreen.rs:183-194`, `editor_shells.rs:536-548`:
        //     alpha sort at y=480 when visible, priority up at 500, priority down at 520, debug IDs at 540)
        if self.snapshot.alpha_sort_visible {
            let sort_btn = button(
                image::Image::new(self.assets.chrome.alpha_sort.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill),
            )
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
            .on_press(Message::EntryToolbar(EntryToolbarOp::AlphaSort));
            layers.push(place(305.0, 480.0, 20.0, 20.0, ProbeWrap::new("et_btn_sort", "Sort", sort_btn).into()));
        }

        let up_btn = button(
            image::Image::new(self.assets.chrome.scroll_up_normal.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::EntryToolbar(EntryToolbarOp::PriorityUp));
        layers.push(place(305.0, 500.0, 20.0, 20.0, ProbeWrap::new("et_btn_up", "Up", up_btn).into()));

        let down_btn = button(
            image::Image::new(self.assets.chrome.scroll_down.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::EntryToolbar(EntryToolbarOp::PriorityDown));
        layers.push(place(305.0, 520.0, 20.0, 20.0, ProbeWrap::new("et_btn_down", "Down", down_btn).into()));

        let ids_icon = if self.snapshot.show_debug_ids {
            &self.assets.chrome.controls.checkbox.checked
        } else {
            &self.assets.chrome.controls.checkbox.unchecked
        };
        let ids_btn = button(
            image::Image::new(ids_icon.clone()).width(Length::Fill).height(Length::Fill).content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::EntryToolbar(EntryToolbarOp::ShowDebugIds));
        layers.push(place(305.0, 540.0, 20.0, 20.0, ProbeWrap::new("et_chk_debug_ids", "Show IDs", ids_btn).into()));

        // 5. `New`, `Duplicate`, `Delete` buttons (`editor_tscreen.rs:172-176`: x = 4 / 104 / 204, y = 586, 90x20)
        let btn_skin = parchment_btn_skin(sy, false);
        layers.push(place(
            4.0,
            586.0,
            90.0,
            20.0,
            FlatButton::new(btn_skin.clone(), "et_btn_new", self.snapshot.new_label.as_str())
                .on_press(Message::EntryToolbar(EntryToolbarOp::New))
                .into(),
        ));
        if self.snapshot.duplicate_visible {
            layers.push(place(
                104.0,
                586.0,
                90.0,
                20.0,
                FlatButton::new(btn_skin.clone(), "et_btn_duplicate", self.snapshot.duplicate_label.as_str())
                    .on_press(Message::EntryToolbar(EntryToolbarOp::Duplicate))
                    .into(),
            ));
        }
        if self.snapshot.delete_visible {
            layers.push(place(
                204.0,
                586.0,
                90.0,
                20.0,
                FlatButton::new(btn_skin.clone(), "et_btn_delete", self.snapshot.delete_label.as_str())
                    .on_press(Message::EntryToolbar(EntryToolbarOp::Delete))
                    .into(),
            ));
        }

        // 6. Selected entry chrome & detail section (only shown when entries exist & one is selected)
        let has_sel = self.snapshot.has_live_entries && self.snapshot.selected_entry.is_some();
        if has_sel {
            let hide_name_for_always_true = self.snapshot.active_sub == TriggerSubScreen::Conditions
                && self.snapshot.condition_type == ConditionType::AlwaysTrue;

            // 6a. `Name` label (329, 458, 250x16) + `Name` edit box (329, 480, 250x17)
            if !hide_name_for_always_true {
                layers.push(place(
                    329.0,
                    458.0,
                    250.0,
                    16.0,
                    make_label(self.snapshot.name_label.clone(), false, gold),
                ));
                layers.push(place(
                    329.0,
                    480.0,
                    250.0,
                    17.0,
                    ProbeWrap::new(
                        "et_name_edit",
                        self.snapshot.entry_name.as_str(),
                        editor_subscreens::typing_layer(
                            make_edit(self.snapshot.entry_name.clone(), false),
                            self.snapshot.entry_name.as_str(),
                            text_sz,
                            17.0 * sy,
                            |text| Message::EditText { control: CTL_NAME_EDIT, text },
                            None,
                        ),
                    )
                    .into(),
                ));
            }

            // 6b. `Description` label (589, 458, 220x16) + multi-line box (589, 478, 200x98; 20px right scrollbar reserve)
            if self.snapshot.description_visible {
                layers.push(place(
                    589.0,
                    458.0,
                    220.0,
                    16.0,
                    make_label(self.snapshot.description_label.clone(), false, gold),
                ));
                layers.push(place(
                    589.0,
                    478.0,
                    200.0,
                    98.0,
                    ProbeWrap::new(
                        "et_desc_edit",
                        self.snapshot.entry_description.as_str(),
                        editor_subscreens::typing_layer(
                            make_edit(self.snapshot.entry_description.clone(), true),
                            self.snapshot.entry_description.as_str(),
                            text_sz,
                            98.0 * sy,
                            |text| Message::EditText { control: CTL_TEXT_EDIT, text },
                            None,
                        ),
                    )
                    .into(),
                ));
            }

            // 6c. Sub-screen upper-middle controls (`x = 329, y = 504..600`)
            match self.snapshot.active_sub {
                TriggerSubScreen::Conditions if self.snapshot.condition_type != ConditionType::AlwaysTrue => {
                    let cur_idx = self.snapshot.condition_type.combo_index() as usize;
                    let cur_label = self.snapshot.condition_type_labels[cur_idx.min(5)].clone();
                    layers.push(place(
                        329.0,
                        504.0,
                        200.0,
                        20.0,
                        make_label(self.snapshot.condition_title.clone(), false, gold),
                    ));
                    layers.push(place(
                        329.0,
                        527.0,
                        200.0,
                        19.0,
                        make_combo(cur_label, CTL_CONDITION_TYPE_COMBO, "et_cond_type_combo"),
                    ));
                }
                TriggerSubScreen::Effects => {
                    let cur_idx = self.snapshot.effect_type.combo_index() as usize;
                    let cur_label = self.snapshot.effect_type_labels[cur_idx.min(5)].clone();
                    layers.push(place(
                        329.0,
                        504.0,
                        200.0,
                        20.0,
                        make_label(self.snapshot.effect_title.clone(), false, gold),
                    ));
                    layers.push(place(
                        329.0,
                        527.0,
                        200.0,
                        19.0,
                        make_combo(cur_label, CTL_EFFECT_TYPE_COMBO, "et_eff_type_combo"),
                    ));
                }
                TriggerSubScreen::Areas => {
                    let mode_idx = usize::from(!self.snapshot.area_is_rectangle);
                    let mode_label = self.snapshot.area_mode_labels[mode_idx].clone();
                    layers.push(place(
                        329.0,
                        504.0,
                        250.0,
                        20.0,
                        make_combo(mode_label, CTL_AREA_MODE_COMBO, "et_area_mode_combo"),
                    ));
                    if self.snapshot.area_no_selection_visible {
                        layers.push(place(
                            329.0,
                            580.0,
                            250.0,
                            20.0,
                            make_label(self.snapshot.no_area_selected_label.clone(), true, red),
                        ));
                    } else {
                        layers.push(place(
                            329.0,
                            580.0,
                            250.0,
                            20.0,
                            FlatButton::new(
                                btn_skin.clone(),
                                "et_area_center_cam",
                                self.snapshot.area_center_label.as_str(),
                            )
                            .on_press(Message::CenterCameraOnArea)
                            .into(),
                        ));
                    }
                }
                _ => {}
            }

            // 6d. Bottom detail section (`y = 606..735, x = 0..850`) from live toolkit controls or parchment fallback
            if !self.snapshot.detail_controls.is_empty() {
                self.push_live_detail_controls::<R>(&mut layers, sx, sy, font, text_sz);
            } else {
                self.push_fallback_detail_pane::<R>(&mut layers, sx, sy, &parchment_skin);
            }
        }

        // 7. Bottom-left 7 tab icons + Civ Builder + bottom-right 6 toolbar icons (`se buttons.png`)
        layers.extend(scenario_editor::view_editor_icon_strip::<Message, R>(
            &self.assets.chrome,
            sx,
            sy,
            Some(4),
            Message::SwitchFormTab,
            Message::BackToEditor,
            Message::Toolbar,
        ));

        // 8. Bottom-right minimap (`854.16..1024, 598.16..768`) + Hide-UI corner checkbox (`849, 718, 20x20`)
        layers.push(scenario_editor::view_editor_minimap::<Message, R>(size, self.active_minimap()));
        let hide_ui_icon = if self.snapshot.ui_hidden {
            &self.assets.chrome.controls.checkbox.unchecked
        } else {
            &self.assets.chrome.controls.checkbox.checked
        };
        let hide_ui_btn = button(
            image::Image::new(hide_ui_icon.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::ToggleHideUi);
        layers.push(place_rect(
            scenario_editor::editor_rect(RECT_HIDE_UI_CHECKBOX, size),
            ProbeWrap::new("et_chk_hide_ui", self.snapshot.hide_ui_label.as_str(), hide_ui_btn),
        ));

        // 9. Active combo dropdown overlay (rendered above all panels so options are clickable)
        if let Some(open_id) = self.open_combo {
            self.push_open_combo_dropdown::<R>(&mut layers, open_id, sx, sy, font, text_sz);
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn push_live_detail_controls<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        sx: f32,
        sy: f32,
        font: iced_core::Font,
        text_sz: f32,
    ) {
        let gold = Color::from_rgb8(255, 248, 32);
        let red = Color::from_rgb8(255, 0, 0);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let border_gray = Color::from_rgba(0.75, 0.75, 0.75, 0.65);
        let sel_blue = Color::from_rgb8(0, 0, 255);
        let radio_on = &self.assets.chrome.controls.radio.checked;
        let radio_off = &self.assets.chrome.controls.radio.unchecked;
        let chk_on = &self.assets.chrome.controls.checkbox.checked;
        let chk_off = &self.assets.chrome.controls.checkbox.unchecked;
        let arrow = &self.assets.chrome.controls.combo.arrow;
        let thumb = &self.assets.chrome.controls.slider.thumb;

        for dc in &self.snapshot.detail_controls {
            let x = dc.rect[0];
            let y = dc.rect[1];
            let w = (dc.rect[2] - dc.rect[0]).max(1.0);
            let h = (dc.rect[3] - dc.rect[1]).max(1.0);
            let rect = Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy };

            let el: Element<'a, Message, R> = match dc.kind {
                DetailControlKind::Label | DetailControlKind::RedLabel => {
                    let color = if dc.kind == DetailControlKind::RedLabel { red } else { gold };
                    let mut c = container(text(dc.text.as_str()).font(font).size(text_sz).color(color))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_y(alignment::Vertical::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        });
                    if dc.centered {
                        c = c.align_x(alignment::Horizontal::Center);
                    } else {
                        c = c.padding([0.0, 3.0 * sx]);
                    }
                    c.into()
                }
                DetailControlKind::Edit => {
                    let multi = h > 30.0;
                    let mut c = container(text(dc.text.as_str()).font(font).size(text_sz).color(gold))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding([1.0 * sy, 3.0 * sx])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        });
                    if !multi {
                        c = c.align_y(alignment::Vertical::Center);
                    }
                    let control = dc.id;
                    editor_subscreens::typing_layer(
                        theme::bevel_frame(c.into(), 2.0, true),
                        dc.text.as_str(),
                        text_sz,
                        h * sy,
                        move |text| Message::EditText { control, text },
                        None,
                    )
                }
                DetailControlKind::Combo => {
                    let arrow_w = (20.0 * sx).min(w * sx * 0.45);
                    let text_box = container(text(dc.text.as_str()).font(font).size(text_sz).color(gold))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_y(alignment::Vertical::Center)
                        .padding([0.0, 3.0 * sx])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        });
                    let inner = row![
                        container(theme::bevel_frame(text_box.into(), 2.0, true))
                            .width(Length::Fill)
                            .height(Length::Fill),
                        image::Image::new(arrow.clone())
                            .width(Length::Fixed(arrow_w))
                            .height(Length::Fill)
                            .content_fit(ContentFit::Fill),
                    ]
                    .spacing(0.0)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Center);
                    button(inner)
                        .padding(0)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_, _| button::Style {
                            background: None,
                            border: Border::default(),
                            ..button::Style::default()
                        })
                        .on_press(Message::ToggleCombo(dc.id))
                        .into()
                }
                DetailControlKind::Radio | DetailControlKind::Check => {
                    let icon = match (dc.kind, dc.checked) {
                        (DetailControlKind::Radio, true) => radio_on,
                        (DetailControlKind::Radio, false) => radio_off,
                        (_, true) => chk_on,
                        (_, false) => chk_off,
                    };
                    let icon_w = (h.min(20.0) * sx).min(w * sx);
                    let mut r = row![image::Image::new(icon.clone())
                        .width(Length::Fixed(icon_w))
                        .height(Length::Fill)
                        .content_fit(ContentFit::Fill)]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Center);
                    if w > 24.0 {
                        r = r.push(
                            container(text(dc.text.as_str()).font(font).size(text_sz).color(gold))
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .align_y(alignment::Vertical::Center)
                                .padding([0.0, 3.0 * sx])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(dark_bg)),
                                    border: Border::default(),
                                    ..container::Style::default()
                                }),
                        );
                    }
                    let btn = button(r)
                        .padding(0)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_, _| button::Style {
                            background: None,
                            border: Border::default(),
                            ..button::Style::default()
                        })
                        .on_press(Message::ClickDetailControl(dc.id));
                    if dc.id == CTL_OBJECT_UNITS_RADIO {
                        ProbeWrap::new("et_obj_mode_map", dc.text.as_str(), btn).into()
                    } else if dc.id == CTL_OBJECT_SPEC_RADIO {
                        ProbeWrap::new("et_obj_mode_spec", dc.text.as_str(), btn).into()
                    } else {
                        btn.into()
                    }
                }
                DetailControlKind::Button => {
                    let inner = container(text(dc.text.as_str()).font(font).size(text_sz).color(gold))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border { color: border_gray, width: 1.0, radius: 0.0.into() },
                            ..container::Style::default()
                        });
                    button(inner)
                        .padding(0)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_, _| button::Style {
                            background: None,
                            border: Border::default(),
                            ..button::Style::default()
                        })
                        .on_press(Message::ClickDetailControl(dc.id))
                        .into()
                }
                DetailControlKind::Slider => {
                    // the thumb where the toolkit's is; the input layer drags and pages the toolkit's slider
                    let vertical = h > w;
                    let [tl, tt, tr, tb] = dc.thumb.unwrap_or([x as i32, y as i32, x as i32 + 15, y as i32 + 15]);
                    let along = if vertical { (tt as f32, tb as f32) } else { (tl as f32, tr as f32) };
                    let control = dc.id;
                    let mut input = EditorSliderInput::new(
                        "et_detail_slider",
                        dc.text.clone(),
                        along,
                        (sx, sy),
                        move |p| Message::SliderDrag { control, x: p.x as i32, y: p.y as i32 },
                        move |p| Message::SliderRelease { control, x: p.x as i32, y: p.y as i32 },
                    );
                    if vertical {
                        input = input.vertical();
                    }
                    let (tw, th) = ((tr - tl + 1) as f32, (tb - tt + 1) as f32);
                    let track = container(Space::new().width(Length::Fill).height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border { color: border_gray, width: 1.0, radius: 0.0.into() },
                            ..container::Style::default()
                        });
                    Stack::with_children(vec![
                        track.into(),
                        theme::place(
                            image::Image::new(thumb.clone()).content_fit(ContentFit::Fill),
                            (tl as f32 - x) * sx,
                            (tt as f32 - y) * sy,
                            Length::Fixed(tw * sx),
                            Length::Fixed(th * sy),
                        ),
                        input.into(),
                    ])
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                }
                DetailControlKind::List => {
                    let rows: Vec<Element<'_, Message, R>> = dc
                        .lines
                        .iter()
                        .enumerate()
                        .map(|(i, line)| {
                            let is_sel = dc.selected == Some(i);
                            let bg = if is_sel { Some(Background::Color(sel_blue)) } else { None };
                            let row = container(text(line.as_str()).font(font).size(text_sz).color(gold))
                                .width(Length::Fill)
                                .padding([1.0, 3.0 * sx])
                                .style(move |_| container::Style { background: bg, ..container::Style::default() });
                            // a click on a line selects it (the toolkit list's click)
                            button(row)
                                .padding(0)
                                .width(Length::Fill)
                                .style(|_, _| button::Style { background: None, ..button::Style::default() })
                                .on_press(Message::SelectDetailListLine { control: dc.id, line: i })
                                .into()
                        })
                        .collect();
                    let list_inner =
                        container(scrollable(column(rows).spacing(0)).width(Length::Fill).height(Length::Fill))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(dark_bg)),
                                border: Border::default(),
                                ..container::Style::default()
                            });
                    theme::bevel_frame(list_inner.into(), 3.0, true)
                }
            };
            layers.push(place_rect(rect, el));
        }
    }

    fn push_open_combo_dropdown<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        open_id: u32,
        sx: f32,
        sy: f32,
        font: iced_core::Font,
        text_sz: f32,
    ) {
        let gold = Color::from_rgb8(255, 248, 32);
        let sel_blue = Color::from_rgb8(0, 0, 255);
        let menu_bg = Color::from_rgba(0.06, 0.05, 0.03, 0.94);
        let border_gray = Color::from_rgba(0.75, 0.75, 0.75, 0.80);

        let (rect, items): ([f32; 4], Vec<(String, bool, Message)>) = if open_id == CTL_CONDITION_TYPE_COMBO {
            let items = ConditionType::COMBO_TYPES
                .iter()
                .enumerate()
                .map(|(i, &ty)| {
                    (
                        self.snapshot.condition_type_labels[i].clone(),
                        self.snapshot.condition_type == ty,
                        Message::SelectConditionType(ty),
                    )
                })
                .collect();
            ([329.0, 548.0, 200.0, 114.0], items)
        } else if open_id == CTL_EFFECT_TYPE_COMBO {
            let items = EffectType::ALL
                .iter()
                .enumerate()
                .map(|(i, &ty)| {
                    (
                        self.snapshot.effect_type_labels[i].clone(),
                        self.snapshot.effect_type == ty,
                        Message::SelectEffectType(ty),
                    )
                })
                .collect();
            ([329.0, 548.0, 200.0, 114.0], items)
        } else if open_id == CTL_AREA_MODE_COMBO {
            let items = vec![
                (
                    self.snapshot.area_mode_labels[0].clone(),
                    self.snapshot.area_is_rectangle,
                    Message::SetAreaMode(true),
                ),
                (
                    self.snapshot.area_mode_labels[1].clone(),
                    !self.snapshot.area_is_rectangle,
                    Message::SetAreaMode(false),
                ),
            ];
            ([329.0, 524.0, 250.0, 42.0], items)
        } else if let Some(dc) = self.snapshot.detail_controls.iter().find(|d| d.id == open_id) {
            let w = (dc.rect[2] - dc.rect[0]).max(80.0);
            let h = (dc.lines.len() as f32 * 18.0 + 4.0).clamp(24.0, 110.0);
            let y = if dc.rect[3] + h <= 735.0 { dc.rect[3] } else { (dc.rect[1] - h).max(450.0) };
            let items = dc
                .lines
                .iter()
                .enumerate()
                .map(|(i, lbl)| {
                    (lbl.clone(), dc.selected == Some(i), Message::SelectDetailCombo { control: open_id, line: i })
                })
                .collect();
            ([dc.rect[0], y, w, h], items)
        } else {
            return;
        };

        if items.is_empty() {
            return;
        }
        let rows: Vec<Element<'_, Message, R>> = items
            .into_iter()
            .map(|(lbl, active, msg)| {
                let bg = if active { Some(Background::Color(sel_blue)) } else { None };
                let row_el = container(text(lbl).font(font).size(text_sz).color(gold))
                    .width(Length::Fill)
                    .height(Length::Fixed((18.0 * sy).clamp(14.0, 24.0)))
                    .align_y(alignment::Vertical::Center)
                    .padding([0.0, 4.0 * sx])
                    .style(move |_| container::Style { background: bg, ..container::Style::default() });
                button(row_el)
                    .padding(0)
                    .width(Length::Fill)
                    .style(|_, _| button::Style {
                        background: None,
                        border: Border::default(),
                        ..button::Style::default()
                    })
                    .on_press(msg)
                    .into()
            })
            .collect();

        let menu = container(scrollable(column(rows).spacing(0)).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(1.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(menu_bg)),
                border: Border { color: border_gray, width: 1.0, radius: 0.0.into() },
                ..container::Style::default()
            });
        layers.push(place_rect(
            Rectangle { x: rect[0] * sx, y: rect[1] * sy, width: rect[2] * sx, height: rect[3] * sy },
            menu,
        ));
    }

    fn push_fallback_detail_pane<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) {
        let detail: Element<'a, Message, R> = match self.snapshot.active_sub {
            TriggerSubScreen::Triggers => self.view_triggers_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Conditions => self.view_conditions_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Effects => self.view_effects_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Objects => self.view_objects_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Areas => return,
        };
        layers
            .push(place_rect(Rectangle { x: 4.0 * sx, y: 616.0 * sy, width: 840.0 * sx, height: 112.0 * sy }, detail));
    }

    fn view_triggers_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let props =
            PropertyGrid::new(skin.clone(), "et_trigger_props", &self.snapshot.trigger_props, Message::PropertyChanged)
                .width(Length::FillPortion(4))
                .height(Length::Fill)
                .view::<R>();

        let cond_header = row![
            section_heading(self.snapshot.if_label.as_str(), sy),
            Space::new().width(Length::Fill),
            container(
                FlatButton::new(parchment_btn_skin(sy, false), "et_cond_prev", "<")
                    .on_press(Message::StepConditions(-1)),
            )
            .width(Length::Fixed(22.0 * sx))
            .height(Length::Fixed(18.0 * sy)),
            container(
                FlatButton::new(parchment_btn_skin(sy, false), "et_cond_next", ">")
                    .on_press(Message::StepConditions(1)),
            )
            .width(Length::Fixed(22.0 * sx))
            .height(Length::Fixed(18.0 * sy)),
        ]
        .spacing(4.0 * sx)
        .align_y(alignment::Vertical::Center);

        let mut cond_slots: Vec<Element<'_, Message, R>> = Vec::new();
        for slot in 0..2 {
            let idx = self.snapshot.first_condition + slot;
            if let Some(clause) = self.snapshot.trigger_conditions.get(idx) {
                let not_key = if slot == 0 { "et_cond_not_0" } else { "et_cond_not_1" };
                let op_key = if slot == 0 { "et_cond_op_0" } else { "et_cond_op_1" };
                let rem_key = if slot == 0 { "et_cond_rem_0" } else { "et_cond_rem_1" };
                let line = row![
                    container(
                        FlatButton::new(
                            parchment_btn_skin(sy, clause.negated),
                            not_key,
                            if clause.negated { self.snapshot.not_label.as_str() } else { "   " },
                        )
                        .on_press(Message::ToggleConditionNot(slot)),
                    )
                    .width(Length::Fixed(34.0 * sx))
                    .height(Length::Fixed(19.0 * sy)),
                    container(
                        text(&clause.condition_name)
                            .font(theme::sans(iced_core::font::Weight::Normal))
                            .size((11.0 * sy).clamp(9.0, 15.0))
                            .color(Color::from_rgb8(255, 248, 32)),
                    )
                    .width(Length::Fill)
                    .padding([2.0, 5.0])
                    .style(|_| parchment_box_style()),
                    container(
                        FlatButton::new(
                            parchment_btn_skin(sy, false),
                            op_key,
                            self.snapshot.operator_label(clause.operator),
                        )
                        .on_press(Message::CycleConditionOperator(slot)),
                    )
                    .width(Length::Fixed(42.0 * sx))
                    .height(Length::Fixed(19.0 * sy)),
                    container(
                        FlatButton::new(parchment_btn_skin(sy, false), rem_key, self.snapshot.remove_label.as_str(),)
                            .on_press(Message::RemoveConditionClause(slot)),
                    )
                    .width(Length::Fixed(30.0 * sx))
                    .height(Length::Fixed(19.0 * sy)),
                ]
                .spacing(3.0 * sx)
                .align_y(alignment::Vertical::Center);
                cond_slots.push(line.into());
            }
        }

        let eff_header = row![
            section_heading(self.snapshot.then_label.as_str(), sy),
            Space::new().width(Length::Fill),
            container(
                FlatButton::new(parchment_btn_skin(sy, false), "et_eff_prev", "<").on_press(Message::StepEffects(-1)),
            )
            .width(Length::Fixed(22.0 * sx))
            .height(Length::Fixed(18.0 * sy)),
            container(
                FlatButton::new(parchment_btn_skin(sy, false), "et_eff_next", ">").on_press(Message::StepEffects(1)),
            )
            .width(Length::Fixed(22.0 * sx))
            .height(Length::Fixed(18.0 * sy)),
        ]
        .spacing(4.0 * sx)
        .align_y(alignment::Vertical::Center);

        let mut eff_slots: Vec<Element<'_, Message, R>> = Vec::new();
        for slot in 0..2 {
            let idx = self.snapshot.first_effect + slot;
            if let Some(clause) = self.snapshot.trigger_effects.get(idx) {
                let op_key = if slot == 0 { "et_eff_op_0" } else { "et_eff_op_1" };
                let rem_key = if slot == 0 { "et_eff_rem_0" } else { "et_eff_rem_1" };
                let line = row![
                    container(
                        text(clause.delay_secs.to_string())
                            .font(theme::sans(iced_core::font::Weight::Normal))
                            .size((10.5 * sy).clamp(8.5, 14.0))
                            .color(Color::from_rgb8(255, 248, 32)),
                    )
                    .padding([2.0, 4.0])
                    .style(|_| parchment_box_style()),
                    container(
                        text(&clause.effect_name)
                            .font(theme::sans(iced_core::font::Weight::Normal))
                            .size((11.0 * sy).clamp(9.0, 15.0))
                            .color(Color::from_rgb8(255, 248, 32)),
                    )
                    .width(Length::Fill)
                    .padding([2.0, 5.0])
                    .style(|_| parchment_box_style()),
                    container(
                        FlatButton::new(
                            parchment_btn_skin(sy, false),
                            op_key,
                            self.snapshot.operator_label(clause.operator),
                        )
                        .on_press(Message::CycleEffectOperator(slot)),
                    )
                    .width(Length::Fixed(42.0 * sx))
                    .height(Length::Fixed(19.0 * sy)),
                    container(
                        FlatButton::new(parchment_btn_skin(sy, false), rem_key, self.snapshot.remove_label.as_str(),)
                            .on_press(Message::RemoveEffectClause(slot)),
                    )
                    .width(Length::Fixed(30.0 * sx))
                    .height(Length::Fixed(19.0 * sy)),
                ]
                .spacing(3.0 * sx)
                .align_y(alignment::Vertical::Center);
                eff_slots.push(line.into());
            }
        }

        let statement = container(
            scrollable(
                column![
                    cond_header,
                    column(cond_slots).spacing(2.0 * sy),
                    eff_header,
                    column(eff_slots).spacing(2.0 * sy),
                ]
                .spacing(3.0 * sy),
            )
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::FillPortion(6))
        .height(Length::Fill)
        .padding(4.0 * sy)
        .style(|_| parchment_box_style());

        row![props, ProbeWrap::new("et_trigger_statement", self.snapshot.statement_label.as_str(), statement),]
            .spacing(6.0 * sx)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_conditions_pane<R: UiRenderer + 'static>(
        &self,
        _sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let props = PropertyGrid::new(
            skin.clone(),
            "et_condition_props",
            &self.snapshot.condition_props,
            Message::PropertyChanged,
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .view::<R>();

        column![section_heading(self.snapshot.condition_title.as_str(), sy), props]
            .spacing(4.0 * sy)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_effects_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        _sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let palette = PaletteList::new(
            skin.clone(),
            "et_action_palette",
            &self.snapshot.action_palette,
            self.action_category.as_deref(),
            &self.action_filter,
            self.snapshot.selected_action,
            Message::SelectAction,
            Message::ActionCategory,
            Message::ActionFilter,
        )
        .all_label(self.snapshot.palette_all_label.as_str())
        .filter_placeholder(self.snapshot.palette_filter_placeholder.as_str())
        .empty_label(self.snapshot.palette_empty_label.as_str())
        .width(Length::FillPortion(5))
        .height(Length::Fill)
        .view::<R>();

        let props =
            PropertyGrid::new(skin.clone(), "et_effect_props", &self.snapshot.effect_props, Message::PropertyChanged)
                .width(Length::FillPortion(5))
                .height(Length::Fill)
                .view::<R>();

        row![palette, props].spacing(6.0 * sx).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_objects_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let mode_row = row![
            container(
                FlatButton::new(
                    parchment_btn_skin(sy, self.snapshot.object_select_on_map),
                    "et_obj_mode_map",
                    self.snapshot.object_mode_labels[0].as_str(),
                )
                .on_press(Message::SetObjectSelectOnMap(true)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(20.0 * sy)),
            container(
                FlatButton::new(
                    parchment_btn_skin(sy, !self.snapshot.object_select_on_map),
                    "et_obj_mode_spec",
                    self.snapshot.object_mode_labels[1].as_str(),
                )
                .on_press(Message::SetObjectSelectOnMap(false)),
            )
            .width(Length::Fixed(160.0 * sx))
            .height(Length::Fixed(20.0 * sy)),
        ]
        .spacing(4.0 * sx);

        let props =
            PropertyGrid::new(skin.clone(), "et_object_props", &self.snapshot.object_props, Message::PropertyChanged)
                .width(Length::FillPortion(6))
                .height(Length::Fill)
                .view::<R>();

        let unit_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .selected_map_units
            .iter()
            .enumerate()
            .map(|(idx, label)| {
                button(
                    text(label)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .size((11.0 * sy).clamp(9.0, 15.0))
                        .color(Color::from_rgb8(255, 248, 32)),
                )
                .width(Length::Fill)
                .padding([2.0, 5.0])
                .style(|_, _| button::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.40))),
                    text_color: Color::from_rgb8(255, 248, 32),
                    border: Border::default(),
                    ..button::Style::default()
                })
                .on_press(Message::SelectMapUnit(idx))
                .into()
            })
            .collect();
        let unit_list = ProbeWrap::new(
            "et_object_unit_list",
            format!("{} units", self.snapshot.selected_map_units.len()),
            container(scrollable(column(unit_rows).spacing(2.0)).height(Length::Fill))
                .width(Length::FillPortion(4))
                .height(Length::Fill)
                .padding(3.0)
                .style(|_| parchment_box_style()),
        );

        column![mode_row, row![props, unit_list].spacing(6.0 * sx).height(Length::Fill)]
            .spacing(4.0 * sy)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn apply_row_change(rows: &mut [PropertyRow], change: &PropertyChange) {
    for row in rows {
        match change {
            PropertyChange::Text(id, val) if row.id == *id => row.value = PropertyValue::Text(val.clone()),
            PropertyChange::Number(id, val) if row.id == *id => {
                if let PropertyValue::Number { value, min, max, .. } = &mut row.value {
                    *value = (*val).clamp(*min, *max);
                }
            }
            PropertyChange::Toggle(id, val) if row.id == *id => row.value = PropertyValue::Toggle(*val),
            PropertyChange::Cycle(id, idx) if row.id == *id => {
                if let PropertyValue::Cycle { options, selected } = &mut row.value {
                    if !options.is_empty() {
                        *selected = (*idx).min(options.len() - 1);
                    }
                }
            }
            _ => {}
        }
    }
}

fn parchment_editor_skin(sx: f32, sy: f32) -> EditorWidgetSkin {
    EditorWidgetSkin {
        background: Color::from_rgba(0.0, 0.0, 0.0, 0.40),
        row_background: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
        row_alt_background: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
        selected_background: Color::from_rgb8(0, 0, 255),
        hover_background: Color::from_rgba(0.0, 0.0, 0.55, 0.65),
        control_background: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
        border_color: Color::from_rgba(0.75, 0.75, 0.75, 0.65),
        accent_color: Color::from_rgb8(255, 248, 32),
        text_color: Color::from_rgb8(255, 248, 32),
        muted_text_color: Color::from_rgb8(245, 225, 145),
        selected_text_color: Color::from_rgb8(255, 248, 32),
        font: theme::sans(iced_core::font::Weight::Normal),
        text_size: (11.0 * sy).clamp(9.0, 15.0),
        row_height: (19.0 * sy).clamp(15.0, 26.0),
        indent_px: (10.0 * sx).clamp(6.0, 18.0),
    }
}

fn parchment_btn_skin(sy: f32, active: bool) -> FlatButtonSkin {
    FlatButtonSkin {
        background: if active { Color::from_rgba(0.0, 0.0, 0.0, 0.58) } else { Color::from_rgba(0.0, 0.0, 0.0, 0.40) },
        pressed_background: Color::from_rgba(0.0, 0.0, 0.0, 0.70),
        border_color: if active {
            Color::from_rgba(0.85, 0.85, 0.85, 0.85)
        } else {
            Color::from_rgba(0.65, 0.65, 0.65, 0.60)
        },
        font: theme::sans(iced_core::font::Weight::Normal),
        text_size: (11.0 * sy).clamp(8.5, 15.0),
        text_color: Color::from_rgb8(255, 248, 32),
        focus_color: theme::BUTTON_FOCUS_COLOR,
    }
}

fn parchment_box_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.40))),
        border: Border { color: Color::from_rgba(0.75, 0.75, 0.75, 0.65), width: 1.0, radius: 0.0.into() },
        ..container::Style::default()
    }
}

fn section_heading<'a, M: 'a, R: UiRenderer + 'a>(title: &str, sy: f32) -> Element<'a, M, R> {
    text(title.to_string())
        .font(theme::sans(iced_core::font::Weight::Normal))
        .size((11.5 * sy).clamp(9.5, 16.0))
        .color(Color::from_rgb8(255, 248, 32))
        .into()
}

#[cfg(test)]
#[path = "editor_triggers_tests.rs"]
mod tests;
